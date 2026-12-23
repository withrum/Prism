//! Deterministic, privacy-safe HWID generation and sanitized device metadata headers
//! for Happ-compatible subscription panels (e.g., Remnawave / WPN.ME).

use crate::models::DeviceIdentityInfo;
use reqwest::header::{HeaderMap, HeaderName, HeaderValue};
use sha2::{Digest, Sha256};
use std::path::Path;

pub const HWID_SALT_PREFIX: &str = "prism-hwid-v1:";
pub const DEFAULT_DEVICE_MODEL: &str = "Prism Desktop";
pub const MAX_HEADER_VALUE_LEN: usize = 64;
const FALLBACK_DEVICE_ID_FILE: &str = "device-id";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceHeaders {
    pub hwid: String,
    pub device_os: String,
    pub ver_os: String,
    pub device_model: String,
}

impl DeviceHeaders {
    pub fn to_header_pairs(&self) -> [(&'static str, &str); 4] {
        [
            ("x-hwid", &self.hwid),
            ("x-device-os", &self.device_os),
            ("x-ver-os", &self.ver_os),
            ("x-device-model", &self.device_model),
        ]
    }
}

/// Hash a raw device identifier with SHA-256 and the app-specific salt prefix,
/// returning the first 32 lowercase hexadecimal characters (128 bits).
pub fn hash_raw_hwid(raw: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(HWID_SALT_PREFIX.as_bytes());
    hasher.update(raw.trim().as_bytes());
    let digest = hasher.finalize();
    let mut out = String::with_capacity(32);
    for b in &digest[..16] {
        use std::fmt::Write;
        let _ = write!(&mut out, "{:02x}", b);
    }
    out
}

/// Read the OS-provided machine identifier without mutating disk state.
pub fn read_os_machine_id() -> Option<String> {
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
        use winreg::enums::HKEY_LOCAL_MACHINE;
        use winreg::RegKey;
        let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
        let key = hklm.open_subkey(r"SOFTWARE\Microsoft\Cryptography").ok()?;
        let guid: String = key.get_value("MachineGuid").ok()?;
        let trimmed = guid.trim().to_string();
        if trimmed.is_empty() { None } else { Some(trimmed) }
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        None
    }
}

/// Read or lazily generate & persist a UUID v4 fallback identifier in `data_dir`.
pub fn read_or_create_fallback_id(data_dir: &Path) -> String {
    let path = data_dir.join(FALLBACK_DEVICE_ID_FILE);
    if let Ok(existing) = std::fs::read_to_string(&path) {
        let trimmed = existing.trim();
        if !trimmed.is_empty() {
            let _ = crate::storage::tighten_file_permissions(&path);
            return trimmed.to_string();
        }
    }
    let id = uuid::Uuid::new_v4().to_string();
    let _ = crate::storage::ensure_private_dir(data_dir);
    let _ = crate::storage::write_private_file(&path, id.as_bytes());
    id
}

/// Resolve the hashed 32-char lowercase hex HWID.
/// Uses `hwid_override` when set and non-empty; otherwise derives from OS machine ID
/// or persisted fallback UUID v4 in `data_dir`.
pub fn resolve_hwid(data_dir: &Path, hwid_override: Option<&str>) -> String {
    if let Some(custom) = hwid_override.map(str::trim).filter(|s| !s.is_empty()) {
        return hash_raw_hwid(custom);
    }
    let raw = read_os_machine_id().unwrap_or_else(|| read_or_create_fallback_id(data_dir));
    hash_raw_hwid(&raw)
}

/// Keep printable ASCII only (0x20..=0x7E), collapse whitespace runs into single spaces,
/// trim edges, and cap the resulting string to `max_len` bytes.
pub fn sanitize_header_value(raw: &str, max_len: usize) -> String {
    let mut out = String::with_capacity(raw.len().min(max_len));
    let mut prev_space = false;
    for ch in raw.chars() {
        if !ch.is_ascii() {
            continue;
        }
        if ch.is_ascii_whitespace() || ch.is_ascii_control() {
            if matches!(ch, ' ' | '\t' | '\n' | '\r') && !out.is_empty() && !prev_space {
                prev_space = true;
            }
            continue;
        }
        if prev_space {
            if out.len() + 1 >= max_len {
                break;
            }
            out.push(' ');
            prev_space = false;
        }
        if out.len() >= max_len {
            break;
        }
        out.push(ch);
    }
    while out.ends_with(' ') {
        out.pop();
    }
    out
}

