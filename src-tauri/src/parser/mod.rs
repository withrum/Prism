//! URI / subscription payload parsers.

pub mod hysteria2;
pub mod json_config;
pub mod trojan;
pub mod vless;
pub mod wireguard;

use crate::models::*;
use base64::Engine;
use std::collections::BTreeMap;

// ───────────────────────────── helpers ─────────────────────────────

/// Percent-decoding that keeps `+` literal (unlike form-urlencoded).
pub fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            let h = (b[i + 1] as char).to_digit(16);
            let l = (b[i + 2] as char).to_digit(16);
            if let (Some(h), Some(l)) = (h, l) {
                out.push((h * 16 + l) as u8);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Decode standard/url-safe, padded/unpadded Base64. Returns `None` if invalid.
pub fn decode_base64_flexible(input: &str) -> Option<Vec<u8>> {
    let cleaned: String = input
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '=')
        .map(|c| match c {
            '-' => '+',
            '_' => '/',
            c => c,
        })
        .collect();
    if cleaned.is_empty() {
        return None;
    }
    base64::engine::general_purpose::STANDARD_NO_PAD
        .decode(cleaned.as_bytes())
        .ok()
        .or_else(|| {
            // Tolerate non-canonical trailing bits.
            let cfg = base64::engine::GeneralPurposeConfig::new()
                .with_decode_allow_trailing_bits(true)
                .with_decode_padding_mode(base64::engine::DecodePaddingMode::Indifferent);
            base64::engine::GeneralPurpose::new(&base64::alphabet::STANDARD, cfg)
                .decode(cleaned.as_bytes())
                .ok()
        })
}

pub fn decode_base64_string(input: &str) -> Option<String> {
    decode_base64_flexible(input).and_then(|b| String::from_utf8(b).ok())
}

/// Stable FNV-1a 64 hash used for deterministic server ids.
pub fn fnv1a(s: &str) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

pub fn server_id(subscription_id: Option<&str>, raw: &str) -> String {
    format!("{:016x}", fnv1a(&format!("{}|{}", subscription_id.unwrap_or("-"), raw)))
}

/// Parsed generic URI.
#[derive(Debug, Clone)]
pub struct RawUri {
    pub scheme: String,
    pub userinfo: Option<String>,
    pub host: String,
    pub port: Option<u16>,
    /// Raw port spec (may contain ranges / commas, e.g. hysteria2 port hopping)
    pub port_spec: Option<String>,
    pub query: Vec<(String, String)>,
    pub fragment: String,
}

impl RawUri {
    pub fn get(&self, key: &str) -> Option<&str> {
        let k = key.to_lowercase();
        self.query
            .iter()
            .find(|(q, _)| q.to_lowercase() == k)
            .map(|(_, v)| v.as_str())
            .filter(|v| !v.is_empty())
    }
    pub fn first(&self, keys: &[&str]) -> Option<String> {
        keys.iter().find_map(|k| self.get(k)).map(|s| s.to_string())
    }
    pub fn flag(&self, keys: &[&str]) -> bool {
        keys.iter().any(|k| {
            self.get(k)
                .map(|v| matches!(v.to_lowercase().as_str(), "1" | "true" | "yes"))
                .unwrap_or(false)
        })
    }
}

/// Validate that a host string is either a valid IP address or a safe RFC-1123 domain name
/// (never empty, never >253 bytes, never starts with `-`, no whitespace/control chars).
pub fn is_valid_host(host: &str) -> bool {
    if host.is_empty() || host.len() > 253 || host.starts_with('-') {
        return false;
    }
    if host.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return false;
    }
    if host.parse::<std::net::IpAddr>().is_ok() {
        return true;
    }
    let trimmed = host.strip_suffix('.').unwrap_or(host);
    if trimmed.is_empty() || trimmed.starts_with('.') || trimmed.contains("..") {
        return false;
    }
    for label in trimmed.split('.') {
        if label.is_empty() || label.len() > 63 {
            return false;
        }
        if label.starts_with('-') || label.ends_with('-') {
            return false;
        }
        if !label
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
        {
            return false;
        }
    }
    true
}

