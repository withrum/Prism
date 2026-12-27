//! Real subscription fetching (HTTP) and response interpretation.

use crate::models::*;
use crate::parser::{self, ParsedPayload};
use crate::routing;
use futures::StreamExt;
use std::collections::HashMap;
use std::time::Duration;

pub const MAX_SUBSCRIPTION_BYTES: usize = 16 * 1024 * 1024;
const MAX_ERROR_BODY_BYTES: usize = 64 * 1024;

/// DNS resolver wrapper for `reqwest` that blocks SSRF via DNS rebinding by rejecting
/// any hostname resolving to a loopback, private, CGNAT, link-local, or reserved IP.
#[derive(Debug, Clone, Default)]
pub struct SafeDnsResolver;

impl reqwest::dns::Resolve for SafeDnsResolver {
    fn resolve(&self, name: reqwest::dns::Name) -> reqwest::dns::Resolving {
        let host = name.as_str().to_string();
        Box::pin(async move {
            let addrs: Vec<std::net::SocketAddr> = tokio::net::lookup_host((host.as_str(), 0))
                .await
                .map_err(|e| -> Box<dyn std::error::Error + Send + Sync> { Box::new(e) })?
                .collect();
            if addrs.is_empty() {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::NotFound,
                    format!("DNS lookup returned no addresses for `{}`", host),
                )
                .into());
            }
            for sa in &addrs {
                if crate::config_gen::is_private_or_loopback_addr(sa.ip()) {
                    return Err(std::io::Error::new(
                        std::io::ErrorKind::PermissionDenied,
                        format!(
                            "Blocked SSRF: `{}` resolved to private or loopback IP {}",
                            host,
                            sa.ip()
                        ),
                    )
                    .into());
                }
            }
            let iter: reqwest::dns::Addrs = Box::new(addrs.into_iter());
            Ok(iter)
        })
    }
}

pub fn is_local_or_private_url(u: &url::Url) -> bool {
    let Some(host_raw) = u.host_str() else {
        return true;
    };
    let host = host_raw.trim().trim_matches(['[', ']']);
    if host.is_empty() {
        return true;
    }
    let low = host.to_ascii_lowercase();
    low == "localhost"
        || low.ends_with(".localhost")
        || crate::config_gen::is_private_or_loopback_ip(host)
}

pub fn validate_redirect_target(
    initial_url: &url::Url,
    previous_urls: &[url::Url],
    next_url: &url::Url,
) -> Result<(), String> {
    if previous_urls.len() >= 8 {
        return Err("Too many redirects (max 8)".into());
    }
    let next_scheme = next_url.scheme().to_ascii_lowercase();
    if !matches!(next_scheme.as_str(), "http" | "https") {
        return Err(format!("Blocked redirect to disallowed scheme `{}`", next_scheme));
    }
    let ever_https = initial_url.scheme().eq_ignore_ascii_case("https")
        || previous_urls
            .iter()
            .any(|u| u.scheme().eq_ignore_ascii_case("https"));
    if ever_https && next_scheme == "http" {
        return Err("Blocked insecure HTTPS -> HTTP redirect downgrade".into());
    }
    if !is_local_or_private_url(initial_url) && is_local_or_private_url(next_url) {
        return Err("Blocked redirect to private or loopback address".into());
    }
    Ok(())
}

pub async fn read_bounded_bytes(
    resp: reqwest::Response,
    max_bytes: usize,
    label: &str,
) -> Result<Vec<u8>, String> {
    let content_len = resp.content_length();
    if let Some(len) = content_len {
        if len > max_bytes as u64 {
            return Err(format!(
                "{} exceeds maximum allowed size ({} > {} bytes)",
                label, len, max_bytes
            ));
        }
    }
    let mut stream = resp.bytes_stream();
    let cap = content_len.unwrap_or(0).min(max_bytes as u64) as usize;
    let mut buf = Vec::with_capacity(cap);
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|e| format!("Reading {} failed: {}", label, e))?;
        if buf.len().saturating_add(chunk.len()) > max_bytes {
            return Err(format!(
                "{} exceeded maximum allowed size ({} bytes)",
                label, max_bytes
            ));
        }
        buf.extend_from_slice(&chunk);
    }
    Ok(buf)
}

// Default User-Agent sent on subscription requests.
// Panels checking a specific client UA can be overridden via Settings -> Tunnel -> User-Agent Preset.
pub const DEFAULT_USER_AGENT: &str = concat!("Prism/", env!("CARGO_PKG_VERSION"));

#[derive(Debug, Clone)]
pub struct FetchOptions {
    pub user_agent: String,
    pub allow_insecure: bool,
    pub device_headers: Option<crate::hwid::DeviceHeaders>,
}

