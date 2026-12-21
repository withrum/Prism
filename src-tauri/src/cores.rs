//! Optional in-app core binary downloader/updater (official GitHub releases)
//! and Linux `pkexec setcap` privilege helper.

use crate::core_manager;
use crate::models::{CoreBackend, CoreBinaryInfo, CoreDownloadProgress};
use futures::StreamExt;
use std::fs::{self, File};
use std::io::{Cursor, Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;
use tauri::{AppHandle, Emitter};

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
        .user_agent("Prism-Core-Updater/0.1.0")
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

#[cfg(target_os = "linux")]
pub fn grant_tun_capability(path: &Path) -> Result<String, String> {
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
}
