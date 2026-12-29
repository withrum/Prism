//! `xray-core` 26.11+ config generator (supports VLESS Reality + `xhttp`, native `tun` inbound,
//! and graceful geoip/geosite fallback when `.dat` assets are absent).

use super::*;
use crate::models::*;
use serde_json::{json, Map, Value};
use std::collections::{BTreeSet, HashMap, HashSet};

const PRIVATE_CIDRS: &[&str] = &[
    "10.0.0.0/8",
    "127.0.0.0/8",
    "169.254.0.0/16",
    "172.16.0.0/12",
    "192.168.0.0/16",
    "100.64.0.0/10",
    "fc00::/7",
    "fe80::/10",
    "::1/128",
];

const UTILITY_OUTBOUNDS: &[&str] = &[
    "freedom",
    "blackhole",
    "dns",
    "direct",
    "block",
    "loopback",
];

const ALLOWED_RAW_ROOT_KEYS: &[&str] = &[
    "log",
    "dns",
    "fakedns",
    "inbounds",
    "outbounds",
    "routing",
    "stats",
    "policy",
    "observatory",
    "burstObservatory",
];

const ALLOWED_RAW_OUTBOUND_PROTOCOLS: &[&str] = &[
    "vless",
    "trojan",
    "wireguard",
    "hysteria",
    "freedom",
    "blackhole",
    "dns",
];

const ALLOWED_RAW_STREAM_NETWORKS: &[&str] = &[
    "tcp",
    "raw",
    "ws",
    "websocket",
    "grpc",
    "gun",
    "xhttp",
    "splithttp",
    "httpupgrade",
    "hysteria",
];

/// Remove all keys matching `target` ASCII case-insensitively (matching Go `encoding/json`).
/// Returns the exact-case value if present, otherwise the last matching value.
fn remove_keys_ci(map: &mut Map<String, Value>, target: &str) -> Option<Value> {
    let keys: Vec<String> = map
        .keys()
        .filter(|k| k.eq_ignore_ascii_case(target))
        .cloned()
        .collect();
    let mut exact = None;
    let mut fallback = None;
    for k in keys {
        if let Some(v) = map.remove(&k) {
            if k == target {
                exact = Some(v);
            } else {
                fallback = Some(v);
            }
        }
    }
    exact.or(fallback)
}

fn canonicalize_key_ci(map: &mut Map<String, Value>, canonical: &str) {
    if let Some(val) = remove_keys_ci(map, canonical) {
        map.insert(canonical.to_string(), val);
    }
}

fn is_safe_raw_target_host(host: &str) -> bool {
    let clean = host.trim().trim_matches(['[', ']']);
    if clean.is_empty() || !crate::parser::is_valid_host(clean) {
        return false;
    }
    let low = clean.to_ascii_lowercase();
    if low == "localhost"
        || low.ends_with(".localhost")
        || low.ends_with(".local")
        || is_private_or_loopback_ip(clean)
    {
        return false;
    }
    true
}

fn extract_endpoint_host(endpoint: &str) -> Option<String> {
    let ep = endpoint.trim();
    if ep.is_empty() {
        return None;
    }
    if let Some(rest) = ep.strip_prefix('[') {
        let (host, _) = rest.split_once(']')?;
        Some(host.trim().to_string())
    } else if let Some((host, port)) = ep.rsplit_once(':') {
        if !port.is_empty() && port.chars().all(|c| c.is_ascii_digit()) {
            Some(host.trim().to_string())
        } else {
            Some(ep.to_string())
        }
    } else {
        Some(ep.to_string())
    }
}

fn is_safe_proxy_selector_prefix(
    prefix: &str,
    utility_tags: &[String],
    proxy_tags: &[String],
) -> bool {
    let p = prefix.trim();
    if p.is_empty() {
        return false;
    }
    if utility_tags.iter().any(|u| u.starts_with(p)) {
        return false;
    }
    proxy_tags.iter().any(|t| t.starts_with(p))
}

fn outbound_target_hosts_are_safe(obj: &Map<String, Value>, proto: &str) -> bool {
    let Some(st) = obj.get("settings").and_then(|v| v.as_object()) else {
        return false;
    };
    if proto == "wireguard" {
        let Some(peers) = st.get("peers").and_then(|v| v.as_array()) else {
            return false;
        };
        if peers.is_empty() {
            return false;
        }
        return peers.iter().all(|peer| {
            peer.get("endpoint")
                .and_then(|e| e.as_str())
                .and_then(extract_endpoint_host)
                .map(|h| is_safe_raw_target_host(&h))
                .unwrap_or(false)
        });
    }
    st.get("address")
        .and_then(|a| a.as_str())
        .map(is_safe_raw_target_host)
        .unwrap_or(false)
}

const RESERVED_INBOUND_TAGS: &[&str] = &[
    "tun-in",
    "socks-in",
    "http-in",
    "mixed-in",
    "api",
];

const DEFAULT_OBSERVATORY_PROBE_URL: &str = "https://www.gstatic.com/generate_204";

fn sanitize_observatory_url(raw: &str) -> String {
    let Ok(u) = url::Url::parse(raw.trim()) else {
        return DEFAULT_OBSERVATORY_PROBE_URL.to_string();
    };
    if !u.scheme().eq_ignore_ascii_case("https") {
        return DEFAULT_OBSERVATORY_PROBE_URL.to_string();
    }
    let Some(host_raw) = u.host_str() else {
        return DEFAULT_OBSERVATORY_PROBE_URL.to_string();
    };
    let host_clean = host_raw.trim().trim_matches(['[', ']']);
    if host_clean.is_empty() {
        return DEFAULT_OBSERVATORY_PROBE_URL.to_string();
    }
    let host_low = host_clean.to_ascii_lowercase();
    if host_low == "localhost"
        || host_low.ends_with(".localhost")
        || host_low.ends_with(".local")
        || is_private_or_loopback_ip(host_clean)
    {
        return DEFAULT_OBSERVATORY_PROBE_URL.to_string();
    }
    raw.trim().to_string()
}

fn sanitize_observatory_block(obs: &mut Value, warnings: &mut Vec<String>) {
    let Some(obj) = obs.as_object_mut() else {
        return;
    };
    for key in ["probeURL", "pingConfig", "subjectSelector"] {
        canonicalize_key_ci(obj, key);
    }
    if let Some(val) = obj.get_mut("probeURL") {
        let rewritten = match val.as_str() {
            Some(s) => sanitize_observatory_url(s),
            None => DEFAULT_OBSERVATORY_PROBE_URL.to_string(),
        };
        if val.as_str() != Some(rewritten.as_str()) {
            warnings.push(
                "Replaced unsafe observatory probeURL with default HTTPS probe.".into(),
            );
            *val = json!(rewritten);
        }
    }
    if let Some(ping_cfg) = obj.get_mut("pingConfig").and_then(|v| v.as_object_mut()) {
        canonicalize_key_ci(ping_cfg, "destination");
        if let Some(val) = ping_cfg.get_mut("destination") {
            let rewritten = match val.as_str() {
                Some(s) => sanitize_observatory_url(s),
                None => DEFAULT_OBSERVATORY_PROBE_URL.to_string(),
            };
            if val.as_str() != Some(rewritten.as_str()) {
                warnings.push(
                    "Replaced unsafe observatory pingConfig.destination with default HTTPS probe."
                        .into(),
                );
                *val = json!(rewritten);
            }
        }
    }
}

fn sanitize_observatory_selectors(
    obs: &mut Value,
    utility_tags: &[String],
    proxy_tags: &[String],
) {
    let Some(obj) = obs.as_object_mut() else {
        return;
    };
    if let Some(Value::Array(arr)) = obj.get_mut("subjectSelector") {
        arr.retain(|v| {
            v.as_str()
                .map(|s| is_safe_proxy_selector_prefix(s, utility_tags, proxy_tags))
                .unwrap_or(false)
        });
    }
}

fn is_reserved_inbound_tag(tag: &str) -> bool {
    let t = tag.trim();
    RESERVED_INBOUND_TAGS.iter().any(|r| r.eq_ignore_ascii_case(t))
}

fn xray_log_level(level: &str) -> &'static str {
    match level {
        "none" => "none",
        "warn" => "warning",
        "error" => "error",
        "debug" => "debug",
        _ => "info",
    }
}

fn build_xray_multiplex(mux: &MultiplexerSettings, warnings: &mut Vec<String>) -> Option<Value> {
    if mux.concurrency < 0 || mux.xudp_concurrency < 0 {
        warnings.push(
            "Xray 26.12+ rejects negative multiplex counts; clamped negative concurrency to 0 (disabled)."
                .into(),
        );
    }
    let max_inner_conns = mux.concurrency.clamp(0, 1024);
    let xudp_max_inner_conns = mux.xudp_concurrency.clamp(0, 1024);
    if max_inner_conns == 0 && xudp_max_inner_conns == 0 {
        return None;
    }
    let quic = match mux.xudp_proxy_udp443.as_str() {
        "reject" | "allow" | "skip" => mux.xudp_proxy_udp443.as_str(),
        _ => "reject",
    };
    Some(json!({
        "maxInnerConns": max_inner_conns,
        "xudpMaxInnerConns": xudp_max_inner_conns,
        "xudpProxyUDP443": quic
    }))
}

fn normalize_vless_multiplex_object(
    m: &Map<String, Value>,
    warnings: &mut Vec<String>,
    ob_tag: &str,
) -> Option<Value> {
    if m.get("enabled").and_then(|v| v.as_bool()) == Some(false) {
        return None;
    }
    let mut max_inner = m
        .get("maxInnerConns")
        .or_else(|| m.get("concurrency"))
        .and_then(|v| v.as_i64())
        .unwrap_or(0);
    let mut xudp_max_inner = m
        .get("xudpMaxInnerConns")
        .or_else(|| m.get("xudpConcurrency"))
        .and_then(|v| v.as_i64())
        .unwrap_or(0);
    if max_inner < 0 || xudp_max_inner < 0 {
        warnings.push(format!(
            "Outbound `{}` had negative multiplex count(s); clamped to 0 for Xray 26.12+.",
            ob_tag
        ));
    }
    max_inner = max_inner.clamp(0, 1024);
    xudp_max_inner = xudp_max_inner.clamp(0, 1024);
    if max_inner == 0 && xudp_max_inner == 0 {
        return None;
    }
    let quic = match m.get("xudpProxyUDP443").and_then(|v| v.as_str()) {
        Some("reject" | "allow" | "skip") => m.get("xudpProxyUDP443").and_then(|v| v.as_str()).unwrap(),
        _ => "reject",
    };
    let mut out = Map::new();
    out.insert("maxInnerConns".into(), json!(max_inner));
    out.insert("xudpMaxInnerConns".into(), json!(xudp_max_inner));
    out.insert("xudpProxyUDP443".into(), json!(quic));
    if let Some(rt) = m.get("maxReuseTimes").and_then(|v| v.as_i64()).filter(|&n| n > 0) {
        out.insert("maxReuseTimes".into(), json!(rt));
    }
    if let Some(xrt) = m.get("xudpMaxReuseTimes").and_then(|v| v.as_i64()).filter(|&n| n > 0) {
        out.insert("xudpMaxReuseTimes".into(), json!(xrt));
    }
    Some(Value::Object(out))
}

fn build_xray_fragment_mask(frag: &FragmentationSettings) -> Value {
    let mut settings = Map::new();
    let packets = frag.packets.trim();
    settings.insert(
        "packets".into(),
        json!(if is_valid_fragment_packets(packets) {
            if packets.eq_ignore_ascii_case("tlshello") { "tlshello" } else { packets }
        } else {
            "tlshello"
        }),
    );
    let length = frag.length.trim();
    settings.insert(
        "length".into(),
        json!(if is_valid_xray_range(length, false) { length } else { "50-100" }),
    );
    let delay = frag.delay.trim();
    settings.insert(
        "delay".into(),
        json!(if is_valid_xray_range(delay, true) { delay } else { "10-20" }),
    );
    let max_split = frag.max_split.trim();
    if !max_split.is_empty() && is_valid_xray_range(max_split, true) {
        settings.insert("maxSplit".into(), json!(max_split));
    }
    json!({
        "type": "fragment",
        "settings": Value::Object(settings)
    })
}

fn build_xray_noise_mask(noise: &NoiseSettings, warnings: &mut Vec<String>) -> Value {
    let delay = {
        let d = noise.delay.trim();
        if is_valid_xray_range(d, true) { d } else { "10-16" }
    };
    let reset = {
        let r = noise.reset.trim();
        if is_valid_xray_range(r, true) { r } else { "30-60" }
    };
    let packet = noise.packet.trim();
    let ntype = noise.noise_type.trim().to_lowercase();
    let item = match ntype.as_str() {
        "str" if !packet.is_empty() => json!({ "type": "str", "packet": packet, "delay": delay }),
        "base64" if is_valid_base64(packet) => json!({ "type": "base64", "packet": packet, "delay": delay }),
        "hex" if is_valid_hex(packet) => json!({ "type": "hex", "packet": packet, "delay": delay }),
        "rand" => {
            let rand_range = if is_valid_xray_range(packet, false) { packet } else { "10-20" };
            json!({ "rand": rand_range, "delay": delay })
        }
        other => {
            warnings.push(format!(
                "Invalid UDP noise payload for type `{}`; fell back to random noise `10-20`.",
                other
            ));
            json!({ "rand": "10-20", "delay": delay })
        }
    };
    json!({
        "type": "noise",
        "settings": {
            "reset": reset,
            "noise": [item]
        }
    })
}