pub fn resolve_device_os() -> String {
    match std::env::consts::OS {
        "linux" => "Linux".to_string(),
        "windows" => "Windows".to_string(),
        "macos" => "macOS".to_string(),
        other => {
            let s = sanitize_header_value(other, MAX_HEADER_VALUE_LEN);
            if s.is_empty() { "Unknown".to_string() } else { s }
        }
    }
}

pub fn resolve_ver_os() -> String {
    #[cfg(target_os = "linux")]
    {
        let kernel = std::fs::read_to_string("/proc/sys/kernel/osrelease")
            .ok()
            .map(|s| sanitize_header_value(&s, 32))
            .filter(|s| !s.is_empty());
        let pretty = std::fs::read_to_string("/etc/os-release")
            .ok()
            .and_then(|text| {
                text.lines()
                    .find_map(|l| l.strip_prefix("PRETTY_NAME="))
                    .map(|v| sanitize_header_value(v.trim_matches('"'), 32))
            })
            .filter(|s| !s.is_empty());
        let combined = match (pretty, kernel) {
            (Some(p), Some(k)) => format!("{} ({})", p, k),
            (Some(p), None) => p,
            (None, Some(k)) => k,
            (None, None) => "unknown".to_string(),
        };
        let sanitized = sanitize_header_value(&combined, MAX_HEADER_VALUE_LEN);
        if sanitized.is_empty() { "unknown".to_string() } else { sanitized }
    }
    #[cfg(target_os = "windows")]
    {
        use winreg::enums::HKEY_LOCAL_MACHINE;
        use winreg::RegKey;
        let version = (|| -> Option<String> {
            let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
            let key = hklm
                .open_subkey(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion")
                .ok()?;
            let major: u32 = key.get_value("CurrentMajorVersionNumber").unwrap_or(10);
            let build_str: String = key.get_value("CurrentBuildNumber").unwrap_or_default();
            let build_num = build_str.trim().parse::<u32>().unwrap_or(0);
            let display_ver: String = key.get_value("DisplayVersion").unwrap_or_default();
            let win_gen = if build_num >= 22000 {
                "11".to_string()
            } else {
                major.to_string()
            };
            let formatted = if !display_ver.trim().is_empty() && !build_str.trim().is_empty() {
                format!("{} {} ({})", win_gen, display_ver.trim(), build_str.trim())
            } else if !build_str.trim().is_empty() {
                format!("10.0.{}", build_str.trim())
            } else {
                win_gen
            };
            Some(formatted)
        })();
        let sanitized = version
            .as_deref()
            .map(|v| sanitize_header_value(v, MAX_HEADER_VALUE_LEN))
            .unwrap_or_default();
        if sanitized.is_empty() { "10".to_string() } else { sanitized }
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        "unknown".to_string()
    }
}

pub fn read_os_hostname() -> Option<String> {
    #[cfg(target_os = "linux")]
    {
        std::fs::read_to_string("/proc/sys/kernel/hostname")
            .or_else(|_| std::fs::read_to_string("/etc/hostname"))
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .or_else(|| std::env::var("HOSTNAME").ok().filter(|s| !s.trim().is_empty()))
    }
    #[cfg(target_os = "windows")]
    {
        std::env::var("COMPUTERNAME")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .or_else(|| std::env::var("HOSTNAME").ok().filter(|s| !s.trim().is_empty()))
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        std::env::var("HOSTNAME").ok().filter(|s| !s.trim().is_empty())
    }
}

pub fn resolve_device_model(custom_device_name: &str, detected_hostname: Option<&str>) -> String {
    let custom = sanitize_header_value(custom_device_name, MAX_HEADER_VALUE_LEN);
    if !custom.is_empty() {
        return custom;
    }
    if let Some(host) = detected_hostname {
        let sanitized = sanitize_header_value(host, MAX_HEADER_VALUE_LEN);
        if !sanitized.is_empty() {
            return sanitized;
        }
    }
    DEFAULT_DEVICE_MODEL.to_string()
}

pub fn collect_device_identity(
    data_dir: &Path,
    hwid_override: Option<&str>,
    custom_device_name: &str,
) -> DeviceIdentityInfo {
    let hostname = read_os_hostname();
    let default_device_model = resolve_device_model("", hostname.as_deref());
    let device_model = resolve_device_model(custom_device_name, hostname.as_deref());
    let is_overridden = hwid_override
        .map(|s| !s.trim().is_empty())
        .unwrap_or(false);
    DeviceIdentityInfo {
        hwid: resolve_hwid(data_dir, hwid_override),
        device_os: resolve_device_os(),
        ver_os: resolve_ver_os(),
        device_model,
        default_device_model,
        is_overridden,
    }
}

pub fn build_device_headers_from_identity(identity: &DeviceIdentityInfo) -> DeviceHeaders {
    DeviceHeaders {
        hwid: identity.hwid.clone(),
        device_os: identity.device_os.clone(),
        ver_os: identity.ver_os.clone(),
        device_model: identity.device_model.clone(),
    }
}

pub fn collect_device_headers(
    data_dir: &Path,
    hwid_override: Option<&str>,
    custom_device_name: &str,
) -> DeviceHeaders {
    let identity = collect_device_identity(data_dir, hwid_override, custom_device_name);
    build_device_headers_from_identity(&identity)
}

/// Convert optional `DeviceHeaders` into a `reqwest::header::HeaderMap`.
/// Returns an empty map when `headers` is `None` (toggle disabled).
pub fn build_http_header_map(headers: Option<&DeviceHeaders>) -> HeaderMap {
    let mut map = HeaderMap::new();
    let Some(h) = headers else {
        return map;
    };
    for (name, raw_val) in h.to_header_pairs() {
        let cleaned = sanitize_header_value(raw_val, MAX_HEADER_VALUE_LEN);
        if cleaned.is_empty() {
            continue;
        }
        if let (Ok(hn), Ok(hv)) = (
            HeaderName::from_bytes(name.as_bytes()),
            HeaderValue::from_str(&cleaned),
        ) {
            map.insert(hn, hv);
        }
    }
    map
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hash_is_deterministic_32_lowercase_hex_and_salted() {
        let raw = "0123456789abcdef0123456789abcdef";
        let h1 = hash_raw_hwid(raw);
        let h2 = hash_raw_hwid(&format!("  {} \n", raw));
        let h_other = hash_raw_hwid("fedcba9876543210fedcba9876543210");

        assert_eq!(h1.len(), 32);
        assert_eq!(h1, h2);
        assert_ne!(h1, h_other);
        assert!(h1.chars().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()));
        assert!(!h1.contains(raw));

        // Verify salt prevents matching unsalted SHA-256(raw).
        let mut unsalted = Sha256::new();
        unsalted.update(raw.as_bytes());
        let unsalted_hex: String = unsalted.finalize()[..16]
            .iter()
            .map(|b| format!("{:02x}", b))
            .collect();
        assert_ne!(h1, unsalted_hex);
    }

    #[test]
    fn fallback_id_persists_in_data_dir() {
        let dir = std::env::temp_dir().join(format!("prism-hwid-fallback-{}", uuid::Uuid::new_v4()));
        let id1 = read_or_create_fallback_id(&dir);
        let id2 = read_or_create_fallback_id(&dir);
        assert_eq!(id1, id2);
        assert!(uuid::Uuid::parse_str(&id1).is_ok());
        assert!(dir.join(FALLBACK_DEVICE_ID_FILE).is_file());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn metadata_sanitization_and_fallbacks() {
        let dirty = "  Мой\r\nPC\t\x00🔥  Workstation   01  ";
        assert_eq!(sanitize_header_value(dirty, 64), "PC Workstation 01");

        let long = "a".repeat(120);
        assert_eq!(sanitize_header_value(&long, 64).len(), 64);

        // Non-ASCII-only custom name falls back to hostname.
        assert_eq!(
            resolve_device_model("🔥🔥Привет", Some("arch-desktop")),
            "arch-desktop"
        );
        // Empty custom name + empty/non-ASCII hostname falls back to default.
        assert_eq!(resolve_device_model("", Some("   ")), DEFAULT_DEVICE_MODEL);
        assert_eq!(resolve_device_model("", Some("💻")), DEFAULT_DEVICE_MODEL);
        assert_eq!(resolve_device_model("", None), DEFAULT_DEVICE_MODEL);
        // Valid custom override wins over hostname.
        assert_eq!(
            resolve_device_model("Home Linux Box", Some("arch-desktop")),
            "Home Linux Box"
        );
    }

    #[test]
    fn header_map_construction_and_toggle_off() {
        let empty = build_http_header_map(None);
        assert!(empty.is_empty());

        let hdrs = DeviceHeaders {
            hwid: hash_raw_hwid("machine-abc"),
            device_os: "Linux".into(),
            ver_os: "EndeavourOS (6.12)".into(),
            device_model: "My PC".into(),
        };
        let map = build_http_header_map(Some(&hdrs));
        assert_eq!(map.len(), 4);
        assert_eq!(map.get("x-hwid").unwrap().to_str().unwrap(), hdrs.hwid);
        assert_eq!(map.get("x-device-os").unwrap().to_str().unwrap(), "Linux");
        assert_eq!(map.get("x-ver-os").unwrap().to_str().unwrap(), "EndeavourOS (6.12)");
        assert_eq!(map.get("x-device-model").unwrap().to_str().unwrap(), "My PC");
    }
}
