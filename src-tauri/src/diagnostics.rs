//! On-demand network diagnostics: external IPv4/IPv6 + geo, DNS leak check, and service availability.
//! Routes requests through the active VPN proxy (HTTP or SOCKS5 via local relay), TUN interface, or direct.

use crate::pinger::{self, ProxyPingTarget};
use futures::StreamExt;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashSet;
use std::net::IpAddr;
use std::sync::Arc;
use std::time::{Duration, Instant};

const MAX_IP_RESPONSE_BYTES: usize = 8 * 1024;
const MAX_GEO_RESPONSE_BYTES: usize = 64 * 1024;
const MAX_DNS_RESPONSE_BYTES: usize = 256 * 1024;
const MAX_BODY_HINT_BYTES: usize = 1024;

async fn read_bounded_bytes(resp: reqwest::Response, max_bytes: usize) -> Result<Vec<u8>, String> {
    let content_len = resp.content_length();
    if let Some(len) = content_len {
        if len > max_bytes as u64 {
            return Err("Response exceeds maximum allowed size".into());
        }
    }
    let mut stream = resp.bytes_stream();
    let mut buf = Vec::with_capacity(content_len.unwrap_or(0).min(max_bytes as u64) as usize);
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|e| e.to_string())?;
        if buf.len().saturating_add(chunk.len()) > max_bytes {
            return Err("Response exceeded maximum allowed size".into());
        }
        buf.extend_from_slice(&chunk);
    }
    Ok(buf)
}

fn truncate_utf8_lossy(bytes: &[u8], max_bytes: usize) -> String {
    let slice = &bytes[..bytes.len().min(max_bytes)];
    String::from_utf8_lossy(slice).into_owned()
}

async fn read_bounded_prefix_lossy(resp: reqwest::Response, max_bytes: usize) -> Option<String> {
    let mut stream = resp.bytes_stream();
    let mut buf = Vec::with_capacity(max_bytes);
    while buf.len() < max_bytes {
        let Some(Ok(chunk)) = stream.next().await else {
            break;
        };
        let remaining = max_bytes - buf.len();
        buf.extend_from_slice(&chunk[..chunk.len().min(remaining)]);
    }
    Some(truncate_utf8_lossy(&buf, max_bytes))
}

const BROWSER_UA: &str =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