fn apply_xray_finalmask(
    stream: &mut Map<String, Value>,
    tunnel: &TunnelSettings,
    preserve_existing: bool,
    warnings: &mut Vec<String>,
) {
    if !tunnel.enable_fragmentation && !tunnel.enable_noises {
        return;
    }
    let fm_entry = stream
        .entry("finalmask")
        .or_insert_with(|| Value::Object(Map::new()));
    if let Value::Object(ref mut fm) = fm_entry {
        if tunnel.enable_fragmentation && (!preserve_existing || !fm.contains_key("tcp")) {
            fm.insert("tcp".into(), json!([build_xray_fragment_mask(&tunnel.fragmentation)]));
        }
        if tunnel.enable_noises && (!preserve_existing || !fm.contains_key("udp")) {
            fm.insert("udp".into(), json!([build_xray_noise_mask(&tunnel.noises, warnings)]));
        }
    }
}

fn server_allows_insecure(server: &ServerNode) -> bool {
    match &server.config {
        ProtocolConfig::Vless(v) => v.tls.insecure,
        ProtocolConfig::Trojan(t) => t.tls.insecure,
        ProtocolConfig::Hysteria2(h) => h.insecure,
        ProtocolConfig::WireGuard(_) => false,
    }
}

fn tun_dns_enabled(settings: &AppSettings) -> bool {
    settings.transport_mode.has_tun()
        && settings.advanced.tun_enabled
        && settings.advanced.enable_dns_for_tun
}

fn ensure_dns_outbound(outbounds: &mut Vec<Value>) -> String {
    if let Some(existing) = outbounds.iter_mut().find(|o| {
        o.get("protocol")
            .and_then(|p| p.as_str())
            .map(|p| p.eq_ignore_ascii_case("dns"))
            .unwrap_or(false)
    }) {
        if let Some(obj) = existing.as_object_mut() {
            if let Some(tag) = obj
                .get("tag")
                .and_then(|t| t.as_str())
                .map(|t| t.trim())
                .filter(|t| !t.is_empty())
            {
                return tag.to_string();
            }
            obj.insert("tag".into(), json!("dns-out"));
            return "dns-out".to_string();
        }
    }
    let taken: HashSet<String> = outbounds
        .iter()
        .filter_map(|o| o.get("tag").and_then(|t| t.as_str()).map(|s| s.to_string()))
        .collect();
    let tag = if taken.contains("dns-out") {
        "prism-dns-out"
    } else {
        "dns-out"
    };
    outbounds.push(json!({
        "tag": tag,
        "protocol": "dns",
        "settings": {}
    }));
    tag.to_string()
}

/// Domain of the upstream proxy server taken from a vless/vmess/trojan/... outbound.
#[cfg(test)]
fn outbound_server_host(outbound: &Value) -> Option<String> {
    let s = outbound.get("settings")?;
    let addr = s
        .get("address")
        .or_else(|| s.pointer("/vnext/0/address"))
        .or_else(|| s.pointer("/servers/0/address"))?
        .as_str()?
        .trim();
    (!addr.is_empty() && addr.parse::<IpAddr>().is_err()).then(|| addr.to_string())
}

/// DNS bootstrap deadlock fix. In TUN mode `autoSystemDnsToGateway` points the system resolver at
/// the TUN gateway, and Xray's own `dns-query` is routed through the (not yet connected) proxy.
/// Resolving the proxy server's own domain therefore waits on a tunnel that needs that very IP.
/// Pin the server domain in `dns.hosts` and force the outbound dialer to use Xray's internal DNS
/// (`sockopt.domainStrategy = UseIP`) so the lookup never leaves the process.
fn pin_server_domain(root: &mut Map<String, Value>, outbound: &mut Value, domain: &str, ip: &str) {
    if ip.parse::<IpAddr>().is_err() || domain == ip {
        return;
    }
    let dns = root
        .entry("dns")
        .or_insert_with(|| Value::Object(Map::new()));
    if let Value::Object(d) = dns {
        let hosts = d
            .entry("hosts")
            .or_insert_with(|| Value::Object(Map::new()));
        if let Value::Object(h) = hosts {
            h.entry(domain.to_string()).or_insert_with(|| json!(ip));
        }
    }
    if let Some(obj) = outbound.as_object_mut() {
        let stream = obj
            .entry("streamSettings")
            .or_insert_with(|| Value::Object(Map::new()));
        if let Value::Object(st) = stream {
            let sock = st
                .entry("sockopt")
                .or_insert_with(|| Value::Object(Map::new()));
            if let Value::Object(so) = sock {
                so.entry("domainStrategy").or_insert_with(|| json!("UseIP"));
            }
        }
    }
}

fn stamp_xray_sockopt_mark(outbound: &mut Value, mark: u32) {
    let Some(obj) = outbound.as_object_mut() else {
        return;
    };
    let proto = obj
        .get("protocol")
        .and_then(|p| p.as_str())
        .map(|s| s.trim().to_ascii_lowercase())
        .unwrap_or_default();
    if proto.is_empty() || matches!(proto.as_str(), "blackhole" | "dns" | "loopback") {
        return;
    }
    let stream = obj
        .entry("streamSettings")
        .or_insert_with(|| Value::Object(Map::new()));
    if let Value::Object(ref mut st) = stream {
        let sock = st
            .entry("sockopt")
            .or_insert_with(|| Value::Object(Map::new()));
        if let Value::Object(ref mut so) = sock {
            so.insert("mark".into(), json!(mark));
        }
    }
}

fn strip_plus_local_scheme(addr: &str) -> String {
    addr.replace("https+local://", "https://")
        .replace("tls+local://", "tls://")
        .replace("quic+local://", "quic://")
        .replace("h3+local://", "h3://")
}

/// Under Kill Switch on Linux, `+local` and `localhost` DNS servers use `SystemDialer`,
/// bypassing `freedom`'s `sockopt.mark`. Rewrite them to routed equivalents and return
/// any literal IPs that need a `direct` routing rule for the DNS inbound tag.
fn sanitize_xray_dns_for_killswitch(
    dns: &mut Value,
    fallback_ip: Option<&str>,
) -> Vec<String> {
    let mut direct_ips = Vec::new();
    let Some(servers) = dns.get_mut("servers").and_then(|s| s.as_array_mut()) else {
        return direct_ips;
    };
    for srv in servers.iter_mut() {
        match srv {
            Value::String(s) => {
                if s.eq_ignore_ascii_case("localhost") {
                    if let Some(ip) = fallback_ip {
                        *s = ip.to_string();
                        direct_ips.push(ip.to_string());
                    } else {
                        *s = "https://1.1.1.1/dns-query".into();
                        direct_ips.push("1.1.1.1".into());
                    }
                } else {
                    let clean = strip_plus_local_scheme(s);
                    if clean != *s {
                        *s = clean;
                    }
                }
            }
            Value::Object(map) => {
                if let Some(Value::String(addr)) = map.get_mut("address") {
                    if addr.eq_ignore_ascii_case("localhost") {
                        if let Some(ip) = fallback_ip {
                            *addr = ip.to_string();
                            direct_ips.push(ip.to_string());
                        } else {
                            *addr = "https://1.1.1.1/dns-query".into();
                            direct_ips.push("1.1.1.1".into());
                        }
                    } else {
                        let clean = strip_plus_local_scheme(addr);
                        if clean != *addr {
                            *addr = clean;
                        }
                    }
                }
            }
            _ => {}
        }
    }
    direct_ips
}

fn bootstrap_server_resolution(
    root: &mut Map<String, Value>,
    outbound: &mut Value,
    settings: &AppSettings,
    port: u16,
    direct_ips: &mut BTreeSet<String>,
    direct_domains: &mut BTreeSet<String>,
    opts: &CoreGenOptions,
) {
    let raw_addr = outbound
        .get("settings")
        .and_then(|s| {
            s.get("address")
                .or_else(|| s.pointer("/vnext/0/address"))
                .or_else(|| s.pointer("/servers/0/address"))
        })
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let Some(host) = raw_addr else {
        return;
    };
    if is_ip(&host) {
        if !is_private_or_loopback_ip(&host) {
            direct_ips.insert(host);
        }
        return;
    }
    direct_domains.insert(format!("full:{}", host));
    let has_custom_resolver = parse_server_resolver(&settings.advanced).is_some();
    if opts.kill_switch_active {
        if let Some(first_cached) = opts
            .cached_server_ips
            .iter()
            .find(|s| is_ip(s) && !is_private_or_loopback_ip(s))
        {
            direct_ips.insert(first_cached.clone());
            pin_server_domain(root, outbound, &host, first_cached);
        } else {
            // Still force Xray internal DNS (`UseIP`) so outbound never calls OS resolver.
            if let Some(obj) = outbound.as_object_mut() {
                let stream = obj
                    .entry("streamSettings")
                    .or_insert_with(|| Value::Object(Map::new()));
                if let Value::Object(st) = stream {
                    let sock = st
                        .entry("sockopt")
                        .or_insert_with(|| Value::Object(Map::new()));
                    if let Value::Object(so) = sock {
                        so.entry("domainStrategy").or_insert_with(|| json!("UseIP"));
                    }
                }
            }
        }
        return;
    }
    if settings.transport_mode.has_tun()
        && settings.advanced.tun_enabled
        && settings.advanced.enable_server_resolving
        && !has_custom_resolver
    {
        let ip = resolve_host_ip(&host, port);
        if is_ip(&ip) && !is_private_or_loopback_ip(&ip) {
            direct_ips.insert(ip.clone());
        }
        pin_server_domain(root, outbound, &host, &ip);
    }
}

fn apply_custom_server_resolver(
    root: &mut Map<String, Value>,
    outbounds: &mut [Value],
    settings: &AppSettings,
    direct_ips: &mut BTreeSet<String>,
    direct_domains: &mut BTreeSet<String>,
    opts: &CoreGenOptions,
) -> (Vec<String>, Vec<String>) {
    let mut bootstrap_dns_direct_ips: Vec<String> = Vec::new();
    let mut bootstrap_dns_direct_domains: Vec<String> = Vec::new();

    let use_routed_bootstrap = opts.kill_switch_active;
    let spec_opt = parse_server_resolver(&settings.advanced);
    let plan_opt = if let Some(spec) = spec_opt {
        Some((spec.ip, spec.domain.map(|d| (d.scheme, d.host, d.port, d.path))))
    } else if opts.kill_switch_active && !direct_domains.is_empty() {
        if opts.for_tun2proxy_paired && opts.cached_server_ips.is_empty() {
            // Match `resolve_host_via_paired_proxy_doh` (1.1.1.1 DoH) so GeoDNS/CDN IPs agree.
            Some(("1.1.1.1".parse().ok(), None))
        } else {
            let p = resolve_bootstrap_dns_for_killswitch(&settings.advanced, &opts.bootstrap_dns_ips);
            let dom = p.domain.map(|h| (p.scheme.clone(), h, p.port, p.path.clone()));
            Some((p.ip, dom))
        }
    } else {
        None
    };

    let Some((spec_ip, spec_dom)) = plan_opt else {
        return (bootstrap_dns_direct_ips, bootstrap_dns_direct_domains);
    };
    if direct_domains.is_empty() {
        return (bootstrap_dns_direct_ips, bootstrap_dns_direct_domains);
    }
    let server_domains: Vec<String> = direct_domains.iter().cloned().collect();

    for ob in outbounds.iter_mut() {
        let is_proxy = ob
            .get("protocol")
            .and_then(|p| p.as_str())
            .map(|p| !UTILITY_OUTBOUNDS.contains(&p.trim().to_lowercase().as_str()))
            .unwrap_or(false);
        if !is_proxy {
            continue;
        }
        if let Some(obj) = ob.as_object_mut() {
            let stream = obj
                .entry("streamSettings")
                .or_insert_with(|| Value::Object(Map::new()));
            if let Value::Object(st) = stream {
                let sock = st
                    .entry("sockopt")
                    .or_insert_with(|| Value::Object(Map::new()));
                if let Value::Object(so) = sock {
                    so.entry("domainStrategy").or_insert_with(|| json!("UseIP"));
                }
            }
        }
    }

    let dns_obj = root
        .entry("dns")
        .or_insert_with(|| json!({ "tag": "dns-query", "servers": [] }));
    let Some(dns_map) = dns_obj.as_object_mut() else {
        return (bootstrap_dns_direct_ips, bootstrap_dns_direct_domains);
    };

    let local_suffix = if use_routed_bootstrap { "" } else { "+local" };
    let address = match (spec_ip, spec_dom) {
        (Some(ip), Some((scheme, host, port, path))) => {
            let ip_str = ip.to_string();
            if !is_private_or_loopback_ip(&ip_str) {
                direct_ips.insert(ip_str.clone());
            }
            bootstrap_dns_direct_ips.push(ip_str.clone());
            let hosts = dns_map
                .entry("hosts")
                .or_insert_with(|| Value::Object(Map::new()));
            if let Value::Object(h) = hosts {
                h.insert(host.clone(), json!(ip_str));
            }
            let host_fmt = if host.contains(':') {
                format!("[{}]", host)
            } else {
                host
            };
            let port_suffix = port.map(|p| format!(":{}", p)).unwrap_or_default();
            match scheme.as_str() {
                "tls" => format!("tls{}://{}{}", local_suffix, host_fmt, port_suffix),
                "quic" => format!("quic{}://{}{}", local_suffix, host_fmt, port_suffix),
                _ => format!(
                    "https{}://{}{}{}",
                    local_suffix,
                    host_fmt,
                    port_suffix,
                    path.as_deref().unwrap_or("/dns-query")
                ),
            }
        }
        (Some(ip), None) => {
            let ip_str = ip.to_string();
            if !is_private_or_loopback_ip(&ip_str) {
                direct_ips.insert(ip_str.clone());
            }
            bootstrap_dns_direct_ips.push(ip_str.clone());
            if opts.kill_switch_active
                && ((opts.bootstrap_dns_ips.is_empty() || opts.for_tun2proxy_paired)
                    && ip_str == "1.1.1.1")
            {
                "https://1.1.1.1/dns-query".to_string()
            } else {
                ip_str
            }
        }
        (None, Some((scheme, host, port, path))) => {
            direct_domains.insert(format!("full:{}", host));
            bootstrap_dns_direct_domains.push(format!("full:{}", host));
            let host_fmt = if host.contains(':') {
                format!("[{}]", host)
            } else {
                host
            };
            let port_suffix = port.map(|p| format!(":{}", p)).unwrap_or_default();
            match scheme.as_str() {
                "tls" => format!("tls{}://{}{}", local_suffix, host_fmt, port_suffix),
                "quic" => format!("quic{}://{}{}", local_suffix, host_fmt, port_suffix),
                _ => format!(
                    "https{}://{}{}{}",
                    local_suffix,
                    host_fmt,
                    port_suffix,
                    path.as_deref().unwrap_or("/dns-query")
                ),
            }
        }
        (None, None) => return (bootstrap_dns_direct_ips, bootstrap_dns_direct_domains),
    };

    let scoped = json!({
        "address": address,
        "domains": server_domains
    });
    let servers = dns_map
        .entry("servers")
        .or_insert_with(|| Value::Array(Vec::new()));
    if let Value::Array(arr) = servers {
        arr.insert(0, scoped);
    }
    (bootstrap_dns_direct_ips, bootstrap_dns_direct_domains)
}

