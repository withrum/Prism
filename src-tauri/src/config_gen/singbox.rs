//! `sing-box` 1.14+ compliant config generator (route.default_domain_resolver, dns.type=hosts,
//! route-action sniff & hijack-dns, `tun.address[]`).

use super::*;
use crate::models::*;
use serde_json::{json, Map, Value};
use std::collections::{BTreeSet, HashMap, HashSet};

const PRIVATE_DOMAINS: &[&str] = &["localhost"];
const PRIVATE_DOMAIN_SUFFIXES: &[&str] = &[
    "local",
    "localhost",
    "lan",
    "home.arpa",
    "localdomain",
    "internal",
    "intranet",
    "corp",
    "home",
];

pub fn node_tag(server_id: &str) -> String {
    let clean: String = server_id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
        .take(48)
        .collect();
    if clean.is_empty() {
        "node-0".into()
    } else {
        format!("node-{}", clean)
    }
}

pub fn can_include_in_selector_pool(server: &ServerNode) -> bool {
    if (server.raw_json.is_some() && server.protocol != ProtocolKind::Hysteria2)
        || server.address.trim().is_empty()
        || server.port == 0
    {
        return false;
    }
    match &server.config {
        ProtocolConfig::Vless(v) => {
            if v.transport.network == "xhttp"
                || grpc_custom_path(&v.transport)
                || v.uuid.trim().is_empty()
            {
                return false;
            }
            if v.tls.security == "reality" {
                return v
                    .tls
                    .reality_public_key
                    .as_deref()
                    .map(|k| k.trim().len() >= 32)
                    .unwrap_or(false);
            }
            true
        }
        ProtocolConfig::Trojan(t) => {
            t.transport.network != "xhttp"
                && !grpc_custom_path(&t.transport)
                && !t.password.trim().is_empty()
        }
        ProtocolConfig::Hysteria2(h) => !h.auth.trim().is_empty(),
        ProtocolConfig::WireGuard(w) => {
            let no_awg = w.awg.as_ref().map(|a| a.is_empty()).unwrap_or(true);
            no_awg && w.private_key.trim().len() >= 32 && w.public_key.trim().len() >= 32
        }
    }
}

pub fn generate(
    server: &ServerNode,
    settings: &AppSettings,
    routing: Option<&RoutingProfile>,
    api_secret: &str,
) -> Result<GeneratedConfigPreview, String> {
    generate_with_pool(server, &[], settings, routing, api_secret).map(|(p, _)| p)
}

