//! Xray / sing-box JSON subscription & config object parser.

use super::*;
use serde_json::{Map, Value};
use std::collections::HashSet;

const UTILITY_OUTBOUNDS: &[&str] = &[
    "freedom",
    "blackhole",
    "dns",
    "direct",
    "block",
    "loopback",
    "selector",
    "urltest",
    "reject",
    "fragment",
];

const GENERIC_TAGS: &[&str] = &[
    "proxy",
    "out",
    "outbound",
    "main",
    "default",
    "vless",
    "trojan",
    "wireguard",
    "hysteria2",
];

/// Returns true when a JSON object represents a Happ routing profile rather than a proxy config.
pub fn is_happ_routing_object(obj: &Map<String, Value>) -> bool {
    if obj.contains_key("outbounds")
        || obj.contains_key("servers")
        || obj.contains_key("configs")
        || obj.contains_key("proxies")
    {
        return false;
    }
    obj.contains_key("DirectSites")
        || obj.contains_key("GlobalProxy")
        || obj.contains_key("RouteOrder")
        || obj.contains_key("BlockSites")
        || obj.contains_key("ProxySites")
}

pub fn parse_json_value(
    val: &Value,
    subscription_id: Option<&str>,
    out: &mut ParsedPayload,
    seen: &mut HashSet<String>,
) {
    match val {
        Value::Array(items) => {
            for item in items {
                match item {
                    Value::Object(obj) => {
                        if is_happ_routing_object(obj) {
                            if let Ok(s) = serde_json::to_string(item) {
                                out.routing_raw = Some(s);
                            }
                            continue;
                        }
                        match parse_config_object(obj, subscription_id) {
                            Ok(node) => {
                                if seen.insert(node.id.clone()) {
                                    out.servers.push(node);
                                }
                            }
                            Err(e) => {
                                out.errors.push(truncate_snippet(&e, 96));
                            }
                        }
                    }
                    Value::String(s) => {
                        let line = s.trim();
                        if line.contains("://") {
                            match parse_uri(line, subscription_id) {
                                Ok(node) => {
                                    if seen.insert(node.id.clone()) {
                                        out.servers.push(node);
                                    }
                                }
                                Err(e) => {
                                    out.errors.push(format!("{}: {}", truncate_snippet(line, 36), e));
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
        Value::Object(obj) => {
            if is_happ_routing_object(obj) {
                if let Ok(s) = serde_json::to_string(val) {
                    out.routing_raw = Some(s);
                }
                return;
            }
            for wrapper_key in ["servers", "configs", "proxies"] {
                if let Some(arr @ Value::Array(_)) = obj.get(wrapper_key) {
                    parse_json_value(arr, subscription_id, out, seen);
                    return;
                }
            }
            match parse_config_object(obj, subscription_id) {
                Ok(node) => {
                    if seen.insert(node.id.clone()) {
                        out.servers.push(node);
                    }
                }
                Err(e) => {
                    out.errors.push(truncate_snippet(&e, 96));
                }
            }
        }
        _ => {
            out.errors
                .push("[sub:invalid_json] Unsupported JSON root type".into());
        }
    }
}

fn non_empty_str<'a>(obj: &'a Map<String, Value>, keys: &[&str]) -> Option<&'a str> {
    for k in keys {
        if let Some(s) = obj.get(*k).and_then(|v| v.as_str()) {
            let t = s.trim();
            if !t.is_empty() {
                return Some(t);
            }
        }
    }
    None
}

fn parse_port_val(v: &Value) -> Option<u16> {
    if let Some(n) = v.as_u64() {
        return u16::try_from(n).ok().filter(|p| *p > 0);
    }
    if let Some(s) = v.as_str() {
        return s.trim().parse::<u16>().ok().filter(|p| *p > 0);
    }
    None
}

fn parse_u32_val(v: &Value) -> Option<u32> {
    v.as_u64()
        .and_then(|n| u32::try_from(n).ok())
        .or_else(|| v.as_str().and_then(|s| s.trim().parse::<u32>().ok()))
}

fn parse_string_vec(v: Option<&Value>) -> Vec<String> {
    match v {
        Some(Value::Array(arr)) => arr
            .iter()
            .filter_map(|x| x.as_str())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect(),
        Some(Value::String(s)) => split_csv(s),
        _ => Vec::new(),
    }
}

fn parse_endpoint(endpoint: &str) -> Result<(String, u16), String> {
    let ep = endpoint.trim();
    if let Some(rest) = ep.strip_prefix('[') {
        let end = rest.find(']').ok_or("unterminated IPv6 endpoint")?;
        let host = rest[..end].to_string();
        let port_str = rest[end + 1..].trim_start_matches(':');
        let port = port_str.parse::<u16>().map_err(|_| "invalid endpoint port")?;
        Ok((host, port))
    } else {
        let (h, p) = ep.rsplit_once(':').ok_or("endpoint missing port")?;
        let port = p.trim().parse::<u16>().map_err(|_| "invalid endpoint port")?;
        Ok((h.trim().to_string(), port))
    }
}

fn parse_reserved_val(v: Option<&Value>) -> Option<Vec<u8>> {
    match v {
        Some(Value::Array(arr)) => {
            let bytes: Option<Vec<u8>> = arr
                .iter()
                .map(|x| x.as_u64().and_then(|n| u8::try_from(n).ok()))
                .collect();
            bytes.filter(|b| b.len() == 3)
        }
        Some(Value::String(s)) => {
            let parts: Vec<&str> = s.split(',').map(|p| p.trim()).filter(|p| !p.is_empty()).collect();
            if parts.len() == 3 && parts.iter().all(|p| p.parse::<u8>().is_ok()) {
                return Some(parts.iter().map(|p| p.parse::<u8>().unwrap()).collect());
            }
            decode_base64_flexible(s).filter(|b| b.len() == 3)
        }
        _ => None,
    }
}

fn normalize_network(raw: &str) -> String {
    match raw.trim().to_lowercase().as_str() {
        "" | "tcp" | "raw" => "tcp".to_string(),
        "splithttp" | "xhttp" => "xhttp".to_string(),
        "websocket" | "ws" => "ws".to_string(),
        "gun" | "grpc" => "grpc".to_string(),
        other => other.to_string(),
    }
}

fn normalize_security(raw: &str) -> String {
    match raw.trim().to_lowercase().as_str() {
        "tls" | "xtls" => "tls".to_string(),
        "reality" => "reality".to_string(),
        "" | "none" => "none".to_string(),
        other => other.to_string(),
    }
}

fn extract_tls_and_transport(outbound: &Map<String, Value>, default_security: &str) -> (TlsConfig, TransportConfig) {
    let mut tls = TlsConfig {
        security: default_security.to_string(),
        ..TlsConfig::default()
    };
    let mut tr = TransportConfig {
        network: "tcp".to_string(),
        ..TransportConfig::default()
    };

    if let Some(stream) = outbound.get("streamSettings").and_then(|v| v.as_object()) {
        if let Some(net) = stream.get("network").and_then(|v| v.as_str()) {
            tr.network = normalize_network(net);
        }
        if let Some(sec) = stream.get("security").and_then(|v| v.as_str()) {
            tls.security = normalize_security(sec);
        } else if stream.contains_key("realitySettings") {
            tls.security = "reality".to_string();
        } else if stream.contains_key("tlsSettings") {
            tls.security = "tls".to_string();
        }

        if let Some(ts) = stream.get("tlsSettings").and_then(|v| v.as_object()) {
            tls.sni = non_empty_str(ts, &["serverName", "sni"]).map(|s| s.to_string());
            tls.fingerprint = non_empty_str(ts, &["fingerprint", "fp"]).map(|s| s.to_string());
            tls.alpn = parse_string_vec(ts.get("alpn"));
            tls.insecure = ts
                .get("allowInsecure")
                .or_else(|| ts.get("insecure"))
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
        }
        if let Some(rs) = stream.get("realitySettings").and_then(|v| v.as_object()) {
            tls.sni = non_empty_str(rs, &["serverName", "sni"])
                .map(|s| s.to_string())
                .or(tls.sni);
            tls.fingerprint = non_empty_str(rs, &["fingerprint", "fp"])
                .map(|s| s.to_string())
                .or(tls.fingerprint);
            tls.reality_public_key =
                non_empty_str(rs, &["publicKey", "password", "pbk"]).map(|s| s.to_string());
            tls.reality_short_id =
                non_empty_str(rs, &["shortId", "sid"]).map(|s| s.to_string());
            tls.reality_spider_x =
                non_empty_str(rs, &["spiderX", "spx"]).map(|s| s.to_string());
        }

        if let Some(xh) = stream
            .get("xhttpSettings")
            .or_else(|| stream.get("splithttpSettings"))
            .and_then(|v| v.as_object())
        {
            tr.path = non_empty_str(xh, &["path"]).map(|s| s.to_string());
            tr.host = non_empty_str(xh, &["host"]).map(|s| s.to_string());
            tr.mode = non_empty_str(xh, &["mode"]).map(|s| s.to_string());
            tr.extra = xh
                .get("extra")
                .and_then(|v| serde_json::to_string(v).ok());
        } else if let Some(ws) = stream.get("wsSettings").and_then(|v| v.as_object()) {
            tr.path = non_empty_str(ws, &["path"]).map(|s| s.to_string());
            tr.host = non_empty_str(ws, &["host"])
                .or_else(|| {
                    ws.get("headers")
                        .and_then(|v| v.as_object())
                        .and_then(|h| non_empty_str(h, &["Host", "host"]))
                })
                .map(|s| s.to_string());
        } else if let Some(g) = stream.get("grpcSettings").and_then(|v| v.as_object()) {
            tr.service_name = non_empty_str(g, &["serviceName", "service_name"]).map(|s| s.to_string());
            tr.authority = non_empty_str(g, &["authority"]).map(|s| s.to_string());
            if g.get("multiMode").and_then(|v| v.as_bool()).unwrap_or(false) {
                tr.mode = Some("multi".to_string());
            }
        } else if let Some(hu) = stream.get("httpupgradeSettings").and_then(|v| v.as_object()) {
            tr.path = non_empty_str(hu, &["path"]).map(|s| s.to_string());
            tr.host = non_empty_str(hu, &["host"]).map(|s| s.to_string());
        } else if let Some(tcp) = stream
            .get("tcpSettings")
            .or_else(|| stream.get("rawSettings"))
            .and_then(|v| v.as_object())
        {
            tr.header_type = tcp
                .get("header")
                .and_then(|v| v.as_object())
                .and_then(|h| non_empty_str(h, &["type"]))
                .map(|s| s.to_string());
        }
        return (tls, tr);
    }

    // sing-box fallback schema
    if let Some(sb_tls) = outbound.get("tls").and_then(|v| v.as_object()) {
        if sb_tls.get("enabled").and_then(|v| v.as_bool()).unwrap_or(true) {
            if let Some(reality) = sb_tls.get("reality").and_then(|v| v.as_object()) {
                if reality.get("enabled").and_then(|v| v.as_bool()).unwrap_or(false) {
                    tls.security = "reality".to_string();
                    tls.reality_public_key =
                        non_empty_str(reality, &["public_key", "publicKey"]).map(|s| s.to_string());
                    tls.reality_short_id =
                        non_empty_str(reality, &["short_id", "shortId"]).map(|s| s.to_string());
                } else {
                    tls.security = "tls".to_string();
                }
            } else {
                tls.security = "tls".to_string();
            }
            tls.sni = non_empty_str(sb_tls, &["server_name", "serverName", "sni"]).map(|s| s.to_string());
            tls.alpn = parse_string_vec(sb_tls.get("alpn"));
            tls.insecure = sb_tls
                .get("insecure")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            tls.fingerprint = sb_tls
                .get("utls")
                .and_then(|v| v.as_object())
                .and_then(|u| non_empty_str(u, &["fingerprint"]))
                .map(|s| s.to_string());
        } else {
            tls.security = "none".to_string();
        }
    }
    if let Some(sb_tr) = outbound.get("transport").and_then(|v| v.as_object()) {
        if let Some(kind) = sb_tr.get("type").and_then(|v| v.as_str()) {
            tr.network = normalize_network(kind);
        }
        tr.path = non_empty_str(sb_tr, &["path"]).map(|s| s.to_string());
        tr.host = non_empty_str(sb_tr, &["host"])
            .or_else(|| {
                sb_tr
                    .get("headers")
                    .and_then(|v| v.as_object())
                    .and_then(|h| non_empty_str(h, &["Host", "host"]))
            })
            .map(|s| s.to_string());
        tr.service_name = non_empty_str(sb_tr, &["service_name", "serviceName"]).map(|s| s.to_string());
        tr.early_data = sb_tr.get("max_early_data").and_then(parse_u32_val);
    }

    (tls, tr)
}

fn find_primary_outbound(obj: &Map<String, Value>) -> Option<(&Map<String, Value>, bool)> {
    if let Some(outbounds) = obj.get("outbounds").and_then(|v| v.as_array()) {
        for item in outbounds {
            if let Some(ob) = item.as_object() {
                let proto = non_empty_str(ob, &["protocol", "type"])
                    .unwrap_or("")
                    .to_lowercase();
                if !proto.is_empty() && !UTILITY_OUTBOUNDS.contains(&proto.as_str()) {
                    return Some((ob, false));
                }
            }
        }
        return None;
    }
    if let Some(endpoints) = obj.get("endpoints").and_then(|v| v.as_array()) {
        for item in endpoints {
            if let Some(ep) = item.as_object() {
                let kind = non_empty_str(ep, &["type"]).unwrap_or("").to_lowercase();
                if kind == "wireguard" {
                    return Some((ep, false));
                }
            }
        }
        return None;
    }
    if obj.contains_key("protocol") || obj.contains_key("type") {
        let proto = non_empty_str(obj, &["protocol", "type"])
            .unwrap_or("")
            .to_lowercase();
        if !proto.is_empty() && !UTILITY_OUTBOUNDS.contains(&proto.as_str()) {
            return Some((obj, true));
        }
    }
    None
}

fn extract_awg_params(obj: &Map<String, Value>) -> Option<AmneziaWgParams> {
    let awg_obj = obj.get("awg").and_then(|v| v.as_object())?;
    let n = |k: &str| awg_obj.get(k).and_then(parse_u32_val);
    let s = |k: &str| {
        awg_obj.get(k).and_then(|v| match v {
            Value::String(s) if !s.trim().is_empty() => Some(s.trim().to_string()),
            Value::Number(num) => Some(num.to_string()),
            _ => None,
        })
    };
    let p = AmneziaWgParams {
        jc: n("jc"),
        jmin: n("jmin"),
        jmax: n("jmax"),
        s1: n("s1"),
        s2: n("s2"),
        s3: n("s3"),
        s4: n("s4"),
        h1: s("h1"),
        h2: s("h2"),
        h3: s("h3"),
        h4: s("h4"),
        extra: BTreeMap::new(),
    };
    if p.is_empty() { None } else { Some(p) }
}

pub fn parse_config_object(
    obj: &Map<String, Value>,
    subscription_id: Option<&str>,
) -> Result<ServerNode, String> {
    let (outbound, is_bare) = find_primary_outbound(obj)
        .ok_or_else(|| "no supported proxy outbound found in JSON".to_string())?;
    let proto_raw = non_empty_str(outbound, &["protocol", "type"])
        .unwrap_or("")
        .to_lowercase();
    let has_xray_protocol_field = outbound.get("protocol").is_some();

    let (protocol, address, port, config, awg_present) = match proto_raw.as_str() {
        "vless" => {
            let settings = outbound.get("settings").and_then(|v| v.as_object());
            let (addr, port, uuid, flow, encryption) = if let Some(vnext) = settings
                .and_then(|s| s.get("vnext"))
                .and_then(|v| v.as_array())
                .and_then(|a| a.first())
                .and_then(|v| v.as_object())
            {
                let user = vnext
                    .get("users")
                    .and_then(|v| v.as_array())
                    .and_then(|a| a.first())
                    .and_then(|v| v.as_object());
                let addr = non_empty_str(vnext, &["address", "server"])
                    .ok_or("VLESS JSON missing address")?
                    .to_string();
                let port = vnext
                    .get("port")
                    .or_else(|| vnext.get("server_port"))
                    .and_then(parse_port_val)
                    .ok_or("VLESS JSON missing/invalid port")?;
                let uuid = user
                    .and_then(|u| non_empty_str(u, &["id", "uuid"]))
                    .ok_or("VLESS JSON missing user id")?
                    .to_string();
                let flow = user
                    .and_then(|u| non_empty_str(u, &["flow"]))
                    .map(|s| s.to_string());
                let enc = user
                    .and_then(|u| non_empty_str(u, &["encryption"]))
                    .unwrap_or("none")
                    .to_string();
                (addr, port, uuid, flow, enc)
            } else {
                let src = settings.unwrap_or(outbound);
                let addr = non_empty_str(src, &["address", "server"])
                    .or_else(|| non_empty_str(outbound, &["address", "server"]))
                    .ok_or("VLESS JSON missing address")?
                    .to_string();
                let port = src
                    .get("port")
                    .or_else(|| src.get("server_port"))
                    .or_else(|| outbound.get("port"))
                    .or_else(|| outbound.get("server_port"))
                    .and_then(parse_port_val)
                    .ok_or("VLESS JSON missing/invalid port")?;
                let uuid = non_empty_str(src, &["id", "uuid"])
                    .or_else(|| non_empty_str(outbound, &["id", "uuid"]))
                    .ok_or("VLESS JSON missing UUID")?
                    .to_string();
                let flow = non_empty_str(src, &["flow"])
                    .or_else(|| non_empty_str(outbound, &["flow"]))
                    .map(|s| s.to_string());
                let enc = non_empty_str(src, &["encryption"])
                    .unwrap_or("none")
                    .to_string();
                (addr, port, uuid, flow, enc)
            };
            let (tls, transport) = extract_tls_and_transport(outbound, "none");
            (
                ProtocolKind::Vless,
                addr,
                port,
                ProtocolConfig::Vless(VlessConfig {
                    uuid,
                    flow,
                    encryption,
                    tls,
                    transport,
                }),
                false,
            )
        }
        "trojan" => {
            let settings = outbound.get("settings").and_then(|v| v.as_object());
            let (addr, port, password) = if let Some(srv) = settings
                .and_then(|s| s.get("servers"))
                .and_then(|v| v.as_array())
                .and_then(|a| a.first())
                .and_then(|v| v.as_object())
            {
                let addr = non_empty_str(srv, &["address", "server"])
                    .ok_or("Trojan JSON missing address")?
                    .to_string();
                let port = srv
                    .get("port")
                    .or_else(|| srv.get("server_port"))
                    .and_then(parse_port_val)
                    .ok_or("Trojan JSON missing/invalid port")?;
                let pw = non_empty_str(srv, &["password"])
                    .ok_or("Trojan JSON missing password")?
                    .to_string();
                (addr, port, pw)
            } else {
                let src = settings.unwrap_or(outbound);
                let addr = non_empty_str(src, &["address", "server"])
                    .or_else(|| non_empty_str(outbound, &["address", "server"]))
                    .ok_or("Trojan JSON missing address")?
                    .to_string();
                let port = src
                    .get("port")
                    .or_else(|| src.get("server_port"))
                    .or_else(|| outbound.get("port"))
                    .or_else(|| outbound.get("server_port"))
                    .and_then(parse_port_val)
                    .ok_or("Trojan JSON missing/invalid port")?;
                let pw = non_empty_str(src, &["password"])
                    .or_else(|| non_empty_str(outbound, &["password"]))
                    .ok_or("Trojan JSON missing password")?
                    .to_string();
                (addr, port, pw)
            };
            let (tls, transport) = extract_tls_and_transport(outbound, "tls");
            (
                ProtocolKind::Trojan,
                addr,
                port,
                ProtocolConfig::Trojan(TrojanConfig {
                    password,
                    tls,
                    transport,
                }),
                false,
            )
        }
        "wireguard" => {
            let src = outbound
                .get("settings")
                .and_then(|v| v.as_object())
                .unwrap_or(outbound);
            let peer = src
                .get("peers")
                .and_then(|v| v.as_array())
                .and_then(|a| a.first())
                .and_then(|v| v.as_object())
                .ok_or("WireGuard JSON missing peers[0]")?;
            let (addr, port) = if let Some(ep) = non_empty_str(peer, &["endpoint"]) {
                parse_endpoint(ep)?
            } else {
                let h = non_empty_str(peer, &["address", "server"])
                    .ok_or("WireGuard JSON missing peer address/endpoint")?
                    .to_string();
                let p = peer
                    .get("port")
                    .or_else(|| peer.get("server_port"))
                    .and_then(parse_port_val)
                    .ok_or("WireGuard JSON missing peer port")?;
                (h, p)
            };
            let private_key = non_empty_str(src, &["secretKey", "private_key", "privateKey"])
                .ok_or("WireGuard JSON missing private key")?
                .to_string();
            let public_key = non_empty_str(peer, &["publicKey", "public_key"])
                .ok_or("WireGuard JSON missing peer public key")?
                .to_string();
            let preshared_key = non_empty_str(peer, &["preSharedKey", "pre_shared_key", "presharedKey"])
                .map(|s| s.to_string());
            let addresses = parse_string_vec(src.get("address"));
            let mtu = src.get("mtu").and_then(parse_u32_val);
            let reserved = parse_reserved_val(src.get("reserved").or_else(|| peer.get("reserved")));
            let allowed_ips = {
                let l = parse_string_vec(peer.get("allowedIPs").or_else(|| peer.get("allowed_ips")));
                if l.is_empty() {
                    vec!["0.0.0.0/0".into(), "::/0".into()]
                } else {
                    l
                }
            };
            let keepalive = peer
                .get("keepAlive")
                .or_else(|| peer.get("persistent_keepalive_interval"))
                .or_else(|| peer.get("keepalive"))
                .and_then(parse_u32_val);
            let awg = extract_awg_params(src).or_else(|| extract_awg_params(outbound));
            let is_awg = awg.is_some();
            (
                if is_awg { ProtocolKind::AmneziaWG } else { ProtocolKind::WireGuard },
                addr,
                port,
                ProtocolConfig::WireGuard(WireGuardConfig {
                    private_key,
                    public_key,
                    preshared_key,
                    addresses,
                    mtu,
                    reserved,
                    dns: Vec::new(),
                    allowed_ips,
                    keepalive,
                    awg,
                }),
                is_awg,
            )
        }
        "hysteria2" | "hysteria" => {
            let settings = outbound.get("settings").and_then(|v| v.as_object());
            let src = settings.unwrap_or(outbound);
            let addr = non_empty_str(src, &["server", "address"])
                .or_else(|| non_empty_str(outbound, &["server", "address"]))
                .ok_or("Hysteria2 JSON missing server address")?
                .to_string();
            let port = src
                .get("server_port")
                .or_else(|| src.get("port"))
                .or_else(|| outbound.get("server_port"))
                .or_else(|| outbound.get("port"))
                .and_then(parse_port_val)
                .unwrap_or(443);
            let hysteria_settings = outbound
                .get("streamSettings")
                .and_then(|v| v.as_object())
                .and_then(|s| s.get("hysteriaSettings"))
                .and_then(|v| v.as_object());
            let auth = non_empty_str(src, &["password", "auth"])
                .or_else(|| non_empty_str(outbound, &["password", "auth"]))
                .or_else(|| hysteria_settings.and_then(|h| non_empty_str(h, &["auth", "password"])))
                .unwrap_or("")
                .to_string();
            let tls_obj = outbound
                .get("tls")
                .and_then(|v| v.as_object())
                .or_else(|| {
                    outbound
                        .get("streamSettings")
                        .and_then(|v| v.as_object())
                        .and_then(|s| s.get("tlsSettings"))
                        .and_then(|v| v.as_object())
                });
            let sni = tls_obj
                .and_then(|t| non_empty_str(t, &["server_name", "serverName", "sni"]))
                .map(|s| s.to_string());
            let insecure = tls_obj
                .and_then(|t| t.get("insecure").or_else(|| t.get("allowInsecure")))
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let alpn = tls_obj
                .map(|t| parse_string_vec(t.get("alpn")))
                .unwrap_or_default();
            let (obfs, obfs_password) = outbound
                .get("obfs")
                .and_then(|v| v.as_object())
                .map(|o| {
                    (
                        non_empty_str(o, &["type"]).map(|s| s.to_string()),
                        non_empty_str(o, &["password"]).map(|s| s.to_string()),
                    )
                })
                .or_else(|| {
                    outbound
                        .get("streamSettings")
                        .and_then(|v| v.as_object())
                        .and_then(|s| s.get("finalmask"))
                        .and_then(|v| v.as_object())
                        .and_then(|fm| fm.get("udp"))
                        .and_then(|v| v.as_array())
                        .and_then(|arr| {
                            arr.iter().find_map(|entry| {
                                let o = entry.as_object()?;
                                let kind = non_empty_str(o, &["type"])?;
                                if !kind.eq_ignore_ascii_case("salamander") {
                                    return None;
                                }
                                let pw = o
                                    .get("settings")
                                    .and_then(|v| v.as_object())
                                    .and_then(|s| non_empty_str(s, &["password"]))
                                    .map(|s| s.to_string());
                                Some((Some("salamander".to_string()), pw))
                            })
                        })
                })
                .unwrap_or((None, None));
            let up_mbps = outbound
                .get("up_mbps")
                .or_else(|| src.get("up_mbps"))
                .and_then(parse_u32_val);
            let down_mbps = outbound
                .get("down_mbps")
                .or_else(|| src.get("down_mbps"))
                .and_then(parse_u32_val);
            (
                ProtocolKind::Hysteria2,
                addr,
                port,
                ProtocolConfig::Hysteria2(Hysteria2Config {
                    auth,
                    sni,
                    insecure,
                    obfs,
                    obfs_password,
                    pin_sha256: None,
                    ports: None,
                    up_mbps,
                    down_mbps,
                    alpn,
                }),
                false,
            )
        }
        other => {
            return Err(format!(
                "unsupported JSON outbound protocol `{}`",
                truncate_snippet(other, 24)
            ));
        }
    };

    if !is_valid_host(&address) {
        return Err("invalid server host".into());
    }

    let remarks = non_empty_str(obj, &["remarks", "remark", "name", "ps", "title"]);
    let tag_name = non_empty_str(outbound, &["tag"])
        .filter(|tag| !GENERIC_TAGS.contains(&tag.to_lowercase().as_str()));
    let name = display_name(remarks.or(tag_name).unwrap_or(""), &address, port);

    let is_xray_json = has_xray_protocol_field
        && matches!(
            protocol,
            ProtocolKind::Vless
                | ProtocolKind::Trojan
                | ProtocolKind::WireGuard
                | ProtocolKind::Hysteria2
        )
        && !awg_present;

    let raw_value = if is_bare && is_xray_json {
        serde_json::json!({ "outbounds": [Value::Object(obj.clone())] })
    } else {
        Value::Object(obj.clone())
    };
    let compact_json = serde_json::to_string(&raw_value).map_err(|e| e.to_string())?;

    let id = server_id(subscription_id, &compact_json);
    Ok(ServerNode {
        id,
        subscription_id: subscription_id.map(|s| s.to_string()),
        name,
        protocol,
        address,
        port,
        raw_uri: if is_xray_json {
            String::new()
        } else {
            compact_json.clone()
        },
        raw_json: if is_xray_json { Some(compact_json) } else { None },
        config,
        ping_ms: None,
        ping_error: None,
        ping_method: None,
        last_pinged_at: None,
        added_at: now_ms(),
    })
}
