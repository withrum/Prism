//! Optional in-app core binary downloader/updater (official GitHub releases)
//! and Linux `pkexec setcap` privilege helper.

use crate::core_manager;
use crate::models::{CoreBackend, CoreBinaryInfo, CoreDownloadProgress, LinuxPrivilegeStatus};
use crate::storage;
use futures::StreamExt;
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::{Cursor, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;
use tauri::{AppHandle, Emitter};

/// Serializes all `pkexec` invocations so polkit password dialogs never stack concurrently.
static PKEXEC_LOCK: Mutex<()> = Mutex::new(());

pub const MAX_CORE_ARCHIVE_BYTES: u64 = 120 * 1024 * 1024;
pub const MAX_EXTRACTED_FILE_BYTES: u64 = 150 * 1024 * 1024;
pub const MAX_CHECKSUM_FILE_BYTES: u64 = 256 * 1024;
pub const TUN_CAPABILITIES: &str = "cap_net_admin+ep";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseAsset {
    pub name: String,
    pub download_url: String,
    pub sha256: Option<String>,
}

pub fn parse_github_digest(digest: &str) -> Option<String> {
    let hex = digest
        .trim()
        .strip_prefix("sha256:")
        .or_else(|| digest.trim().strip_prefix("SHA256:"))?;
    let clean = hex.trim();
    if clean.len() == 64 && clean.chars().all(|c| c.is_ascii_hexdigit()) {
        Some(clean.to_ascii_lowercase())
    } else {
        None
    }
}

pub fn find_checksum_asset<'a>(
    asset_name: &str,
    assets: &'a [ReleaseAsset],
) -> Option<&'a ReleaseAsset> {
    let target = asset_name.to_ascii_lowercase();
    for suffix in [".dgst", ".sha256", ".sha256sum"] {
        let exact = format!("{}{}", target, suffix);
        if let Some(a) = assets.iter().find(|a| a.name.to_ascii_lowercase() == exact) {
            return Some(a);
        }
    }
    assets.iter().find(|a| {
        let low = a.name.to_ascii_lowercase();
        (low.contains("checksums") && low.ends_with(".txt"))
            || low.contains("sha256sum")
            || low.ends_with(".sha256")
    })
}

pub fn parse_sha256_from_checksum_text(text: &str, asset_name: &str) -> Option<String> {
    let target = Path::new(asset_name)
        .file_name()
        .map(|s| s.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_else(|| asset_name.to_ascii_lowercase());

    let is_hex64 = |s: &str| s.len() == 64 && s.chars().all(|c| c.is_ascii_hexdigit());

    // 1. Xray `.dgst` format: `SHA2-256= <hex>` or `SHA256= <hex>`
    for line in text.lines() {
        let trimmed = line.trim();
        let lower = trimmed.to_ascii_lowercase();
        if let Some(rest) = lower
            .strip_prefix("sha2-256=")
            .or_else(|| lower.strip_prefix("sha256="))
            .or_else(|| lower.strip_prefix("sha2-256 ="))
            .or_else(|| lower.strip_prefix("sha256 ="))
        {
            let h = rest.trim();
            if is_hex64(h) {
                return Some(h.to_ascii_lowercase());
            }
        }
    }

    // 2. GNU `sha256sum` format: `<hex>  <filename>` or `<hex> *<filename>`
    let mut single_hash_candidates: Vec<String> = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let mut parts = trimmed.split_whitespace();
        let Some(first) = parts.next() else { continue };
        if !is_hex64(first) {
            continue;
        }
        if let Some(name_tok) = parts.next() {
            let fname_clean = name_tok.trim_start_matches('*');
            let fname = Path::new(fname_clean)
                .file_name()
                .map(|s| s.to_string_lossy().to_ascii_lowercase())
                .unwrap_or_else(|| fname_clean.to_ascii_lowercase());
            if fname == target {
                return Some(first.to_ascii_lowercase());
            }
        } else {
            single_hash_candidates.push(first.to_ascii_lowercase());
        }
    }

    // 3. Bare single-hash `.sha256` file
    if single_hash_candidates.len() == 1 {
        return single_hash_candidates.pop();
    }
    None
}

