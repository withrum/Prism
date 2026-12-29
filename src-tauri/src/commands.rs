//! Tauri IPC commands + shared `AppState` helpers invoked by both UI and system tray.

use crate::config_gen;
use crate::core_manager::{self, CoreRuntime};
use crate::cores;
use crate::diagnostics;
use crate::killswitch::KillSwitchManager;
use crate::models::*;
use crate::parser;
use crate::pinger;
use crate::routing;
use crate::storage;
use crate::subscription::{self, FetchOptions};
use crate::tray;
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_clipboard_manager::ClipboardExt;
use tokio::sync::{Mutex, Notify, RwLock};

pub struct AppState {
    pub data_dir: PathBuf,
    pub persisted: RwLock<PersistedState>,
    pub runtime: Mutex<CoreRuntime>,
    pub kill_switch: Mutex<KillSwitchManager>,
    pub cores: RwLock<Vec<CoreBinaryInfo>>,
    pub linux_privileges: RwLock<LinuxPrivilegeStatus>,
    pub device_identity: RwLock<DeviceIdentityInfo>,
    pub scheduler_notify: Arc<Notify>,
    pub should_hide_on_close: AtomicBool,
    pub connect_gen: AtomicU64,
    pub connect_cancel: Arc<Notify>,
    pub quitting: AtomicBool,
}

impl AppState {
    pub fn new(data_dir: PathBuf) -> Self {
        let persisted = storage::load_state(&data_dir);
        let cores = core_manager::detect_core_binaries(&data_dir, &persisted.settings.custom_core_paths);
        let linux_privileges = cores::detect_linux_privilege_status(&cores);
        let device_identity = crate::hwid::collect_device_identity(
            &data_dir,
            persisted.settings.hwid_override.as_deref(),
            &persisted.settings.device_name,
        );
        let mut ks = KillSwitchManager::new();
        let core_paths =
            core_manager::resolve_all_core_binary_paths(&data_dir, &persisted.settings.custom_core_paths);
        ks.init_on_startup(&data_dir, &persisted.settings, &core_paths);
        let hide_init = ks.is_blocking_session();
        Self {
            data_dir,
            persisted: RwLock::new(persisted),
            runtime: Mutex::new(CoreRuntime::default()),
            kill_switch: Mutex::new(ks),
            cores: RwLock::new(cores),
            linux_privileges: RwLock::new(linux_privileges),
            device_identity: RwLock::new(device_identity),
            scheduler_notify: Arc::new(Notify::new()),
            should_hide_on_close: AtomicBool::new(hide_init),
            connect_gen: AtomicU64::new(0),
            connect_cancel: Arc::new(Notify::new()),
            quitting: AtomicBool::new(false),
        }
    }
}

pub async fn refresh_cores_and_privileges(app: &AppHandle) -> Vec<CoreBinaryInfo> {
    let st = app.state::<AppState>();
    let custom = st.persisted.read().await.settings.custom_core_paths.clone();
    let data_dir = st.data_dir.clone();
    let (detected, privs) = tokio::task::spawn_blocking(move || {
        let detected = core_manager::detect_core_binaries(&data_dir, &custom);
        let privs = cores::detect_linux_privilege_status(&detected);
        (detected, privs)
    })
    .await
    .unwrap_or_else(|_| (Vec::new(), LinuxPrivilegeStatus::default()));
    *st.cores.write().await = detected.clone();
    *st.linux_privileges.write().await = privs;
    detected
}

pub async fn refresh_device_identity(app: &AppHandle) -> DeviceIdentityInfo {
    let st = app.state::<AppState>();
    let (data_dir, hwid_override, device_name) = {
        let p = st.persisted.read().await;
        (
            st.data_dir.clone(),
            p.settings.hwid_override.clone(),
            p.settings.device_name.clone(),
        )
    };
    let identity = tokio::task::spawn_blocking(move || {
        crate::hwid::collect_device_identity(&data_dir, hwid_override.as_deref(), &device_name)
    })
    .await
    .unwrap_or_else(|_| DeviceIdentityInfo {
        hwid: String::new(),
        device_os: std::env::consts::OS.to_string(),
        ver_os: String::new(),
        device_model: String::new(),
        default_device_model: String::new(),
        is_overridden: false,
    });
    *st.device_identity.write().await = identity.clone();
    identity
}

pub fn update_close_hint(
    st: &AppState,
    conn_status: ConnectionStatus,
    ks_blocking_session: bool,
) {
    let active = matches!(
        conn_status,
        ConnectionStatus::Connected | ConnectionStatus::Connecting
    );
    st.should_hide_on_close
        .store(active || ks_blocking_session, Ordering::Relaxed);
}

pub fn emit_toast(app: &AppHandle, level: &str, message: &str) {
    let _ = app.emit(
        "toast",
        serde_json::json!({
            "level": level,
            "message": message,
        }),
    );
}

pub async fn build_snapshot(app: &AppHandle) -> AppStateSnapshot {
    let st = app.state::<AppState>();
    let mut persisted = st.persisted.read().await.clone();
    // Project heavy raw_json payloads to a minimal placeholder so IPC snapshots stay compact;
    // full raw config is fetched on demand via `get_server_raw_config`.
    for srv in &mut persisted.servers {
        if srv.raw_json.is_some() {
            srv.raw_json = Some("{}".into());
        }
    }
    let cores = st.cores.read().await.clone();
    let linux_privileges = st.linux_privileges.read().await.clone();
    let device_identity = st.device_identity.read().await.clone();
    let connection = st.runtime.lock().await.connection.clone();
    let (kill_switch, ks_blocking_session) = {
        let ks = st.kill_switch.lock().await;
        (
            ks.status_snapshot(&persisted.settings.tunnel.kill_switch, connection.status),
            ks.is_blocking_session(),
        )
    };
    update_close_hint(&st, connection.status, ks_blocking_session);
    AppStateSnapshot {
        servers: persisted.servers,
        subscriptions: persisted.subscriptions,
        routing_profiles: persisted.routing_profiles,
        settings: persisted.settings,
        connection,
        kill_switch,
        cores,
        linux_privileges,
        device_identity,
        app_version: env!("CARGO_PKG_VERSION").to_string(),
        platform: std::env::consts::OS.to_string(),
    }
}

pub async fn persist_emit_and_tray(app: &AppHandle) {
    let st = app.state::<AppState>();
    let data_dir = st.data_dir.clone();
    let state_copy = st.persisted.read().await.clone();
    let save_res = tokio::task::spawn_blocking(move || storage::save_state(&data_dir, &state_copy))
        .await
        .map_err(|e| e.to_string())
        .and_then(|r| r);
    if let Err(e) = save_res {
        emit_toast(app, "error", &format!("Failed to save state: {}", e));
    }
    let snap = build_snapshot(app).await;
    tray::rebuild_tray_menu(app, &snap);
    let _ = app.emit("state-changed", &snap);
}

pub async fn get_auto_update_interval(app: &AppHandle) -> u32 {
    app.state::<AppState>().persisted.read().await.settings.auto_update_interval_minutes
}

fn active_routing<'a>(state: &'a PersistedState) -> Option<&'a RoutingProfile> {
    let id = state.settings.active_routing_id.as_deref()?;
    state.routing_profiles.iter().find(|p| p.id == id)
}

fn resolve_target_server(state: &PersistedState) -> Result<ServerNode, String> {
    if state.servers.is_empty() {
        return Err("No servers imported yet. Add a subscription URL or import a server link first.".into());
    }
    if state.settings.smart_select {
        return pinger::select_smart_server(&state.servers)
            .cloned()
            .ok_or_else(|| "No servers available for Smart Select".into());
    }
    if let Some(id) = &state.settings.active_server_id {
        if let Some(s) = state.servers.iter().find(|n| &n.id == id) {
            return Ok(s.clone());
        }
    }
    Ok(state.servers[0].clone())
}

// ───────────────────────────── shared internal ops (tray + IPC) ─────────────────────────────

pub async fn connect_internal_with_options(
    app: &AppHandle,
    allow_hot_switch: bool,
) -> Result<(), String> {
    connect_internal_ex(app, allow_hot_switch, false).await
}

