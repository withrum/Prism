//! Sidecar binary discovery, ANSI stripping, pre-flight privilege/port checks,
//! ordered paired startup (`xray` → TCP ready → `tun2proxy`), bidirectional exit supervision,
//! orphan cleanup, real traffic telemetry, HWID & startup sync.

use crate::config_gen::{self, TUN_INTERFACE_NAME};
use crate::models::*;
use crate::storage;
use futures::StreamExt;
use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex as StdMutex};
use std::time::Duration;
use tauri::{AppHandle, Emitter};
use tokio::io::{AsyncBufRead, AsyncBufReadExt, BufReader};
use tokio::process::{Child, Command};
use tokio::sync::Notify;
use tokio::task::JoinHandle;

const MAX_LOG_LINES: usize = 500;
const MAX_STARTUP_TAIL: usize = 20;
const MAX_CORE_LOG_LINE_BYTES: usize = 64 * 1024;

/// Strip ANSI CSI (`\x1b[...m`) and OSC (`\x1b]...\x07`) escape sequences.
pub fn strip_ansi(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\x1b' {
            match chars.peek() {
                Some('[') => {
                    chars.next();
                    // Consume until final CSI byte in 0x40..=0x7E.
                    for ch in chars.by_ref() {
                        if ('@'..='~').contains(&ch) {
                            break;
                        }
                    }
                }
                Some(']') => {
                    chars.next();
                    while let Some(ch) = chars.next() {
                        if ch == '\x07' {
                            break;
                        }
                        if ch == '\x1b' && chars.peek() == Some(&'\\') {
                            chars.next();
                            break;
                        }
                    }
                }
                _ => {
                    // Skip lone ESC + following character if any.
                    chars.next();
                }
            }
        } else if c != '\r' {
            out.push(c);
        }
    }
    out
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProcessRole {
    Primary,
    PairedProxy,
    TunWrapper,
}

pub struct RunningProcess {
    pub role: ProcessRole,
    pub name: String,
    pub pid: u32,
    pub child: Child,
    pub reader_tasks: Vec<JoinHandle<()>>,
}

#[derive(Debug, Clone)]
pub struct ActiveTun2ProxySession {
    pub proxy_url: String,
    pub socks_port: u16,
    pub listen_addr: String,
    pub socks_auth: Option<(String, String)>,
    pub preferred_ip_type: String,
    pub excluded_routes: Vec<String>,
    pub bypass_ips: HashSet<String>,
}

fn apply_tun2proxy_session_auth(
    settings: &AppSettings,
    existing: Option<&(String, String)>,
) -> (AppSettings, Option<(String, String)>) {
    if settings.tunnel.socks.auth_mode != InboundAuthMode::None
        && !settings.tunnel.socks.username.is_empty()
        && !settings.tunnel.socks.password.is_empty()
    {
        let auth = (
            settings.tunnel.socks.username.clone(),
            settings.tunnel.socks.password.clone(),
        );
        return (settings.clone(), Some(auth));
    }
    let (user, pass) = existing
        .cloned()
        .unwrap_or_else(|| ("prism".to_string(), generate_inbound_password()));
    let mut cloned = settings.clone();
    cloned.tunnel.socks.auth_mode = InboundAuthMode::Auto;
    cloned.tunnel.socks.username = user.clone();
    cloned.tunnel.socks.password = pass.clone();
    (cloned, Some((user, pass)))
}

#[derive(Debug, Clone)]
pub struct ActiveSingBoxSelectorSession {
    pub clash_port: u16,
    pub api_secret: String,
    pub node_tags: HashMap<String, String>,
    pub settings_fingerprint: String,
}

pub struct CoreRuntime {
    pub connection: ConnectionInfo,
    pub processes: Vec<RunningProcess>,
    pub tasks: Vec<JoinHandle<()>>,
    pub logs: Arc<StdMutex<VecDeque<LogEntry>>>,
    pub api_secret: String,
    pub tun2proxy_session: Option<ActiveTun2ProxySession>,
    pub singbox_session: Option<ActiveSingBoxSelectorSession>,
    pub core_has_fwmark: bool,
    pub last_resolved_server_ips: Vec<String>,
}

impl Default for CoreRuntime {
    fn default() -> Self {
        Self {
            connection: ConnectionInfo::default(),
            processes: Vec::new(),
            tasks: Vec::new(),
            logs: Arc::new(StdMutex::new(VecDeque::with_capacity(MAX_LOG_LINES))),
            api_secret: String::new(),
            tun2proxy_session: None,
            singbox_session: None,
            core_has_fwmark: false,
            last_resolved_server_ips: Vec::new(),
        }
    }
}

fn push_log_opt(
    app: Option<&AppHandle>,
    logs: &Arc<StdMutex<VecDeque<LogEntry>>>,
    level: &str,
    source: &str,
    message: String,
) {
    let clean = strip_ansi(&message);
    if clean.trim().is_empty() {
        return;
    }
    let entry = LogEntry {
        timestamp_ms: now_ms(),
        level: level.to_string(),
        source: source.to_string(),
        message: clean,
    };
    if let Ok(mut buf) = logs.lock() {
        if buf.len() >= MAX_LOG_LINES {
            buf.pop_front();
        }
        buf.push_back(entry.clone());
    }
    if let Some(a) = app {
        let _ = a.emit("core-log", &entry);
    }
}

pub fn push_log(
    app: &AppHandle,
    logs: &Arc<StdMutex<VecDeque<LogEntry>>>,
    level: &str,
    source: &str,
    message: String,
) {
    push_log_opt(Some(app), logs, level, source, message);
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

/// Resolution priority:
/// - custom path override → `custom`
/// - `<app_data>/cores/` (in-app updated binary) → `downloaded`
/// - In debug builds: `<CARGO_MANIFEST_DIR>/binaries/` FIRST so `setcap` persists across
///   `cargo build` / `tauri dev` rebuilds instead of getting wiped in `target/debug/`.
/// - `<exe_dir>` sidecars (prod bundle / dev fallback) → `bundled`
/// - `$PATH` → `system`
pub fn resolve_binary_with_source_inner(
    backend: CoreBackend,
    data_dir: &Path,
    custom_paths: &HashMap<CoreBackend, String>,
    bundled_only: bool,
) -> Option<(PathBuf, &'static str)> {
    if !bundled_only {
        if let Some(custom) = custom_paths.get(&backend) {
            let trimmed = custom.trim();
            if !trimmed.is_empty() {
                let p = PathBuf::from(trimmed);
                if p.is_file() {
                    return Some((p, "custom"));
                }
            }
        }

        let dl_dir = data_dir.join("cores");
        for base in backend.binary_names() {
            let candidate = dl_dir.join(exe_suffix(base));
            if candidate.is_file() {
                return Some((candidate, "downloaded"));
            }
        }
    }

    let triple = target_triple();
    #[cfg(debug_assertions)]
    {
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
    }

    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::MetadataExt;
        let pdir = Path::new(crate::cores::LINUX_PRIVILEGED_CORES_DIR);
        let dir_safe = std::fs::symlink_metadata(pdir)
            .map(|m| !m.file_type().is_symlink() && m.is_dir() && m.uid() == 0 && (m.mode() & 0o022) == 0)
            .unwrap_or(false);
        if dir_safe {
            for base in backend.binary_names() {
                let candidate = pdir.join(base);
                let ok = std::fs::symlink_metadata(&candidate)
                    .map(|m| !m.file_type().is_symlink() && m.is_file() && m.uid() == 0)
                    .unwrap_or(false);
                if ok {
                    return Some((candidate, "bundled"));
                }
            }
        }
    }

    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            for base in backend.binary_names() {
                let prod_sidecar = dir.join(exe_suffix(base));
                if prod_sidecar.is_file() {
                    return Some((prod_sidecar, "bundled"));
                }
                let dev_sidecar = dir.join(exe_suffix(&format!("{}-{}", base, triple)));
                if dev_sidecar.is_file() {
                    return Some((dev_sidecar, "bundled"));
                }
                let cores_sub = dir.join("cores").join(exe_suffix(base));
                if cores_sub.is_file() {
                    return Some((cores_sub, "bundled"));
                }
            }
        }
    }

    if !bundled_only {
        for base in backend.binary_names() {
            if let Ok(found) = which::which(base) {
                return Some((found, "system"));
            }
        }
    }
    None
}

pub fn resolve_binary_with_source(
    backend: CoreBackend,
    data_dir: &Path,
    custom_paths: &HashMap<CoreBackend, String>,
) -> Option<(PathBuf, &'static str)> {
    #[cfg(target_os = "windows")]
    let bundled_only = is_windows_elevated();
    #[cfg(target_os = "linux")]
    let bundled_only = unsafe { libc::geteuid() == 0 };
    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    let bundled_only = false;
    resolve_binary_with_source_inner(backend, data_dir, custom_paths, bundled_only)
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
    cmd.args(args).stdout(Stdio::piped()).stderr(Stdio::piped());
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
        .map(strip_ansi)
        .map(|l| l.trim().to_string())
        .find(|l| !l.is_empty())?;
    Some(first.chars().take(80).collect())
}

#[cfg(target_os = "linux")]
pub fn check_tun_privilege(path: Option<&Path>) -> (bool, String) {
    let is_root = unsafe { libc::geteuid() == 0 };
    if is_root {
        return (true, "Running as root (TUN enabled).".into());
    }
    let Some(p) = path else {
        return (
            false,
            "Install the core binary and grant CAP_NET_ADMIN for non-root TUN mode.".into(),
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
                "For TUN mode grant capability (or click Grant TUN Access): sudo setcap {} \"{}\"",
                crate::cores::TUN_CAPABILITIES,
                p.display()
            ),
        )
    }
}

#[cfg(target_os = "windows")]
pub fn is_windows_elevated() -> bool {
    crate::killswitch::windows::is_process_elevated()
}

#[cfg(target_os = "windows")]
pub fn check_tun_privilege(path: Option<&Path>) -> (bool, String) {
    let elevated = is_windows_elevated();
    let wintun_ok = path
        .and_then(|p| p.parent())
        .map(|d| d.join("wintun.dll").is_file())
        .unwrap_or(false);
    match (elevated, wintun_ok) {
        (true, true) => (true, "Administrator + wintun.dll ready.".into()),
        (false, true) => (false, "Run Prism as Administrator for TUN modes.".into()),
        (true, false) => (false, "Place wintun.dll beside the core executable for TUN modes.".into()),
        (false, false) => (false, "Place wintun.dll beside the core executable and run Prism as Administrator.".into()),
    }
}