pub fn split_uri(input: &str) -> Result<RawUri, String> {
    let input = input.trim();
    let (scheme, rest) = input.split_once("://").ok_or("missing scheme")?;
    let (rest, fragment) = match rest.split_once('#') {
        Some((r, f)) => (r, percent_decode(f)),
        None => (rest, String::new()),
    };
    let (authority_path, query_str) = match rest.split_once('?') {
        Some((a, q)) => (a, q),
        None => (rest, ""),
    };
    let authority = authority_path.split('/').next().unwrap_or("");
    let (userinfo, hostport) = match authority.rfind('@') {
        Some(i) => (Some(percent_decode(&authority[..i])), &authority[i + 1..]),
        None => (None, authority),
    };
    let (host, port_spec) = if let Some(stripped) = hostport.strip_prefix('[') {
        let end = stripped.find(']').ok_or("unterminated IPv6 literal")?;
        let host = stripped[..end].to_string();
        let after = &stripped[end + 1..];
        (host, after.strip_prefix(':').map(|s| s.to_string()))
    } else {
        match hostport.rfind(':') {
            Some(i) => (hostport[..i].to_string(), Some(hostport[i + 1..].to_string())),
            None => (hostport.to_string(), None),
        }
    };
    if host.is_empty() {
        return Err("missing host".into());
    }
    let port = port_spec
        .as_ref()
        .and_then(|p| p.split(|c| c == ',' || c == '-').next())
        .and_then(|p| p.trim().parse::<u16>().ok());
    let query = query_str
        .split('&')
        .filter(|p| !p.is_empty())
        .map(|p| match p.split_once('=') {
            Some((k, v)) => (percent_decode(k), percent_decode(v)),
            None => (percent_decode(p), String::new()),
        })
        .collect();
    let decoded_host = percent_decode(&host);
    if !is_valid_host(&decoded_host) {
        return Err("invalid host".into());
    }
    Ok(RawUri {
        scheme: scheme.to_lowercase(),
        userinfo,
        host: decoded_host,
        port,
        port_spec,
        query,
        fragment,
    })
}

pub fn split_csv(s: &str) -> Vec<String> {
    s.split(',').map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect()
}

pub fn display_name(name: &str, host: &str, port: u16) -> String {
    let n = name.trim();
    if n.is_empty() {
        if host.contains(':') {
            format!("[{}]:{}", host, port)
        } else {
            format!("{}:{}", host, port)
        }
    } else {
        n.to_string()
    }
}

/// Shared `security` / TLS / Reality extraction for vless & trojan.
pub fn parse_tls(u: &RawUri, default_security: &str) -> TlsConfig {
    let security = u.get("security").map(|s| s.to_lowercase()).unwrap_or_else(|| default_security.to_string());
    let security = match security.as_str() {
        "tls" | "xtls" => "tls".to_string(),
        "reality" => "reality".to_string(),
        "" | "none" => "none".to_string(),
        other => other.to_string(),
    };
    TlsConfig {
        security,
        sni: u.first(&["sni", "peer", "servername"]),
        fingerprint: u.first(&["fp", "fingerprint"]),
        alpn: u.get("alpn").map(split_csv).unwrap_or_default(),
        insecure: u.flag(&["allowInsecure", "insecure", "allow_insecure"]),
        reality_public_key: u.first(&["pbk", "publickey", "public_key"]),
        reality_short_id: u.first(&["sid", "shortid", "short_id"]),
        reality_spider_x: u.first(&["spx", "spiderx"]),
    }
}

pub fn parse_transport(u: &RawUri) -> TransportConfig {
    let raw = u.get("type").or_else(|| u.get("network")).unwrap_or("tcp").to_lowercase();
    let network = match raw.as_str() {
        "" | "tcp" | "raw" => "tcp".to_string(),
        "splithttp" | "xhttp" => "xhttp".to_string(),
        "websocket" | "ws" => "ws".to_string(),
        "gun" | "grpc" => "grpc".to_string(),
        other => other.to_string(),
    };
    TransportConfig {
        network,
        path: u.first(&["path"]),
        host: u.first(&["host"]),
        service_name: u.first(&["serviceName", "service_name"]),
        authority: u.first(&["authority"]),
        mode: u.first(&["mode"]),
        extra: u.first(&["extra"]),
        early_data: u.get("ed").and_then(|v| v.parse().ok()),
        header_type: u.first(&["headerType"]),
    }
}

// ───────────────────────────── dispatch ─────────────────────────────

pub fn truncate_snippet(s: &str, max_chars: usize) -> String {
    let collapsed = s.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut chars = collapsed.chars();
    let taken: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{}…", taken)
    } else {
        taken
    }
}

fn looks_like_html(text: &str) -> bool {
    let trimmed = text.trim_start();
    if !trimmed.starts_with('<') {
        return false;
    }
    let lower_head: String = trimmed.chars().take(32).collect::<String>().to_lowercase();
    if lower_head.starts_with("<!doctype")
        || lower_head.starts_with("<html")
        || lower_head.starts_with("<head")
        || lower_head.starts_with("<body")
        || lower_head.starts_with("<title")
        || lower_head.starts_with("<script")
        || lower_head.starts_with("<meta")
        || lower_head.starts_with("<?xml")
    {
        return true;
    }
    trimmed.lines().next().map(|l| l.contains('>')).unwrap_or(false)
}

