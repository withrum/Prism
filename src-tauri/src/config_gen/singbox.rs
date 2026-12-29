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
    generate_with_pool_and_opts(
        server,
        &[],
        settings,
        routing,
        api_secret,
        &CoreGenOptions::default(),
    )
    .map(|(p, _)| p)
}

pub fn generate_with_opts(
    server: &ServerNode,
    settings: &AppSettings,
    routing: Option<&RoutingProfile>,
    api_secret: &str,
    opts: &CoreGenOptions,
) -> Result<GeneratedConfigPreview, String> {
    generate_with_pool_and_opts(server, &[], settings, routing, api_secret, opts).map(|(p, _)| p)
}

pub fn is_valid_rule_set_tag(tag_suffix: &str) -> bool {
    !tag_suffix.is_empty()
        && tag_suffix.len() <= 128
        && !tag_suffix.contains("..")
        && tag_suffix
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '@' | '-'))
}

pub fn generate_with_pool(
    server: &ServerNode,
    pool_servers: &[ServerNode],
    settings: &AppSettings,
    routing: Option<&RoutingProfile>,
    api_secret: &str,
) -> Result<(GeneratedConfigPreview, HashMap<String, String>), String> {
    generate_with_pool_and_opts(
        server,
        pool_servers,
        settings,
        routing,
        api_secret,
        &CoreGenOptions::default(),
    )
}

