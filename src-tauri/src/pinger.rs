//! Real latency probing: TCP connect, ICMP ping, and proxy HTTP GET/HEAD tests.
//! Always reports the actual `ping_method` executed so the UI never misleads the user.

use crate::models::*;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::net::{lookup_host, TcpStream};
use tokio::sync::Semaphore;

pub const PING_TIMEOUT: Duration = Duration::from_millis(3500);

pub async fn probe(host: &str, port: u16, protocol: ProtocolKind) -> Result<u32, String> {
    let addrs: Vec<_> = tokio::time::timeout(PING_TIMEOUT, lookup_host((host, port)))
        .await
        .map_err(|_| "DNS timeout".to_string())?
        .map_err(|e| format!("DNS: {}", e))?
        .collect();
    let addr = addrs
        .iter()
        .find(|a| a.is_ipv4())
        .or_else(|| addrs.first())
        .ok_or_else(|| "DNS: no address".to_string())?;
    let start = Instant::now();
    let res = tokio::time::timeout(PING_TIMEOUT, TcpStream::connect(addr)).await;
    let ms = (start.elapsed().as_micros() as f64 / 1000.0).round().max(1.0) as u32;
    match res {
        Ok(Ok(_)) => Ok(ms),
        Ok(Err(e)) if e.kind() == std::io::ErrorKind::ConnectionRefused => {
            if protocol.is_tcp() { Err("Connection refused".into()) } else { Ok(ms) }
        }
        Ok(Err(e)) => Err(e.to_string()),
        Err(_) => {
            if protocol.is_tcp() {
                Err("Timeout".into())
            } else {
                Err("Timeout (UDP endpoint may drop TCP probes)".into())
            }
        }
    }
}