pub fn compute_sha256_hex(data: &[u8]) -> String {
    let digest = Sha256::digest(data);
    let mut out = String::with_capacity(64);
    for b in digest {
        use std::fmt::Write;
        let _ = write!(&mut out, "{:02x}", b);
    }
    out
}

pub fn verify_sha256(data: &[u8], expected_hex: &str) -> Result<String, String> {
    let expected = expected_hex.trim().to_ascii_lowercase();
    if expected.len() != 64 || !expected.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err("Invalid expected SHA-256 checksum format".into());
    }
    let actual = compute_sha256_hex(data);
    if actual == expected {
        Ok(actual)
    } else {
        Err(format!(
            "SHA-256 checksum mismatch (expected {}, got {})",
            expected, actual
        ))
    }
}

fn copy_bounded<R: Read, W: Write>(
    reader: R,
    writer: &mut W,
    max_bytes: u64,
    label: &str,
) -> Result<u64, String> {
    let mut limited = reader.take(max_bytes.saturating_add(1));
    let copied = std::io::copy(&mut limited, writer).map_err(|e| format!("extract {}: {}", label, e))?;
    if copied > max_bytes {
        return Err(format!(
            "Extracted file `{}` exceeded maximum allowed size ({} bytes)",
            label, max_bytes
        ));
    }
    Ok(copied)
}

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