pub fn generate_with_pool(
    server: &ServerNode,
    pool_servers: &[ServerNode],
    settings: &AppSettings,
    routing: Option<&RoutingProfile>,
    api_secret: &str,
) -> Result<(GeneratedConfigPreview, HashMap<String, String>), String> {
    let mut warnings = Vec::new();
    let mut rule_sets: Vec<Value> = Vec::new();
    let mut seen_sets: HashSet<String> = HashSet::new();

    let mut add_rule_set = |kind: &str, tag_suffix: &str| -> String {
        let tag = format!("{}-{}", kind, tag_suffix);
        if seen_sets.insert(tag.clone()) {
            let repo = if kind == "geosite" { "SagerNet/sing-geosite" } else { "SagerNet/sing-geoip" };
            rule_sets.push(json!({
                "tag": tag,
                "type": "remote",
                "format": "binary",
                "url": format!("https://raw.githubusercontent.com/{}/rule-set/{}.srs", repo, tag),
                "http_client": { "detour": "proxy" }
            }));
        }
        tag
    };

    // ── inbounds ──
    let listen_addr = if settings.tunnel.allow_lan { "0.0.0.0" } else { "127.0.0.1" };
    let socks_port = if settings.tunnel.socks.port >= 1024 {
        settings.tunnel.socks.port
    } else {
        settings.mixed_port
    };
    let mut inbounds: Vec<Value> = Vec::new();
    if settings.transport_mode.has_proxy() {
        let mut mixed = Map::new();
        mixed.insert("type".into(), json!("mixed"));
        mixed.insert("tag".into(), json!("mixed-in"));
        mixed.insert("listen".into(), json!(listen_addr));
        mixed.insert("listen_port".into(), json!(socks_port));
        if settings.tunnel.socks.auth_mode != InboundAuthMode::None
            && !settings.tunnel.socks.username.is_empty()
            && !settings.tunnel.socks.password.is_empty()
        {
            mixed.insert(
                "users".into(),
                json!([{
                    "username": settings.tunnel.socks.username,
                    "password": settings.tunnel.socks.password
                }]),
            );
        }
        inbounds.push(Value::Object(mixed));
    }
    if settings.transport_mode.has_tun() && settings.advanced.tun_enabled {
        let stack = match settings.advanced.tun_stack.as_str() {
            "system" | "gvisor" | "mixed" => settings.advanced.tun_stack.as_str(),
            _ => "mixed",
        };
        let mut tun = Map::new();
        tun.insert("type".into(), json!("tun"));
        tun.insert("tag".into(), json!("tun-in"));
        tun.insert("interface_name".into(), json!(TUN_INTERFACE_NAME));
        tun.insert("address".into(), json!(["172.19.0.1/30", "fdfe:dcba:9876::1/126"]));
        tun.insert("mtu".into(), json!(1500));
        tun.insert("auto_route".into(), json!(true));
        tun.insert("strict_route".into(), json!(settings.advanced.tun_config_preset != "minimal"));
        tun.insert("stack".into(), json!(stack));
        let excluded: Vec<String> = settings
            .advanced
            .excluded_routes
            .iter()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        if !excluded.is_empty() {
            tun.insert("route_exclude_address".into(), json!(excluded));
        }
        inbounds.push(Value::Object(tun));
    }

    // ── outbounds / endpoints (optional clash_api selector pool for hot server switching) ──
    let mut outbounds: Vec<Value> = Vec::new();
    let mut endpoints: Vec<Value> = Vec::new();
    let mut node_tags: HashMap<String, String> = HashMap::new();
    let mut server_domains: BTreeSet<String> = BTreeSet::new();
    let mut server_ip_cidrs: BTreeSet<String> = BTreeSet::new();
    let enable_frag = settings.tunnel.enable_fragmentation;
    if settings.tunnel.enable_noises {
        warnings.push(
            "UDP noise injection (finalmask.udp) is Xray-specific and ignored by sing-box."
                .into(),
        );
    }
    if settings.tunnel.enable_multiplexer && settings.tunnel.mux.concurrency < 0 {
        warnings.push(
            "Negative TCP multiplexer concurrency (-1) disables sing-box h2mux."
                .into(),
        );
    }

    let mut record_server_addr = |addr: &str| {
        let trimmed = addr.trim();
        if trimmed.is_empty() {
            return;
        }
        if is_ip(trimmed) {
            server_ip_cidrs.insert(ip_cidr(trimmed));
        } else {
            server_domains.insert(trimmed.to_string());
        }
    };

    let mut pool: Vec<&ServerNode> = Vec::new();
    if can_include_in_selector_pool(server) {
        let mut seen_ids: HashSet<String> = HashSet::new();
        seen_ids.insert(server.id.clone());
        pool.push(server);
        for candidate in pool_servers {
            if pool.len() >= 100 {
                break;
            }
            if candidate.id != server.id
                && can_include_in_selector_pool(candidate)
                && seen_ids.insert(candidate.id.clone())
            {
                pool.push(candidate);
            }
        }
    }

    if pool.len() > 1 {
        let mut used_tags: HashSet<String> = HashSet::new();
        let mut selector_tags: Vec<String> = Vec::with_capacity(pool.len());
        let mut active_tag = String::new();
        let mut temp_outbounds: Vec<Value> = Vec::new();

        for s in &pool {
            let base = node_tag(&s.id);
            let mut tag = base.clone();
            let mut suffix = 1usize;
            while !used_tags.insert(tag.clone()) {
                tag = format!("{}-{}", base, suffix);
                suffix += 1;
            }
            if s.id == server.id {
                active_tag = tag.clone();
            }
            selector_tags.push(tag.clone());
            node_tags.insert(s.id.clone(), tag.clone());
            record_server_addr(&s.address);
            append_server_outbound(s, &tag, settings, enable_frag, &mut temp_outbounds, &mut endpoints, &mut warnings);
        }

        outbounds.push(json!({
            "type": "selector",
            "tag": "proxy",
            "outbounds": selector_tags,
            "default": active_tag,
            "interrupt_exist_connections": true
        }));
        outbounds.extend(temp_outbounds);
    } else {
        record_server_addr(&server.address);
        append_server_outbound(server, "proxy", settings, enable_frag, &mut outbounds, &mut endpoints, &mut warnings);
    }
    if settings.transport_mode.has_tun()
        && settings.advanced.tun_enabled
        && !server.address.trim().is_empty()
        && !is_ip(server.address.trim())
    {
        let resolved = resolve_host_ip(server.address.trim(), server.port);
        if is_ip(&resolved) && !is_private_or_loopback_ip(&resolved) {
            server_ip_cidrs.insert(ip_cidr(&resolved));
        }
    }

    outbounds.push(json!({ "type": "direct", "tag": "direct" }));

    // ── dns (sing-box 1.14 compliant: neutral `local` resolver + `type: "hosts"`) ──
    let remote_dns_ip = routing
        .map(|r| r.remote_dns_ip.trim())
        .filter(|s| !s.is_empty())
        .unwrap_or("1.1.1.1");
    let domestic_dns_ip = routing
        .map(|r| r.domestic_dns_ip.trim())
        .filter(|s| !s.is_empty() && *s != "223.5.5.5");

    let local_server = match domestic_dns_ip {
        Some(ip) => json!({ "tag": "local", "type": "udp", "server": ip }),
        None => json!({ "tag": "local", "type": "local" }),
    };

    let mut dns_servers = vec![
        json!({
            "tag": "remote",
            "type": "https",
            "server": remote_dns_ip,
            "detour": "proxy"
        }),
        local_server,
    ];
    let mut dns_rules: Vec<Value> = Vec::new();
    if !server_domains.is_empty() {
        let domains: Vec<&String> = server_domains.iter().collect();
        dns_rules.push(json!({
            "domain": domains,
            "server": "local"
        }));
    }
    if let Some(r) = routing {
        if !r.dns_hosts.is_empty() {
            let mut predefined = Map::new();
            for (k, v) in &r.dns_hosts {
                predefined.insert(k.clone(), json!(v));
            }
            dns_servers.push(json!({
                "tag": "hosts",
                "type": "hosts",
                "predefined": predefined
            }));
            let domains: Vec<String> = r.dns_hosts.keys().cloned().collect();
            dns_rules.push(json!({
                "domain": domains,
                "server": "hosts"
            }));
        }
    }

    // ── route rules (1.14 action-based + mandatory default_domain_resolver) ──
    let mut rules: Vec<Value> = Vec::new();
    if settings.advanced.packet_sniffing {
        rules.push(json!({ "action": "sniff" }));
    }
    if settings.advanced.enable_dns_for_tun {
        rules.push(json!({ "protocol": "dns", "action": "hijack-dns" }));
    }
    if settings.advanced.bypass_local_addresses {
        rules.push(json!({ "ip_is_private": true, "outbound": "direct" }));
    }

    if !settings.per_app.blocked_apps.is_empty() {
        let mut b_names = Vec::new();
        let mut b_paths = Vec::new();
        for app in &settings.per_app.blocked_apps {
            let a = app.trim();
            if a.is_empty() { continue; }
            if a.contains('/') || a.contains('\\') { b_paths.push(a.to_string()); } else { b_names.push(a.to_string()); }
        }
        if !b_names.is_empty() { rules.push(json!({ "process_name": b_names, "action": "reject" })); }
        if !b_paths.is_empty() { rules.push(json!({ "process_path": b_paths, "action": "reject" })); }
    }

    if !server_ip_cidrs.is_empty() {
        let cidrs: Vec<&String> = server_ip_cidrs.iter().collect();
        rules.push(json!({ "ip_cidr": cidrs, "outbound": "direct" }));
    }
    if !server_domains.is_empty() {
        let domains: Vec<&String> = server_domains.iter().collect();
        rules.push(json!({ "domain": domains, "outbound": "direct" }));
    }

    let mut final_outbound = routing.map(|r| if r.global_proxy { "proxy" } else { "direct" }).unwrap_or("proxy");
    if settings.per_app.mode != PerAppMode::SystemDefault && !settings.per_app.selected_apps.is_empty() {
        let mut names = Vec::new();
        let mut paths = Vec::new();
        for app in &settings.per_app.selected_apps {
            let a = app.trim();
            if a.is_empty() { continue; }
            if a.contains('/') || a.contains('\\') { paths.push(a.to_string()); } else { names.push(a.to_string()); }
        }
        let target = match settings.per_app.mode {
            PerAppMode::OnlySelectedApps => {
                final_outbound = "direct";
                "proxy"
            }
            PerAppMode::BypassSelectedApps => "direct",
            PerAppMode::SystemDefault => "proxy",
        };
        if !names.is_empty() { rules.push(json!({ "process_name": names, "outbound": target })); }
        if !paths.is_empty() { rules.push(json!({ "process_path": paths, "outbound": target })); }
    }

    if let Some(r) = routing {
        for bucket in effective_route_order(r) {
            let (sites, ips, is_block, outbound) = match bucket.as_str() {
                "block" => (&r.block_sites, &r.block_ip, true, ""),
                "proxy" => (&r.proxy_sites, &r.proxy_ip, false, "proxy"),
                "direct" => (&r.direct_sites, &r.direct_ip, false, "direct"),
                _ => continue,
            };
            let cs = classify_sites(sites);
            let ci = classify_ips(ips);
            let mut emit = |mut m: Map<String, Value>| {
                if is_block {
                    m.insert("action".into(), json!("reject"));
                } else {
                    m.insert("outbound".into(), json!(outbound));
                }
                rules.push(Value::Object(m));
            };
            let mut domains = cs.domains;
            let mut domain_suffixes = cs.domain_suffixes;
            let mut rs_tags = Vec::new();
            for gs in &cs.geosites {
                if gs.eq_ignore_ascii_case("private") {
                    for d in PRIVATE_DOMAINS {
                        if !domains.iter().any(|x| x.eq_ignore_ascii_case(d)) {
                            domains.push((*d).to_string());
                        }
                    }
                    for sfx in PRIVATE_DOMAIN_SUFFIXES {
                        if !domain_suffixes.iter().any(|x| x.eq_ignore_ascii_case(sfx)) {
                            domain_suffixes.push((*sfx).to_string());
                        }
                    }
                } else {
                    rs_tags.push(add_rule_set("geosite", gs));
                }
            }
            for gi in &ci.geoips { rs_tags.push(add_rule_set("geoip", gi)); }
            if !domains.is_empty() {
                let mut m = Map::new();
                m.insert("domain".into(), json!(domains));
                emit(m);
            }
            if !domain_suffixes.is_empty() {
                let mut m = Map::new();
                m.insert("domain_suffix".into(), json!(domain_suffixes));
                emit(m);
            }
            if !cs.keywords.is_empty() {
                let mut m = Map::new();
                m.insert("domain_keyword".into(), json!(cs.keywords));
                emit(m);
            }
            if !cs.regexes.is_empty() {
                let mut m = Map::new();
                m.insert("domain_regex".into(), json!(cs.regexes));
                emit(m);
            }
            if !rs_tags.is_empty() {
                let mut m = Map::new();
                m.insert("rule_set".into(), json!(rs_tags));
                emit(m);
            }
            if ci.private {
                let mut m = Map::new();
                m.insert("ip_is_private".into(), json!(true));
                emit(m);
            }
            if !ci.cidrs.is_empty() {
                let mut m = Map::new();
                m.insert("ip_cidr".into(), json!(ci.cidrs));
                emit(m);
            }
        }
    }

    let mut route = Map::new();
    route.insert("auto_detect_interface".into(), json!(true));
    route.insert("default_domain_resolver".into(), json!("local"));
    if !rule_sets.is_empty() {
        route.insert("rule_set".into(), json!(rule_sets));
    }
    route.insert("rules".into(), json!(rules));
    route.insert("final".into(), json!(final_outbound));

    let mut log_obj = Map::new();
    match settings.log_level.as_str() {
        "none" => { log_obj.insert("disabled".into(), json!(true)); }
        lv @ ("error" | "warn" | "info" | "debug") => {
            log_obj.insert("level".into(), json!(lv));
            log_obj.insert("timestamp".into(), json!(true));
        }
        _ => {
            log_obj.insert("level".into(), json!("info"));
            log_obj.insert("timestamp".into(), json!(true));
        }
    }

    let mut dns_obj = Map::new();
    dns_obj.insert("servers".into(), json!(dns_servers));
    dns_obj.insert("rules".into(), json!(dns_rules));
    dns_obj.insert("final".into(), json!(if settings.advanced.use_local_dns { "local" } else { "remote" }));
    if settings.tunnel.preferred_ip_type == "ipv6" {
        dns_obj.insert("strategy".into(), json!("prefer_ipv6"));
    } else if settings.tunnel.preferred_ip_type == "ipv4" {
        dns_obj.insert("strategy".into(), json!("prefer_ipv4"));
    }

    let mut root = Map::new();
    root.insert("log".into(), Value::Object(log_obj));
    root.insert("dns".into(), Value::Object(dns_obj));
    root.insert("inbounds".into(), json!(inbounds));
    if !endpoints.is_empty() {
        root.insert("endpoints".into(), json!(endpoints));
    }
    root.insert("outbounds".into(), json!(outbounds));
    root.insert("route".into(), Value::Object(route));
    root.insert(
        "experimental".into(),
        json!({
            "clash_api": {
                "external_controller": format!("127.0.0.1:{}", settings.clash_api_port),
                "secret": api_secret
            }
        }),
    );

    let pretty = serde_json::to_string_pretty(&Value::Object(root)).map_err(|e| e.to_string())?;
    Ok((
        GeneratedConfigPreview {
            backend: CoreBackend::SingBox,
            effective_backend: CoreBackend::SingBox,
            auto_fallback_reason: None,
            mode: settings.transport_mode,
            primary_name: "sing-box.json".into(),
            primary_config: pretty,
            secondary_name: None,
            secondary_config: None,
            cli_args: vec!["run".into(), "--disable-color".into(), "-c".into(), "sing-box.json".into()],
            warnings,
        },
        node_tags,
    ))
}

