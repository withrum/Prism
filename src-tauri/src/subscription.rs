//! Real subscription fetching (HTTP) and response interpretation.

use crate::models::*;
use crate::parser::{self, ParsedPayload};
use crate::routing;
use std::collections::HashMap;
use std::time::Duration;

pub const DEFAULT_USER_AGENT: &str = "Prism/0.1.0";

#[derive(Debug, Clone)]
pub struct FetchOptions {
    pub user_agent: String,
    pub allow_insecure: bool,
}

impl Default for FetchOptions {
    fn default() -> Self {
        Self {
            user_agent: DEFAULT_USER_AGENT.to_string(),
            allow_insecure: false,
        }
    }
}

pub fn resolve_user_agent(tunnel: &TunnelSettings) -> String {
    match tunnel.user_agent_preset.as_str() {
        "chrome" => "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36".into(),
        "happ" => "Happ/1.0".into(),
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
    let announce_url = pick("announce-url");
    let userinfo = pick("subscription-userinfo").map(|u| parse_userinfo(&u));
    let update_interval_hours = pick("profile-update-interval")
        .and_then(|v| v.trim().parse::<f64>().ok())
        .map(|h| h.max(0.0) as u32);
    let web_page_url = pick("profile-web-page-url");
    let support_url = pick("support-url");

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
    let primary = fetch_once(&parsed, subscription_id, ua, opts.allow_insecure).await;
    // Some providers (e.g. WPN) only serve the Xray-JSON variant — which carries the
    // "✨ Умный выбор" balancer entries — to Happ-like clients, and a plain URI list otherwise.
    // With the stock Prism UA, probe once with the Happ UA and keep it when it yields more nodes.
    if ua == DEFAULT_USER_AGENT {
        if let Ok(alt) = fetch_once(&parsed, subscription_id, HAPP_USER_AGENT, opts.allow_insecure).await {
            let better = match &primary {
                Ok(p) => alt.payload.servers.len() > p.payload.servers.len(),
                Err(_) => true,
            };
            if better {
                return Ok(alt);
            }
        }
    }
    primary
}

pub const HAPP_USER_AGENT: &str = "Happ/1.0";

async fn fetch_once(
    parsed: &url::Url,
    subscription_id: &str,
    ua: &str,
    allow_insecure: bool,
) -> Result<FetchedSubscription, String> {
    let mut builder = reqwest::Client::builder()
        .user_agent(ua)
        .danger_accept_invalid_certs(allow_insecure)
        .timeout(Duration::from_secs(20))
        .redirect(reqwest::redirect::Policy::limited(8));
    if matches!(parsed.host_str(), Some("127.0.0.1" | "localhost" | "::1" | "[::1]")) {
        builder = builder.no_proxy();
    }
    let client = builder.build().map_err(|e| e.to_string())?;
    let resp = client.get(parsed.clone()).send().await.map_err(|e| format!("Request failed: {}", e))?;
    let status = resp.status();
    if !status.is_success() {
        return Err(format!("HTTP {}", status));
    }
    let mut headers = HashMap::new();
    for (k, v) in resp.headers() {
        if let Ok(v) = v.to_str() {
            headers.insert(k.as_str().to_lowercase(), v.to_string());
        }
    }
    let body = resp.text().await.map_err(|e| format!("Reading body failed: {}", e))?;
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
}
