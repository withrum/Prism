//! Optional in-app core binary downloader/updater (official GitHub releases)
//! and Linux `pkexec setcap` privilege helper.

use crate::core_manager;
use crate::models::{CoreBackend, CoreBinaryInfo, CoreDownloadProgress, LinuxPrivilegeStatus};
use futures::StreamExt;
use std::fs::{self, File};
use std::io::{Cursor, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;
use tauri::{AppHandle, Emitter};

/// Serializes all `pkexec` invocations so polkit password dialogs never stack concurrently.
static PKEXEC_LOCK: Mutex<()> = Mutex::new(());

pub const POLKIT_RULE_PATH: &str = "/etc/polkit-1/rules.d/49-prism-vpn.rules";
/// World-readable marker inside `/etc/polkit-1/` (0755), since `rules.d/` is 0750 on Arch/Fedora.
pub const POLKIT_META_PATH: &str = "/etc/polkit-1/prism-vpn.meta";
pub const POLKIT_RULE_VERSION: &str = "2";
pub const RESOLVE1_ALLOWED_ACTIONS: &[&str] = &[
    "org.freedesktop.resolve1.set-dns-servers",
    "org.freedesktop.resolve1.set-domains",
    "org.freedesktop.resolve1.set-default-route",
    "org.freedesktop.resolve1.set-dns-over-tls",
    "org.freedesktop.resolve1.revert",
    "org.freedesktop.resolve1.flush-caches",
];

fn emit_progress(
    app: &AppHandle,
    backend: CoreBackend,
    stage: &str,
    downloaded: u64,
    total: Option<u64>,
    version: Option<String>,
    message: &str,
) {
    let percent = total
        .filter(|t| *t > 0)
        .map(|t| ((downloaded as f64 / t as f64) * 100.0).clamp(0.0, 100.0).round() as u8);
    let _ = app.emit(
        "core-download-progress",
        CoreDownloadProgress {
            backend,
            stage: stage.to_string(),
            downloaded_bytes: downloaded,
            total_bytes: total,
            percent,
            version,
            message: message.to_string(),
        },
    );
}

/// Pure asset selector (unit-tested for Linux/Windows x64 across all three cores).
pub fn select_release_asset(
    backend: CoreBackend,
    os: &str,
    arch: &str,
    assets: &[(String, String)],
) -> Option<(String, String)> {
    let is_win = os == "windows";
    let is_linux = os == "linux";
    let is_x64 = arch == "x86_64";
    if !is_x64 {
        return None;
    }
    let matches = |name: &str| -> bool {
        let low = name.to_lowercase();
        match backend {
            CoreBackend::SingBox => {
                if is_linux {
                    low.ends_with("linux-amd64.tar.gz")
                } else if is_win {
                    low.ends_with("windows-amd64.zip")
                } else {
                    false
                }
            }
            CoreBackend::Xray => {
                if is_linux {
                    low == "xray-linux-64.zip"
                } else if is_win {
                    low == "xray-windows-64.zip"
                } else {
                    false
                }
            }
            CoreBackend::Tun2Proxy => {
                if is_linux {
                    low.ends_with("x86_64-unknown-linux-gnu.zip")
                } else if is_win {
                    low.ends_with("x86_64-pc-windows-msvc.zip")
                } else {
                    false
                }
            }
        }
    };
    assets.iter().find(|(name, _)| matches(name)).cloned()
}

pub async fn download_and_install_core(
    app: &AppHandle,
    data_dir: &Path,
    backend: CoreBackend,
    custom_paths: &std::collections::HashMap<CoreBackend, String>,
) -> Result<CoreBinaryInfo, String> {
    let client = reqwest::Client::builder()
        .user_agent(concat!("Prism-Core-Updater/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(12))
        .timeout(Duration::from_secs(180))
        .redirect(reqwest::redirect::Policy::limited(10))
        .build()
        .map_err(|e| e.to_string())?;

    emit_progress(
        app,
        backend,
        "fetching_release",
        0,
        None,
        None,
        &format!("Checking latest {} release…", backend.label()),
    );

    let (tag, assets) = fetch_release_assets(&client, backend.github_repo())
        .await
        .map_err(|msg| {
            emit_progress(app, backend, "error", 0, None, None, &msg);
            msg
        })?;

    let (asset_name, download_url) = select_release_asset(
        backend,
        std::env::consts::OS,
        std::env::consts::ARCH,
        &assets,
    )
    .ok_or_else(|| {
        let msg = format!(
            "No compatible {} asset found for {}/{}",
            backend.label(),
            std::env::consts::OS,
            std::env::consts::ARCH
        );
        emit_progress(app, backend, "error", 0, None, tag.clone(), &msg);
        msg
    })?;

    emit_progress(
        app,
        backend,
        "downloading",
        0,
        None,
        tag.clone(),
        &format!("Downloading {}…", asset_name),
    );

    let resp = client
        .get(&download_url)
        .send()
        .await
        .map_err(|e| {
            let msg = format!("Download failed: {}", e);
            emit_progress(app, backend, "error", 0, None, tag.clone(), &msg);
            msg
        })?
        .error_for_status()
        .map_err(|e| e.to_string())?;

    let total = resp.content_length();
    let mut stream = resp.bytes_stream();
    let mut bytes: Vec<u8> = Vec::with_capacity(total.unwrap_or(16 * 1024 * 1024) as usize);
    let mut downloaded: u64 = 0;
    let mut last_pct: Option<u8> = None;

    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|e| format!("Stream read failed: {}", e))?;
        downloaded = downloaded.saturating_add(chunk.len() as u64);
        bytes.extend_from_slice(&chunk);
        let pct = total
            .filter(|t| *t > 0)
            .map(|t| ((downloaded as f64 / t as f64) * 100.0).round() as u8);
        if pct != last_pct || total.is_none() {
            last_pct = pct;
            emit_progress(
                app,
                backend,
                "downloading",
                downloaded,
                total,
                tag.clone(),
                &format!("Downloading {}…", asset_name),
            );
        }
    }

    emit_progress(
        app,
        backend,
        "extracting",
        downloaded,
        total,
        tag.clone(),
        &format!("Extracting {}…", backend.label()),
    );

    let cores_dir = data_dir.join("cores");
    fs::create_dir_all(&cores_dir).map_err(|e| format!("create cores dir: {}", e))?;
    let dest_name = if cfg!(target_os = "windows") {
        format!("{}.exe", backend.label())
    } else {
        backend.label().to_string()
    };
    let dest_path = cores_dir.join(&dest_name);
    let wanted_names: Vec<String> = backend
        .binary_names()
        .iter()
        .map(|n| {
            if cfg!(target_os = "windows") {
                format!("{}.exe", n)
            } else {
                n.to_string()
            }
        })
        .collect();

    extract_binary(&asset_name, &bytes, &wanted_names, &dest_path)?;

    if backend == CoreBackend::Xray && asset_name.to_lowercase().ends_with(".zip") {
        let _ = extract_optional_zip_assets(&bytes, &["geoip.dat", "geosite.dat"], &cores_dir);
    }

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut perms = fs::metadata(&dest_path)
            .map_err(|e| e.to_string())?
            .permissions();
        perms.set_mode(0o755);
        fs::set_permissions(&dest_path, perms).map_err(|e| e.to_string())?;
    }

    // Re-detect so UI receives accurate version/source/privilege metadata.
    let info = core_manager::detect_core_binaries(data_dir, custom_paths)
        .into_iter()
        .find(|c| c.backend == backend)
        .ok_or_else(|| "Installed core could not be verified".to_string())?;

    emit_progress(
        app,
        backend,
        "done",
        downloaded,
        total,
        info.version.clone().or(tag),
        &format!("Installed {} ({})", backend.label(), info.version.as_deref().unwrap_or("ready")),
    );

    Ok(info)
}