fn build_singbox_multiplex(mux: &MultiplexerSettings) -> Option<Value> {
    if mux.concurrency < 0 {
        return None;
    }
    let mut obj = Map::new();
    obj.insert("enabled".into(), json!(true));
    obj.insert("protocol".into(), json!("h2mux"));
    if mux.concurrency > 0 {
        obj.insert("max_connections".into(), json!(mux.concurrency.clamp(1, 1024)));
    }
    Some(Value::Object(obj))
}

fn append_server_outbound(
    server: &ServerNode,
    tag: &str,
    settings: &AppSettings,
    enable_frag: bool,
    outbounds: &mut Vec<Value>,
    endpoints: &mut Vec<Value>,
    warnings: &mut Vec<String>,
) {
    match &server.config {
        ProtocolConfig::Vless(v) => {
            if v.transport.network == "xhttp" {
                warnings.push("Upstream sing-box does not support VLESS XHTTP transport.".into());
            }
            let mut ob = Map::new();
            ob.insert("type".into(), json!("vless"));
            ob.insert("tag".into(), json!(tag));
            ob.insert("server".into(), json!(server.address));
            ob.insert("server_port".into(), json!(server.port));
            ob.insert("uuid".into(), json!(v.uuid));
            if let Some(flow) = &v.flow {
                if !flow.is_empty() {
                    ob.insert("flow".into(), json!(flow));
                }
            }
            if let Some(tls) = build_tls(&v.tls, &server.address, enable_frag) {
                ob.insert("tls".into(), tls);
            }
            if let Some(tr) = build_transport(&v.transport) {
                ob.insert("transport".into(), tr);
            }
            if settings.tunnel.enable_multiplexer {
                if let Some(mux) = build_singbox_multiplex(&settings.tunnel.mux) {
                    ob.insert("multiplex".into(), mux);
                }
            }
            outbounds.push(Value::Object(ob));
        }
        ProtocolConfig::Trojan(t) => {
            if t.transport.network == "xhttp" {
                warnings.push("Upstream sing-box does not support Trojan XHTTP transport.".into());
            }
            let mut ob = Map::new();
            ob.insert("type".into(), json!("trojan"));
            ob.insert("tag".into(), json!(tag));
            ob.insert("server".into(), json!(server.address));
            ob.insert("server_port".into(), json!(server.port));
            ob.insert("password".into(), json!(t.password));
            if let Some(tls) = build_tls(&t.tls, &server.address, enable_frag) {
                ob.insert("tls".into(), tls);
            }
            if let Some(tr) = build_transport(&t.transport) {
                ob.insert("transport".into(), tr);
            }
            if settings.tunnel.enable_multiplexer {
                if let Some(mux) = build_singbox_multiplex(&settings.tunnel.mux) {
                    ob.insert("multiplex".into(), mux);
                }
            }
            outbounds.push(Value::Object(ob));
        }
        ProtocolConfig::Hysteria2(h) => {
            let mut ob = Map::new();
            ob.insert("type".into(), json!("hysteria2"));
            ob.insert("tag".into(), json!(tag));
            ob.insert("server".into(), json!(server.address));
            ob.insert("server_port".into(), json!(server.port));
            ob.insert("password".into(), json!(h.auth));
            if let Some(ports) = &h.ports {
                let server_ports: Vec<String> = ports
                    .split(',')
                    .map(|p| p.trim().replace('-', ":"))
                    .filter(|p| !p.is_empty())
                    .collect();
                if !server_ports.is_empty() {
                    ob.insert("server_ports".into(), json!(server_ports));
                }
            }
            if let Some(up) = h.up_mbps {
                ob.insert("up_mbps".into(), json!(up));
            }
            if let Some(down) = h.down_mbps {
                ob.insert("down_mbps".into(), json!(down));
            }
            if let Some(obfs) = &h.obfs {
                if !obfs.is_empty() {
                    ob.insert(
                        "obfs".into(),
                        json!({
                            "type": obfs,
                            "password": h.obfs_password.clone().unwrap_or_default()
                        }),
                    );
                }
            }
            let mut tls = Map::new();
            tls.insert("enabled".into(), json!(true));
            tls.insert(
                "server_name".into(),
                json!(h.sni.clone().unwrap_or_else(|| server.address.clone())),
            );
            if h.insecure {
                tls.insert("insecure".into(), json!(true));
            }
            if !h.alpn.is_empty() {
                tls.insert("alpn".into(), json!(h.alpn));
            }
            ob.insert("tls".into(), Value::Object(tls));
            outbounds.push(Value::Object(ob));
        }
        ProtocolConfig::WireGuard(w) => {
            let mut ep = Map::new();
            ep.insert("type".into(), json!("wireguard"));
            ep.insert("tag".into(), json!(tag));
            ep.insert(
                "address".into(),
                json!(if w.addresses.is_empty() {
                    vec!["10.0.0.2/32".to_string()]
                } else {
                    w.addresses.clone()
                }),
            );
            ep.insert("private_key".into(), json!(w.private_key));
            if let Some(mtu) = w.mtu {
                ep.insert("mtu".into(), json!(mtu));
            }
            let mut peer = Map::new();
            peer.insert("address".into(), json!(server.address));
            peer.insert("port".into(), json!(server.port));
            peer.insert("public_key".into(), json!(w.public_key));
            if let Some(psk) = &w.preshared_key {
                if !psk.is_empty() {
                    peer.insert("pre_shared_key".into(), json!(psk));
                }
            }
            peer.insert(
                "allowed_ips".into(),
                json!(if w.allowed_ips.is_empty() {
                    vec!["0.0.0.0/0".to_string(), "::/0".to_string()]
                } else {
                    w.allowed_ips.clone()
                }),
            );
            if let Some(res) = &w.reserved {
                peer.insert("reserved".into(), json!(res));
            }
            if let Some(ka) = w.keepalive {
                peer.insert("persistent_keepalive_interval".into(), json!(ka));
            }
            ep.insert("peers".into(), json!([Value::Object(peer)]));

            if let Some(awg) = &w.awg {
                if !awg.is_empty() {
                    let mut a = Map::new();
                    if let Some(v) = awg.jc { a.insert("jc".into(), json!(v)); }
                    if let Some(v) = awg.jmin { a.insert("jmin".into(), json!(v)); }
                    if let Some(v) = awg.jmax { a.insert("jmax".into(), json!(v)); }
                    if let Some(v) = awg.s1 { a.insert("s1".into(), json!(v)); }
                    if let Some(v) = awg.s2 { a.insert("s2".into(), json!(v)); }
                    if let Some(v) = awg.s3 { a.insert("s3".into(), json!(v)); }
                    if let Some(v) = awg.s4 { a.insert("s4".into(), json!(v)); }
                    for (k, val) in [("h1", &awg.h1), ("h2", &awg.h2), ("h3", &awg.h3), ("h4", &awg.h4)] {
                        if let Some(s) = val {
                            if let Ok(n) = s.parse::<u64>() {
                                a.insert(k.into(), json!(n));
                            } else {
                                a.insert(k.into(), json!(s));
                            }
                        }
                    }
                    for (k, val) in &awg.extra {
                        a.insert(k.clone(), json!(val));
                    }
                    ep.insert("awg".into(), Value::Object(a));
                    warnings.push(
                        "AmneziaWG obfuscation requires an AmneziaWG-patched sing-box fork (e.g. awgm-box). Vanilla upstream sing-box ignores or rejects the `awg` block."
                            .into(),
                    );
                }
            }
            endpoints.push(Value::Object(ep));
        }
    }
}