pub fn parse_uri(line: &str, subscription_id: Option<&str>) -> Result<ServerNode, String> {
    let line = line.trim();
    let scheme = line.split("://").next().unwrap_or("").to_lowercase();
    let mut node = match scheme.as_str() {
        "vless" => vless::parse(line)?,
        "hysteria2" | "hy2" => hysteria2::parse(line)?,
        "trojan" => trojan::parse(line)?,
        "wg" | "wireguard" | "amneziawg" | "awg" => wireguard::parse_link(line)?,
        "" => return Err("not a URI".into()),
        other => {
            return Err(format!(
                "unsupported scheme `{}://`",
                truncate_snippet(other, 24)
            ))
        }
    };
    node.subscription_id = subscription_id.map(|s| s.to_string());
    node.id = server_id(subscription_id, &node.raw_uri);
    node.added_at = now_ms();
    Ok(node)
}

// ───────────────────────────── payload ─────────────────────────────

#[derive(Debug, Default, Clone)]
pub struct ParsedPayload {
    pub servers: Vec<ServerNode>,
    /// lower-cased directive name → value (from `#key: value` lines)
    pub directives: BTreeMap<String, String>,
    pub routing_raw: Option<String>,
    pub errors: Vec<String>,
}

fn looks_like_ini(text: &str) -> bool {
    let l = text.to_lowercase();
    l.contains("[interface]") && l.contains("[peer]")
}

pub fn parse_text_payload(text: &str, subscription_id: Option<&str>) -> ParsedPayload {
    parse_text_payload_inner(text, subscription_id, 0)
}

fn parse_text_payload_inner(text: &str, subscription_id: Option<&str>, depth: u8) -> ParsedPayload {
    let text = text.trim_start_matches('\u{feff}').trim();
    let mut out = ParsedPayload::default();
    if text.is_empty() {
        return out;
    }
    // Check WireGuard / AmneziaWG INI BEFORE peeling `#` comments or checking `[` for JSON.
    if looks_like_ini(text) {
        match wireguard::parse_ini(text) {
            Ok(mut n) => {
                n.subscription_id = subscription_id.map(|s| s.to_string());
                n.id = server_id(subscription_id, &n.raw_uri);
                n.added_at = now_ms();
                out.servers.push(n);
            }
            Err(e) => out.errors.push(format!("WireGuard config: {}", e)),
        }
        return out;
    }

    // Peel leading `#key: value` / `//` directive lines so comments above JSON or Base64 still work.
    let mut rest = text;
    while !rest.is_empty() {
        let (line, tail) = match rest.split_once('\n') {
            Some((l, t)) => (l, t),
            None => (rest, ""),
        };
        let tline = line.trim();
        if tline.is_empty() {
            rest = tail;
            continue;
        }
        if let Some(directive) = tline.strip_prefix('#') {
            if let Some((k, v)) = directive.split_once(':') {
                out.directives.insert(k.trim().to_lowercase(), v.trim().to_string());
            }
            rest = tail;
            continue;
        }
        if tline.starts_with("//") {
            rest = tail;
            continue;
        }
        break;
    }
    let rest = rest.trim();
    if rest.is_empty() {
        return out;
    }

    if looks_like_html(rest) {
        out.errors.push("[sub:html] Server returned an HTML page instead of a subscription".into());
        return out;
    }

    let mut seen = std::collections::HashSet::new();

    // Detect JSON BEFORE Base64 / `://` URI splitting (Xray JSON configs often contain `https://` DoH URLs).
    if rest.starts_with('[') || rest.starts_with('{') {
        match serde_json::from_str::<serde_json::Value>(rest) {
            Ok(val) => {
                json_config::parse_json_value(&val, subscription_id, &mut out, &mut seen);
                if out.servers.is_empty() && out.routing_raw.is_none() && out.errors.is_empty() {
                    out.errors.push(
                        "[sub:no_servers] JSON payload contains no supported proxy outbounds".into(),
                    );
                }
                return out;
            }
            Err(json_err) => {
                if !rest.contains('\n') {
                    out.errors.push(format!(
                        "[sub:invalid_json] {}",
                        truncate_snippet(&json_err.to_string(), 80)
                    ));
                    return out;
                }
                // Multi-line input might be NDJSON or mixed JSON-lines + URIs — fall through and check.
                let mut line_out = ParsedPayload {
                    directives: out.directives.clone(),
                    ..ParsedPayload::default()
                };
                let mut line_seen = std::collections::HashSet::new();
                parse_mixed_lines(rest, subscription_id, &mut line_out, &mut line_seen);
                if !line_out.servers.is_empty() || line_out.routing_raw.is_some() {
                    return line_out;
                }
                out.errors.push(format!(
                    "[sub:invalid_json] {}",
                    truncate_snippet(&json_err.to_string(), 80)
                ));
                return out;
            }
        }
    }

    if !rest.contains("://") {
        // Probably Base64 (possibly multi-line), which may decode to URIs, JSON array, INI, or HTML.
        if depth == 0 {
            if let Some(decoded) = decode_base64_string(rest) {
                let mut inner = parse_text_payload_inner(&decoded, subscription_id, depth + 1);
                for (k, v) in out.directives {
                    inner.directives.entry(k).or_insert(v);
                }
                return inner;
            }
        }
        out.errors
            .push("[sub:no_servers] Payload is neither a URI list, JSON, nor valid Base64".into());
        return out;
    }

    parse_mixed_lines(rest, subscription_id, &mut out, &mut seen);
    out
}