const REQUEST_TIMEOUT: Duration = Duration::from_secs(5);
const DNS_PROBE_TIMEOUT: Duration = Duration::from_secs(3);

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct IpGeoInfo {
    pub ipv4: Option<String>,
    pub ipv6: Option<String>,
    pub country: Option<String>,
    pub country_code: Option<String>,
    pub city: Option<String>,
    pub isp: Option<String>,
    pub asn: Option<String>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DnsResolverEntry {
    pub ip: String,
    pub country: Option<String>,
    pub country_code: Option<String>,
    pub isp: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DnsLeakReport {
    /// "safe" | "warning" | "leak" | "direct" | "unavailable"
    pub status: String,
    pub resolvers: Vec<DnsResolverEntry>,
    pub summary: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServiceCheckItem {
    pub id: String,
    pub name: String,
    pub url: String,
    /// "available" | "restricted" | "blocked"
    pub status: String,
    pub latency_ms: Option<u32>,
    pub http_status: Option<u16>,
    pub detail: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NetworkDiagnosticsReport {
    pub checked_at: i64,
    /// "http_proxy" | "socks5_proxy" | "tun" | "direct"
    pub route_kind: String,
    pub route_detail: String,
    pub vpn_connected: bool,
    pub ip_geo: IpGeoInfo,
    pub dns_leak: DnsLeakReport,
    pub services: Vec<ServiceCheckItem>,
}

struct DiagnosticsTransport {
    client: reqwest::Client,
    route_kind: String,
    route_detail: String,
    _relay_handle: Option<pinger::RelayHandle>,
}

impl DiagnosticsTransport {
    async fn build(
        target: Option<ProxyPingTarget>,
        strict_ssrf_url: Option<url::Url>,
    ) -> Result<Self, String> {
        let mut _relay_handle: Option<pinger::RelayHandle> = None;
        let uses_local_proxy = matches!(
            target,
            Some(ProxyPingTarget::Http { .. } | ProxyPingTarget::Socks { .. })
        );
        let redirect_policy = if let Some(initial) = strict_ssrf_url {
            reqwest::redirect::Policy::custom(move |attempt| {
                if attempt.previous().len() >= 5 {
                    return attempt.error("Too many redirects");
                }
                if crate::subscription::is_local_or_private_url(attempt.url()) {
                    return attempt.error("Blocked redirect to private or loopback address");
                }
                match crate::subscription::validate_redirect_target(
                    &initial,
                    attempt.previous(),
                    attempt.url(),
                ) {
                    Ok(()) => attempt.follow(),
                    Err(msg) => attempt.error(msg),
                }
            })
        } else {
            reqwest::redirect::Policy::limited(5)
        };
        let mut builder = reqwest::Client::builder()
            .timeout(REQUEST_TIMEOUT)
            .user_agent(BROWSER_UA)
            .redirect(redirect_policy);
        if !uses_local_proxy {
            builder = builder.dns_resolver(Arc::new(crate::subscription::SafeDnsResolver));
        }

        let (route_kind, route_detail) = match target {
            Some(ProxyPingTarget::Http { port, auth }) => {
                let mut proxy = reqwest::Proxy::all(format!("http://127.0.0.1:{}", port))
                    .map_err(|e| e.to_string())?;
                if let Some((user, pass)) = auth {
                    proxy = proxy.basic_auth(&user, &pass);
                }
                builder = builder.proxy(proxy);
                ("http_proxy".to_string(), format!("127.0.0.1:{}", port))
            }
            Some(ProxyPingTarget::Socks { port, auth }) => {
                let (relay_port, relay_token, handle) =
                    pinger::spawn_http_to_socks5_relay(port, auth).await?;
                _relay_handle = Some(handle);
                let proxy = reqwest::Proxy::all(format!("http://127.0.0.1:{}", relay_port))
                    .map_err(|e| e.to_string())?
                    .basic_auth("prism", &relay_token);
                builder = builder.proxy(proxy);
                ("socks5_proxy".to_string(), format!("127.0.0.1:{}", port))
            }
            Some(ProxyPingTarget::DirectTun) => {
                builder = builder.no_proxy();
                ("tun".to_string(), "TUN".to_string())
            }
            None => {
                builder = builder.no_proxy();
                ("direct".to_string(), "Direct".to_string())
            }
        };

        let client = builder.build().map_err(|e| e.to_string())?;

        Ok(Self {
            client,
            route_kind,
            route_detail,
            _relay_handle,
        })
    }
}

struct BuiltInService {
    id: &'static str,
    name: &'static str,
    url: &'static str,
    allow_401: bool,
    allow_404: bool,
}

const BUILT_IN_SERVICES: &[BuiltInService] = &[
    BuiltInService {
        id: "youtube",
        name: "YouTube",
        url: "https://www.youtube.com/generate_204",
        allow_401: false,
        allow_404: false,
    },
    BuiltInService {
        id: "discord",
        name: "Discord",
        url: "https://discord.com/api/v10/gateway",
        allow_401: false,
        allow_404: false,
    },
    BuiltInService {
        id: "openai",
        name: "ChatGPT",
        url: "https://api.openai.com/v1/models",
        allow_401: true,
        allow_404: false,
    },
    BuiltInService {
        id: "telegram",
        name: "Telegram",
        url: "https://api.telegram.org/",
        allow_401: false,
        allow_404: true,
    },
    BuiltInService {
        id: "instagram",
        name: "Instagram",
        url: "https://www.instagram.com/robots.txt",
        allow_401: false,
        allow_404: false,
    },
    BuiltInService {
        id: "github",
        name: "GitHub",
        url: "https://api.github.com/zen",
        allow_401: false,
        allow_404: false,
    },
    BuiltInService {
        id: "spotify",
        name: "Spotify",
        url: "https://open.spotify.com/robots.txt",
        allow_401: false,
        allow_404: false,
    },
    BuiltInService {
        id: "netflix",
        name: "Netflix",
        url: "https://www.netflix.com/robots.txt",
        allow_401: false,
        allow_404: false,
    },
];

fn non_empty(v: Option<&str>) -> Option<String> {
    v.map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

async fn fetch_ip_only(
    client: &reqwest::Client,
    json_url: &str,
    plain_url: &str,
    want_v6: bool,
) -> Option<String> {
    if let Ok(resp) = client.get(json_url).send().await {
        if resp.status().is_success() {
            if let Ok(bytes) = read_bounded_bytes(resp, MAX_IP_RESPONSE_BYTES).await {
                if let Ok(val) = serde_json::from_slice::<Value>(&bytes) {
                    if let Some(ip_str) = val.get("ip").and_then(|v| v.as_str()).map(str::trim) {
                        if let Ok(parsed) = ip_str.parse::<IpAddr>() {
                            if parsed.is_ipv6() == want_v6 {
                                return Some(ip_str.to_string());
                            }
                        }
                    }
                }
            }
        }
    }

    if let Ok(resp) = client.get(plain_url).send().await {
        if resp.status().is_success() {
            if let Ok(bytes) = read_bounded_bytes(resp, MAX_IP_RESPONSE_BYTES).await {
                let text = String::from_utf8_lossy(&bytes);
                let ip_str = text.trim();
                if let Ok(parsed) = ip_str.parse::<IpAddr>() {
                    if parsed.is_ipv6() == want_v6 {
                        return Some(ip_str.to_string());
                    }
                }
            }
        }
    }

    None
}

async fn fetch_geo_details(client: &reqwest::Client) -> Result<(Option<String>, IpGeoInfo), String> {
    // Primary: ipwho.is
    if let Ok(resp) = client.get("https://ipwho.is/").send().await {
        if resp.status().is_success() {
            if let Ok(bytes) = read_bounded_bytes(resp, MAX_GEO_RESPONSE_BYTES).await {
                if let Ok(v) = serde_json::from_slice::<Value>(&bytes) {
                let success = v.get("success").and_then(|b| b.as_bool()).unwrap_or(true);
                if success {
                    let ip = non_empty(v.get("ip").and_then(|x| x.as_str()));
                    let conn = v.get("connection");
                    let asn = conn.and_then(|c| c.get("asn")).and_then(|a| {
                        a.as_u64()
                            .map(|n| format!("AS{}", n))
                            .or_else(|| non_empty(a.as_str()))
                    });
                    let isp = non_empty(conn.and_then(|c| c.get("isp")).and_then(|x| x.as_str()))
                        .or_else(|| {
                            non_empty(conn.and_then(|c| c.get("org")).and_then(|x| x.as_str()))
                        });
                    return Ok((
                        ip,
                        IpGeoInfo {
                            country: non_empty(v.get("country").and_then(|x| x.as_str())),
                            country_code: non_empty(v.get("country_code").and_then(|x| x.as_str())),
                            city: non_empty(v.get("city").and_then(|x| x.as_str())),
                            isp,
                            asn,
                            ..Default::default()
                        },
                    ));
                }
                }
            }
        }
    }

    // Fallback 1: ipinfo.io
    if let Ok(resp) = client.get("https://ipinfo.io/json").send().await {
        if resp.status().is_success() {
            if let Ok(bytes) = read_bounded_bytes(resp, MAX_GEO_RESPONSE_BYTES).await {
                if let Ok(v) = serde_json::from_slice::<Value>(&bytes) {
                let ip = non_empty(v.get("ip").and_then(|x| x.as_str()));
                let org_raw = non_empty(v.get("org").and_then(|x| x.as_str()));
                let (asn, isp) = match org_raw {
                    Some(org) if org.starts_with("AS") => match org.split_once(' ') {
                        Some((a, rest)) => (Some(a.to_string()), non_empty(Some(rest))),
                        None => (Some(org), None),
                    },
                    other => (None, other),
                };
                let country_code = non_empty(v.get("country").and_then(|x| x.as_str()));
                return Ok((
                    ip,
                    IpGeoInfo {
                        country: country_code.clone(),
                        country_code,
                        city: non_empty(v.get("city").and_then(|x| x.as_str())),
                        isp,
                        asn,
                        ..Default::default()
                    },
                ));
                }
            }
        }
    }

    // Fallback 2: ifconfig.co
    if let Ok(resp) = client.get("https://ifconfig.co/json").send().await {
        if resp.status().is_success() {
            if let Ok(bytes) = read_bounded_bytes(resp, MAX_GEO_RESPONSE_BYTES).await {
                if let Ok(v) = serde_json::from_slice::<Value>(&bytes) {
                let ip = non_empty(v.get("ip").and_then(|x| x.as_str()));
                let asn = non_empty(v.get("asn").and_then(|x| x.as_str()));
                let isp = non_empty(v.get("asn_org").and_then(|x| x.as_str()));
                    return Ok((
                        ip,
                        IpGeoInfo {
                            country: non_empty(v.get("country").and_then(|x| x.as_str())),
                            country_code: non_empty(v.get("country_iso").and_then(|x| x.as_str())),
                            city: non_empty(v.get("city").and_then(|x| x.as_str())),
                            isp,
                            asn,
                            ..Default::default()
                        },
                    ));
                }
            }
        }
    }

    Err("IP geolocation endpoints unreachable".into())
}

async fn fetch_ip_geo(client: &reqwest::Client) -> IpGeoInfo {
    let (v4, v6, geo_res) = tokio::join!(
        fetch_ip_only(
            client,
            "https://api4.ipify.org?format=json",
            "https://ipv4.icanhazip.com",
            false
        ),
        fetch_ip_only(
            client,
            "https://api6.ipify.org?format=json",
            "https://ipv6.icanhazip.com",
            true
        ),
        fetch_geo_details(client),
    );

    let mut info = IpGeoInfo {
        ipv4: v4,
        ipv6: v6,
        ..Default::default()
    };

    match geo_res {
        Ok((geo_ip, geo)) => {
            info.country = geo.country;
            info.country_code = geo.country_code;
            info.city = geo.city;
            info.isp = geo.isp;
            info.asn = geo.asn;
            if let Some(ip_str) = geo_ip {
                if let Ok(parsed) = ip_str.parse::<IpAddr>() {
                    if parsed.is_ipv4() && info.ipv4.is_none() {
                        info.ipv4 = Some(ip_str);
                    } else if parsed.is_ipv6() && info.ipv6.is_none() {
                        info.ipv6 = Some(ip_str);
                    }
                }
            }
        }
        Err(e) => {
            if info.ipv4.is_none() && info.ipv6.is_none() {
                info.error = Some(e);
            }
        }
    }

    info
}

fn generate_probe_id() -> String {
    let bytes = uuid::Uuid::new_v4();
    let num = u64::from_le_bytes(bytes.as_bytes()[..8].try_into().unwrap_or([0; 8]));
    let ten_digit = (num % 9_000_000_000) + 1_000_000_000;
    ten_digit.to_string()
}

async fn probe_dns_resolvers(client: &reqwest::Client) -> Result<Vec<DnsResolverEntry>, String> {
    let id = generate_probe_id();
    let probes = (1..=6).map(|i| {
        let url = format!("https://{}.{}.bash.ws", i, id);
        let c = client.clone();
        async move {
            let _ = tokio::time::timeout(DNS_PROBE_TIMEOUT, c.get(url).send()).await;
        }
    });
    let _ = futures::future::join_all(probes).await;

    tokio::time::sleep(Duration::from_millis(250)).await;

    let result_url = format!("https://bash.ws/dnsleak/test/{}?json", id);
    let resp = client
        .get(&result_url)
        .send()
        .await
        .map_err(|e| concise_network_error(&e))?;
    if !resp.status().is_success() {
        return Err(format!("HTTP {}", resp.status().as_u16()));
    }
    let bytes = read_bounded_bytes(resp, MAX_DNS_RESPONSE_BYTES)
        .await
        .map_err(|_| "Invalid DNS leak response".to_string())?;
    let items: Vec<Value> = serde_json::from_slice(&bytes)
        .map_err(|_| "Invalid DNS leak response".to_string())?;

    let mut seen = HashSet::new();
    let mut resolvers = Vec::new();
    for item in items {
        let kind = item.get("type").and_then(|v| v.as_str()).unwrap_or("");
        if kind != "dns" {
            continue;
        }
        let Some(ip) = non_empty(item.get("ip").and_then(|v| v.as_str())) else {
            continue;
        };
        if !seen.insert(ip.clone()) {
            continue;
        }
        let country = non_empty(item.get("country_name").and_then(|v| v.as_str()))
            .or_else(|| non_empty(item.get("country").and_then(|v| v.as_str())));
        let country_code = non_empty(item.get("country").and_then(|v| v.as_str()))
            .filter(|cc| cc.len() == 2)
            .map(|cc| cc.to_uppercase());
        let isp = non_empty(item.get("asn").and_then(|v| v.as_str()))
            .or_else(|| non_empty(item.get("org").and_then(|v| v.as_str())));
        resolvers.push(DnsResolverEntry {
            ip,
            country,
            country_code,
            isp,
        });
    }
    Ok(resolvers)
}

fn is_known_public_dns(isp: Option<&str>, exit_country_code: Option<&str>) -> bool {
    let Some(raw) = isp else {
        return false;
    };
    let low = raw.to_ascii_lowercase();
    const SAFE_PROVIDERS: &[&str] = &[
        "cloudflare",
        "google",
        "quad9",
        "nextdns",
        "adguard",
        "opendns",
        "cisco",
        "mullvad",
        "controld",
        "control d",
    ];
    if SAFE_PROVIDERS.iter().any(|p| low.contains(p)) {
        return true;
    }
    // Yandex DNS is only expected when exit country is RU
    if low.contains("yandex")
        && exit_country_code
            .map(|cc| cc.eq_ignore_ascii_case("ru"))
            .unwrap_or(false)
    {
        return true;
    }
    false
}

pub fn classify_dns_leak(
    vpn_connected: bool,
    exit_country_code: Option<&str>,
    exit_isp: Option<&str>,
    resolvers: &[DnsResolverEntry],
) -> (String, String) {
    if !vpn_connected {
        if resolvers.is_empty() {
            return (
                "unavailable".to_string(),
                "DNS leak probe endpoint unreachable or timed out".to_string(),
            );
        }
        return (
            "direct".to_string(),
            format!("Direct mode: {} resolver(s) detected", resolvers.len()),
        );
    }

    if resolvers.is_empty() {
        return (
            "unavailable".to_string(),
            "DNS leak probe endpoint unreachable or timed out".to_string(),
        );
    }

    let exit_cc = exit_country_code
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.to_ascii_uppercase());
    let exit_isp_low = exit_isp
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty());

    let mut has_mismatch = false;
    let mut all_safe = true;

    for r in resolvers {
        let is_public = is_known_public_dns(r.isp.as_deref(), exit_cc.as_deref());
        let cc_match = match (&exit_cc, &r.country_code) {
            (Some(ec), Some(rc)) => ec.eq_ignore_ascii_case(rc),
            _ => false,
        };
        let isp_match = match (&exit_isp_low, &r.isp) {
            (Some(ei), Some(ri)) => {
                let ril = ri.to_ascii_lowercase();
                ril.contains(ei.as_str()) || ei.contains(ril.as_str())
            }
            _ => false,
        };

        if is_public || cc_match || isp_match {
            continue;
        }

        if exit_cc.is_some() && r.country_code.is_some() {
            has_mismatch = true;
            all_safe = false;
        } else {
            all_safe = false;
        }
    }

    if has_mismatch {
        (
            "leak".to_string(),
            "DNS resolver country differs from VPN exit".to_string(),
        )
    } else if all_safe {
        (
            "safe".to_string(),
            "No DNS leaks detected".to_string(),
        )
    } else {
        (
            "warning".to_string(),
            "Could not fully verify resolver origin".to_string(),
        )
    }
}

pub fn normalize_custom_service_target(input: &str) -> Result<(String, String), String> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err("Enter a domain or URL".into());
    }
    let with_scheme = if trimmed.contains("://") {
        trimmed.to_string()
    } else {
        format!("https://{}", trimmed)
    };
    let parsed = url::Url::parse(&with_scheme).map_err(|_| "Invalid domain or URL".to_string())?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err("Only http:// and https:// URLs are supported".into());
    }
    let host = parsed
        .host_str()
        .filter(|h| !h.is_empty() && h.contains('.'))
        .ok_or_else(|| "Enter a valid domain name".to_string())?;
    if crate::subscription::is_local_or_private_url(&parsed) {
        return Err("Private or loopback addresses are not allowed for service checks".into());
    }
    Ok((host.to_string(), parsed.to_string()))
}