async fn connect_internal_ex(
    app: &AppHandle,
    allow_hot_switch: bool,
    preserve_session_killswitch: bool,
) -> Result<(), String> {
    let st = app.state::<AppState>();
    let (server, all_servers, settings, routing_opt) = {
        let p = st.persisted.read().await;
        let server = resolve_target_server(&p)?;
        let all_servers = p.servers.clone();
        let settings = p.settings.clone();
        let routing_opt = active_routing(&p).cloned();
        (server, all_servers, settings, routing_opt)
    };

    if allow_hot_switch {
        let hot_outcome = {
            let mut rt = st.runtime.lock().await;
            if rt.connection.status == ConnectionStatus::Connected {
                if rt.connection.server_id.as_deref() == Some(server.id.as_str())
                    && rt.connection.mode == settings.transport_mode
                    && rt.connection.backend == settings.core_backend
                {
                    rt.connection.smart_select = settings.smart_select;
                    Some(Ok(true))
                } else {
                    Some(
                        core_manager::try_hot_switch_server(
                            app,
                            &st.data_dir,
                            &server,
                            &settings,
                            routing_opt.as_ref(),
                            &mut rt,
                        )
                        .await,
                    )
                }
            } else {
                None
            }
        };
        if let Some(outcome) = hot_outcome {
            match outcome {
                Ok(true) => {
                    persist_emit_and_tray(app).await;
                    return Ok(());
                }
                Ok(false) => {
                    // Fall through to full reconnect.
                }
                Err(msg) => {
                    {
                        let mut rt = st.runtime.lock().await;
                        rt.connection.status = ConnectionStatus::Error;
                        rt.connection.error = Some(msg.clone());
                        core_manager::push_log(app, &rt.logs, "error", "prism", msg.clone());
                    }
                    persist_emit_and_tray(app).await;
                    return Err(msg);
                }
            }
        }
    }

    let core_paths =
        core_manager::resolve_all_core_binary_paths(&st.data_dir, &settings.custom_core_paths);
    let was_already_connected = {
        let rt = st.runtime.lock().await;
        rt.connection.status == ConnectionStatus::Connected
    };
    let (ks_was_armed, cached_server_ips) = {
        let ks = st.kill_switch.lock().await;
        (ks.is_armed(), ks.get_cached_server_ips(&server.id))
    };
    let ks_mode = settings.tunnel.kill_switch.mode;
    let ks_active_for_core = ks_mode != KillSwitchMode::Off || ks_was_armed;
    let mut armed_by_this_connect = false;

    if ks_mode == KillSwitchMode::Session && !ks_was_armed {
        let arm_res = {
            let mut ks = st.kill_switch.lock().await;
            ks.arm_for_session(&st.data_dir, &settings.tunnel.kill_switch, &core_paths)
        };
        if let Err(msg) = arm_res {
            {
                let mut rt = st.runtime.lock().await;
                rt.connection.status = ConnectionStatus::Error;
                rt.connection.error = Some(msg.clone());
                core_manager::push_log(app, &rt.logs, "error", "prism", msg.clone());
            }
            persist_emit_and_tray(app).await;
            return Err(msg);
        }
        armed_by_this_connect = true;
    }

    let (effective, fallback_reason) = config_gen::resolve_effective_backend(&server, &settings);
    let my_gen = st.connect_gen.fetch_add(1, Ordering::SeqCst) + 1;
    st.connect_cancel.notify_waiters();
    let logs = {
        let mut rt = st.runtime.lock().await;
        core_manager::stop_processes_only(app, &st.data_dir, &mut rt).await;
        rt.connection = ConnectionInfo {
            status: ConnectionStatus::Connecting,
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
            connected_at: None,
        };
        update_close_hint(&st, ConnectionStatus::Connecting, ks_was_armed || armed_by_this_connect);
        rt.logs.clone()
    };
    let snap = build_snapshot(app).await;
    tray::rebuild_tray_menu(app, &snap);
    let _ = app.emit("state-changed", &snap);

    // Run blocking config generation, DNS resolution, spawn & readiness check WITHOUT holding st.runtime!
    let prepare_res = core_manager::prepare_and_spawn_connection(
        app,
        &st.data_dir,
        &server,
        &all_servers,
        &settings,
        routing_opt.as_ref(),
        &logs,
        ks_active_for_core,
        &cached_server_ips,
        &st.connect_gen,
        my_gen,
        &st.connect_cancel,
    )
    .await;

    let (result, resolved_ips, needs_tun) = {
        let mut rt = st.runtime.lock().await;
        if st.connect_gen.load(Ordering::SeqCst) != my_gen {
            drop(rt);
            if let Ok(started) = prepare_res {
                core_manager::abort_started_connection(started).await;
            }
            return Err("Connection attempt canceled".into());
        }
        match prepare_res {
            Ok(started) => {
                let needs_tun = started.needs_tun;
                core_manager::commit_started_connection(app, &st.data_dir, started, &mut rt).await;
                (Ok(()), rt.last_resolved_server_ips.clone(), needs_tun)
            }
            Err((msg, needs_priv, eff, reason)) => {
                rt.connection.status = ConnectionStatus::Error;
                rt.connection.error = Some(msg.clone());
                rt.connection.needs_tun_privilege = needs_priv;
                rt.connection.effective_backend = eff;
                rt.connection.auto_fallback_reason = reason;
                core_manager::push_log(app, &rt.logs, "error", "prism", msg.clone());
                (Err(msg), Vec::new(), false)
            }
        }
    };

    if result.is_ok() {
        #[cfg(target_os = "windows")]
        if needs_tun && ks_active_for_core {
            let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(4);
            while !crate::killswitch::windows::is_tun_interface_present(config_gen::TUN_INTERFACE_NAME)
            {
                if tokio::time::Instant::now() >= deadline
                    || st.connect_gen.load(Ordering::SeqCst) != my_gen
                {
                    break;
                }
                tokio::time::sleep(std::time::Duration::from_millis(100)).await;
            }
        }
        let _ = needs_tun;
        if st.connect_gen.load(Ordering::SeqCst) == my_gen {
            let mut ks = st.kill_switch.lock().await;
            ks.on_vpn_connected(config_gen::TUN_INTERFACE_NAME);
            if !resolved_ips.is_empty() {
                ks.record_resolved_server_ips(&st.data_dir, &server.id, resolved_ips);
            }
        }
    } else if armed_by_this_connect
        && !was_already_connected
        && !preserve_session_killswitch
        && st.connect_gen.load(Ordering::SeqCst) == my_gen
    {
        // Roll back Session Kill Switch only when an initial cold connect failed.
        let mut ks = st.kill_switch.lock().await;
        ks.on_vpn_disconnected_manual(&st.data_dir, &settings.tunnel.kill_switch);
    }

    persist_emit_and_tray(app).await;
    result
}

pub async fn connect_internal(app: &AppHandle) -> Result<(), String> {
    connect_internal_with_options(app, false).await
}

pub async fn disconnect_internal(app: &AppHandle) {
    let st = app.state::<AppState>();
    // Cancel any in-flight connect attempt immediately before waiting on st.runtime.
    st.connect_gen.fetch_add(1, Ordering::SeqCst);
    st.connect_cancel.notify_waiters();
    let ks_settings = st.persisted.read().await.settings.tunnel.kill_switch.clone();
    {
        let mut rt = st.runtime.lock().await;
        core_manager::stop_connection(app, &st.data_dir, &mut rt).await;
    }
    {
        let mut ks = st.kill_switch.lock().await;
        ks.on_vpn_disconnected_manual(&st.data_dir, &ks_settings);
    }
    persist_emit_and_tray(app).await;
}

pub async fn handle_unexpected_exit(app: &AppHandle, proc_name: String, status: String) {
    let msg = format!("Core `{}` exited unexpectedly ({})", proc_name, status);
    let st = app.state::<AppState>();
    let should_notify = {
        let mut rt = st.runtime.lock().await;
        if rt.connection.status != ConnectionStatus::Connected {
            false
        } else {
            core_manager::stop_connection(app, &st.data_dir, &mut rt).await;
            rt.connection.status = ConnectionStatus::Error;
            rt.connection.error = Some(msg.clone());
            core_manager::push_log(app, &rt.logs, "error", "prism", msg.clone());
            true
        }
    };
    if !should_notify {
        return;
    }
    {
        let mut ks = st.kill_switch.lock().await;
        ks.on_vpn_unexpected_exit();
    }
    emit_toast(app, "error", &msg);
    persist_emit_and_tray(app).await;
}

pub async fn toggle_connect_internal(app: &AppHandle) {
    let active = {
        let st = app.state::<AppState>();
        let rt = st.runtime.lock().await;
        matches!(rt.connection.status, ConnectionStatus::Connected | ConnectionStatus::Connecting)
    };
    if active {
        disconnect_internal(app).await;
    } else if let Err(e) = connect_internal(app).await {
        emit_toast(app, "error", &e);
    }
}

pub async fn toggle_privacy_internal(app: &AppHandle) {
    let st = app.state::<AppState>();
    {
        let mut p = st.persisted.write().await;
        p.settings.privacy_mode = !p.settings.privacy_mode;
    }
    persist_emit_and_tray(app).await;
}

pub async fn toggle_routing_internal(app: &AppHandle) {
    let (enabled, was_connected) = {
        let st = app.state::<AppState>();
        let mut p = st.persisted.write().await;
        p.settings.routing_enabled = !p.settings.routing_enabled;
        let rt = st.runtime.lock().await;
        (
            p.settings.routing_enabled,
            rt.connection.status == ConnectionStatus::Connected,
        )
    };
    persist_emit_and_tray(app).await;
    emit_toast(app, "info", if enabled { "Routing rules enabled" } else { "Routing rules bypassed" });
    if was_connected {
        if let Err(e) = connect_internal_ex(app, false, true).await {
            emit_toast(app, "error", &e);
        }
    }
}

pub async fn select_server_internal(
    app: &AppHandle,
    id: Option<String>,
    smart_select: bool,
) -> Result<(), String> {
    let was_connected = {
        let st = app.state::<AppState>();
        let mut p = st.persisted.write().await;
        p.settings.smart_select = smart_select;
        if let Some(sid) = id {
            if !p.servers.iter().any(|s| s.id == sid) {
                return Err("Selected server no longer exists".into());
            }
            p.settings.active_server_id = Some(sid);
        }
        let rt = st.runtime.lock().await;
        rt.connection.status == ConnectionStatus::Connected
    };
    persist_emit_and_tray(app).await;
    if was_connected {
        if let Err(e) = connect_internal_with_options(app, true).await {
            emit_toast(app, "error", &e);
        }
    }
    Ok(())
}

pub fn enforce_lan_inbound_auth(tun: &mut TunnelSettings) -> bool {
    tun.enforce_lan_auth()
}

pub fn enforce_subscription_tls_policy(server: &mut ServerNode, sub_allow_insecure: bool) {
    if !sub_allow_insecure {
        match &mut server.config {
            ProtocolConfig::Vless(v) => v.tls.insecure = false,
            ProtocolConfig::Trojan(t) => t.tls.insecure = false,
            ProtocolConfig::Hysteria2(h) => h.insecure = false,
            ProtocolConfig::WireGuard(_) => {}
        }
    }
}

fn redact_json_secrets(val: &mut serde_json::Value, redact_id: bool) {
    const SECRET_KEYS: &[&str] = &[
        "password",
        "pass",
        "secret",
        "secretKey",
        "private_key",
        "preSharedKey",
        "pre_shared_key",
        "auth",
        "uuid",
    ];
    match val {
        serde_json::Value::Object(map) => {
            for (k, v) in map.iter_mut() {
                if SECRET_KEYS.contains(&k.as_str()) || (redact_id && k == "id") {
                    if let serde_json::Value::String(s) = v {
                        if !s.is_empty() {
                            *s = "***".into();
                        }
                        continue;
                    }
                }
                redact_json_secrets(v, k == "users" || k == "settings");
            }
        }
        serde_json::Value::Array(arr) => {
            for item in arr.iter_mut() {
                redact_json_secrets(item, redact_id);
            }
        }
        _ => {}
    }
}