fn push_server_direct_rules(
    prefix_rules: &mut Vec<Value>,
    server: &ServerNode,
    settings: &AppSettings,
    direct_ips: &mut BTreeSet<String>,
    direct_domains: &mut BTreeSet<String>,
    opts: &CoreGenOptions,
) {
    let s_host = server.address.trim();
    if !s_host.is_empty() {
        if is_ip(s_host) {
            if !is_private_or_loopback_ip(s_host) {
                direct_ips.insert(s_host.to_string());
            }
        } else {
            let full = format!("full:{}", s_host);
            let already_tracked = direct_domains.contains(&full);
            direct_domains.insert(full);
            if opts.kill_switch_active {
                for cached in &opts.cached_server_ips {
                    if is_ip(cached) && !is_private_or_loopback_ip(cached) {
                        direct_ips.insert(cached.clone());
                    }
                }
            } else if !already_tracked
                && settings.transport_mode.has_tun()
                && settings.advanced.tun_enabled
                && settings.advanced.enable_server_resolving
                && parse_server_resolver(&settings.advanced).is_none()
            {
                let ip = resolve_host_ip(s_host, server.port);
                if is_ip(&ip) && !is_private_or_loopback_ip(&ip) {
                    direct_ips.insert(ip);
                }
            }
        }
    }
    if opts.kill_switch_active && opts.for_tun2proxy_paired {
        direct_ips.insert("1.1.1.1".to_string());
    }
    if !direct_ips.is_empty() {
        let ips: Vec<&String> = direct_ips.iter().collect();
        prefix_rules.push(json!({
            "type": "field",
            "ip": ips,
            "outboundTag": "direct"
        }));
    }
    if !direct_domains.is_empty() {
        let doms: Vec<&String> = direct_domains.iter().collect();
        prefix_rules.push(json!({
            "type": "field",
            "domain": doms,
            "outboundTag": "direct"
        }));
    }
}

fn build_tun_dns_rule(dns_outbound_tag: &str) -> Value {
    json!({
        "type": "field",
        "inboundTag": ["tun-in"],
        "port": "53",
        "network": "tcp,udp",
        "outboundTag": dns_outbound_tag
    })
}

fn format_xray_dns_address(
    dns_type: &str,
    domain_raw: &str,
    ip_raw: &str,
    hosts: &mut Map<String, Value>,
    is_domestic: bool,
) -> Option<String> {
    let dt = dns_type.trim().to_ascii_lowercase();
    let ip_clean = ip_raw.trim();
    let valid_ip = ip_clean.parse::<IpAddr>().ok();
    let dom_clean = domain_raw.trim();

    if dt == "local" {
        return Some("localhost".to_string());
    }

    if !dom_clean.is_empty() {
        let parsed = if dom_clean.contains("://") {
            url::Url::parse(dom_clean).ok().and_then(|u| {
                let host = u.host_str()?.trim().trim_matches(['[', ']']).to_string();
                if host.is_empty() {
                    return None;
                }
                let scheme = u.scheme().to_ascii_lowercase();
                let path = if matches!(scheme.as_str(), "https" | "h3") {
                    let p = u.path();
                    Some(if p.is_empty() || p == "/" { "/dns-query".into() } else { p.to_string() })
                } else {
                    None
                };
                Some((scheme, host, u.port(), path))
            })
        } else if !dom_clean.chars().any(|c| c.is_whitespace() || c == '/') && dom_clean.contains('.') {
            let scheme = match dt.as_str() {
                "dot" | "tls" => "tls",
                "doq" | "quic" => "quic",
                "dou" | "udp" => "udp",
                _ => "https",
            };
            let path = if scheme == "https" {
                Some("/dns-query".into())
            } else {
                None
            };
            Some((scheme.into(), dom_clean.to_string(), None, path))
        } else {
            None
        };

        if let Some((scheme, host, port, path)) = parsed {
            if let Some(ip) = valid_ip {
                hosts.entry(host.clone()).or_insert_with(|| json!(ip.to_string()));
            }
            let host_fmt = if host.contains(':') {
                format!("[{}]", host)
            } else {
                host
            };
            let port_suffix = port.map(|p| format!(":{}", p)).unwrap_or_default();
            let suffix = if is_domestic { "+local" } else { "" };
            return Some(match scheme.as_str() {
                "tls" => format!("tls{}://{}{}", suffix, host_fmt, port_suffix),
                "quic" => format!("quic{}://{}{}", suffix, host_fmt, port_suffix),
                "udp" => valid_ip
                    .map(|ip| ip.to_string())
                    .unwrap_or_else(|| format!("{}{}", host_fmt, port_suffix)),
                _ => format!(
                    "https{}://{}{}{}",
                    suffix,
                    host_fmt,
                    port_suffix,
                    path.as_deref().unwrap_or("/dns-query")
                ),
            });
        }
    }

    if let Some(ip) = valid_ip {
        let ip_s = ip.to_string();
        let ip_fmt = if ip_s.contains(':') {
            format!("[{}]", ip_s)
        } else {
            ip_s.clone()
        };
        return Some(match dt.as_str() {
            "dou" | "udp" => ip_s,
            "dot" | "tls" => format!("tls{}://{}", if is_domestic { "+local" } else { "" }, ip_fmt),
            "doq" | "quic" => format!("quic{}://{}", if is_domestic { "+local" } else { "" }, ip_fmt),
            _ => {
                if is_domestic {
                    ip_s
                } else {
                    format!("https://{}/dns-query", ip_fmt)
                }
            }
        });
    }

    None
}

fn push_unique_domain(out: &mut Vec<String>, item: String) {
    let is_geo = strip_prefix_ci(&item, "geosite:").is_some()
        || strip_prefix_ci(&item, "ext:").is_some();
    let dup = if is_geo {
        out.iter().any(|x| x.eq_ignore_ascii_case(&item))
    } else {
        out.iter().any(|x| x == &item)
    };
    if !dup {
        out.push(item);
    }
}

fn push_unique_ci(out: &mut Vec<String>, item: String) {
    if !out.iter().any(|x| x.eq_ignore_ascii_case(&item)) {
        out.push(item);
    }
}

struct GeoSanitizer<'a> {
    assets: &'a XrayGeoAssets,
    ext_cache: HashMap<String, Result<HashSet<String>, String>>,
    missing_geoip_file: bool,
    corrupt_geoip_file: bool,
    missing_geosite_file: bool,
    corrupt_geosite_file: bool,
    missing_geoip_codes: BTreeSet<String>,
    missing_geosite_codes: BTreeSet<String>,
    remapped_entries: BTreeSet<(String, String)>,
    skipped_ext_entries: BTreeSet<String>,
    skipped_invalid_entries: BTreeSet<String>,
}

impl<'a> GeoSanitizer<'a> {
    fn new(assets: &'a XrayGeoAssets) -> Self {
        Self {
            assets,
            ext_cache: HashMap::new(),
            missing_geoip_file: false,
            corrupt_geoip_file: false,
            missing_geosite_file: false,
            corrupt_geosite_file: false,
            missing_geoip_codes: BTreeSet::new(),
            missing_geosite_codes: BTreeSet::new(),
            remapped_entries: BTreeSet::new(),
            skipped_ext_entries: BTreeSet::new(),
            skipped_invalid_entries: BTreeSet::new(),
        }
    }

    fn check_ext_code(&mut self, filename: &str, code: &str) -> bool {
        if !geodata::is_safe_dat_filename(filename) {
            return false;
        }
        let code_upper = code.trim().to_ascii_uppercase();
        if code_upper.is_empty() {
            return false;
        }
        if filename == "geosite.dat" {
            return self.assets.has_geosite_code(&code_upper);
        }
        if filename == "geoip.dat" {
            return self.assets.has_geoip_code(&code_upper);
        }
        let Some(dir) = self.assets.asset_dir.as_deref() else {
            return false;
        };
        let entry = self
            .ext_cache
            .entry(filename.to_string())
            .or_insert_with(|| {
                let path = dir.join(filename);
                if !path.is_file() {
                    return Err("file not found".into());
                }
                geodata::parse_geodata_codes_file(&path)
            });
        match entry {
            Ok(codes) => codes.contains(&code_upper),
            Err(_) => false,
        }
    }

    fn sanitize_domain_entry(&mut self, raw: &str) -> Option<String> {
        let t = raw.trim();
        if t.is_empty() {
            return None;
        }
        if let Some(rest) = strip_prefix_ci(t, "geosite:") {
            let rest = rest.trim();
            let (code_part, attr_part) = match rest.split_once('@') {
                Some((c, a)) => (c.trim(), Some(a.trim())),
                None => (rest, None),
            };
            if code_part.is_empty() {
                self.skipped_invalid_entries.insert(t.to_string());
                return None;
            }
            let code_upper = code_part.to_ascii_uppercase();
            match &self.assets.geosite_codes {
                None => {
                    if self.assets.geosite_error.is_some() {
                        self.corrupt_geosite_file = true;
                    } else {
                        self.missing_geosite_file = true;
                    }
                    return None;
                }
                Some(codes) => {
                    if codes.contains(&code_upper) {
                        return Some(format!("geosite:{}", rest));
                    }
                    // Happ / Russian presets commonly emit `geosite:ru`, which is absent in
                    // standard v2fly / Loyalsoldier geosite.dat (where Russian domains live
                    // under `category-ru` and `tld-ru`).
                    if code_upper == "RU" && attr_part.is_none() {
                        if codes.contains("CATEGORY-RU") {
                            self.remapped_entries.insert((
                                format!("geosite:{}", rest),
                                "geosite:category-ru".to_string(),
                            ));
                            return Some("geosite:category-ru".to_string());
                        }
                        if codes.contains("TLD-RU") {
                            self.remapped_entries.insert((
                                format!("geosite:{}", rest),
                                "geosite:tld-ru".to_string(),
                            ));
                            return Some("geosite:tld-ru".to_string());
                        }
                    }
                    self.missing_geosite_codes
                        .insert(format!("geosite:{}", rest));
                    return None;
                }
            }
        }
        if let Some(rest) = strip_prefix_ci(t, "ext:") {
            let Some((file, code_and_attr)) = rest.split_once(':') else {
                self.skipped_invalid_entries.insert(t.to_string());
                return None;
            };
            let file = file.trim();
            let code_and_attr = code_and_attr.trim();
            let code_part = code_and_attr
                .split_once('@')
                .map(|(c, _)| c.trim())
                .unwrap_or(code_and_attr);
            if file.is_empty() || code_part.is_empty() {
                self.skipped_invalid_entries.insert(t.to_string());
                return None;
            }
            if self.check_ext_code(file, code_part) {
                return Some(format!("ext:{}:{}", file, code_and_attr));
            }
            self.skipped_ext_entries.insert(t.to_string());
            return None;
        }
        Some(t.to_string())
    }

    fn sanitize_ip_entry(&mut self, raw: &str, out: &mut Vec<String>) {
        let t = raw.trim();
        if t.is_empty() {
            return;
        }
        if let Some(rest) = strip_prefix_ci(t, "geoip:") {
            let rest = rest.trim();
            let (negated, code_raw) = match rest.strip_prefix('!') {
                Some(c) => (true, c.trim()),
                None => (false, rest),
            };
            if code_raw.is_empty() {
                self.skipped_invalid_entries.insert(t.to_string());
                return;
            }
            let code_upper = code_raw.to_ascii_uppercase();
            match &self.assets.geoip_codes {
                None => {
                    if !negated && code_upper == "PRIVATE" {
                        for cidr in PRIVATE_CIDRS {
                            push_unique_ci(out, (*cidr).to_string());
                        }
                    } else if self.assets.geoip_error.is_some() {
                        self.corrupt_geoip_file = true;
                    } else {
                        self.missing_geoip_file = true;
                    }
                    return;
                }
                Some(codes) => {
                    if codes.contains(&code_upper) {
                        // Xray rejects uppercase `GEOIP:` with `unsupported address family`;
                        // always emit lowercase `geoip:`.
                        let normalized = if negated {
                            format!("geoip:!{}", code_raw)
                        } else {
                            format!("geoip:{}", code_raw)
                        };
                        push_unique_ci(out, normalized);
                        return;
                    }
                    if !negated && code_upper == "PRIVATE" {
                        for cidr in PRIVATE_CIDRS {
                            push_unique_ci(out, (*cidr).to_string());
                        }
                        return;
                    }
                    self.missing_geoip_codes.insert(format!("geoip:{}", rest));
                    return;
                }
            }
        }
        if let Some(rest) = strip_prefix_ci(t, "ext:") {
            let Some((file, code_spec)) = rest.split_once(':') else {
                self.skipped_invalid_entries.insert(t.to_string());
                return;
            };
            let file = file.trim();
            let code_spec = code_spec.trim();
            let code_raw = code_spec.strip_prefix('!').unwrap_or(code_spec).trim();
            if file.is_empty() || code_raw.is_empty() {
                self.skipped_invalid_entries.insert(t.to_string());
                return;
            }
            if self.check_ext_code(file, code_raw) {
                push_unique_ci(out, format!("ext:{}:{}", file, code_spec));
            } else {
                self.skipped_ext_entries.insert(t.to_string());
            }
            return;
        }
        push_unique_ci(out, t.to_string());
    }