pub fn classify_service_http_status(
    code: u16,
    allow_401: bool,
    allow_404: bool,
    body_hint: Option<&str>,
) -> (&'static str, Option<String>) {
    if code == 403 || code == 451 {
        let low = body_hint.unwrap_or("").to_ascii_lowercase();
        let detail = if low.contains("unsupported_country")
            || low.contains("country_restricted")
            || low.contains("geo")
            || low.contains("region")
        {
            "Region / IP restricted".to_string()
        } else {
            format!("HTTP {}", code)
        };
        return ("restricted", Some(detail));
    }

    if (200..400).contains(&code) || (allow_401 && code == 401) || (allow_404 && code == 404) {
        return ("available", Some(format!("HTTP {}", code)));
    }

    if code == 429 || code >= 500 {
        return ("restricted", Some(format!("HTTP {}", code)));
    }

    ("restricted", Some(format!("HTTP {}", code)))
}

fn concise_network_error(err: &reqwest::Error) -> String {
    if err.is_timeout() {
        return "Timeout".to_string();
    }
    let msg = err.to_string().to_ascii_lowercase();
    if msg.contains("dns") || msg.contains("resolve") || msg.contains("lookup") {
        "DNS error".to_string()
    } else if msg.contains("reset") {
        "Connection reset".to_string()
    } else if msg.contains("refused") {
        "Connection refused".to_string()
    } else if msg.contains("tls") || msg.contains("ssl") || msg.contains("certificate") {
        "TLS error".to_string()
    } else if err.is_connect() {
        "Connect error".to_string()
    } else {
        "Unreachable".to_string()
    }
}