fn parse_mixed_lines(
    text: &str,
    subscription_id: Option<&str>,
    out: &mut ParsedPayload,
    seen: &mut std::collections::HashSet<String>,
) {
    for raw_line in text.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        if let Some(rest) = line.strip_prefix('#') {
            if let Some((k, v)) = rest.split_once(':') {
                out.directives.insert(k.trim().to_lowercase(), v.trim().to_string());
            }
            continue;
        }
        if line.starts_with("//") {
            continue;
        }
        let lower = line.to_lowercase();
        if lower.starts_with("happ://routing") {
            out.routing_raw = Some(line.to_string());
            continue;
        }
        if line.starts_with('{') || line.starts_with('[') {
            match serde_json::from_str::<serde_json::Value>(line) {
                Ok(val) => json_config::parse_json_value(&val, subscription_id, out, seen),
                Err(e) => out.errors.push(format!(
                    "[sub:invalid_json] {}",
                    truncate_snippet(&e.to_string(), 80)
                )),
            }
            continue;
        }
        match parse_uri(line, subscription_id) {
            Ok(n) => {
                if seen.insert(n.id.clone()) {
                    out.servers.push(n);
                }
            }
            Err(e) => {
                out.errors
                    .push(format!("{}: {}", truncate_snippet(line, 36), e));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percent_keeps_plus() {
        assert_eq!(percent_decode("a+b%20c%2F"), "a+b c/");
        assert_eq!(percent_decode("100%"), "100%");
    }

    #[test]
    fn base64_variants() {
        let raw = "vless://x@h:1#n??>>";
        let std = base64::engine::general_purpose::STANDARD.encode(raw);
        let url = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(raw);
        assert_eq!(decode_base64_string(&std).unwrap(), raw);
        assert_eq!(decode_base64_string(&url).unwrap(), raw);
    }

    #[test]
    fn split_ipv6() {
        let u = split_uri("vless://id@[2001:db8::1]:443?type=ws#a+b%20c").unwrap();
        assert_eq!(u.host, "2001:db8::1");
        assert_eq!(u.port, Some(443));
        assert_eq!(u.fragment, "a+b c");
    }

    #[test]
    fn payload_base64_list() {
        let list = "#profile-title: Demo\nvless://11111111-1111-1111-1111-111111111111@example.com:443?security=reality&pbk=abc&sid=01&sni=example.com&fp=chrome&type=tcp&flow=xtls-rprx-vision#One\ntrojan://pw@example.org:443?sni=example.org#Two\nunknown://x\n";
        let b64 = base64::engine::general_purpose::STANDARD.encode(list);
        let p = parse_text_payload(&b64, Some("sub"));
        assert_eq!(p.servers.len(), 2);
        assert_eq!(p.errors.len(), 1);
        assert_eq!(p.directives.get("profile-title").unwrap(), "Demo");
    }

    #[test]
    fn validates_hosts_and_blocks_option_injection() {
        assert!(is_valid_host("example.com"));
        assert!(is_valid_host("sub_1.vpn-node.example.com."));
        assert!(is_valid_host("198.51.100.42"));
        assert!(is_valid_host("2001:db8::1"));

        for bad in [
            "",
            "-c",
            "--help",
            "-1.example.com",
            "bad-.example.com",
            "a..b.com",
            "host name",
            "host;id",
            "evil/path",
            "host\nline",
        ] {
            assert!(!is_valid_host(bad), "expected invalid host: {:?}", bad);
        }
        let too_long = format!("{}.com", "a".repeat(252));
        assert!(!is_valid_host(&too_long));
        assert!(split_uri("vless://u@--evil:443#x").is_err());
        assert!(split_uri("vless://u@-c%2010:443#x").is_err());
    }
}