pub fn generate_with_pool_and_opts(
    server: &ServerNode,
    pool_servers: &[ServerNode],
    settings: &AppSettings,
    routing: Option<&RoutingProfile>,
    api_secret: &str,
    opts: &CoreGenOptions,
) -> Result<(GeneratedConfigPreview, HashMap<String, String>), String> {
    let mut warnings = Vec::new();
    let mut rule_sets: Vec<Value> = Vec::new();
    let mut seen_sets: HashSet<String> = HashSet::new();

    let mut add_rule_set = |kind: &str, tag_suffix: &str, warnings: &mut Vec<String>| -> Option<String> {
        let mut suffix = tag_suffix.trim().to_string();
        if kind == "geosite" && suffix.eq_ignore_ascii_case("ru") {
            let msg = "Mapped `geosite:ru` to `geosite:category-ru` for SagerNet/sing-geosite compatibility.".to_string();
            if !warnings.contains(&msg) {
                warnings.push(msg);
            }
            suffix = "category-ru".to_string();
        }
        if !is_valid_rule_set_tag(&suffix) {
            let msg = format!("Skipped invalid rule-set tag `{}:{}`.", kind, suffix);
            if !warnings.contains(&msg) {
                warnings.push(msg);
            }
            return None;
        }
        let suffix_lower = suffix.to_ascii_lowercase();
        let tag = format!("{}-{}", kind, suffix_lower);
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
        Some(tag)
    };

    // ── inbounds ──
    let listen_addr = settings.effective_listen_addr();
    let socks_port = settings.effective_socks_port();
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
        let mut excluded: Vec<String> = Vec::new();
        for raw in &settings.advanced.excluded_routes {
            let t = raw.trim();
            if t.is_empty() {
                continue;
            }
            if !is_valid_ip_or_cidr(t) {
                warnings.push(format!(
                    "Skipped invalid excluded route `{}` (expected IP or CIDR).",
                    t
                ));
                continue;
            }
            excluded.push(t.to_string());
        }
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
                record_server_addr(&s.address);
            }
            selector_tags.push(tag.clone());
            node_tags.insert(s.id.clone(), tag.clone());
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
    let custom_resolver = parse_server_resolver(&settings.advanced);
    if opts.kill_switch_active {
        for cached in &opts.cached_server_ips {
            if is_ip(cached) && !is_private_or_loopback_ip(cached) {
                server_ip_cidrs.insert(ip_cidr(cached));
            }
        }
    } else if settings.transport_mode.has_tun()
        && settings.advanced.tun_enabled
        && settings.advanced.enable_server_resolving
        && custom_resolver.is_none()
        && !server.address.trim().is_empty()
        && !is_ip(server.address.trim())
    {
        let resolved = resolve_host_ip(server.address.trim(), server.port);
        if is_ip(&resolved) && !is_private_or_loopback_ip(&resolved) {
            server_ip_cidrs.insert(ip_cidr(&resolved));
        }
    }

    let mut direct_out = json!({ "type": "direct", "tag": "direct" });
    if let Some(mark) = opts.linux_fwmark {
        if let Value::Object(ref mut m) = direct_out {
            m.insert("routing_mark".into(), json!(mark));
        }
    }
    outbounds.push(direct_out);

    // Stamp `routing_mark` on every real protocol outbound & endpoint (never on `selector`).
    if let Some(mark) = opts.linux_fwmark {
        for ob in &mut outbounds {
            if let Value::Object(ref mut m) = ob {
                let kind = m.get("type").and_then(|v| v.as_str()).unwrap_or("");
                if !matches!(kind, "selector" | "urltest" | "block" | "dns") {
                    m.insert("routing_mark".into(), json!(mark));
                }
            }
        }
        for ep in &mut endpoints {
            if let Value::Object(ref mut m) = ep {
                m.insert("routing_mark".into(), json!(mark));
            }
        }
    }

    // ── dns (sing-box 1.14 compliant: RemoteDNS, DomesticDNS, FakeIP, Hosts) ──
    let build_singbox_dns = |tag: &str,
                             dns_type: &str,
                             domain_raw: &str,
                             ip_raw: &str,
                             detour: Option<&str>,
                             is_domestic: bool|
     -> Value {
        let dt = dns_type.trim().to_ascii_lowercase();
        let ip_clean = ip_raw.trim();
        let valid_ip = ip_clean.parse::<IpAddr>().ok().map(|x| x.to_string());
        let dom_clean = domain_raw.trim();

        let parsed_dom = if dom_clean.is_empty() {
            None
        } else if dom_clean.contains("://") {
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
                Some("/dns-query".to_string())
            } else {
                None
            };
            Some((scheme.to_string(), dom_clean.to_string(), None, path))
        } else {
            None
        };

        if dt == "local" || (is_domestic && valid_ip.is_none() && parsed_dom.is_none()) {
            return json!({ "tag": tag, "type": "local" });
        }

        let sb_type: String = match dt.as_str() {
            "dot" | "tls" => "tls".into(),
            "doq" | "quic" => "quic".into(),
            "dou" | "udp" => "udp".into(),
            "doh" | "https" | "" => {
                if parsed_dom.is_none() && valid_ip.is_some() && is_domestic {
                    "udp".into()
                } else if let Some((ref s, _, _, _)) = parsed_dom {
                    s.clone()
                } else {
                    "https".into()
                }
            }
            _ => "https".into(),
        };

        let mut obj = Map::new();
        obj.insert("tag".into(), json!(tag));
        obj.insert("type".into(), json!(sb_type));

        match (valid_ip, parsed_dom) {
            (Some(ip), Some((_, host, port, path))) => {
                obj.insert("server".into(), json!(ip));
                if let Some(p) = port {
                    obj.insert("server_port".into(), json!(p));
                }
                if matches!(sb_type.as_str(), "https" | "h3") {
                    obj.insert("path".into(), json!(path.unwrap_or_else(|| "/dns-query".into())));
                }
                if matches!(sb_type.as_str(), "https" | "tls" | "quic" | "h3") {
                    obj.insert("tls".into(), json!({ "enabled": true, "server_name": host }));
                }
            }
            (Some(ip), None) => {
                obj.insert("server".into(), json!(ip));
                if sb_type == "https" {
                    obj.insert("path".into(), json!("/dns-query"));
                }
            }
            (None, Some((_, host, port, path))) => {
                obj.insert("server".into(), json!(host));
                if let Some(p) = port {
                    obj.insert("server_port".into(), json!(p));
                }
                if matches!(sb_type.as_str(), "https" | "h3") {
                    obj.insert("path".into(), json!(path.unwrap_or_else(|| "/dns-query".into())));
                }
                if !is_domestic {
                    obj.insert("domain_resolver".into(), json!("local"));
                }
            }
            (None, None) => {
                if is_domestic {
                    return json!({ "tag": tag, "type": "local" });
                }
                obj.insert("server".into(), json!("1.1.1.1"));
            }
        }

        if let Some(d) = detour {
            obj.insert("detour".into(), json!(d));
        }
        Value::Object(obj)
    };

    let (remote_type, remote_dom, remote_ip, dom_type, dom_dom, dom_ip, fake_dns_enabled) = match routing {
        Some(r) => (
            r.remote_dns_type.as_str(),
            r.remote_dns_domain.as_str(),
            if r.remote_dns_ip.trim().is_empty() && r.remote_dns_domain.trim().is_empty() {
                "1.1.1.1"
            } else {
                r.remote_dns_ip.as_str()
            },
            r.domestic_dns_type.as_str(),
            r.domestic_dns_domain.as_str(),
            r.domestic_dns_ip.as_str(),
            r.enable_fake_dns,
        ),
        None => ("DoH", "", "1.1.1.1", "Local", "", "", false),
    };

    let remote_server = build_singbox_dns("remote", remote_type, remote_dom, remote_ip, Some("proxy"), false);
    let mut local_server = build_singbox_dns("local", dom_type, dom_dom, dom_ip, None, true);
    let mut bootstrap_is_local_type = local_server
        .get("type")
        .and_then(|t| t.as_str())
        .map(|t| matches!(t, "local" | "udp"))
        .unwrap_or(true);
    if let Some(mark) = opts.linux_fwmark {
        if !bootstrap_is_local_type {
            if let Value::Object(ref mut m) = local_server {
                m.insert("routing_mark".into(), json!(mark));
            }
        }
    }

    let mut dns_servers = vec![remote_server, local_server];
    let mut default_resolver_tag = "local";
    let mut dns_rules: Vec<Value> = Vec::new();
    let mut custom_resolver_host: Option<String> = None;
    let mut bootstrap_dns_tag: Option<String> = None;
    if let Some(ref spec) = custom_resolver {
        let mut sr = Map::new();
        sr.insert("tag".into(), json!("server_resolver"));
        match (&spec.ip, &spec.domain) {
            (Some(ip), Some(dom)) => {
                let ip_str = ip.to_string();
                sr.insert("type".into(), json!(dom.scheme));
                sr.insert("server".into(), json!(ip_str));
                if let Some(port) = dom.port {
                    sr.insert("server_port".into(), json!(port));
                }
                if let Some(ref path) = dom.path {
                    sr.insert("path".into(), json!(path));
                }
                sr.insert(
                    "tls".into(),
                    json!({ "enabled": true, "server_name": dom.host }),
                );
                if !is_private_or_loopback_ip(&ip_str) {
                    server_ip_cidrs.insert(ip_cidr(&ip_str));
                }
            }
            (Some(ip), None) => {
                let ip_str = ip.to_string();
                sr.insert("type".into(), json!("udp"));
                sr.insert("server".into(), json!(ip_str));
                if !is_private_or_loopback_ip(&ip_str) {
                    server_ip_cidrs.insert(ip_cidr(&ip_str));
                }
            }
            (None, Some(dom)) => {
                sr.insert("type".into(), json!(dom.scheme));
                sr.insert("server".into(), json!(dom.host));
                if let Some(port) = dom.port {
                    sr.insert("server_port".into(), json!(port));
                }
                if let Some(ref path) = dom.path {
                    sr.insert("path".into(), json!(path));
                }
                sr.insert("domain_resolver".into(), json!("local"));
                custom_resolver_host = Some(dom.host.clone());
                server_domains.insert(dom.host.clone());
            }
            (None, None) => {}
        }
        if let Some(mark) = opts.linux_fwmark {
            sr.insert("routing_mark".into(), json!(mark));
        }
        dns_servers.push(Value::Object(sr));
        default_resolver_tag = "server_resolver";
        bootstrap_dns_tag = Some("server_resolver".to_string());
    } else if opts.kill_switch_active {
        // Under Kill Switch, NEVER use `type: "local"` (OS stub resolver) to resolve VPN server domains.
        // When paired with tun2proxy and no cached IP exists, align bootstrap DoH with 1.1.1.1 so
        // paired proxy resolution and `tun2proxy --bypass` agree on CDN/GeoDNS IPs.
        let plan = if opts.for_tun2proxy_paired && opts.cached_server_ips.is_empty() {
            BootstrapDnsPlan {
                scheme: "https".into(),
                ip: "1.1.1.1".parse().ok(),
                domain: None,
                port: None,
                path: Some("/dns-query".into()),
            }
        } else {
            resolve_bootstrap_dns_for_killswitch(&settings.advanced, &opts.bootstrap_dns_ips)
        };
        let mut bs = Map::new();
        bs.insert("tag".into(), json!("bootstrap"));
        bs.insert("type".into(), json!(plan.scheme));
        if let Some(ip) = plan.ip {
            let ip_str = ip.to_string();
            bs.insert("server".into(), json!(ip_str));
            if let Some(p) = plan.port {
                bs.insert("server_port".into(), json!(p));
            }
            if matches!(plan.scheme.as_str(), "https" | "h3") {
                bs.insert(
                    "path".into(),
                    json!(plan.path.as_deref().unwrap_or("/dns-query")),
                );
            }
            if let Some(ref dom) = plan.domain {
                bs.insert("tls".into(), json!({ "enabled": true, "server_name": dom }));
            }
            if opts.for_tun2proxy_paired && !is_private_or_loopback_ip(&ip_str) {
                server_ip_cidrs.insert(ip_cidr(&ip_str));
            }
        } else if let Some(ref dom) = plan.domain {
            bs.insert("server".into(), json!(dom));
            if matches!(plan.scheme.as_str(), "https" | "h3") {
                bs.insert(
                    "path".into(),
                    json!(plan.path.as_deref().unwrap_or("/dns-query")),
                );
            }
        }
        if let Some(mark) = opts.linux_fwmark {
            bs.insert("routing_mark".into(), json!(mark));
        }
        dns_servers.push(Value::Object(bs));
        default_resolver_tag = "bootstrap";
        bootstrap_dns_tag = Some("bootstrap".to_string());
        bootstrap_is_local_type = false;
    }

    // In tun2proxy paired mode under Kill Switch, allow direct access to DoH bootstrap IP (1.1.1.1)
    // so Prism can resolve VPN hostnames through the paired SOCKS5 proxy before spawning tun2proxy.
    if opts.kill_switch_active && opts.for_tun2proxy_paired {
        let plan = resolve_bootstrap_dns_for_killswitch(&settings.advanced, &opts.bootstrap_dns_ips);
        if let Some(ip_str) = plan.primary_ip() {
            if !is_private_or_loopback_ip(&ip_str) {
                server_ip_cidrs.insert(ip_cidr(&ip_str));
            }
        }
        // Also ensure fallback 1.1.1.1 is reachable directly for DoH-over-SOCKS5 bootstrap.
        server_ip_cidrs.insert("1.1.1.1/32".to_string());
    }

    if let Some(ref rh) = custom_resolver_host {
        dns_rules.push(json!({
            "domain": [rh],
            "server": if opts.kill_switch_active && !bootstrap_is_local_type {
                "bootstrap"
            } else {
                "local"
            }
        }));
    }
    let vpn_domains: Vec<&String> = server_domains
        .iter()
        .filter(|d| custom_resolver_host.as_deref() != Some(d.as_str()))
        .collect();
    if !vpn_domains.is_empty() {
        dns_rules.push(json!({
            "domain": vpn_domains,
            "server": default_resolver_tag
        }));
    }
    let _ = bootstrap_dns_tag;
    let domestic_dns_target = if opts.kill_switch_active
        && dns_servers
            .iter()
            .find(|s| s.get("tag").and_then(|t| t.as_str()) == Some("local"))
            .and_then(|s| s.get("type").and_then(|t| t.as_str()))
            .map(|t| matches!(t, "local" | "udp"))
            .unwrap_or(true)
    {
        warnings.push(
            "Kill Switch active: Domestic plain/local DNS routed via `remote` tunnel DNS to prevent leaks."
                .into(),
        );
        "remote"
    } else {
        "local"
    };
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
        // Route DirectSites domains through Domestic DNS (`local`).
        let direct_cs = classify_sites(&r.direct_sites);
        let mut d_domains = direct_cs.domains;
        let mut d_suffixes = direct_cs.domain_suffixes;
        let mut d_rs_tags = Vec::new();
        for gs in &direct_cs.geosites {
            if gs.eq_ignore_ascii_case("private") {
                for d in PRIVATE_DOMAINS {
                    if !d_domains.iter().any(|x| x.eq_ignore_ascii_case(d)) {
                        d_domains.push((*d).to_string());
                    }
                }
                for sfx in PRIVATE_DOMAIN_SUFFIXES {
                    if !d_suffixes.iter().any(|x| x.eq_ignore_ascii_case(sfx)) {
                        d_suffixes.push((*sfx).to_string());
                    }
                }
            } else {
                if let Some(tag) = add_rule_set("geosite", gs, &mut warnings) {
                    d_rs_tags.push(tag);
                }
            }
        }
        if !d_domains.is_empty() {
            dns_rules.push(json!({ "domain": d_domains, "server": domestic_dns_target }));
        }
        if !d_suffixes.is_empty() {
            dns_rules.push(json!({ "domain_suffix": d_suffixes, "server": domestic_dns_target }));
        }
        if !direct_cs.keywords.is_empty() {
            dns_rules.push(json!({ "domain_keyword": direct_cs.keywords, "server": domestic_dns_target }));
        }
        if !direct_cs.regexes.is_empty() {
            dns_rules.push(json!({ "domain_regex": direct_cs.regexes, "server": domestic_dns_target }));
        }
        if !d_rs_tags.is_empty() {
            dns_rules.push(json!({ "rule_set": d_rs_tags, "server": domestic_dns_target }));
        }
    }
    if fake_dns_enabled {
        dns_servers.push(json!({
            "tag": "fakeip",
            "type": "fakeip",
            "inet4_range": "198.18.0.0/15",
            "inet6_range": "fc00::/18"
        }));
        dns_rules.push(json!({
            "query_type": ["A", "AAAA"],
            "server": "fakeip"
        }));
    }

    // ── route rules (1.14 action-based + mandatory default_domain_resolver) ──
    let mut rules: Vec<Value> = Vec::new();
    if settings.advanced.packet_sniffing {
        rules.push(json!({ "action": "sniff" }));
    }
    if settings.advanced.enable_dns_for_tun || opts.kill_switch_active {
        rules.push(json!({ "protocol": "dns", "action": "hijack-dns" }));
    }
    let ks_blocks_lan = opts.kill_switch_active && !settings.tunnel.kill_switch.allow_lan;
    if ks_blocks_lan {
        rules.push(json!({ "ip_is_private": true, "action": "reject" }));
    } else if settings.advanced.bypass_local_addresses {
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
    if settings.tunnel.preferred_ip_type == "ipv4" {
        rules.push(json!({ "ip_cidr": ["::/0"], "action": "reject" }));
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
                    if let Some(tag) = add_rule_set("geosite", gs, &mut warnings) {
                        rs_tags.push(tag);
                    }
                }
            }
            for gi in &ci.geoips {
                if let Some(tag) = add_rule_set("geoip", gi, &mut warnings) {
                    rs_tags.push(tag);
                }
            }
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
            if ci.private && !(ks_blocks_lan && !is_block && outbound == "direct") {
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
    route.insert("default_domain_resolver".into(), json!(default_resolver_tag));
    if let Some(mark) = opts.linux_fwmark {
        route.insert("default_mark".into(), json!(mark));
    }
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

    let dns_final = if settings.advanced.use_local_dns && !opts.kill_switch_active {
        "local"
    } else {
        "remote"
    };
    let mut dns_obj = Map::new();
    dns_obj.insert("servers".into(), json!(dns_servers));
    dns_obj.insert("rules".into(), json!(dns_rules));
    dns_obj.insert("final".into(), json!(dns_final));
    if fake_dns_enabled {
        dns_obj.insert("independent_cache".into(), json!(true));
    }
    if settings.tunnel.preferred_ip_type == "ipv6" {
        dns_obj.insert("strategy".into(), json!("prefer_ipv6"));
    } else if settings.tunnel.preferred_ip_type == "ipv4" {
        dns_obj.insert("strategy".into(), json!("ipv4_only"));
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