pub fn select_release_asset_from_list(
    backend: CoreBackend,
    os: &str,
    arch: &str,
    assets: &[ReleaseAsset],
) -> Option<ReleaseAsset> {
    let pairs: Vec<(String, String)> = assets
        .iter()
        .map(|a| (a.name.clone(), a.download_url.clone()))
        .collect();
    let (name, _) = select_release_asset(backend, os, arch, &pairs)?;
    assets.iter().find(|a| a.name == name).cloned()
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
        .redirect(reqwest::redirect::Policy::custom(|attempt| {
            if attempt.previous().len() >= 10 {
                return attempt.error("Too many redirects");
            }
            if !attempt.url().scheme().eq_ignore_ascii_case("https") {
                return attempt.error("Insecure redirect scheme blocked");
            }
            attempt.follow()
        }))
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

    let selected = select_release_asset_from_list(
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
    let asset_name = selected.name.clone();
    let download_url = selected.download_url.clone();
    if !download_url.to_ascii_lowercase().starts_with("https://") {
        let msg = format!("Refusing insecure download URL for {}", asset_name);
        emit_progress(app, backend, "error", 0, None, tag.clone(), &msg);
        return Err(msg);
    }

    let mut expected_sha256 = selected.sha256.clone();
    if expected_sha256.is_none() {
        if let Some(cs_asset) = find_checksum_asset(&asset_name, &assets) {
            if cs_asset.download_url.to_ascii_lowercase().starts_with("https://") {
                if let Ok(cs_resp) = client
                    .get(&cs_asset.download_url)
                    .timeout(Duration::from_secs(20))
                    .send()
                    .await
                {
                    if cs_resp.status().is_success() {
                        if let Ok(cs_bytes) =
                            read_stream_bounded(cs_resp, MAX_CHECKSUM_FILE_BYTES, "checksum file")
                                .await
                        {
                            let cs_text = String::from_utf8_lossy(&cs_bytes);
                            expected_sha256 =
                                parse_sha256_from_checksum_text(&cs_text, &asset_name);
                        }
                    }
                }
            }
        }
    }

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
    if let Some(len) = total {
        if len > MAX_CORE_ARCHIVE_BYTES {
            let msg = format!(
                "Core archive `{}` exceeds maximum allowed size ({} > {} bytes)",
                asset_name, len, MAX_CORE_ARCHIVE_BYTES
            );
            emit_progress(app, backend, "error", 0, total, tag.clone(), &msg);
            return Err(msg);
        }
    }
    let mut stream = resp.bytes_stream();
    let cap = total
        .unwrap_or(16 * 1024 * 1024)
        .min(MAX_CORE_ARCHIVE_BYTES) as usize;
    let mut bytes: Vec<u8> = Vec::with_capacity(cap);
    let mut downloaded: u64 = 0;
    let mut last_pct: Option<u8> = None;

    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|e| format!("Stream read failed: {}", e))?;
        downloaded = downloaded.saturating_add(chunk.len() as u64);
        if downloaded > MAX_CORE_ARCHIVE_BYTES {
            let msg = format!(
                "Download aborted: `{}` exceeded maximum allowed size ({} bytes)",
                asset_name, MAX_CORE_ARCHIVE_BYTES
            );
            emit_progress(app, backend, "error", downloaded, total, tag.clone(), &msg);
            return Err(msg);
        }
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

    if let Some(ref exp) = expected_sha256 {
        if let Err(e) = verify_sha256(&bytes, exp) {
            let msg = format!("Integrity check failed for {}: {}", asset_name, e);
            emit_progress(app, backend, "error", downloaded, total, tag.clone(), &msg);
            return Err(msg);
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
    storage::ensure_private_dir(&cores_dir).map_err(|e| format!("create cores dir: {}", e))?;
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
        perms.set_mode(0o700);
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

async fn read_stream_bounded(
    resp: reqwest::Response,
    max_bytes: u64,
    label: &str,
) -> Result<Vec<u8>, String> {
    let content_len = resp.content_length();
    if let Some(len) = content_len {
        if len > max_bytes {
            return Err(format!(
                "{} exceeds maximum allowed size ({} > {} bytes)",
                label, len, max_bytes
            ));
        }
    }
    let mut stream = resp.bytes_stream();
    let mut buf = Vec::with_capacity(content_len.unwrap_or(0).min(max_bytes) as usize);
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|e| format!("Stream read failed for {}: {}", label, e))?;
        if (buf.len() as u64).saturating_add(chunk.len() as u64) > max_bytes {
            return Err(format!(
                "{} exceeded maximum allowed size ({} bytes)",
                label, max_bytes
            ));
        }
        buf.extend_from_slice(&chunk);
    }
    Ok(buf)
}

async fn fetch_release_assets(
    client: &reqwest::Client,
    repo: &str,
) -> Result<(Option<String>, Vec<ReleaseAsset>), String> {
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
                let assets: Vec<ReleaseAsset> = release
                    .get("assets")
                    .and_then(|a| a.as_array())
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|item| {
                                let name = item.get("name")?.as_str()?.to_string();
                                let download_url =
                                    item.get("browser_download_url")?.as_str()?.to_string();
                                let sha256 = item
                                    .get("digest")
                                    .and_then(|d| d.as_str())
                                    .and_then(parse_github_digest);
                                Some(ReleaseAsset {
                                    name,
                                    download_url,
                                    sha256,
                                })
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
    let html_resp = client
        .get(format!("https://github.com/{}/releases/expanded_assets/{}", repo, tag))
        .timeout(Duration::from_secs(20))
        .send()
        .await
        .map_err(|e| format!("Failed to fetch release assets: {}", e))?;
    let html_bytes = read_stream_bounded(html_resp, 4 * 1024 * 1024, "release HTML").await?;
    let html = String::from_utf8_lossy(&html_bytes).into_owned();
    let mut assets = Vec::new();
    let marker = "href=\"/";
    let mut rest = html.as_str();
    while let Some(pos) = rest.find(marker) {
        rest = &rest[pos + 6..];
        let Some(end) = rest.find('"') else { break };
        let href = &rest[..end];
        if href.contains("/releases/download/") {
            if let Some(name) = href.rsplit('/').next() {
                assets.push(ReleaseAsset {
                    name: name.to_string(),
                    download_url: format!("https://github.com{}", href),
                    sha256: None,
                });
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

    let extract_res = (|| -> Result<(), String> {
        if low.ends_with(".tar.gz") || low.ends_with(".tgz") {
            let gz = flate2::read::GzDecoder::new(Cursor::new(data));
            let mut archive = tar::Archive::new(gz);
            let mut found = false;
            for entry in archive.entries().map_err(|e| format!("tar read: {}", e))? {
                let entry = entry.map_err(|e| format!("tar entry: {}", e))?;
                if entry.header().entry_type().is_symlink()
                    || entry.header().entry_type().is_hard_link()
                {
                    continue;
                }
                let path = entry.path().map_err(|e| e.to_string())?;
                let fname = path
                    .file_name()
                    .map(|s| s.to_string_lossy().to_lowercase())
                    .unwrap_or_default();
                if wanted_names.iter().any(|w| w.to_lowercase() == fname) {
                    let mut out = File::create(&tmp_path).map_err(|e| e.to_string())?;
                    copy_bounded(entry, &mut out, MAX_EXTRACTED_FILE_BYTES, &fname)?;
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
                let file = archive.by_index(i).map_err(|e| format!("zip entry: {}", e))?;
                if file.is_dir() {
                    continue;
                }
                let fname = Path::new(file.name())
                    .file_name()
                    .map(|s| s.to_string_lossy().to_lowercase())
                    .unwrap_or_default();
                if wanted_names.iter().any(|w| w.to_lowercase() == fname) {
                    if file.size() > MAX_EXTRACTED_FILE_BYTES {
                        return Err(format!(
                            "Extracted file `{}` exceeds maximum allowed size ({} bytes)",
                            fname, MAX_EXTRACTED_FILE_BYTES
                        ));
                    }
                    let mut out = File::create(&tmp_path).map_err(|e| e.to_string())?;
                    copy_bounded(file, &mut out, MAX_EXTRACTED_FILE_BYTES, &fname)?;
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
        Ok(())
    })();

    if let Err(e) = extract_res {
        let _ = fs::remove_file(&tmp_path);
        return Err(e);
    }

    #[cfg(target_os = "windows")]
    if dest_path.exists() {
        let _ = fs::remove_file(dest_path);
    }
    fs::rename(&tmp_path, dest_path).map_err(|e| {
        let _ = fs::remove_file(&tmp_path);
        format!("install binary: {}", e)
    })?;
    Ok(())
}

fn extract_optional_zip_assets(data: &[u8], names: &[&str], dest_dir: &Path) -> Result<(), String> {
    let mut archive =
        zip::ZipArchive::new(Cursor::new(data)).map_err(|e| format!("zip read: {}", e))?;
    for i in 0..archive.len() {
        let file = archive.by_index(i).map_err(|e| format!("zip entry: {}", e))?;
        if file.is_dir() {
            continue;
        }
        let fname = Path::new(file.name())
            .file_name()
            .map(|s| s.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        if let Some(target) = names.iter().find(|n| n.to_lowercase() == fname) {
            if file.size() > MAX_EXTRACTED_FILE_BYTES {
                return Err(format!(
                    "Extracted asset `{}` exceeds maximum allowed size ({} bytes)",
                    target, MAX_EXTRACTED_FILE_BYTES
                ));
            }
            let dest = dest_dir.join(target);
            let tmp = dest_dir.join(format!("{}.tmp", target));
            let res = (|| -> Result<(), String> {
                let mut out = File::create(&tmp).map_err(|e| e.to_string())?;
                copy_bounded(file, &mut out, MAX_EXTRACTED_FILE_BYTES, target)?;
                out.sync_all().map_err(|e| e.to_string())?;
                Ok(())
            })();
            if let Err(e) = res {
                let _ = fs::remove_file(&tmp);
                return Err(e);
            }
            #[cfg(target_os = "windows")]
            if dest.exists() {
                let _ = fs::remove_file(&dest);
            }
            fs::rename(&tmp, &dest).map_err(|e| {
                let _ = fs::remove_file(&tmp);
                e.to_string()
            })?;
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

pub fn validate_cap_target_path(path: &Path) -> Result<PathBuf, String> {
    let meta = fs::symlink_metadata(path)
        .map_err(|e| format!("Core binary not accessible ({}): {}", path.display(), e))?;
    if meta.file_type().is_symlink() {
        return Err(format!(
            "Refusing to apply capabilities to symbolic link: {}",
            path.display()
        ));
    }
    if !meta.file_type().is_file() {
        return Err(format!(
            "Capability target is not a regular file: {}",
            path.display()
        ));
    }
    fs::canonicalize(path)
        .map_err(|e| format!("Failed to resolve canonical path for {}: {}", path.display(), e))
}

pub fn build_batch_setup_script(
    bins_needing_caps: &[PathBuf],
    install_polkit: bool,
    username: &str,
) -> Result<String, String> {
    let mut lines: Vec<String> = vec!["set -e".into()];
    for bin in bins_needing_caps {
        let canon = validate_cap_target_path(bin)?;
        let p = canon.to_string_lossy();
        lines.push(format!("setcap '{}' {}", TUN_CAPABILITIES, shell_quote(&p)));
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
    let canon = validate_cap_target_path(path)?;
    if core_manager::check_tun_privilege(Some(&canon)).0 {
        return Ok(format!("CAP_NET_ADMIN is already granted to {}", canon.display()));
    }
    let _guard = PKEXEC_LOCK.lock().map_err(|_| "pkexec lock poisoned".to_string())?;
    if core_manager::check_tun_privilege(Some(&canon)).0 {
        return Ok(format!("CAP_NET_ADMIN is already granted to {}", canon.display()));
    }
    let status = std::process::Command::new("pkexec")
        .args(["setcap", TUN_CAPABILITIES, &canon.to_string_lossy()])
        .status()
        .map_err(|e| format!("pkexec failed: {} (run setcap manually in terminal)", e))?;
    if status.success() {
        Ok(format!("Granted CAP_NET_ADMIN to {}", canon.display()))
    } else {
        Err(format!(
            "pkexec canceled or failed ({}). Run manually: sudo setcap {} \"{}\"",
            status,
            TUN_CAPABILITIES,
            canon.display()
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
        let dir = std::env::temp_dir()
            .join(format!("prism-cap-{}", uuid::Uuid::new_v4()))
            .join("my'apps");
        fs::create_dir_all(&dir).unwrap();
        let bin = dir.join("xray");
        fs::write(&bin, b"fake").unwrap();

        let script = build_batch_setup_script(&[bin], true, "withrum").unwrap();
        assert!(script.starts_with("set -e\n"));
        assert!(
            script.contains("setcap 'cap_net_admin+ep' ") && script.contains("my'\\''apps/xray'"),
            "unexpected script: {}",
            script
        );
        assert!(script.contains(POLKIT_RULE_PATH));
        assert!(script.contains(POLKIT_META_PATH));
        assert!(script.contains("version=2"));
        assert!(script.contains("user=withrum"));

        let _ = fs::remove_dir_all(dir.parent().unwrap());
    }

    #[cfg(unix)]
    #[test]
    fn batch_setup_script_rejects_symlinks() {
        let dir = std::env::temp_dir().join(format!("prism-symlink-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        let real = dir.join("real-xray");
        let link = dir.join("link-xray");
        fs::write(&real, b"bin").unwrap();
        std::os::unix::fs::symlink(&real, &link).unwrap();

        assert!(validate_cap_target_path(&link).is_err());
        assert!(build_batch_setup_script(&[link], false, "withrum").is_err());
        assert!(validate_cap_target_path(&real).is_ok());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn parse_github_digest_and_checksum_formats() {
        let h = "07c256185d6ee3652e09fa55c0b673e2624b565e02c4b9091c79ca7d2f24ef51";
        assert_eq!(parse_github_digest(&format!("sha256:{}", h.to_uppercase())).as_deref(), Some(h));
        assert!(parse_github_digest("md5:abc").is_none());
        assert!(parse_github_digest("sha256:short").is_none());

        let dgst = format!("MD5= 1234\nSHA2-256= {}\n", h);
        assert_eq!(parse_sha256_from_checksum_text(&dgst, "Xray-linux-64.zip").as_deref(), Some(h));

        let other = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
        let sums = format!("{}  other.tar.gz\n{} *sing-box-linux-amd64.tar.gz\n", other, h);
        assert_eq!(
            parse_sha256_from_checksum_text(&sums, "sing-box-linux-amd64.tar.gz").as_deref(),
            Some(h)
        );
        assert!(parse_sha256_from_checksum_text(&sums, "missing.tar.gz").is_none());

        assert_eq!(parse_sha256_from_checksum_text(h, "any.zip").as_deref(), Some(h));
    }

    #[test]
    fn verify_sha256_accepts_match_and_rejects_mismatch() {
        let data = b"prism-security-test";
        let expected = compute_sha256_hex(data);
        assert!(verify_sha256(data, &expected).is_ok());
        assert!(verify_sha256(b"tampered", &expected).is_err());
        assert!(verify_sha256(data, "not-a-hash").is_err());
    }

    #[test]
    fn copy_bounded_rejects_oversized_stream() {
        let payload = vec![0u8; 64];
        let mut out = Vec::new();
        assert!(copy_bounded(Cursor::new(&payload), &mut out, 64, "ok").is_ok());
        let mut out2 = Vec::new();
        assert!(copy_bounded(Cursor::new(&payload), &mut out2, 63, "too-big").is_err());
    }
}