fn redact_config_text(text: &str) -> String {
    if let Ok(mut json) = serde_json::from_str::<serde_json::Value>(text) {
        redact_json_secrets(&mut json, false);
        if let Ok(pretty) = serde_json::to_string_pretty(&json) {
            return pretty;
        }
    }
    text.split_whitespace()
        .map(core_manager::redact_proxy_url_credentials)
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn redact_config_preview(preview: &mut GeneratedConfigPreview) {
    preview.cli_args = preview
        .cli_args
        .iter()
        .map(|a| core_manager::redact_proxy_url_credentials(a))
        .collect();
    preview.primary_config = redact_config_text(&preview.primary_config);
    if let Some(ref sec) = preview.secondary_config {
        preview.secondary_config = Some(redact_config_text(sec));
    }
}

pub async fn apply_settings_patch(app: &AppHandle, patch: SettingsPatch) -> Result<(), String> {
    let st = app.state::<AppState>();
    let mut notify_scheduler = false;
    let mut rescan_cores = false;
    let mut refresh_device_id = false;
    let mut reconnect = false;
    let mut startup_change: Option<bool> = None;
    let mut lan_auth_auto_enabled = false;
    let mut pending_ks_change: Option<KillSwitchSettings> = None;

    {
        let mut p = st.persisted.write().await;
        let s = &mut p.settings;
        if let Some(m) = patch.transport_mode {
            if s.transport_mode != m {
                s.transport_mode = m;
                reconnect = true;
            }
        }
        if let Some(b) = patch.core_backend {
            if s.core_backend != b {
                s.core_backend = b;
                reconnect = true;
            }
        }
        if let Some(r) = patch.routing_enabled {
            if s.routing_enabled != r {
                s.routing_enabled = r;
                reconnect = true;
            }
        }
        if let Some(mins) = patch.auto_update_interval_minutes {
            let normalized = if mins == 0 { 0 } else { mins.clamp(15, 1440) };
            s.auto_update_interval_minutes = normalized;
            notify_scheduler = true;
        }
        if let Some(dd) = patch.disallow_duplicate_servers {
            s.disallow_duplicate_servers = dd;
        }
        if let Some(sh) = patch.send_hwid {
            s.send_hwid = sh;
        }
        if let Some(dn) = patch.device_name {
            if s.device_name != dn {
                s.device_name = dn;
                refresh_device_id = true;
            }
        }
        if let Some(sm) = patch.smart_select {
            s.smart_select = sm;
        }
        if let Some(pv) = patch.privacy_mode {
            s.privacy_mode = pv;
        }
        if let Some(sg) = patch.solid_glass_fallback {
            s.solid_glass_fallback = sg;
        }
        let clear_sub_sorts = patch.sort_field.is_some() || patch.sort_direction.is_some();
        if let Some(sf) = patch.sort_field {
            s.sort_field = sf;
        }
        if let Some(sd) = patch.sort_direction {
            s.sort_direction = sd;
        }
        if let Some(lv) = patch.log_level {
            if matches!(lv.as_str(), "none" | "error" | "warn" | "info" | "debug") {
                s.log_level = lv;
            }
        }
        if let Some(port) = patch.mixed_port {
            if port >= 1024 {
                s.mixed_port = port;
                s.tunnel.socks.port = port;
            }
        }
        if let Some(port) = patch.http_port {
            if port >= 1024 {
                s.http_port = port;
                s.tunnel.http.port = port;
            }
        }
        if let Some(port) = patch.clash_api_port {
            if port >= 1024 {
                s.clash_api_port = port;
            }
        }
        if let Some(paths) = patch.custom_core_paths {
            for (backend, path) in paths {
                let trimmed = path.trim().to_string();
                if trimmed.is_empty() {
                    s.custom_core_paths.remove(&backend);
                } else {
                    s.custom_core_paths.insert(backend, trimmed);
                }
            }
            rescan_cores = true;
        }
        if let Some(pa) = patch.per_app {
            s.per_app = pa;
            reconnect = true;
        }
        if let Some(iface) = patch.interface {
            let lang = if iface.language == "ru" { "ru" } else { "en" };
            let theme = match iface.theme.as_str() {
                "material3" | "liquid-fluid" => iface.theme,
                _ => "material3".into(),
            };
            let theme_mode = if iface.theme_mode == "light" { "light" } else { "dark" };
            s.interface = InterfaceSettings {
                language: lang.into(),
                theme,
                theme_mode: theme_mode.into(),
                accent_color: if iface.accent_color.trim().is_empty() {
                    "#7c6cf7".into()
                } else {
                    iface.accent_color
                },
                fluid_accent_color: if iface.fluid_accent_color.trim().is_empty() {
                    "#0ea5e9".into()
                } else {
                    iface.fluid_accent_color
                },
                ui_scale: iface.ui_scale.clamp(85, 150),
                graphics_backend: iface.graphics_backend,
            };
        }
        if let Some(mut tun) = patch.tunnel {
            if tun.socks.auth_mode == InboundAuthMode::Auto && tun.socks.password.is_empty() {
                tun.socks.password = generate_inbound_password();
            }
            if tun.http.auth_mode == InboundAuthMode::Auto && tun.http.password.is_empty() {
                tun.http.password = generate_inbound_password();
            }
            if tun.enforce_lan_auth() {
                lan_auth_auto_enabled = true;
            }
            if tun.socks.port >= 1024 {
                s.mixed_port = tun.socks.port;
            }
            if tun.http.port >= 1024 {
                s.http_port = tun.http.port;
            }
            tun.sanitize();
            // Do not restart the VPN tunnel when only Kill Switch settings changed;
            // `apply_kill_switch_internal` handles live firewall transitions cleanly.
            let mut old_without_ks = s.tunnel.clone();
            old_without_ks.kill_switch = tun.kill_switch.clone();
            let non_ks_changed = serde_json::to_string(&old_without_ks).ok()
                != serde_json::to_string(&tun).ok();
            let ks_changed = s.tunnel.kill_switch != tun.kill_switch;
            if ks_changed {
                pending_ks_change = Some(tun.kill_switch.clone());
            }
            s.tunnel = tun;
            if non_ks_changed {
                reconnect = true;
            }
        }
        if let Some(mut adv) = patch.advanced {
            if adv.launch_at_startup != s.advanced.launch_at_startup {
                startup_change = Some(adv.launch_at_startup);
            }
            adv.server_resolving_dns_ip = adv.server_resolving_dns_ip.trim().to_string();
            adv.server_resolving_dns_domain = adv.server_resolving_dns_domain.trim().to_string();
            let core_adv_changed = adv.use_local_dns != s.advanced.use_local_dns
                || adv.enable_server_resolving != s.advanced.enable_server_resolving
                || adv.server_resolving_dns_ip != s.advanced.server_resolving_dns_ip
                || adv.server_resolving_dns_domain != s.advanced.server_resolving_dns_domain
                || adv.packet_sniffing != s.advanced.packet_sniffing
                || adv.bypass_local_addresses != s.advanced.bypass_local_addresses
                || adv.excluded_routes != s.advanced.excluded_routes
                || adv.tun_enabled != s.advanced.tun_enabled
                || adv.tun_stack != s.advanced.tun_stack
                || adv.tun_config_preset != s.advanced.tun_config_preset
                || adv.enable_dns_for_tun != s.advanced.enable_dns_for_tun;
            s.advanced = adv;
            if core_adv_changed {
                reconnect = true;
            }
        }
        if let Some(mut pg) = patch.ping {
            pg.max_concurrent = pg.max_concurrent.clamp(1, 64);
            s.ping = pg;
        }
        if clear_sub_sorts {
            for sub in &mut p.subscriptions {
                sub.sort_field = None;
                sub.sort_direction = None;
            }
        }
    }

    if let Some(new_ks) = pending_ks_change {
        let _ = apply_kill_switch_internal(app, new_ks).await;
    }
    if let Some(enabled) = startup_change {
        if let Err(e) = core_manager::sync_launch_at_startup(enabled) {
            emit_toast(app, "warn", &format!("Autostart update failed: {}", e));
        }
    }
    if lan_auth_auto_enabled {
        emit_toast(app, "info", "LAN proxy authentication enabled automatically");
    }
    if notify_scheduler {
        st.scheduler_notify.notify_waiters();
    }
    if refresh_device_id {
        let _ = refresh_device_identity(app).await;
    }
    if rescan_cores {
        let _ = refresh_cores_and_privileges(app).await;
        let (ks_cfg, custom) = {
            let p = st.persisted.read().await;
            (p.settings.tunnel.kill_switch.clone(), p.settings.custom_core_paths.clone())
        };
        let core_paths = core_manager::resolve_all_core_binary_paths(&st.data_dir, &custom);
        let mut ks = st.kill_switch.lock().await;
        let _ = ks.refresh_core_paths(&st.data_dir, &ks_cfg, &core_paths);
    }

    persist_emit_and_tray(app).await;

    if reconnect {
        let is_connected = st.runtime.lock().await.connection.status == ConnectionStatus::Connected;
        if is_connected {
            if let Err(e) = connect_internal_ex(app, false, true).await {
                emit_toast(app, "error", &e);
            }
        }
    }
    Ok(())
}

async fn apply_fetched_subscription(
    app: &AppHandle,
    sub_id: &str,
    fetched: subscription::FetchedSubscription,
) -> (usize, bool) {
    let st = app.state::<AppState>();
    let mut p = st.persisted.write().await;

    let mut old_pings = std::collections::HashMap::new();
    for s in p.servers.iter().filter(|s| s.subscription_id.as_deref() == Some(sub_id)) {
        if s.ping_ms.is_some() {
            old_pings.insert(s.id.clone(), (s.ping_ms, s.ping_error.clone(), s.last_pinged_at));
        }
    }
    p.servers.retain(|s| s.subscription_id.as_deref() != Some(sub_id));

    let dedup = p.settings.disallow_duplicate_servers;
    let sub_allow_insecure = p
        .subscriptions
        .iter()
        .find(|s| s.id == sub_id)
        .map(|s| s.allow_insecure)
        .unwrap_or(false);
    let mut existing_keys: HashSet<String> = p.servers.iter().map(|s| s.duplicate_key()).collect();

    let mut added = 0usize;
    for mut s in fetched.payload.servers {
        enforce_subscription_tls_policy(&mut s, sub_allow_insecure);
        if dedup && !existing_keys.insert(s.duplicate_key()) {
            continue;
        }
        if let Some((ms, err, ts)) = old_pings.remove(&s.id) {
            s.ping_ms = ms;
            s.ping_error = err;
            s.last_pinged_at = ts;
        }
        p.servers.push(s);
        added += 1;
    }

    let mut routing_imported = false;
    let mut embedded_id = None;
    if let Some(rp) = fetched.routing {
        let rid = rp.id.clone();
        p.routing_profiles.retain(|existing| existing.id != rid);
        p.routing_profiles.push(rp);
        embedded_id = Some(rid);
        routing_imported = true;
    }

    if let Some(sub) = p.subscriptions.iter_mut().find(|s| s.id == sub_id) {
        if let Some(title) = fetched.title {
            if sub.name.is_empty() || sub.name.starts_with("http://") || sub.name.starts_with("https://") {
                sub.name = title;
            }
        }
        sub.announce = fetched.announce;
        sub.announce_url = fetched.announce_url;
        sub.last_updated_at = Some(now_ms());
        sub.last_error = fetched.routing_error.map(|e| format!("Routing ignored: {}", e));
        sub.userinfo = fetched.userinfo;
        sub.update_interval_hours = fetched.update_interval_hours;
        sub.web_page_url = fetched.web_page_url;
        sub.support_url = fetched.support_url;
        if embedded_id.is_some() {
            sub.embedded_routing_id = embedded_id;
        }
    }

    if p.settings.active_server_id.is_none() {
        p.settings.active_server_id = p.servers.first().map(|s| s.id.clone());
    }
    drop(p);
    persist_emit_and_tray(app).await;
    (added, routing_imported)
}

pub async fn refresh_subscription_internal(app: &AppHandle, id: &str) -> Result<ImportReport, String> {
    let (url, opts) = {
        let st = app.state::<AppState>();
        let p = st.persisted.read().await;
        let sub = p
            .subscriptions
            .iter()
            .find(|s| s.id == id)
            .ok_or_else(|| "Subscription not found".to_string())?;
        let send_hwid = sub.send_hwid_override.unwrap_or(p.settings.send_hwid);
        let device_headers = if send_hwid {
            Some(crate::hwid::collect_device_headers(
                &st.data_dir,
                p.settings.hwid_override.as_deref(),
                &p.settings.device_name,
            ))
        } else {
            None
        };
        let opts = FetchOptions {
            user_agent: subscription::resolve_user_agent(&p.settings.tunnel),
            allow_insecure: sub.allow_insecure,
            device_headers,
        };
        (sub.url.clone(), opts)
    };

    match subscription::fetch_subscription_with_options(&url, id, &opts).await {
        Ok(fetched) => {
            let errors = fetched.payload.errors.clone();
            let total = fetched.payload.servers.len() + errors.len();
            let (added, routing_imported) = apply_fetched_subscription(app, id, fetched).await;
            let summary = if routing_imported {
                format!("Synced {} server(s) + embedded routing profile", added)
            } else {
                format!("Synced {} server(s)", added)
            };
            Ok(ImportReport {
                servers_added: added,
                servers_total_parsed: total,
                subscription_id: Some(id.to_string()),
                routing_imported,
                errors,
                summary,
            })
        }
        Err(e) => {
            {
                let st = app.state::<AppState>();
                let mut p = st.persisted.write().await;
                if let Some(sub) = p.subscriptions.iter_mut().find(|s| s.id == id) {
                    sub.last_error = Some(e.clone());
                }
            }
            persist_emit_and_tray(app).await;
            Err(e)
        }
    }
}

pub async fn refresh_enabled_subscriptions_internal(app: &AppHandle) -> usize {
    let ids: Vec<String> = {
        let st = app.state::<AppState>();
        let guard = st.persisted.read().await;
        guard
            .subscriptions
            .iter()
            .filter(|s| s.enabled)
            .map(|s| s.id.clone())
            .collect()
    };
    let mut ok = 0;
    for id in ids {
        if refresh_subscription_internal(app, &id).await.is_ok() {
            ok += 1;
        }
    }
    ok
}

pub async fn import_text_internal(app: &AppHandle, input: String) -> Result<ImportReport, String> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err("Input is empty".into());
    }

    if !trimmed.contains('\n') && (trimmed.starts_with("http://") || trimmed.starts_with("https://")) {
        return add_subscription_internal(app, trimmed.to_string(), None, false, false, false, None).await;
    }

    let is_happ_routing_json = trimmed.starts_with('{')
        && serde_json::from_str::<serde_json::Value>(trimmed)
            .ok()
            .and_then(|v| v.as_object().map(parser::json_config::is_happ_routing_object))
            .unwrap_or(false);

    if (!trimmed.contains('\n') && trimmed.to_lowercase().starts_with("happ://routing"))
        || is_happ_routing_json
    {
        let mut profile = routing::parse_routing_value(trimmed)?;
        profile.id = format!("user-{}", uuid::Uuid::new_v4().simple());
        profile.source = RoutingSource::User;
        let name = profile.name.clone();
        {
            let st = app.state::<AppState>();
            let mut p = st.persisted.write().await;
            p.settings.active_routing_id = Some(profile.id.clone());
            p.routing_profiles.push(profile);
        }
        persist_emit_and_tray(app).await;
        return Ok(ImportReport {
            servers_added: 0,
            servers_total_parsed: 0,
            subscription_id: None,
            routing_imported: true,
            errors: vec![],
            summary: format!("Imported routing profile `{}`", name),
        });
    }

    let payload = parser::parse_text_payload(trimmed, None);
    let mut routing_imported = false;
    let mut added = 0usize;

    {
        let st = app.state::<AppState>();
        let mut p = st.persisted.write().await;
        let dedup = p.settings.disallow_duplicate_servers;
        let mut keys: HashSet<String> = p.servers.iter().map(|s| s.duplicate_key()).collect();
        for srv in payload.servers {
            if p.servers.iter().any(|existing| existing.id == srv.id) {
                continue;
            }
            if dedup && !keys.insert(srv.duplicate_key()) {
                continue;
            }
            p.servers.push(srv);
            added += 1;
        }
        if let Some(raw_r) = &payload.routing_raw {
            if let Ok(mut rp) = routing::parse_routing_value(raw_r) {
                rp.id = format!("user-{}", uuid::Uuid::new_v4().simple());
                rp.source = RoutingSource::User;
                p.settings.active_routing_id = Some(rp.id.clone());
                p.routing_profiles.push(rp);
                routing_imported = true;
            }
        }
        if p.settings.active_server_id.is_none() {
            p.settings.active_server_id = p.servers.first().map(|s| s.id.clone());
        }
    }

    if added == 0 && !routing_imported {
        let err = match payload.errors.first() {
            Some(first) if first.starts_with("[sub:") => first.clone(),
            Some(first) => format!("[sub:no_servers] {}", parser::truncate_snippet(first, 120)),
            None => "[sub:empty] No new valid servers or routing rules found".into(),
        };
        return Err(err);
    }

    persist_emit_and_tray(app).await;
    Ok(ImportReport {
        servers_added: added,
        servers_total_parsed: added + payload.errors.len(),
        subscription_id: None,
        routing_imported,
        errors: payload.errors,
        summary: if routing_imported {
            format!("Imported {} server(s) + routing profile", added)
        } else {
            format!("Imported {} server(s)", added)
        },
    })
}

