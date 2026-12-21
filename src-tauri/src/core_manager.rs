//! Sidecar binary discovery (bundled + downloaded + custom + PATH), privilege inspection,
//! process lifecycle, log streaming, orphan cleanup, real traffic telemetry, HWID & startup sync.

use crate::config_gen::{self, TUN_INTERFACE_NAME};
use crate::models::*;
use crate::storage;
use futures::StreamExt;
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex as StdMutex};
use std::time::Duration;
use tauri::{AppHandle, Emitter};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::{Child, Command};
use tokio::task::JoinHandle;

const MAX_LOG_LINES: usize = 500;

pub struct RunningProcess {
    pub name: String,
    pub pid: u32,
    pub child: Child,
}

pub struct CoreRuntime {
    pub connection: ConnectionInfo,
    pub processes: Vec<RunningProcess>,
    pub tasks: Vec<JoinHandle<()>>,
    pub logs: Arc<StdMutex<VecDeque<LogEntry>>>,
    pub total_up: u64,
    pub total_down: u64,
    pub api_secret: String,
}

impl Default for CoreRuntime {
    fn default() -> Self {
        Self {
            connection: ConnectionInfo::default(),
            processes: Vec::new(),
            tasks: Vec::new(),
            logs: Arc::new(StdMutex::new(VecDeque::with_capacity(MAX_LOG_LINES))),
            total_up: 0,
            total_down: 0,
            api_secret: String::new(),
        }
    }
}

pub fn push_log(
    app: &AppHandle,
    logs: &Arc<StdMutex<VecDeque<LogEntry>>>,
    level: &str,
    source: &str,
    message: String,
) {
    let entry = LogEntry {
        timestamp_ms: now_ms(),
        level: level.to_string(),
        source: source.to_string(),
        message,
    };
    if let Ok(mut buf) = logs.lock() {
        if buf.len() >= MAX_LOG_LINES {
            buf.pop_front();
        }
        buf.push_back(entry.clone());
    }
    let _ = app.emit("core-log", &entry);
}

// ───────────────────────────── binary discovery & privileges ─────────────────────────────

fn target_triple() -> &'static str {
    match (std::env::consts::ARCH, std::env::consts::OS) {
        ("x86_64", "linux") => "x86_64-unknown-linux-gnu",
        ("aarch64", "linux") => "aarch64-unknown-linux-gnu",
        ("x86_64", "windows") => "x86_64-pc-windows-msvc",
        ("aarch64", "windows") => "aarch64-pc-windows-msvc",
        ("x86_64", "macos") => "x86_64-apple-darwin",
        ("aarch64", "macos") => "aarch64-apple-darwin",
        _ => "unknown",
    }
}

fn exe_suffix(name: &str) -> String {
    if cfg!(target_os = "windows") && !name.to_lowercase().ends_with(".exe") {
        format!("{}.exe", name)
    } else {
        name.to_string()
    }
}

/// Resolution priority: custom → app_data/cores (updated) → Tauri bundled sidecar (dev/prod)
/// → CARGO_MANIFEST_DIR/binaries (direct cargo run/test fallback) → $PATH.
pub fn resolve_binary_with_source(
    backend: CoreBackend,
    data_dir: &Path,
    custom_paths: &HashMap<CoreBackend, String>,
) -> Option<(PathBuf, &'static str)> {
    // 1. User-configured custom path
    if let Some(custom) = custom_paths.get(&backend) {
        let trimmed = custom.trim();
        if !trimmed.is_empty() {
            let p = PathBuf::from(trimmed);
            if p.is_file() {
                return Some((p, "custom"));
            }
        }
    }

    // 2. Downloaded/updated core in app_data_dir/cores
    let dl_dir = data_dir.join("cores");
    for base in backend.binary_names() {
        let candidate = dl_dir.join(exe_suffix(base));
        if candidate.is_file() {
            return Some((candidate, "downloaded"));
        }
    }

    // 3–5. Pre-bundled Tauri sidecars beside the app executable (dev retains target triple, prod strips it)
    let triple = target_triple();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            for base in backend.binary_names() {
                let dev_sidecar = dir.join(exe_suffix(&format!("{}-{}", base, triple)));
                if dev_sidecar.is_file() {
                    return Some((dev_sidecar, "bundled"));
                }
                let prod_sidecar = dir.join(exe_suffix(base));
                if prod_sidecar.is_file() {
                    return Some((prod_sidecar, "bundled"));
                }
                let cores_sub = dir.join("cores").join(exe_suffix(base));
                if cores_sub.is_file() {
                    return Some((cores_sub, "bundled"));
                }
            }
        }
    }

    // 6. Direct `cargo run` / `cargo test` fallback into src-tauri/binaries/
    let manifest_bins = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("binaries");
    for base in backend.binary_names() {
        let dev_bin = manifest_bins.join(exe_suffix(&format!("{}-{}", base, triple)));
        if dev_bin.is_file() {
            return Some((dev_bin, "bundled"));
        }
        let plain_bin = manifest_bins.join(exe_suffix(base));
        if plain_bin.is_file() {
            return Some((plain_bin, "bundled"));
        }
    }

    // 7. System $PATH
    for base in backend.binary_names() {
        if let Ok(found) = which::which(base) {
            return Some((found, "system"));
        }
    }

    None
}

