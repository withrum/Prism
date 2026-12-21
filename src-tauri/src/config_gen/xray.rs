//! `xray-core` 26.11+ config generator (supports VLESS Reality + `xhttp`, native `tun` inbound,
//! and graceful geoip/geosite fallback when `.dat` assets are absent).

use super::*;
use crate::models::*;
use serde_json::{json, Map, Value};
use std::collections::HashSet;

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

fn xray_log_level(level: &str) -> &'static str {
    match level {
        "none" => "none",
        "warn" => "warning",
        "error" => "error",
        "debug" => "debug",
        _ => "info",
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

fn build_inbounds(settings: &AppSettings) -> Vec<Value> {
    let listen_addr = if settings.tunnel.allow_lan { "0.0.0.0" } else { "127.0.0.1" };
    let socks_port = if settings.tunnel.socks.port >= 1024 {
        settings.tunnel.socks.port
    } else {
        settings.mixed_port
    };
    let http_port = if settings.tunnel.http.port >= 1024 {
        settings.tunnel.http.port
    } else {
        settings.http_port
    };
    let mut inbounds: Vec<Value> = Vec::new();
    let sniffing = json!({
        "enabled": settings.advanced.packet_sniffing,
        "destOverride": ["http", "tls", "quic"],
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
        let stack = match settings.advanced.tun_stack.as_str() {
            "system" | "gvisor" => settings.advanced.tun_stack.as_str(),
            _ => "system",
        };
        inbounds.push(json!({
            "tag": "tun-in",
            "protocol": "tun",
            "settings": {
                "name": TUN_INTERFACE_NAME,
                "address": ["172.19.0.1/30"],
                "gateway": ["172.19.0.2"],
                "mtu": 1500,
                "stack": stack,
                "autoSystemDnsToGateway": settings.advanced.enable_dns_for_tun
            },
            "sniffing": sniffing
        }));
    }
    inbounds
}

fn build_routing(
    settings: &AppSettings,
    routing: Option<&RoutingProfile>,
    proxy_tag: &str,
    extra_prefix_rules: Vec<Value>,
    has_geoip: bool,
    has_geosite: bool,
    warnings: &mut Vec<String>,
) -> Value {
    let domain_strategy = routing
        .map(|r| r.domain_strategy.as_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("IPIfNonMatch");
    let mut rules: Vec<Value> = extra_prefix_rules;
    let mut skipped_geosite = false;
    let mut skipped_geoip = false;

    if settings.advanced.bypass_local_addresses {
        rules.push(json!({
            "type": "field",
            "ip": PRIVATE_CIDRS,
            "outboundTag": "direct"
        }));
    }

    if let Some(r) = routing {
        for bucket in effective_route_order(r) {
            let (sites, ips, tag) = match bucket.as_str() {
                "block" => (&r.block_sites, &r.block_ip, "block"),
                "proxy" => (&r.proxy_sites, &r.proxy_ip, proxy_tag),
                "direct" => (&r.direct_sites, &r.direct_ip, "direct"),
                _ => continue,
            };
            let mut domains = Vec::new();
            for raw in sites {
                let d = raw.trim();
                if d.is_empty() { continue; }
                if d.starts_with("geosite:") && !has_geosite {
                    skipped_geosite = true;
                    continue;
                }
                domains.push(d.to_string());
            }
            let mut ips_clean = Vec::new();
            for raw in ips {
                let ip = raw.trim();
                if ip.is_empty() { continue; }
                if ip.eq_ignore_ascii_case("geoip:private") && !has_geoip {
                    for cidr in PRIVATE_CIDRS {
                        ips_clean.push((*cidr).to_string());
                    }
                    continue;
                }
                if ip.starts_with("geoip:") && !has_geoip {
                    skipped_geoip = true;
                    continue;
                }
                ips_clean.push(ip.to_string());
            }
            if !domains.is_empty() {
                rules.push(json!({ "type": "field", "domain": domains, "outboundTag": tag }));
            }
            if !ips_clean.is_empty() {
                rules.push(json!({ "type": "field", "ip": ips_clean, "outboundTag": tag }));
            }
        }
    }
    if skipped_geoip {
        warnings.push("geoip.dat not found; non-private geoip:* rules were omitted to keep Xray running.".into());
    }
    if skipped_geosite {
        warnings.push("geosite.dat not found; geosite:* rules were omitted to keep Xray running.".into());
    }

    let default_tag = routing
        .map(|r| if r.global_proxy { proxy_tag } else { "direct" })
        .unwrap_or(proxy_tag);
    rules.push(json!({ "type": "field", "network": "tcp,udp", "outboundTag": default_tag }));

    json!({
        "domainStrategy": domain_strategy,
        "rules": rules
    })
}

fn sanitize_domain_array(arr: &[Value], has_geosite: bool, skipped: &mut bool) -> Vec<Value> {
    let mut out = Vec::new();
    for item in arr {
        if let Some(s) = item.as_str() {
            let t = s.trim();
            if t.starts_with("geosite:") && !has_geosite {
                *skipped = true;
                continue;
            }
            out.push(json!(t));
        }
    }
    out
}

fn sanitize_ip_array(arr: &[Value], has_geoip: bool, skipped: &mut bool) -> Vec<Value> {
    let mut out = Vec::new();
    for item in arr {
        if let Some(s) = item.as_str() {
            let t = s.trim();
            if t.eq_ignore_ascii_case("geoip:private") && !has_geoip {
                for cidr in PRIVATE_CIDRS {
                    out.push(json!(cidr));
                }
                continue;
            }
            if t.starts_with("geoip:") && !has_geoip {
                *skipped = true;
                continue;
            }
            out.push(json!(t));
        }
    }
    out
}

fn sanitize_geo_in_dns(
    dns: &mut Value,
    has_geoip: bool,
    has_geosite: bool,
    warnings: &mut Vec<String>,
) {
    if has_geoip && has_geosite {
        return;
    }
    let mut skipped_geosite = false;
    let mut skipped_geoip = false;
    if let Some(servers) = dns.get_mut("servers").and_then(|v| v.as_array_mut()) {
        for srv in servers.iter_mut() {
            if let Some(obj) = srv.as_object_mut() {
                if let Some(Value::Array(domains)) = obj.get("domains").cloned() {
                    let clean = sanitize_domain_array(&domains, has_geosite, &mut skipped_geosite);
                    if clean.is_empty() {
                        obj.remove("domains");
                    } else {
                        obj.insert("domains".into(), Value::Array(clean));
                    }
                }
                if let Some(Value::Array(ips)) = obj.get("expectIPs").cloned() {
                    let clean = sanitize_ip_array(&ips, has_geoip, &mut skipped_geoip);
                    if clean.is_empty() {
                        obj.remove("expectIPs");
                    } else {
                        obj.insert("expectIPs".into(), Value::Array(clean));
                    }
                }
            }
        }
    }
    if skipped_geoip {
        warnings.push("geoip.dat not found; provider DNS geoip:* filters were omitted.".into());
    }
    if skipped_geosite {
        warnings.push("geosite.dat not found; provider DNS geosite:* filters were omitted.".into());
    }
}

fn extract_valid_dns_routing_rules(
    orig_routing: Option<&Value>,
    dns_tag: Option<&str>,
    valid_outbound_tags: &HashSet<String>,
    has_geoip: bool,
    has_geosite: bool,
) -> Vec<Value> {
    let (Some(routing_obj), Some(tag)) = (orig_routing.and_then(|v| v.as_object()), dns_tag) else {
        return Vec::new();
    };
    let Some(rules) = routing_obj.get("rules").and_then(|v| v.as_array()) else {
        return Vec::new();
    };
    let mut kept = Vec::new();
    let mut dummy_geoip = false;
    let mut dummy_geosite = false;
    for rule in rules {
        let Some(r_obj) = rule.as_object() else { continue };
        let targets_dns = r_obj
            .get("inboundTag")
            .and_then(|v| v.as_array())
            .map(|arr| arr.iter().any(|x| x.as_str() == Some(tag)))
            .unwrap_or(false);
        if !targets_dns {
            continue;
        }
        if let Some(ob_tag) = r_obj.get("outboundTag").and_then(|v| v.as_str()) {
            if !valid_outbound_tags.contains(ob_tag) {
                continue;
            }
        }
        let mut cloned = r_obj.clone();
        if let Some(Value::Array(domains)) = cloned.get("domain").cloned() {
            let clean = sanitize_domain_array(&domains, has_geosite, &mut dummy_geosite);
            if clean.is_empty() {
                cloned.remove("domain");
            } else {
                cloned.insert("domain".into(), Value::Array(clean));
            }
        }
        if let Some(Value::Array(ips)) = cloned.get("ip").cloned() {
            let clean = sanitize_ip_array(&ips, has_geoip, &mut dummy_geoip);
            if clean.is_empty() {
                cloned.remove("ip");
            } else {
                cloned.insert("ip".into(), Value::Array(clean));
            }
        }
        kept.push(Value::Object(cloned));
    }
    kept
}

fn generate_from_raw_json(
    server: &ServerNode,
    raw_json: &str,
    settings: &AppSettings,
    routing: Option<&RoutingProfile>,
    has_geoip: bool,
    has_geosite: bool,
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

    // Strip non-Xray metadata keys commonly emitted by Happ / v2rayN JSON subscriptions.
    for meta_key in ["remarks", "remark", "name", "ps", "title"] {
        root.remove(meta_key);
    }

    let Some(Value::Array(mut outbounds)) = root.remove("outbounds") else {
        return generate_from_structured(server, settings, routing, has_geoip, has_geosite, warnings);
    };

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
        return generate_from_structured(server, settings, routing, has_geoip, has_geosite, warnings);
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

        if settings.tunnel.enable_multiplexer && !primary.contains_key("mux") {
            primary.insert("mux".into(), json!({ "enabled": true, "concurrency": 8 }));
        }
        if let Some(Value::Object(ref mut stream)) = primary.get_mut("streamSettings") {
            if settings.tunnel.enable_fragmentation && !stream.contains_key("finalmask") {
                stream.insert(
                    "finalmask".into(),
                    json!({
                        "tcp": [{
                            "type": "fragment",
                            "settings": { "packets": "tlshello", "length": "100-200", "delay": "10-20" }
                        }]
                    }),
                );
            }
            if allow_insecure && stream.get("security").and_then(|s| s.as_str()) == Some("tls") {
                let tls_entry = stream
                    .entry("tlsSettings")
                    .or_insert_with(|| Value::Object(Map::new()));
                if let Value::Object(ref mut ts) = tls_entry {
                    ts.insert("allowInsecure".into(), json!(true));
                }
            }
        }
        tag
    };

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

    let valid_outbound_tags: HashSet<String> = outbounds
        .iter()
        .filter_map(|o| o.get("tag").and_then(|t| t.as_str()).map(|s| s.to_string()))
        .collect();

    let dns_tag = if let Some(dns_val) = root.get_mut("dns") {
        sanitize_geo_in_dns(dns_val, has_geoip, has_geosite, &mut warnings);
        dns_val
            .get("tag")
            .and_then(|t| t.as_str())
            .map(|s| s.to_string())
    } else {
        None
    };

    let orig_routing = root.remove("routing");
    let dns_prefix_rules = extract_valid_dns_routing_rules(
        orig_routing.as_ref(),
        dns_tag.as_deref(),
        &valid_outbound_tags,
        has_geoip,
        has_geosite,
    );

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
    root.insert("inbounds".into(), Value::Array(build_inbounds(settings)));
    root.insert("outbounds".into(), Value::Array(outbounds));
    root.insert(
        "routing".into(),
        build_routing(
            settings,
            routing,
            &proxy_tag,
            dns_prefix_rules,
            has_geoip,
            has_geosite,
            &mut warnings,
        ),
    );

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
    has_geoip: bool,
    has_geosite: bool,
) -> Result<GeneratedConfigPreview, String> {
    if let Some(raw_json) = server.raw_json.as_deref() {
        return generate_from_raw_json(server, raw_json, settings, routing, has_geoip, has_geosite);
    }
    let mut warnings = Vec::new();
    if settings.per_app.mode != PerAppMode::SystemDefault && !settings.per_app.selected_apps.is_empty() {
        warnings.push(
            "Xray does not support per-app process routing. Switch Core Backend to `sing-box` to enforce per-app split tunneling."
                .into(),
        );
    }
    generate_from_structured(server, settings, routing, has_geoip, has_geosite, warnings)
}

fn generate_from_structured(
    server: &ServerNode,
    settings: &AppSettings,
    routing: Option<&RoutingProfile>,
    has_geoip: bool,
    has_geosite: bool,
    mut warnings: Vec<String>,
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
            let mut user = Map::new();
            user.insert("id".into(), json!(v.uuid));
            user.insert("encryption".into(), json!(if v.encryption.is_empty() { "none" } else { &v.encryption }));
            user.insert("level".into(), json!(0));
            if let Some(flow) = &v.flow {
                if !flow.is_empty() { user.insert("flow".into(), json!(flow)); }
            }
            json!({
                "tag": "proxy",
                "protocol": "vless",
                "settings": { "vnext": [{ "address": server.address, "port": server.port, "users": [Value::Object(user)] }] },
                "streamSettings": build_stream(&v.tls, &v.transport, &server.address)
            })
        }
        ProtocolConfig::Trojan(t) => json!({
            "tag": "proxy",
            "protocol": "trojan",
            "settings": { "servers": [{ "address": server.address, "port": server.port, "password": t.password, "level": 0 }] },
            "streamSettings": build_stream(&t.tls, &t.transport, &server.address)
        }),
    };

    // ── inbounds & routing ──
    let inbounds = build_inbounds(settings);
    let routing_val = build_routing(
        settings,
        routing,
        "proxy",
        Vec::new(),
        has_geoip,
        has_geosite,
        &mut warnings,
    );
    let xray_log = xray_log_level(&settings.log_level);

    if let Value::Object(ref mut m) = proxy_outbound {
        if settings.tunnel.enable_multiplexer {
            m.insert("mux".into(), json!({ "enabled": true, "concurrency": 8 }));
        }
        if settings.tunnel.enable_fragmentation {
            if let Some(Value::Object(ref mut stream)) = m.get_mut("streamSettings") {
                stream.insert(
                    "finalmask".into(),
                    json!({
                        "tcp": [{
                            "type": "fragment",
                            "settings": { "packets": "tlshello", "length": "100-200", "delay": "10-20" }
                        }]
                    }),
                );
            }
        }
    }

    let outbounds = vec![
        proxy_outbound,
        json!({ "tag": "direct", "protocol": "freedom", "settings": {} }),
        json!({ "tag": "block", "protocol": "blackhole", "settings": {} }),
    ];

    let root = json!({
        "log": { "loglevel": xray_log },
        "stats": {},
        "policy": {
            "system": {
                "statsOutboundUplink": true,
                "statsOutboundDownlink": true
            }
        },
        "inbounds": inbounds,
        "outbounds": outbounds,
        "routing": routing_val
    });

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