pub async fn import_clipboard_internal(app: &AppHandle) -> Result<ImportReport, String> {
    let text = app
        .clipboard()
        .read_text()
        .map_err(|e| format!("Clipboard read failed: {}", e))?;
    let report = import_text_internal(app, text).await?;
    emit_toast(app, "success", &report.summary);
    Ok(report)
}

async fn add_subscription_internal(
    app: &AppHandle,
    url: String,
    name: Option<String>,
    hide_settings: bool,
    encrypted: bool,
    allow_insecure: bool,
    send_hwid_override: Option<bool>,
) -> Result<ImportReport, String> {
    let parsed = url::Url::parse(url.trim()).map_err(|e| format!("Invalid URL: {}", e))?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err("Subscription URL must use http:// or https://".into());
    }
    let id = uuid::Uuid::new_v4().simple().to_string();
    let default_name = name
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| parsed.host_str().unwrap_or("Subscription").to_string());
    let sub = Subscription {
        id: id.clone(),
        name: default_name,
        url: url.trim().to_string(),
        enabled: true,
        hide_settings,
        encrypted,
        allow_insecure,
        send_hwid_override,
        sort_field: None,
        sort_direction: None,
        announce: None,
        announce_url: None,
        last_updated_at: None,
        last_error: None,
        userinfo: None,
        update_interval_hours: None,
        web_page_url: None,
        support_url: None,
        embedded_routing_id: None,
        created_at: now_ms(),
    };
    {
        let st = app.state::<AppState>();
        let mut p = st.persisted.write().await;
        p.subscriptions.push(sub);
    }
    persist_emit_and_tray(app).await;
    refresh_subscription_internal(app, &id).await
}

pub async fn apply_kill_switch_internal(
    app: &AppHandle,
    new_ks: KillSwitchSettings,
) -> Result<(), String> {
    let st = app.state::<AppState>();
    let (prev_ks, custom_paths) = {
        let p = st.persisted.read().await;
        (
            p.settings.tunnel.kill_switch.clone(),
            p.settings.custom_core_paths.clone(),
        )
    };
    let (is_connected, has_fwmark) = {
        let rt = st.runtime.lock().await;
        (
            rt.connection.status == ConnectionStatus::Connected,
            rt.core_has_fwmark,
        )
    };
    let core_paths = core_manager::resolve_all_core_binary_paths(&st.data_dir, &custom_paths);

    // If enabling Kill Switch on Linux while already connected to a core WITHOUT fwmark,
    // reconnect cleanly first so the new core emits SO_MARK before the firewall drops traffic.
    #[cfg(target_os = "linux")]
    let need_fwmark_reconnect =
        is_connected && new_ks.mode != KillSwitchMode::Off && !has_fwmark;
    #[cfg(not(target_os = "linux"))]
    let need_fwmark_reconnect = {
        let _ = has_fwmark;
        false
    };

    {
        let mut p = st.persisted.write().await;
        p.settings.tunnel.kill_switch = new_ks.clone();
    }

    if need_fwmark_reconnect {
        if let Err(e) = connect_internal_ex(app, false, true).await {
            let mut p = st.persisted.write().await;
            p.settings.tunnel.kill_switch = prev_ks;
            persist_emit_and_tray(app).await;
            return Err(e);
        }
    }

    let apply_res = {
        let mut ks = st.kill_switch.lock().await;
        ks.apply_settings_change(&st.data_dir, &new_ks, is_connected, &core_paths)
    };
    if let Err(e) = apply_res {
        // Restore previous persisted mode so UI & disk stay honest if privilege/nft failed.
        {
            let mut p = st.persisted.write().await;
            p.settings.tunnel.kill_switch = prev_ks;
        }
        persist_emit_and_tray(app).await;
        return Err(e);
    }

    persist_emit_and_tray(app).await;
    Ok(())
}

pub async fn disable_kill_switch_internal(app: &AppHandle) -> Result<(), String> {
    let st = app.state::<AppState>();
    let res = {
        let mut ks = st.kill_switch.lock().await;
        ks.emergency_disable(&st.data_dir)
    };
    if let Err(e) = res {
        persist_emit_and_tray(app).await;
        return Err(e);
    }
    {
        let mut p = st.persisted.write().await;
        p.settings.tunnel.kill_switch.mode = KillSwitchMode::Off;
    }
    persist_emit_and_tray(app).await;
    emit_toast(app, "info", "Kill Switch disabled");
    Ok(())
}

pub async fn disconnect_for_quit(app: &AppHandle) {
    let st = app.state::<AppState>();
    st.connect_gen.fetch_add(1, Ordering::SeqCst);
    st.connect_cancel.notify_waiters();
    let ks_settings = st.persisted.read().await.settings.tunnel.kill_switch.clone();
    {
        let mut rt = st.runtime.lock().await;
        core_manager::stop_connection(app, &st.data_dir, &mut rt).await;
    }
    {
        let mut ks = st.kill_switch.lock().await;
        ks.on_app_quit(&st.data_dir, &ks_settings);
    }
}

pub async fn quit_internal(app: &AppHandle) {
    disconnect_for_quit(app).await;
    app.exit(0);
}

// ───────────────────────────── #[tauri::command] surface ─────────────────────────────

#[tauri::command]
pub async fn get_state_snapshot(app: AppHandle) -> Result<AppStateSnapshot, String> {
    Ok(build_snapshot(&app).await)
}

#[tauri::command]
pub async fn import_from_text(app: AppHandle, input: String) -> Result<ImportReport, String> {
    let r = import_text_internal(&app, input).await?;
    emit_toast(&app, "success", &r.summary);
    Ok(r)
}

#[tauri::command]
pub async fn import_from_clipboard(app: AppHandle) -> Result<ImportReport, String> {
    import_clipboard_internal(&app).await
}

#[tauri::command]
pub async fn add_subscription(
    app: AppHandle,
    url: String,
    name: Option<String>,
    hide_settings: Option<bool>,
    encrypted: Option<bool>,
    allow_insecure: Option<bool>,
    send_hwid_override: Option<bool>,
) -> Result<ImportReport, String> {
    let r = add_subscription_internal(
        &app,
        url,
        name,
        hide_settings.unwrap_or(false),
        encrypted.unwrap_or(false),
        allow_insecure.unwrap_or(false),
        send_hwid_override,
    )
    .await?;
    emit_toast(&app, "success", &r.summary);
    Ok(r)
}

#[tauri::command]
pub async fn set_subscription_hwid_override(
    app: AppHandle,
    id: String,
    send_hwid_override: Option<bool>,
) -> Result<(), String> {
    {
        let st = app.state::<AppState>();
        let mut p = st.persisted.write().await;
        let sub = p
            .subscriptions
            .iter_mut()
            .find(|s| s.id == id)
            .ok_or_else(|| "Subscription not found".to_string())?;
        sub.send_hwid_override = send_hwid_override;
    }
    persist_emit_and_tray(&app).await;
    Ok(())
}