    fn flush_warnings(&self, warnings: &mut Vec<String>) {
        let mut push = |msg: String| {
            if !warnings.contains(&msg) {
                warnings.push(msg);
            }
        };
        if self.missing_geoip_file {
            push("geoip.dat not found; non-private geoip:* rules were omitted to keep Xray running.".into());
        }
        if self.corrupt_geoip_file {
            let detail = self.assets.geoip_error.as_deref().unwrap_or("invalid format");
            push(format!(
                "geoip.dat is invalid or corrupted ({}); non-private geoip:* rules were omitted. Re-download geoip.dat in Routing.",
                detail
            ));
        }
        if self.missing_geosite_file {
            push("geosite.dat not found; geosite:* rules were omitted to keep Xray running.".into());
        }
        if self.corrupt_geosite_file {
            let detail = self.assets.geosite_error.as_deref().unwrap_or("invalid format");
            push(format!(
                "geosite.dat is invalid or corrupted ({}); geosite:* rules were omitted. Re-download geosite.dat in Routing.",
                detail
            ));
        }
        for (from, to) in &self.remapped_entries {
            push(format!(
                "Replaced `{}` (not present in geosite.dat) with `{}`.",
                from, to
            ));
        }
        if !self.missing_geosite_codes.is_empty() {
            let list: Vec<&str> = self.missing_geosite_codes.iter().map(String::as_str).collect();
            push(format!(
                "Skipped geosite rules missing from geosite.dat: {} (to keep Xray running).",
                list.join(", ")
            ));
        }
        if !self.missing_geoip_codes.is_empty() {
            let list: Vec<&str> = self.missing_geoip_codes.iter().map(String::as_str).collect();
            push(format!(
                "Skipped geoip rules missing from geoip.dat: {} (download full geoip.dat in Routing to enable).",
                list.join(", ")
            ));
        }
        if !self.skipped_ext_entries.is_empty() {
            let list: Vec<&str> = self.skipped_ext_entries.iter().map(String::as_str).collect();
            push(format!(
                "Skipped external geodata rules unavailable in asset directory: {}.",
                list.join(", ")
            ));
        }
        if !self.skipped_invalid_entries.is_empty() {
            let list: Vec<&str> = self.skipped_invalid_entries.iter().map(String::as_str).collect();
            push(format!(
                "Skipped malformed geodata rules: {}.",
                list.join(", ")
            ));
        }
    }
}

fn default_xray_dns(routing: Option<&RoutingProfile>, geo: &mut GeoSanitizer<'_>) -> Value {
    let mut hosts = Map::new();
    let mut servers: Vec<Value> = Vec::new();
    let fake_dns_enabled = routing.map(|r| r.enable_fake_dns).unwrap_or(false);

    if let Some(r) = routing {
        for (k, v) in &r.dns_hosts {
            let kt = k.trim();
            if strip_prefix_ci(kt, "geosite:").is_some() || strip_prefix_ci(kt, "ext:").is_some() {
                if let Some(clean_k) = geo.sanitize_domain_entry(kt) {
                    hosts.entry(clean_k).or_insert_with(|| json!(v));
                }
            } else {
                hosts.insert(k.clone(), json!(v));
            }
        }

        let mut direct_domains: Vec<String> = Vec::new();
        for s in &r.direct_sites {
            if let Some(clean) = geo.sanitize_domain_entry(s) {
                push_unique_domain(&mut direct_domains, clean);
            }
        }

        if !direct_domains.is_empty() {
            let dom_addr = format_xray_dns_address(
                &r.domestic_dns_type,
                &r.domestic_dns_domain,
                &r.domestic_dns_ip,
                &mut hosts,
                true,
            );
            if let Some(addr) = dom_addr {
                servers.push(json!({
                    "address": addr,
                    "domains": direct_domains
                }));
            }
        }

        let remote_addr = format_xray_dns_address(
            &r.remote_dns_type,
            &r.remote_dns_domain,
            &r.remote_dns_ip,
            &mut hosts,
            false,
        )
        .unwrap_or_else(|| "https://1.1.1.1/dns-query".into());
        servers.push(json!(remote_addr));
    } else {
        servers.push(json!("https://1.1.1.1/dns-query"));
    }

    if fake_dns_enabled {
        servers.push(json!("fakedns"));
    }

    let mut dns_obj = Map::new();
    dns_obj.insert("tag".into(), json!("dns-query"));
    dns_obj.insert("servers".into(), Value::Array(servers));
    if !hosts.is_empty() {
        dns_obj.insert("hosts".into(), Value::Object(hosts));
    }
    Value::Object(dns_obj)
}

fn build_inbounds(settings: &AppSettings, enable_fake_dns: bool) -> Vec<Value> {
    let listen_addr = settings.effective_listen_addr();
    let socks_port = settings.effective_socks_port();
    let http_port = settings.effective_http_port();
    let mut inbounds: Vec<Value> = Vec::new();
    let dest_override = if enable_fake_dns {
        json!(["http", "tls", "quic", "fakedns"])
    } else {
        json!(["http", "tls", "quic"])
    };
    let sniffing = json!({
        "enabled": settings.advanced.packet_sniffing || enable_fake_dns,
        "destOverride": dest_override,
        "metadataOnly": false
    });
    if settings.transport_mode.has_proxy() {
        let mut socks_settings = Map::new();
        socks_settings.insert("udp".into(), json!(true));
        if settings.tunnel.socks.auth_mode != InboundAuthMode::None
            && !settings.tunnel.socks.username.is_empty()
            && !settings.tunnel.socks.password.is_empty()
        {
            socks_settings.insert("auth".into(), json!("password"));
            socks_settings.insert(
                "accounts".into(),
                json!([{ "user": settings.tunnel.socks.username, "pass": settings.tunnel.socks.password }]),
            );
        }
        inbounds.push(json!({
            "tag": "socks-in",
            "protocol": "socks",
            "listen": listen_addr,
            "port": socks_port,
            "settings": Value::Object(socks_settings),
            "sniffing": sniffing.clone()
        }));
        if settings.tunnel.http.enabled {
            let mut http_settings = Map::new();
            if settings.tunnel.http.auth_mode != InboundAuthMode::None
                && !settings.tunnel.http.username.is_empty()
                && !settings.tunnel.http.password.is_empty()
            {
                http_settings.insert(
                    "accounts".into(),
                    json!([{ "user": settings.tunnel.http.username, "pass": settings.tunnel.http.password }]),
                );
            }
            inbounds.push(json!({
                "tag": "http-in",
                "protocol": "http",
                "listen": listen_addr,
                "port": http_port,
                "settings": Value::Object(http_settings),
                "sniffing": sniffing.clone()
            }));
        }
    }
    if settings.transport_mode.has_tun() && settings.advanced.tun_enabled {
        let gateway = vec!["172.19.0.1/30", "fdfe:dcba:9876::1/126"];
        let routes = vec!["0.0.0.0/0", "::/0"];
        let mut tun_settings = Map::new();
        tun_settings.insert("name".into(), json!(TUN_INTERFACE_NAME));
        tun_settings.insert("mtu".into(), json!(1500));
        tun_settings.insert("gateway".into(), json!(gateway));
        tun_settings.insert("autoSystemRoutingTable".into(), json!(routes));
        tun_settings.insert("autoOutboundsInterface".into(), json!("auto"));
        if settings.advanced.enable_dns_for_tun {
            tun_settings.insert("autoSystemDnsToGateway".into(), json!(true));
        }
        inbounds.push(json!({
            "tag": "tun-in",
            "protocol": "tun",
            "settings": Value::Object(tun_settings),
            "sniffing": sniffing
        }));
    }
    inbounds
}

