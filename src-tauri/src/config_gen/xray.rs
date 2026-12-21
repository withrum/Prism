//! `xray-core` config generator (supports VLESS Reality + `xhttp`, native `tun` inbound).

use super::*;
use crate::models::*;
use serde_json::{json, Map, Value};

pub fn generate(
    server: &ServerNode,
    settings: &AppSettings,
    routing: Option<&RoutingProfile>,
) -> Result<GeneratedConfigPreview, String> {
    let mut warnings = Vec::new();
    if settings.per_app.mode != PerAppMode::SystemDefault && !settings.per_app.selected_apps.is_empty() {
        warnings.push(
            "Xray does not support per-app process routing. Switch Core Backend to `sing-box` to enforce per-app split tunneling."
                .into(),
        );
    }

    // ── outbound ──
    let proxy_outbound = match &server.config {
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
                if !psk.is_empty() {
                    peer.insert("preSharedKey".into(), json!(psk));
                }
            }
            peer.insert("allowedIPs".into(), json!(w.allowed_ips));
            if let Some(ka) = w.keepalive {
                peer.insert("keepAlive".into(), json!(ka));
            }
            wg_settings.insert("peers".into(), json!([Value::Object(peer)]));
            if let Some(mtu) = w.mtu {
                wg_settings.insert("mtu".into(), json!(mtu));
            }
            if let Some(res) = &w.reserved {
                wg_settings.insert("reserved".into(), json!(res));
            }
            json!({
                "tag": "proxy",
                "protocol": "wireguard",
                "settings": Value::Object(wg_settings)
            })
        }
        ProtocolConfig::Vless(v) => {
            let mut user = Map::new();
            user.insert("id".into(), json!(v.uuid));
            user.insert("encryption".into(), json!(if v.encryption.is_empty() { "none" } else { &v.encryption }));
            user.insert("level".into(), json!(0));
            if let Some(flow) = &v.flow {
                if !flow.is_empty() {
                    user.insert("flow".into(), json!(flow));
                }
            }
            json!({
                "tag": "proxy",
                "protocol": "vless",
                "settings": {
                    "vnext": [{
                        "address": server.address,
                        "port": server.port,
                        "users": [Value::Object(user)]
                    }]
                },
                "streamSettings": build_stream(&v.tls, &v.transport, &server.address)
            })
        }
        ProtocolConfig::Trojan(t) => json!({
            "tag": "proxy",
            "protocol": "trojan",
            "settings": {
                "servers": [{
                    "address": server.address,
                    "port": server.port,
                    "password": t.password,
                    "level": 0
                }]
            },
            "streamSettings": build_stream(&t.tls, &t.transport, &server.address)
        }),
    };

    // ── inbounds ──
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
                json!([{
                    "user": settings.tunnel.socks.username,
                    "pass": settings.tunnel.socks.password
                }]),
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
                    json!([{
                        "user": settings.tunnel.http.username,
                        "pass": settings.tunnel.http.password
                    }]),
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
                "stack": stack
            },
            "sniffing": sniffing
        }));
    }

    // ── routing ──
    let domain_strategy = routing
        .map(|r| r.domain_strategy.as_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("IPIfNonMatch");
    let mut rules: Vec<Value> = Vec::new();

    if let Some(r) = routing {
        for bucket in effective_route_order(r) {
            let (sites, ips, tag) = match bucket.as_str() {
                "block" => (&r.block_sites, &r.block_ip, "block"),
                "proxy" => (&r.proxy_sites, &r.proxy_ip, "proxy"),
                "direct" => (&r.direct_sites, &r.direct_ip, "direct"),
                _ => continue,
            };
            let domains: Vec<String> = sites.iter().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
            let ips_clean: Vec<String> = ips.iter().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
            if !domains.is_empty() {
                rules.push(json!({
                    "type": "field",
                    "domain": domains,
                    "outboundTag": tag
                }));
            }
            if !ips_clean.is_empty() {
                rules.push(json!({
                    "type": "field",
                    "ip": ips_clean,
                    "outboundTag": tag
                }));
            }
        }
    }
    let default_tag = routing.map(|r| if r.global_proxy { "proxy" } else { "direct" }).unwrap_or("proxy");
    rules.push(json!({
        "type": "field",
        "network": "tcp,udp",
        "outboundTag": default_tag
    }));

    let xray_log = match settings.log_level.as_str() {
        "none" => "none",
        "warn" => "warning",
        lv @ ("error" | "info" | "debug") => lv,
        _ => "info",
    };

    let mut proxy_with_opts = proxy_outbound;
    if let Value::Object(ref mut m) = proxy_with_opts {
        if settings.tunnel.enable_multiplexer {
            m.insert("mux".into(), json!({ "enabled": true, "concurrency": 8 }));
        }
        if settings.tunnel.enable_fragmentation {
            if let Some(Value::Object(ref mut stream)) = m.get_mut("streamSettings") {
                stream.insert("sockopt".into(), json!({ "dialerProxy": "fragment" }));
            }
        }
    }

    let mut outbounds = vec![
        proxy_with_opts,
        { json!({ "tag": "direct", "protocol": "freedom", "settings": {} }) },
        { json!({ "tag": "block", "protocol": "blackhole", "settings": {} }) },
    ];
    if settings.tunnel.enable_fragmentation {
        outbounds.push(json!({
            "tag": "fragment",
            "protocol": "freedom",
            "settings": {
                "fragment": {
                    "packets": "tlshello",
                    "length": "100-200",
                    "interval": "10-20"
                }
            }
        }));
    }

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
        "routing": {
            "domainStrategy": domain_strategy,
            "rules": rules
        }
    });

    let pretty = serde_json::to_string_pretty(&root).map_err(|e| e.to_string())?;
    Ok(GeneratedConfigPreview {
        backend: CoreBackend::Xray,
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
            if !tls.alpn.is_empty() {
                ts.insert("alpn".into(), json!(tls.alpn));
            }
            if let Some(fp) = &tls.fingerprint {
                ts.insert("fingerprint".into(), json!(fp));
            }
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
            if let Some(p) = &tr.path {
                ws.insert("path".into(), json!(p));
            }
            if let Some(h) = &tr.host {
                ws.insert("headers".into(), json!({ "Host": h }));
            }
            s.insert("wsSettings".into(), Value::Object(ws));
        }
        "grpc" => {
            let mut g = Map::new();
            if let Some(sn) = &tr.service_name {
                g.insert("serviceName".into(), json!(sn));
            }
            if let Some(a) = &tr.authority {
                g.insert("authority".into(), json!(a));
            }
            g.insert("multiMode".into(), json!(tr.mode.as_deref() == Some("multi")));
            s.insert("grpcSettings".into(), Value::Object(g));
        }
        "xhttp" => {
            let mut x = Map::new();
            x.insert("path".into(), json!(tr.path.clone().unwrap_or_else(|| "/".into())));
            if let Some(h) = &tr.host {
                x.insert("host".into(), json!(h));
            }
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
