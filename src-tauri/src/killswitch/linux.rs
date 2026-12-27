//! Linux Kill Switch backend using an isolated `inet prism_killswitch` nftables table,
//! optional systemd boot persistence, and a locked-down polkit-authorized helper binary.

use super::policy::{
    build_linux_fallback_disable_script, parse_host_upstream_dns_from_resolv_conf,
    render_nftables_ruleset, render_systemd_unit, KillSwitchPolicy, LINUX_ACTIVE_MARKER_PATH,
    LINUX_HELPER_PATH, LINUX_PERSIST_NFT_PATH, LINUX_POLKIT_KS_ACTION, LINUX_SESSION_MARKER_PATH,
    LINUX_SYSTEMD_UNIT_PATH, LINUX_TRUSTED_NFT_PATHS, NFT_TABLE_NAME,
};
use super::KillSwitchBackend;
use crate::cores;
use crate::models::KillSwitchMode;
use std::io::Write;
use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

#[derive(Default)]
pub struct LinuxKillSwitch;

pub fn find_nft_binary() -> Option<PathBuf> {
    for cand in LINUX_TRUSTED_NFT_PATHS {
        let p = Path::new(cand);
        if p.is_file() {
            return Some(p.to_path_buf());
        }
    }
    which::which("nft").ok()
}

fn is_root() -> bool {
    unsafe { libc::geteuid() == 0 }
}

fn helper_exists() -> bool {
    Path::new(LINUX_HELPER_PATH).is_file()
}

fn can_run_helper_without_prompt() -> bool {
    if !helper_exists() {
        return false;
    }
    let pid = std::process::id().to_string();
    matches!(
        Command::new("pkcheck")
            .args(["--action-id", LINUX_POLKIT_KS_ACTION, "--process", &pid])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status(),
        Ok(st) if st.success()
    )
}