#[tauri::command]
pub async fn set_subscription_sort(
    app: AppHandle,
    id: String,
    sort_field: Option<ServerSortField>,
    sort_direction: Option<SortDirection>,
) -> Result<(), String> {
    {
        let st = app.state::<AppState>();
        let mut p = st.persisted.write().await;
        let sub = p
            .subscriptions
            .iter_mut()
            .find(|s| s.id == id)
            .ok_or_else(|| "Subscription not found".to_string())?;
        sub.sort_field = sort_field;
        sub.sort_direction = if sort_field.is_some() {
            Some(sort_direction.unwrap_or(SortDirection::Asc))
        } else {
            None
        };
    }
    persist_emit_and_tray(&app).await;
    Ok(())
}

#[tauri::command]
pub async fn update_subscription(
    app: AppHandle,
    id: String,
    name: String,
    url: String,
    enabled: bool,
    hide_settings: Option<bool>,
    encrypted: Option<bool>,
    allow_insecure: Option<bool>,
) -> Result<(), String> {
    let parsed = url::Url::parse(url.trim()).map_err(|e| format!("Invalid URL: {}", e))?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err("Subscription URL must use http:// or https://".into());
    }
    {
        let st = app.state::<AppState>();
        let mut p = st.persisted.write().await;
        let sub = p
            .subscriptions
            .iter_mut()
            .find(|s| s.id == id)
            .ok_or_else(|| "Subscription not found".to_string())?;
        sub.name = name.trim().to_string();
        sub.url = url.trim().to_string();
        sub.enabled = enabled;
        if let Some(h) = hide_settings {
            sub.hide_settings = h;
        }
        if let Some(e) = encrypted {
            sub.encrypted = e;
        }
        if let Some(a) = allow_insecure {
            sub.allow_insecure = a;
        }
    }
    persist_emit_and_tray(&app).await;
    Ok(())
}

#[tauri::command]
pub async fn delete_subscription(app: AppHandle, id: String) -> Result<(), String> {
    let deleted_connected = {
        let st = app.state::<AppState>();
        let mut p = st.persisted.write().await;
        let connected_id = {
            let rt = st.runtime.lock().await;
            if rt.connection.status == ConnectionStatus::Connected {
                rt.connection.server_id.clone()
            } else {
                None
            }
        };
        let was_connected_removed = connected_id.as_deref().map(|cid| {
            p.servers
                .iter()
                .any(|srv| srv.id == cid && srv.subscription_id.as_deref() == Some(id.as_str()))
        }).unwrap_or(false);
        p.subscriptions.retain(|s| s.id != id);
        p.servers.retain(|srv| srv.subscription_id.as_deref() != Some(id.as_str()));
        let emb_id = format!("sub-{}", id);
        p.routing_profiles.retain(|r| r.id != emb_id);
        if p.settings.active_routing_id.as_deref() == Some(emb_id.as_str()) {
            p.settings.active_routing_id = Some("default".into());
        }
        if let Some(active_id) = &p.settings.active_server_id {
            if !p.servers.iter().any(|s| &s.id == active_id) {
                p.settings.active_server_id = p.servers.first().map(|s| s.id.clone());
            }
        }
        was_connected_removed
    };
    if deleted_connected {
        disconnect_internal(&app).await;
    }
    persist_emit_and_tray(&app).await;
    Ok(())
}

#[tauri::command]
pub async fn refresh_subscription(app: AppHandle, id: String) -> Result<ImportReport, String> {
    let r = refresh_subscription_internal(&app, &id).await?;
    emit_toast(&app, "success", &r.summary);
    Ok(r)
}

#[tauri::command]
pub async fn refresh_all_subscriptions(app: AppHandle) -> Result<usize, String> {
    let count = refresh_enabled_subscriptions_internal(&app).await;
    emit_toast(&app, "info", &format!("Refreshed {} subscription(s)", count));
    Ok(count)
}

#[tauri::command]
pub async fn delete_server(app: AppHandle, id: String) -> Result<(), String> {
    let deleted_connected = {
        let st = app.state::<AppState>();
        let mut p = st.persisted.write().await;
        let was_connected_removed = {
            let rt = st.runtime.lock().await;
            rt.connection.status == ConnectionStatus::Connected
                && rt.connection.server_id.as_deref() == Some(id.as_str())
        };
        p.servers.retain(|s| s.id != id);
        if p.settings.active_server_id.as_deref() == Some(id.as_str()) {
            p.settings.active_server_id = p.servers.first().map(|s| s.id.clone());
        }
        was_connected_removed
    };
    if deleted_connected {
        disconnect_internal(&app).await;
    }
    persist_emit_and_tray(&app).await;
    Ok(())
}

#[tauri::command]
pub async fn select_server(
    app: AppHandle,
    id: Option<String>,
    smart_select: bool,
) -> Result<(), String> {
    select_server_internal(&app, id, smart_select).await
}

fn resolve_active_proxy_ping_target(
    settings: &AppSettings,
    connection: &ConnectionInfo,
    server_id: Option<&str>,
    active_server: Option<&ServerNode>,
    t2p_session_auth: Option<&(String, String)>,
) -> Option<pinger::ProxyPingTarget> {
    if connection.status != ConnectionStatus::Connected {
        return None;
    }
    if let Some(sid) = server_id {
        if connection.server_id.as_deref() != Some(sid) {
            return None;
        }
    }
    if !settings.transport_mode.has_proxy() {
        return Some(pinger::ProxyPingTarget::DirectTun);
    }
    let socks_port = settings.effective_socks_port();
    let http_port = settings.effective_http_port();
    let socks_auth = if settings.tunnel.socks.auth_mode != InboundAuthMode::None
        && !settings.tunnel.socks.username.is_empty()
        && !settings.tunnel.socks.password.is_empty()
    {
        Some((
            settings.tunnel.socks.username.clone(),
            settings.tunnel.socks.password.clone(),
        ))
    } else {
        t2p_session_auth.cloned()
    };
    let http_auth = if settings.tunnel.http.auth_mode != InboundAuthMode::None
        && !settings.tunnel.http.username.is_empty()
        && !settings.tunnel.http.password.is_empty()
    {
        Some((
            settings.tunnel.http.username.clone(),
            settings.tunnel.http.password.clone(),
        ))
    } else {
        None
    };
    let local_core = match connection.effective_backend {
        CoreBackend::Tun2Proxy => active_server
            .map(config_gen::tun2proxy::paired_proxy_backend)
            .unwrap_or(CoreBackend::SingBox),
        other => other,
    };
    match local_core {
        CoreBackend::SingBox => Some(pinger::ProxyPingTarget::Http {
            port: socks_port,
            auth: socks_auth,
        }),
        CoreBackend::Xray if settings.tunnel.http.enabled => Some(pinger::ProxyPingTarget::Http {
            port: http_port,
            auth: http_auth,
        }),
        _ => Some(pinger::ProxyPingTarget::Socks {
            port: socks_port,
            auth: socks_auth,
        }),
    }
}

fn resolve_diagnostics_target(
    settings: &AppSettings,
    connection: &ConnectionInfo,
    active_server: Option<&ServerNode>,
    t2p_session_auth: Option<&(String, String)>,
) -> Option<pinger::ProxyPingTarget> {
    if connection.status != ConnectionStatus::Connected {
        return None;
    }
    if settings.transport_mode.has_tun() && settings.advanced.tun_enabled {
        return Some(pinger::ProxyPingTarget::DirectTun);
    }
    resolve_active_proxy_ping_target(settings, connection, None, active_server, t2p_session_auth)
}

#[tauri::command]
pub async fn ping_server(app: AppHandle, id: String) -> Result<PingResult, String> {
    let (host, port, proto, ping_settings, proxy_target) = {
        let st = app.state::<AppState>();
        let p = st.persisted.read().await;
        let rt = st.runtime.lock().await;
        let s = p.servers.iter().find(|n| n.id == id).ok_or("Server not found")?;
        let t2p_auth = rt.tun2proxy_session.as_ref().and_then(|sess| sess.socks_auth.as_ref());
        let target = resolve_active_proxy_ping_target(
            &p.settings,
            &rt.connection,
            Some(id.as_str()),
            Some(s),
            t2p_auth,
        );
        (s.address.clone(), s.port, s.protocol, p.settings.ping.clone(), target)
    };
    let mut res = pinger::ping_server_with_settings(&host, port, proto, &ping_settings, proxy_target).await;
    res.id = id.clone();
    {
        let st = app.state::<AppState>();
        let mut p = st.persisted.write().await;
        if let Some(s) = p.servers.iter_mut().find(|n| n.id == id) {
            s.ping_ms = res.ping_ms;
            s.ping_error = res.ping_error.clone();
            s.ping_method = res.ping_method.clone();
            s.last_pinged_at = Some(now_ms());
        }
    }
    let _ = app.emit("ping-result", &res);
    persist_emit_and_tray(&app).await;
    Ok(res)
}

#[tauri::command]
pub async fn ping_all_servers(
    app: AppHandle,
    subscription_id: Option<String>,
) -> Result<usize, String> {
    let (targets, ping_settings, active_srv, active_target) = {
        let st = app.state::<AppState>();
        let p = st.persisted.read().await;
        let rt = st.runtime.lock().await;
        let targets: Vec<_> = p
            .servers
            .iter()
            .filter(|s| {
                subscription_id.is_none() || s.subscription_id.as_deref() == subscription_id.as_deref()
            })
            .map(|s| (s.id.clone(), s.address.clone(), s.port, s.protocol))
            .collect();
        let active_srv = if rt.connection.status == ConnectionStatus::Connected {
            rt.connection.server_id.clone()
        } else {
            None
        };
        let active_server_node = active_srv
            .as_deref()
            .and_then(|sid| p.servers.iter().find(|s| s.id == sid));
        let t2p_auth = rt.tun2proxy_session.as_ref().and_then(|sess| sess.socks_auth.as_ref());
        let active_target = resolve_active_proxy_ping_target(
            &p.settings,
            &rt.connection,
            None,
            active_server_node,
            t2p_auth,
        );
        (targets, p.settings.ping.clone(), active_srv, active_target)
    };
    let count = targets.len();
    let results = Arc::new(std::sync::Mutex::new(Vec::with_capacity(count)));
    let results_cb = results.clone();
    let app_cb = app.clone();

    pinger::ping_batch_with_settings(
        targets,
        ping_settings,
        active_srv,
        active_target,
        Arc::new(move |r| {
            let _ = app_cb.emit("ping-result", &r);
            if let Ok(mut guard) = results_cb.lock() {
                guard.push(r);
            }
        }),
    )
    .await;

    let batch = std::mem::take(&mut *results.lock().unwrap_or_else(|e| e.into_inner()));
    {
        let st = app.state::<AppState>();
        let mut p = st.persisted.write().await;
        let ts = now_ms();
        for r in batch.iter() {
            if let Some(s) = p.servers.iter_mut().find(|n| n.id == r.id) {
                s.ping_ms = r.ping_ms;
                s.ping_error = r.ping_error.clone();
                s.ping_method = r.ping_method.clone();
                s.last_pinged_at = Some(ts);
            }
        }
    }
    persist_emit_and_tray(&app).await;
    Ok(count)
}

#[tauri::command]
pub async fn connect_vpn(app: AppHandle) -> Result<(), String> {
    connect_internal(&app).await
}

