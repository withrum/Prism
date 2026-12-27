//! System-wide Kill Switch orchestrator, disk-persisted failsafe state, and CLI recovery.

#[cfg(target_os = "linux")]
pub mod linux;
pub mod policy;
#[cfg(not(any(target_os = "linux", target_os = "windows")))]
pub mod unsupported;
#[cfg(target_os = "windows")]
pub mod windows;

pub use policy::{KillSwitchPolicy, PRISM_FWMARK};

use crate::config_gen::TUN_INTERFACE_NAME;
use crate::models::{
    now_ms, AppSettings, ConnectionStatus, KillSwitchMode, KillSwitchSettings, KillSwitchStatus,
};
use crate::storage::{self, KillSwitchDiskState};
use std::net::IpAddr;
use std::path::{Path, PathBuf};

/// Platform-specific firewall backend (Linux nftables, Windows WFP, or stub).
pub trait KillSwitchBackend: Send {
    fn backend_name(&self) -> &'static str;
    fn has_privilege(&self) -> bool;
    fn apply(
        &mut self,
        policy: &KillSwitchPolicy,
        core_exe_paths: &[PathBuf],
    ) -> Result<(), String>;
    fn disable(&mut self) -> Result<(), String>;
    fn probe_active(&self) -> Option<bool>;
    fn sync_tun_interface(&mut self, _iface: &str, _mode: KillSwitchMode) -> Result<(), String> {
        Ok(())
    }
    fn clear_tun_interface(&mut self, _mode: KillSwitchMode) -> Result<(), String> {
        Ok(())
    }
}

pub fn create_platform_backend() -> Box<dyn KillSwitchBackend> {
    #[cfg(target_os = "linux")]
    {
        Box::new(linux::LinuxKillSwitch::default())
    }
    #[cfg(target_os = "windows")]
    {
        Box::new(windows::WindowsKillSwitch::default())
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        Box::new(unsupported::UnsupportedKillSwitch::default())
    }
}

pub fn detect_host_upstream_dns() -> Vec<IpAddr> {
    #[cfg(target_os = "linux")]
    {
        linux::detect_host_upstream_dns()
    }
    #[cfg(target_os = "windows")]
    {
        windows::detect_host_upstream_dns()
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        Vec::new()
    }
}

pub fn is_nft_available() -> bool {
    #[cfg(target_os = "linux")]
    {
        linux::find_nft_binary().is_some()
    }
    #[cfg(not(target_os = "linux"))]
    {
        false
    }
}

pub fn relaunch_as_admin() -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        windows::relaunch_elevated("")
    }
    #[cfg(not(target_os = "windows"))]
    {
        Err("Administrator relaunch is only supported on Windows.".into())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CliDisableArgs {
    pub data_dir: Option<PathBuf>,
    pub elevated_recovery: bool,
}

/// Parse `--disable-killswitch` / `--reset-killswitch` headless recovery flags.
pub fn parse_cli_args(args: &[String]) -> Option<CliDisableArgs> {
    let mut disable = false;
    let mut elevated_recovery = false;
    let mut data_dir = None;

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--disable-killswitch" | "--reset-killswitch" => {
                disable = true;
                i += 1;
            }
            "--elevated-recovery" => {
                elevated_recovery = true;
                i += 1;
            }
            "--data-dir" => {
                if let Some(val) = args.get(i + 1) {
                    data_dir = Some(PathBuf::from(val));
                    i += 2;
                } else {
                    i += 1;
                }
            }
            _ => i += 1,
        }
    }
    if disable {
        Some(CliDisableArgs {
            data_dir,
            elevated_recovery,
        })
    } else {
        None
    }
}