fn apply_as_root(policy: &KillSwitchPolicy) -> Result<(), String> {
    let nft = find_nft_binary()
        .ok_or_else(|| "[ks:no_nft] nftables (`nft`) binary not found on this system.".to_string())?;
    let ruleset = render_nftables_ruleset(policy)?;

    let mut child = Command::new(&nft)
        .args(["-f", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Failed to spawn nft ({}): {}", nft.display(), e))?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(ruleset.as_bytes())
            .map_err(|e| format!("Failed to write nft ruleset: {}", e))?;
    }
    let output = child
        .wait_with_output()
        .map_err(|e| format!("Failed waiting for nft: {}", e))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("nft failed ({}): {}", output.status, stderr.trim()));
    }

    if policy.mode == KillSwitchMode::AlwaysOn && policy.persist_on_reboot {
        let _ = std::fs::remove_file(LINUX_SESSION_MARKER_PATH);
        let _ = std::fs::create_dir_all("/etc/prism");
        let _ = std::fs::write(LINUX_ACTIVE_MARKER_PATH, "mode=always_on\n");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions("/etc/prism", std::fs::Permissions::from_mode(0o755));
            let _ = std::fs::set_permissions(
                LINUX_ACTIVE_MARKER_PATH,
                std::fs::Permissions::from_mode(0o644),
            );
        }
        std::fs::write(LINUX_PERSIST_NFT_PATH, ruleset.as_bytes())
            .map_err(|e| format!("write {}: {}", LINUX_PERSIST_NFT_PATH, e))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(
                LINUX_PERSIST_NFT_PATH,
                std::fs::Permissions::from_mode(0o600),
            );
        }
        let unit = render_systemd_unit(&nft.to_string_lossy());
        std::fs::write(LINUX_SYSTEMD_UNIT_PATH, unit.as_bytes())
            .map_err(|e| format!("write {}: {}", LINUX_SYSTEMD_UNIT_PATH, e))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(
                LINUX_SYSTEMD_UNIT_PATH,
                std::fs::Permissions::from_mode(0o644),
            );
        }
        let _ = Command::new("systemctl")
            .args(["daemon-reload"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        let _ = Command::new("systemctl")
            .args(["enable", "prism-killswitch.service"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    } else {
        remove_boot_persistence_as_root();
        let _ = std::fs::remove_file(LINUX_ACTIVE_MARKER_PATH);
        let _ = std::fs::create_dir_all("/run/prism");
        let marker_mode = if policy.mode == KillSwitchMode::AlwaysOn {
            "always_on"
        } else {
            "session"
        };
        let _ = std::fs::write(LINUX_SESSION_MARKER_PATH, format!("mode={}\n", marker_mode));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions("/run/prism", std::fs::Permissions::from_mode(0o755));
            let _ = std::fs::set_permissions(
                LINUX_SESSION_MARKER_PATH,
                std::fs::Permissions::from_mode(0o644),
            );
        }
    }
    Ok(())
}

fn remove_boot_persistence_as_root() {
    let _ = Command::new("systemctl")
        .args(["disable", "prism-killswitch.service"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    let unit_path = Path::new(LINUX_SYSTEMD_UNIT_PATH);
    let had_unit = unit_path.exists();
    if had_unit {
        let _ = std::fs::remove_file(unit_path);
        let _ = Command::new("systemctl")
            .args(["daemon-reload"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    let _ = std::fs::remove_file(LINUX_PERSIST_NFT_PATH);
}

fn disable_as_root() -> Result<(), String> {
    if let Some(nft) = find_nft_binary() {
        let exists = Command::new(&nft)
            .args(["list", "table", "inet", NFT_TABLE_NAME])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if exists {
            let output = Command::new(&nft)
                .args(["delete", "table", "inet", NFT_TABLE_NAME])
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .output()
                .map_err(|e| format!("Failed to run nft delete: {}", e))?;
            if !output.status.success() {
                let stderr = String::from_utf8_lossy(&output.stderr);
                if !stderr.to_lowercase().contains("no such file") {
                    return Err(format!("nft delete failed: {}", stderr.trim()));
                }
            }
        }
    }
    remove_boot_persistence_as_root();
    let _ = std::fs::remove_file(LINUX_ACTIVE_MARKER_PATH);
    let _ = std::fs::remove_file(LINUX_SESSION_MARKER_PATH);
    Ok(())
}

fn run_helper(args: &[String], allow_prompt: bool) -> Result<String, String> {
    let _guard = cores::lock_pkexec()?;
    if !allow_prompt && !can_run_helper_without_prompt() {
        return Err(
            "[ks:priv_linux] Kill Switch helper requires one-time setup in Settings -> Cores & Updates."
                .into(),
        );
    }
    let output = Command::new("pkexec")
        .arg(LINUX_HELPER_PATH)
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .map_err(|e| format!("pkexec helper failed: {}", e))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let msg = stderr.trim();
        if msg.is_empty() {
            return Err(format!(
                "[ks:priv_linux] Kill Switch helper canceled or failed ({}).",
                output.status
            ));
        }
        return Err(format!("Kill Switch helper failed: {}", msg));
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

impl KillSwitchBackend for LinuxKillSwitch {
    fn backend_name(&self) -> &'static str {
        "nftables"
    }

    fn has_privilege(&self) -> bool {
        if find_nft_binary().is_none() {
            return false;
        }
        is_root() || (helper_exists() && cores::check_killswitch_polkit_rule_installed())
    }

    fn apply(
        &mut self,
        policy: &KillSwitchPolicy,
        _core_exe_paths: &[PathBuf],
    ) -> Result<(), String> {
        if find_nft_binary().is_none() {
            return Err("[ks:no_nft] nftables (`nft`) binary not found. Install nftables package to enable Kill Switch.".into());
        }
        if is_root() {
            return apply_as_root(policy);
        }
        if !helper_exists() || !cores::check_killswitch_polkit_rule_installed() {
            return Err(
                "[ks:priv_linux] Run One-Time Setup in Settings -> Cores & Updates to enable passwordless Kill Switch."
                    .into(),
            );
        }
        let subcmd = if policy.mode == KillSwitchMode::AlwaysOn {
            "apply-strict"
        } else {
            "apply-session"
        };
        let args = vec![
            subcmd.to_string(),
            "--fwmark".into(),
            policy.fwmark.to_string(),
            "--allow-lan".into(),
            if policy.allow_lan { "1" } else { "0" }.into(),
            "--allow-ipv6-ll".into(),
            if policy.allow_ipv6_link_local { "1" } else { "0" }.into(),
            "--persist-boot".into(),
            if policy.persist_on_reboot { "1" } else { "0" }.into(),
            "--iface".into(),
            policy.iface.clone(),
        ];
        // Allow interactive prompt only if rule unexpectedly became stale; normally passwordless via v3 rule.
        run_helper(&args, true).map(|_| ())
    }

    fn disable(&mut self) -> Result<(), String> {
        if is_root() {
            return disable_as_root();
        }
        if helper_exists() {
            return run_helper(&["disable".into()], true).map(|_| ());
        }
        // Fallback cleanup when helper binary is absent (e.g. emergency CLI).
        let _guard = cores::lock_pkexec()?;
        let script = build_linux_fallback_disable_script();
        let output = Command::new("pkexec")
            .args(["sh", "-c", &script])
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .output()
            .map_err(|e| format!("pkexec disable fallback failed: {}", e))?;
        if output.status.success() {
            Ok(())
        } else {
            let stderr = String::from_utf8_lossy(&output.stderr);
            Err(format!(
                "Failed to remove Kill Switch rules ({}): {}",
                output.status,
                stderr.trim()
            ))
        }
    }

    fn probe_active(&self) -> Option<bool> {
        if is_root() {
            let nft = find_nft_binary()?;
            let ok = Command::new(nft)
                .args(["list", "table", "inet", NFT_TABLE_NAME])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .map(|s| s.success())
                .unwrap_or(false);
            return Some(ok);
        }
        // Never trigger an interactive pkexec password dialog on startup!
        if can_run_helper_without_prompt() {
            if let Ok(out) = run_helper(&["status".into()], false) {
                return Some(out.trim() == "active");
            }
        }
        if Path::new(LINUX_ACTIVE_MARKER_PATH).is_file()
            || Path::new(LINUX_SESSION_MARKER_PATH).is_file()
        {
            return Some(true);
        }
        None
    }
}

/// Detect real upstream DNS servers on the Linux host (skipping `127.0.0.53` stub / loopback).
pub fn detect_host_upstream_dns() -> Vec<IpAddr> {
    for path in ["/run/systemd/resolve/resolv.conf", "/etc/resolv.conf"] {
        if let Ok(text) = std::fs::read_to_string(path) {
            let ips = parse_host_upstream_dns_from_resolv_conf(&text);
            if !ips.is_empty() {
                return ips;
            }
        }
    }
    if let Ok(out) = Command::new("resolvectl")
        .arg("dns")
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output()
    {
        if out.status.success() {
            let text = String::from_utf8_lossy(&out.stdout);
            let mut v4 = Vec::new();
            let mut v6 = Vec::new();
            for line in text.lines() {
                let Some((_, rest)) = line.split_once(':') else { continue };
                for tok in rest.split_whitespace() {
                    let clean = tok.split('%').next().unwrap_or(tok).trim();
                    let Ok(ip) = clean.parse::<IpAddr>() else { continue };
                    if ip.is_loopback() || ip.is_unspecified() {
                        continue;
                    }
                    if let IpAddr::V4(addr) = ip {
                        let o = addr.octets();
                        if (o[0] == 198 && (o[1] == 18 || o[1] == 19))
                            || (o[0] == 172 && o[1] == 19 && o[2] == 0 && o[3] <= 3)
                        {
                            continue;
                        }
                        if !v4.contains(&ip) {
                            v4.push(ip);
                        }
                    } else if !v6.contains(&ip) {
                        v6.push(ip);
                    }
                }
            }
            v4.extend(v6);
            v4.truncate(4);
            return v4;
        }
    }
    Vec::new()
}