impl Default for FetchOptions {
    fn default() -> Self {
        Self {
            user_agent: DEFAULT_USER_AGENT.to_string(),
            allow_insecure: false,
            device_headers: None,
        }
    }
}

pub fn resolve_user_agent(tunnel: &TunnelSettings) -> String {
    match tunnel.user_agent_preset.trim().to_ascii_lowercase().as_str() {
        "happ" => HAPP_USER_AGENT.into(),
        "incy" => "INCY/1.0".into(),
        "custom" => {
            let c = tunnel.custom_user_agent.trim();
            if c.is_empty() { DEFAULT_USER_AGENT.into() } else { c.to_string() }
        }
        _ => DEFAULT_USER_AGENT.into(),
    }
}

#[derive(Debug, Clone)]
pub struct FetchedSubscription {
    pub payload: ParsedPayload,
    pub title: Option<String>,
    pub announce: Option<String>,
    pub announce_url: Option<String>,
    pub userinfo: Option<SubscriptionUserInfo>,
    pub update_interval_hours: Option<u32>,
    pub web_page_url: Option<String>,
    pub support_url: Option<String>,
    pub routing: Option<RoutingProfile>,
    pub routing_error: Option<String>,
}

pub fn parse_userinfo(s: &str) -> SubscriptionUserInfo {
    let mut info = SubscriptionUserInfo::default();
    for part in s.split(';') {
        if let Some((k, v)) = part.split_once('=') {
            let v = v.trim();
            match k.trim().to_lowercase().as_str() {
                "upload" => info.upload = v.parse().ok(),
                "download" => info.download = v.parse().ok(),
                "total" => info.total = v.parse().ok(),
                "expire" => info.expire = v.parse::<f64>().ok().map(|f| f as i64),
                _ => {}
            }
        }
    }
    info
}

fn decode_header_text(raw: &str) -> String {
    let t = raw.trim();
    if let Some(b) = t.strip_prefix("base64:") {
        if let Some(s) = parser::decode_base64_string(b.trim()) {
            return s.trim().to_string();
        }
    }
    parser::percent_decode(t)
}

pub fn sanitize_external_http_url(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let u = url::Url::parse(trimmed).ok()?;
    match u.scheme().to_ascii_lowercase().as_str() {
        "http" | "https" if u.host_str().is_some() => Some(u.to_string()),
        _ => None,
    }
}

pub fn process_response(
    headers: &HashMap<String, String>,
    body: &str,
    subscription_id: &str,
) -> Result<FetchedSubscription, String> {
    let payload = parser::parse_text_payload(body, Some(subscription_id));
    let pick = |name: &str| -> Option<String> {
        headers
            .get(name)
            .cloned()
            .or_else(|| payload.directives.get(name).cloned())
            .filter(|v| !v.trim().is_empty())
    };
    let title = pick("profile-title").map(|t| decode_header_text(&t)).filter(|t| !t.is_empty());
    let announce = pick("announce").map(|t| decode_header_text(&t)).filter(|t| !t.is_empty());
    let announce_url = pick("announce-url").and_then(|u| sanitize_external_http_url(&u));
    let userinfo = pick("subscription-userinfo").map(|u| parse_userinfo(&u));
    let update_interval_hours = pick("profile-update-interval")
        .and_then(|v| v.trim().parse::<f64>().ok())
        .map(|h| h.max(0.0) as u32);
    let web_page_url = pick("profile-web-page-url").and_then(|u| sanitize_external_http_url(&u));
    let support_url = pick("support-url").and_then(|u| sanitize_external_http_url(&u));

    let routing_raw = pick("routing").or_else(|| payload.routing_raw.clone());
    let (routing, routing_error) = match routing_raw {
        Some(raw) => match routing::parse_routing_value(&raw) {
            Ok(mut p) => {
                p.id = format!("sub-{}", subscription_id);
                p.source = RoutingSource::Subscription { subscription_id: subscription_id.to_string() };
                (Some(p), None)
            }
            Err(e) => (None, Some(e)),
        },
        None => (None, None),
    };

    if payload.servers.is_empty() {
        return Err(match payload.errors.first() {
            Some(first) if first.starts_with("[sub:") => first.clone(),
            Some(first) => format!("[sub:no_servers] {}", parser::truncate_snippet(first, 120)),
            None => "[sub:empty] Subscription response contains no server entries".into(),
        });
    }
    Ok(FetchedSubscription {
        payload,
        title,
        announce,
        announce_url,
        userinfo,
        update_interval_hours,
        web_page_url,
        support_url,
        routing,
        routing_error,
    })
}