async fn probe_single_service(
    client: &reqwest::Client,
    id: String,
    name: String,
    url: String,
    allow_401: bool,
    allow_404: bool,
) -> ServiceCheckItem {
    let start = Instant::now();
    match client.get(&url).send().await {
        Ok(resp) => {
            let ms = (start.elapsed().as_micros() as f64 / 1000.0)
                .round()
                .max(1.0) as u32;
            let code = resp.status().as_u16();
            let body_hint = if code == 403 || code == 451 {
                read_bounded_prefix_lossy(resp, MAX_BODY_HINT_BYTES).await
            } else {
                None
            };
            let (status, detail) =
                classify_service_http_status(code, allow_401, allow_404, body_hint.as_deref());
            ServiceCheckItem {
                id,
                name,
                url,
                status: status.to_string(),
                latency_ms: Some(ms),
                http_status: Some(code),
                detail,
            }
        }
        Err(e) => ServiceCheckItem {
            id,
            name,
            url,
            status: "blocked".to_string(),
            latency_ms: None,
            http_status: None,
            detail: Some(concise_network_error(&e)),
        },
    }
}

async fn run_built_in_services(client: &reqwest::Client) -> Vec<ServiceCheckItem> {
    let futs = BUILT_IN_SERVICES.iter().map(|s| {
        probe_single_service(
            client,
            s.id.to_string(),
            s.name.to_string(),
            s.url.to_string(),
            s.allow_401,
            s.allow_404,
        )
    });
    futures::future::join_all(futs).await
}