pub fn resolve_binary_path(
    backend: CoreBackend,
    data_dir: &Path,
    custom_paths: &HashMap<CoreBackend, String>,
) -> Option<PathBuf> {
    resolve_binary_with_source(backend, data_dir, custom_paths).map(|(p, _)| p)
}

fn probe_version(path: &Path, backend: CoreBackend) -> Option<String> {
    let args: &[&str] = match backend {
        CoreBackend::SingBox | CoreBackend::Xray => &["version"],
        CoreBackend::Tun2Proxy => &["--version"],
    };
    let mut cmd = std::process::Command::new(path);
    cmd.args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let output = cmd.output().ok()?;
    let text = String::from_utf8_lossy(&output.stdout);
    let fallback = String::from_utf8_lossy(&output.stderr);
    let first = text
        .lines()
        .chain(fallback.lines())
        .map(|l| l.trim())
        .find(|l| !l.is_empty())?;
    Some(first.chars().take(80).collect())
}

#[cfg(target_os = "linux")]
fn check_tun_privilege(path: Option<&Path>) -> (bool, String) {
    let is_root = unsafe { libc::geteuid() == 0 };
    if is_root {
        return (true, "Running as root (TUN enabled).".into());
    }
    let Some(p) = path else {
        return (
            false,
            "Install or download the core binary and grant CAP_NET_ADMIN for non-root TUN mode.".into(),
        );
    };
    let cap_ok = std::process::Command::new("getcap")
        .arg(p)
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).to_lowercase().contains("cap_net_admin"))
        .unwrap_or(false);
    if cap_ok {
        (true, "CAP_NET_ADMIN granted — TUN ready without root.".into())
    } else {
        (
            false,
            format!(
                "For TUN mode grant capability (or click Grant TUN Access): sudo setcap cap_net_admin,cap_net_bind_service,cap_net_raw+ep \"{}\"",
                p.display()
            ),
        )
    }
}

#[cfg(target_os = "windows")]
fn check_tun_privilege(path: Option<&Path>) -> (bool, String) {
    let elevated = std::process::Command::new("net")
        .arg("session")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    let wintun_ok = path
        .and_then(|p| p.parent())
        .map(|d| d.join("wintun.dll").is_file())
        .unwrap_or(false);
    match (elevated, wintun_ok) {
        (true, true) => (true, "Administrator + wintun.dll ready.".into()),
        (false, true) => (false, "Run Prism as Administrator for TUN modes (Proxy mode works unprivileged).".into()),
        (true, false) => (false, "Place wintun.dll beside the core executable for TUN modes.".into()),
        (false, false) => (false, "Place wintun.dll beside the core executable and run Prism as Administrator for TUN modes.".into()),
    }
}

#[cfg(not(any(target_os = "linux", target_os = "windows")))]
fn check_tun_privilege(_path: Option<&Path>) -> (bool, String) {
    (false, "TUN privilege checks are implemented for Linux and Windows.".into())
}