pub async fn fetch_subscription_with_options(
    url: &str,
    subscription_id: &str,
    opts: &FetchOptions,
) -> Result<FetchedSubscription, String> {
    let parsed = url::Url::parse(url).map_err(|e| format!("Invalid URL: {}", e))?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err("Subscription URL must be http(s)".into());
    }
    let ua = if opts.user_agent.trim().is_empty() {
        DEFAULT_USER_AGENT
    } else {
        opts.user_agent.trim()
    };
    let primary = fetch_once(&parsed, subscription_id, ua, opts).await;
    // Only fall back to the Happ UA when using the stock Prism UA and the primary fetch failed.
    if ua == DEFAULT_USER_AGENT && primary.is_err() {
        if let Ok(alt) = fetch_once(&parsed, subscription_id, HAPP_USER_AGENT, opts).await {
            return Ok(alt);
        }
    }
    primary
}

pub const HAPP_USER_AGENT: &str = "Happ/1.0";

fn strip_html_tags(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut in_tag = false;
    for ch in input.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => {
                in_tag = false;
                out.push(' ');
            }
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out
}

fn redact_urls_and_tokens(input: &str) -> String {
    let mut tokens: Vec<String> = Vec::new();
    let mut iter = input.split_whitespace().peekable();
    while let Some(word) = iter.next() {
        let lower = word.to_ascii_lowercase();
        if lower.starts_with("http://") || lower.starts_with("https://") {
            tokens.push("[url]".into());
            continue;
        }
        if lower == "bearer" {
            tokens.push("Bearer".into());
            if iter.peek().is_some() {
                let _ = iter.next();
                tokens.push("[redacted]".into());
            }
            continue;
        }
        if let Some((k, _)) = word.split_once('=') {
            let kl = k.to_ascii_lowercase();
            if matches!(
                kl.as_str(),
                "token" | "access_token" | "auth" | "key" | "api_key" | "apikey" | "secret" | "password" | "pwd" | "sig" | "signature"
            ) {
                tokens.push(format!("{}=[redacted]", k));
                continue;
            }
        }
        // Redact long opaque token-like strings (hex/base64/uuid-like without natural punctuation).
        let stripped = word.trim_matches(|c: char| matches!(c, ',' | ';' | '.' | ':' | '"' | '\'' | '(' | ')' | '[' | ']' | '{' | '}'));
        if stripped.len() >= 28
            && stripped
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '=' | '+' | '/'))
            && stripped.chars().any(|c| c.is_ascii_digit())
        {
            tokens.push("[redacted]".into());
            continue;
        }
        tokens.push(word.to_string());
    }
    tokens.join(" ")
}

/// Extract a concise, URL/token-sanitized snippet from an error response body.
pub fn sanitize_error_snippet(raw: &str, max_len: usize) -> String {
    let trimmed = raw.trim().trim_start_matches('\u{feff}');
    if trimmed.is_empty() {
        return String::new();
    }

    let extracted = if let Ok(serde_json::Value::Object(map)) =
        serde_json::from_str::<serde_json::Value>(trimmed)
    {
        ["message", "error", "detail", "msg", "reason"]
            .iter()
            .find_map(|k| {
                let v = map.get(*k)?;
                if let Some(s) = v.as_str() {
                    Some(s.to_string())
                } else {
                    v.as_object()
                        .and_then(|obj| obj.get("message").and_then(|m| m.as_str()))
                        .map(|s| s.to_string())
                }
            })
            .unwrap_or_default()
    } else {
        let lower = trimmed.to_ascii_lowercase();
        if lower.starts_with("<!doctype") || lower.starts_with("<html") || lower.contains("<body") {
            strip_html_tags(trimmed)
        } else {
            trimmed.to_string()
        }
    };

    let cleaned: String = extracted
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let redacted = redact_urls_and_tokens(&cleaned);
    parser::truncate_snippet(&redacted, max_len)
}

pub fn format_http_error(status: reqwest::StatusCode, body: &str) -> String {
    let snippet = sanitize_error_snippet(body, 160);
    if snippet.is_empty() {
        format!("[sub:http] HTTP {}", status)
    } else {
        format!("[sub:http] HTTP {}: {}", status, snippet)
    }
}

