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
    let trimmed = host.trim();
    if !crate::parser::is_valid_host(trimmed) {
        return Err("Invalid host for ICMP ping".into());
    }
    #[cfg(target_os = "windows")]
    {
        let addrs: Vec<_> = tokio::time::timeout(PING_TIMEOUT, lookup_host((trimmed, 0)))
            .await
            .map_err(|_| "DNS timeout".to_string())?
            .map_err(|e| format!("DNS: {}", e))?
            .collect();
        let target_ip = addrs
            .iter()
            .find(|a| a.is_ipv4())
            .or_else(|| addrs.first())
            .map(|a| a.ip())
            .ok_or_else(|| "DNS: no address".to_string())?;
        return tokio::task::spawn_blocking(move || probe_icmp_windows_native(target_ip, 3000))
            .await
            .map_err(|e| e.to_string())?;
    }
    #[cfg(not(target_os = "windows"))]
    {
        let host = trimmed.to_string();
        tokio::task::spawn_blocking(move || {
            let out = std::process::Command::new("ping")
                .args(["-c", "1", "-W", "3", "--", &host])
                .output()
                .map_err(|e| format!("ICMP failed: {}", e))?;

            let text = String::from_utf8_lossy(&out.stdout);
            parse_icmp_ms(&text).ok_or_else(|| {
                if out.status.success() {
                    "ICMP ok (no RTT parsed)".into()
                } else {
                    "ICMP timeout".into()
                }
            })
        })
        .await
        .map_err(|e| e.to_string())?
    }
}