#[derive(Clone, Copy)]
enum RouteTarget<'a> {
    Outbound(&'a str),
    Balancer(&'a str),
}

fn insert_target(map: &mut Map<String, Value>, target: RouteTarget<'_>) {
    match target {
        RouteTarget::Outbound(tag) => {
            map.insert("outboundTag".into(), json!(tag));
        }
        RouteTarget::Balancer(tag) => {
            map.insert("balancerTag".into(), json!(tag));
        }
    }
}

fn build_routing(
    settings: &AppSettings,
    routing: Option<&RoutingProfile>,
    proxy_target: RouteTarget<'_>,
    balancers: Option<Vec<Value>>,
    extra_prefix_rules: Vec<Value>,
    geo: &mut GeoSanitizer<'_>,
    opts: &CoreGenOptions,
) -> Value {
    let domain_strategy = routing
        .map(|r| r.domain_strategy.as_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("IPIfNonMatch");
    let mut rules: Vec<Value> = extra_prefix_rules;

    let ks_blocks_lan = opts.kill_switch_active && !settings.tunnel.kill_switch.allow_lan;
    if ks_blocks_lan {
        rules.push(json!({
            "type": "field",
            "ip": PRIVATE_CIDRS,
            "outboundTag": "block"
        }));
    } else if settings.advanced.bypass_local_addresses {
        rules.push(json!({
            "type": "field",
            "ip": PRIVATE_CIDRS,
            "outboundTag": "direct"
        }));
    }

    if settings.tunnel.preferred_ip_type == "ipv4" {
        rules.push(json!({
            "type": "field",
            "ip": ["::/0"],
            "outboundTag": "block"
        }));
    }

    if let Some(r) = routing {
        for bucket in effective_route_order(r) {
            let (sites, ips, target) = match bucket.as_str() {
                "block" => (&r.block_sites, &r.block_ip, RouteTarget::Outbound("block")),
                "proxy" => (&r.proxy_sites, &r.proxy_ip, proxy_target),
                "direct" => (&r.direct_sites, &r.direct_ip, RouteTarget::Outbound("direct")),
                _ => continue,
            };
            let mut domains = Vec::new();
            for raw in sites {
                if let Some(clean) = geo.sanitize_domain_entry(raw) {
                    push_unique_domain(&mut domains, clean);
                }
            }
            let mut ips_clean = Vec::new();
            for raw in ips {
                let ip = raw.trim();
                if ip.is_empty() {
                    continue;
                }
                if ip.eq_ignore_ascii_case("geoip:private") && ks_blocks_lan && bucket == "direct" {
                    continue;
                }
                geo.sanitize_ip_entry(ip, &mut ips_clean);
            }
            if !domains.is_empty() {
                let mut m = Map::new();
                m.insert("type".into(), json!("field"));
                m.insert("domain".into(), json!(domains));
                insert_target(&mut m, target);
                rules.push(Value::Object(m));
            }
            if !ips_clean.is_empty() {
                let mut m = Map::new();
                m.insert("type".into(), json!("field"));
                m.insert("ip".into(), json!(ips_clean));
                insert_target(&mut m, target);
                rules.push(Value::Object(m));
            }
        }
    }

    let default_target = routing
        .map(|r| if r.global_proxy { proxy_target } else { RouteTarget::Outbound("direct") })
        .unwrap_or(proxy_target);
    let mut catch_all = Map::new();
    catch_all.insert("type".into(), json!("field"));
    catch_all.insert("network".into(), json!("tcp,udp"));
    insert_target(&mut catch_all, default_target);
    rules.push(Value::Object(catch_all));

    let mut out = Map::new();
    out.insert("domainStrategy".into(), json!(domain_strategy));
    out.insert("rules".into(), Value::Array(rules));
    if let Some(bals) = balancers.filter(|b| !b.is_empty()) {
        out.insert("balancers".into(), Value::Array(bals));
    }
    Value::Object(out)
}

fn sanitize_domain_array(arr: &[Value], geo: &mut GeoSanitizer<'_>) -> Vec<Value> {
    let mut out: Vec<String> = Vec::new();
    for item in arr {
        if let Some(s) = item.as_str() {
            if let Some(clean) = geo.sanitize_domain_entry(s) {
                push_unique_domain(&mut out, clean);
            }
        }
    }
    out.into_iter().map(Value::String).collect()
}

fn sanitize_ip_array(arr: &[Value], geo: &mut GeoSanitizer<'_>) -> Vec<Value> {
    let mut out: Vec<String> = Vec::new();
    for item in arr {
        if let Some(s) = item.as_str() {
            geo.sanitize_ip_entry(s, &mut out);
        }
    }
    out.into_iter().map(Value::String).collect()
}

fn sanitize_geo_in_dns(dns: &mut Value, geo: &mut GeoSanitizer<'_>) {
    if let Some(hosts) = dns.get_mut("hosts").and_then(|v| v.as_object_mut()) {
        let orig = std::mem::take(hosts);
        for (k, v) in orig {
            let kt = k.trim();
            if strip_prefix_ci(kt, "geosite:").is_some() || strip_prefix_ci(kt, "ext:").is_some() {
                if let Some(clean_k) = geo.sanitize_domain_entry(kt) {
                    hosts.entry(clean_k).or_insert(v);
                }
            } else {
                hosts.insert(k, v);
            }
        }
    }

    if let Some(servers) = dns.get_mut("servers").and_then(|v| v.as_array_mut()) {
        let mut kept: Vec<Value> = Vec::with_capacity(servers.len());
        let orig_len = servers.len();
        for mut srv in std::mem::take(servers) {
            let mut drop_scoped_server = false;
            if let Some(obj) = srv.as_object_mut() {
                for key in ["domains", "expectIPs", "unexpectedIPs"] {
                    canonicalize_key_ci(obj, key);
                }
                if let Some(Value::Array(domains)) = obj.get("domains").cloned() {
                    let had_domains = !domains.is_empty();
                    let clean = sanitize_domain_array(&domains, geo);
                    if clean.is_empty() {
                        obj.remove("domains");
                        if had_domains {
                            drop_scoped_server = true;
                        }
                    } else {
                        obj.insert("domains".into(), Value::Array(clean));
                    }
                }
                if let Some(Value::Array(ips)) = obj.get("expectIPs").cloned() {
                    let clean = sanitize_ip_array(&ips, geo);
                    if clean.is_empty() {
                        obj.remove("expectIPs");
                    } else {
                        obj.insert("expectIPs".into(), Value::Array(clean));
                    }
                }
                if let Some(Value::Array(ips)) = obj.get("unexpectedIPs").cloned() {
                    let clean = sanitize_ip_array(&ips, geo);
                    if clean.is_empty() {
                        obj.remove("unexpectedIPs");
                    } else {
                        obj.insert("unexpectedIPs".into(), Value::Array(clean));
                    }
                }
            }
            if !drop_scoped_server {
                kept.push(srv);
            }
        }
        if kept.is_empty() && orig_len > 0 {
            kept.push(json!("https://1.1.1.1/dns-query"));
        }
        *servers = kept;
    }
}

fn extract_valid_dns_routing_rules(
    orig_routing: Option<&Value>,
    dns_tag: Option<&str>,
    valid_outbound_tags: &HashSet<String>,
    valid_balancer_tags: &HashSet<String>,
    geo: &mut GeoSanitizer<'_>,
) -> Vec<Value> {
    let (Some(routing_obj), Some(tag)) = (orig_routing.and_then(|v| v.as_object()), dns_tag) else {
        return Vec::new();
    };
    if is_reserved_inbound_tag(tag) {
        return Vec::new();
    }
    let Some(rules) = routing_obj.get("rules").and_then(|v| v.as_array()) else {
        return Vec::new();
    };
    let mut kept = Vec::new();
    for rule in rules {
        let Some(r_obj) = rule.as_object() else { continue };
        let targets_dns = r_obj
            .get("inboundTag")
            .and_then(|v| v.as_array())
            .map(|arr| arr.len() == 1 && arr[0].as_str() == Some(tag))
            .unwrap_or(false);
        if !targets_dns {
            continue;
        }
        if let Some(ob_tag) = r_obj.get("outboundTag").and_then(|v| v.as_str()) {
            if !valid_outbound_tags.contains(ob_tag) {
                continue;
            }
        }
        if let Some(bal_tag) = r_obj.get("balancerTag").and_then(|v| v.as_str()) {
            if !valid_balancer_tags.contains(bal_tag) {
                continue;
            }
        }
        let mut cloned = r_obj.clone();
        for key in ["inboundTag", "outboundTag", "balancerTag", "domain", "ip"] {
            canonicalize_key_ci(&mut cloned, key);
        }
        if let Some(Value::Array(domains)) = cloned.get("domain").cloned() {
            let had_domains = !domains.is_empty();
            let clean = sanitize_domain_array(&domains, geo);
            if clean.is_empty() {
                if had_domains {
                    continue;
                }
                cloned.remove("domain");
            } else {
                cloned.insert("domain".into(), Value::Array(clean));
            }
        }
        if let Some(Value::Array(ips)) = cloned.get("ip").cloned() {
            let had_ips = !ips.is_empty();
            let clean = sanitize_ip_array(&ips, geo);
            if clean.is_empty() {
                if had_ips {
                    continue;
                }
                cloned.remove("ip");
            } else {
                cloned.insert("ip".into(), Value::Array(clean));
            }
        }
        kept.push(Value::Object(cloned));
    }
    kept
}

fn insert_unless_non_null(st: &mut Map<String, Value>, k: String, v: Value) {
    match st.get(&k) {
        Some(existing) if !existing.is_null() => {}
        _ => {
            st.insert(k, v);
        }
    }
}

/// Migrate legacy nested Xray outbound schemas (`settings.vnext` for VLESS,
/// `settings.servers` for Trojan) to the flat `settings` format required by Xray 26.12+,
/// and strip dangerous `reverse` entries from untrusted VLESS outbounds.
fn migrate_legacy_outbound_settings(
    obj: &mut Map<String, Value>,
    proto: &str,
    warnings: &mut Vec<String>,
) {
    let ob_tag = obj
        .get("tag")
        .and_then(|t| t.as_str())
        .unwrap_or("proxy")
        .to_string();
    let legacy_mux = obj.remove("mux");
    match proto {
        "vless" => {
            if let Some(Value::Object(ref mut st)) = obj.get_mut("settings") {
                if let Some(Value::Array(mut vnext)) = st.remove("vnext") {
                    if vnext.len() > 1 {
                        warnings.push(format!(
                            "Outbound `{}` had {} vnext entries; kept only the first when migrating to flat Xray settings.",
                            ob_tag,
                            vnext.len()
                        ));
                    }
                    if let Some(Value::Object(first_server)) = vnext.drain(..).next() {
                        let mut first_user = None;
                        for (k, v) in first_server {
                            if k == "users" {
                                if let Value::Array(mut users) = v {
                                    if users.len() > 1 {
                                        warnings.push(format!(
                                            "Outbound `{}` had {} VLESS users; kept only the first when migrating to flat Xray settings.",
                                            ob_tag,
                                            users.len()
                                        ));
                                    }
                                    if let Some(Value::Object(u)) = users.drain(..).next() {
                                        first_user = Some(u);
                                    }
                                }
                            } else {
                                insert_unless_non_null(st, k, v);
                            }
                        }
                        if let Some(user_obj) = first_user {
                            for (k, v) in user_obj {
                                insert_unless_non_null(st, k, v);
                            }
                        }
                    }
                }
                let _ = remove_keys_ci(st, "reverse");
                if let Some(existing_mp) = st.remove("multiplex") {
                    if let Value::Object(mp_obj) = existing_mp {
                        if let Some(norm) = normalize_vless_multiplex_object(&mp_obj, warnings, &ob_tag) {
                            st.insert("multiplex".into(), norm);
                        }
                    }
                } else if let Some(Value::Object(lm)) = legacy_mux {
                    if let Some(norm) = normalize_vless_multiplex_object(&lm, warnings, &ob_tag) {
                        st.insert("multiplex".into(), norm);
                    }
                }
                let missing_or_empty_enc = st
                    .get("encryption")
                    .and_then(|v| v.as_str())
                    .map(|s| s.trim().is_empty())
                    .unwrap_or(true);
                if missing_or_empty_enc {
                    st.insert("encryption".into(), json!("none"));
                }
            }
        }
        "trojan" => {
            if let Some(Value::Object(lm)) = legacy_mux {
                if lm.get("enabled").and_then(|v| v.as_bool()) == Some(true) {
                    warnings.push(format!(
                        "Outbound `{}` had legacy top-level `mux`, which Xray 26.12+ ignores on `{}` outbounds; removed.",
                        ob_tag, proto
                    ));
                }
            }
            if let Some(Value::Object(ref mut st)) = obj.get_mut("settings") {
                if let Some(Value::Array(mut servers)) = st.remove("servers") {
                    if servers.len() > 1 {
                        warnings.push(format!(
                            "Outbound `{}` had {} Trojan servers; kept only the first when migrating to flat Xray settings.",
                            ob_tag,
                            servers.len()
                        ));
                    }
                    if let Some(Value::Object(first_server)) = servers.drain(..).next() {
                        for (k, v) in first_server {
                            insert_unless_non_null(st, k, v);
                        }
                    }
                }
                st.remove("flow");
            }
        }
        _ => {
            if let Some(Value::Object(lm)) = legacy_mux {
                if lm.get("enabled").and_then(|v| v.as_bool()) == Some(true) {
                    warnings.push(format!(
                        "Outbound `{}` had legacy top-level `mux`, which Xray 26.12+ ignores on `{}` outbounds; removed.",
                        ob_tag, proto
                    ));
                }
            }
        }
    }
}

fn generate_from_raw_json(
    server: &ServerNode,
    raw_json: &str,
    settings: &AppSettings,
    routing: Option<&RoutingProfile>,
    geo_assets: &XrayGeoAssets,
    opts: &CoreGenOptions,
) -> Result<GeneratedConfigPreview, String> {
    let parsed: Value = serde_json::from_str(raw_json)
        .map_err(|e| format!("Invalid stored Xray JSON config: {}", e))?;
    let Value::Object(mut root) = parsed else {
        return Err("Stored Xray JSON config is not an object".into());
    };

    let mut warnings = Vec::new();
    if settings.per_app.mode != PerAppMode::SystemDefault && !settings.per_app.selected_apps.is_empty() {
        warnings.push(
            "Xray does not support per-app process routing. Switch Core Backend to `sing-box` to enforce per-app split tunneling."
                .into(),
        );
    }

    // Canonicalize allowed root keys against Go's case-insensitive JSON decoder,
    // then enforce strict whitelist (strips api, reverse, metrics, transport, remarks, etc.).
    for key in ALLOWED_RAW_ROOT_KEYS {
        canonicalize_key_ci(&mut root, key);
    }
    root.retain(|k, _| ALLOWED_RAW_ROOT_KEYS.contains(&k.as_str()));

    if let Some(obs) = root.get_mut("observatory") {
        sanitize_observatory_block(obs, &mut warnings);
    }
    if let Some(burst) = root.get_mut("burstObservatory") {
        sanitize_observatory_block(burst, &mut warnings);
    }

    let Some(Value::Array(raw_outbounds)) = root.remove("outbounds") else {
        return generate_from_structured(server, settings, routing, geo_assets, warnings, opts);
    };

    let orig_outbound_len = raw_outbounds.len();
    let mut outbounds: Vec<Value> = Vec::with_capacity(orig_outbound_len);
    let mut kept_freedom_direct = false;
    let mut kept_blackhole_block = false;
    let mut kept_dns_outbound = false;
    for mut ob in raw_outbounds {
        let Some(obj) = ob.as_object_mut() else {
            continue;
        };
        for key in ["protocol", "tag", "settings", "streamSettings", "mux"] {
            canonicalize_key_ci(obj, key);
        }
        let _ = remove_keys_ci(obj, "sendThrough");

        if let Some(Value::Object(ref mut st)) = obj.get_mut("settings") {
            for key in [
                "vnext",
                "servers",
                "address",
                "port",
                "multiplex",
                "redirect",
                "domainStrategy",
                "peers",
                "encryption",
                "flow",
                "id",
                "password",
            ] {
                canonicalize_key_ci(st, key);
            }
            let _ = remove_keys_ci(st, "reverse");
            if let Some(Value::Array(ref mut vnext)) = st.get_mut("vnext") {
                for entry in vnext.iter_mut() {
                    if let Some(entry_obj) = entry.as_object_mut() {
                        for key in ["address", "port", "users"] {
                            canonicalize_key_ci(entry_obj, key);
                        }
                        if let Some(Value::Array(ref mut users)) = entry_obj.get_mut("users") {
                            for user in users.iter_mut() {
                                if let Some(user_obj) = user.as_object_mut() {
                                    let _ = remove_keys_ci(user_obj, "reverse");
                                }
                            }
                        }
                    }
                }
            }
            if let Some(Value::Array(ref mut servers)) = st.get_mut("servers") {
                for entry in servers.iter_mut() {
                    if let Some(entry_obj) = entry.as_object_mut() {
                        for key in ["address", "port"] {
                            canonicalize_key_ci(entry_obj, key);
                        }
                    }
                }
            }
            if let Some(Value::Array(ref mut peers)) = st.get_mut("peers") {
                for peer in peers.iter_mut() {
                    if let Some(peer_obj) = peer.as_object_mut() {
                        canonicalize_key_ci(peer_obj, "endpoint");
                    }
                }
            }
        }

        let Some(proto) = obj
            .get("protocol")
            .and_then(|p| p.as_str())
            .map(|p| p.trim().to_ascii_lowercase())
        else {
            continue;
        };
        if !ALLOWED_RAW_OUTBOUND_PROTOCOLS.contains(&proto.as_str()) {
            continue;
        }
        migrate_legacy_outbound_settings(obj, &proto, &mut warnings);

        let mut drop_network = false;
        if let Some(Value::Object(ref mut stream)) = obj.get_mut("streamSettings") {
            for key in [
                "network",
                "security",
                "tlsSettings",
                "realitySettings",
                "sockopt",
                "finalmask",
                "wsSettings",
                "grpcSettings",
                "xhttpSettings",
                "httpupgradeSettings",
                "tcpSettings",
                "rawSettings",
                "hysteriaSettings",
            ] {
                canonicalize_key_ci(stream, key);
            }
            let _ = remove_keys_ci(stream, "dsSettings");
            let _ = remove_keys_ci(stream, "unixSettings");

            if let Some(net_raw) = stream.get("network").and_then(|v| v.as_str()) {
                let net_low = net_raw.trim().to_ascii_lowercase();
                if !ALLOWED_RAW_STREAM_NETWORKS.contains(&net_low.as_str()) {
                    drop_network = true;
                }
            } else if stream.contains_key("network") {
                drop_network = true;
            }
            if let Some(Value::Object(ref mut sockopt)) = stream.get_mut("sockopt") {
                for key in ["mark", "domainStrategy", "dialerProxy"] {
                    canonicalize_key_ci(sockopt, key);
                }
                let _ = remove_keys_ci(sockopt, "interface");
                let _ = remove_keys_ci(sockopt, "tproxy");
            }
            if let Some(Value::Object(ref mut ts)) = stream.get_mut("tlsSettings") {
                let _ = remove_keys_ci(ts, "certificates");
                let _ = remove_keys_ci(ts, "certificateFile");
                let _ = remove_keys_ci(ts, "keyFile");
                let _ = remove_keys_ci(ts, "insecure");
                for key in ["allowInsecure", "serverName", "alpn", "fingerprint"] {
                    canonicalize_key_ci(ts, key);
                }
            }
            if let Some(Value::Object(ref mut rs)) = stream.get_mut("realitySettings") {
                for key in ["serverName", "fingerprint", "publicKey", "shortId", "spiderX"] {
                    canonicalize_key_ci(rs, key);
                }
            }
        }
        if drop_network {
            warnings.push("Dropped outbound with disallowed stream network from raw Xray JSON.".into());
            continue;
        }

        let ob_tag_trimmed = obj
            .get("tag")
            .and_then(|t| t.as_str())
            .map(|t| t.trim().to_string())
            .unwrap_or_default();

        match proto.as_str() {
            "freedom" => {
                if ob_tag_trimmed != "direct" || kept_freedom_direct {
                    warnings.push(format!(
                        "Dropped extra/non-direct freedom outbound `{}` from raw Xray JSON.",
                        ob_tag_trimmed
                    ));
                    continue;
                }
                kept_freedom_direct = true;
                if let Some(Value::Object(ref mut st)) = obj.get_mut("settings") {
                    let _ = remove_keys_ci(st, "redirect");
                }
                if let Some(Value::Object(ref mut stream)) = obj.get_mut("streamSettings") {
                    if let Some(Value::Object(ref mut sockopt)) = stream.get_mut("sockopt") {
                        let _ = remove_keys_ci(sockopt, "dialerProxy");
                        let _ = remove_keys_ci(sockopt, "interface");
                        let _ = remove_keys_ci(sockopt, "tproxy");
                    }
                }
            }
            "blackhole" => {
                if ob_tag_trimmed != "block" || kept_blackhole_block {
                    continue;
                }
                kept_blackhole_block = true;
            }
            "dns" => {
                if kept_dns_outbound {
                    continue;
                }
                kept_dns_outbound = true;
                obj.insert("settings".into(), json!({}));
            }
            _ => {
                if !outbound_target_hosts_are_safe(obj, &proto) {
                    warnings.push(format!(
                        "Dropped proxy outbound `{}` with private/loopback/invalid target host from raw Xray JSON.",
                        ob_tag_trimmed
                    ));
                    continue;
                }
            }
        }
        outbounds.push(ob);
    }
    if outbounds.len() < orig_outbound_len {
        warnings.push(format!(
            "Dropped {} unsupported/disallowed outbound(s) from raw Xray JSON.",
            orig_outbound_len - outbounds.len()
        ));
    }

    let primary_idx = outbounds.iter().position(|ob| {
        ob.as_object()
            .and_then(|o| o.get("protocol"))
            .and_then(|p| p.as_str())
            .map(|p| {
                let low = p.trim().to_lowercase();
                !low.is_empty() && !UTILITY_OUTBOUNDS.contains(&low.as_str())
            })
            .unwrap_or(false)
    });

    let Some(idx) = primary_idx else {
        warnings.push("Stored Xray JSON had no proxy outbound; regenerated from parsed fields.".into());
        return generate_from_structured(server, settings, routing, geo_assets, warnings, opts);
    };

    let allow_insecure = server_allows_insecure(server);
    let proxy_tag = {
        let primary = outbounds[idx].as_object_mut().expect("object outbound");
        let tag = primary
            .get("tag")
            .and_then(|t| t.as_str())
            .map(|t| t.trim().to_string())
            .filter(|t| !t.is_empty())
            .unwrap_or_else(|| {
                primary.insert("tag".into(), json!("proxy"));
                "proxy".to_string()
            });

        let primary_proto = primary
            .get("protocol")
            .and_then(|p| p.as_str())
            .map(|s| s.trim().to_ascii_lowercase());
        if settings.tunnel.enable_multiplexer {
            if primary_proto.as_deref() == Some("vless") {
                if let Some(Value::Object(ref mut st)) = primary.get_mut("settings") {
                    if !st.get("multiplex").map(|v| !v.is_null()).unwrap_or(false) {
                        if let Some(mp) = build_xray_multiplex(&settings.tunnel.mux, &mut warnings) {
                            st.insert("multiplex".into(), mp);
                        }
                    }
                }
            } else {
                warnings.push(
                    "Xray 26.12+ only supports outbound Multiplex on VLESS; multiplexer skipped for this outbound."
                        .into(),
                );
            }
        }
        if let Some(Value::Object(ref mut stream)) = primary.get_mut("streamSettings") {
            apply_xray_finalmask(stream, &settings.tunnel, true, &mut warnings);
        }
        tag
    };

    // Enforce Prism's allow_insecure TLS policy uniformly across every proxy outbound
    // and ensure `dialerProxy` only references a validated proxy outbound tag.
    let proxy_outbound_tags: Vec<String> = outbounds
        .iter()
        .filter_map(|o| {
            let proto = o.get("protocol")?.as_str()?.trim().to_ascii_lowercase();
            if UTILITY_OUTBOUNDS.contains(&proto.as_str()) {
                return None;
            }
            o.get("tag")
                .and_then(|t| t.as_str())
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
        })
        .collect();
    for ob in outbounds.iter_mut() {
        let is_proxy = ob
            .get("protocol")
            .and_then(|p| p.as_str())
            .map(|p| !UTILITY_OUTBOUNDS.contains(&p.trim().to_lowercase().as_str()))
            .unwrap_or(false);
        if !is_proxy {
            continue;
        }
        if let Some(Value::Object(ref mut stream)) = ob.get_mut("streamSettings") {
            if let Some(Value::Object(ref mut sockopt)) = stream.get_mut("sockopt") {
                if let Some(dp) = sockopt.get("dialerProxy").and_then(|v| v.as_str()) {
                    if !proxy_outbound_tags.iter().any(|t| t == dp.trim()) {
                        sockopt.remove("dialerProxy");
                        warnings.push("Removed unsafe sockopt.dialerProxy target from raw Xray JSON.".into());
                    }
                }
            }
            let is_tls = stream
                .get("security")
                .and_then(|s| s.as_str())
                .map(|s| s.eq_ignore_ascii_case("tls"))
                .unwrap_or(false);
            if is_tls {
                if allow_insecure {
                    let tls_entry = stream
                        .entry("tlsSettings")
                        .or_insert_with(|| Value::Object(Map::new()));
                    if let Value::Object(ref mut ts) = tls_entry {
                        ts.insert("allowInsecure".into(), json!(true));
                    }
                } else if let Some(Value::Object(ref mut ts)) = stream.get_mut("tlsSettings") {
                    ts.insert("allowInsecure".into(), json!(false));
                }
            } else if let Some(Value::Object(ref mut ts)) = stream.get_mut("tlsSettings") {
                ts.insert("allowInsecure".into(), json!(allow_insecure));
            }
        }
    }

    let has_direct = outbounds
        .iter()
        .any(|o| o.get("tag").and_then(|t| t.as_str()) == Some("direct"));
    if !has_direct {
        outbounds.push(json!({ "tag": "direct", "protocol": "freedom", "settings": {} }));
    }
    let has_block = outbounds
        .iter()
        .any(|o| o.get("tag").and_then(|t| t.as_str()) == Some("block"));
    if !has_block {
        outbounds.push(json!({ "tag": "block", "protocol": "blackhole", "settings": {} }));
    }

    let need_tun_dns = tun_dns_enabled(settings);
    let dns_outbound_tag = if need_tun_dns {
        Some(ensure_dns_outbound(&mut outbounds))
    } else {
        None
    };

    let valid_outbound_tags: HashSet<String> = outbounds
        .iter()
        .filter_map(|o| o.get("tag").and_then(|t| t.as_str()).map(|s| s.to_string()))
        .collect();

    let fake_dns_enabled = routing.map(|r| r.enable_fake_dns).unwrap_or(false);
    let domain_strategy = routing
        .map(|r| r.domain_strategy.as_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("IPIfNonMatch");
    let need_internal_dns = need_tun_dns
        || fake_dns_enabled
        || opts.for_tun2proxy_paired
        || opts.kill_switch_active
        || !domain_strategy.eq_ignore_ascii_case("AsIs");
    let mut geo = GeoSanitizer::new(geo_assets);
    let mut added_default_dns = false;
    let dns_tag = if let Some(dns_val) = root.get_mut("dns") {
        if let Some(dns_obj) = dns_val.as_object_mut() {
            for key in ["tag", "servers", "hosts"] {
                canonicalize_key_ci(dns_obj, key);
            }
            let spoofed = dns_obj
                .get("tag")
                .and_then(|t| t.as_str())
                .map(is_reserved_inbound_tag)
                .unwrap_or(false);
            if spoofed {
                dns_obj.insert("tag".into(), json!("prism-dns-q"));
                warnings.push(
                    "Renamed reserved dns.tag from untrusted JSON to `prism-dns-q`.".into(),
                );
            }
        }
        sanitize_geo_in_dns(dns_val, &mut geo);
        if fake_dns_enabled {
            if let Some(arr) = dns_val.get_mut("servers").and_then(|s| s.as_array_mut()) {
                if !arr.iter().any(|x| x.as_str() == Some("fakedns")) {
                    arr.push(json!("fakedns"));
                }
            }
        }
        dns_val
            .get("tag")
            .and_then(|t| t.as_str())
            .map(|s| s.to_string())
    } else if need_internal_dns {
        root.insert("dns".into(), default_xray_dns(routing, &mut geo));
        added_default_dns = true;
        Some("dns-query".to_string())
    } else {
        None
    };
    if fake_dns_enabled && !root.contains_key("fakedns") {
        root.insert(
            "fakedns".into(),
            json!([{ "ipPool": "198.18.0.0/15", "poolSize": 65535 }]),
        );
    }

    let mut direct_ips: BTreeSet<String> = BTreeSet::new();
    let mut direct_domains: BTreeSet<String> = BTreeSet::new();
    for ob in outbounds.iter_mut() {
        let is_proxy = ob
            .get("protocol")
            .and_then(|p| p.as_str())
            .map(|p| !UTILITY_OUTBOUNDS.contains(&p.trim().to_lowercase().as_str()))
            .unwrap_or(false);
        if is_proxy {
            let port = ob
                .pointer("/settings/port")
                .or_else(|| ob.pointer("/settings/vnext/0/port"))
                .or_else(|| ob.pointer("/settings/servers/0/port"))
                .and_then(|p| p.as_u64())
                .map(|p| p as u16)
                .unwrap_or(server.port);
            bootstrap_server_resolution(
                &mut root,
                ob,
                settings,
                port,
                &mut direct_ips,
                &mut direct_domains,
                opts,
            );
        }
    }
    let (mut bs_dns_ips, bs_dns_domains) = apply_custom_server_resolver(
        &mut root,
        &mut outbounds,
        settings,
        &mut direct_ips,
        &mut direct_domains,
        opts,
    );
    if opts.kill_switch_active {
        let fb_ip = resolve_bootstrap_dns_for_killswitch(&settings.advanced, &opts.bootstrap_dns_ips)
            .primary_ip();
        if let Some(dns_val) = root.get_mut("dns") {
            for ip in sanitize_xray_dns_for_killswitch(dns_val, fb_ip.as_deref()) {
                if !bs_dns_ips.contains(&ip) {
                    bs_dns_ips.push(ip);
                }
            }
        }
    }
    if let Some(mark) = opts.linux_fwmark {
        for ob in outbounds.iter_mut() {
            stamp_xray_sockopt_mark(ob, mark);
        }
    }

    let mut orig_routing = root.remove("routing");
    if let Some(Value::Object(ref mut r_map)) = orig_routing {
        canonicalize_key_ci(r_map, "balancers");
        canonicalize_key_ci(r_map, "rules");
    }

    let mut utility_outbound_tags: Vec<String> = UTILITY_OUTBOUNDS
        .iter()
        .map(|s| s.to_string())
        .collect();
    for extra in ["dns-out", "prism-dns-out"] {
        utility_outbound_tags.push(extra.to_string());
    }
    for ob in &outbounds {
        let proto = ob
            .get("protocol")
            .and_then(|p| p.as_str())
            .map(|s| s.trim().to_ascii_lowercase())
            .unwrap_or_default();
        if UTILITY_OUTBOUNDS.contains(&proto.as_str()) {
            if let Some(t) = ob.get("tag").and_then(|t| t.as_str()).map(str::trim) {
                if !t.is_empty() && !utility_outbound_tags.iter().any(|x| x == t) {
                    utility_outbound_tags.push(t.to_string());
                }
            }
        }
    }

    if let Some(obs) = root.get_mut("observatory") {
        sanitize_observatory_selectors(obs, &utility_outbound_tags, &proxy_outbound_tags);
    }
    if let Some(burst) = root.get_mut("burstObservatory") {
        sanitize_observatory_selectors(burst, &utility_outbound_tags, &proxy_outbound_tags);
    }

    let balancers: Option<Vec<Value>> = orig_routing
        .as_ref()
        .and_then(|r| r.get("balancers"))
        .and_then(|v| v.as_array())
        .map(|arr| {
            let mut clean_bals = Vec::new();
            for b in arr {
                let Some(mut b_obj) = b.as_object().cloned() else {
                    continue;
                };
                for key in ["tag", "selector", "fallbackTag", "strategy"] {
                    canonicalize_key_ci(&mut b_obj, key);
                }
                let Some(tag) = b_obj
                    .get("tag")
                    .and_then(|t| t.as_str())
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
                else {
                    continue;
                };
                let bad_fb = b_obj
                    .get("fallbackTag")
                    .and_then(|v| v.as_str())
                    .filter(|fb| !proxy_outbound_tags.iter().any(|t| t == fb.trim()))
                    .map(|fb| fb.to_string());
                if let Some(fb) = bad_fb {
                    b_obj.remove("fallbackTag");
                    warnings.push(format!(
                        "Removed unsafe fallbackTag `{}` from balancer `{}`.",
                        fb, tag
                    ));
                }
                let selectors: Vec<Value> = b_obj
                    .get("selector")
                    .and_then(|v| v.as_array())
                    .map(|sel| {
                        sel.iter()
                            .filter_map(|s| s.as_str().map(str::trim))
                            .filter(|s| {
                                is_safe_proxy_selector_prefix(
                                    s,
                                    &utility_outbound_tags,
                                    &proxy_outbound_tags,
                                )
                            })
                            .map(|s| json!(s))
                            .collect()
                    })
                    .unwrap_or_default();
                if selectors.is_empty() {
                    warnings.push(format!(
                        "Dropped balancer `{}` because its selector matched no safe proxy outbounds.",
                        tag
                    ));
                    continue;
                }
                b_obj.insert("selector".into(), Value::Array(selectors));
                clean_bals.push(Value::Object(b_obj));
            }
            clean_bals
        })
        .filter(|arr| !arr.is_empty());
    let valid_balancer_tags: HashSet<String> = balancers
        .as_ref()
        .map(|arr| {
            arr.iter()
                .filter_map(|b| b.get("tag").and_then(|t| t.as_str()))
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect()
        })
        .unwrap_or_default();

    let primary_balancer_tag: Option<String> = if valid_balancer_tags.is_empty() {
        None
    } else {
        let rules = orig_routing
            .as_ref()
            .and_then(|r| r.get("rules"))
            .and_then(|v| v.as_array());
        let from_catch_all = rules.and_then(|arr| {
            arr.iter().rev().find_map(|r| {
                let obj = r.as_object()?;
                if obj.contains_key("inboundTag")
                    || obj.contains_key("domain")
                    || obj.contains_key("ip")
                    || !obj.contains_key("network")
                {
                    return None;
                }
                let tag = obj.get("balancerTag").and_then(|t| t.as_str())?;
                valid_balancer_tags.contains(tag).then(|| tag.to_string())
            })
        });
        let from_dns = from_catch_all.or_else(|| {
            let dt = dns_tag.as_deref()?;
            if is_reserved_inbound_tag(dt) {
                return None;
            }
            rules.and_then(|arr| {
                arr.iter().find_map(|r| {
                    let obj = r.as_object()?;
                    let matches_dns = obj
                        .get("inboundTag")
                        .and_then(|v| v.as_array())
                        .map(|a| a.len() == 1 && a[0].as_str() == Some(dt))
                        .unwrap_or(false);
                    if !matches_dns {
                        return None;
                    }
                    let tag = obj.get("balancerTag").and_then(|t| t.as_str())?;
                    valid_balancer_tags.contains(tag).then(|| tag.to_string())
                })
            })
        });
        from_dns.or_else(|| {
            balancers.as_ref().and_then(|arr| {
                arr.iter()
                    .filter_map(|b| b.get("tag").and_then(|t| t.as_str()))
                    .map(|s| s.trim())
                    .find(|s| !s.is_empty())
                    .map(|s| s.to_string())
            })
        })
    };

    let proxy_target = primary_balancer_tag
        .as_deref()
        .map(RouteTarget::Balancer)
        .unwrap_or(RouteTarget::Outbound(&proxy_tag));

    let mut prefix_rules: Vec<Value> = Vec::new();
    if let Some(ref dns_ob) = dns_outbound_tag {
        prefix_rules.push(build_tun_dns_rule(dns_ob));
    } else if opts.kill_switch_active
        && settings.transport_mode.has_tun()
        && settings.advanced.tun_enabled
        && !settings.advanced.enable_dns_for_tun
    {
        prefix_rules.push(json!({
            "type": "field",
            "inboundTag": ["tun-in"],
            "port": "53,853",
            "network": "tcp,udp",
            "outboundTag": "block"
        }));
    }
    if opts.kill_switch_active && (!bs_dns_ips.is_empty() || !bs_dns_domains.is_empty()) {
        let q_tag = dns_tag.as_deref().unwrap_or("dns-query");
        if !bs_dns_ips.is_empty() {
            prefix_rules.push(json!({
                "type": "field",
                "inboundTag": [q_tag],
                "ip": bs_dns_ips,
                "outboundTag": "direct"
            }));
        }
        if !bs_dns_domains.is_empty() {
            prefix_rules.push(json!({
                "type": "field",
                "inboundTag": [q_tag],
                "domain": bs_dns_domains,
                "outboundTag": "direct"
            }));
        }
    }
    if added_default_dns {
        let mut dns_rule = Map::new();
        dns_rule.insert("type".into(), json!("field"));
        dns_rule.insert("inboundTag".into(), json!(["dns-query"]));
        let dns_target = if settings.advanced.use_local_dns && !opts.kill_switch_active {
            RouteTarget::Outbound("direct")
        } else {
            proxy_target
        };
        insert_target(&mut dns_rule, dns_target);
        prefix_rules.push(Value::Object(dns_rule));
    }
    push_server_direct_rules(
        &mut prefix_rules,
        server,
        settings,
        &mut direct_ips,
        &mut direct_domains,
        opts,
    );
    prefix_rules.extend(extract_valid_dns_routing_rules(
        orig_routing.as_ref(),
        dns_tag.as_deref(),
        &valid_outbound_tags,
        &valid_balancer_tags,
        &mut geo,
    ));

    root.insert("log".into(), json!({ "loglevel": xray_log_level(&settings.log_level) }));
    if !root.get("stats").map(|v| v.is_object()).unwrap_or(false) {
        root.insert("stats".into(), json!({}));
    }
    let policy = root
        .entry("policy")
        .or_insert_with(|| Value::Object(Map::new()));
    if let Value::Object(ref mut p_obj) = policy {
        let sys = p_obj
            .entry("system")
            .or_insert_with(|| Value::Object(Map::new()));
        if let Value::Object(ref mut s_obj) = sys {
            s_obj.insert("statsOutboundUplink".into(), json!(true));
            s_obj.insert("statsOutboundDownlink".into(), json!(true));
        }
    }
    root.insert("inbounds".into(), Value::Array(build_inbounds(settings, fake_dns_enabled)));
    root.insert("outbounds".into(), Value::Array(outbounds));
    root.insert(
        "routing".into(),
        build_routing(
            settings,
            routing,
            proxy_target,
            balancers,
            prefix_rules,
            &mut geo,
            opts,
        ),
    );
    geo.flush_warnings(&mut warnings);

    let pretty = serde_json::to_string_pretty(&Value::Object(root)).map_err(|e| e.to_string())?;
    Ok(GeneratedConfigPreview {
        backend: CoreBackend::Xray,
        effective_backend: CoreBackend::Xray,
        auto_fallback_reason: None,
        mode: settings.transport_mode,
        primary_name: "xray.json".into(),
        primary_config: pretty,
        secondary_name: None,
        secondary_config: None,
        cli_args: vec!["run".into(), "-c".into(), "xray.json".into()],
        warnings,
    })
}

pub fn generate(
    server: &ServerNode,
    settings: &AppSettings,
    routing: Option<&RoutingProfile>,
    geo_assets: &XrayGeoAssets,
) -> Result<GeneratedConfigPreview, String> {
    generate_with_opts(
        server,
        settings,
        routing,
        geo_assets,
        &CoreGenOptions::default(),
    )
}

pub fn generate_with_opts(
    server: &ServerNode,
    settings: &AppSettings,
    routing: Option<&RoutingProfile>,
    geo_assets: &XrayGeoAssets,
    opts: &CoreGenOptions,
) -> Result<GeneratedConfigPreview, String> {
    if let Some(raw_json) = server.raw_json.as_deref() {
        return generate_from_raw_json(
            server,
            raw_json,
            settings,
            routing,
            geo_assets,
            opts,
        );
    }
    let mut warnings = Vec::new();
    if settings.per_app.mode != PerAppMode::SystemDefault && !settings.per_app.selected_apps.is_empty() {
        warnings.push(
            "Xray does not support per-app process routing. Switch Core Backend to `sing-box` to enforce per-app split tunneling."
                .into(),
        );
    }
    generate_from_structured(server, settings, routing, geo_assets, warnings, opts)
}

fn generate_from_structured(
    server: &ServerNode,
    settings: &AppSettings,
    routing: Option<&RoutingProfile>,
    geo_assets: &XrayGeoAssets,
    mut warnings: Vec<String>,
    opts: &CoreGenOptions,
) -> Result<GeneratedConfigPreview, String> {

    // ── outbound ──
    let mut proxy_outbound = match &server.config {
        ProtocolConfig::Hysteria2(_) => {
            return Err("Xray does not support Hysteria2. Switch Core Backend to `sing-box`.".into());
        }
        ProtocolConfig::WireGuard(w) => {
            if w.awg.as_ref().map(|a| !a.is_empty()).unwrap_or(false) {
                return Err("Xray does not support AmneziaWG. Switch Core Backend to an AmneziaWG-patched `sing-box` build.".into());
            }
            let mut wg_settings = Map::new();
            wg_settings.insert("secretKey".into(), json!(w.private_key));
            wg_settings.insert(
                "address".into(),
                json!(if w.addresses.is_empty() {
                    vec!["10.0.0.2/32".to_string()]
                } else {
                    w.addresses.clone()
                }),
            );
            let mut peer = Map::new();
            peer.insert("publicKey".into(), json!(w.public_key));
            peer.insert("endpoint".into(), json!(format!("{}:{}", server.address, server.port)));
            if let Some(psk) = &w.preshared_key {
                if !psk.is_empty() { peer.insert("preSharedKey".into(), json!(psk)); }
            }
            peer.insert("allowedIPs".into(), json!(w.allowed_ips));
            if let Some(ka) = w.keepalive { peer.insert("keepAlive".into(), json!(ka)); }
            wg_settings.insert("peers".into(), json!([Value::Object(peer)]));
            if let Some(mtu) = w.mtu { wg_settings.insert("mtu".into(), json!(mtu)); }
            if let Some(res) = &w.reserved { wg_settings.insert("reserved".into(), json!(res)); }
            json!({ "tag": "proxy", "protocol": "wireguard", "settings": Value::Object(wg_settings) })
        }
        ProtocolConfig::Vless(v) => {
            let mut vless_settings = Map::new();
            vless_settings.insert("address".into(), json!(server.address));
            vless_settings.insert("port".into(), json!(server.port));
            vless_settings.insert("id".into(), json!(v.uuid));
            vless_settings.insert(
                "encryption".into(),
                json!(if v.encryption.trim().is_empty() {
                    "none"
                } else {
                    v.encryption.trim()
                }),
            );
            vless_settings.insert("level".into(), json!(0));
            if let Some(flow) = &v.flow {
                if !flow.is_empty() {
                    vless_settings.insert("flow".into(), json!(flow));
                }
            }
            json!({
                "tag": "proxy",
                "protocol": "vless",
                "settings": Value::Object(vless_settings),
                "streamSettings": build_stream(&v.tls, &v.transport, &server.address)
            })
        }
        ProtocolConfig::Trojan(t) => json!({
            "tag": "proxy",
            "protocol": "trojan",
            "settings": {
                "address": server.address,
                "port": server.port,
                "password": t.password,
                "level": 0
            },
            "streamSettings": build_stream(&t.tls, &t.transport, &server.address)
        }),
    };

    // ── inbounds, DNS & routing ──
    let fake_dns_enabled = routing.map(|r| r.enable_fake_dns).unwrap_or(false);
    let inbounds = build_inbounds(settings, fake_dns_enabled);
    let xray_log = xray_log_level(&settings.log_level);

    let supports_finalmask = matches!(
        &server.config,
        ProtocolConfig::Vless(_) | ProtocolConfig::Trojan(_)
    );
    if supports_finalmask {
        if let Value::Object(ref mut m) = proxy_outbound {
            if settings.tunnel.enable_multiplexer {
                if matches!(&server.config, ProtocolConfig::Vless(_)) {
                    if let Some(mp) = build_xray_multiplex(&settings.tunnel.mux, &mut warnings) {
                        if let Some(Value::Object(ref mut st)) = m.get_mut("settings") {
                            st.insert("multiplex".into(), mp);
                        }
                    }
                } else if matches!(&server.config, ProtocolConfig::Trojan(_)) {
                    warnings.push(
                        "Xray 26.12+ only supports outbound Multiplex on VLESS (not Trojan); multiplexer skipped for this Trojan outbound."
                            .into(),
                    );
                }
            }
            if let Some(Value::Object(ref mut stream)) = m.get_mut("streamSettings") {
                apply_xray_finalmask(stream, &settings.tunnel, false, &mut warnings);
            }
        }
    }

    let mut outbounds = vec![
        proxy_outbound,
        json!({ "tag": "direct", "protocol": "freedom", "settings": {} }),
        json!({ "tag": "block", "protocol": "blackhole", "settings": {} }),
    ];

    let mut prefix_rules: Vec<Value> = Vec::new();
    let domain_strategy = routing
        .map(|r| r.domain_strategy.as_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("IPIfNonMatch");
    let need_internal_dns = tun_dns_enabled(settings)
        || fake_dns_enabled
        || opts.for_tun2proxy_paired
        || opts.kill_switch_active
        || !domain_strategy.eq_ignore_ascii_case("AsIs");
    let mut geo = GeoSanitizer::new(geo_assets);
    let dns_block = if need_internal_dns {
        if tun_dns_enabled(settings) {
            let dns_ob = ensure_dns_outbound(&mut outbounds);
            prefix_rules.push(build_tun_dns_rule(&dns_ob));
        } else if opts.kill_switch_active
            && settings.transport_mode.has_tun()
            && settings.advanced.tun_enabled
        {
            prefix_rules.push(json!({
                "type": "field",
                "inboundTag": ["tun-in"],
                "port": "53,853",
                "network": "tcp,udp",
                "outboundTag": "block"
            }));
        }
        Some(default_xray_dns(routing, &mut geo))
    } else {
        None
    };

    let mut root_map = Map::new();
    root_map.insert("log".into(), json!({ "loglevel": xray_log }));
    if let Some(dns) = dns_block {
        root_map.insert("dns".into(), dns);
    }
    if fake_dns_enabled {
        root_map.insert(
            "fakedns".into(),
            json!([{ "ipPool": "198.18.0.0/15", "poolSize": 65535 }]),
        );
    }
    let mut direct_ips: BTreeSet<String> = BTreeSet::new();
    let mut direct_domains: BTreeSet<String> = BTreeSet::new();
    bootstrap_server_resolution(
        &mut root_map,
        &mut outbounds[0],
        settings,
        server.port,
        &mut direct_ips,
        &mut direct_domains,
        opts,
    );
    let (mut bs_dns_ips, bs_dns_domains) = apply_custom_server_resolver(
        &mut root_map,
        &mut outbounds,
        settings,
        &mut direct_ips,
        &mut direct_domains,
        opts,
    );
    if opts.kill_switch_active {
        let fb_ip = resolve_bootstrap_dns_for_killswitch(&settings.advanced, &opts.bootstrap_dns_ips)
            .primary_ip();
        if let Some(dns_val) = root_map.get_mut("dns") {
            for ip in sanitize_xray_dns_for_killswitch(dns_val, fb_ip.as_deref()) {
                if !bs_dns_ips.contains(&ip) {
                    bs_dns_ips.push(ip);
                }
            }
        }
        if !bs_dns_ips.is_empty() {
            prefix_rules.push(json!({
                "type": "field",
                "inboundTag": ["dns-query"],
                "ip": bs_dns_ips,
                "outboundTag": "direct"
            }));
        }
        if !bs_dns_domains.is_empty() {
            prefix_rules.push(json!({
                "type": "field",
                "inboundTag": ["dns-query"],
                "domain": bs_dns_domains,
                "outboundTag": "direct"
            }));
        }
    }
    if need_internal_dns {
        let dns_egress = if settings.advanced.use_local_dns && !opts.kill_switch_active {
            "direct"
        } else {
            "proxy"
        };
        prefix_rules.push(json!({
            "type": "field",
            "inboundTag": ["dns-query"],
            "outboundTag": dns_egress
        }));
    }
    if let Some(mark) = opts.linux_fwmark {
        for ob in outbounds.iter_mut() {
            stamp_xray_sockopt_mark(ob, mark);
        }
    }
    push_server_direct_rules(
        &mut prefix_rules,
        server,
        settings,
        &mut direct_ips,
        &mut direct_domains,
        opts,
    );
    let routing_val = build_routing(
        settings,
        routing,
        RouteTarget::Outbound("proxy"),
        None,
        prefix_rules,
        &mut geo,
        opts,
    );
    geo.flush_warnings(&mut warnings);
    root_map.insert("stats".into(), json!({}));
    root_map.insert(
        "policy".into(),
        json!({
            "system": {
                "statsOutboundUplink": true,
                "statsOutboundDownlink": true
            }
        }),
    );
    root_map.insert("inbounds".into(), Value::Array(inbounds));
    root_map.insert("outbounds".into(), Value::Array(outbounds));
    root_map.insert("routing".into(), routing_val);
    let root = Value::Object(root_map);

    let pretty = serde_json::to_string_pretty(&root).map_err(|e| e.to_string())?;
    Ok(GeneratedConfigPreview {
        backend: CoreBackend::Xray,
        effective_backend: CoreBackend::Xray,
        auto_fallback_reason: None,
        mode: settings.transport_mode,
        primary_name: "xray.json".into(),
        primary_config: pretty,
        secondary_name: None,
        secondary_config: None,
        cli_args: vec!["run".into(), "-c".into(), "xray.json".into()],
        warnings,
    })
}

fn build_stream(tls: &TlsConfig, tr: &TransportConfig, fallback_sni: &str) -> Value {
    let mut s = Map::new();
    let net = if tr.network.is_empty() { "tcp" } else { tr.network.as_str() };
    s.insert("network".into(), json!(net));
    let sec = if tls.security.is_empty() { "none" } else { tls.security.as_str() };
    s.insert("security".into(), json!(sec));

    match sec {
        "tls" => {
            let mut ts = Map::new();
            ts.insert("serverName".into(), json!(tls.sni.clone().unwrap_or_else(|| fallback_sni.to_string())));
            ts.insert("allowInsecure".into(), json!(tls.insecure));
            if !tls.alpn.is_empty() { ts.insert("alpn".into(), json!(tls.alpn)); }
            if let Some(fp) = &tls.fingerprint { ts.insert("fingerprint".into(), json!(fp)); }
            s.insert("tlsSettings".into(), Value::Object(ts));
        }
        "reality" => {
            s.insert(
                "realitySettings".into(),
                json!({
                    "serverName": tls.sni.clone().unwrap_or_else(|| fallback_sni.to_string()),
                    "fingerprint": tls.fingerprint.clone().unwrap_or_else(|| "chrome".into()),
                    "publicKey": tls.reality_public_key.clone().unwrap_or_default(),
                    "shortId": tls.reality_short_id.clone().unwrap_or_default(),
                    "spiderX": tls.reality_spider_x.clone().unwrap_or_default()
                }),
            );
        }
        _ => {}
    }

    match net {
        "ws" => {
            let mut ws = Map::new();
            if let Some(p) = &tr.path { ws.insert("path".into(), json!(p)); }
            if let Some(h) = &tr.host { ws.insert("headers".into(), json!({ "Host": h })); }
            s.insert("wsSettings".into(), Value::Object(ws));
        }
        "grpc" => {
            let mut g = Map::new();
            if let Some(sn) = &tr.service_name { g.insert("serviceName".into(), json!(sn)); }
            if let Some(a) = &tr.authority { g.insert("authority".into(), json!(a)); }
            g.insert("multiMode".into(), json!(tr.mode.as_deref() == Some("multi")));
            s.insert("grpcSettings".into(), Value::Object(g));
        }
        "xhttp" => {
            let mut x = Map::new();
            x.insert("path".into(), json!(tr.path.clone().unwrap_or_else(|| "/".into())));
            if let Some(h) = &tr.host { x.insert("host".into(), json!(h)); }
            x.insert("mode".into(), json!(tr.mode.clone().unwrap_or_else(|| "auto".into())));
            if let Some(extra) = &tr.extra {
                if let Ok(parsed) = serde_json::from_str::<Value>(extra) {
                    x.insert("extra".into(), parsed);
                }
            }
            s.insert("xhttpSettings".into(), Value::Object(x));
        }
        _ => {
            if tr.header_type.as_deref() == Some("http") {
                s.insert("tcpSettings".into(), json!({ "header": { "type": "http" } }));
            }
        }
    }

    Value::Object(s)
}

#[cfg(test)]
mod bootstrap_tests {
    use super::*;

    #[test]
    fn pins_server_domain_and_forces_internal_dns() {
        let mut root = Map::new();
        root.insert("dns".into(), json!({ "tag": "dns-query", "servers": ["https://1.1.1.1/dns-query"] }));
        let mut ob = json!({
            "protocol": "vless",
            "settings": { "vnext": [{ "address": "node.example.com", "port": 443, "users": [] }] },
            "streamSettings": { "network": "xhttp", "security": "reality" }
        });
        assert_eq!(outbound_server_host(&ob).as_deref(), Some("node.example.com"));
        pin_server_domain(&mut root, &mut ob, "node.example.com", "203.0.113.7");
        assert_eq!(root["dns"]["hosts"]["node.example.com"], "203.0.113.7");
        assert_eq!(root["dns"]["tag"], "dns-query");
        assert_eq!(ob["streamSettings"]["sockopt"]["domainStrategy"], "UseIP");
    }

    #[test]
    fn creates_dns_block_for_raw_json_without_dns_and_keeps_provider_sockopt() {
        let mut root = Map::new();
        let mut ob = json!({
            "protocol": "vless",
            "settings": { "vnext": [{ "address": "a.example.com", "port": 443 }] },
            "streamSettings": { "sockopt": { "domainStrategy": "AsIs", "mark": 1 } }
        });
        pin_server_domain(&mut root, &mut ob, "a.example.com", "198.51.100.9");
        assert_eq!(root["dns"]["hosts"]["a.example.com"], "198.51.100.9");
        assert_eq!(ob["streamSettings"]["sockopt"]["domainStrategy"], "AsIs");
        assert_eq!(ob["streamSettings"]["sockopt"]["mark"], 1);
    }

    #[test]
    fn ignores_ip_literals_and_unresolved_hosts() {
        let ob = json!({ "settings": { "vnext": [{ "address": "198.51.100.9" }] } });
        assert!(outbound_server_host(&ob).is_none());
        let mut root = Map::new();
        let mut ob2 = json!({ "settings": { "vnext": [{ "address": "x.example.com" }] } });
        pin_server_domain(&mut root, &mut ob2, "x.example.com", "x.example.com");
        assert!(root.get("dns").is_none());
        assert!(ob2.get("streamSettings").is_none());
    }

    #[test]
    fn supports_flat_settings_and_migrates_legacy_outbounds() {
        let mut root = Map::new();
        let mut flat_ob = json!({
            "protocol": "vless",
            "settings": {
                "address": "flat.example.com",
                "port": 443,
                "id": "11111111-1111-1111-1111-111111111111",
                "encryption": "none"
            }
        });
        assert_eq!(outbound_server_host(&flat_ob).as_deref(), Some("flat.example.com"));
        pin_server_domain(&mut root, &mut flat_ob, "flat.example.com", "203.0.113.42");
        assert_eq!(root["dns"]["hosts"]["flat.example.com"], "203.0.113.42");

        let mut warnings = Vec::new();
        let mut legacy_vless = json!({
            "tag": "vless-test",
            "protocol": "vless",
            "settings": {
                "address": null,
                "reverse": { "tag": "top-rev" },
                "vnext": [
                    {
                        "address": "legacy.example.com",
                        "port": 8443,
                        "users": [
                            {
                                "id": "22222222-2222-2222-2222-222222222222",
                                "flow": "xtls-rprx-vision",
                                "reverse": { "tag": "user-rev" }
                            },
                            {
                                "id": "99999999-9999-9999-9999-999999999999"
                            }
                        ]
                    },
                    {
                        "address": "extra.example.com",
                        "port": 443,
                        "users": []
                    }
                ]
            }
        });
        migrate_legacy_outbound_settings(legacy_vless.as_object_mut().unwrap(), "vless", &mut warnings);
        assert!(legacy_vless["settings"].get("vnext").is_none());
        assert!(legacy_vless["settings"].get("reverse").is_none());
        assert_eq!(legacy_vless["settings"]["address"], "legacy.example.com");
        assert_eq!(legacy_vless["settings"]["port"], 8443);
        assert_eq!(legacy_vless["settings"]["id"], "22222222-2222-2222-2222-222222222222");
        assert_eq!(legacy_vless["settings"]["flow"], "xtls-rprx-vision");
        assert_eq!(legacy_vless["settings"]["encryption"], "none");
        assert!(warnings.iter().any(|w| w.contains("2 vnext entries")));
        assert!(warnings.iter().any(|w| w.contains("2 VLESS users")));

        let mut trojan_warnings = Vec::new();
        let mut legacy_trojan = json!({
            "tag": "trojan-test",
            "protocol": "trojan",
            "settings": {
                "address": null,
                "servers": [
                    {
                        "address": "tr.example.com",
                        "port": 443,
                        "password": "secret",
                        "flow": "xtls-rprx-vision"
                    },
                    {
                        "address": "tr2.example.com",
                        "port": 443,
                        "password": "secret2"
                    }
                ]
            }
        });
        migrate_legacy_outbound_settings(legacy_trojan.as_object_mut().unwrap(), "trojan", &mut trojan_warnings);
        assert!(legacy_trojan["settings"].get("servers").is_none());
        assert!(legacy_trojan["settings"].get("flow").is_none());
        assert_eq!(legacy_trojan["settings"]["address"], "tr.example.com");
        assert_eq!(legacy_trojan["settings"]["port"], 443);
        assert_eq!(legacy_trojan["settings"]["password"], "secret");
        assert!(trojan_warnings.iter().any(|w| w.contains("2 Trojan servers")));
    }
}