#[cfg(not(any(target_os = "linux", target_os = "windows")))]
pub fn check_tun_privilege(_path: Option<&Path>) -> (bool, String) {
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

pub fn get_system_about_info(
    data_dir: &Path,
    hwid_override: Option<&str>,
    cores: Vec<CoreBinaryInfo>,
) -> SystemAboutInfo {
    let hwid = crate::hwid::resolve_hwid(data_dir, hwid_override);
    SystemAboutInfo {
        app_version: env!("CARGO_PKG_VERSION").to_string(),
        hwid,
        os: std::env::consts::OS.to_string(),
        arch: std::env::consts::ARCH.to_string(),
        os_pretty: read_os_pretty(),
        cores,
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

/// Escape an executable path for a FreeDesktop `.desktop` `Exec=` double-quoted argument.
pub fn escape_desktop_exec_arg(path: &str) -> String {
    let mut out = String::with_capacity(path.len() + 2);
    out.push('"');
    for ch in path.chars() {
        match ch {
            '\\' | '"' | '`' | '$' => {
                out.push('\\');
                out.push(ch);
            }
            '%' => out.push_str("%%"),
            _ => out.push(ch),
        }
    }
    out.push('"');
    out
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
        let exec_arg = escape_desktop_exec_arg(&exe.to_string_lossy());
        let content = format!(
            "[Desktop Entry]\nType=Application\nName=Prism\nExec={}\nTerminal=false\nX-GNOME-Autostart-enabled=true\n",
            exec_arg
        );
        std::fs::write(&file, content).map_err(|e| e.to_string())?;
    } else if file.exists() {
        let _ = std::fs::remove_file(&file);
    }
    Ok(())
}

#[cfg(target_os = "windows")]
pub fn sync_launch_at_startup(enabled: bool) -> Result<(), String> {
    use winreg::enums::HKEY_CURRENT_USER;
    use winreg::RegKey;
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let (key, _) = hkcu
        .create_subkey(r"Software\Microsoft\Windows\CurrentVersion\Run")
        .map_err(|e| format!("open Run key: {}", e))?;
    if enabled {
        let exe = std::env::current_exe().map_err(|e| format!("current_exe: {}", e))?;
        let raw = exe.to_string_lossy();
        let clean = raw.strip_prefix(r"\\?\").unwrap_or(&raw);
        let value = crate::killswitch::quote_windows_cli_arg(clean);
        key.set_value("Prism", &value)
            .map_err(|e| format!("set Run\\Prism: {}", e))?;
    } else {
        match key.delete_value("Prism") {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(format!("delete Run\\Prism: {}", e)),
        }
    }
    Ok(())
}

#[cfg(not(any(target_os = "linux", target_os = "windows")))]
pub fn sync_launch_at_startup(_enabled: bool) -> Result<(), String> {
    Ok(())
}

// ───────────────────────────── orphan cleanup ─────────────────────────────

pub fn windows_tasklist_matches_expected(csv_output: &str, expected_name: &str) -> bool {
    let expected_stem = expected_name
        .trim()
        .to_ascii_lowercase()
        .strip_suffix(".exe")
        .unwrap_or_else(|| expected_name.trim())
        .to_ascii_lowercase();
    if expected_stem.is_empty() {
        return false;
    }
    let Some(first_line) = csv_output.lines().map(str::trim).find(|l| !l.is_empty()) else {
        return false;
    };
    let Some(rest) = first_line.strip_prefix('"') else {
        return false;
    };
    let Some((image_raw, _)) = rest.split_once('"') else {
        return false;
    };
    let image_stem = image_raw
        .trim()
        .to_ascii_lowercase();
    let image_stem = image_stem.strip_suffix(".exe").unwrap_or(&image_stem);
    let known_core = ["sing-box", "xray", "tun2proxy", "tun2proxy-bin"]
        .iter()
        .any(|c| image_stem == *c || image_stem.starts_with(&format!("{}-", c)));
    known_core
        && (image_stem == expected_stem
            || image_stem.starts_with(&format!("{}-", expected_stem)))
}

pub fn redact_proxy_url_credentials(arg: &str) -> String {
    let Some(scheme_sep) = arg.find("://") else {
        return arg.to_string();
    };
    let after_scheme = &arg[scheme_sep + 3..];
    let authority_end = after_scheme
        .find(|c| matches!(c, '/' | '?' | '#'))
        .unwrap_or(after_scheme.len());
    let authority = &after_scheme[..authority_end];
    let Some(at_pos) = authority.rfind('@') else {
        return arg.to_string();
    };
    let userinfo = &authority[..at_pos];
    let Some((user, _pass)) = userinfo.split_once(':') else {
        return arg.to_string();
    };
    let rest_from_host = &after_scheme[at_pos + 1..];
    format!("{}://{}:{}@{}", &arg[..scheme_sep], user, "***", rest_from_host)
}

pub fn redact_cli_args(args: &[String]) -> String {
    args.iter()
        .map(|a| redact_proxy_url_credentials(a))
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn linux_exe_name_matches_expected(actual_file_name: &str, expected_name: &str) -> bool {
    let expected = expected_name.trim().to_ascii_lowercase();
    if expected.is_empty() {
        return false;
    }
    let stripped = actual_file_name
        .trim()
        .strip_suffix(" (deleted)")
        .unwrap_or_else(|| actual_file_name.trim())
        .trim()
        .to_ascii_lowercase();
    if stripped.is_empty() {
        return false;
    }
    let known_core = ["sing-box", "xray", "tun2proxy", "tun2proxy-bin"]
        .iter()
        .any(|c| stripped == *c || stripped.starts_with(&format!("{}-", c)));
    known_core && (stripped == expected || stripped.starts_with(&format!("{}-", expected)))
}

pub fn cleanup_orphaned_processes(data_dir: &Path) {
    let entries = storage::read_core_pids(data_dir);
    if entries.is_empty() {
        return;
    }
    for (pid, expected_name) in entries {
        #[cfg(target_os = "linux")]
        {
            if pid <= 1 || (pid as u64) > i32::MAX as u64 {
                continue;
            }
            let matches_proc_exe = || -> bool {
                std::fs::read_link(format!("/proc/{}/exe", pid))
                    .ok()
                    .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
                    .map(|actual| linux_exe_name_matches_expected(&actual, &expected_name))
                    .unwrap_or(false)
            };
            if matches_proc_exe() {
                unsafe { libc::kill(pid as i32, libc::SIGTERM); }
                std::thread::sleep(Duration::from_millis(200));
                if matches_proc_exe() {
                    unsafe { libc::kill(pid as i32, libc::SIGKILL); }
                }
            }
        }
        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            let pid_s = pid.to_string();
            let filter = format!("PID eq {}", pid_s);
            let matches = std::process::Command::new("tasklist")
                .args(["/FI", &filter, "/FO", "CSV", "/NH"])
                .creation_flags(0x0800_0000)
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .output()
                .ok()
                .map(|o| {
                    let stdout = String::from_utf8_lossy(&o.stdout);
                    windows_tasklist_matches_expected(&stdout, &expected_name)
                })
                .unwrap_or(false);
            if matches {
                let _ = std::process::Command::new("taskkill")
                    .args(["/PID", &pid_s, "/F"])
                    .creation_flags(0x0800_0000)
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status();
            }
        }
    }
    storage::clear_core_pids(data_dir);
}

// ───────────────────────────── spawn & lifecycle ─────────────────────────────

fn check_port_available(listen: &str, port: u16, label: &str) -> Result<(), String> {
    match std::net::TcpListener::bind((listen, port)) {
        Ok(l) => {
            drop(l);
            Ok(())
        }
        Err(e) if e.kind() == std::io::ErrorKind::AddrInUse => Err(format!(
            "{} port {}:{} is already in use. Close the conflicting process or change the port in Settings → Tunnel → Inbounds.",
            label, listen, port
        )),
        Err(e) => Err(format!("Cannot bind {} port {}:{}: {}", label, listen, port, e)),
    }
}

fn spawn_child(
    bin: &Path,
    args: &[String],
    work_dir: &Path,
    role: ProcessRole,
    source: &str,
    envs: &[(&str, String)],
) -> Result<RunningProcess, String> {
    let mut cmd = Command::new(bin);
    cmd.args(args)
        .current_dir(work_dir)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    for (k, v) in envs {
        cmd.env(k, v);
    }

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
    Ok(RunningProcess { role, name: source.to_string(), pid, child, reader_tasks: Vec::new() })
}

fn record_tail(tail: &Arc<StdMutex<Vec<String>>>, line: &str) {
    if let Ok(mut t) = tail.lock() {
        if t.len() >= MAX_STARTUP_TAIL {
            t.remove(0);
        }
        t.push(line.to_string());
    }
}

async fn read_bounded_line<R: AsyncBufRead + Unpin>(
    reader: &mut R,
    max_bytes: usize,
) -> std::io::Result<Option<String>> {
    let mut kept = Vec::new();
    let mut saw_any = false;
    loop {
        let buf = reader.fill_buf().await?;
        if buf.is_empty() {
            break;
        }
        saw_any = true;
        if let Some(pos) = buf.iter().position(|&b| b == b'\n') {
            let chunk = &buf[..pos];
            if kept.len() < max_bytes {
                let take = (max_bytes - kept.len()).min(chunk.len());
                kept.extend_from_slice(&chunk[..take]);
            }
            reader.consume(pos + 1);
            break;
        } else {
            let len = buf.len();
            if kept.len() < max_bytes {
                let take = (max_bytes - kept.len()).min(len);
                kept.extend_from_slice(&buf[..take]);
            }
            reader.consume(len);
        }
    }
    if !saw_any {
        return Ok(None);
    }
    if kept.last() == Some(&b'\r') {
        kept.pop();
    }
    Ok(Some(String::from_utf8_lossy(&kept).into_owned()))
}

fn attach_log_readers_opt(
    proc_item: &mut RunningProcess,
    app: Option<&AppHandle>,
    logs: &Arc<StdMutex<VecDeque<LogEntry>>>,
    tail: Arc<StdMutex<Vec<String>>>,
) {
    if let Some(stdout) = proc_item.child.stdout.take() {
        let app_c = app.cloned();
        let logs_c = logs.clone();
        let tail_c = tail.clone();
        let src = proc_item.name.clone();
        proc_item.reader_tasks.push(tokio::spawn(async move {
            let mut reader = BufReader::new(stdout);
            while let Ok(Some(line)) = read_bounded_line(&mut reader, MAX_CORE_LOG_LINE_BYTES).await {
                let clean = strip_ansi(&line);
                if clean.trim().is_empty() {
                    continue;
                }
                let level = classify_log_level(&clean);
                record_tail(&tail_c, &clean);
                push_log_opt(app_c.as_ref(), &logs_c, level, &src, clean);
            }
        }));
    }
    if let Some(stderr) = proc_item.child.stderr.take() {
        let app_c = app.cloned();
        let logs_c = logs.clone();
        let tail_c = tail;
        let src = proc_item.name.clone();
        proc_item.reader_tasks.push(tokio::spawn(async move {
            let mut reader = BufReader::new(stderr);
            while let Ok(Some(line)) = read_bounded_line(&mut reader, MAX_CORE_LOG_LINE_BYTES).await {
                let clean = strip_ansi(&line);
                if clean.trim().is_empty() {
                    continue;
                }
                let level = classify_log_level(&clean);
                record_tail(&tail_c, &clean);
                push_log_opt(
                    app_c.as_ref(),
                    &logs_c,
                    if level == "info" { "warn" } else { level },
                    &src,
                    clean,
                );
            }
        }));
    }
}

fn attach_log_readers(
    proc_item: &mut RunningProcess,
    app: &AppHandle,
    logs: &Arc<StdMutex<VecDeque<LogEntry>>>,
    tail: Arc<StdMutex<Vec<String>>>,
) {
    attach_log_readers_opt(proc_item, Some(app), logs, tail);
}

fn format_exit_error(name: &str, status: &str, tail: &Arc<StdMutex<Vec<String>>>) -> String {
    let lines = tail.lock().map(|t| t.clone()).unwrap_or_default();
    if lines.is_empty() {
        format!("{} exited immediately ({})", name, status)
    } else {
        let excerpt: Vec<String> = lines.into_iter().rev().take(4).rev().collect();
        format!("{} exited ({}): {}", name, status, excerpt.join(" | "))
    }
}

fn classify_log_level(line: &str) -> &'static str {
    let l = line.to_lowercase();
    if l.contains("error") || l.contains("fatal") || l.contains("panic") || l.contains("failed") {
        "error"
    } else if l.contains("warn") {
        "warn"
    } else if l.contains("debug") || l.contains("trace") {
        "debug"
    } else {
        "info"
    }
}

/// Wait until a child either listens on `127.0.0.1:<port>` or exits prematurely.
async fn wait_for_port_or_exit(
    proc_item: &mut RunningProcess,
    port: u16,
    timeout: Duration,
    tail: &Arc<StdMutex<Vec<String>>>,
) -> Result<(), String> {
    let deadline = tokio::time::Instant::now() + timeout;
    loop {
        if let Ok(Some(status)) = proc_item.child.try_wait() {
            tokio::time::sleep(Duration::from_millis(80)).await;
            return Err(format_exit_error(&proc_item.name, &status.to_string(), tail));
        }
        if tokio::net::TcpStream::connect(("127.0.0.1", port)).await.is_ok() {
            return Ok(());
        }
        if tokio::time::Instant::now() >= deadline {
            return Err(format!(
                "{} did not open local port 127.0.0.1:{} within {}s",
                proc_item.name,
                port,
                timeout.as_secs()
            ));
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

async fn kill_process(mut p: RunningProcess) {
    for t in p.reader_tasks.drain(..) {
        t.abort();
    }
    #[cfg(target_os = "linux")]
    if p.pid > 1
        && (p.pid as u64) <= i32::MAX as u64
        && matches!(p.child.try_wait(), Ok(None))
    {
        unsafe { libc::kill(p.pid as i32, libc::SIGTERM); }
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = p.child.start_kill();
    }
    match tokio::time::timeout(Duration::from_secs(2), p.child.wait()).await {
        Ok(_) => {}
        Err(_) => {
            let _ = p.child.kill().await;
        }
    }
}

async fn kill_spawned(procs: &mut Vec<RunningProcess>, tasks: &mut Vec<JoinHandle<()>>) {
    for t in tasks.drain(..) {
        t.abort();
    }
    for p in procs.drain(..) {
        kill_process(p).await;
    }
}

/// Resolve all existing core sidecar executable paths (for Windows WFP `ALE_APP_ID` allowlisting).
/// Never includes `prism.exe` itself so diagnostics/subscriptions cannot bypass the tunnel.
pub fn resolve_all_core_binary_paths(
    data_dir: &Path,
    custom_paths: &HashMap<CoreBackend, String>,
) -> Vec<PathBuf> {
    let mut paths = Vec::new();
    for backend in CoreBackend::ALL {
        if let Some(p) = resolve_binary_path(backend, data_dir, custom_paths) {
            if let Ok(canon) = std::fs::canonicalize(&p) {
                if !paths.contains(&canon) {
                    paths.push(canon);
                }
            } else if !paths.contains(&p) {
                paths.push(p);
            }
        }
    }
    paths
}

/// Resolve a domain via DoH (`https://1.1.1.1/dns-query`) through the already-running local
/// paired SOCKS5 proxy so `tun2proxy --bypass` avoids calling blocked OS DNS under Kill Switch.
async fn resolve_host_via_paired_proxy_doh(
    host: &str,
    socks_port: u16,
    settings: &AppSettings,
) -> Vec<String> {
    if let Ok(ip) = host.trim().parse::<std::net::IpAddr>() {
        return if config_gen::is_private_or_loopback_ip(host) {
            Vec::new()
        } else {
            vec![ip.to_string()]
        };
    }
    let proxy_url =
        config_gen::tun2proxy::build_proxy_url(settings).replacen("socks5://", "socks5h://", 1);
    let Ok(proxy) = reqwest::Proxy::all(&proxy_url) else {
        return Vec::new();
    };
    let Ok(client) = reqwest::Client::builder()
        .proxy(proxy)
        .timeout(Duration::from_secs(4))
        .build()
    else {
        return Vec::new();
    };
    let _ = socks_port;
    let doh_endpoint = config_gen::parse_server_resolver(&settings.advanced)
        .and_then(|s| s.domain)
        .filter(|d| d.scheme == "https")
        .map(|d| {
            let port_s = d.port.map(|p| format!(":{}", p)).unwrap_or_default();
            let path = d.path.unwrap_or_else(|| "/dns-query".into());
            format!("https://{}{}{}", d.host, port_s, path)
        });
    let mut endpoints = Vec::new();
    if let Some(custom) = doh_endpoint {
        endpoints.push(custom);
    }
    endpoints.push("https://1.1.1.1/dns-query".to_string());
    let mut out = BTreeSet::new();
    for endpoint in endpoints {
        for qtype in ["A", "AAAA"] {
            let Ok(url) = url::Url::parse_with_params(
                &endpoint,
                &[("name", host.trim()), ("type", qtype)],
            ) else {
                continue;
            };
            let Ok(resp) = client
                .get(url)
                .header("Accept", "application/dns-json")
                .send()
                .await
            else {
                continue;
            };
            if !resp.status().is_success() {
                continue;
            }
            let Ok(body) = resp.json::<serde_json::Value>().await else {
                continue;
            };
            if let Some(answers) = body.get("Answer").and_then(|v| v.as_array()) {
                for ans in answers {
                    let kind = ans.get("type").and_then(|t| t.as_u64()).unwrap_or(0);
                    if !matches!(kind, 1 | 28) {
                        continue;
                    }
                    if let Some(data) = ans.get("data").and_then(|d| d.as_str()) {
                        let s = data.trim();
                        if s.parse::<std::net::IpAddr>().is_ok()
                            && !config_gen::is_private_or_loopback_ip(s)
                        {
                            out.insert(s.to_string());
                        }
                    }
                }
            }
        }
        if !out.is_empty() {
            break;
        }
    }
    out.into_iter().collect()
}

pub fn singbox_settings_fingerprint(settings: &AppSettings, routing: Option<&RoutingProfile>) -> String {
    let active_routing = if settings.routing_enabled { routing } else { None };
    let adv = &settings.advanced;
    serde_json::json!({
        "mode": settings.transport_mode,
        "routing_enabled": settings.routing_enabled,
        "active_routing_id": settings.active_routing_id,
        "routing": active_routing,
        "per_app": settings.per_app,
        "tunnel": settings.tunnel,
        "advanced": {
            "use_local_dns": adv.use_local_dns,
            "enable_server_resolving": adv.enable_server_resolving,
            "server_resolving_dns_ip": adv.server_resolving_dns_ip,
            "server_resolving_dns_domain": adv.server_resolving_dns_domain,
            "packet_sniffing": adv.packet_sniffing,
            "bypass_local_addresses": adv.bypass_local_addresses,
            "excluded_routes": adv.excluded_routes,
            "tun_enabled": adv.tun_enabled,
            "tun_stack": adv.tun_stack,
            "tun_config_preset": adv.tun_config_preset,
            "enable_dns_for_tun": adv.enable_dns_for_tun,
        },
        "log_level": settings.log_level,
        "mixed_port": settings.mixed_port,
        "clash_api_port": settings.clash_api_port,
    })
    .to_string()
}

async fn resolve_one_host_ips(host: &str, port: u16, include_ipv6: bool) -> Vec<String> {
    if let Ok(ip) = host.trim().parse::<std::net::IpAddr>() {
        if (include_ipv6 || ip.is_ipv4()) && !config_gen::is_private_or_loopback_ip(host) {
            return vec![ip.to_string()];
        }
        return Vec::new();
    }
    let addr = format!("{}:{}", host.trim(), if port == 0 { 443 } else { port });
    let Ok(Ok(iter)) = tokio::time::timeout(
        Duration::from_millis(900),
        tokio::net::lookup_host(addr),
    )
    .await
    else {
        return Vec::new();
    };
    let mut out = BTreeSet::new();
    for sa in iter {
        let ip = sa.ip();
        if !include_ipv6 && ip.is_ipv6() {
            continue;
        }
        let s = ip.to_string();
        if !config_gen::is_private_or_loopback_ip(&s) {
            out.insert(s);
        }
    }
    out.into_iter().collect()
}

async fn resolve_server_ips_for_bypass(
    active: &ServerNode,
    all_servers: &[ServerNode],
    include_ipv6: bool,
) -> Vec<String> {
    let mut ordered: Vec<String> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();

    // Only resolve the single active server domain via system DNS to avoid leaking
    // all inactive subscription domains in plaintext before the tunnel starts.
    for ip in resolve_one_host_ips(&active.address, active.port, include_ipv6).await {
        if seen.insert(ip.clone()) {
            ordered.push(ip);
        }
    }

    // For inactive servers, include only addresses that are already IP literals.
    for srv in all_servers {
        let addr = srv.address.trim();
        if addr.is_empty() {
            continue;
        }
        if let Ok(ip) = addr.parse::<std::net::IpAddr>() {
            if (include_ipv6 || ip.is_ipv4()) && !config_gen::is_private_or_loopback_ip(addr) {
                let s = ip.to_string();
                if seen.insert(s.clone()) {
                    ordered.push(s);
                }
            }
        }
    }

    ordered.truncate(96);
    ordered
}

pub async fn hot_switch_singbox_via_clash_api(
    clash_port: u16,
    api_secret: &str,
    node_tag: &str,
) -> Result<(), String> {
    let client = reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(3))
        .build()
        .map_err(|e| format!("http client: {}", e))?;
    let url = format!("http://127.0.0.1:{}/proxies/proxy", clash_port);
    let mut req = client.put(&url).json(&serde_json::json!({ "name": node_tag }));
    if !api_secret.is_empty() {
        req = req.bearer_auth(api_secret);
    }
    let resp = req
        .send()
        .await
        .map_err(|e| format!("clash_api PUT /proxies/proxy failed: {}", e))?;
    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        return Err(format!("clash_api rejected switch ({}): {}", status, body.trim()));
    }
    // Best-effort flush of stale connections so new traffic immediately uses the selected node.
    let mut del = client.delete(format!("http://127.0.0.1:{}/connections", clash_port));
    if !api_secret.is_empty() {
        del = del.bearer_auth(api_secret);
    }
    let _ = del.send().await;
    Ok(())
}

pub async fn hot_swap_paired_proxy_inner(
    app: Option<&AppHandle>,
    data_dir: &Path,
    server: &ServerNode,
    settings: &AppSettings,
    routing: Option<&RoutingProfile>,
    runtime: &mut CoreRuntime,
    skip_bypass_check: bool,
) -> Result<bool, String> {
    let Some(sess) = runtime.tun2proxy_session.clone() else {
        return Ok(false);
    };
    let (eff_settings, _eff_auth) =
        apply_tun2proxy_session_auth(settings, sess.socks_auth.as_ref());
    let proxy_url = config_gen::tun2proxy::build_proxy_url(&eff_settings);
    let socks_port = eff_settings.effective_socks_port();
    let listen_addr = eff_settings.effective_listen_addr();
    let needs_tun = eff_settings.transport_mode.has_tun() && eff_settings.advanced.tun_enabled;

    if !needs_tun
        || eff_settings.core_backend != CoreBackend::Tun2Proxy
        || runtime.connection.effective_backend != CoreBackend::Tun2Proxy
        || sess.proxy_url != proxy_url
        || sess.socks_port != socks_port
        || sess.listen_addr != listen_addr
        || sess.preferred_ip_type != eff_settings.tunnel.preferred_ip_type
        || sess.excluded_routes != eff_settings.advanced.excluded_routes
    {
        return Ok(false);
    }

    // Confirm tun2proxy wrapper is still alive.
    let wrapper_alive = runtime
        .processes
        .iter_mut()
        .find(|p| p.role == ProcessRole::TunWrapper)
        .and_then(|p| p.child.try_wait().ok())
        .map(|st| st.is_none())
        .unwrap_or(false);
    if !wrapper_alive {
        return Ok(false);
    }

    // Ensure the target server's IP(s) are already in tun2proxy's `--bypass` routes to avoid loops.
    let kill_switch_active = settings.tunnel.kill_switch.mode != KillSwitchMode::Off;
    if !skip_bypass_check {
        let include_ipv6 = true;
        let mut target_ips = if kill_switch_active {
            let cached = storage::load_killswitch_state(data_dir)
                .server_ip_cache
                .get(&server.id)
                .cloned()
                .unwrap_or_default();
            if !cached.is_empty() {
                cached
            } else if config_gen::is_ip(&server.address) {
                vec![server.address.trim().to_string()]
            } else {
                resolve_host_via_paired_proxy_doh(&server.address, socks_port, &eff_settings).await
            }
        } else {
            resolve_one_host_ips(&server.address, server.port, include_ipv6).await
        };
        if target_ips.is_empty() && !kill_switch_active {
            let fallback = config_gen::resolve_host_ip(&server.address, server.port);
            if !fallback.is_empty() && !config_gen::is_private_or_loopback_ip(&fallback) {
                target_ips.push(fallback);
            }
        }
        let all_bypassed = !target_ips.is_empty()
            && target_ips
                .iter()
                .all(|ip| config_gen::is_private_or_loopback_ip(ip) || sess.bypass_ips.contains(ip));
        if !all_bypassed {
            push_log_opt(
                app,
                &runtime.logs,
                "info",
                "prism",
                format!(
                    "Target {} resolves to a new IP not yet bypassed by tun2proxy; performing full reconnect.",
                    server.address
                ),
            );
            return Ok(false);
        }
    }

    let xray_bin = resolve_binary_path(CoreBackend::Xray, data_dir, &settings.custom_core_paths);
    let asset_dir = config_gen::find_xray_asset_dir(data_dir, xray_bin.as_deref());
    let active_routing = if settings.routing_enabled { routing } else { None };
    let proxy_backend = config_gen::tun2proxy::paired_proxy_backend(server);
    let geo_assets = if proxy_backend == CoreBackend::Xray {
        config_gen::XrayGeoAssets::from_asset_dir(asset_dir.as_deref())
    } else {
        config_gen::XrayGeoAssets::none()
    };
    let proxy_bin = resolve_binary_path(proxy_backend, data_dir, &settings.custom_core_paths)
        .ok_or_else(|| missing_binary_message(proxy_backend))?;

    let linux_fwmark = {
        #[cfg(target_os = "linux")]
        {
            if check_tun_privilege(Some(&proxy_bin)).0 {
                Some(crate::killswitch::PRISM_FWMARK)
            } else {
                None
            }
        }
        #[cfg(not(target_os = "linux"))]
        {
            None
        }
    };
    let gen_opts = config_gen::CoreGenOptions {
        kill_switch_active,
        linux_fwmark,
        bootstrap_dns_ips: if kill_switch_active {
            crate::killswitch::detect_host_upstream_dns()
        } else {
            Vec::new()
        },
        cached_server_ips: storage::load_killswitch_state(data_dir)
            .server_ip_cache
            .get(&server.id)
            .cloned()
            .unwrap_or_default(),
        for_tun2proxy_paired: true,
    };

    let preview = config_gen::tun2proxy::generate_with_bypasses_and_opts(
        server,
        &eff_settings,
        active_routing,
        &runtime.api_secret,
        &geo_assets,
        &[],
        &gen_opts,
    )?;
    for w in &preview.warnings {
        push_log_opt(app, &runtime.logs, "warn", "prism", w.clone());
    }

    let runtime_dir = data_dir.join("runtime");
    storage::ensure_private_dir(&runtime_dir).map_err(|e| format!("create runtime dir: {}", e))?;
    let proxy_cfg_text = preview.secondary_config.as_deref().unwrap_or(&preview.primary_config);
    let proxy_cfg_name = preview.secondary_name.as_deref().unwrap_or(&preview.primary_name);
    let proxy_cfg_path = runtime_dir.join(proxy_cfg_name);
    storage::write_private_file(&proxy_cfg_path, proxy_cfg_text.as_bytes())
        .map_err(|e| format!("write {}: {}", proxy_cfg_name, e))?;

    // Kill ONLY the unprivileged paired proxy; keep tun2proxy (`prism0`, routes, DNS) running.
    let mut old_proxies = Vec::new();
    let mut kept = Vec::new();
    for p in runtime.processes.drain(..) {
        if p.role == ProcessRole::PairedProxy {
            old_proxies.push(p);
        } else {
            kept.push(p);
        }
    }
    runtime.processes = kept;
    for old in old_proxies {
        kill_process(old).await;
    }

    // Wait briefly (up to 1s) for the local SOCKS port to release.
    let mut port_free = false;
    for _ in 0..10 {
        if check_port_available(listen_addr, socks_port, "SOCKS5 / Mixed").is_ok() {
            port_free = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    if !port_free {
        stop_processes_opt(app, data_dir, runtime).await;
        return Err(format!(
            "Local port {}:{} did not release after stopping previous paired proxy.",
            listen_addr, socks_port
        ));
    }

    let mut proxy_args = vec!["run".into()];
    if proxy_backend == CoreBackend::SingBox {
        proxy_args.push("--disable-color".into());
    }
    proxy_args.push("-c".into());
    proxy_args.push(proxy_cfg_path.to_string_lossy().to_string());

    let envs = match (proxy_backend, asset_dir.as_ref()) {
        (CoreBackend::Xray, Some(d)) => vec![("XRAY_LOCATION_ASSET", d.to_string_lossy().to_string())],
        _ => Vec::new(),
    };
    let mut proxy_proc = spawn_child(
        &proxy_bin,
        &proxy_args,
        &runtime_dir,
        ProcessRole::PairedProxy,
        proxy_backend.label(),
        &envs,
    )?;
    let proxy_tail = Arc::new(StdMutex::new(Vec::new()));
    attach_log_readers_opt(&mut proxy_proc, app, &runtime.logs, proxy_tail.clone());

    if let Err(e) = wait_for_port_or_exit(&mut proxy_proc, socks_port, Duration::from_secs(5), &proxy_tail).await {
        kill_process(proxy_proc).await;
        stop_processes_opt(app, data_dir, runtime).await;
        return Err(e);
    }

    runtime.processes.push(proxy_proc);
    runtime.core_has_fwmark = linux_fwmark.is_some();
    let pid_entries: Vec<(u32, String)> = runtime.processes.iter().map(|p| (p.pid, p.name.clone())).collect();
    let _ = storage::write_core_pids(data_dir, &pid_entries);

    runtime.connection.server_id = Some(server.id.clone());
    runtime.connection.server_name = Some(server.name.clone());
    runtime.connection.server_tag = Some(server.protocol_tag());
    runtime.connection.smart_select = settings.smart_select;
    runtime.connection.error = None;
    runtime.connection.needs_tun_privilege = false;

    push_log_opt(
        app,
        &runtime.logs,
        "info",
        "prism",
        format!(
            "Hot-switched paired {} proxy to {} (tun2proxy & {} kept alive, zero polkit prompts)",
            proxy_backend.label(),
            server.name,
            TUN_INTERFACE_NAME
        ),
    );
    Ok(true)
}

/// Attempt zero-teardown server switch.
/// Returns `Ok(true)` if switched live without tearing down TUN/DNS,
/// `Ok(false)` if a full reconnect is required, or `Err(msg)` on fatal swap failure.
pub async fn try_hot_switch_server(
    app: &AppHandle,
    data_dir: &Path,
    server: &ServerNode,
    settings: &AppSettings,
    routing: Option<&RoutingProfile>,
    runtime: &mut CoreRuntime,
) -> Result<bool, String> {
    if runtime.connection.status != ConnectionStatus::Connected {
        return Ok(false);
    }

    // Path A: standalone sing-box selector hot-switch via clash_api.
    if runtime.connection.effective_backend == CoreBackend::SingBox {
        let (target_eff, _) = config_gen::resolve_effective_backend(server, settings);
        if target_eff != CoreBackend::SingBox {
            return Ok(false);
        }
        let Some(sess) = runtime.singbox_session.clone() else {
            return Ok(false);
        };
        let primary_alive = runtime
            .processes
            .iter_mut()
            .find(|p| p.role == ProcessRole::Primary)
            .and_then(|p| p.child.try_wait().ok())
            .map(|st| st.is_none())
            .unwrap_or(false);
        if !primary_alive {
            return Ok(false);
        }
        let fp = singbox_settings_fingerprint(settings, routing);
        if fp != sess.settings_fingerprint {
            return Ok(false);
        }
        let Some(tag) = sess.node_tags.get(&server.id) else {
            return Ok(false);
        };
        match hot_switch_singbox_via_clash_api(sess.clash_port, &sess.api_secret, tag).await {
            Ok(()) => {
                runtime.connection.server_id = Some(server.id.clone());
                runtime.connection.server_name = Some(server.name.clone());
                runtime.connection.server_tag = Some(server.protocol_tag());
                runtime.connection.smart_select = settings.smart_select;
                runtime.connection.error = None;
                push_log(
                    app,
                    &runtime.logs,
                    "info",
                    "prism",
                    format!("Hot-switched sing-box selector to {} ({}) via clash_api", server.name, tag),
                );
                return Ok(true);
            }
            Err(e) => {
                push_log(
                    app,
                    &runtime.logs,
                    "warn",
                    "prism",
                    format!("clash_api hot-switch failed ({}); falling back to reconnect.", e),
                );
                return Ok(false);
            }
        }
    }

    // Path B: tun2proxy + unprivileged paired proxy hot-swap.
    if runtime.connection.effective_backend == CoreBackend::Tun2Proxy {
        return hot_swap_paired_proxy_inner(
            Some(app),
            data_dir,
            server,
            settings,
            routing,
            runtime,
            false,
        )
        .await;
    }

    Ok(false)
}

pub struct StartedConnection {
    pub effective: CoreBackend,
    pub fallback_reason: Option<String>,
    pub processes: Vec<RunningProcess>,
    pub api_secret: String,
    pub use_clash_api: bool,
    pub clash_port: u16,
    pub needs_tun: bool,
    pub tun2proxy_session: Option<ActiveTun2ProxySession>,
    pub singbox_session: Option<ActiveSingBoxSelectorSession>,
    pub core_has_fwmark: bool,
    pub last_resolved_server_ips: Vec<String>,
    pub connection: ConnectionInfo,
}

pub async fn abort_started_connection(mut started: StartedConnection) {
    let mut empty_tasks = Vec::new();
    kill_spawned(&mut started.processes, &mut empty_tasks).await;
}

pub async fn commit_started_connection(
    app: &AppHandle,
    data_dir: &Path,
    started: StartedConnection,
    runtime: &mut CoreRuntime,
) {
    let pid_entries: Vec<(u32, String)> = started
        .processes
        .iter()
        .map(|p| (p.pid, p.name.clone()))
        .collect();
    let _ = storage::write_core_pids(data_dir, &pid_entries);

    runtime.api_secret = started.api_secret.clone();

    let mut bg_tasks: Vec<JoinHandle<()>> = Vec::new();
    if started.use_clash_api {
        bg_tasks.push(spawn_clash_traffic_poller(
            app.clone(),
            started.clash_port,
            started.api_secret,
        ));
    } else if started.needs_tun {
        #[cfg(target_os = "linux")]
        bg_tasks.push(spawn_proc_net_poller(
            app.clone(),
            TUN_INTERFACE_NAME.to_string(),
        ));
        #[cfg(target_os = "windows")]
        bg_tasks.push(spawn_windows_tun_poller(
            app.clone(),
            TUN_INTERFACE_NAME.to_string(),
        ));
    }
    bg_tasks.push(spawn_exit_monitor(app.clone()));

    let server_name = started.connection.server_name.clone().unwrap_or_default();
    let server_tag = started.connection.server_tag.clone().unwrap_or_default();
    let mode_label = started.connection.mode.label();
    let eff_label = started.effective.label();

    runtime.processes = started.processes;
    runtime.tasks = bg_tasks;
    runtime.tun2proxy_session = started.tun2proxy_session;
    runtime.singbox_session = started.singbox_session;
    runtime.core_has_fwmark = started.core_has_fwmark;
    runtime.last_resolved_server_ips = started.last_resolved_server_ips;
    runtime.connection = started.connection;

    push_log(
        app,
        &runtime.logs,
        "info",
        "prism",
        format!(
            "Connected to {} ({}) via {} · {}",
            server_name, server_tag, eff_label, mode_label
        ),
    );
}

/// Lock-free, cancellable core preparation and spawn phase.
/// Callers MUST stop prior processes while holding `st.runtime`, drop `st.runtime`, call this,
/// and then commit via `commit_started_connection` (or discard via `abort_started_connection`).
#[allow(clippy::too_many_arguments)]
pub async fn prepare_and_spawn_connection(
    app: &AppHandle,
    data_dir: &Path,
    server: &ServerNode,
    all_servers: &[ServerNode],
    settings: &AppSettings,
    routing: Option<&RoutingProfile>,
    logs: &Arc<StdMutex<VecDeque<LogEntry>>>,
    kill_switch_active: bool,
    cached_server_ips: &[String],
    cancel_gen: &AtomicU64,
    expected_gen: u64,
    cancel_notify: &Notify,
) -> Result<StartedConnection, (String, bool, CoreBackend, Option<String>)> {
    let (effective, fallback_reason) = config_gen::resolve_effective_backend(server, settings);
    let err_pack = |msg: String, priv_err: bool| (msg, priv_err, effective, fallback_reason.clone());
    let is_canceled = || cancel_gen.load(Ordering::SeqCst) != expected_gen;

    if is_canceled() {
        return Err(err_pack("Connection attempt canceled".into(), false));
    }
    if let Some(reason) = &fallback_reason {
        push_log(app, logs, "info", "prism", reason.clone());
    }

    let xray_bin = resolve_binary_path(CoreBackend::Xray, data_dir, &settings.custom_core_paths);
    let asset_dir = config_gen::find_xray_asset_dir(data_dir, xray_bin.as_deref());
    let active_routing = if settings.routing_enabled { routing } else { None };
    let needs_tun = settings.transport_mode.has_tun() && settings.advanced.tun_enabled;

    let socket_core_backend = match effective {
        CoreBackend::Tun2Proxy => config_gen::tun2proxy::paired_proxy_backend(server),
        other => other,
    };
    let geo_assets = if socket_core_backend == CoreBackend::Xray {
        config_gen::XrayGeoAssets::from_asset_dir(asset_dir.as_deref())
    } else {
        config_gen::XrayGeoAssets::none()
    };
    let socket_core_bin =
        resolve_binary_path(socket_core_backend, data_dir, &settings.custom_core_paths);
    let linux_fwmark: Option<u32> = {
        #[cfg(target_os = "linux")]
        {
            let has_cap = socket_core_bin
                .as_deref()
                .map(|p| check_tun_privilege(Some(p)).0)
                .unwrap_or(false);
            if has_cap {
                Some(crate::killswitch::PRISM_FWMARK)
            } else if kill_switch_active {
                let msg = format!(
                    "Kill Switch requires CAP_NET_ADMIN on `{}` to apply fwmark (SO_MARK). Run One-Time Setup in Settings -> Cores & Updates.",
                    socket_core_backend.label()
                );
                return Err(err_pack(msg, true));
            } else {
                None
            }
        }
        #[cfg(not(target_os = "linux"))]
        {
            let _ = &socket_core_bin;
            None
        }
    };
    let bootstrap_dns_ips = if kill_switch_active {
        crate::killswitch::detect_host_upstream_dns()
    } else {
        Vec::new()
    };
    let gen_opts = config_gen::CoreGenOptions {
        kill_switch_active,
        linux_fwmark,
        bootstrap_dns_ips,
        cached_server_ips: cached_server_ips.to_vec(),
        for_tun2proxy_paired: false,
    };

    let api_secret = uuid::Uuid::new_v4().simple().to_string();
    let mut singbox_node_tags: HashMap<String, String> = HashMap::new();
    let mut tun2proxy_bypass_ips: Vec<String> = Vec::new();

    let (t2p_settings_owned, t2p_socks_auth) = if effective == CoreBackend::Tun2Proxy && needs_tun {
        let (s, a) = apply_tun2proxy_session_auth(settings, None);
        (Some(s), a)
    } else {
        (None, None)
    };
    let t2p_settings = t2p_settings_owned.as_ref().unwrap_or(settings);
    let preview = match effective {
        CoreBackend::SingBox => {
            let s_c = server.clone();
            let all_c = all_servers.to_vec();
            let st_c = settings.clone();
            let rt_c = active_routing.cloned();
            let sec_c = api_secret.clone();
            let opts_c = gen_opts.clone();
            let (mut p, tags) = tokio::task::spawn_blocking(move || {
                config_gen::singbox::generate_with_pool_and_opts(
                    &s_c,
                    &all_c,
                    &st_c,
                    rt_c.as_ref(),
                    &sec_c,
                    &opts_c,
                )
            })
            .await
            .map_err(|e| err_pack(e.to_string(), false))?
            .map_err(|e| err_pack(e, false))?;
            p.backend = settings.core_backend;
            p.effective_backend = effective;
            p.auto_fallback_reason = fallback_reason.clone();
            singbox_node_tags = tags;
            p
        }
        CoreBackend::Tun2Proxy if needs_tun => {
            if kill_switch_active {
                tun2proxy_bypass_ips = cached_server_ips.to_vec();
            } else {
                tun2proxy_bypass_ips =
                    resolve_server_ips_for_bypass(server, all_servers, true).await;
            }
            if is_canceled() {
                return Err(err_pack("Connection attempt canceled".into(), false));
            }
            let s_c = server.clone();
            let st_c = t2p_settings.clone();
            let rt_c = active_routing.cloned();
            let sec_c = api_secret.clone();
            let bp_c = tun2proxy_bypass_ips.clone();
            let opts_c = gen_opts.clone();
            let ga_c = geo_assets.clone();
            let mut p = tokio::task::spawn_blocking(move || {
                config_gen::tun2proxy::generate_with_bypasses_and_opts(
                    &s_c,
                    &st_c,
                    rt_c.as_ref(),
                    &sec_c,
                    &ga_c,
                    &bp_c,
                    &opts_c,
                )
            })
            .await
            .map_err(|e| err_pack(e.to_string(), false))?
            .map_err(|e| err_pack(e, false))?;
            p.backend = settings.core_backend;
            p.effective_backend = effective;
            p.auto_fallback_reason = fallback_reason.clone();
            p
        }
        _ => {
            let s_c = server.clone();
            let st_c = settings.clone();
            let rt_c = routing.cloned();
            let sec_c = api_secret.clone();
            let ad_c = asset_dir.clone();
            let opts_c = gen_opts.clone();
            tokio::task::spawn_blocking(move || {
                config_gen::generate_config_with_options(
                    &s_c,
                    &st_c,
                    rt_c.as_ref(),
                    &sec_c,
                    ad_c.as_deref(),
                    &opts_c,
                )
            })
            .await
            .map_err(|e| err_pack(e.to_string(), false))?
            .map_err(|e| err_pack(e, false))?
        }
    };

    if is_canceled() {
        return Err(err_pack("Connection attempt canceled".into(), false));
    }

    for w in &preview.warnings {
        push_log(app, logs, "warn", "prism", w.clone());
    }

    let socks_port = settings.effective_socks_port();
    let http_port = settings.effective_http_port();
    let listen_addr = settings.effective_listen_addr();

    if settings.transport_mode.has_proxy() || effective == CoreBackend::Tun2Proxy {
        check_port_available(listen_addr, socks_port, "SOCKS5 / Mixed")
            .map_err(|e| err_pack(e, false))?;
        if (effective == CoreBackend::Xray
            || (effective == CoreBackend::Tun2Proxy
                && config_gen::tun2proxy::paired_proxy_backend(server) == CoreBackend::Xray))
            && settings.tunnel.http.enabled
            && settings.transport_mode.has_proxy()
        {
            check_port_available(listen_addr, http_port, "HTTP").map_err(|e| err_pack(e, false))?;
        }
    }

    let runtime_dir = data_dir.join("runtime");
    storage::ensure_private_dir(&runtime_dir)
        .map_err(|e| err_pack(format!("create runtime dir: {}", e), false))?;

    let mut spawned: Vec<RunningProcess> = Vec::new();
    let mut bg_tasks: Vec<JoinHandle<()>> = Vec::new();
    let mut use_clash_api = false;
    let mut singbox_session: Option<ActiveSingBoxSelectorSession> = None;
    let mut tun2proxy_session: Option<ActiveTun2ProxySession> = None;
    let clash_port = settings.clash_api_port;

    let xray_envs = |dir: &Option<PathBuf>| -> Vec<(&'static str, String)> {
        match dir {
            Some(d) => vec![("XRAY_LOCATION_ASSET", d.to_string_lossy().to_string())],
            None => Vec::new(),
        }
    };

    match effective {
        CoreBackend::SingBox => {
            let bin = resolve_binary_path(CoreBackend::SingBox, data_dir, &settings.custom_core_paths)
                .ok_or_else(|| err_pack(missing_binary_message(CoreBackend::SingBox), false))?;
            if needs_tun {
                let (ok, hint) = check_tun_privilege(Some(&bin));
                if !ok {
                    return Err(err_pack(hint, true));
                }
            }
            let cfg_path = runtime_dir.join("sing-box.json");
            storage::write_private_file(&cfg_path, preview.primary_config.as_bytes())
                .map_err(|e| err_pack(format!("write sing-box.json: {}", e), false))?;
            let args = vec![
                "run".into(),
                "--disable-color".into(),
                "-c".into(),
                cfg_path.to_string_lossy().to_string(),
            ];
            push_log(app, logs, "info", "prism", format!("Starting sing-box: {}", bin.display()));
            let mut proc_item = spawn_child(&bin, &args, &runtime_dir, ProcessRole::Primary, "sing-box", &[])
                .map_err(|e| err_pack(e, false))?;
            let tail = Arc::new(StdMutex::new(Vec::new()));
            attach_log_readers(&mut proc_item, app, logs, tail.clone());

            let wait_res = if settings.transport_mode.has_proxy() {
                tokio::select! {
                    r = wait_for_port_or_exit(&mut proc_item, socks_port, Duration::from_secs(5), &tail) => r,
                    _ = cancel_notify.notified(), if !is_canceled() => Err("Connection attempt canceled".into()),
                }
            } else {
                tokio::select! {
                    _ = tokio::time::sleep(Duration::from_millis(400)) => {
                        match proc_item.child.try_wait() {
                            Ok(Some(st)) => {
                                tokio::time::sleep(Duration::from_millis(80)).await;
                                Err(format_exit_error(&proc_item.name, &st.to_string(), &tail))
                            }
                            _ => Ok(()),
                        }
                    }
                    _ = cancel_notify.notified(), if !is_canceled() => Err("Connection attempt canceled".into()),
                }
            };
            spawned.push(proc_item);
            if is_canceled() {
                kill_spawned(&mut spawned, &mut bg_tasks).await;
                return Err(err_pack("Connection attempt canceled".into(), false));
            }
            if let Err(e) = wait_res {
                kill_spawned(&mut spawned, &mut bg_tasks).await;
                return Err(err_pack(e, false));
            }
            use_clash_api = true;
            if !singbox_node_tags.is_empty() {
                singbox_session = Some(ActiveSingBoxSelectorSession {
                    clash_port,
                    api_secret: api_secret.clone(),
                    node_tags: singbox_node_tags,
                    settings_fingerprint: singbox_settings_fingerprint(settings, routing),
                });
            }
        }
        CoreBackend::Xray => {
            let bin = xray_bin
                .clone()
                .ok_or_else(|| err_pack(missing_binary_message(CoreBackend::Xray), false))?;
            if needs_tun {
                let (ok, hint) = check_tun_privilege(Some(&bin));
                if !ok {
                    return Err(err_pack(hint, true));
                }
            }
            let cfg_path = runtime_dir.join("xray.json");
            storage::write_private_file(&cfg_path, preview.primary_config.as_bytes())
                .map_err(|e| err_pack(format!("write xray.json: {}", e), false))?;
            let args = vec!["run".into(), "-c".into(), cfg_path.to_string_lossy().to_string()];
            push_log(app, logs, "info", "prism", format!("Starting xray: {}", bin.display()));
            let envs = xray_envs(&asset_dir);
            let mut proc_item = spawn_child(&bin, &args, &runtime_dir, ProcessRole::Primary, "xray", &envs)
                .map_err(|e| err_pack(e, false))?;
            let tail = Arc::new(StdMutex::new(Vec::new()));
            attach_log_readers(&mut proc_item, app, logs, tail.clone());

            let wait_res = if settings.transport_mode.has_proxy() {
                tokio::select! {
                    r = wait_for_port_or_exit(&mut proc_item, socks_port, Duration::from_secs(5), &tail) => r,
                    _ = cancel_notify.notified(), if !is_canceled() => Err("Connection attempt canceled".into()),
                }
            } else {
                tokio::select! {
                    _ = tokio::time::sleep(Duration::from_millis(450)) => {
                        match proc_item.child.try_wait() {
                            Ok(Some(st)) => {
                                tokio::time::sleep(Duration::from_millis(80)).await;
                                Err(format_exit_error(&proc_item.name, &st.to_string(), &tail))
                            }
                            _ => Ok(()),
                        }
                    }
                    _ = cancel_notify.notified(), if !is_canceled() => Err("Connection attempt canceled".into()),
                }
            };
            spawned.push(proc_item);
            if is_canceled() {
                kill_spawned(&mut spawned, &mut bg_tasks).await;
                return Err(err_pack("Connection attempt canceled".into(), false));
            }
            if let Err(e) = wait_res {
                kill_spawned(&mut spawned, &mut bg_tasks).await;
                return Err(err_pack(e, false));
            }
        }
        CoreBackend::Tun2Proxy => {
            let proxy_backend = config_gen::tun2proxy::paired_proxy_backend(server);
            let proxy_bin = resolve_binary_path(proxy_backend, data_dir, &settings.custom_core_paths)
                .ok_or_else(|| err_pack(missing_binary_message(proxy_backend), false))?;

            let t2p_bin = if needs_tun {
                let b = resolve_binary_path(CoreBackend::Tun2Proxy, data_dir, &settings.custom_core_paths)
                    .ok_or_else(|| err_pack(missing_binary_message(CoreBackend::Tun2Proxy), false))?;
                let (ok, hint) = check_tun_privilege(Some(&b));
                if !ok {
                    return Err(err_pack(hint, true));
                }
                Some(b)
            } else {
                None
            };

            let proxy_cfg_text = preview.secondary_config.as_deref().unwrap_or(&preview.primary_config);
            let proxy_cfg_name = preview.secondary_name.as_deref().unwrap_or(&preview.primary_name);
            let proxy_cfg_path = runtime_dir.join(proxy_cfg_name);
            storage::write_private_file(&proxy_cfg_path, proxy_cfg_text.as_bytes())
                .map_err(|e| err_pack(format!("write {}: {}", proxy_cfg_name, e), false))?;
            let mut proxy_args = vec!["run".into()];
            if proxy_backend == CoreBackend::SingBox {
                proxy_args.push("--disable-color".into());
            }
            proxy_args.push("-c".into());
            proxy_args.push(proxy_cfg_path.to_string_lossy().to_string());

            let envs = if proxy_backend == CoreBackend::Xray {
                xray_envs(&asset_dir)
            } else {
                Vec::new()
            };
            push_log(
                app,
                logs,
                "info",
                "prism",
                format!("Starting paired {} proxy: {}", proxy_backend.label(), proxy_bin.display()),
            );
            let mut proxy_proc = spawn_child(
                &proxy_bin,
                &proxy_args,
                &runtime_dir,
                ProcessRole::PairedProxy,
                proxy_backend.label(),
                &envs,
            )
            .map_err(|e| err_pack(e, false))?;
            let proxy_tail = Arc::new(StdMutex::new(Vec::new()));
            attach_log_readers(&mut proxy_proc, app, logs, proxy_tail.clone());

            let ready = tokio::select! {
                r = wait_for_port_or_exit(&mut proxy_proc, socks_port, Duration::from_secs(5), &proxy_tail) => r,
                _ = cancel_notify.notified(), if !is_canceled() => Err("Connection attempt canceled".into()),
            };
            spawned.push(proxy_proc);
            if is_canceled() {
                kill_spawned(&mut spawned, &mut bg_tasks).await;
                return Err(err_pack("Connection attempt canceled".into(), false));
            }
            if let Err(e) = ready {
                kill_spawned(&mut spawned, &mut bg_tasks).await;
                return Err(err_pack(e, false));
            }
            if !needs_tun && proxy_backend == CoreBackend::SingBox {
                use_clash_api = true;
            }

            if let Some(t2p_path) = t2p_bin {
                let mut final_cli_args = preview.cli_args.clone();
                if kill_switch_active && !config_gen::is_ip(&server.address) {
                    let resolved_via_proxy = tokio::select! {
                        r = resolve_host_via_paired_proxy_doh(&server.address, socks_port, t2p_settings) => r,
                        _ = cancel_notify.notified(), if !is_canceled() => {
                            kill_spawned(&mut spawned, &mut bg_tasks).await;
                            return Err(err_pack("Connection attempt canceled".into(), false));
                        }
                    };
                    if is_canceled() {
                        kill_spawned(&mut spawned, &mut bg_tasks).await;
                        return Err(err_pack("Connection attempt canceled".into(), false));
                    }
                    let mut effective_bypasses: Vec<String> = Vec::new();
                    for ip in resolved_via_proxy.iter().chain(cached_server_ips.iter()) {
                        if config_gen::is_ip(ip)
                            && !config_gen::is_private_or_loopback_ip(ip)
                            && !effective_bypasses.iter().any(|x| x == ip)
                        {
                            effective_bypasses.push(ip.clone());
                        }
                    }
                    for srv in all_servers {
                        let a = srv.address.trim();
                        if !a.is_empty()
                            && config_gen::is_ip(a)
                            && !config_gen::is_private_or_loopback_ip(a)
                            && !effective_bypasses.iter().any(|x| x == a)
                        {
                            effective_bypasses.push(a.to_string());
                        }
                    }
                    if let Ok(rebuilt) = config_gen::tun2proxy::generate_with_bypasses_and_opts(
                        server,
                        t2p_settings,
                        active_routing,
                        &api_secret,
                        &geo_assets,
                        &effective_bypasses,
                        &gen_opts,
                    ) {
                        final_cli_args = rebuilt.cli_args;
                        tun2proxy_bypass_ips = if !resolved_via_proxy.is_empty() {
                            resolved_via_proxy
                        } else {
                            effective_bypasses
                        };
                    }
                }

                push_log(
                    app,
                    logs,
                    "info",
                    "prism",
                    format!(
                        "Starting tun2proxy: {} {}",
                        t2p_path.display(),
                        redact_cli_args(&final_cli_args)
                    ),
                );
                let mut t2p_proc = match spawn_child(
                    &t2p_path,
                    &final_cli_args,
                    &runtime_dir,
                    ProcessRole::TunWrapper,
                    "tun2proxy",
                    &[],
                ) {
                    Ok(p) => p,
                    Err(e) => {
                        kill_spawned(&mut spawned, &mut bg_tasks).await;
                        return Err(err_pack(e, false));
                    }
                };
                let t2p_tail = Arc::new(StdMutex::new(Vec::new()));
                attach_log_readers(&mut t2p_proc, app, logs, t2p_tail.clone());
                tokio::select! {
                    _ = tokio::time::sleep(Duration::from_millis(350)) => {}
                    _ = cancel_notify.notified(), if !is_canceled() => {
                        spawned.push(t2p_proc);
                        kill_spawned(&mut spawned, &mut bg_tasks).await;
                        return Err(err_pack("Connection attempt canceled".into(), false));
                    }
                }
                if let Ok(Some(st)) = t2p_proc.child.try_wait() {
                    tokio::time::sleep(Duration::from_millis(80)).await;
                    let msg = format_exit_error(&t2p_proc.name, &st.to_string(), &t2p_tail);
                    spawned.push(t2p_proc);
                    kill_spawned(&mut spawned, &mut bg_tasks).await;
                    return Err(err_pack(msg, false));
                }
                spawned.push(t2p_proc);

                let mut bypass_set: HashSet<String> = tun2proxy_bypass_ips.iter().cloned().collect();
                for cached in cached_server_ips {
                    if config_gen::is_ip(cached) {
                        bypass_set.insert(cached.clone());
                    }
                }
                if !kill_switch_active {
                    let fb = config_gen::resolve_host_ip(&server.address, server.port);
                    if config_gen::is_ip(&fb) {
                        bypass_set.insert(fb);
                    }
                }
                tun2proxy_session = Some(ActiveTun2ProxySession {
                    proxy_url: config_gen::tun2proxy::build_proxy_url(t2p_settings),
                    socks_port,
                    listen_addr: listen_addr.to_string(),
                    socks_auth: t2p_socks_auth.clone(),
                    preferred_ip_type: t2p_settings.tunnel.preferred_ip_type.clone(),
                    excluded_routes: t2p_settings.advanced.excluded_routes.clone(),
                    bypass_ips: bypass_set,
                });
            }
        }
    }

    if is_canceled() {
        kill_spawned(&mut spawned, &mut bg_tasks).await;
        return Err(err_pack("Connection attempt canceled".into(), false));
    }

    let last_resolved_server_ips = tun2proxy_bypass_ips
        .into_iter()
        .filter(|ip| config_gen::is_ip(ip) && !config_gen::is_private_or_loopback_ip(ip))
        .take(8)
        .collect();
    let connection = ConnectionInfo {
        status: ConnectionStatus::Connected,
        server_id: Some(server.id.clone()),
        server_name: Some(server.name.clone()),
        server_tag: Some(server.protocol_tag()),
        smart_select: settings.smart_select,
        mode: settings.transport_mode,
        backend: settings.core_backend,
        effective_backend: effective,
        auto_fallback_reason: fallback_reason.clone(),
        needs_tun_privilege: false,
        error: None,
        connected_at: Some(now_ms()),
    };

    Ok(StartedConnection {
        effective,
        fallback_reason,
        processes: spawned,
        api_secret,
        use_clash_api,
        clash_port,
        needs_tun,
        tun2proxy_session,
        singbox_session,
        core_has_fwmark: linux_fwmark.is_some(),
        last_resolved_server_ips,
        connection,
    })
}

pub async fn stop_connection(app: &AppHandle, data_dir: &Path, runtime: &mut CoreRuntime) {
    stop_processes_only(app, data_dir, runtime).await;
    runtime.connection.status = ConnectionStatus::Disconnected;
    runtime.connection.error = None;
    runtime.connection.needs_tun_privilege = false;
    runtime.connection.connected_at = None;
    let _ = app.emit(
        "traffic-tick",
        TrafficTick { up_bps: 0, down_bps: 0, total_up: 0, total_down: 0, timestamp_ms: now_ms() },
    );
}

async fn stop_processes_opt(app: Option<&AppHandle>, data_dir: &Path, runtime: &mut CoreRuntime) {
    if !runtime.processes.is_empty() {
        push_log_opt(app, &runtime.logs, "info", "prism", "Stopping core process(es)…".into());
    }
    runtime.tun2proxy_session = None;
    runtime.singbox_session = None;
    runtime.core_has_fwmark = false;
    kill_spawned(&mut runtime.processes, &mut runtime.tasks).await;
    storage::clear_core_pids(data_dir);
}

pub async fn stop_processes_only(app: &AppHandle, data_dir: &Path, runtime: &mut CoreRuntime) {
    stop_processes_opt(Some(app), data_dir, runtime).await;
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
                if buf.len() > 64 * 1024 && !buf.contains('\n') {
                    buf.clear();
                    break;
                }
                while let Some(idx) = buf.find('\n') {
                    let line = buf[..idx].trim().to_string();
                    buf.drain(..=idx);
                    if line.is_empty() { continue; }
                    if let Ok(v) = serde_json::from_str::<serde_json::Value>(&line) {
                        let up = v.get("up").and_then(|x| x.as_u64()).unwrap_or(0);
                        let down = v.get("down").and_then(|x| x.as_u64()).unwrap_or(0);
                        total_up = total_up.saturating_add(up);
                        total_down = total_down.saturating_add(down);
                        let _ = app.emit(
                            "traffic-tick",
                            TrafficTick { up_bps: up, down_bps: down, total_up, total_down, timestamp_ms: now_ms() },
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
        let Some((name, rest)) = line.split_once(':') else { continue };
        if name.trim() != iface { continue; }
        let cols: Vec<&str> = rest.split_whitespace().collect();
        if cols.len() >= 10 {
            let rx = cols[0].parse::<u64>().ok()?;
            let tx = cols[8].parse::<u64>().ok()?;
            return Some((rx, tx));
        }
    }
    None
}

#[cfg(target_os = "windows")]
fn read_windows_tun_bytes(iface: &str) -> Option<(u64, u64)> {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::ERROR_SUCCESS;
    use windows_sys::Win32::NetworkManagement::IpHelper::{
        ConvertInterfaceAliasToLuid, GetIfEntry2, MIB_IF_ROW2,
    };
    use windows_sys::Win32::NetworkManagement::Ndis::NET_LUID_LH;

    let alias_w: Vec<u16> = OsStr::new(iface)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let mut luid: NET_LUID_LH = unsafe { std::mem::zeroed() };
    let err = unsafe { ConvertInterfaceAliasToLuid(alias_w.as_ptr(), &mut luid) };
    if err != ERROR_SUCCESS {
        return None;
    }
    let mut row: MIB_IF_ROW2 = unsafe { std::mem::zeroed() };
    row.InterfaceLuid = luid;
    let err2 = unsafe { GetIfEntry2(&mut row) };
    if err2 != ERROR_SUCCESS {
        return None;
    }
    Some((row.InOctets, row.OutOctets))
}

#[cfg(target_os = "windows")]
fn spawn_windows_tun_poller(app: AppHandle, iface: String) -> JoinHandle<()> {
    tokio::spawn(async move {
        let mut prev: Option<(u64, u64)> = None;
        let mut base: Option<(u64, u64)> = None;
        loop {
            if let Some((rx, tx)) = read_windows_tun_bytes(&iface) {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_ansi_csi_and_osc() {
        let raw = "\x1b[31mERROR\x1b[0m[0000] \x1b[1;33mwarn\x1b[0m message\x1b]0;title\x07!\r\n";
        assert_eq!(strip_ansi(raw), "ERROR[0000] warn message!\n");
    }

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
        let about = get_system_about_info(&tmp, None, cores);
        assert_eq!(about.hwid.len(), 32);
        assert!(about.hwid.chars().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()));
        assert!(!about.os_pretty.is_empty());
    }

    #[tokio::test]
    async fn wait_for_port_aborts_on_early_exit_with_captured_stdout() {
        let mut proc_item = spawn_child(
            Path::new("/bin/sh"),
            &["-c".into(), "echo 'Failed to start: missing geoip.dat'; exit 23".into()],
            Path::new("/tmp"),
            ProcessRole::Primary,
            "xray-test",
            &[],
        )
        .unwrap();
        let tail = Arc::new(StdMutex::new(Vec::new()));
        // Capture stdout directly into tail (no AppHandle needed in unit test).
        let stdout = proc_item.child.stdout.take().unwrap();
        let t2 = tail.clone();
        let reader = tokio::spawn(async move {
            let mut lines = BufReader::new(stdout).lines();
            while let Ok(Some(l)) = lines.next_line().await {
                record_tail(&t2, &strip_ansi(&l));
            }
        });
        let err = wait_for_port_or_exit(&mut proc_item, 59999, Duration::from_secs(2), &tail)
            .await
            .unwrap_err();
        let _ = reader.await;
        assert!(err.contains("23"), "unexpected err: {}", err);
        assert!(err.contains("missing geoip.dat"), "stdout not captured: {}", err);
    }

    fn free_local_port() -> u16 {
        let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        drop(listener);
        port
    }

    #[cfg(debug_assertions)]
    #[test]
    fn dev_resolves_manifest_binaries_so_setcap_survives_rebuild() {
        let tmp = std::env::temp_dir().join(format!("prism-devbin-{}", uuid::Uuid::new_v4()));
        let expected_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("binaries");
        for backend in CoreBackend::ALL {
            let (path, src) = resolve_binary_with_source(backend, &tmp, &HashMap::new()).unwrap();
            assert_eq!(src, "bundled");
            assert_eq!(
                path.parent().unwrap(),
                expected_dir.as_path(),
                "{} resolved to {} instead of manifest binaries/",
                backend.label(),
                path.display()
            );
        }
    }

    #[tokio::test]
    async fn singbox_clash_api_hot_switch_keeps_same_pid_live() {
        let bin = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("binaries/sing-box-x86_64-unknown-linux-gnu");
        if !bin.is_file() {
            return;
        }
        let n1 = crate::parser::parse_uri("trojan://pw1@198.51.100.11:443?security=tls&sni=example.com#N1", None).unwrap();
        let n2 = crate::parser::parse_uri("trojan://pw2@198.51.100.12:443?security=tls&sni=example.com#N2", None).unwrap();
        let socks_port = free_local_port();
        let clash_port = free_local_port();
        let mut settings = AppSettings::default();
        settings.transport_mode = TransportMode::ProxyOnly;
        settings.core_backend = CoreBackend::SingBox;
        settings.mixed_port = socks_port;
        settings.tunnel.socks.port = socks_port;
        settings.clash_api_port = clash_port;

        let secret = "hotsecret";
        let (preview, node_tags) =
            config_gen::singbox::generate_with_pool(&n1, &[n1.clone(), n2.clone()], &settings, None, secret).unwrap();
        assert_eq!(node_tags.len(), 2);
        let tag2 = node_tags.get(&n2.id).unwrap().clone();

        let dir = std::env::temp_dir().join(format!("prism-sb-hot-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let cfg_path = dir.join("sing-box.json");
        std::fs::write(&cfg_path, &preview.primary_config).unwrap();

        let mut proc_item = spawn_child(
            &bin,
            &["run".into(), "--disable-color".into(), "-c".into(), cfg_path.to_string_lossy().to_string()],
            &dir,
            ProcessRole::Primary,
            "sing-box",
            &[],
        )
        .unwrap();
        let orig_pid = proc_item.pid;
        let tail = Arc::new(StdMutex::new(Vec::new()));
        let logs = Arc::new(StdMutex::new(VecDeque::new()));
        attach_log_readers_opt(&mut proc_item, None, &logs, tail.clone());
        let ready = wait_for_port_or_exit(&mut proc_item, socks_port, Duration::from_secs(5), &tail).await;
        if let Err(e) = ready {
            kill_process(proc_item).await;
            let _ = std::fs::remove_dir_all(&dir);
            panic!("sing-box failed to start: {}", e);
        }

        let switch_res = hot_switch_singbox_via_clash_api(clash_port, secret, &tag2).await;
        let client = reqwest::Client::builder().no_proxy().timeout(Duration::from_secs(3)).build().unwrap();
        let state_json: serde_json::Value = client
            .get(format!("http://127.0.0.1:{}/proxies/proxy", clash_port))
            .bearer_auth(secret)
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        let still_alive = proc_item.child.try_wait().unwrap().is_none();
        let same_pid = proc_item.pid == orig_pid;

        kill_process(proc_item).await;
        let _ = std::fs::remove_dir_all(&dir);

        assert!(switch_res.is_ok(), "hot switch failed: {:?}", switch_res);
        assert!(still_alive && same_pid, "sing-box PID changed or exited");
        assert_eq!(state_json["now"].as_str(), Some(tag2.as_str()), "unexpected proxy state: {}", state_json);
    }

    #[tokio::test]
    async fn tun2proxy_hot_swap_replaces_only_paired_proxy() {
        let valid_key = "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA";
        let s1 = crate::parser::parse_uri(
            &format!(
                "vless://11111111-1111-1111-1111-111111111111@198.51.100.21:443?security=reality&pbk={}&sid=ab&type=xhttp&path=%2Fx#X1",
                valid_key
            ),
            None,
        )
        .unwrap();
        let s2 = crate::parser::parse_uri(
            &format!(
                "vless://22222222-2222-2222-2222-222222222222@198.51.100.22:443?security=reality&pbk={}&sid=cd&type=xhttp&path=%2Fy#X2",
                valid_key
            ),
            None,
        )
        .unwrap();
        let xray_bin = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("binaries/xray-x86_64-unknown-linux-gnu");
        if !xray_bin.is_file() {
            return;
        }

        let socks_port = free_local_port();
        let http_port = free_local_port();
        let mut settings = AppSettings::default();
        settings.core_backend = CoreBackend::Tun2Proxy;
        settings.transport_mode = TransportMode::TunProxy;
        settings.mixed_port = socks_port;
        settings.http_port = http_port;
        settings.tunnel.socks.port = socks_port;
        settings.tunnel.http.port = http_port;
        settings.tunnel.http.enabled = false;
        settings.routing_enabled = false;

        let dir = std::env::temp_dir().join(format!("prism-t2p-hot-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(dir.join("runtime")).unwrap();

        let p1 = config_gen::tun2proxy::generate_with_bypasses(&s1, &settings, None, "sec", &config_gen::XrayGeoAssets::none(), &[]).unwrap();
        let cfg1 = dir.join("runtime").join("xray.json");
        std::fs::write(&cfg1, p1.secondary_config.as_deref().unwrap()).unwrap();

        let mut proxy_proc = spawn_child(
            &xray_bin,
            &["run".into(), "-c".into(), cfg1.to_string_lossy().to_string()],
            &dir.join("runtime"),
            ProcessRole::PairedProxy,
            "xray",
            &[],
        )
        .unwrap();
        let orig_proxy_pid = proxy_proc.pid;
        let logs = Arc::new(StdMutex::new(VecDeque::new()));
        let tail = Arc::new(StdMutex::new(Vec::new()));
        attach_log_readers_opt(&mut proxy_proc, None, &logs, tail.clone());
        wait_for_port_or_exit(&mut proxy_proc, socks_port, Duration::from_secs(5), &tail)
            .await
            .expect("initial paired xray ready");

        let wrapper_proc = spawn_child(
            Path::new("/bin/sleep"),
            &["30".into()],
            &dir,
            ProcessRole::TunWrapper,
            "tun2proxy",
            &[],
        )
        .unwrap();
        let orig_wrapper_pid = wrapper_proc.pid;

        let mut bypass_ips = HashSet::new();
        bypass_ips.insert("198.51.100.21".into());
        bypass_ips.insert("198.51.100.22".into());

        let (t2p_settings, t2p_auth) = apply_tun2proxy_session_auth(&settings, None);
        let mut rt = CoreRuntime {
            connection: ConnectionInfo {
                status: ConnectionStatus::Connected,
                server_id: Some(s1.id.clone()),
                server_name: Some(s1.name.clone()),
                server_tag: Some(s1.protocol_tag()),
                smart_select: false,
                mode: TransportMode::TunProxy,
                backend: CoreBackend::Tun2Proxy,
                effective_backend: CoreBackend::Tun2Proxy,
                auto_fallback_reason: None,
                needs_tun_privilege: false,
                error: None,
                connected_at: Some(now_ms()),
            },
            processes: vec![proxy_proc, wrapper_proc],
            tasks: Vec::new(),
            logs,
            api_secret: "sec".into(),
            tun2proxy_session: Some(ActiveTun2ProxySession {
                proxy_url: config_gen::tun2proxy::build_proxy_url(&t2p_settings),
                socks_port,
                listen_addr: "127.0.0.1".into(),
                socks_auth: t2p_auth,
                preferred_ip_type: settings.tunnel.preferred_ip_type.clone(),
                excluded_routes: settings.advanced.excluded_routes.clone(),
                bypass_ips,
            }),
            singbox_session: None,
            core_has_fwmark: false,
            last_resolved_server_ips: Vec::new(),
        };

        let swapped = hot_swap_paired_proxy_inner(None, &dir, &s2, &settings, None, &mut rt, true)
            .await
            .expect("hot swap succeeds");
        let wrapper_after = rt.processes.iter_mut().find(|p| p.role == ProcessRole::TunWrapper).unwrap();
        let wrapper_pid_after = wrapper_after.pid;
        let wrapper_alive = wrapper_after.child.try_wait().unwrap().is_none();

        let proxy_after = rt.processes.iter_mut().find(|p| p.role == ProcessRole::PairedProxy).unwrap();
        let proxy_pid_after = proxy_after.pid;
        let proxy_alive = proxy_after.child.try_wait().unwrap().is_none();
        let server_after = rt.connection.server_id.clone();

        stop_processes_opt(None, &dir, &mut rt).await;
        let _ = std::fs::remove_dir_all(&dir);

        assert!(swapped);
        assert_eq!(wrapper_pid_after, orig_wrapper_pid, "tun2proxy wrapper PID must stay identical");
        assert!(wrapper_alive, "tun2proxy wrapper must stay alive");
        assert_ne!(proxy_pid_after, orig_proxy_pid, "paired proxy PID must be replaced");
        assert!(proxy_alive, "new paired proxy must be alive and listening");
        assert_eq!(server_after.as_deref(), Some(s2.id.as_str()));
    }

    #[test]
    fn windows_tasklist_matching_verifies_core_image_name() {
        assert!(windows_tasklist_matches_expected(
            "\"sing-box.exe\",\"1234\",\"Console\",\"1\",\"20,000 K\"\r\n",
            "sing-box"
        ));
        assert!(windows_tasklist_matches_expected(
            "\"xray.exe\",\"5678\",\"Console\",\"1\",\"10,000 K\"",
            "xray"
        ));
        assert!(windows_tasklist_matches_expected(
            "\"tun2proxy-x86_64-pc-windows-msvc.exe\",\"999\",\"Console\",\"1\",\"5,000 K\"",
            "tun2proxy"
        ));
        assert!(!windows_tasklist_matches_expected(
            "\"notepad.exe\",\"1234\",\"Console\",\"1\",\"20,000 K\"",
            "sing-box"
        ));
        assert!(!windows_tasklist_matches_expected(
            "\"xray.exe\",\"1234\",\"Console\",\"1\",\"20,000 K\"",
            "sing-box"
        ));
        assert!(!windows_tasklist_matches_expected(
            "INFO: No tasks are running which match the specified criteria.",
            "xray"
        ));
    }

    #[test]
    fn bundled_only_mode_ignores_custom_and_downloaded_binaries() {
        let dir = std::env::temp_dir().join(format!("prism-elev-{}", uuid::Uuid::new_v4()));
        let cores_dir = dir.join("cores");
        std::fs::create_dir_all(&cores_dir).unwrap();
        let custom_bin = dir.join("evil-sing-box");
        let dl_bin = cores_dir.join(exe_suffix("sing-box"));
        std::fs::write(&custom_bin, b"evil").unwrap();
        std::fs::write(&dl_bin, b"evil").unwrap();

        let mut custom = HashMap::new();
        custom.insert(CoreBackend::SingBox, custom_bin.to_string_lossy().to_string());

        let normal = resolve_binary_with_source_inner(CoreBackend::SingBox, &dir, &custom, false).unwrap();
        assert_eq!(normal.1, "custom");

        let bundled = resolve_binary_with_source_inner(CoreBackend::SingBox, &dir, &custom, true).unwrap();
        assert_eq!(bundled.1, "bundled");
        assert_ne!(bundled.0, custom_bin);
        assert_ne!(bundled.0, dl_bin);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn redact_cli_args_masks_proxy_passwords_only() {
        let args = vec![
            "--setup".into(),
            "--proxy".into(),
            "socks5://prism:s3cr3tP%40ss@127.0.0.1:10808".into(),
            "--tun".into(),
            "prism0".into(),
        ];
        let redacted = redact_cli_args(&args);
        assert_eq!(
            redacted,
            "--setup --proxy socks5://prism:***@127.0.0.1:10808 --tun prism0"
        );
        assert!(!redacted.contains("s3cr3t"));
    }

    #[tokio::test]
    async fn resolve_server_ips_for_bypass_skips_inactive_domains() {
        let active = crate::parser::parse_uri(
            "trojan://pw@198.51.100.10:443?security=tls&sni=example.com#Active",
            None,
        )
        .unwrap();
        let inactive_ip = crate::parser::parse_uri(
            "trojan://pw@203.0.113.20:443?security=tls&sni=example.com#InactiveIP",
            None,
        )
        .unwrap();
        let inactive_dom = crate::parser::parse_uri(
            "trojan://pw@should-not-resolve.invalid:443?security=tls&sni=example.com#InactiveDom",
            None,
        )
        .unwrap();
        let ips = resolve_server_ips_for_bypass(
            &active,
            &[active.clone(), inactive_ip, inactive_dom],
            true,
        )
        .await;
        assert!(ips.contains(&"198.51.100.10".to_string()));
        assert!(ips.contains(&"203.0.113.20".to_string()));
        assert_eq!(ips.len(), 2);
    }

    #[test]
    fn linux_exe_name_matches_expected_enforces_allowlist() {
        assert!(linux_exe_name_matches_expected("xray", "xray"));
        assert!(linux_exe_name_matches_expected("xray-x86_64-unknown-linux-gnu", "xray"));
        assert!(linux_exe_name_matches_expected("sing-box (deleted)", "sing-box"));
        assert!(linux_exe_name_matches_expected("tun2proxy-bin", "tun2proxy"));
        assert!(!linux_exe_name_matches_expected("xray", ""));
        assert!(!linux_exe_name_matches_expected("firefox", "xray"));
        assert!(!linux_exe_name_matches_expected("my-xray-wrapper", "xray"));
        assert!(!linux_exe_name_matches_expected("systemd", "sing-box"));
    }

    #[test]
    fn escapes_linux_desktop_exec_arg() {
        assert_eq!(
            escape_desktop_exec_arg("/opt/My \"App\"/$100%`test`\\bin"),
            "\"/opt/My \\\"App\\\"/\\$100%%\\`test\\`\\\\bin\""
        );
    }
}