async fn fetch_once(
    parsed: &url::Url,
    subscription_id: &str,
    ua: &str,
    opts: &FetchOptions,
) -> Result<FetchedSubscription, String> {
    let initial = parsed.clone();
    let policy = reqwest::redirect::Policy::custom(move |attempt| {
        match validate_redirect_target(&initial, attempt.previous(), attempt.url()) {
            Ok(()) => attempt.follow(),
            Err(msg) => attempt.error(msg),
        }
    });
    let mut builder = reqwest::Client::builder()
        .user_agent(ua)
        .danger_accept_invalid_certs(opts.allow_insecure)
        .timeout(Duration::from_secs(20))
        .redirect(policy);
    if !is_local_or_private_url(parsed) {
        builder = builder.dns_resolver(std::sync::Arc::new(SafeDnsResolver));
    }
    if matches!(parsed.host_str(), Some("127.0.0.1" | "localhost" | "::1" | "[::1]")) {
        builder = builder.no_proxy();
    }
    let client = builder.build().map_err(|e| e.to_string())?;
    let extra_headers = crate::hwid::build_http_header_map(opts.device_headers.as_ref());
    let resp = client
        .get(parsed.clone())
        .headers(extra_headers)
        .send()
        .await
        .map_err(|e| format!("Request failed: {}", e))?;
    let status = resp.status();
    if !status.is_success() {
        let err_bytes = read_bounded_bytes(resp, MAX_ERROR_BODY_BYTES, "error response")
            .await
            .unwrap_or_default();
        let err_body = String::from_utf8_lossy(&err_bytes);
        return Err(format_http_error(status, &err_body));
    }
    let mut headers = HashMap::new();
    for (k, v) in resp.headers() {
        if let Ok(v) = v.to_str() {
            headers.insert(k.as_str().to_lowercase(), v.to_string());
        }
    }
    let body_bytes = read_bounded_bytes(resp, MAX_SUBSCRIPTION_BYTES, "subscription body").await?;
    let body = String::from_utf8_lossy(&body_bytes);
    process_response(&headers, &body, subscription_id)
}

