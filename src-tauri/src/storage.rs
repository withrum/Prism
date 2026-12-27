//! Atomic, mutex-serialized persistence for `state.json` and core PID tracking (`core.pid`).

use crate::models::{
    KillSwitchMode, PersistedState, ProtocolConfig, ProtocolKind, RoutingProfile,
};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

pub fn ensure_private_dir(path: &Path) -> std::io::Result<()> {
    match fs::symlink_metadata(path) {
        Ok(meta) => {
            if meta.file_type().is_symlink() {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::PermissionDenied,
                    format!("refusing to use symlink directory: {}", path.display()),
                ));
            }
            if !meta.is_dir() {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::AlreadyExists,
                    format!("path exists and is not a directory: {}", path.display()),
                ));
            }
            #[cfg(unix)]
            {
                use std::os::unix::fs::MetadataExt;
                if meta.uid() != unsafe { libc::geteuid() } {
                    return Err(std::io::Error::new(
                        std::io::ErrorKind::PermissionDenied,
                        format!("directory is owned by another user: {}", path.display()),
                    ));
                }
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            fs::create_dir_all(path)?;
        }
        Err(e) => return Err(e),
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::{MetadataExt, PermissionsExt};
        let meta = fs::symlink_metadata(path)?;
        if meta.file_type().is_symlink() || !meta.is_dir() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                format!("refusing to chmod non-directory or symlink: {}", path.display()),
            ));
        }
        if meta.uid() != unsafe { libc::geteuid() } {
            return Err(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                format!("directory is owned by another user: {}", path.display()),
            ));
        }
        fs::set_permissions(path, fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

pub fn tighten_file_permissions(path: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::{MetadataExt, PermissionsExt};
        let meta = match fs::symlink_metadata(path) {
            Ok(m) => m,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(e),
        };
        if meta.file_type().is_symlink() || !meta.is_file() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                format!("refusing to chmod symlink or non-regular file: {}", path.display()),
            ));
        }
        if meta.uid() != unsafe { libc::geteuid() } {
            return Err(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                format!("file is owned by another user: {}", path.display()),
            ));
        }
        fs::set_permissions(path, fs::Permissions::from_mode(0o600))?;
    }
    #[cfg(not(unix))]
    let _ = path;
    Ok(())
}

pub fn write_private_file(path: &Path, data: &[u8]) -> std::io::Result<()> {
    if let Ok(meta) = fs::symlink_metadata(path) {
        if meta.file_type().is_symlink() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                format!("refusing to write through symlink: {}", path.display()),
            ));
        }
    }
    let mut opts = OpenOptions::new();
    opts.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600).custom_flags(libc::O_NOFOLLOW);
    }
    let mut f = opts.open(path)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        f.set_permissions(fs::Permissions::from_mode(0o600))?;
    }
    f.write_all(data)?;
    f.flush()?;
    f.sync_all()?;
    Ok(())
}

static STATE_WRITE_LOCK: OnceLock<Mutex<()>> = OnceLock::new();
static TMP_SEQ: AtomicU64 = AtomicU64::new(1);

fn write_lock() -> &'static Mutex<()> {
    STATE_WRITE_LOCK.get_or_init(|| Mutex::new(()))
}

pub fn state_path(data_dir: &Path) -> PathBuf {
    data_dir.join("state.json")
}

pub fn pid_path(data_dir: &Path) -> PathBuf {
    data_dir.join("core.pid")
}

pub fn killswitch_state_path(data_dir: &Path) -> PathBuf {
    data_dir.join("killswitch.json")
}

#[cfg(target_os = "linux")]
pub fn linux_home_from_passwd() -> Option<PathBuf> {
    let mut buf_size: usize = 1024;
    loop {
        let mut pwd = std::mem::MaybeUninit::<libc::passwd>::uninit();
        let mut buf = vec![0u8; buf_size];
        let mut result: *mut libc::passwd = std::ptr::null_mut();
        let rc = unsafe {
            libc::getpwuid_r(
                libc::geteuid(),
                pwd.as_mut_ptr(),
                buf.as_mut_ptr() as *mut libc::c_char,
                buf.len(),
                &mut result,
            )
        };
        if rc == 0 {
            if result.is_null() {
                return None;
            }
            let dir_ptr = unsafe { (*result).pw_dir };
            if dir_ptr.is_null() {
                return None;
            }
            let dir = unsafe { std::ffi::CStr::from_ptr(dir_ptr) }
                .to_string_lossy()
                .into_owned();
            if dir.is_empty() {
                return None;
            }
            return Some(PathBuf::from(dir));
        }
        if rc == libc::ERANGE && buf_size < 65536 {
            buf_size = (buf_size * 2).min(65536);
            continue;
        }
        return None;
    }
}