/// Quotes a single CLI argument using standard Win32 `CommandLineToArgvW` rules.
pub fn quote_windows_cli_arg(arg: &str) -> String {
    if !arg.is_empty() && !arg.chars().any(|c| matches!(c, ' ' | '\t' | '\n' | '\r' | '"')) {
        return arg.to_string();
    }
    let mut out = String::with_capacity(arg.len() + 2);
    out.push('"');
    let mut backslashes = 0usize;
    for ch in arg.chars() {
        match ch {
            '\\' => {
                backslashes += 1;
            }
            '"' => {
                for _ in 0..(backslashes * 2 + 1) {
                    out.push('\\');
                }
                out.push('"');
                backslashes = 0;
            }
            _ => {
                for _ in 0..backslashes {
                    out.push('\\');
                }
                backslashes = 0;
                out.push(ch);
            }
        }
    }
    for _ in 0..(backslashes * 2) {
        out.push('\\');
    }
    out.push('"');
    out
}

/// Headless emergency recovery executed before Tauri/WebView starts.
pub fn handle_cli_disable(data_dir: &Path, elevated_recovery: bool) -> i32 {
    #[cfg(target_os = "windows")]
    {
        if !windows::is_process_elevated() && !elevated_recovery {
            let mut cmd_args = String::from("--disable-killswitch --elevated-recovery");
            let d = data_dir.to_string_lossy();
            if !d.is_empty() {
                cmd_args.push_str(&format!(" --data-dir {}", quote_windows_cli_arg(&d)));
            }
            match windows::relaunch_elevated(&cmd_args) {
                Ok(()) => {
                    println!("Launched elevated Prism recovery prompt to clear WFP Kill Switch rules.");
                    return 0;
                }
                Err(e) => {
                    eprintln!("Failed to request Administrator elevation: {}", e);
                    return 1;
                }
            }
        }
    }
    let _ = elevated_recovery;

    let mut backend = create_platform_backend();
    let disable_res = backend.disable();

    // Always clear disk flags and persisted setting so next GUI launch stays unlocked.
    let disk_res = clear_killswitch_disk_and_setting(data_dir);

    match (disable_res, disk_res) {
        (Ok(()), Ok(())) => {
            println!("Prism Kill Switch disabled and persistent rules removed.");
            0
        }
        (Err(e), _) => {
            eprintln!("Failed to disable Kill Switch firewall rules: {}", e);
            #[cfg(target_os = "linux")]
            eprintln!("Manual recovery command:\n  {}", policy::MANUAL_LINUX_RECOVERY_CMD);
            1
        }
        (Ok(()), Err(e)) => {
            eprintln!(
                "Kill Switch firewall rules were removed, but updating state files failed: {}",
                e
            );
            1
        }
    }
}

pub fn clear_killswitch_disk_and_setting(data_dir: &Path) -> Result<(), String> {
    storage::clear_killswitch_armed(data_dir)?;
    let state_file = storage::state_path(data_dir);
    if state_file.is_file() {
        let mut st = storage::load_state(data_dir);
        if st.settings.tunnel.kill_switch.mode != KillSwitchMode::Off {
            st.settings.tunnel.kill_switch.mode = KillSwitchMode::Off;
            storage::save_state(data_dir, &st)?;
        }
    }
    Ok(())
}

/// Manages active Kill Switch firewall state, disk failsafe metadata, and server IP cache.
pub struct KillSwitchManager {
    backend: Box<dyn KillSwitchBackend>,
    disk: KillSwitchDiskState,
    armed: bool,
    armed_mode: Option<KillSwitchMode>,
    applied_policy: Option<KillSwitchPolicy>,
    applied_core_paths: Vec<PathBuf>,
    recovered_from_crash: bool,
    last_error: Option<String>,
}

impl Default for KillSwitchManager {
    fn default() -> Self {
        Self::new()
    }
}

impl KillSwitchManager {
    pub fn new() -> Self {
        Self {
            backend: create_platform_backend(),
            disk: KillSwitchDiskState::default(),
            armed: false,
            armed_mode: None,
            applied_policy: None,
            applied_core_paths: Vec::new(),
            recovered_from_crash: false,
            last_error: None,
        }
    }