pub async fn fetch_subscription(url: &str, subscription_id: &str) -> Result<FetchedSubscription, String> {
    fetch_subscription_with_options(url, subscription_id, &FetchOptions::default()).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::Engine;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    fn sample_list() -> String {
        [
            "vless://11111111-1111-1111-1111-111111111111@a.example.com:443?security=reality&pbk=PUB&sid=ab&sni=a.com&fp=chrome&type=tcp&flow=xtls-rprx-vision#VLESS-TCP",
            "vless://11111111-1111-1111-1111-111111111111@b.example.com:443?security=reality&pbk=PUB&sid=ab&sni=b.com&type=xhttp&path=%2Fx&mode=auto#VLESS-XHTTP",
            "vless://11111111-1111-1111-1111-111111111111@c.example.com:443?security=reality&pbk=PUB&sid=ab&sni=c.com&type=grpc&serviceName=g#VLESS-GRPC",
            "vless://11111111-1111-1111-1111-111111111111@d.example.com:443?security=tls&sni=d.com&type=ws&path=%2Fw#VLESS-WS",
            "hysteria2://pw@e.example.com:443?sni=e.com#HY2",
            "trojan://pw@f.example.com:443?sni=f.com#TROJAN",
            "wg://PRIV@g.example.com:51820?publickey=PUB&address=10.0.0.2/32#WG",
            "awg://PRIV@h.example.com:51820?publickey=PUB&address=10.0.0.2/32&jc=4&jmin=40&jmax=70&s1=1&s2=2&h1=1&h2=2&h3=3&h4=4#AWG",
        ]
        .join("\n")
    }

    #[tokio::test]
    async fn fetch_real_http_subscription() {
        let routing_json = r#"{"Name":"Embedded","GlobalProxy":"true","DirectSites":["domain:example.com"],"BlockSites":["geosite:category-ads-all"]}"#;
        let routing_link = format!("happ://routing/add/{}", base64::engine::general_purpose::STANDARD.encode(routing_json));
        let body = base64::engine::general_purpose::STANDARD.encode(sample_list());
        let title = format!("base64:{}", base64::engine::general_purpose::STANDARD.encode("Prism Test ✨"));
        let announce = format!("base64:{}", base64::engine::general_purpose::STANDARD.encode("Maintenance tonight"));

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = tokio::spawn(async move {
            let (mut s, _) = listener.accept().await.unwrap();
            let mut buf = [0u8; 2048];
            let n = s.read(&mut buf).await.unwrap();
            let req = String::from_utf8_lossy(&buf[..n]).to_lowercase();
            assert!(req.contains("user-agent: prism/"));
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nprofile-title: {}\r\nannounce: {}\r\nSubscription-Userinfo: upload=10; download=20; total=1000; expire=1893456000\r\nprofile-update-interval: 6\r\nrouting: {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                title, announce, routing_link, body.len(), body
            );
            s.write_all(resp.as_bytes()).await.unwrap();
        });
        let f = fetch_subscription(&format!("http://127.0.0.1:{}/sub", port), "sid1").await.unwrap();
        server.await.unwrap();
        assert_eq!(f.payload.servers.len(), 8, "errors: {:?}", f.payload.errors);
        assert_eq!(f.title.as_deref(), Some("Prism Test ✨"));
        assert_eq!(f.announce.as_deref(), Some("Maintenance tonight"));
        let ui = f.userinfo.unwrap();
        assert_eq!((ui.upload, ui.download, ui.total, ui.expire), (Some(10), Some(20), Some(1000), Some(1893456000)));
        assert_eq!(f.update_interval_hours, Some(6));
        let r = f.routing.expect("routing");
        assert_eq!(r.name, "Embedded");
        assert_eq!(r.direct_sites, vec!["domain:example.com"]);
    }

    #[test]
    fn body_directives_and_routing_line() {
        let routing_json = r#"{"Name":"Body","GlobalProxy":false}"#;
        let body = format!(
            "#profile-title: From Body\n#announce: Hello world\n#subscription-userinfo: upload=1; download=2; total=3; expire=4\n#profile-update-interval: 12\nhapp://routing/add/{}\n{}\n",
            base64::engine::general_purpose::STANDARD.encode(routing_json),
            sample_list()
        );
        let f = process_response(&HashMap::new(), &body, "s").unwrap();
        assert_eq!(f.title.as_deref(), Some("From Body"));
        assert_eq!(f.announce.as_deref(), Some("Hello world"));
        assert_eq!(f.update_interval_hours, Some(12));
        assert_eq!(f.userinfo.unwrap().total, Some(3));
        assert!(!f.routing.unwrap().global_proxy);
    }

    #[test]
    fn empty_is_error() {
        let err = process_response(&HashMap::new(), "# nothing\n", "s").unwrap_err();
        assert!(err.starts_with("[sub:empty]"), "unexpected error: {}", err);
    }

    fn sample_xray_json_array() -> String {
        r#"[{
            "remarks": "Test #1",
            "dns": {
                "tag": "dns_q",
                "servers": ["https://94.140.14.14/dns-query"]
            },
            "inbounds": [
                { "tag": "socks", "protocol": "socks", "listen": "127.0.0.1", "port": 1080 }
            ],
            "outbounds": [
                {
                    "protocol": "vless",
                    "tag": "proxy",
                    "settings": {
                        "vnext": [{
                            "address": "198.51.100.42",
                            "port": 443,
                            "users": [{
                                "id": "11111111-1111-1111-1111-111111111111",
                                "encryption": "none"
                            }]
                        }]
                    },
                    "streamSettings": {
                        "network": "xhttp",
                        "security": "reality",
                        "realitySettings": {
                            "serverName": "example.com",
                            "fingerprint": "chrome",
                            "publicKey": "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA",
                            "shortId": "ab12",
                            "spiderX": "/"
                        },
                        "xhttpSettings": {
                            "path": "/xhttp",
                            "host": "example.com",
                            "mode": "auto",
                            "extra": { "xPaddingBytes": "100-1000" }
                        }
                    }
                },
                { "protocol": "freedom", "tag": "direct" }
            ]
        }]"#.to_string()
    }

    #[test]
    fn xray_json_array_subscription_plain_and_base64() {
        let json_body = format!("\u{feff}\n{}", sample_xray_json_array());
        let b64_body = base64::engine::general_purpose::STANDARD.encode(sample_xray_json_array());

        for (label, body) in [("plain", json_body), ("base64", b64_body)] {
            let fetched = process_response(&HashMap::new(), &body, "sub-json")
                .unwrap_or_else(|e| panic!("{} failed: {}", label, e));
            assert_eq!(fetched.payload.servers.len(), 1, "{}", label);
            let srv = &fetched.payload.servers[0];
            assert_eq!(srv.name, "Test #1");
            assert_eq!(srv.protocol, ProtocolKind::Vless);
            assert_eq!(srv.address, "198.51.100.42");
            assert_eq!(srv.port, 443);
            assert_eq!(srv.protocol_tag(), "VLESS / XHTTP / REALITY / JSON");
            assert!(srv.raw_json.is_some());
            match &srv.config {
                ProtocolConfig::Vless(v) => {
                    assert_eq!(v.transport.network, "xhttp");
                    assert_eq!(v.tls.security, "reality");
                    assert_eq!(v.tls.sni.as_deref(), Some("example.com"));
                    assert_eq!(v.tls.fingerprint.as_deref(), Some("chrome"));
                    assert!(v.transport.extra.as_deref().unwrap_or("").contains("xPaddingBytes"));
                }
                _ => panic!("expected VLESS"),
            }
        }
    }

    #[test]
    fn html_response_returns_clean_error() {
        let html = "<!DOCTYPE html><html><body><a href=\"https://cloudflare.com\">Challenge</a></body></html>";
        let err = process_response(&HashMap::new(), html, "s").unwrap_err();
        assert!(err.starts_with("[sub:html]"), "unexpected error: {}", err);
        assert!(!err.contains("unsupported scheme"), "leaked scheme error: {}", err);
    }

    #[test]
    fn malformed_json_returns_concise_error() {
        let broken = format!("[{{\"dns\":{{\"servers\":[\"https://example.com/{}\"", "x".repeat(400));
        let err = process_response(&HashMap::new(), &broken, "s").unwrap_err();
        assert!(err.starts_with("[sub:invalid_json]"), "unexpected error: {}", err);
        assert!(err.len() < 160, "error too verbose ({}): {}", err.len(), err);
    }

    #[test]
    fn mixed_json_and_uri_lines_parse() {
        let single_json = r#"{"remarks":"JSON Node","outbounds":[{"protocol":"vless","tag":"proxy","settings":{"vnext":[{"address":"198.51.100.55","port":443,"users":[{"id":"22222222-2222-2222-2222-222222222222"}]}]},"streamSettings":{"network":"ws","security":"tls","tlsSettings":{"serverName":"ws.example.com"},"wsSettings":{"path":"/ws"}}}]}"#;
        let body = format!(
            "{}\nvless://11111111-1111-1111-1111-111111111111@a.example.com:443?security=reality&pbk=PUB&sid=ab&sni=a.com&type=tcp#URI-Node\n",
            single_json
        );
        let fetched = process_response(&HashMap::new(), &body, "mixed").unwrap();
        assert_eq!(fetched.payload.servers.len(), 2, "errors: {:?}", fetched.payload.errors);
        assert_eq!(fetched.payload.servers[0].name, "JSON Node");
        assert!(fetched.payload.servers[0].raw_json.is_some());
        assert_eq!(fetched.payload.servers[1].name, "URI-Node");
        assert!(fetched.payload.servers[1].raw_json.is_none());
    }

    #[test]
    fn xray_hysteria2_json_extracts_auth_from_hysteria_settings() {
        let body = r#"[{
            "remarks": "TR#5 Fast",
            "outbounds": [
                {
                    "protocol": "hysteria",
                    "tag": "proxy",
                    "settings": { "address": "node-tr-5.example.com", "port": 443, "version": 2 },
                    "streamSettings": {
                        "network": "hysteria",
                        "security": "tls",
                        "hysteriaSettings": { "auth": "aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee", "version": 2 },
                        "tlsSettings": { "alpn": ["h3"], "fingerprint": "firefox", "serverName": "node-tr-5.example.com" },
                        "finalmask": {
                            "quicParams": { "congestion": "bbr", "debug": false },
                            "udp": [{ "type": "salamander", "settings": { "password": "obfs-secret" } }]
                        }
                    }
                },
                { "protocol": "freedom", "tag": "direct" }
            ]
        }]"#;
        let fetched = process_response(&HashMap::new(), body, "sub-hy2").unwrap();
        assert_eq!(fetched.payload.servers.len(), 1, "errors: {:?}", fetched.payload.errors);
        let srv = &fetched.payload.servers[0];
        assert_eq!(srv.protocol, ProtocolKind::Hysteria2);
        assert_eq!(srv.address, "node-tr-5.example.com");
        assert_eq!(srv.port, 443);
        assert!(srv.raw_json.is_some());
        match &srv.config {
            ProtocolConfig::Hysteria2(h) => {
                assert_eq!(h.auth, "aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee");
                assert_eq!(h.sni.as_deref(), Some("node-tr-5.example.com"));
                assert_eq!(h.alpn, vec!["h3"]);
                assert_eq!(h.obfs.as_deref(), Some("salamander"));
                assert_eq!(h.obfs_password.as_deref(), Some("obfs-secret"));
            }
            _ => panic!("expected Hysteria2"),
        }
    }

    #[tokio::test]
    async fn fetch_sends_hwid_headers_when_enabled_and_omits_when_disabled() {
        let body = base64::engine::general_purpose::STANDARD.encode(sample_list());
        let expected_hwid = crate::hwid::hash_raw_hwid("test-machine-123");

        // 1. Toggle ON -> all 4 HWID headers present + UA + Subscription-Userinfo preserved.
        let body_on = body.clone();
        let hwid_on = expected_hwid.clone();
        let listener_on = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port_on = listener_on.local_addr().unwrap().port();
        let server_on = tokio::spawn(async move {
            let (mut s, _) = listener_on.accept().await.unwrap();
            let mut buf = [0u8; 4096];
            let n = s.read(&mut buf).await.unwrap();
            let req = String::from_utf8_lossy(&buf[..n]).to_lowercase();
            assert!(req.contains("user-agent: prism/"), "req: {}", req);
            assert!(req.contains(&format!("x-hwid: {}", hwid_on)), "req: {}", req);
            assert!(req.contains("x-device-os: linux"), "req: {}", req);
            assert!(req.contains("x-ver-os: arch linux (6.12)"), "req: {}", req);
            assert!(req.contains("x-device-model: work pc"), "req: {}", req);
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nSubscription-Userinfo: upload=1; download=2; total=100; expire=1900000000\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body_on.len(),
                body_on
            );
            s.write_all(resp.as_bytes()).await.unwrap();
        });

        let opts_on = FetchOptions {
            user_agent: DEFAULT_USER_AGENT.into(),
            allow_insecure: false,
            device_headers: Some(crate::hwid::DeviceHeaders {
                hwid: expected_hwid,
                device_os: "Linux".into(),
                ver_os: "Arch Linux (6.12)".into(),
                device_model: "Work PC".into(),
            }),
        };
        let fetched = fetch_subscription_with_options(
            &format!("http://127.0.0.1:{}/sub", port_on),
            "sub-on",
            &opts_on,
        )
        .await
        .unwrap();
        server_on.await.unwrap();
        assert_eq!(fetched.userinfo.unwrap().total, Some(100));

        // 2. Toggle OFF -> zero x-hwid / x-device-* headers sent.
        let listener_off = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port_off = listener_off.local_addr().unwrap().port();
        let server_off = tokio::spawn(async move {
            let (mut s, _) = listener_off.accept().await.unwrap();
            let mut buf = [0u8; 4096];
            let n = s.read(&mut buf).await.unwrap();
            let req = String::from_utf8_lossy(&buf[..n]).to_lowercase();
            assert!(req.contains("user-agent: prism/"), "req: {}", req);
            assert!(!req.contains("x-hwid:"), "unexpected x-hwid in: {}", req);
            assert!(!req.contains("x-device-os:"), "unexpected x-device-os in: {}", req);
            assert!(!req.contains("x-ver-os:"), "unexpected x-ver-os in: {}", req);
            assert!(!req.contains("x-device-model:"), "unexpected x-device-model in: {}", req);
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            s.write_all(resp.as_bytes()).await.unwrap();
        });

        let opts_off = FetchOptions {
            user_agent: DEFAULT_USER_AGENT.into(),
            allow_insecure: false,
            device_headers: None,
        };
        let _ = fetch_subscription_with_options(
            &format!("http://127.0.0.1:{}/sub", port_off),
            "sub-off",
            &opts_off,
        )
        .await
        .unwrap();
        server_off.await.unwrap();
    }

    #[test]
    fn non_2xx_error_surfaces_sanitized_body_snippet() {
        let json_body = r#"{"message":"Device limit exceeded (3/3) for https://secret.example/sub/abc123456789012345678901234567890"}"#;
        let err_403 = format_http_error(reqwest::StatusCode::FORBIDDEN, json_body);
        assert!(err_403.starts_with("[sub:http] HTTP 403"), "got: {}", err_403);
        assert!(err_403.contains("Device limit exceeded (3/3)"), "got: {}", err_403);
        assert!(!err_403.contains("secret.example"), "leaked URL: {}", err_403);
        assert!(!err_403.contains("abc123456789012345678901234567890"), "leaked token: {}", err_403);

        let plain_body = "HWID rejected token=supersecret123 Bearer abcdef0123456789abcdef0123456789";
        let err_400 = format_http_error(reqwest::StatusCode::BAD_REQUEST, plain_body);
        assert!(err_400.starts_with("[sub:http] HTTP 400"), "got: {}", err_400);
        assert!(err_400.contains("HWID rejected"), "got: {}", err_400);
        assert!(!err_400.contains("supersecret123"), "leaked token: {}", err_400);
        assert!(!err_400.contains("abcdef0123456789abcdef0123456789"), "leaked bearer: {}", err_400);
    }

    #[test]
    fn redirect_policy_blocks_https_downgrade_and_ssrf_targets() {
        let initial_https = url::Url::parse("https://provider.example/sub").unwrap();
        let http_down = url::Url::parse("http://provider.example/sub2").unwrap();
        assert!(validate_redirect_target(&initial_https, &[], &http_down).is_err());

        let prev_https = vec![url::Url::parse("https://cdn.provider.example/sub").unwrap()];
        assert!(validate_redirect_target(&initial_https, &prev_https, &http_down).is_err());

        for ssrf in [
            "https://127.0.0.1/secret",
            "https://10.0.0.1/secret",
            "https://100.64.0.1/secret",
            "https://169.254.169.254/latest/meta-data/",
            "https://192.168.1.1/admin",
            "https://198.18.0.1/secret",
            "https://0.0.0.0/secret",
            "https://[::1]/secret",
            "https://[::127.0.0.1]/secret",
            "https://[fec0::1]/secret",
            "https://localhost/secret",
            "https://[::ffff:127.0.0.1]/secret",
        ] {
            let next = url::Url::parse(ssrf).unwrap();
            assert!(
                validate_redirect_target(&initial_https, &[], &next).is_err(),
                "expected SSRF redirect blocked: {}",
                ssrf
            );
        }

        let public_https = url::Url::parse("https://cdn2.provider.example/sub").unwrap();
        assert!(validate_redirect_target(&initial_https, &[], &public_https).is_ok());

        // Local test server redirecting to itself remains allowed.
        let local_init = url::Url::parse("http://127.0.0.1:8080/a").unwrap();
        let local_next = url::Url::parse("http://127.0.0.1:8080/b").unwrap();
        assert!(validate_redirect_target(&local_init, &[], &local_next).is_ok());

        // Max 8 redirects enforced.
        let eight: Vec<url::Url> = (0..8)
            .map(|i| url::Url::parse(&format!("https://r{}.example/s", i)).unwrap())
            .collect();
        assert!(validate_redirect_target(&initial_https, &eight, &public_https).is_err());
    }

    #[tokio::test]
    async fn fetch_rejects_oversized_subscription_body() {
        let oversized_len = MAX_SUBSCRIPTION_BYTES + 1024;
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = tokio::spawn(async move {
            let (mut s, _) = listener.accept().await.unwrap();
            let mut buf = [0u8; 1024];
            let _ = s.read(&mut buf).await;
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                oversized_len
            );
            let _ = s.write_all(resp.as_bytes()).await;
        });
        let err = fetch_subscription(&format!("http://127.0.0.1:{}/sub", port), "big")
            .await
            .unwrap_err();
        let _ = server.await;
        assert!(err.contains("maximum allowed size"), "unexpected err: {}", err);
    }

    #[test]
    fn resolve_user_agent_supports_client_presets_and_falls_back_from_browsers() {
        let mut tun = TunnelSettings::default();
        for preset in [
            "default",
            "chrome",
            "safari_macos",
            "safari_ios",
            "firefox_windows",
            "chrome_android",
            "unknown",
        ] {
            tun.user_agent_preset = preset.into();
            assert_eq!(resolve_user_agent(&tun), DEFAULT_USER_AGENT, "preset: {}", preset);
        }

        tun.user_agent_preset = "happ".into();
        assert_eq!(resolve_user_agent(&tun), "Happ/1.0");

        tun.user_agent_preset = "incy".into();
        assert_eq!(resolve_user_agent(&tun), "INCY/1.0");

        tun.user_agent_preset = " HAPP ".into();
        assert_eq!(resolve_user_agent(&tun), "Happ/1.0");

        tun.user_agent_preset = "custom".into();
        tun.custom_user_agent = "  MyClient/2.0  ".into();
        assert_eq!(resolve_user_agent(&tun), "MyClient/2.0");

        tun.custom_user_agent = "   ".into();
        assert_eq!(resolve_user_agent(&tun), DEFAULT_USER_AGENT);
    }

    #[test]
    fn sanitizes_external_subscription_urls() {
        assert_eq!(
            sanitize_external_http_url("https://example.com/help").as_deref(),
            Some("https://example.com/help")
        );
        assert_eq!(
            sanitize_external_http_url("http://example.com/info").as_deref(),
            Some("http://example.com/info")
        );
        assert!(sanitize_external_http_url("javascript:alert(1)").is_none());
        assert!(sanitize_external_http_url("file:///etc/passwd").is_none());
        assert!(sanitize_external_http_url("data:text/html,<script>").is_none());
    }

    #[tokio::test]
    async fn fetch_makes_single_request_when_primary_succeeds() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::sync::Arc;
        let hits = Arc::new(AtomicUsize::new(0));
        let hits_srv = hits.clone();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = tokio::spawn(async move {
            loop {
                let Ok((mut s, _)) = listener.accept().await else { break };
                hits_srv.fetch_add(1, Ordering::SeqCst);
                let mut buf = [0u8; 1024];
                let _ = s.read(&mut buf).await;
                let body = "vless://11111111-1111-1111-1111-111111111111@198.51.100.1:443?security=tls&sni=example.com#Node\n";
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = s.write_all(resp.as_bytes()).await;
            }
        });
        let res = fetch_subscription(&format!("http://127.0.0.1:{}/sub", port), "single").await;
        server.abort();
        assert!(res.is_ok());
        assert_eq!(hits.load(Ordering::SeqCst), 1);
    }
}