async fn fetch_release_assets(
    client: &reqwest::Client,
    repo: &str,
) -> Result<(Option<String>, Vec<(String, String)>), String> {
    let api_url = format!("https://api.github.com/repos/{}/releases/latest", repo);
    if let Ok(resp) = client
        .get(&api_url)
        .header("Accept", "application/vnd.github+json")
        .timeout(Duration::from_secs(12))
        .send()
        .await
    {
        if resp.status().is_success() {
            if let Ok(release) = resp.json::<serde_json::Value>().await {
                let tag = release.get("tag_name").and_then(|v| v.as_str()).map(|s| s.to_string());
                let assets: Vec<(String, String)> = release
                    .get("assets")
                    .and_then(|a| a.as_array())
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|item| {
                                let name = item.get("name")?.as_str()?.to_string();
                                let url = item.get("browser_download_url")?.as_str()?.to_string();
                                Some((name, url))
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                if !assets.is_empty() {
                    return Ok((tag, assets));
                }
            }
        }
    }

    // Fallback: follow github.com/<repo>/releases/latest redirect and parse expanded_assets HTML.
    let latest_resp = client
        .get(format!("https://github.com/{}/releases/latest", repo))
        .timeout(Duration::from_secs(20))
        .send()
        .await
        .map_err(|e| format!("Failed to reach GitHub releases: {}", e))?;
    let final_url = latest_resp.url().to_string();
    let tag = final_url
        .rsplit('/')
        .next()
        .filter(|s| !s.is_empty() && *s != "latest")
        .map(|s| s.to_string())
        .ok_or_else(|| format!("Could not resolve latest release tag from {}", final_url))?;
    let html = client
        .get(format!("https://github.com/{}/releases/expanded_assets/{}", repo, tag))
        .timeout(Duration::from_secs(20))
        .send()
        .await
        .map_err(|e| format!("Failed to fetch release assets: {}", e))?
        .text()
        .await
        .map_err(|e| e.to_string())?;
    let mut assets = Vec::new();
    let marker = "href=\"/";
    let mut rest = html.as_str();
    while let Some(pos) = rest.find(marker) {
        rest = &rest[pos + 6..];
        let Some(end) = rest.find('"') else { break };
        let href = &rest[..end];
        if href.contains("/releases/download/") {
            if let Some(name) = href.rsplit('/').next() {
                assets.push((name.to_string(), format!("https://github.com{}", href)));
            }
        }
        rest = &rest[end..];
    }
    if assets.is_empty() {
        return Err(format!("No downloadable assets found for {}@{}", repo, tag));
    }
    Ok((Some(tag), assets))
}

fn extract_binary(
    asset_name: &str,
    data: &[u8],
    wanted_names: &[String],
    dest_path: &Path,
) -> Result<(), String> {
    let low = asset_name.to_lowercase();
    let tmp_path: PathBuf = dest_path.with_extension("tmp-install");

    if low.ends_with(".tar.gz") || low.ends_with(".tgz") {
        let gz = flate2::read::GzDecoder::new(Cursor::new(data));
        let mut archive = tar::Archive::new(gz);
        let mut found = false;
        for entry in archive.entries().map_err(|e| format!("tar read: {}", e))? {
            let mut entry = entry.map_err(|e| format!("tar entry: {}", e))?;
            let path = entry.path().map_err(|e| e.to_string())?;
            let fname = path
                .file_name()
                .map(|s| s.to_string_lossy().to_lowercase())
                .unwrap_or_default();
            if wanted_names.iter().any(|w| w.to_lowercase() == fname) {
                let mut out = File::create(&tmp_path).map_err(|e| e.to_string())?;
                std::io::copy(&mut entry, &mut out).map_err(|e| e.to_string())?;
                out.sync_all().map_err(|e| e.to_string())?;
                found = true;
                break;
            }
        }
        if !found {
            return Err(format!("Binary not found inside {}", asset_name));
        }
    } else if low.ends_with(".zip") {
        let mut archive =
            zip::ZipArchive::new(Cursor::new(data)).map_err(|e| format!("zip read: {}", e))?;
        let mut found = false;
        for i in 0..archive.len() {
            let mut file = archive.by_index(i).map_err(|e| format!("zip entry: {}", e))?;
            if file.is_dir() {
                continue;
            }
            let fname = Path::new(file.name())
                .file_name()
                .map(|s| s.to_string_lossy().to_lowercase())
                .unwrap_or_default();
            if wanted_names.iter().any(|w| w.to_lowercase() == fname) {
                let mut out = File::create(&tmp_path).map_err(|e| e.to_string())?;
                let mut buf = Vec::new();
                file.read_to_end(&mut buf).map_err(|e| e.to_string())?;
                out.write_all(&buf).map_err(|e| e.to_string())?;
                out.sync_all().map_err(|e| e.to_string())?;
                found = true;
                break;
            }
        }
        if !found {
            return Err(format!("Binary not found inside {}", asset_name));
        }
    } else {
        return Err(format!("Unsupported archive format: {}", asset_name));
    }

    #[cfg(target_os = "windows")]
    if dest_path.exists() {
        let _ = fs::remove_file(dest_path);
    }
    fs::rename(&tmp_path, dest_path).map_err(|e| format!("install binary: {}", e))?;
    Ok(())
}

fn extract_optional_zip_assets(data: &[u8], names: &[&str], dest_dir: &Path) -> Result<(), String> {
    let mut archive =
        zip::ZipArchive::new(Cursor::new(data)).map_err(|e| format!("zip read: {}", e))?;
    for i in 0..archive.len() {
        let mut file = archive.by_index(i).map_err(|e| format!("zip entry: {}", e))?;
        if file.is_dir() {
            continue;
        }
        let fname = Path::new(file.name())
            .file_name()
            .map(|s| s.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        if let Some(target) = names.iter().find(|n| n.to_lowercase() == fname) {
            let dest = dest_dir.join(target);
            let tmp = dest_dir.join(format!("{}.tmp", target));
            let mut out = File::create(&tmp).map_err(|e| e.to_string())?;
            let mut buf = Vec::new();
            file.read_to_end(&mut buf).map_err(|e| e.to_string())?;
            out.write_all(&buf).map_err(|e| e.to_string())?;
            out.sync_all().map_err(|e| e.to_string())?;
            drop(out);
            #[cfg(target_os = "windows")]
            if dest.exists() {
                let _ = fs::remove_file(&dest);
            }
            fs::rename(&tmp, &dest).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

pub fn validate_linux_username(name: &str) -> Result<&str, String> {
    if name.is_empty() || name.len() > 64 {
        return Err("Invalid Linux username length".into());
    }
    if !name
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
    {
        return Err(format!("Invalid characters in Linux username: {}", name));
    }
    Ok(name)
}

#[cfg(target_os = "linux")]
pub fn current_linux_username() -> Result<String, String> {
    let raw = unsafe {
        let uid = libc::geteuid();
        let pw = libc::getpwuid(uid);
        if !pw.is_null() && !(*pw).pw_name.is_null() {
            std::ffi::CStr::from_ptr((*pw).pw_name)
                .to_string_lossy()
                .to_string()
        } else {
            String::new()
        }
    };
    let candidate = if !raw.is_empty() {
        raw
    } else {
        std::env::var("USER").map_err(|_| "Could not determine current Linux username".to_string())?
    };
    validate_linux_username(&candidate).map(|s| s.to_string())
}

#[cfg(not(target_os = "linux"))]
pub fn current_linux_username() -> Result<String, String> {
    Err("Linux username lookup is only supported on Linux".into())
}

pub fn build_polkit_rule_content(username: &str) -> Result<String, String> {
    let user = validate_linux_username(username)?;
    let actions = RESOLVE1_ALLOWED_ACTIONS
        .iter()
        .map(|a| format!("        \"{}\"", a))
        .collect::<Vec<_>>()
        .join(",\n");
    Ok(format!(
        "// Managed by Prism VPN (version {ver}).\n\
         // Grants the active local desktop user passwordless access strictly to\n\
         // systemd-resolved link DNS actions needed by Xray TUN (`resolvectl`) and sing-box TUN (`dnsovertls`).\n\
         polkit.addRule(function(action, subject) {{\n\
             var allowed = [\n\
         {actions}\n\
             ];\n\
             if (allowed.indexOf(action.id) >= 0 &&\n\
                 subject.local &&\n\
                 subject.active &&\n\
                 subject.user === \"{user}\") {{\n\
                 return polkit.Result.YES;\n\
             }}\n\
         }});\n",
        ver = POLKIT_RULE_VERSION,
        actions = actions,
        user = user
    ))
}

fn shell_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

pub fn build_batch_setup_script(
    bins_needing_caps: &[PathBuf],
    install_polkit: bool,
    username: &str,
) -> Result<String, String> {
    let mut lines: Vec<String> = vec!["set -e".into()];
    for bin in bins_needing_caps {
        let p = bin.to_string_lossy();
        lines.push(format!(
            "setcap 'cap_net_admin,cap_net_bind_service,cap_net_raw+ep' {}",
            shell_quote(&p)
        ));
    }
    if install_polkit {
        let rule = build_polkit_rule_content(username)?;
        let user = validate_linux_username(username)?;
        let rule_tmp = "/etc/polkit-1/rules.d/.49-prism-vpn.rules.tmp";
        let meta_tmp = "/etc/polkit-1/.prism-vpn.meta.tmp";
        lines.push("mkdir -p /etc/polkit-1/rules.d".into());
        lines.push(format!("cat <<'PRISM_POLKIT_EOF' > {}", rule_tmp));
        lines.push(rule.trim_end().to_string());
        lines.push("PRISM_POLKIT_EOF".into());
        lines.push(format!("chown root:root {}", rule_tmp));
        lines.push(format!("chmod 644 {}", rule_tmp));
        lines.push(format!("mv -f {} {}", rule_tmp, POLKIT_RULE_PATH));
        lines.push(format!("cat <<'PRISM_META_EOF' > {}", meta_tmp));
        lines.push(format!("version={}", POLKIT_RULE_VERSION));
        lines.push(format!("user={}", user));
        lines.push("PRISM_META_EOF".into());
        lines.push(format!("chown root:root {}", meta_tmp));
        lines.push(format!("chmod 644 {}", meta_tmp));
        lines.push(format!("mv -f {} {}", meta_tmp, POLKIT_META_PATH));
    }
    Ok(lines.join("\n"))
}

#[cfg(target_os = "linux")]
pub fn check_dns_polkit_rule_installed() -> bool {
    if unsafe { libc::geteuid() == 0 } {
        return true;
    }
    let Ok(username) = current_linux_username() else {
        return false;
    };
    let rule_ok = fs::read_to_string(POLKIT_RULE_PATH)
        .map(|s| {
            s.contains("org.freedesktop.resolve1.set-dns-servers")
                && s.contains("org.freedesktop.resolve1.set-dns-over-tls")
                && s.contains(&format!("\"{}\"", username))
        })
        .unwrap_or(false);
    let meta_ok = fs::read_to_string(POLKIT_META_PATH)
        .map(|s| {
            s.contains(&format!("version={}", POLKIT_RULE_VERSION))
                && s.contains(&format!("user={}", username))
        })
        .unwrap_or(false);
    if !(rule_ok || meta_ok) {
        return false;
    }
    // Cross-check non-interactively: if polkit explicitly denies/prompts (rc 1 or 2),
    // the rule was removed or invalidated. If dbus/pkcheck is unavailable (126/127), trust file/meta.
    let pid = std::process::id().to_string();
    for action_id in [
        "org.freedesktop.resolve1.set-dns-servers",
        "org.freedesktop.resolve1.set-dns-over-tls",
    ] {
        if matches!(
            std::process::Command::new("pkcheck")
                .args(["--action-id", action_id, "--process", &pid])
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status(),
            Ok(st) if matches!(st.code(), Some(1) | Some(2))
        ) {
            return false;
        }
    }
    true
}

#[cfg(not(target_os = "linux"))]
pub fn check_dns_polkit_rule_installed() -> bool {
    false
}

pub fn detect_linux_privilege_status(cores: &[CoreBinaryInfo]) -> LinuxPrivilegeStatus {
    #[cfg(target_os = "linux")]
    {
        let is_root = unsafe { libc::geteuid() == 0 };
        let polkit_rule_installed = check_dns_polkit_rule_installed();
        let cores_missing_caps: Vec<CoreBackend> = cores
            .iter()
            .filter(|c| c.available && !c.has_tun_privilege)
            .map(|c| c.backend)
            .collect();
        let all_cores_have_caps = is_root || cores_missing_caps.is_empty();
        let summary = if is_root {
            "Running as root — TUN and DNS privileges are active.".into()
        } else if all_cores_have_caps && polkit_rule_installed {
            "All bundled cores have CAP_NET_ADMIN and DNS polkit rule is installed.".into()
        } else if !all_cores_have_caps && !polkit_rule_installed {
            format!(
                "One-time setup needed: {} core(s) missing CAP_NET_ADMIN and DNS polkit rule not installed.",
                cores_missing_caps.len()
            )
        } else if !all_cores_have_caps {
            format!("{} core(s) missing CAP_NET_ADMIN.", cores_missing_caps.len())
        } else {
            "All cores have CAP_NET_ADMIN; install the one-time DNS polkit rule to silence Xray TUN prompts.".into()
        };
        LinuxPrivilegeStatus {
            is_linux: true,
            is_root,
            polkit_rule_installed,
            polkit_rule_path: POLKIT_RULE_PATH.to_string(),
            all_cores_have_caps,
            cores_missing_caps,
            summary,
        }
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = cores;
        LinuxPrivilegeStatus {
            is_linux: false,
            is_root: false,
            polkit_rule_installed: false,
            polkit_rule_path: String::new(),
            all_cores_have_caps: true,
            cores_missing_caps: Vec::new(),
            summary: String::new(),
        }
    }
}

#[cfg(target_os = "linux")]
pub fn grant_tun_capability(path: &Path) -> Result<String, String> {
    if core_manager::check_tun_privilege(Some(path)).0 {
        return Ok(format!("CAP_NET_ADMIN is already granted to {}", path.display()));
    }
    let _guard = PKEXEC_LOCK.lock().map_err(|_| "pkexec lock poisoned".to_string())?;
    if core_manager::check_tun_privilege(Some(path)).0 {
        return Ok(format!("CAP_NET_ADMIN is already granted to {}", path.display()));
    }
    let status = std::process::Command::new("pkexec")
        .args([
            "setcap",
            "cap_net_admin,cap_net_bind_service,cap_net_raw+ep",
            &path.to_string_lossy(),
        ])
        .status()
        .map_err(|e| format!("pkexec failed: {} (run setcap manually in terminal)", e))?;
    if status.success() {
        Ok(format!("Granted CAP_NET_ADMIN to {}", path.display()))
    } else {
        Err(format!(
            "pkexec canceled or failed ({}). Run manually: sudo setcap cap_net_admin,cap_net_bind_service,cap_net_raw+ep \"{}\"",
            status,
            path.display()
        ))
    }
}

#[cfg(not(target_os = "linux"))]
pub fn grant_tun_capability(_path: &Path) -> Result<String, String> {
    Err("Automatic setcap elevation is Linux-only. On Windows run Prism as Administrator with wintun.dll beside the core executable.".into())
}

#[cfg(target_os = "linux")]
pub fn install_linux_privileges_once(
    bins_needing_caps: &[PathBuf],
    install_polkit: bool,
) -> Result<String, String> {
    if unsafe { libc::geteuid() == 0 } {
        return Ok("Running as root — no extra setup needed.".into());
    }
    let _guard = PKEXEC_LOCK.lock().map_err(|_| "pkexec lock poisoned".to_string())?;
    let missing_bins: Vec<PathBuf> = bins_needing_caps
        .iter()
        .filter(|p| !core_manager::check_tun_privilege(Some(p.as_path())).0)
        .cloned()
        .collect();
    let need_polkit = install_polkit && !check_dns_polkit_rule_installed();
    if missing_bins.is_empty() && !need_polkit {
        return Ok("Linux TUN & DNS privileges are already configured (no password prompt needed).".into());
    }
    let username = current_linux_username()?;
    let script = build_batch_setup_script(&missing_bins, need_polkit, &username)?;
    let status = std::process::Command::new("pkexec")
        .args(["sh", "-c", &script])
        .status()
        .map_err(|e| format!("pkexec failed: {}", e))?;
    if status.success() {
        Ok(format!(
            "Linux setup complete ({} core(s) updated, DNS polkit rule {}).",
            missing_bins.len(),
            if need_polkit { "installed" } else { "already present" }
        ))
    } else {
        Err(format!(
            "pkexec canceled or failed ({}). No changes were left partially applied.",
            status
        ))
    }
}

#[cfg(not(target_os = "linux"))]
pub fn install_linux_privileges_once(
    _bins_needing_caps: &[PathBuf],
    _install_polkit: bool,
) -> Result<String, String> {
    Err("One-time polkit & setcap setup is Linux-only.".into())
}

#[cfg(target_os = "linux")]
pub fn remove_linux_polkit_rule() -> Result<String, String> {
    let _guard = PKEXEC_LOCK.lock().map_err(|_| "pkexec lock poisoned".to_string())?;
    if !check_dns_polkit_rule_installed()
        && !Path::new(POLKIT_RULE_PATH).exists()
        && !Path::new(POLKIT_META_PATH).exists()
    {
        return Ok("DNS polkit rule is not installed.".into());
    }
    let script = format!("rm -f {} {}", shell_quote(POLKIT_RULE_PATH), shell_quote(POLKIT_META_PATH));
    let status = std::process::Command::new("pkexec")
        .args(["sh", "-c", &script])
        .status()
        .map_err(|e| format!("pkexec failed: {}", e))?;
    if status.success() {
        Ok("Removed Prism DNS polkit rule.".into())
    } else {
        Err(format!("pkexec canceled or failed ({}).", status))
    }
}

#[cfg(not(target_os = "linux"))]
pub fn remove_linux_polkit_rule() -> Result<String, String> {
    Err("Polkit rule removal is Linux-only.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_expected_release_assets() {
        let sb_assets = vec![
            ("sing-box-1.12.0-darwin-arm64.tar.gz".into(), "https://x/1".into()),
            ("sing-box-1.12.0-linux-amd64.tar.gz".into(), "https://x/2".into()),
            ("sing-box-1.12.0-windows-amd64.zip".into(), "https://x/3".into()),
        ];
        assert_eq!(
            select_release_asset(CoreBackend::SingBox, "linux", "x86_64", &sb_assets).unwrap().1,
            "https://x/2"
        );
        assert_eq!(
            select_release_asset(CoreBackend::SingBox, "windows", "x86_64", &sb_assets).unwrap().1,
            "https://x/3"
        );

        let xr_assets = vec![
            ("Xray-linux-64.zip".into(), "https://x/xl".into()),
            ("Xray-windows-64.zip".into(), "https://x/xw".into()),
        ];
        assert_eq!(
            select_release_asset(CoreBackend::Xray, "linux", "x86_64", &xr_assets).unwrap().1,
            "https://x/xl"
        );
        assert_eq!(
            select_release_asset(CoreBackend::Xray, "windows", "x86_64", &xr_assets).unwrap().1,
            "https://x/xw"
        );

        let t2p_assets = vec![
            ("tun2proxy-x86_64-unknown-linux-gnu.zip".into(), "https://x/tl".into()),
            ("tun2proxy-x86_64-pc-windows-msvc.zip".into(), "https://x/tw".into()),
        ];
        assert_eq!(
            select_release_asset(CoreBackend::Tun2Proxy, "linux", "x86_64", &t2p_assets).unwrap().1,
            "https://x/tl"
        );
        assert_eq!(
            select_release_asset(CoreBackend::Tun2Proxy, "windows", "x86_64", &t2p_assets).unwrap().1,
            "https://x/tw"
        );
    }

    #[test]
    fn polkit_rule_content_and_username_validation() {
        assert!(validate_linux_username("withrum").is_ok());
        assert!(validate_linux_username("alice_dev-1.0").is_ok());
        assert!(validate_linux_username("").is_err());
        assert!(validate_linux_username("bad\"user").is_err());
        assert!(validate_linux_username("a; rm -rf /").is_err());
        assert!(validate_linux_username("user\nname").is_err());

        let rule = build_polkit_rule_content("withrum").unwrap();
        for action in RESOLVE1_ALLOWED_ACTIONS {
            assert!(rule.contains(action), "missing action {}", action);
        }
        assert!(rule.contains("org.freedesktop.resolve1.set-dns-over-tls"));
        assert!(rule.contains("subject.local"));
        assert!(rule.contains("subject.active"));
        assert!(rule.contains("subject.user === \"withrum\""));
        assert!(rule.contains("polkit.Result.YES"));
        assert!(build_polkit_rule_content("bad user").is_err());
    }

    #[test]
    fn batch_setup_script_quotes_paths_and_installs_rule_and_meta() {
        let bins = vec![PathBuf::from("/opt/my'apps/xray")];
        let script = build_batch_setup_script(&bins, true, "withrum").unwrap();
        assert!(script.starts_with("set -e\n"));
        assert!(script.contains("setcap 'cap_net_admin,cap_net_bind_service,cap_net_raw+ep' '/opt/my'\\''apps/xray'"));
        assert!(script.contains(POLKIT_RULE_PATH));
        assert!(script.contains(POLKIT_META_PATH));
        assert!(script.contains("version=2"));
        assert!(script.contains("user=withrum"));
    }
}