pub async fn probe_icmp(host: &str) -> Result<u32, String> {
    let host = host.to_string();
    tokio::task::spawn_blocking(move || {
        #[cfg(target_os = "windows")]
        let out = std::process::Command::new("ping")
            .args(["-n", "1", "-w", "3000", &host])
            .output()
            .map_err(|e| format!("ICMP failed: {}", e))?;
        #[cfg(not(target_os = "windows"))]
        let out = std::process::Command::new("ping")
            .args(["-c", "1", "-W", "3", &host])
            .output()
            .map_err(|e| format!("ICMP failed: {}", e))?;

        let text = String::from_utf8_lossy(&out.stdout);
        parse_icmp_ms(&text).ok_or_else(|| {
            if out.status.success() { "ICMP ok (no RTT parsed)".into() } else { "ICMP timeout".into() }
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

fn parse_icmp_ms(output: &str) -> Option<u32> {
    for marker in ["time=", "time<"] {
        if let Some(pos) = output.find(marker) {
            let rest = &output[pos + marker.len()..];
            let num: String = rest
                .chars()
                .take_while(|c| c.is_ascii_digit() || *c == '.')
                .collect();
            if let Ok(v) = num.parse::<f64>() {
                return Some(v.round().max(1.0) as u32);
            }
        }
    }
    None
}

pub async fn probe_via_proxy(
    test_url: &str,
    socks_port: u16,
    method: PingType,
    mode: ProxyPingMode,
) -> Result<u32, String> {
    let proxy = reqwest::Proxy::all(format!("socks5h://127.0.0.1:{}", socks_port))
        .map_err(|e| e.to_string())?;
    let client = reqwest::Client::builder()
        .proxy(proxy)
        .timeout(Duration::from_secs(5))
        .build()
        .map_err(|e| e.to_string())?;

    let send_once = || async {
        let start = Instant::now();
        let req = match method {
            PingType::ProxyHead => client.head(test_url),
            _ => client.get(test_url),
        };
        let resp = req.send().await.map_err(|e| format!("Proxy test failed: {}", e))?;
        if resp.status().as_u16() >= 500 {
            return Err(format!("HTTP {}", resp.status()));
        }
        Ok((start.elapsed().as_micros() as f64 / 1000.0).round().max(1.0) as u32)
    };

    if matches!(mode, ProxyPingMode::Double) {
        let _ = send_once().await?;
    }
    send_once().await
}

pub async fn ping_server(host: &str, port: u16, protocol: ProtocolKind) -> PingResult {
    match probe(host, port, protocol).await {
        Ok(ms) => PingResult {
            id: String::new(),
            ping_ms: Some(ms),
            ping_error: None,
            ping_method: Some("tcp".into()),
        },
        Err(e) => PingResult {
            id: String::new(),
            ping_ms: None,
            ping_error: Some(e),
            ping_method: Some("tcp".into()),
        },
    }
}

pub async fn ping_server_with_settings(
    host: &str,
    port: u16,
    protocol: ProtocolKind,
    ping_settings: &PingSettings,
    active_proxy_port: Option<u16>,
) -> PingResult {
    let (res, method) = match ping_settings.ping_type {
        PingType::Icmp => (probe_icmp(host).await, "icmp"),
        PingType::ProxyGet => {
            if let Some(p) = active_proxy_port {
                (
                    probe_via_proxy(&ping_settings.test_url, p, PingType::ProxyGet, ping_settings.proxy_mode).await,
                    "proxy_get",
                )
            } else {
                // Honest fallback: report `"tcp"` method instead of pretending it was an HTTP GET through the tunnel.
                (probe(host, port, protocol).await, "tcp")
            }
        }
        PingType::ProxyHead => {
            if let Some(p) = active_proxy_port {
                (
                    probe_via_proxy(&ping_settings.test_url, p, PingType::ProxyHead, ping_settings.proxy_mode).await,
                    "proxy_head",
                )
            } else {
                (probe(host, port, protocol).await, "tcp")
            }
        }
        PingType::Tcp => {
            if matches!(ping_settings.proxy_mode, ProxyPingMode::Double) {
                let _ = probe(host, port, protocol).await;
            }
            (probe(host, port, protocol).await, "tcp")
        }
    };
    match res {
        Ok(ms) => PingResult {
            id: String::new(),
            ping_ms: Some(ms),
            ping_error: None,
            ping_method: Some(method.into()),
        },
        Err(e) => PingResult {
            id: String::new(),
            ping_ms: None,
            ping_error: Some(e),
            ping_method: Some(method.into()),
        },
    }
}

pub type PingCallback = Arc<dyn Fn(PingResult) + Send + Sync>;

pub async fn ping_batch_with_settings(
    targets: Vec<(String, String, u16, ProtocolKind)>,
    ping_settings: PingSettings,
    active_server_id: Option<String>,
    active_proxy_port: Option<u16>,
    on_result: PingCallback,
) {
    let limit = ping_settings.max_concurrent.clamp(1, 64);
    let sem = Arc::new(Semaphore::new(limit));
    let mut handles = Vec::new();
    for (id, host, port, proto) in targets {
        let sem = sem.clone();
        let cb = on_result.clone();
        let ps = ping_settings.clone();
        let proxy_port = if active_server_id.as_deref() == Some(id.as_str()) {
            active_proxy_port
        } else {
            None
        };
        handles.push(tokio::spawn(async move {
            let _permit = sem.acquire().await;
            let mut r = ping_server_with_settings(&host, port, proto, &ps, proxy_port).await;
            r.id = id;
            cb(r);
        }));
    }
    for h in handles {
        let _ = h.await;
    }
}

pub fn select_smart_server(servers: &[ServerNode]) -> Option<&ServerNode> {
    servers
        .iter()
        .filter(|s| s.ping_ms.is_some())
        .min_by_key(|s| s.ping_ms.unwrap())
        .or_else(|| servers.first())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    #[tokio::test]
    async fn measures_real_listener() {
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = l.local_addr().unwrap().port();
        tokio::spawn(async move {
            loop {
                let _ = l.accept().await;
            }
        });
        let ms = probe("127.0.0.1", port, ProtocolKind::Vless).await.unwrap();
        assert!(ms >= 1 && ms < 1000);
    }

    #[tokio::test]
    async fn proxy_get_without_active_tunnel_reports_honest_tcp_method() {
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = l.local_addr().unwrap().port();
        tokio::spawn(async move {
            loop {
                let _ = l.accept().await;
            }
        });
        let mut ps = PingSettings::default();
        ps.ping_type = PingType::ProxyGet;
        let res = ping_server_with_settings("127.0.0.1", port, ProtocolKind::Vless, &ps, None).await;
        assert!(res.ping_ms.is_some());
        assert_eq!(res.ping_method.as_deref(), Some("tcp"));
    }

    #[tokio::test]
    async fn closed_port_semantics() {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        drop(l);
        assert!(probe("127.0.0.1", port, ProtocolKind::Trojan).await.is_err());
        assert!(probe("127.0.0.1", port, ProtocolKind::Hysteria2).await.is_ok());
    }

    #[tokio::test]
    async fn batch_streams_results() {
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = l.local_addr().unwrap().port();
        tokio::spawn(async move {
            loop {
                let _ = l.accept().await;
            }
        });
        let out = Arc::new(Mutex::new(Vec::new()));
        let o2 = out.clone();
        let targets = (0..20)
            .map(|i| (format!("s{}", i), "127.0.0.1".to_string(), port, ProtocolKind::Vless))
            .collect();
        ping_batch_with_settings(
            targets,
            PingSettings::default(),
            None,
            None,
            Arc::new(move |r| o2.lock().unwrap().push(r)),
        )
        .await;
        let v = out.lock().unwrap();
        assert_eq!(v.len(), 20);
        assert!(v.iter().all(|r| r.ping_ms.is_some()));
    }

    #[test]
    fn parses_icmp_rtt() {
        assert_eq!(parse_icmp_ms("64 bytes from 1.1.1.1: icmp_seq=1 ttl=57 time=14.3 ms"), Some(14));
        assert_eq!(parse_icmp_ms("Reply from 1.1.1.1: bytes=32 time<1ms TTL=57"), Some(1));
        assert_eq!(parse_icmp_ms("Request timed out."), None);
    }

    #[test]
    fn smart_select_picks_lowest() {
        let mk = |id: &str, p: Option<u32>| ServerNode {
            id: id.into(),
            subscription_id: None,
            name: id.into(),
            protocol: ProtocolKind::Trojan,
            address: "h".into(),
            port: 1,
            raw_uri: String::new(),
            raw_json: None,
            config: ProtocolConfig::Trojan(TrojanConfig::default()),
            ping_ms: p,
            ping_error: None,
            ping_method: None,
            last_pinged_at: None,
            added_at: 0,
        };
        let v = vec![mk("a", Some(90)), mk("b", Some(30)), mk("c", None)];
        assert_eq!(select_smart_server(&v).unwrap().id, "b");
        let v2 = vec![mk("x", None), mk("y", None)];
        assert_eq!(select_smart_server(&v2).unwrap().id, "x");
    }
}