pub async fn run_full_diagnostics(
    target: Option<ProxyPingTarget>,
    vpn_connected: bool,
) -> Result<NetworkDiagnosticsReport, String> {
    let transport = DiagnosticsTransport::build(target, None).await?;
    let (ip_geo, dns_res, services) = tokio::join!(
        fetch_ip_geo(&transport.client),
        probe_dns_resolvers(&transport.client),
        run_built_in_services(&transport.client),
    );

    let dns_leak = match dns_res {
        Ok(resolvers) => {
            let (status, summary) = classify_dns_leak(
                vpn_connected,
                ip_geo.country_code.as_deref(),
                ip_geo.isp.as_deref(),
                &resolvers,
            );
            DnsLeakReport {
                status,
                resolvers,
                summary,
            }
        }
        Err(e) => DnsLeakReport {
            status: "unavailable".to_string(),
            resolvers: vec![],
            summary: e,
        },
    };

    Ok(NetworkDiagnosticsReport {
        checked_at: chrono::Utc::now().timestamp_millis(),
        route_kind: transport.route_kind.clone(),
        route_detail: transport.route_detail.clone(),
        vpn_connected,
        ip_geo,
        dns_leak,
        services,
    })
}

pub async fn check_services(
    target: Option<ProxyPingTarget>,
    custom_target: Option<String>,
) -> Result<Vec<ServiceCheckItem>, String> {
    let custom = match custom_target.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(raw) => Some(normalize_custom_service_target(raw)?),
        None => None,
    };

    let strict_url = custom
        .as_ref()
        .and_then(|(_, u)| url::Url::parse(u).ok());
    let transport = DiagnosticsTransport::build(target, strict_url).await?;
    if let Some((host, url)) = custom {
        let item = probe_single_service(&transport.client, "custom".into(), host, url, false, false).await;
        Ok(vec![item])
    } else {
        Ok(run_built_in_services(&transport.client).await)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_custom_service_target_handles_domains_and_rejects_bad_inputs() {
        let (host, url) = normalize_custom_service_target("example.com").unwrap();
        assert_eq!(host, "example.com");
        assert_eq!(url, "https://example.com/");

        let (host2, url2) = normalize_custom_service_target("https://openai.com/api").unwrap();
        assert_eq!(host2, "openai.com");
        assert_eq!(url2, "https://openai.com/api");

        assert!(normalize_custom_service_target("   ").is_err());
        assert!(normalize_custom_service_target("file:///etc/passwd").is_err());
        assert!(normalize_custom_service_target("ftp://example.com").is_err());
        assert!(normalize_custom_service_target("localhost").is_err());
        for ssrf in [
            "http://127.0.0.1/admin",
            "http://169.254.169.254/latest/meta-data/",
            "http://100.64.0.1/",
            "http://192.168.1.1/",
            "http://[::ffff:127.0.0.1]/",
        ] {
            assert!(
                normalize_custom_service_target(ssrf).is_err(),
                "expected SSRF target rejected: {}",
                ssrf
            );
        }
    }

    #[test]
    fn truncate_utf8_lossy_never_panics_on_cyrillic_boundary() {
        let s = "я".repeat(600);
        let odd = format!("a{}", s);
        let out = truncate_utf8_lossy(odd.as_bytes(), MAX_BODY_HINT_BYTES);
        assert!(!out.is_empty());
        assert!(out.len() <= MAX_BODY_HINT_BYTES + 3);
    }

    #[test]
    fn classify_dns_leak_cases() {
        let empty: Vec<DnsResolverEntry> = vec![];
        assert_eq!(classify_dns_leak(true, Some("DE"), None, &empty).0, "unavailable");
        assert_eq!(classify_dns_leak(false, Some("RU"), None, &empty).0, "unavailable");

        let ru_isp = vec![DnsResolverEntry {
            ip: "1.2.3.4".into(),
            country: Some("Russia".into()),
            country_code: Some("RU".into()),
            isp: Some("Rostelecom".into()),
        }];
        assert_eq!(classify_dns_leak(false, Some("RU"), None, &ru_isp).0, "direct");
        assert_eq!(classify_dns_leak(true, Some("DE"), Some("Hetzner"), &ru_isp).0, "leak");

        let de_match = vec![DnsResolverEntry {
            ip: "5.6.7.8".into(),
            country: Some("Germany".into()),
            country_code: Some("DE".into()),
            isp: Some("Hetzner Online".into()),
        }];
        assert_eq!(classify_dns_leak(true, Some("DE"), Some("Hetzner"), &de_match).0, "safe");

        let cf_doh = vec![DnsResolverEntry {
            ip: "162.158.1.1".into(),
            country: Some("United States".into()),
            country_code: Some("US".into()),
            isp: Some("Cloudflare, Inc.".into()),
        }];
        assert_eq!(classify_dns_leak(true, Some("DE"), Some("Hetzner"), &cf_doh).0, "safe");

        let yandex_on_de = vec![DnsResolverEntry {
            ip: "77.88.8.8".into(),
            country: Some("Russia".into()),
            country_code: Some("RU".into()),
            isp: Some("Yandex LLC".into()),
        }];
        assert_eq!(classify_dns_leak(true, Some("DE"), Some("Hetzner"), &yandex_on_de).0, "leak");
    }

    #[test]
    fn classify_service_http_status_cases() {
        assert_eq!(classify_service_http_status(200, false, false, None).0, "available");
        assert_eq!(classify_service_http_status(204, false, false, None).0, "available");
        assert_eq!(classify_service_http_status(401, true, false, None).0, "available");
        assert_eq!(classify_service_http_status(401, false, false, None).0, "restricted");
        let (st, detail) =
            classify_service_http_status(403, true, false, Some("{\"code\":\"unsupported_country_region_territory\"}"));
        assert_eq!(st, "restricted");
        assert_eq!(detail.as_deref(), Some("Region / IP restricted"));
        assert_eq!(classify_service_http_status(451, false, false, None).0, "restricted");
    }
}