    #[cfg(test)]
    fn with_backend(backend: Box<dyn KillSwitchBackend>) -> Self {
        Self {
            backend,
            disk: KillSwitchDiskState::default(),
            armed: false,
            armed_mode: None,
            applied_policy: None,
            applied_core_paths: Vec::new(),
            recovered_from_crash: false,
            last_error: None,
        }
    }

    pub fn backend_name(&self) -> &'static str {
        self.backend.backend_name()
    }

    pub fn has_privilege(&self) -> bool {
        self.backend.has_privilege()
    }

    pub fn is_armed(&self) -> bool {
        self.armed
    }

    pub fn is_blocking_session(&self) -> bool {
        self.armed && self.armed_mode == Some(KillSwitchMode::Session)
    }

    pub fn recovered_from_crash(&self) -> bool {
        self.recovered_from_crash
    }

    pub fn get_cached_server_ips(&self, server_id: &str) -> Vec<String> {
        self.disk
            .server_ip_cache
            .get(server_id)
            .cloned()
            .unwrap_or_default()
    }

    pub fn record_resolved_server_ips(
        &mut self,
        data_dir: &Path,
        server_id: &str,
        ips: Vec<String>,
    ) {
        let clean: Vec<String> = ips
            .into_iter()
            .filter(|s| s.parse::<IpAddr>().is_ok() && !crate::config_gen::is_private_or_loopback_ip(s))
            .take(8)
            .collect();
        if clean.is_empty() {
            return;
        }
        if self.disk.server_ip_cache.get(server_id) == Some(&clean) {
            return;
        }
        self.disk
            .server_ip_cache
            .insert(server_id.to_string(), clean);
        let _ = storage::save_killswitch_state(data_dir, &self.disk);
    }

    fn persist_armed(&mut self, data_dir: &Path, policy: &KillSwitchPolicy, pid: Option<u32>) {
        self.disk.armed = true;
        self.disk.armed_mode = policy.mode;
        self.disk.allow_lan = policy.allow_lan;
        self.disk.allow_ipv6_link_local = policy.allow_ipv6_link_local;
        self.disk.persist_on_reboot = policy.persist_on_reboot;
        self.disk.prism_pid = pid;
        self.disk.armed_at = Some(now_ms());
        let _ = storage::save_killswitch_state(data_dir, &self.disk);
    }

    fn persist_disarmed(&mut self, data_dir: &Path) {
        self.disk.armed = false;
        self.disk.armed_mode = KillSwitchMode::Off;
        self.disk.prism_pid = None;
        self.disk.armed_at = None;
        let _ = storage::save_killswitch_state(data_dir, &self.disk);
    }

    /// Reconcile disk state and actual OS firewall state on application startup.
    ///
    /// Security invariant (user-confirmed): if an active `Session` or `AlwaysOn` table is left
    /// behind after a crash, keep it active until the user disables it via the Failsafe banner
    /// or reconnects.
    pub fn init_on_startup(
        &mut self,
        data_dir: &Path,
        settings: &AppSettings,
        core_exe_paths: &[PathBuf],
    ) {
        self.disk = storage::load_killswitch_state(data_dir);
        let ks = &settings.tunnel.kill_switch;
        let os_active = self.backend.probe_active();
        let my_pid = std::process::id();

        if ks.mode == KillSwitchMode::AlwaysOn {
            let policy =
                KillSwitchPolicy::from_settings(TUN_INTERFACE_NAME, ks, KillSwitchMode::AlwaysOn);
            let crashed = self.disk.armed
                && self.disk.prism_pid.is_some()
                && self.disk.prism_pid != Some(my_pid);
            // Always re-apply AlwaysOn on startup so stale core ALE_APP_ID paths or changed flags refresh.
            match self.backend.apply(&policy, core_exe_paths) {
                Ok(()) => {
                    self.armed = true;
                    self.armed_mode = Some(KillSwitchMode::AlwaysOn);
                    self.applied_policy = Some(policy.clone());
                    self.applied_core_paths = core_exe_paths.to_vec();
                    self.recovered_from_crash = crashed || (os_active != Some(true) && self.disk.armed);
                    self.last_error = None;
                    self.persist_armed(data_dir, &policy, Some(my_pid));
                }
                Err(e) => {
                    if os_active == Some(true) {
                        self.armed = true;
                        self.armed_mode = Some(KillSwitchMode::AlwaysOn);
                        self.applied_policy = None;
                        self.applied_core_paths.clear();
                        self.recovered_from_crash = true;
                        self.last_error = Some(e);
                    } else {
                        self.armed = false;
                        self.armed_mode = None;
                        self.applied_policy = None;
                        self.applied_core_paths.clear();
                        self.recovered_from_crash = self.disk.armed;
                        self.last_error = Some(e);
                    }
                }
            }
            return;
        }

        // Mode is Off or Session.
        if os_active == Some(true) {
            self.armed = true;
            self.armed_mode = Some(if self.disk.armed_mode == KillSwitchMode::Off {
                KillSwitchMode::Session
            } else {
                self.disk.armed_mode
            });
            self.applied_policy = None;
            self.applied_core_paths.clear();
            self.recovered_from_crash = true;
            self.last_error = None;
        } else if os_active == Some(false)
            && self.disk.armed
            && self.disk.armed_mode != KillSwitchMode::Off
        {
            if ks.mode == KillSwitchMode::Session && self.disk.armed_mode == KillSwitchMode::Session
            {
                let policy = KillSwitchPolicy::from_settings(
                    TUN_INTERFACE_NAME,
                    ks,
                    KillSwitchMode::Session,
                );
                match self.backend.apply(&policy, core_exe_paths) {
                    Ok(()) => {
                        self.armed = true;
                        self.armed_mode = Some(KillSwitchMode::Session);
                        self.applied_policy = Some(policy.clone());
                        self.applied_core_paths = core_exe_paths.to_vec();
                        self.recovered_from_crash = true;
                        self.last_error = None;
                        self.persist_armed(data_dir, &policy, Some(my_pid));
                    }
                    Err(e) => {
                        self.armed = false;
                        self.armed_mode = None;
                        self.applied_policy = None;
                        self.applied_core_paths.clear();
                        self.recovered_from_crash = true;
                        self.last_error = Some(format!(
                            "Kill Switch was active before exit/reboot and could not be re-armed: {}",
                            e
                        ));
                        self.persist_disarmed(data_dir);
                    }
                }
            } else {
                self.armed = false;
                self.armed_mode = None;
                self.applied_policy = None;
                self.applied_core_paths.clear();
                self.recovered_from_crash = false;
                self.last_error = None;
                self.persist_disarmed(data_dir);
            }
        } else if os_active.is_none()
            && self.disk.armed
            && self.disk.armed_mode != KillSwitchMode::Off
        {
            self.armed = true;
            self.armed_mode = Some(self.disk.armed_mode);
            self.applied_policy = None;
            self.applied_core_paths.clear();
            self.recovered_from_crash = true;
            self.last_error = Some(
                "Unable to verify OS firewall state after previous session; disable Kill Switch or reconnect."
                    .into(),
            );
        } else {
            self.armed = false;
            self.armed_mode = None;
            self.applied_policy = None;
            self.applied_core_paths.clear();
            self.recovered_from_crash = false;
            self.last_error = None;
        }
    }

    pub fn arm_for_session(
        &mut self,
        data_dir: &Path,
        ks: &KillSwitchSettings,
        core_exe_paths: &[PathBuf],
    ) -> Result<(), String> {
        let mode = match ks.mode {
            KillSwitchMode::Off => return Ok(()),
            KillSwitchMode::Session => KillSwitchMode::Session,
            KillSwitchMode::AlwaysOn => KillSwitchMode::AlwaysOn,
        };
        let policy = KillSwitchPolicy::from_settings(TUN_INTERFACE_NAME, ks, mode);
        if self.armed
            && self.armed_mode == Some(mode)
            && self.applied_policy.as_ref() == Some(&policy)
            && self.applied_core_paths == core_exe_paths
            && self.backend.probe_active() == Some(true)
        {
            self.last_error = None;
            return Ok(());
        }
        match self.backend.apply(&policy, core_exe_paths) {
            Ok(()) => {
                self.armed = true;
                self.armed_mode = Some(mode);
                self.applied_policy = Some(policy.clone());
                self.applied_core_paths = core_exe_paths.to_vec();
                self.recovered_from_crash = false;
                self.last_error = None;
                self.persist_armed(data_dir, &policy, Some(std::process::id()));
                Ok(())
            }
            Err(e) => {
                self.last_error = Some(e.clone());
                Err(e)
            }
        }
    }

    pub fn apply_settings_change(
        &mut self,
        data_dir: &Path,
        ks: &KillSwitchSettings,
        is_connected: bool,
        core_exe_paths: &[PathBuf],
    ) -> Result<(), String> {
        match ks.mode {
            KillSwitchMode::Off => {
                if self.armed || self.backend.probe_active() == Some(true) {
                    if let Err(e) = self.backend.disable() {
                        self.last_error = Some(e.clone());
                        return Err(e);
                    }
                }
                self.armed = false;
                self.armed_mode = None;
                self.applied_policy = None;
                self.applied_core_paths.clear();
                self.recovered_from_crash = false;
                self.last_error = None;
                self.persist_disarmed(data_dir);
                Ok(())
            }
            KillSwitchMode::Session => {
                if is_connected || self.armed {
                    let policy = KillSwitchPolicy::from_settings(
                        TUN_INTERFACE_NAME,
                        ks,
                        KillSwitchMode::Session,
                    );
                    match self.backend.apply(&policy, core_exe_paths) {
                        Ok(()) => {
                            self.armed = true;
                            self.armed_mode = Some(KillSwitchMode::Session);
                            self.applied_policy = Some(policy.clone());
                            self.applied_core_paths = core_exe_paths.to_vec();
                            self.recovered_from_crash = false;
                            self.last_error = None;
                            self.persist_armed(data_dir, &policy, Some(std::process::id()));
                            if is_connected {
                                if let Err(e) = self
                                    .backend
                                    .sync_tun_interface(TUN_INTERFACE_NAME, KillSwitchMode::Session)
                                {
                                    self.last_error = Some(e);
                                }
                            }
                            Ok(())
                        }
                        Err(e) => {
                            self.last_error = Some(e.clone());
                            Err(e)
                        }
                    }
                } else {
                    self.last_error = None;
                    Ok(())
                }
            }
            KillSwitchMode::AlwaysOn => {
                let policy = KillSwitchPolicy::from_settings(
                    TUN_INTERFACE_NAME,
                    ks,
                    KillSwitchMode::AlwaysOn,
                );
                match self.backend.apply(&policy, core_exe_paths) {
                    Ok(()) => {
                        self.armed = true;
                        self.armed_mode = Some(KillSwitchMode::AlwaysOn);
                        self.applied_policy = Some(policy.clone());
                        self.applied_core_paths = core_exe_paths.to_vec();
                        self.recovered_from_crash = false;
                        self.last_error = None;
                        self.persist_armed(data_dir, &policy, Some(std::process::id()));
                        if is_connected {
                            if let Err(e) = self
                                .backend
                                .sync_tun_interface(TUN_INTERFACE_NAME, KillSwitchMode::AlwaysOn)
                            {
                                self.last_error = Some(e);
                            }
                        }
                        Ok(())
                    }
                    Err(e) => {
                        self.last_error = Some(e.clone());
                        Err(e)
                    }
                }
            }
        }
    }

    pub fn on_vpn_connected(&mut self, iface: &str) {
        self.recovered_from_crash = false;
        if let Some(mode) = self.armed_mode {
            if let Err(e) = self.backend.sync_tun_interface(iface, mode) {
                self.last_error = Some(e);
            }
        }
    }

    pub fn on_vpn_disconnected_manual(&mut self, data_dir: &Path, ks: &KillSwitchSettings) {
        if !self.armed {
            return;
        }
        let keep_armed = ks.mode == KillSwitchMode::AlwaysOn
            || self.armed_mode == Some(KillSwitchMode::AlwaysOn);
        if keep_armed {
            let _ = self.backend.clear_tun_interface(KillSwitchMode::AlwaysOn);
            return;
        }
        match self.backend.disable() {
            Ok(()) => {
                self.armed = false;
                self.armed_mode = None;
                self.applied_policy = None;
                self.applied_core_paths.clear();
                self.recovered_from_crash = false;
                self.last_error = None;
                self.persist_disarmed(data_dir);
            }
            Err(e) => {
                self.last_error = Some(e);
            }
        }
    }

    pub fn on_vpn_unexpected_exit(&mut self) {
        // NEVER disarm on unexpected core exit. Clear only the stale TUN LUID filter on Windows.
        if let Some(mode) = self.armed_mode {
            let _ = self.backend.clear_tun_interface(mode);
        }
    }

    pub fn on_app_quit(&mut self, data_dir: &Path, ks: &KillSwitchSettings) {
        let keep_armed = ks.mode == KillSwitchMode::AlwaysOn
            || self.armed_mode == Some(KillSwitchMode::AlwaysOn);
        if keep_armed && self.armed {
            let _ = self.backend.clear_tun_interface(KillSwitchMode::AlwaysOn);
            self.disk.prism_pid = None;
            let _ = storage::save_killswitch_state(data_dir, &self.disk);
            return;
        }
        if self.armed {
            let _ = self.backend.disable();
            self.armed = false;
            self.armed_mode = None;
            self.applied_policy = None;
            self.applied_core_paths.clear();
            self.persist_disarmed(data_dir);
        }
    }

    pub fn emergency_disable(&mut self, data_dir: &Path) -> Result<(), String> {
        let res = self.backend.disable();
        if let Err(ref e) = res {
            self.last_error = Some(e.clone());
            return res;
        }
        self.mark_externally_disabled(data_dir);
        Ok(())
    }

    /// Synchronize in-memory and disk state after firewall rules were already removed externally
    /// (for example by `remove_linux_polkit_rule`).
    pub fn mark_externally_disabled(&mut self, data_dir: &Path) {
        self.armed = false;
        self.armed_mode = None;
        self.applied_policy = None;
        self.applied_core_paths.clear();
        self.recovered_from_crash = false;
        self.last_error = None;
        self.persist_disarmed(data_dir);
    }

    /// Re-apply active Kill Switch rules if the allowed core binary paths changed
    /// (used on Windows WFP after downloading a core or changing custom core paths).
    pub fn refresh_core_paths(
        &mut self,
        data_dir: &Path,
        ks: &KillSwitchSettings,
        core_exe_paths: &[PathBuf],
    ) -> Result<(), String> {
        if !self.armed || self.applied_core_paths == core_exe_paths {
            return Ok(());
        }
        let Some(mode) = self.armed_mode else {
            return Ok(());
        };
        if mode == KillSwitchMode::Off {
            return Ok(());
        }
        let policy = KillSwitchPolicy::from_settings(TUN_INTERFACE_NAME, ks, mode);
        match self.backend.apply(&policy, core_exe_paths) {
            Ok(()) => {
                self.applied_policy = Some(policy);
                self.applied_core_paths = core_exe_paths.to_vec();
                self.last_error = None;
                let _ = storage::save_killswitch_state(data_dir, &self.disk);
                Ok(())
            }
            Err(e) => {
                self.last_error = Some(e.clone());
                Err(e)
            }
        }
    }

    pub fn status_snapshot(
        &self,
        ks: &KillSwitchSettings,
        conn_status: ConnectionStatus,
    ) -> KillSwitchStatus {
        let blocking_traffic = self.armed && conn_status != ConnectionStatus::Connected;
        KillSwitchStatus {
            mode: ks.mode,
            armed: self.armed,
            armed_mode: self.armed_mode,
            blocking_traffic,
            recovered_from_crash: self.recovered_from_crash,
            has_privilege: self.backend.has_privilege(),
            backend_name: self.backend.backend_name().to_string(),
            error: self.last_error.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cli_args_parser_supports_flags_and_data_dir() {
        let none = parse_cli_args(&["prism".into()]);
        assert!(none.is_none());

        let basic = parse_cli_args(&["prism".into(), "--disable-killswitch".into()]).unwrap();
        assert!(basic.data_dir.is_none());
        assert!(!basic.elevated_recovery);

        let full = parse_cli_args(&[
            "prism".into(),
            "--reset-killswitch".into(),
            "--elevated-recovery".into(),
            "--data-dir".into(),
            "/tmp/custom-prism".into(),
        ])
        .unwrap();
        assert_eq!(full.data_dir, Some(PathBuf::from("/tmp/custom-prism")));
        assert!(full.elevated_recovery);
    }

    #[test]
    fn clear_killswitch_disk_and_setting_resets_both_files() {
        let dir = std::env::temp_dir().join(format!("prism-ks-clear-{}", uuid::Uuid::new_v4()));
        let mut st = crate::models::PersistedState::default();
        st.settings.tunnel.kill_switch.mode = KillSwitchMode::AlwaysOn;
        storage::save_state(&dir, &st).unwrap();

        let mut disk = KillSwitchDiskState::default();
        disk.armed = true;
        disk.armed_mode = KillSwitchMode::AlwaysOn;
        disk.prism_pid = Some(12345);
        disk.server_ip_cache
            .insert("srv1".into(), vec!["198.51.100.1".into()]);
        storage::save_killswitch_state(&dir, &disk).unwrap();

        clear_killswitch_disk_and_setting(&dir).unwrap();

        let reloaded_disk = storage::load_killswitch_state(&dir);
        assert!(!reloaded_disk.armed);
        assert_eq!(reloaded_disk.armed_mode, KillSwitchMode::Off);
        assert_eq!(
            reloaded_disk.server_ip_cache.get("srv1"),
            Some(&vec!["198.51.100.1".to_string()])
        );

        let reloaded_state = storage::load_state(&dir);
        assert_eq!(
            reloaded_state.settings.tunnel.kill_switch.mode,
            KillSwitchMode::Off
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn killswitch_json_enforces_0600_permissions() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("prism-ks-perm-{}", uuid::Uuid::new_v4()));
        let mut disk = KillSwitchDiskState::default();
        disk.armed = true;
        disk.armed_mode = KillSwitchMode::Session;
        storage::save_killswitch_state(&dir, &disk).unwrap();
        let mode = std::fs::metadata(storage::killswitch_state_path(&dir))
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o600);
        let _ = std::fs::remove_dir_all(&dir);
    }

    struct MockBackend {
        probe: Option<bool>,
        apply_result: Result<(), String>,
        apply_calls: std::sync::Arc<std::sync::atomic::AtomicUsize>,
    }

    impl KillSwitchBackend for MockBackend {
        fn backend_name(&self) -> &'static str {
            "mock"
        }
        fn has_privilege(&self) -> bool {
            true
        }
        fn apply(
            &mut self,
            _policy: &KillSwitchPolicy,
            _core_exe_paths: &[PathBuf],
        ) -> Result<(), String> {
            self.apply_calls
                .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            if self.apply_result.is_ok() {
                self.probe = Some(true);
            }
            self.apply_result.clone()
        }
        fn disable(&mut self) -> Result<(), String> {
            self.probe = Some(false);
            Ok(())
        }
        fn probe_active(&self) -> Option<bool> {
            self.probe
        }
    }

    #[test]
    fn startup_rearms_session_after_crash_when_os_inactive() {
        let dir = std::env::temp_dir().join(format!("prism-ks-rearm-{}", uuid::Uuid::new_v4()));
        let mut disk = KillSwitchDiskState::default();
        disk.armed = true;
        disk.armed_mode = KillSwitchMode::Session;
        disk.prism_pid = Some(99999);
        storage::save_killswitch_state(&dir, &disk).unwrap();

        let mut settings = AppSettings::default();
        settings.tunnel.kill_switch.mode = KillSwitchMode::Session;

        let calls = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let mut mgr = KillSwitchManager::with_backend(Box::new(MockBackend {
            probe: Some(false),
            apply_result: Ok(()),
            apply_calls: calls.clone(),
        }));
        mgr.init_on_startup(&dir, &settings, &[PathBuf::from("/bin/xray")]);
        assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 1);
        assert!(mgr.is_armed());
        assert!(mgr.recovered_from_crash());

        // When re-arm fails, manager must honestly report disarmed + error.
        let calls_fail = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let mut mgr_fail = KillSwitchManager::with_backend(Box::new(MockBackend {
            probe: Some(false),
            apply_result: Err("no priv".into()),
            apply_calls: calls_fail.clone(),
        }));
        mgr_fail.init_on_startup(&dir, &settings, &[PathBuf::from("/bin/xray")]);
        assert_eq!(calls_fail.load(std::sync::atomic::Ordering::SeqCst), 1);
        assert!(!mgr_fail.is_armed());
        assert!(mgr_fail.last_error.is_some());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn always_on_refreshes_on_startup_and_arm_for_session_checks_policy_and_os() {
        let dir = std::env::temp_dir().join(format!("prism-ks-refresh-{}", uuid::Uuid::new_v4()));
        let mut settings = AppSettings::default();
        settings.tunnel.kill_switch.mode = KillSwitchMode::AlwaysOn;

        let calls = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let mut mgr = KillSwitchManager::with_backend(Box::new(MockBackend {
            probe: Some(true),
            apply_result: Ok(()),
            apply_calls: calls.clone(),
        }));
        mgr.init_on_startup(&dir, &settings, &[PathBuf::from("/v1/xray")]);
        assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 1);
        assert!(mgr.is_armed());

        // Same policy + os active -> no re-apply.
        let mut ks = settings.tunnel.kill_switch.clone();
        ks.mode = KillSwitchMode::Session;
        mgr.arm_for_session(&dir, &ks, &[PathBuf::from("/v1/xray")]).unwrap();
        assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 2);
        mgr.arm_for_session(&dir, &ks, &[PathBuf::from("/v1/xray")]).unwrap();
        assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 2);

        // Changed allow_lan -> must re-apply.
        ks.allow_lan = !ks.allow_lan;
        mgr.arm_for_session(&dir, &ks, &[PathBuf::from("/v1/xray")]).unwrap();
        assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 3);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn quotes_windows_cli_args_with_trailing_backslashes_and_quotes() {
        assert_eq!(quote_windows_cli_arg("C:\\Prism\\data"), "C:\\Prism\\data");
        assert_eq!(
            quote_windows_cli_arg("C:\\My Prism\\data\\"),
            "\"C:\\My Prism\\data\\\\\""
        );
        assert_eq!(
            quote_windows_cli_arg("a\"b\\c\\"),
            "\"a\\\"b\\c\\\\\""
        );
    }
}