#[tauri::command]
pub async fn disconnect_vpn(app: AppHandle) -> Result<(), String> {
    disconnect_internal(&app).await;
    Ok(())
}

#[tauri::command]
pub async fn update_settings(app: AppHandle, patch: SettingsPatch) -> Result<(), String> {
    apply_settings_patch(&app, patch).await
}

#[tauri::command]
pub async fn save_routing_profile(
    app: AppHandle,
    json_str: String,
    profile_id: Option<String>,
    subscription_id: Option<String>,
) -> Result<RoutingProfile, String> {
    let mut profile = routing::validate_routing_json(&json_str)?;
    let (was_connected, is_active) = {
        let st = app.state::<AppState>();
        let mut p = st.persisted.write().await;
        if let Some(pid) = profile_id {
            if let Some(existing) = p.routing_profiles.iter_mut().find(|r| r.id == pid) {
                profile.id = existing.id.clone();
                profile.source = existing.source.clone();
                if profile.geoip_url.trim() == existing.geoip_url.trim() {
                    profile.geoip_updated_at = existing.geoip_updated_at;
                }
                if profile.geosite_url.trim() == existing.geosite_url.trim() {
                    profile.geosite_updated_at = existing.geosite_updated_at;
                }
                *existing = profile.clone();
            } else {
                profile.id = pid;
                profile.source = match subscription_id.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                    Some(sid) => RoutingSource::Subscription {
                        subscription_id: sid.to_string(),
                    },
                    None => RoutingSource::User,
                };
                p.routing_profiles.push(profile.clone());
            }
        } else {
            profile.id = format!("user-{}", uuid::Uuid::new_v4().simple());
            profile.source = match subscription_id.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                Some(sid) => RoutingSource::Subscription {
                    subscription_id: sid.to_string(),
                },
                None => RoutingSource::User,
            };
            p.routing_profiles.push(profile.clone());
        }
        let active_now = p.settings.active_routing_id.as_deref() == Some(profile.id.as_str());
        if !active_now {
            p.settings.active_routing_id = Some(profile.id.clone());
        }
        let rt = st.runtime.lock().await;
        (rt.connection.status == ConnectionStatus::Connected, true)
    };
    persist_emit_and_tray(&app).await;
    emit_toast(&app, "success", &format!("Saved routing profile `{}`", profile.name));
    if was_connected && is_active {
        if let Err(e) = connect_internal_with_options(&app, true).await {
            emit_toast(&app, "error", &e);
        }
    }
    Ok(profile)
}

#[tauri::command]
pub async fn import_routing_profile(
    app: AppHandle,
    raw: String,
    subscription_id: Option<String>,
) -> Result<RoutingProfile, String> {
    let mut profile = routing::parse_routing_value(&raw)?;
    let was_connected = {
        let st = app.state::<AppState>();
        let mut p = st.persisted.write().await;
        profile.id = format!("user-{}", uuid::Uuid::new_v4().simple());
        profile.source = match subscription_id.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            Some(sid) => RoutingSource::Subscription {
                subscription_id: sid.to_string(),
            },
            None => RoutingSource::User,
        };
        p.settings.active_routing_id = Some(profile.id.clone());
        p.routing_profiles.push(profile.clone());
        let rt = st.runtime.lock().await;
        rt.connection.status == ConnectionStatus::Connected
    };
    persist_emit_and_tray(&app).await;
    emit_toast(&app, "success", &format!("Imported routing profile `{}`", profile.name));
    if was_connected {
        if let Err(e) = connect_internal_with_options(&app, true).await {
            emit_toast(&app, "error", &e);
        }
    }
    Ok(profile)
}

static GEO_DOWNLOAD_LOCK: Mutex<()> = Mutex::const_new(());
static GEO_TMP_SEQ: AtomicU64 = AtomicU64::new(1);

pub fn is_trusted_geo_asset_host(host: &str) -> bool {
    let low = host.trim().trim_end_matches('.').to_ascii_lowercase();
    matches!(
        low.as_str(),
        "github.com"
            | "raw.githubusercontent.com"
            | "objects.githubusercontent.com"
            | "release-assets.githubusercontent.com"
            | "cdn.jsdelivr.net"
    )
}

fn is_github_host(host: &str) -> bool {
    let low = host.trim().trim_end_matches('.').to_ascii_lowercase();
    low == "github.com" || low.ends_with(".githubusercontent.com")
}

#[tauri::command]
pub async fn download_geo_asset(
    app: AppHandle,
    kind: String,
    url: String,
    profile_id: Option<String>,
) -> Result<i64, String> {
    let _geo_guard = GEO_DOWNLOAD_LOCK.lock().await;
    let kind_clean = kind.trim().to_lowercase();
    let (file_name, sibling_name) = match kind_clean.as_str() {
        "geoip" => ("geoip.dat", "geosite.dat"),
        "geosite" => ("geosite.dat", "geoip.dat"),
        _ => return Err("Geo asset kind must be `geoip` or `geosite`".into()),
    };
    let url_clean = url.trim().to_string();
    let parsed = url::Url::parse(&url_clean).map_err(|e| format!("Invalid URL: {}", e))?;
    if parsed.scheme() != "https" {
        return Err("Geo asset URL must use https://".into());
    }
    if subscription::is_local_or_private_url(&parsed) {
        return Err("Geo asset URL must not target a private or loopback address".into());
    }
    let host = parsed
        .host_str()
        .ok_or_else(|| "Geo asset URL is missing a host".to_string())?
        .to_string();

    let (ua, data_dir, custom_paths, is_sub_profile) = {
        let st = app.state::<AppState>();
        let p = st.persisted.read().await;
        let is_sub = profile_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .and_then(|pid| p.routing_profiles.iter().find(|r| r.id == pid))
            .map(|r| matches!(r.source, RoutingSource::Subscription { .. }))
            .unwrap_or(false);
        (
            subscription::resolve_user_agent(&p.settings.tunnel),
            st.data_dir.clone(),
            p.settings.custom_core_paths.clone(),
            is_sub,
        )
    };
    if is_sub_profile && !is_trusted_geo_asset_host(&host) {
        return Err(format!(
            "Refusing untrusted geo asset host `{}` for subscription routing profile",
            host
        ));
    }

    const MAX_GEO_ASSET_BYTES: usize = 64 * 1024 * 1024;
    const MAX_GEO_CHECKSUM_BYTES: usize = 64 * 1024;
    let initial = parsed.clone();
    let redirect_policy = reqwest::redirect::Policy::custom(move |attempt| {
        match subscription::validate_redirect_target(&initial, attempt.previous(), attempt.url()) {
            Ok(()) => attempt.follow(),
            Err(msg) => attempt.error(msg),
        }
    });
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(90))
        .redirect(redirect_policy)
        .dns_resolver(Arc::new(subscription::SafeDnsResolver))
        .user_agent(ua)
        .build()
        .map_err(|e| e.to_string())?;
    let resp = client
        .get(&url_clean)
        .send()
        .await
        .map_err(|e| format!("Failed to download {}: {}", file_name, e))?;
    if !resp.status().is_success() {
        return Err(format!("Failed to download {}: HTTP {}", file_name, resp.status()));
    }
    let bytes = subscription::read_bounded_bytes(resp, MAX_GEO_ASSET_BYTES, file_name).await?;
    if bytes.len() < 1024 {
        return Err(format!("Downloaded {} looks too small ({} bytes)", file_name, bytes.len()));
    }

    // Verify SHA-256 sidecar checksum (fail-closed for GitHub hosts; best-effort verified elsewhere).
    let checksum_url = format!("{}.sha256sum", url_clean);
    let github_host = is_github_host(&host);
    let mut expected_sha256: Option<String> = None;
    match client
        .get(&checksum_url)
        .timeout(std::time::Duration::from_secs(20))
        .send()
        .await
    {
        Ok(cs_resp) if cs_resp.status().is_success() => {
            if let Ok(cs_bytes) =
                subscription::read_bounded_bytes(cs_resp, MAX_GEO_CHECKSUM_BYTES, "geo checksum")
                    .await
            {
                let cs_text = String::from_utf8_lossy(&cs_bytes);
                expected_sha256 = cores::parse_sha256_from_checksum_text(&cs_text, file_name);
            }
        }
        _ => {}
    }
    if let Some(exp) = expected_sha256 {
        cores::verify_sha256(&bytes, &exp)
            .map_err(|e| format!("Integrity check failed for {}: {}", file_name, e))?;
    } else if github_host {
        return Err(format!(
            "Refusing to install {}: missing verified .sha256sum checksum from {}",
            file_name, host
        ));
    }

    config_gen::parse_geodata_codes_bytes(&bytes).map_err(|e| {
        format!(
            "Downloaded {} is not a valid Xray geodata archive: {}",
            file_name, e
        )
    })?;

    let cores_dir = data_dir.join("cores");
    storage::ensure_private_dir(&cores_dir).map_err(|e| e.to_string())?;

    // Preserve the sibling `.dat` file so `find_xray_asset_dir` returning `data_dir/cores` never hides it.
    let sibling_dest = cores_dir.join(sibling_name);
    let sibling_dest_valid = sibling_dest.is_file()
        && config_gen::parse_geodata_codes_file(&sibling_dest).is_ok();
    if !sibling_dest_valid {
        let xray_bin = core_manager::resolve_binary_path(CoreBackend::Xray, &data_dir, &custom_paths);
        if let Some(existing_dir) = config_gen::find_xray_asset_dir(&data_dir, xray_bin.as_deref()) {
            let sibling_src = existing_dir.join(sibling_name);
            if sibling_src.is_file()
                && sibling_src != sibling_dest
                && config_gen::parse_geodata_codes_file(&sibling_src).is_ok()
            {
                let _ = std::fs::copy(&sibling_src, &sibling_dest);
            }
        }
    }

    let dest = cores_dir.join(file_name);
    let seq = GEO_TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp = cores_dir.join(format!("{}.{}.{}.tmp", file_name, std::process::id(), seq));
    if let Err(e) = storage::write_private_file(&tmp, &bytes) {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("write temp {}: {}", file_name, e));
    }
    std::fs::rename(&tmp, &dest).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        e.to_string()
    })?;

    let updated_at = now_ms();
    if let Some(pid) = profile_id.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        let st = app.state::<AppState>();
        let mut p = st.persisted.write().await;
        if let Some(prof) = p.routing_profiles.iter_mut().find(|r| r.id == pid) {
            if kind_clean == "geoip" {
                prof.geoip_url = url_clean;
                prof.geoip_updated_at = Some(updated_at);
            } else {
                prof.geosite_url = url_clean;
                prof.geosite_updated_at = Some(updated_at);
            }
        }
    }
    persist_emit_and_tray(&app).await;
    emit_toast(&app, "success", &format!("Updated {}", file_name));
    Ok(updated_at)
}