pub fn detect_core_binaries(
    data_dir: &Path,
    custom_paths: &HashMap<CoreBackend, String>,
) -> Vec<CoreBinaryInfo> {
    CoreBackend::ALL
        .iter()
        .map(|&backend| {
            let resolved = resolve_binary_with_source(backend, data_dir, custom_paths);
            let (path, source) = match resolved {
                Some((p, src)) => (Some(p), src.to_string()),
                None => (None, "missing".to_string()),
            };
            let version = path.as_deref().and_then(|p| probe_version(p, backend));
            let (has_tun_privilege, privilege_hint) = check_tun_privilege(path.as_deref());
            CoreBinaryInfo {
                backend,
                available: path.is_some(),
                path: path.map(|p| p.to_string_lossy().to_string()),
                version,
                source,
                has_tun_privilege,
                privilege_hint,
            }
        })
        .collect()
}

// ───────────────────────────── About / HWID / Startup ─────────────────────────────

pub fn get_system_about_info(cores: Vec<CoreBinaryInfo>) -> SystemAboutInfo {
    let raw_id = read_machine_id().unwrap_or_else(|| format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH));
    let hwid = format!("{:016X}", crate::parser::fnv1a(&format!("prism-hwid:{}", raw_id)));
    let os_pretty = read_os_pretty();
    SystemAboutInfo {
        app_version: env!("CARGO_PKG_VERSION").to_string(),
        hwid,
        os: std::env::consts::OS.to_string(),
        arch: std::env::consts::ARCH.to_string(),
        os_pretty,
        cores,
    }
}

fn read_machine_id() -> Option<String> {
    #[cfg(target_os = "linux")]
    {
        std::fs::read_to_string("/etc/machine-id")
            .or_else(|_| std::fs::read_to_string("/var/lib/dbus/machine-id"))
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
    }
    #[cfg(target_os = "windows")]
    {
        let out = std::process::Command::new("reg")
            .args([
                "query",
                r"HKLM\SOFTWARE\Microsoft\Cryptography",
                "/v",
                "MachineGuid",
            ])
            .output()
            .ok()?;
        let text = String::from_utf8_lossy(&out.stdout);
        text.lines()
            .find(|l| l.contains("MachineGuid"))
            .and_then(|l| l.split_whitespace().last())
            .map(|s| s.to_string())
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        None
    }
}

fn read_os_pretty() -> String {
    #[cfg(target_os = "linux")]
    {
        if let Ok(text) = std::fs::read_to_string("/etc/os-release") {
            for line in text.lines() {
                if let Some(val) = line.strip_prefix("PRETTY_NAME=") {
                    return val.trim_matches('"').to_string();
                }
            }
        }
        format!("Linux {}", std::env::consts::ARCH)
    }
    #[cfg(target_os = "windows")]
    {
        format!("Windows {}", std::env::consts::ARCH)
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        format!("{} {}", std::env::consts::OS, std::env::consts::ARCH)
    }
}

#[cfg(target_os = "linux")]
pub fn sync_launch_at_startup(enabled: bool) -> Result<(), String> {
    let Some(home) = std::env::var_os("HOME") else {
        return Err("HOME not set".into());
    };
    let dir = PathBuf::from(home).join(".config/autostart");
    let file = dir.join("prism.desktop");
    if enabled {
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let content = format!(
            "[Desktop Entry]\nType=Application\nName=Prism\nExec=\"{}\"\nTerminal=false\nX-GNOME-Autostart-enabled=true\n",
            exe.display()
        );
        std::fs::write(&file, content).map_err(|e| e.to_string())?;
    } else if file.exists() {
        let _ = std::fs::remove_file(&file);
    }
    Ok(())
}

#[cfg(not(target_os = "linux"))]
pub fn sync_launch_at_startup(_enabled: bool) -> Result<(), String> {
    Ok(())
}

// ───────────────────────────── orphan cleanup ─────────────────────────────