/// Match Tauri's `app_data_dir()` for identifier `dev.prism.vpn` when running headless CLI flags.
pub fn resolve_default_data_dir() -> PathBuf {
    #[cfg(target_os = "linux")]
    {
        if let Some(xdg) = std::env::var_os("XDG_DATA_HOME").filter(|s| !s.is_empty()) {
            return PathBuf::from(xdg).join("dev.prism.vpn");
        }
        if let Some(home) = std::env::var_os("HOME").filter(|s| !s.is_empty()) {
            return PathBuf::from(home).join(".local/share/dev.prism.vpn");
        }
        if let Some(home) = linux_home_from_passwd() {
            return home.join(".local/share/dev.prism.vpn");
        }
        return std::env::temp_dir().join(format!("prism-vpn-{}", unsafe { libc::geteuid() }));
    }
    #[cfg(target_os = "windows")]
    {
        if let Some(appdata) = std::env::var_os("APPDATA").filter(|s| !s.is_empty()) {
            return PathBuf::from(appdata).join("dev.prism.vpn");
        }
    }
    #[cfg(target_os = "macos")]
    {
        if let Some(home) = std::env::var_os("HOME").filter(|s| !s.is_empty()) {
            return PathBuf::from(home).join("Library/Application Support/dev.prism.vpn");
        }
    }
    #[cfg(not(target_os = "linux"))]
    std::env::temp_dir().join("prism-vpn")
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct KillSwitchDiskState {
    pub armed: bool,
    pub armed_mode: KillSwitchMode,
    pub allow_lan: bool,
    pub allow_ipv6_link_local: bool,
    pub persist_on_reboot: bool,
    pub prism_pid: Option<u32>,
    pub armed_at: Option<i64>,
    #[serde(default)]
    pub server_ip_cache: HashMap<String, Vec<String>>,
}

impl Default for KillSwitchDiskState {
    fn default() -> Self {
        KillSwitchDiskState {
            armed: false,
            armed_mode: KillSwitchMode::Off,
            allow_lan: true,
            allow_ipv6_link_local: true,
            persist_on_reboot: true,
            prism_pid: None,
            armed_at: None,
            server_ip_cache: HashMap::new(),
        }
    }
}

pub fn load_killswitch_state(data_dir: &Path) -> KillSwitchDiskState {
    let path = killswitch_state_path(data_dir);
    if path.is_file() {
        let _ = tighten_file_permissions(&path);
    }
    fs::read_to_string(&path)
        .ok()
        .and_then(|raw| serde_json::from_str::<KillSwitchDiskState>(&raw).ok())
        .unwrap_or_default()
}

pub fn save_killswitch_state(data_dir: &Path, state: &KillSwitchDiskState) -> Result<(), String> {
    let _guard = write_lock().lock().unwrap_or_else(|e| e.into_inner());
    ensure_private_dir(data_dir).map_err(|e| format!("create data dir: {}", e))?;
    let path = killswitch_state_path(data_dir);
    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp = data_dir.join(format!("killswitch.json.{}.{}.tmp", std::process::id(), seq));
    let json =
        serde_json::to_vec_pretty(state).map_err(|e| format!("serialize killswitch state: {}", e))?;
    if let Err(e) = write_private_file(&tmp, &json) {
        let _ = fs::remove_file(&tmp);
        return Err(format!("write temp killswitch state: {}", e));
    }
    if let Err(e) = fs::rename(&tmp, &path) {
        let _ = fs::remove_file(&tmp);
        return Err(format!("commit killswitch.json: {}", e));
    }
    Ok(())
}

pub fn clear_killswitch_armed(data_dir: &Path) -> Result<(), String> {
    let mut disk = load_killswitch_state(data_dir);
    disk.armed = false;
    disk.armed_mode = KillSwitchMode::Off;
    disk.prism_pid = None;
    disk.armed_at = None;
    save_killswitch_state(data_dir, &disk)
}

pub fn load_state(data_dir: &Path) -> PersistedState {
    let _ = ensure_private_dir(data_dir);
    let path = state_path(data_dir);
    if path.is_file() {
        let _ = tighten_file_permissions(&path);
    }
    let mut state = match fs::read_to_string(&path) {
        Ok(raw) => match serde_json::from_str::<PersistedState>(&raw) {
            Ok(s) => s,
            Err(_) => {
                let backup = data_dir.join(format!(
                    "state.corrupt.{}.json",
                    chrono::Utc::now().timestamp()
                ));
                let _ = fs::rename(&path, backup);
                PersistedState::default()
            }
        },
        Err(_) => PersistedState::default(),
    };
    ensure_defaults(&mut state);
    state
}

fn ensure_defaults(state: &mut PersistedState) {
    if !state.routing_profiles.iter().any(|p| p.id == "default") {
        state.routing_profiles.insert(0, RoutingProfile::default_profile());
    }
    if state.settings.active_routing_id.is_none()
        || !state
            .routing_profiles
            .iter()
            .any(|p| Some(&p.id) == state.settings.active_routing_id.as_ref())
    {
        state.settings.active_routing_id = Some("default".into());
    }
    if state.settings.auto_update_interval_minutes != 0 {
        state.settings.auto_update_interval_minutes =
            state.settings.auto_update_interval_minutes.clamp(15, 1440);
    }
    // Migrate legacy theme names ("dark", "liquid-glass") to "material3" cleanly.
    match state.settings.interface.theme.as_str() {
        "material3" | "liquid-fluid" => {}
        _ => state.settings.interface.theme = "material3".into(),
    }
    match state.settings.interface.theme_mode.as_str() {
        "dark" | "light" => {}
        _ => state.settings.interface.theme_mode = "dark".into(),
    }
    if state.settings.interface.accent_color.trim().is_empty() {
        state.settings.interface.accent_color = "#7c6cf7".into();
    }
    if state.settings.interface.fluid_accent_color.trim().is_empty() {
        state.settings.interface.fluid_accent_color = "#0ea5e9".into();
    }
    state.settings.interface.ui_scale = state.settings.interface.ui_scale.clamp(85, 150);
    if !matches!(state.settings.interface.language.as_str(), "en" | "ru") {
        state.settings.interface.language = "en".into();
    }
    state.settings.tunnel.sanitize();
    state.settings.tunnel.enforce_lan_auth();
    // Auto-repair legacy Hysteria2 JSON nodes stored with empty auth before `hysteriaSettings.auth` parsing existed.
    for server in &mut state.servers {
        if server.protocol != ProtocolKind::Hysteria2
            || !server.raw_uri.trim_start().starts_with('{')
        {
            continue;
        }
        let needs_repair = matches!(&server.config, ProtocolConfig::Hysteria2(h) if h.auth.trim().is_empty());
        if !needs_repair {
            continue;
        }
        if let Ok(serde_json::Value::Object(obj)) =
            serde_json::from_str::<serde_json::Value>(&server.raw_uri)
        {
            if let Ok(repaired) = crate::parser::json_config::parse_config_object(
                &obj,
                server.subscription_id.as_deref(),
            ) {
                if matches!(&repaired.config, ProtocolConfig::Hysteria2(rh) if !rh.auth.trim().is_empty())
                {
                    server.config = repaired.config;
                    server.raw_json = repaired.raw_json;
                }
            }
        }
    }
    // Deduplicate identical raw_uri copies of Xray JSON nodes after legacy repair finishes.
    for server in &mut state.servers {
        if let Some(ref raw_json) = server.raw_json {
            if !server.raw_uri.is_empty() && server.raw_uri == *raw_json {
                server.raw_uri.clear();
            }
        }
    }
}

pub fn save_state(data_dir: &Path, state: &PersistedState) -> Result<(), String> {
    let _guard = write_lock().lock().unwrap_or_else(|e| e.into_inner());
    let path = state_path(data_dir);
    if let Some(parent) = path.parent() {
        ensure_private_dir(parent).map_err(|e| format!("create data dir: {}", e))?;
    } else {
        ensure_private_dir(data_dir).map_err(|e| format!("create data dir: {}", e))?;
    }

    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp = data_dir.join(format!("state.json.{}.{}.tmp", std::process::id(), seq));
    let json = serde_json::to_vec_pretty(state).map_err(|e| format!("serialize state: {}", e))?;

    if let Err(e) = write_private_file(&tmp, &json) {
        let _ = fs::remove_file(&tmp);
        return Err(format!("write temp state: {}", e));
    }

    if let Err(e) = fs::rename(&tmp, &path) {
        let _ = fs::remove_file(&tmp);
        return Err(format!("commit state.json: {}", e));
    }
    Ok(())
}

pub fn write_core_pids(data_dir: &Path, entries: &[(u32, String)]) -> Result<(), String> {
    ensure_private_dir(data_dir).map_err(|e| format!("create data dir: {}", e))?;
    let content = entries
        .iter()
        .map(|(pid, name)| format!("{}:{}", pid, name))
        .collect::<Vec<_>>()
        .join("\n");
    write_private_file(&pid_path(data_dir), content.as_bytes())
        .map_err(|e| format!("write core.pid: {}", e))
}

pub fn read_core_pids(data_dir: &Path) -> Vec<(u32, String)> {
    let Ok(raw) = fs::read_to_string(pid_path(data_dir)) else {
        return Vec::new();
    };
    raw.lines()
        .filter_map(|line| {
            let (pid_s, name) = line.trim().split_once(':')?;
            let pid = pid_s.parse::<u32>().ok()?;
            Some((pid, name.to_string()))
        })
        .collect()
}

pub fn clear_core_pids(data_dir: &Path) {
    let _ = fs::remove_file(pid_path(data_dir));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_and_pid_helpers() {
        let dir = std::env::temp_dir().join(format!("prism-storage-test-{}", uuid::Uuid::new_v4()));
        let mut s = PersistedState::default();
        s.settings.mixed_port = 12345;
        s.settings.interface.theme = "dark".into(); // legacy value should migrate
        save_state(&dir, &s).unwrap();
        let loaded = load_state(&dir);
        assert_eq!(loaded.settings.mixed_port, 12345);
        assert_eq!(loaded.settings.interface.theme, "material3");
        s.settings.interface.theme = "liquid-glass".into();
        save_state(&dir, &s).unwrap();
        let migrated = load_state(&dir);
        assert_eq!(migrated.settings.interface.theme, "material3");
        assert!(loaded.routing_profiles.iter().any(|p| p.id == "default"));

        write_core_pids(&dir, &[(42, "sing-box".into()), (99, "tun2proxy".into())]).unwrap();
        assert_eq!(
            read_core_pids(&dir),
            vec![(42, "sing-box".into()), (99, "tun2proxy".into())]
        );
        clear_core_pids(&dir);
        assert!(read_core_pids(&dir).is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn legacy_liquid_glass_migrates_to_material3() {
        let dir = std::env::temp_dir().join(format!("prism-storage-mig-{}", uuid::Uuid::new_v4()));
        let mut s = PersistedState::default();
        s.settings.interface.theme = "liquid-glass".into();
        save_state(&dir, &s).unwrap();
        let loaded = load_state(&dir);
        assert_eq!(loaded.settings.interface.theme, "material3");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn concurrent_save_state_stress() {
        let dir = std::env::temp_dir().join(format!("prism-storage-stress-{}", uuid::Uuid::new_v4()));
        let mut handles = Vec::new();
        for i in 0..24 {
            let d = dir.clone();
            handles.push(std::thread::spawn(move || {
                for j in 0..10 {
                    let mut st = PersistedState::default();
                    st.settings.interface.ui_scale = 85 + ((i + j) % 66) as u16;
                    save_state(&d, &st).expect("concurrent save_state must never fail");
                }
            }));
        }
        for h in handles {
            h.join().unwrap();
        }
        let raw = fs::read_to_string(state_path(&dir)).unwrap();
        let parsed: PersistedState = serde_json::from_str(&raw).unwrap();
        assert!((85..=150).contains(&parsed.settings.interface.ui_scale));
        // No lingering tmp files should remain.
        let leftovers: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().ends_with(".tmp"))
            .collect();
        assert!(leftovers.is_empty(), "leftover tmp files: {:?}", leftovers);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn repairs_legacy_empty_auth_hysteria2_json_node_on_load() {
        let dir = std::env::temp_dir().join(format!("prism-storage-hy2-{}", uuid::Uuid::new_v4()));
        let raw_hy2 = r#"{"remarks":"TR#5","outbounds":[{"protocol":"hysteria","tag":"proxy","settings":{"address":"node-tr.example.com","port":443,"version":2},"streamSettings":{"network":"hysteria","security":"tls","hysteriaSettings":{"auth":"12345678-1234-1234-1234-123456789abc","version":2},"tlsSettings":{"alpn":["h3"],"fingerprint":"firefox","serverName":"node-tr.example.com"}}},{"protocol":"freedom","tag":"direct"}]}"#;
        let mut s = PersistedState::default();
        s.servers.push(crate::models::ServerNode {
            id: "legacy-hy2-id".into(),
            subscription_id: Some("sub-1".into()),
            name: "Custom TR Name".into(),
            protocol: ProtocolKind::Hysteria2,
            address: "node-tr.example.com".into(),
            port: 443,
            raw_uri: raw_hy2.into(),
            raw_json: None,
            config: ProtocolConfig::Hysteria2(crate::models::Hysteria2Config {
                auth: String::new(),
                sni: Some("node-tr.example.com".into()),
                insecure: false,
                obfs: None,
                obfs_password: None,
                pin_sha256: None,
                ports: None,
                up_mbps: None,
                down_mbps: None,
                alpn: vec!["h3".into()],
            }),
            ping_ms: Some(42),
            ping_error: None,
            ping_method: Some("tcp".into()),
            last_pinged_at: Some(123),
            added_at: 456,
        });
        save_state(&dir, &s).unwrap();

        let loaded = load_state(&dir);
        assert_eq!(loaded.servers.len(), 1);
        let node = &loaded.servers[0];
        assert_eq!(node.id, "legacy-hy2-id");
        assert_eq!(node.name, "Custom TR Name");
        assert_eq!(node.subscription_id.as_deref(), Some("sub-1"));
        assert_eq!(node.ping_ms, Some(42));
        assert_eq!(node.added_at, 456);
        assert!(node.raw_json.is_some());
        match &node.config {
            ProtocolConfig::Hysteria2(h) => {
                assert_eq!(h.auth, "12345678-1234-1234-1234-123456789abc");
            }
            _ => panic!("expected hysteria2"),
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn private_file_and_dir_permissions_enforced() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("prism-perms-test-{}", uuid::Uuid::new_v4()));
        let s = PersistedState::default();
        save_state(&dir, &s).unwrap();
        write_core_pids(&dir, &[(123, "xray".into())]).unwrap();

        assert_eq!(fs::metadata(&dir).unwrap().permissions().mode() & 0o777, 0o700);
        assert_eq!(fs::metadata(state_path(&dir)).unwrap().permissions().mode() & 0o777, 0o600);
        assert_eq!(fs::metadata(pid_path(&dir)).unwrap().permissions().mode() & 0o777, 0o600);

        // Simulate a legacy world-readable state.json and confirm load_state tightens it.
        fs::set_permissions(state_path(&dir), fs::Permissions::from_mode(0o644)).unwrap();
        assert_eq!(fs::metadata(state_path(&dir)).unwrap().permissions().mode() & 0o777, 0o644);
        let _ = load_state(&dir);
        assert_eq!(fs::metadata(state_path(&dir)).unwrap().permissions().mode() & 0o777, 0o600);

        let _ = fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn refuses_symlinks_in_private_storage_helpers() {
        let dir = std::env::temp_dir().join(format!("prism-symlink-storage-{}", uuid::Uuid::new_v4()));
        let target_dir = dir.join("real-dir");
        let target_file = dir.join("real-file");
        let link_dir = dir.join("link-dir");
        let link_file = dir.join("link-file");
        fs::create_dir_all(&target_dir).unwrap();
        fs::write(&target_file, b"original").unwrap();
        std::os::unix::fs::symlink(&target_dir, &link_dir).unwrap();
        std::os::unix::fs::symlink(&target_file, &link_file).unwrap();

        assert!(ensure_private_dir(&link_dir).is_err());
        assert!(tighten_file_permissions(&link_file).is_err());
        assert!(write_private_file(&link_file, b"overwritten").is_err());
        assert_eq!(fs::read(&target_file).unwrap(), b"original");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn legacy_browser_user_agent_presets_migrate_to_default() {
        let dir = std::env::temp_dir().join(format!("prism-storage-ua-{}", uuid::Uuid::new_v4()));
        for legacy in [
            "chrome",
            "safari_macos",
            "safari_ios",
            "firefox_windows",
            "chrome_android",
            "unknown",
        ] {
            let mut s = PersistedState::default();
            s.settings.tunnel.user_agent_preset = legacy.into();
            save_state(&dir, &s).unwrap();
            let loaded = load_state(&dir);
            assert_eq!(
                loaded.settings.tunnel.user_agent_preset, "default",
                "expected legacy preset '{}' to reset to 'default'",
                legacy
            );
        }

        for (input, expected) in [
            ("default", "default"),
            ("happ", "happ"),
            ("incy", "incy"),
            ("custom", "custom"),
            (" HAPP ", "happ"),
        ] {
            let mut s = PersistedState::default();
            s.settings.tunnel.user_agent_preset = input.into();
            save_state(&dir, &s).unwrap();
            let loaded = load_state(&dir);
            assert_eq!(
                loaded.settings.tunnel.user_agent_preset, expected,
                "input '{}' should normalize to '{}'",
                input, expected
            );
        }
        let _ = fs::remove_dir_all(&dir);
    }
}