#[tauri::command]
pub async fn delete_routing_profile(app: AppHandle, profile_id: String) -> Result<(), String> {
    if profile_id == "default" {
        return Err("Cannot delete the Default routing profile".into());
    }
    let (was_connected, deleted_active) = {
        let st = app.state::<AppState>();
        let mut p = st.persisted.write().await;
        let was_active = p.settings.active_routing_id.as_deref() == Some(profile_id.as_str());
        p.routing_profiles.retain(|r| r.id != profile_id);
        if was_active {
            p.settings.active_routing_id = Some("default".into());
        }
        let rt = st.runtime.lock().await;
        (rt.connection.status == ConnectionStatus::Connected, was_active)
    };
    persist_emit_and_tray(&app).await;
    if was_connected && deleted_active {
        if let Err(e) = connect_internal_with_options(&app, true).await {
            emit_toast(&app, "error", &e);
        }
    }
    Ok(())
}

#[tauri::command]
pub async fn select_routing_profile(app: AppHandle, profile_id: String) -> Result<(), String> {
    let was_connected = {
        let st = app.state::<AppState>();
        let mut p = st.persisted.write().await;
        if !p.routing_profiles.iter().any(|r| r.id == profile_id) {
            return Err("Routing profile not found".into());
        }
        p.settings.active_routing_id = Some(profile_id);
        let rt = st.runtime.lock().await;
        rt.connection.status == ConnectionStatus::Connected
    };
    persist_emit_and_tray(&app).await;
    if was_connected {
        if let Err(e) = connect_internal_with_options(&app, true).await {
            emit_toast(&app, "error", &e);
        }
    }
    Ok(())
}

#[tauri::command]
pub fn validate_routing_json(json_str: String) -> Result<RoutingProfile, String> {
    routing::validate_routing_json(&json_str)
}

#[tauri::command]
pub async fn discover_installed_apps() -> Vec<InstalledApp> {
    tokio::task::spawn_blocking(routing::discover_installed_apps)
        .await
        .unwrap_or_default()
}

#[tauri::command]
pub async fn get_server_raw_config(app: AppHandle, id: String) -> Result<String, String> {
    let st = app.state::<AppState>();
    let p = st.persisted.read().await;
    let srv = p
        .servers
        .iter()
        .find(|s| s.id == id)
        .ok_or_else(|| "Server not found".to_string())?;
    if let Some(ref raw_json) = srv.raw_json {
        if !raw_json.is_empty() {
            return Ok(raw_json.clone());
        }
    }
    Ok(srv.raw_uri.clone())
}

#[tauri::command]
pub async fn preview_core_config(
    app: AppHandle,
    server_id: Option<String>,
) -> Result<GeneratedConfigPreview, String> {
    let st = app.state::<AppState>();
    let (server, settings, routing_opt, data_dir, privacy_mode) = {
        let p = st.persisted.read().await;
        let server = if let Some(id) = server_id {
            p.servers
                .iter()
                .find(|s| s.id == id)
                .cloned()
                .ok_or_else(|| "Server not found".to_string())?
        } else {
            resolve_target_server(&p)?
        };
        (
            server,
            p.settings.clone(),
            active_routing(&p).cloned(),
            st.data_dir.clone(),
            p.settings.privacy_mode,
        )
    };
    let mut preview = tokio::task::spawn_blocking(move || {
        let xray_bin = core_manager::resolve_binary_path(
            CoreBackend::Xray,
            &data_dir,
            &settings.custom_core_paths,
        );
        let asset_dir = config_gen::find_xray_asset_dir(&data_dir, xray_bin.as_deref());
        config_gen::generate_config(
            &server,
            &settings,
            routing_opt.as_ref(),
            "<generated-at-connect>",
            asset_dir.as_deref(),
        )
    })
    .await
    .map_err(|e| e.to_string())??;
    if privacy_mode {
        redact_config_preview(&mut preview);
    }
    Ok(preview)
}

#[tauri::command]
pub async fn detect_cores(app: AppHandle) -> Result<Vec<CoreBinaryInfo>, String> {
    let detected = refresh_cores_and_privileges(&app).await;
    persist_emit_and_tray(&app).await;
    Ok(detected)
}

#[tauri::command]
pub async fn download_core(app: AppHandle, backend: CoreBackend) -> Result<CoreBinaryInfo, String> {
    let st = app.state::<AppState>();
    let (custom, ks_cfg) = {
        let p = st.persisted.read().await;
        (
            p.settings.custom_core_paths.clone(),
            p.settings.tunnel.kill_switch.clone(),
        )
    };
    let data_dir = st.data_dir.clone();
    let info = cores::download_and_install_core(&app, &data_dir, backend, &custom).await?;
    let _ = refresh_cores_and_privileges(&app).await;
    let core_paths = core_manager::resolve_all_core_binary_paths(&data_dir, &custom);
    {
        let mut ks = st.kill_switch.lock().await;
        let _ = ks.refresh_core_paths(&data_dir, &ks_cfg, &core_paths);
    }
    persist_emit_and_tray(&app).await;
    emit_toast(
        &app,
        "success",
        &format!("Installed {} ({})", backend.label(), info.version.as_deref().unwrap_or("ready")),
    );
    Ok(info)
}

#[tauri::command]
pub async fn grant_tun_privilege(app: AppHandle, backend: CoreBackend) -> Result<String, String> {
    let st = app.state::<AppState>();
    let custom = st.persisted.read().await.settings.custom_core_paths.clone();
    let data_dir = st.data_dir.clone();
    let (path, source) = core_manager::resolve_binary_with_source(backend, &data_dir, &custom)
        .ok_or_else(|| format!("{} binary not found", backend.label()))?;
    if source == "custom" || source == "system" {
        return Err(format!(
            "Automatic TUN privilege elevation is disabled for `{}` core paths for security reasons. Apply setcap manually if you trust this binary.",
            source
        ));
    }
    let canon = cores::validate_cap_target_path(&path)?;
    let promoted_check = if source == "downloaded" {
        canon
            .file_name()
            .map(|n| PathBuf::from(cores::LINUX_PRIVILEGED_CORES_DIR).join(n))
    } else {
        None
    };
    let msg = tokio::task::spawn_blocking(move || cores::grant_tun_capability(&canon))
        .await
        .map_err(|e| e.to_string())??;
    if let Some(promoted) = promoted_check {
        if promoted.is_file() {
            let _ = std::fs::remove_file(&path);
        }
    }
    let _ = refresh_cores_and_privileges(&app).await;
    persist_emit_and_tray(&app).await;
    emit_toast(&app, "success", &msg);
    Ok(msg)
}

#[tauri::command]
pub async fn setup_linux_privileges(app: AppHandle) -> Result<String, String> {
    let st = app.state::<AppState>();
    let custom = st.persisted.read().await.settings.custom_core_paths.clone();
    let data_dir = st.data_dir.clone();
    let current = core_manager::detect_core_binaries(&data_dir, &custom);
    let mut bins: Vec<PathBuf> = Vec::new();
    let mut downloaded_to_cleanup: Vec<PathBuf> = Vec::new();
    for c in current.iter().filter(|c| c.available && !c.has_tun_privilege) {
        if c.source == "custom" || c.source == "system" {
            return Err(format!(
                "Automatic TUN privilege elevation is disabled for `{}` core paths for security reasons ({}). Remove the override or apply setcap manually.",
                c.source,
                c.backend.label()
            ));
        }
        if let Some(ref p) = c.path {
            let canon = cores::validate_cap_target_path(&PathBuf::from(p))?;
            if c.source == "downloaded" {
                downloaded_to_cleanup.push(canon.clone());
            }
            bins.push(canon);
        }
    }
    let need_polkit =
        !cores::check_dns_polkit_rule_installed() || !cores::check_killswitch_polkit_rule_installed();
    let msg = tokio::task::spawn_blocking(move || cores::install_linux_privileges_once(&bins, need_polkit))
        .await
        .map_err(|e| e.to_string())??;
    for old_dl in downloaded_to_cleanup {
        if let Some(name) = old_dl.file_name() {
            if PathBuf::from(cores::LINUX_PRIVILEGED_CORES_DIR)
                .join(name)
                .is_file()
            {
                let _ = std::fs::remove_file(&old_dl);
            }
        }
    }
    let _ = refresh_cores_and_privileges(&app).await;
    persist_emit_and_tray(&app).await;
    emit_toast(&app, "success", &msg);
    Ok(msg)
}

#[tauri::command]
pub async fn remove_linux_polkit_rule(app: AppHandle) -> Result<String, String> {
    let st = app.state::<AppState>();
    let data_dir = st.data_dir.clone();
    let msg = tokio::task::spawn_blocking(cores::remove_linux_polkit_rule)
        .await
        .map_err(|e| e.to_string())??;
    {
        st.kill_switch.lock().await.mark_externally_disabled(&data_dir);
    }
    {
        let mut p = st.persisted.write().await;
        p.settings.tunnel.kill_switch.mode = KillSwitchMode::Off;
    }
    let _ = refresh_cores_and_privileges(&app).await;
    persist_emit_and_tray(&app).await;
    emit_toast(&app, "info", &msg);
    Ok(msg)
}

#[tauri::command]
pub async fn get_about_info(app: AppHandle) -> Result<SystemAboutInfo, String> {
    let st = app.state::<AppState>();
    let hwid_override = st.persisted.read().await.settings.hwid_override.clone();
    let cores = refresh_cores_and_privileges(&app).await;
    Ok(core_manager::get_system_about_info(
        &st.data_dir,
        hwid_override.as_deref(),
        cores,
    ))
}

#[tauri::command]
pub async fn regenerate_hwid(app: AppHandle) -> Result<DeviceIdentityInfo, String> {
    {
        let st = app.state::<AppState>();
        let mut p = st.persisted.write().await;
        p.settings.hwid_override = Some(uuid::Uuid::new_v4().to_string());
    }
    let identity = refresh_device_identity(&app).await;
    persist_emit_and_tray(&app).await;
    Ok(identity)
}

#[tauri::command]
pub async fn reset_hwid(app: AppHandle) -> Result<DeviceIdentityInfo, String> {
    {
        let st = app.state::<AppState>();
        let mut p = st.persisted.write().await;
        p.settings.hwid_override = None;
    }
    let identity = refresh_device_identity(&app).await;
    persist_emit_and_tray(&app).await;
    Ok(identity)
}

#[tauri::command]
pub async fn reset_user_data(app: AppHandle) -> Result<(), String> {
    let _ = disable_kill_switch_internal(&app).await;
    disconnect_internal(&app).await;
    let st = app.state::<AppState>();
    {
        let mut p = st.persisted.write().await;
        p.servers.clear();
        p.subscriptions.clear();
        p.routing_profiles = vec![RoutingProfile::default_profile()];
        p.settings.active_server_id = None;
        p.settings.active_routing_id = Some("default".into());
    }
    persist_emit_and_tray(&app).await;
    emit_toast(&app, "info", "User data cleared");
    Ok(())
}

#[tauri::command]
pub async fn reset_settings(app: AppHandle) -> Result<(), String> {
    let _ = disable_kill_switch_internal(&app).await;
    disconnect_internal(&app).await;
    let st = app.state::<AppState>();
    {
        let mut p = st.persisted.write().await;
        let active_srv = p.settings.active_server_id.clone();
        let active_rt = p.settings.active_routing_id.clone();
        p.settings = AppSettings::default();
        p.settings.active_server_id = active_srv;
        p.settings.active_routing_id = active_rt;
    }
    let _ = refresh_cores_and_privileges(&app).await;
    let _ = refresh_device_identity(&app).await;
    st.scheduler_notify.notify_waiters();
    persist_emit_and_tray(&app).await;
    emit_toast(&app, "info", "Settings reset to defaults");
    Ok(())
}