pub fn cleanup_orphaned_processes(data_dir: &Path) {
    let entries = storage::read_core_pids(data_dir);
    if entries.is_empty() {
        return;
    }
    for (pid, expected_name) in entries {
        #[cfg(target_os = "linux")]
        {
            let exe_link = std::fs::read_link(format!("/proc/{}/exe", pid));
            let matches = exe_link
                .ok()
                .and_then(|p| p.file_name().map(|n| n.to_string_lossy().to_lowercase()))
                .map(|actual| actual.contains(&expected_name.to_lowercase()))
                .unwrap_or(false);
            if matches {
                unsafe {
                    libc::kill(pid as i32, libc::SIGTERM);
                }
                std::thread::sleep(Duration::from_millis(200));
                unsafe {
                    libc::kill(pid as i32, libc::SIGKILL);
                }
            }
        }
        #[cfg(target_os = "windows")]
        {
            let _ = expected_name;
            let _ = std::process::Command::new("taskkill")
                .args(["/PID", &pid.to_string(), "/F"])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        }
    }
    storage::clear_core_pids(data_dir);
}

// ───────────────────────────── spawn & stop ─────────────────────────────

fn spawn_child(bin: &Path, args: &[String], work_dir: &Path, source: &str) -> Result<RunningProcess, String> {
    let mut cmd = Command::new(bin);
    cmd.args(args)
        .current_dir(work_dir)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);

    #[cfg(target_os = "linux")]
    unsafe {
        cmd.pre_exec(|| {
            libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM);
            Ok(())
        });
    }

    #[cfg(target_os = "windows")]
    {
        cmd.creation_flags(0x0800_0000);
    }

    let child = cmd
        .spawn()
        .map_err(|e| format!("Failed to spawn {} ({}): {}", source, bin.display(), e))?;
    let pid = child.id().unwrap_or(0);
    Ok(RunningProcess { name: source.to_string(), pid, child })
}

fn attach_log_readers(
    proc_item: &mut RunningProcess,
    app: &AppHandle,
    logs: &Arc<StdMutex<VecDeque<LogEntry>>>,
    tasks: &mut Vec<JoinHandle<()>>,
) {
    if let Some(stdout) = proc_item.child.stdout.take() {
        let app_c = app.clone();
        let logs_c = logs.clone();
        let src = proc_item.name.clone();
        tasks.push(tokio::spawn(async move {
            let mut lines = BufReader::new(stdout).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                let level = classify_log_level(&line);
                push_log(&app_c, &logs_c, level, &src, line);
            }
        }));
    }
    if let Some(stderr) = proc_item.child.stderr.take() {
        let app_c = app.clone();
        let logs_c = logs.clone();
        let src = proc_item.name.clone();
        tasks.push(tokio::spawn(async move {
            let mut lines = BufReader::new(stderr).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                let level = classify_log_level(&line);
                push_log(&app_c, &logs_c, if level == "info" { "warn" } else { level }, &src, line);
            }
        }));
    }
}

fn classify_log_level(line: &str) -> &'static str {
    let l = line.to_lowercase();
    if l.contains("error") || l.contains("fatal") || l.contains("panic") {
        "error"
    } else if l.contains("warn") {
        "warn"
    } else if l.contains("debug") || l.contains("trace") {
        "debug"
    } else {
        "info"
    }
}