#[cfg(target_os = "windows")]
fn probe_icmp_windows_native(target: std::net::IpAddr, timeout_ms: u32) -> Result<u32, String> {
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::Foundation::{HANDLE, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::NetworkManagement::IpHelper::{
        Icmp6CreateFile, Icmp6SendEcho2, IcmpCloseHandle, IcmpCreateFile, IcmpSendEcho,
        ICMPV6_ECHO_REPLY_LH, ICMP_ECHO_REPLY, IP_SUCCESS,
    };
    use windows_sys::Win32::Networking::WinSock::{AF_INET6, SOCKADDR_IN6};

    struct IcmpHandle(HANDLE);
    impl Drop for IcmpHandle {
        fn drop(&mut self) {
            if !self.0.is_null() && self.0 != INVALID_HANDLE_VALUE {
                unsafe {
                    let _ = IcmpCloseHandle(self.0);
                }
            }
        }
    }

    let payload = b"prism-icmp-ping!";
    match target {
        std::net::IpAddr::V4(v4) => {
            let raw_handle = unsafe { IcmpCreateFile() };
            if raw_handle.is_null() || raw_handle == INVALID_HANDLE_VALUE {
                return Err("IcmpCreateFile failed".into());
            }
            let handle = IcmpHandle(raw_handle);
            let dst_addr = u32::from_ne_bytes(v4.octets());
            let reply_len = std::mem::size_of::<ICMP_ECHO_REPLY>() + payload.len() + 64;
            let mut reply_buf = vec![0u8; reply_len];
            let count = unsafe {
                IcmpSendEcho(
                    handle.0,
                    dst_addr,
                    payload.as_ptr() as *const core::ffi::c_void,
                    payload.len() as u16,
                    null(),
                    reply_buf.as_mut_ptr() as *mut core::ffi::c_void,
                    reply_buf.len() as u32,
                    timeout_ms,
                )
            };
            if count == 0 {
                return Err("ICMP timeout".into());
            }
            let reply = unsafe { &*(reply_buf.as_ptr() as *const ICMP_ECHO_REPLY) };
            if reply.Status != IP_SUCCESS {
                return Err(format!("ICMP error status {}", reply.Status));
            }
            Ok(reply.RoundTripTime.max(1))
        }
        std::net::IpAddr::V6(v6) => {
            let raw_handle = unsafe { Icmp6CreateFile() };
            if raw_handle.is_null() || raw_handle == INVALID_HANDLE_VALUE {
                return Err("Icmp6CreateFile failed".into());
            }
            let handle = IcmpHandle(raw_handle);
            let mut src: SOCKADDR_IN6 = unsafe { std::mem::zeroed() };
            src.sin6_family = AF_INET6;
            let mut dst: SOCKADDR_IN6 = unsafe { std::mem::zeroed() };
            dst.sin6_family = AF_INET6;
            dst.sin6_addr.u.Byte = v6.octets();
            let reply_len = std::mem::size_of::<ICMPV6_ECHO_REPLY_LH>() + payload.len() + 64;
            let mut reply_buf = vec![0u8; reply_len];
            let count = unsafe {
                Icmp6SendEcho2(
                    handle.0,
                    null_mut(),
                    None,
                    null(),
                    &src,
                    &dst,
                    payload.as_ptr() as *const core::ffi::c_void,
                    payload.len() as u16,
                    null(),
                    reply_buf.as_mut_ptr() as *mut core::ffi::c_void,
                    reply_buf.len() as u32,
                    timeout_ms,
                )
            };
            if count == 0 {
                return Err("ICMP timeout".into());
            }
            let reply = unsafe { &*(reply_buf.as_ptr() as *const ICMPV6_ECHO_REPLY_LH) };
            if reply.Status != IP_SUCCESS {
                return Err(format!("ICMPv6 error status {}", reply.Status));
            }
            Ok(reply.RoundTripTime.max(1))
        }
    }
}

fn parse_icmp_ms(output: &str) -> Option<u32> {
    let lower = output.to_lowercase();
    for marker in ["time=", "time<", "время=", "время<", "temps=", "zeit="] {
        if let Some(pos) = lower.find(marker) {
            let rest = &lower[pos + marker.len()..];
            let num: String = rest
                .chars()
                .take_while(|c| c.is_ascii_digit() || *c == '.' || *c == ',')
                .map(|c| if c == ',' { '.' } else { c })
                .collect();
            if let Ok(v) = num.parse::<f64>() {
                return Some(v.round().max(1.0) as u32);
            }
        }
    }
    None
}

#[derive(Debug, Clone)]
pub enum ProxyPingTarget {
    Http {
        port: u16,
        auth: Option<(String, String)>,
    },
    Socks {
        port: u16,
        auth: Option<(String, String)>,
    },
    DirectTun,
}

async fn socks5_connect(
    socks_port: u16,
    auth: Option<&(String, String)>,
    target_host: &str,
    target_port: u16,
) -> Result<TcpStream, String> {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let mut stream = tokio::time::timeout(PING_TIMEOUT, TcpStream::connect(("127.0.0.1", socks_port)))
        .await
        .map_err(|_| "SOCKS5 connect timeout".to_string())?
        .map_err(|e| format!("SOCKS5 connect: {}", e))?;

    let greeting: &[u8] = if auth.is_some() {
        &[0x05, 0x02, 0x00, 0x02]
    } else {
        &[0x05, 0x01, 0x00]
    };
    stream.write_all(greeting).await.map_err(|e| format!("SOCKS5 greet: {}", e))?;
    let mut resp = [0u8; 2];
    stream.read_exact(&mut resp).await.map_err(|e| format!("SOCKS5 greet reply: {}", e))?;
    if resp[0] != 0x05 {
        return Err("SOCKS5 invalid version".into());
    }
    match resp[1] {
        0x00 => {}
        0x02 => {
            let (user, pass) = auth.ok_or_else(|| "SOCKS5 auth required".to_string())?;
            let ub = user.as_bytes();
            let pb = pass.as_bytes();
            if ub.len() > 255 || pb.len() > 255 {
                return Err("SOCKS5 credentials too long".into());
            }
            let mut buf = Vec::with_capacity(3 + ub.len() + pb.len());
            buf.push(0x01);
            buf.push(ub.len() as u8);
            buf.extend_from_slice(ub);
            buf.push(pb.len() as u8);
            buf.extend_from_slice(pb);
            stream.write_all(&buf).await.map_err(|e| format!("SOCKS5 auth write: {}", e))?;
            let mut aresp = [0u8; 2];
            stream.read_exact(&mut aresp).await.map_err(|e| format!("SOCKS5 auth reply: {}", e))?;
            if aresp[1] != 0x00 {
                return Err("SOCKS5 auth failed".into());
            }
        }
        _ => return Err("SOCKS5 auth method rejected".into()),
    }

    let mut req = Vec::with_capacity(6 + target_host.len());
    req.extend_from_slice(&[0x05, 0x01, 0x00]);
    if let Ok(ip) = target_host.parse::<std::net::IpAddr>() {
        match ip {
            std::net::IpAddr::V4(v4) => {
                req.push(0x01);
                req.extend_from_slice(&v4.octets());
            }
            std::net::IpAddr::V6(v6) => {
                req.push(0x04);
                req.extend_from_slice(&v6.octets());
            }
        }
    } else {
        let hb = target_host.as_bytes();
        if hb.is_empty() || hb.len() > 255 {
            return Err("SOCKS5 invalid target host".into());
        }
        req.push(0x03);
        req.push(hb.len() as u8);
        req.extend_from_slice(hb);
    }
    req.extend_from_slice(&target_port.to_be_bytes());
    stream.write_all(&req).await.map_err(|e| format!("SOCKS5 CONNECT write: {}", e))?;

    let mut hdr = [0u8; 4];
    stream.read_exact(&mut hdr).await.map_err(|e| format!("SOCKS5 CONNECT reply: {}", e))?;
    if hdr[0] != 0x05 || hdr[1] != 0x00 {
        return Err(format!("SOCKS5 CONNECT failed (code {})", hdr[1]));
    }
    match hdr[3] {
        0x01 => {
            let mut rest = [0u8; 6];
            stream.read_exact(&mut rest).await.map_err(|e| format!("SOCKS5 bind addr: {}", e))?;
        }
        0x04 => {
            let mut rest = [0u8; 18];
            stream.read_exact(&mut rest).await.map_err(|e| format!("SOCKS5 bind addr: {}", e))?;
        }
        0x03 => {
            let mut dlen = [0u8; 1];
            stream.read_exact(&mut dlen).await.map_err(|e| format!("SOCKS5 bind len: {}", e))?;
            let mut rest = vec![0u8; dlen[0] as usize + 2];
            stream.read_exact(&mut rest).await.map_err(|e| format!("SOCKS5 bind addr: {}", e))?;
        }
        _ => return Err("SOCKS5 invalid reply atyp".into()),
    }
    Ok(stream)
}

fn split_connect_host_port(target: &str) -> Option<(String, u16)> {
    let t = target.trim();
    if let Some(rest) = t.strip_prefix('[') {
        let (host, after) = rest.split_once(']')?;
        let port = after.strip_prefix(':')?.parse::<u16>().ok()?;
        Some((host.to_string(), port))
    } else {
        let (host, port_s) = t.rsplit_once(':')?;
        let port = port_s.parse::<u16>().ok()?;
        if host.is_empty() {
            return None;
        }
        Some((host.to_string(), port))
    }
}

pub(crate) struct RelayHandle(tokio::task::JoinHandle<()>);

impl Drop for RelayHandle {
    fn drop(&mut self) {
        self.0.abort();
    }
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

async fn handle_http_to_socks5_conn(
    mut client: TcpStream,
    socks_port: u16,
    auth: Option<(String, String)>,
    expected_proxy_auth: String,
) {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let mut buf = Vec::with_capacity(4096);
    let mut tmp = [0u8; 2048];
    let header_end = loop {
        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break pos + 4;
        }
        if buf.len() >= 16384 {
            return;
        }
        let Ok(n) = client.read(&mut tmp).await else {
            return;
        };
        if n == 0 {
            return;
        }
        buf.extend_from_slice(&tmp[..n]);
    };
    let head = String::from_utf8_lossy(&buf[..header_end]).into_owned();
    let leftover = &buf[header_end..];
    let mut lines = head.split("\r\n");
    let Some(req_line) = lines.next() else {
        return;
    };
    let header_lines: Vec<&str> = lines.collect();
    let authorized = header_lines.iter().any(|line| {
        if let Some((name, val)) = line.split_once(':') {
            name.trim().eq_ignore_ascii_case("proxy-authorization")
                && constant_time_eq(val.trim().as_bytes(), expected_proxy_auth.as_bytes())
        } else {
            false
        }
    });
    if !authorized {
        let _ = client
            .write_all(
                b"HTTP/1.1 407 Proxy Authentication Required\r\nProxy-Authenticate: Basic realm=\"prism\"\r\nConnection: close\r\n\r\n",
            )
            .await;
        return;
    }
    let mut parts = req_line.split_whitespace();
    let (Some(method), Some(target), Some(version)) = (parts.next(), parts.next(), parts.next()) else {
        return;
    };

    if method.eq_ignore_ascii_case("CONNECT") {
        let Some((host, port)) = split_connect_host_port(target) else {
            let _ = client.write_all(b"HTTP/1.1 400 Bad Request\r\n\r\n").await;
            return;
        };
        let Ok(mut upstream) = socks5_connect(socks_port, auth.as_ref(), &host, port).await else {
            let _ = client.write_all(b"HTTP/1.1 502 Bad Gateway\r\n\r\n").await;
            return;
        };
        if client
            .write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n")
            .await
            .is_err()
        {
            return;
        }
        if !leftover.is_empty() && upstream.write_all(leftover).await.is_err() {
            return;
        }
        let _ = tokio::io::copy_bidirectional(&mut client, &mut upstream).await;
    } else {
        let Ok(parsed) = url::Url::parse(target) else {
            let _ = client.write_all(b"HTTP/1.1 400 Bad Request\r\n\r\n").await;
            return;
        };
        let Some(host) = parsed.host_str().map(|h| h.to_string()) else {
            let _ = client.write_all(b"HTTP/1.1 400 Bad Request\r\n\r\n").await;
            return;
        };
        let port = parsed.port_or_known_default().unwrap_or(80);
        let Ok(mut upstream) = socks5_connect(socks_port, auth.as_ref(), &host, port).await else {
            let _ = client.write_all(b"HTTP/1.1 502 Bad Gateway\r\n\r\n").await;
            return;
        };
        let mut path = parsed.path().to_string();
        if path.is_empty() {
            path.push('/');
        }
        if let Some(q) = parsed.query() {
            path.push('?');
            path.push_str(q);
        }
        let mut out = format!("{} {} {}\r\n", method, path, version);
        for line in header_lines {
            if line.is_empty() {
                continue;
            }
            let lower = line.to_ascii_lowercase();
            if lower.starts_with("proxy-connection:") || lower.starts_with("proxy-authorization:") {
                continue;
            }
            out.push_str(line);
            out.push_str("\r\n");
        }
        out.push_str("\r\n");
        if upstream.write_all(out.as_bytes()).await.is_err() {
            return;
        }
        if !leftover.is_empty() && upstream.write_all(leftover).await.is_err() {
            return;
        }
        let _ = tokio::io::copy_bidirectional(&mut client, &mut upstream).await;
    }
}

pub(crate) async fn spawn_http_to_socks5_relay(
    socks_port: u16,
    auth: Option<(String, String)>,
) -> Result<(u16, String, RelayHandle), String> {
    use base64::Engine;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .map_err(|e| format!("SOCKS5 relay bind: {}", e))?;
    let relay_port = listener
        .local_addr()
        .map_err(|e| format!("SOCKS5 relay addr: {}", e))?
        .port();
    let relay_token = uuid::Uuid::new_v4().simple().to_string();
    let expected_proxy_auth = format!(
        "Basic {}",
        base64::engine::general_purpose::STANDARD.encode(format!("prism:{}", relay_token))
    );
    let handle = tokio::spawn(async move {
        let mut tasks = tokio::task::JoinSet::new();
        loop {
            let Ok((sock, _)) = listener.accept().await else {
                break;
            };
            while tasks.try_join_next().is_some() {}
            let auth_c = auth.clone();
            let expected_c = expected_proxy_auth.clone();
            tasks.spawn(async move {
                handle_http_to_socks5_conn(sock, socks_port, auth_c, expected_c).await;
            });
        }
    });
    Ok((relay_port, relay_token, RelayHandle(handle)))
}

pub async fn probe_via_proxy(
    test_url: &str,
    target: &ProxyPingTarget,
    method: PingType,
    mode: ProxyPingMode,
) -> Result<u32, String> {
    let mut _relay_handle: Option<RelayHandle> = None;
    let mut builder = reqwest::Client::builder().timeout(Duration::from_secs(5));
    builder = match target {
        ProxyPingTarget::Http { port, auth } => {
            let mut proxy = reqwest::Proxy::all(format!("http://127.0.0.1:{}", port))
                .map_err(|e| e.to_string())?;
            if let Some((user, pass)) = auth {
                proxy = proxy.basic_auth(user, pass);
            }
            builder.proxy(proxy)
        }
        ProxyPingTarget::Socks { port, auth } => {
            let (relay_port, relay_token, handle) =
                spawn_http_to_socks5_relay(*port, auth.clone()).await?;
            _relay_handle = Some(handle);
            let proxy = reqwest::Proxy::all(format!("http://127.0.0.1:{}", relay_port))
                .map_err(|e| e.to_string())?
                .basic_auth("prism", &relay_token);
            builder.proxy(proxy)
        }
        ProxyPingTarget::DirectTun => builder.no_proxy(),
    };
    let client = builder.build().map_err(|e| e.to_string())?;

    let result = async {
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
    .await;

    result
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
    active_proxy_target: Option<ProxyPingTarget>,
) -> PingResult {
    let (res, method) = match ping_settings.ping_type {
        PingType::Icmp => (probe_icmp(host).await, "icmp"),
        PingType::ProxyGet => {
            if let Some(target) = active_proxy_target.as_ref() {
                (
                    probe_via_proxy(&ping_settings.test_url, target, PingType::ProxyGet, ping_settings.proxy_mode).await,
                    "proxy_get",
                )
            } else {
                // Honest fallback: report `"tcp"` method instead of pretending it was an HTTP GET through the tunnel.
                (probe(host, port, protocol).await, "tcp")
            }
        }
        PingType::ProxyHead => {
            if let Some(target) = active_proxy_target.as_ref() {
                (
                    probe_via_proxy(&ping_settings.test_url, target, PingType::ProxyHead, ping_settings.proxy_mode).await,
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
    active_proxy_target: Option<ProxyPingTarget>,
    on_result: PingCallback,
) {
    let limit = ping_settings.max_concurrent.clamp(1, 64);
    let sem = Arc::new(Semaphore::new(limit));
    let mut handles = Vec::new();
    for (id, host, port, proto) in targets {
        let sem = sem.clone();
        let cb = on_result.clone();
        let ps = ping_settings.clone();
        let proxy_target = if active_server_id.as_deref() == Some(id.as_str()) {
            active_proxy_target.clone()
        } else {
            None
        };
        handles.push(tokio::spawn(async move {
            let _permit = sem.acquire().await;
            let mut r = ping_server_with_settings(&host, port, proto, &ps, proxy_target).await;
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
    async fn direct_tun_proxy_get_and_head_report_real_method() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        for (ping_type, expected_method, expected_verb) in [
            (PingType::ProxyGet, "proxy_get", "GET "),
            (PingType::ProxyHead, "proxy_head", "HEAD "),
        ] {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let port = listener.local_addr().unwrap().port();
            let server = tokio::spawn(async move {
                let (mut s, _) = listener.accept().await.unwrap();
                let mut buf = [0u8; 1024];
                let n = s.read(&mut buf).await.unwrap();
                let req = String::from_utf8_lossy(&buf[..n]);
                assert!(req.starts_with(expected_verb), "expected {}, got {}", expected_verb, req);
                let resp = "HTTP/1.1 204 No Content\r\nConnection: close\r\n\r\n";
                s.write_all(resp.as_bytes()).await.unwrap();
            });
            let mut ps = PingSettings::default();
            ps.ping_type = ping_type;
            ps.test_url = format!("http://127.0.0.1:{}/generate_204", port);
            let res = ping_server_with_settings(
                "127.0.0.1",
                port,
                ProtocolKind::Vless,
                &ps,
                Some(ProxyPingTarget::DirectTun),
            )
            .await;
            server.await.unwrap();
            assert!(res.ping_ms.is_some(), "error: {:?}", res.ping_error);
            assert_eq!(res.ping_method.as_deref(), Some(expected_method));
        }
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

    #[tokio::test]
    async fn http_proxy_ping_get_and_head_work() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        for (ping_type, expected_method, expected_verb, use_auth) in [
            (PingType::ProxyGet, "proxy_get", "GET ", false),
            (PingType::ProxyHead, "proxy_head", "HEAD ", true),
        ] {
            let proxy_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let proxy_port = proxy_listener.local_addr().unwrap().port();
            let srv = tokio::spawn(async move {
                let (mut s, _) = proxy_listener.accept().await.unwrap();
                let mut buf = [0u8; 2048];
                let n = s.read(&mut buf).await.unwrap();
                let req = String::from_utf8_lossy(&buf[..n]);
                assert!(req.starts_with(expected_verb), "expected {}, got {}", expected_verb, req);
                if use_auth {
                    assert!(
                        req.to_ascii_lowercase().contains("proxy-authorization: basic "),
                        "missing Proxy-Authorization header: {}",
                        req
                    );
                }
                s.write_all(b"HTTP/1.1 204 No Content\r\nConnection: close\r\n\r\n")
                    .await
                    .unwrap();
            });
            let mut ps = PingSettings::default();
            ps.ping_type = ping_type;
            ps.test_url = "http://example.invalid/generate_204".into();
            let auth = if use_auth {
                Some(("prism".to_string(), "secret".to_string()))
            } else {
                None
            };
            let res = ping_server_with_settings(
                "198.51.100.1",
                443,
                ProtocolKind::Vless,
                &ps,
                Some(ProxyPingTarget::Http {
                    port: proxy_port,
                    auth,
                }),
            )
            .await;
            srv.await.unwrap();
            assert!(res.ping_ms.is_some(), "error: {:?}", res.ping_error);
            assert_eq!(res.ping_method.as_deref(), Some(expected_method));
        }
    }

    #[tokio::test]
    async fn socks5_proxy_ping_get_and_head_with_auth_work() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        for (ping_type, expected_method, expected_verb, use_auth) in [
            (PingType::ProxyGet, "proxy_get", "GET ", false),
            (PingType::ProxyHead, "proxy_head", "HEAD ", true),
        ] {
            let socks_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let socks_port = socks_listener.local_addr().unwrap().port();
            let srv = tokio::spawn(async move {
                let (mut s, _) = socks_listener.accept().await.unwrap();
                let mut hdr = [0u8; 2];
                s.read_exact(&mut hdr).await.unwrap();
                assert_eq!(hdr[0], 0x05);
                let mut methods = vec![0u8; hdr[1] as usize];
                s.read_exact(&mut methods).await.unwrap();
                if use_auth {
                    assert!(methods.contains(&0x02));
                    s.write_all(&[0x05, 0x02]).await.unwrap();
                    let mut aver = [0u8; 2];
                    s.read_exact(&mut aver).await.unwrap();
                    assert_eq!(aver[0], 0x01);
                    let mut user = vec![0u8; aver[1] as usize];
                    s.read_exact(&mut user).await.unwrap();
                    let mut plen = [0u8; 1];
                    s.read_exact(&mut plen).await.unwrap();
                    let mut pass = vec![0u8; plen[0] as usize];
                    s.read_exact(&mut pass).await.unwrap();
                    assert_eq!(user, b"prism");
                    assert_eq!(pass, b"secret");
                    s.write_all(&[0x01, 0x00]).await.unwrap();
                } else {
                    s.write_all(&[0x05, 0x00]).await.unwrap();
                }
                let mut req = [0u8; 4];
                s.read_exact(&mut req).await.unwrap();
                assert_eq!(&req[..2], &[0x05, 0x01]);
                match req[3] {
                    0x01 => {
                        let mut addr = [0u8; 6];
                        s.read_exact(&mut addr).await.unwrap();
                    }
                    0x03 => {
                        let mut dlen = [0u8; 1];
                        s.read_exact(&mut dlen).await.unwrap();
                        let mut addr = vec![0u8; dlen[0] as usize + 2];
                        s.read_exact(&mut addr).await.unwrap();
                    }
                    other => panic!("unexpected atyp {}", other),
                }
                s.write_all(&[0x05, 0x00, 0x00, 0x01, 127, 0, 0, 1, 0, 80])
                    .await
                    .unwrap();
                let mut buf = [0u8; 2048];
                let n = s.read(&mut buf).await.unwrap();
                let http_req = String::from_utf8_lossy(&buf[..n]);
                assert!(
                    http_req.starts_with(expected_verb),
                    "expected {}, got {}",
                    expected_verb,
                    http_req
                );
                s.write_all(b"HTTP/1.1 204 No Content\r\nConnection: close\r\n\r\n")
                    .await
                    .unwrap();
            });
            let mut ps = PingSettings::default();
            ps.ping_type = ping_type;
            ps.test_url = "http://example.invalid/generate_204".into();
            let auth = if use_auth {
                Some(("prism".to_string(), "secret".to_string()))
            } else {
                None
            };
            let res = ping_server_with_settings(
                "198.51.100.1",
                443,
                ProtocolKind::Vless,
                &ps,
                Some(ProxyPingTarget::Socks {
                    port: socks_port,
                    auth,
                }),
            )
            .await;
            srv.await.unwrap();
            assert!(res.ping_ms.is_some(), "error: {:?}", res.ping_error);
            assert_eq!(res.ping_method.as_deref(), Some(expected_method));
        }
    }

    #[tokio::test]
    async fn icmp_rejects_option_injection_hosts() {
        assert!(probe_icmp("-c 100 127.0.0.1").await.is_err());
        assert!(probe_icmp("--help").await.is_err());
        assert!(probe_icmp("-I eth0").await.is_err());
        assert!(probe_icmp("").await.is_err());
    }

    #[tokio::test]
    async fn relay_rejects_missing_or_wrong_proxy_auth_with_407() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let (relay_port, _token, _handle) = spawn_http_to_socks5_relay(1, None).await.unwrap();
        for hdr in ["", "Proxy-Authorization: Basic d3Jvbmc6d3Jvbmc=\r\n"] {
            let mut stream = TcpStream::connect(("127.0.0.1", relay_port)).await.unwrap();
            let req = format!("CONNECT example.com:443 HTTP/1.1\r\nHost: example.com:443\r\n{}\r\n", hdr);
            stream.write_all(req.as_bytes()).await.unwrap();
            let mut buf = [0u8; 256];
            let n = stream.read(&mut buf).await.unwrap();
            let resp = String::from_utf8_lossy(&buf[..n]);
            assert!(resp.starts_with("HTTP/1.1 407 "), "expected 407, got: {}", resp);
        }
    }

    #[test]
    fn parses_localized_icmp_rtt() {
        assert_eq!(parse_icmp_ms("64 bytes from 1.1.1.1: time=14.2 ms"), Some(14));
        assert_eq!(parse_icmp_ms("Ответ от 1.1.1.1: время=23мс TTL=57"), Some(23));
        assert_eq!(parse_icmp_ms("Ответ от 1.1.1.1: время<1мс TTL=57"), Some(1));
        assert_eq!(parse_icmp_ms("réponse de 1.1.1.1: temps=19,6 ms"), Some(20));
        assert_eq!(parse_icmp_ms("Antwort von 1.1.1.1: Zeit=8ms"), Some(8));
    }
}