#[tauri::command]
pub async fn reset_tun_config(app: AppHandle) -> Result<(), String> {
    let was_connected = {
        let st = app.state::<AppState>();
        let mut p = st.persisted.write().await;
        p.settings.advanced.tun_enabled = true;
        p.settings.advanced.tun_stack = "mixed".into();
        p.settings.advanced.tun_config_preset = "default".into();
        p.settings.advanced.enable_dns_for_tun = true;
        p.settings.advanced.excluded_routes.clear();
        p.settings.transport_mode = TransportMode::TunProxy;
        let rt = st.runtime.lock().await;
        rt.connection.status == ConnectionStatus::Connected
    };
    persist_emit_and_tray(&app).await;
    if was_connected {
        if let Err(e) = connect_internal_ex(&app, false, true).await {
            emit_toast(&app, "error", &e);
        }
    }
    emit_toast(&app, "info", "TUN configuration reset");
    Ok(())
}

#[tauri::command]
pub async fn restart_background_service(app: AppHandle) -> Result<(), String> {
    let was_connected = {
        let st = app.state::<AppState>();
        let rt = st.runtime.lock().await;
        rt.connection.status == ConnectionStatus::Connected
    };
    if !was_connected {
        let st = app.state::<AppState>();
        core_manager::cleanup_orphaned_processes(&st.data_dir);
    }
    let _ = refresh_cores_and_privileges(&app).await;
    if was_connected {
        // Reconnect atomically while preserving any active Session Kill Switch firewall rules.
        connect_internal_ex(&app, false, true).await?;
    } else {
        persist_emit_and_tray(&app).await;
    }
    emit_toast(&app, "success", "Background core service restarted");
    Ok(())
}

#[tauri::command]
pub async fn regenerate_inbound_credentials(app: AppHandle, kind: String) -> Result<(), String> {
    let st = app.state::<AppState>();
    {
        let mut p = st.persisted.write().await;
        let pwd = generate_inbound_password();
        if kind == "http" {
            p.settings.tunnel.http.username = "prism".into();
            p.settings.tunnel.http.password = pwd;
        } else {
            p.settings.tunnel.socks.username = "prism".into();
            p.settings.tunnel.socks.password = pwd;
        }
    }
    persist_emit_and_tray(&app).await;
    Ok(())
}

#[tauri::command]
pub async fn get_core_logs(app: AppHandle) -> Result<Vec<LogEntry>, String> {
    let st = app.state::<AppState>();
    let rt = st.runtime.lock().await;
    let logs = rt.logs.lock().map_err(|_| "log lock poisoned".to_string())?;
    Ok(logs.iter().cloned().collect())
}

#[tauri::command]
pub async fn clear_core_logs(app: AppHandle) -> Result<(), String> {
    let st = app.state::<AppState>();
    let rt = st.runtime.lock().await;
    let mut logs = rt.logs.lock().map_err(|_| "log lock poisoned".to_string())?;
    logs.clear();
    Ok(())
}

#[tauri::command]
pub async fn run_network_diagnostics(
    app: AppHandle,
) -> Result<diagnostics::NetworkDiagnosticsReport, String> {
    let (target, vpn_connected) = {
        let st = app.state::<AppState>();
        let p = st.persisted.read().await;
        let rt = st.runtime.lock().await;
        let active_server = rt
            .connection
            .server_id
            .as_deref()
            .and_then(|sid| p.servers.iter().find(|s| s.id == sid));
        let t2p_auth = rt.tun2proxy_session.as_ref().and_then(|sess| sess.socks_auth.as_ref());
        let target = resolve_diagnostics_target(&p.settings, &rt.connection, active_server, t2p_auth);
        let connected = rt.connection.status == ConnectionStatus::Connected;
        (target, connected)
    };
    diagnostics::run_full_diagnostics(target, vpn_connected).await
}

#[tauri::command]
pub async fn check_service_availability(
    app: AppHandle,
    target: Option<String>,
) -> Result<Vec<diagnostics::ServiceCheckItem>, String> {
    let proxy_target = {
        let st = app.state::<AppState>();
        let p = st.persisted.read().await;
        let rt = st.runtime.lock().await;
        let active_server = rt
            .connection
            .server_id
            .as_deref()
            .and_then(|sid| p.servers.iter().find(|s| s.id == sid));
        let t2p_auth = rt.tun2proxy_session.as_ref().and_then(|sess| sess.socks_auth.as_ref());
        resolve_diagnostics_target(&p.settings, &rt.connection, active_server, t2p_auth)
    };
    diagnostics::check_services(proxy_target, target).await
}

#[tauri::command]
pub async fn set_kill_switch_settings(
    app: AppHandle,
    settings: KillSwitchSettings,
) -> Result<(), String> {
    apply_kill_switch_internal(&app, settings).await
}

#[tauri::command]
pub async fn disable_kill_switch(app: AppHandle) -> Result<(), String> {
    disable_kill_switch_internal(&app).await
}

#[tauri::command]
pub async fn relaunch_as_admin(app: AppHandle) -> Result<(), String> {
    crate::killswitch::relaunch_as_admin()?;
    app.exit(0);
    Ok(())
}

#[tauri::command]
pub async fn quit_app(app: AppHandle) -> Result<(), String> {
    quit_internal(&app).await;
    Ok(())
}

#[cfg(test)]
mod security_tests {
    use super::*;

    #[test]
    fn enforces_subscription_tls_policy_and_resets_insecure() {
        let mut node = parser::parse_uri(
            "trojan://pw@t.example.com:443?security=tls&allowInsecure=1#T",
            Some("sub1"),
        )
        .unwrap();
        assert!(matches!(&node.config, ProtocolConfig::Trojan(t) if t.tls.insecure));
        enforce_subscription_tls_policy(&mut node, false);
        assert!(matches!(&node.config, ProtocolConfig::Trojan(t) if !t.tls.insecure));

        // Re-parse insecure node: sub_allow_insecure=true permits it to remain insecure.
        let mut insecure_node = parser::parse_uri(
            "trojan://pw@t.example.com:443?security=tls&allowInsecure=1#T",
            Some("sub1"),
        )
        .unwrap();
        enforce_subscription_tls_policy(&mut insecure_node, true);
        assert!(matches!(&insecure_node.config, ProtocolConfig::Trojan(t) if t.tls.insecure));

        // Secure node MUST NEVER be downgraded to insecure=true by subscription flag!
        let mut secure_node = parser::parse_uri(
            "trojan://pw@t.example.com:443?security=tls#T-Secure",
            Some("sub1"),
        )
        .unwrap();
        assert!(matches!(&secure_node.config, ProtocolConfig::Trojan(t) if !t.tls.insecure));
        enforce_subscription_tls_policy(&mut secure_node, true);
        assert!(matches!(&secure_node.config, ProtocolConfig::Trojan(t) if !t.tls.insecure));
    }

    #[test]
    fn resolve_diagnostics_target_uses_direct_tun_for_tun_proxy_and_tun_only() {
        let mut settings = AppSettings::default();
        settings.core_backend = CoreBackend::SingBox;
        settings.advanced.tun_enabled = true;
        let mut conn = ConnectionInfo::default();
        conn.status = ConnectionStatus::Connected;
        conn.effective_backend = CoreBackend::SingBox;

        settings.transport_mode = TransportMode::TunProxy;
        assert!(matches!(
            resolve_diagnostics_target(&settings, &conn, None, None),
            Some(pinger::ProxyPingTarget::DirectTun)
        ));

        settings.transport_mode = TransportMode::TunOnly;
        assert!(matches!(
            resolve_diagnostics_target(&settings, &conn, None, None),
            Some(pinger::ProxyPingTarget::DirectTun)
        ));

        settings.transport_mode = TransportMode::ProxyOnly;
        assert!(matches!(
            resolve_diagnostics_target(&settings, &conn, None, None),
            Some(pinger::ProxyPingTarget::Http { .. })
        ));
    }

    #[test]
    fn enforces_auto_auth_when_allow_lan_is_enabled() {
        let mut tun = TunnelSettings::default();
        tun.allow_lan = true;
        tun.socks.auth_mode = InboundAuthMode::None;
        tun.http.auth_mode = InboundAuthMode::None;
        let changed = enforce_lan_inbound_auth(&mut tun);
        assert!(changed);
        assert_eq!(tun.socks.auth_mode, InboundAuthMode::Auto);
        assert_eq!(tun.socks.password.len(), 32);
        assert_eq!(tun.http.auth_mode, InboundAuthMode::Auto);
        assert_eq!(tun.http.password.len(), 32);
    }

    #[test]
    fn validates_trusted_geo_asset_hosts() {
        assert!(is_trusted_geo_asset_host("github.com"));
        assert!(is_trusted_geo_asset_host("raw.githubusercontent.com"));
        assert!(is_trusted_geo_asset_host("cdn.jsdelivr.net"));
        assert!(is_trusted_geo_asset_host("GITHUB.COM."));
        assert!(!is_trusted_geo_asset_host("evil.example.com"));
        assert!(!is_trusted_geo_asset_host("github.com.evil.test"));
    }

    #[test]
    fn redacts_config_preview_secrets_and_proxy_urls() {
        let mut preview = GeneratedConfigPreview {
            backend: CoreBackend::Tun2Proxy,
            effective_backend: CoreBackend::Tun2Proxy,
            auto_fallback_reason: None,
            mode: TransportMode::TunProxy,
            primary_name: "tun2proxy CLI".into(),
            primary_config: "tun2proxy --proxy socks5://prism:topsecret@127.0.0.1:10808 --tun prism0".into(),
            secondary_name: Some("sing-box.json".into()),
            secondary_config: Some(
                serde_json::json!({
                    "outbounds": [
                        {
                            "type": "trojan",
                            "password": "my-real-password",
                            "uuid": "11111111-1111-1111-1111-111111111111"
                        },
                        {
                            "protocol": "vless",
                            "settings": {
                                "address": "1.2.3.4",
                                "port": 443,
                                "id": "22222222-2222-2222-2222-222222222222",
                                "encryption": "none"
                            }
                        }
                    ],
                    "inbounds": [{
                        "users": [{ "username": "prism", "password": "inbound-password" }]
                    }]
                })
                .to_string(),
            ),
            cli_args: vec!["--proxy".into(), "socks5://prism:topsecret@127.0.0.1:10808".into()],
            warnings: vec![],
        };
        redact_config_preview(&mut preview);
        assert!(!preview.primary_config.contains("topsecret"));
        assert!(preview.primary_config.contains("socks5://prism:***@127.0.0.1:10808"));
        assert!(!preview.cli_args[1].contains("topsecret"));
        let sec = preview.secondary_config.unwrap();
        assert!(!sec.contains("my-real-password"));
        assert!(!sec.contains("inbound-password"));
        assert!(!sec.contains("11111111-1111-1111-1111-111111111111"));
        assert!(!sec.contains("22222222-2222-2222-2222-222222222222"));
        let sec_json: serde_json::Value = serde_json::from_str(&sec).unwrap();
        assert_eq!(sec_json["outbounds"][1]["settings"]["id"], "***");
    }
}