pub async fn start_connection(
    app: &AppHandle,
    data_dir: &Path,
    server: &ServerNode,
    settings: &AppSettings,
    routing: Option<&RoutingProfile>,
    runtime: &mut CoreRuntime,
) -> Result<(), String> {
    stop_processes_only(app, data_dir, runtime).await;

    let api_secret = uuid::Uuid::new_v4().simple().to_string();
    let preview = config_gen::generate_config(server, settings, routing, &api_secret)?;

    for w in &preview.warnings {
        push_log(app, &runtime.logs, "warn", "prism", w.clone());
    }

    let runtime_dir = data_dir.join("runtime");
    std::fs::create_dir_all(&runtime_dir).map_err(|e| format!("create runtime dir: {}", e))?;

    let mut spawned: Vec<RunningProcess> = Vec::new();
    let mut use_clash_api = false;
    let clash_port = settings.clash_api_port;

    match settings.core_backend {
        CoreBackend::SingBox => {
            let bin = resolve_binary_path(CoreBackend::SingBox, data_dir, &settings.custom_core_paths)
                .ok_or_else(|| missing_binary_message(CoreBackend::SingBox))?;
            let cfg_path = runtime_dir.join("sing-box.json");
            std::fs::write(&cfg_path, &preview.primary_config)
                .map_err(|e| format!("write sing-box.json: {}", e))?;
            let args = vec!["run".into(), "-c".into(), cfg_path.to_string_lossy().to_string()];
            push_log(app, &runtime.logs, "info", "prism", format!("Starting sing-box: {}", bin.display()));
            spawned.push(spawn_child(&bin, &args, &runtime_dir, "sing-box")?);
            use_clash_api = true;
        }
        CoreBackend::Xray => {
            let bin = resolve_binary_path(CoreBackend::Xray, data_dir, &settings.custom_core_paths)
                .ok_or_else(|| missing_binary_message(CoreBackend::Xray))?;
            let cfg_path = runtime_dir.join("xray.json");
            std::fs::write(&cfg_path, &preview.primary_config)
                .map_err(|e| format!("write xray.json: {}", e))?;
            let args = vec!["run".into(), "-c".into(), cfg_path.to_string_lossy().to_string()];
            push_log(app, &runtime.logs, "info", "prism", format!("Starting xray: {}", bin.display()));
            spawned.push(spawn_child(&bin, &args, &runtime_dir, "xray")?);
        }
        CoreBackend::Tun2Proxy => {
            let proxy_backend = config_gen::tun2proxy::paired_proxy_backend(server);
            let proxy_bin = resolve_binary_path(proxy_backend, data_dir, &settings.custom_core_paths)
                .ok_or_else(|| missing_binary_message(proxy_backend))?;
            let proxy_cfg_text = preview.secondary_config.as_deref().unwrap_or(&preview.primary_config);
            let proxy_cfg_name = preview.secondary_name.as_deref().unwrap_or(&preview.primary_name);
            let proxy_cfg_path = runtime_dir.join(proxy_cfg_name);
            std::fs::write(&proxy_cfg_path, proxy_cfg_text)
                .map_err(|e| format!("write {}: {}", proxy_cfg_name, e))?;
            let proxy_args = vec!["run".into(), "-c".into(), proxy_cfg_path.to_string_lossy().to_string()];
            push_log(
                app,
                &runtime.logs,
                "info",
                "prism",
                format!("Starting paired {} proxy: {}", proxy_backend.label(), proxy_bin.display()),
            );
            spawned.push(spawn_child(&proxy_bin, &proxy_args, &runtime_dir, proxy_backend.label())?);
            if proxy_backend == CoreBackend::SingBox {
                use_clash_api = true;
            }

            if settings.transport_mode.has_tun() {
                let t2p_bin = resolve_binary_path(CoreBackend::Tun2Proxy, data_dir, &settings.custom_core_paths)
                    .ok_or_else(|| {
                        for p in &mut spawned {
                            let _ = p.child.start_kill();
                        }
                        missing_binary_message(CoreBackend::Tun2Proxy)
                    })?;
                tokio::time::sleep(Duration::from_millis(250)).await;
                push_log(
                    app,
                    &runtime.logs,
                    "info",
                    "prism",
                    format!("Starting tun2proxy: {} {}", t2p_bin.display(), preview.cli_args.join(" ")),
                );
                match spawn_child(&t2p_bin, &preview.cli_args, &runtime_dir, "tun2proxy") {
                    Ok(p) => spawned.push(p),
                    Err(e) => {
                        for p in &mut spawned {
                            let _ = p.child.start_kill();
                        }
                        return Err(e);
                    }
                }
            }
        }
    }

    tokio::time::sleep(Duration::from_millis(300)).await;
    for p in &mut spawned {
        if let Ok(Some(status)) = p.child.try_wait() {
            let mut msg = format!("{} exited immediately ({})", p.name, status);
            if let Some(stderr) = p.child.stderr.take() {
                let mut reader = BufReader::new(stderr).lines();
                let mut lines = Vec::new();
                while lines.len() < 4 {
                    match tokio::time::timeout(Duration::from_millis(100), reader.next_line()).await {
                        Ok(Ok(Some(l))) => {
                            push_log(app, &runtime.logs, "error", &p.name, l.clone());
                            lines.push(l);
                        }
                        _ => break,
                    }
                }
                if !lines.is_empty() {
                    msg = format!("{}: {}", msg, lines.join(" | "));
                }
            }
            for other in &mut spawned {
                let _ = other.child.start_kill();
            }
            return Err(msg);
        }
    }

    let pid_entries: Vec<(u32, String)> = spawned.iter().map(|p| (p.pid, p.name.clone())).collect();
    let _ = storage::write_core_pids(data_dir, &pid_entries);

    let mut tasks = Vec::new();
    for p in &mut spawned {
        attach_log_readers(p, app, &runtime.logs, &mut tasks);
    }

    runtime.total_up = 0;
    runtime.total_down = 0;
    runtime.api_secret = api_secret.clone();

    if use_clash_api {
        tasks.push(spawn_clash_traffic_poller(app.clone(), clash_port, api_secret));
    } else if settings.transport_mode.has_tun() {
        #[cfg(target_os = "linux")]
        tasks.push(spawn_proc_net_poller(app.clone(), TUN_INTERFACE_NAME.to_string()));
    }

    tasks.push(spawn_exit_monitor(app.clone()));

    runtime.processes = spawned;
    runtime.tasks = tasks;
    runtime.connection = ConnectionInfo {
        status: ConnectionStatus::Connected,
        server_id: Some(server.id.clone()),
        server_name: Some(server.name.clone()),
        server_tag: Some(server.protocol_tag()),
        smart_select: settings.smart_select,
        mode: settings.transport_mode,
        backend: settings.core_backend,
        error: None,
        connected_at: Some(now_ms()),
    };

    push_log(
        app,
        &runtime.logs,
        "info",
        "prism",
        format!(
            "Connected to {} ({}) via {} · {}",
            server.name,
            server.protocol_tag(),
            settings.core_backend.label(),
            settings.transport_mode.label()
        ),
    );
    Ok(())
}