fn build_tls(t: &TlsConfig, fallback_sni: &str, fragment: bool) -> Option<Value> {
    if t.security == "none" || t.security.is_empty() {
        return None;
    }
    let mut tls = Map::new();
    tls.insert("enabled".into(), json!(true));
    tls.insert("server_name".into(), json!(t.sni.clone().unwrap_or_else(|| fallback_sni.to_string())));
    if t.insecure {
        tls.insert("insecure".into(), json!(true));
    }
    if fragment {
        tls.insert("fragment".into(), json!(true));
    }
    if !t.alpn.is_empty() {
        tls.insert("alpn".into(), json!(t.alpn));
    }
    if let Some(fp) = &t.fingerprint {
        if !fp.is_empty() {
            tls.insert("utls".into(), json!({ "enabled": true, "fingerprint": fp }));
        }
    } else if t.security == "reality" {
        tls.insert("utls".into(), json!({ "enabled": true, "fingerprint": "chrome" }));
    }
    if t.security == "reality" {
        tls.insert(
            "reality".into(),
            json!({
                "enabled": true,
                "public_key": t.reality_public_key.clone().unwrap_or_default(),
                "short_id": t.reality_short_id.clone().unwrap_or_default()
            }),
        );
    }
    Some(Value::Object(tls))
}

fn build_transport(tr: &TransportConfig) -> Option<Value> {
    match tr.network.as_str() {
        "ws" => {
            let mut m = Map::new();
            m.insert("type".into(), json!("ws"));
            if let Some(p) = &tr.path { m.insert("path".into(), json!(p)); }
            if let Some(h) = &tr.host { m.insert("headers".into(), json!({ "Host": h })); }
            if let Some(ed) = tr.early_data {
                m.insert("max_early_data".into(), json!(ed));
                m.insert("early_data_header_name".into(), json!("Sec-WebSocket-Protocol"));
            }
            Some(Value::Object(m))
        }
        "grpc" => {
            let mut m = Map::new();
            m.insert("type".into(), json!("grpc"));
            if let Some(s) = &tr.service_name { m.insert("service_name".into(), json!(s)); }
            Some(Value::Object(m))
        }
        "httpupgrade" => {
            let mut m = Map::new();
            m.insert("type".into(), json!("httpupgrade"));
            if let Some(p) = &tr.path { m.insert("path".into(), json!(p)); }
            if let Some(h) = &tr.host { m.insert("host".into(), json!(h)); }
            Some(Value::Object(m))
        }
        _ => None,
    }
}