pub async fn stop_connection(app: &AppHandle, data_dir: &Path, runtime: &mut CoreRuntime) {
    stop_processes_only(app, data_dir, runtime).await;
    runtime.connection.status = ConnectionStatus::Disconnected;
    runtime.connection.error = None;
    runtime.connection.connected_at = None;
    runtime.total_up = 0;
    runtime.total_down = 0;
    let _ = app.emit(
        "traffic-tick",
        TrafficTick {
            up_bps: 0,
            down_bps: 0,
            total_up: 0,
            total_down: 0,
            timestamp_ms: now_ms(),
        },
    );
}

async fn stop_processes_only(app: &AppHandle, data_dir: &Path, runtime: &mut CoreRuntime) {
    for t in runtime.tasks.drain(..) {
        t.abort();
    }
    let mut procs = std::mem::take(&mut runtime.processes);
    if !procs.is_empty() {
        push_log(app, &runtime.logs, "info", "prism", "Stopping core process(es)…".into());
    }
    for mut p in procs.drain(..) {
        #[cfg(target_os = "linux")]
        if p.pid > 0 {
            unsafe {
                libc::kill(p.pid as i32, libc::SIGTERM);
            }
        }
        #[cfg(not(target_os = "linux"))]
        {
            let _ = p.child.start_kill();
        }
        match tokio::time::timeout(Duration::from_secs(3), p.child.wait()).await {
            Ok(_) => {}
            Err(_) => {
                let _ = p.child.kill().await;
            }
        }
    }
    storage::clear_core_pids(data_dir);
}

fn missing_binary_message(backend: CoreBackend) -> String {
    format!(
        "`{}` binary not found. Open Settings → Cores and click Download / Install.",
        backend.label()
    )
}

fn spawn_exit_monitor(app: AppHandle) -> JoinHandle<()> {
    tokio::spawn(async move {
        use tauri::Manager;
        loop {
            tokio::time::sleep(Duration::from_millis(800)).await;
            let exited: Option<(String, String)> = {
                let st = app.state::<crate::commands::AppState>();
                let Ok(mut rt) = st.runtime.try_lock() else {
                    continue;
                };
                if rt.connection.status != ConnectionStatus::Connected {
                    break;
                }
                let mut found = None;
                for p in &mut rt.processes {
                    if let Ok(Some(status)) = p.child.try_wait() {
                        found = Some((p.name.clone(), status.to_string()));
                        break;
                    }
                }
                found
            };
            if let Some((name, status)) = exited {
                crate::commands::handle_unexpected_exit(&app, name, status).await;
                break;
            }
        }
    })
}

fn spawn_clash_traffic_poller(app: AppHandle, port: u16, secret: String) -> JoinHandle<()> {
    tokio::spawn(async move {
        let client = reqwest::Client::builder()
            .no_proxy()
            .timeout(Duration::from_secs(3600))
            .build()
            .unwrap_or_default();
        let url = format!("http://127.0.0.1:{}/traffic", port);
        let mut total_up: u64 = 0;
        let mut total_down: u64 = 0;

        loop {
            let mut req = client.get(&url);
            if !secret.is_empty() {
                req = req.bearer_auth(&secret);
            }
            let Ok(resp) = req.send().await else {
                tokio::time::sleep(Duration::from_millis(500)).await;
                continue;
            };
            if !resp.status().is_success() {
                tokio::time::sleep(Duration::from_secs(1)).await;
                continue;
            }
            let mut stream = resp.bytes_stream();
            let mut buf = String::new();
            while let Some(chunk) = stream.next().await {
                let Ok(bytes) = chunk else { break };
                buf.push_str(&String::from_utf8_lossy(&bytes));
                while let Some(idx) = buf.find('\n') {
                    let line = buf[..idx].trim().to_string();
                    buf.drain(..=idx);
                    if line.is_empty() {
                        continue;
                    }
                    if let Ok(v) = serde_json::from_str::<serde_json::Value>(&line) {
                        let up = v.get("up").and_then(|x| x.as_u64()).unwrap_or(0);
                        let down = v.get("down").and_then(|x| x.as_u64()).unwrap_or(0);
                        total_up = total_up.saturating_add(up);
                        total_down = total_down.saturating_add(down);
                        let _ = app.emit(
                            "traffic-tick",
                            TrafficTick {
                                up_bps: up,
                                down_bps: down,
                                total_up,
                                total_down,
                                timestamp_ms: now_ms(),
                            },
                        );
                    }
                }
            }
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
    })
}

#[cfg(target_os = "linux")]
fn spawn_proc_net_poller(app: AppHandle, iface: String) -> JoinHandle<()> {
    tokio::spawn(async move {
        let mut prev: Option<(u64, u64)> = None;
        let mut base: Option<(u64, u64)> = None;
        loop {
            if let Some((rx, tx)) = read_proc_net_dev(&iface) {
                let (b_rx, b_tx) = *base.get_or_insert((rx, tx));
                if let Some((p_rx, p_tx)) = prev {
                    let down_bps = rx.saturating_sub(p_rx);
                    let up_bps = tx.saturating_sub(p_tx);
                    let _ = app.emit(
                        "traffic-tick",
                        TrafficTick {
                            up_bps,
                            down_bps,
                            total_up: tx.saturating_sub(b_tx),
                            total_down: rx.saturating_sub(b_rx),
                            timestamp_ms: now_ms(),
                        },
                    );
                }
                prev = Some((rx, tx));
            }
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
    })
}

#[cfg(target_os = "linux")]
fn read_proc_net_dev(iface: &str) -> Option<(u64, u64)> {
    let text = std::fs::read_to_string("/proc/net/dev").ok()?;
    for line in text.lines().skip(2) {
        let Some((name, rest)) = line.split_once(':') else {
            continue;
        };
        if name.trim() != iface {
            continue;
        }
        let cols: Vec<&str> = rest.split_whitespace().collect();
        if cols.len() >= 10 {
            let rx = cols[0].parse::<u64>().ok()?;
            let tx = cols[8].parse::<u64>().ok()?;
            return Some((rx, tx));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_prebundled_sidecars_out_of_the_box() {
        let tmp = std::env::temp_dir().join(format!("prism-detect-{}", uuid::Uuid::new_v4()));
        let cores = detect_core_binaries(&tmp, &HashMap::new());
        assert_eq!(cores.len(), 3);
        for c in &cores {
            assert!(c.available, "{} should be detected out of the box", c.backend.label());
            assert_eq!(c.source, "bundled", "{} source should be bundled", c.backend.label());
            assert!(
                c.version.as_deref().map(|v| !v.is_empty()).unwrap_or(false),
                "{} should report a real version",
                c.backend.label()
            );
        }
        let about = get_system_about_info(cores);
        assert_eq!(about.hwid.len(), 16);
        assert!(!about.os_pretty.is_empty());
    }
}
