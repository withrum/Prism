//! Core config generator dispatcher (`sing-box`, `xray`, `tun2proxy`).

pub mod singbox;
pub mod tun2proxy;
pub mod xray;

use crate::models::*;
use std::net::{IpAddr, ToSocketAddrs};
use std::path::{Path, PathBuf};

pub const TUN_INTERFACE_NAME: &str = "prism0";

/// Returns `(effective_backend, auto_fallback_reason)`.
/// Never launches upstream `sing-box` on `XHTTP` nodes — routes transparently to `xray`.
pub fn resolve_effective_backend(
    server: &ServerNode,
    settings: &AppSettings,
) -> (CoreBackend, Option<String>) {
    let uses_xhttp = match &server.config {
        ProtocolConfig::Vless(v) => v.transport.network == "xhttp",
        ProtocolConfig::Trojan(t) => t.transport.network == "xhttp",
        _ => false,
    };
    if settings.core_backend == CoreBackend::SingBox {
        if server.raw_json.is_some() {
            return (
                CoreBackend::Xray,
                Some("Auto-switched to xray to run native Xray JSON node configuration.".into()),
            );
        }
        if uses_xhttp {
            return (
                CoreBackend::Xray,
                Some("Auto-switched to xray because sing-box does not support XHTTP transport.".into()),
            );
        }
    }
    (settings.core_backend, None)
}

/// Search common directories for `geoip.dat` / `geosite.dat` used by Xray.
pub fn find_xray_asset_dir(data_dir: &Path, xray_bin: Option<&Path>) -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    candidates.push(data_dir.join("cores"));
    if let Some(bin) = xray_bin {
        if let Some(parent) = bin.parent() {
            candidates.push(parent.to_path_buf());
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("binaries"));
            candidates.push(dir.to_path_buf());
        }
    }
    candidates.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("binaries"));

    candidates
        .into_iter()
        .find(|d| d.join("geoip.dat").is_file() || d.join("geosite.dat").is_file())
}

/// Generate configs/CLI args for the effective backend and transport mode.
pub fn generate_config(
    server: &ServerNode,
    settings: &AppSettings,
    routing: Option<&RoutingProfile>,
    api_secret: &str,
    asset_dir: Option<&Path>,
) -> Result<GeneratedConfigPreview, String> {
    let active_routing = if settings.routing_enabled { routing } else { None };
    let (effective, fallback_reason) = resolve_effective_backend(server, settings);

    let (has_geoip, has_geosite) = match asset_dir {
        Some(dir) => (dir.join("geoip.dat").is_file(), dir.join("geosite.dat").is_file()),
        None => (false, false),
    };

    let mut preview = match effective {
        CoreBackend::SingBox => singbox::generate(server, settings, active_routing, api_secret)?,
        CoreBackend::Xray => xray::generate(server, settings, active_routing, has_geoip, has_geosite)?,
        CoreBackend::Tun2Proxy => {
            tun2proxy::generate(server, settings, active_routing, api_secret, has_geoip, has_geosite)?
        }
    };
    preview.backend = settings.core_backend;
    preview.effective_backend = effective;
    preview.auto_fallback_reason = fallback_reason;
    Ok(preview)
}

pub fn resolve_host_ip(host: &str, port: u16) -> String {
    if host.parse::<IpAddr>().is_ok() {
        return host.to_string();
    }
    if let Ok(mut iter) = (host, port).to_socket_addrs() {
        let addrs: Vec<_> = iter.by_ref().collect();
        if let Some(v4) = addrs.iter().find(|a| a.is_ipv4()) {
            return v4.ip().to_string();
        }
        if let Some(any) = addrs.first() {
            return any.ip().to_string();
        }
    }
    host.to_string()
}

pub fn is_ip(host: &str) -> bool {
    host.parse::<IpAddr>().is_ok()
}

pub fn is_private_or_loopback_ip(ip_str: &str) -> bool {
    let Ok(ip) = ip_str.trim().parse::<IpAddr>() else {
        return false;
    };
    match ip {
        IpAddr::V4(v4) => {
            v4.is_private()
                || v4.is_loopback()
                || v4.is_link_local()
                || v4.is_unspecified()
                || v4.is_multicast()
                || v4.is_broadcast()
        }
        IpAddr::V6(v6) => {
            let s0 = v6.segments()[0];
            v6.is_loopback()
                || v6.is_unspecified()
                || v6.is_multicast()
                || (s0 & 0xfe00) == 0xfc00
                || (s0 & 0xffc0) == 0xfe80
        }
    }
}

pub fn ip_cidr(host: &str) -> String {
    match host.parse::<IpAddr>() {
        Ok(IpAddr::V4(_)) => format!("{}/32", host),
        Ok(IpAddr::V6(_)) => format!("{}/128", host),
        Err(_) => host.to_string(),
    }
}

pub fn effective_route_order(profile: &RoutingProfile) -> Vec<String> {
    let mut order = Vec::new();
    for item in &profile.route_order {
        let low = item.trim().to_lowercase();
        if matches!(low.as_str(), "block" | "proxy" | "direct") && !order.contains(&low) {
            order.push(low);
        }
    }
    for req in ["block", "proxy", "direct"] {
        if !order.iter().any(|s| s == req) {
            order.push(req.to_string());
        }
    }
    order
}

#[derive(Debug, Default)]
pub struct CompiledSites {
    pub domains: Vec<String>,
    pub domain_suffixes: Vec<String>,
    pub keywords: Vec<String>,
    pub regexes: Vec<String>,
    pub geosites: Vec<String>,
}

pub fn classify_sites(entries: &[String]) -> CompiledSites {
    let mut out = CompiledSites::default();
    for raw in entries {
        let e = raw.trim();
        if e.is_empty() {
            continue;
        }
        if let Some(v) = e.strip_prefix("full:") {
            out.domains.push(v.trim().to_string());
        } else if let Some(v) = e.strip_prefix("domain:") {
            out.domain_suffixes.push(v.trim().to_string());
        } else if let Some(v) = e.strip_prefix("keyword:") {
            out.keywords.push(v.trim().to_string());
        } else if let Some(v) = e.strip_prefix("regexp:") {
            out.regexes.push(v.trim().to_string());
        } else if let Some(v) = e.strip_prefix("geosite:") {
            out.geosites.push(v.trim().to_string());
        } else {
            out.domain_suffixes.push(e.to_string());
        }
    }
    out
}

#[derive(Debug, Default)]
pub struct CompiledIps {
    pub cidrs: Vec<String>,
    pub geoips: Vec<String>,
    pub private: bool,
}

pub fn classify_ips(entries: &[String]) -> CompiledIps {
    let mut out = CompiledIps::default();
    for raw in entries {
        let e = raw.trim();
        if e.is_empty() {
            continue;
        }
        if let Some(v) = e.strip_prefix("geoip:") {
            let tag = v.trim();
            if tag.eq_ignore_ascii_case("private") {
                out.private = true;
            } else {
                out.geoips.push(tag.to_string());
            }
        } else if e.contains('/') {
            out.cidrs.push(e.to_string());
        } else {
            out.cidrs.push(ip_cidr(e));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser;
    use crate::routing;
    use std::process::Command;

    const VALID_KEY: &str = "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA";

    fn singbox_bin() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("binaries/sing-box-x86_64-unknown-linux-gnu")
    }
    fn xray_bin() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("binaries/xray-x86_64-unknown-linux-gnu")
    }
    fn binaries_dir() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("binaries")
    }

    fn assert_singbox_valid(json: &str) {
        let path = std::env::temp_dir().join(format!("prism-sb-check-{}.json", uuid::Uuid::new_v4()));
        std::fs::write(&path, json).unwrap();
        let out = Command::new(singbox_bin())
            .args(["check", "--disable-color", "-c", &path.to_string_lossy()])
            .output()
            .expect("run sing-box check");
        let _ = std::fs::remove_file(&path);
        assert!(
            out.status.success(),
            "sing-box check failed ({}):\nSTDOUT: {}\nSTDERR: {}\nCONFIG:\n{}",
            out.status,
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr),
            json
        );
    }

    fn assert_xray_valid(json: &str, with_assets: bool) {
        let path = std::env::temp_dir().join(format!("prism-xr-check-{}.json", uuid::Uuid::new_v4()));
        std::fs::write(&path, json).unwrap();
        let mut cmd = Command::new(xray_bin());
        cmd.args(["run", "-test", "-config", &path.to_string_lossy()]);
        if with_assets {
            cmd.env("XRAY_LOCATION_ASSET", binaries_dir());
        } else {
            // Point to an empty dir so Xray cannot find bundled geoip/geosite.dat
            let empty = std::env::temp_dir().join(format!("prism-empty-assets-{}", uuid::Uuid::new_v4()));
            std::fs::create_dir_all(&empty).unwrap();
            cmd.env("XRAY_LOCATION_ASSET", &empty);
            let out = cmd.output().expect("run xray -test");
            let _ = std::fs::remove_dir_all(&empty);
            let _ = std::fs::remove_file(&path);
            assert!(
                out.status.success(),
                "xray -test (no geo-assets) failed ({}):\nSTDOUT: {}\nSTDERR: {}\nCONFIG:\n{}",
                out.status,
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr),
                json
            );
            return;
        }
        let out = cmd.output().expect("run xray -test");
        let _ = std::fs::remove_file(&path);
        assert!(
            out.status.success(),
            "xray -test failed ({}):\nSTDOUT: {}\nSTDERR: {}\nCONFIG:\n{}",
            out.status,
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr),
            json
        );
    }

    #[test]
    fn singbox_vless_reality_modern_schema_and_live_check() {
        let uri = format!(
            "vless://11111111-1111-1111-1111-111111111111@vpn.example.com:443?security=reality&pbk={}&sid=0102&sni=www.microsoft.com&fp=chrome&type=tcp&flow=xtls-rprx-vision#Test",
            VALID_KEY
        );
        let node = parser::parse_uri(&uri, None).unwrap();
        let mut settings = AppSettings::default();
        settings.transport_mode = TransportMode::TunProxy;
        settings.core_backend = CoreBackend::SingBox;
        settings.per_app = PerAppConfig {
            mode: PerAppMode::BypassSelectedApps,
            selected_apps: vec!["steam".into(), "/usr/bin/qbittorrent".into()],
            blocked_apps: vec!["telemetry".into()],
        };
        let profile = routing::parse_happ_routing_json(
            r#"{
                "Name": "WPN RU-Direct",
                "GlobalProxy": "true",
                "RouteOrder": "block-proxy-direct",
                "DirectSites": ["domain:local.test", "geosite:cn"],
                "DirectIp": ["geoip:private"],
                "BlockSites": ["keyword:doubleclick"],
                "DnsHosts": {"custom.local": "127.0.0.1"}
            }"#,
        )
        .unwrap();

        let preview = generate_config(&node, &settings, Some(&profile), "secret123", None).unwrap();
        let v: serde_json::Value = serde_json::from_str(&preview.primary_config).unwrap();

        assert_eq!(v["route"]["default_domain_resolver"], "local");
        assert_eq!(v["dns"]["servers"].as_array().unwrap().iter().find(|s| s["tag"] == "hosts").unwrap()["type"], "hosts");
        let rules = v["route"]["rules"].as_array().unwrap();
        assert_eq!(rules[0]["action"], "sniff");
        assert_eq!(rules[1]["action"], "hijack-dns");
        assert!(rules.iter().any(|r| r["process_name"] == serde_json::json!(["telemetry"]) && r["action"] == "reject"));
        assert!(rules.iter().any(|r| r["process_name"] == serde_json::json!(["steam"])));

        // Validate against REAL bundled sing-box 1.14.10!
        if singbox_bin().is_file() {
            assert_singbox_valid(&preview.primary_config);
        }
    }

    #[test]
    fn singbox_hysteria2_trojan_wireguard_pass_live_check() {
        let samples = [
            "hysteria2://pw@1.2.3.4:443?sni=example.com#HY",
            "trojan://pw@t.example.com:443?security=tls&sni=t.example.com&type=ws&path=%2Fws#TR",
            &format!("wg://{}=@198.51.100.1:51820?publickey={}=&address=10.0.0.2/32&mtu=1280&reserved=1,2,3&keepalive=25#WG", VALID_KEY, VALID_KEY),
        ];
        for mode in [TransportMode::ProxyOnly, TransportMode::TunOnly, TransportMode::TunProxy] {
            for uri in samples {
                let node = parser::parse_uri(uri, None).unwrap();
                let mut settings = AppSettings::default();
                settings.transport_mode = mode;
                let preview = generate_config(&node, &settings, Some(&RoutingProfile::default_profile()), "sec", None).unwrap();
                if singbox_bin().is_file() {
                    assert_singbox_valid(&preview.primary_config);
                }
            }
        }
    }

    #[test]
    fn xhttp_auto_routes_to_xray_and_never_spawns_singbox() {
        let uri = format!(
            "vless://11111111-1111-1111-1111-111111111111@x.example.com:443?security=reality&pbk={}&sid=ab&sni=x.example.com&fp=chrome&type=xhttp&path=%2Fxhttp&host=x.example.com&mode=packet-up#X",
            VALID_KEY
        );
        let node = parser::parse_uri(&uri, None).unwrap();
        let mut settings = AppSettings::default();
        settings.core_backend = CoreBackend::SingBox;
        settings.transport_mode = TransportMode::TunProxy;
        let (eff, reason) = resolve_effective_backend(&node, &settings);
        assert_eq!(eff, CoreBackend::Xray);
        assert!(reason.is_some());

        let profile = routing::parse_happ_routing_json(
            r#"{"Name":"WPN","GlobalProxy":"true","RouteOrder":"block-proxy-direct","DirectIp":["geoip:private"],"DirectSites":["geosite:private"]}"#,
        )
        .unwrap();

        // With bundled geo-assets:
        let p_assets = generate_config(&node, &settings, Some(&profile), "sec", Some(&binaries_dir())).unwrap();
        assert_eq!(p_assets.effective_backend, CoreBackend::Xray);
        if xray_bin().is_file() && binaries_dir().join("geoip.dat").is_file() {
            assert_xray_valid(&p_assets.primary_config, true);
        }

        // Without geo-assets (proves geoip:private expands cleanly instead of exit 23):
        let p_no_assets = generate_config(&node, &settings, Some(&profile), "sec", None).unwrap();
        if xray_bin().is_file() {
            assert_xray_valid(&p_no_assets.primary_config, false);
        }
    }

    #[test]
    fn tun2proxy_pairs_local_xray_for_xhttp_and_passes_live_check() {
        let uri = format!(
            "vless://11111111-1111-1111-1111-111111111111@198.51.100.5:443?security=reality&pbk={}&sid=ab&type=xhttp&path=%2Fx#X",
            VALID_KEY
        );
        let node = parser::parse_uri(&uri, None).unwrap();
        let mut settings = AppSettings::default();
        settings.core_backend = CoreBackend::Tun2Proxy;
        settings.transport_mode = TransportMode::TunProxy;
        let preview = generate_config(&node, &settings, Some(&RoutingProfile::default_profile()), "sec", Some(&binaries_dir())).unwrap();
        assert_eq!(preview.secondary_name.as_deref(), Some("xray.json"));
        let sec = preview.secondary_config.as_deref().unwrap();
        assert!(preview.cli_args.contains(&"--setup".to_string()));
        assert!(preview.cli_args.contains(&"198.51.100.5".to_string()));
        if xray_bin().is_file() && binaries_dir().join("geoip.dat").is_file() {
            assert_xray_valid(sec, true);
        }
    }

    #[test]
    fn singbox_awg_emits_endpoint_and_warning() {
        let node = parser::parse_uri(
            "awg://PRIV@198.51.100.10:51820?publickey=PUB&address=10.0.0.2/32&jc=4&jmin=40&jmax=70&s1=15&s2=60&h1=11&h2=22&h3=33&h4=44#AWG",
            None,
        )
        .unwrap();
        let settings = AppSettings::default();
        let preview = generate_config(&node, &settings, None, "sec", None).unwrap();
        let v: serde_json::Value = serde_json::from_str(&preview.primary_config).unwrap();
        assert_eq!(v["endpoints"][0]["type"], "wireguard");
        assert_eq!(v["endpoints"][0]["awg"]["jc"], 4);
        assert!(preview.warnings.iter().any(|w| w.contains("AmneziaWG")));
    }

    #[test]
    fn xray_rejects_hysteria2() {
        let hy = parser::parse_uri("hysteria2://pw@h.example.com:443#HY", None).unwrap();
        let mut settings = AppSettings::default();
        settings.core_backend = CoreBackend::Xray;
        assert!(generate_config(&hy, &settings, None, "sec", None).is_err());
    }

    #[test]
    fn singbox_selector_pool_passes_live_check_and_skips_xhttp() {
        let vless_ok = parser::parse_uri(
            &format!(
                "vless://11111111-1111-1111-1111-111111111111@v1.example.com:443?security=reality&pbk={}&sid=01&sni=www.microsoft.com&type=tcp#V1",
                VALID_KEY
            ),
            None,
        )
        .unwrap();
        let trojan_ok = parser::parse_uri("trojan://pw@t1.example.com:443?security=tls&sni=t1.example.com#T1", None).unwrap();
        let hy_ok = parser::parse_uri("hysteria2://pw@198.51.100.4:443?sni=hy.example.com#HY", None).unwrap();
        let wg_ok = parser::parse_uri(
            &format!("wg://{}=@198.51.100.5:51820?publickey={}=&address=10.0.0.2/32#WG", VALID_KEY, VALID_KEY),
            None,
        )
        .unwrap();
        let xhttp_skip = parser::parse_uri(
            &format!(
                "vless://22222222-2222-2222-2222-222222222222@x1.example.com:443?security=reality&pbk={}&sid=ab&type=xhttp&path=%2Fx#XH",
                VALID_KEY
            ),
            None,
        )
        .unwrap();
        let bad_reality_skip = parser::parse_uri(
            "vless://33333333-3333-3333-3333-333333333333@b1.example.com:443?security=reality&pbk=SHORT&sid=ab&type=tcp#BAD",
            None,
        )
        .unwrap();

        let pool = vec![vless_ok.clone(), trojan_ok.clone(), hy_ok.clone(), wg_ok.clone(), xhttp_skip, bad_reality_skip];
        let mut settings = AppSettings::default();
        settings.transport_mode = TransportMode::TunProxy;
        settings.core_backend = CoreBackend::SingBox;

        let (preview, node_tags) = singbox::generate_with_pool(&vless_ok, &pool, &settings, Some(&RoutingProfile::default_profile()), "sec123").unwrap();
        assert_eq!(node_tags.len(), 4, "expected only 4 valid non-xhttp nodes in selector pool");
        let v: serde_json::Value = serde_json::from_str(&preview.primary_config).unwrap();
        let selector = v["outbounds"].as_array().unwrap().iter().find(|o| o["tag"] == "proxy").unwrap();
        assert_eq!(selector["type"], "selector");
        assert_eq!(selector["outbounds"].as_array().unwrap().len(), 4);
        assert_eq!(selector["interrupt_exist_connections"], true);
        if singbox_bin().is_file() {
            assert_singbox_valid(&preview.primary_config);
        }
    }

    #[test]
    fn xray_tun_respects_enable_dns_for_tun_flag() {
        let node = parser::parse_uri(
            &format!(
                "vless://11111111-1111-1111-1111-111111111111@x.example.com:443?security=reality&pbk={}&sid=ab&sni=x.example.com&type=xhttp&path=%2Fx#X",
                VALID_KEY
            ),
            None,
        )
        .unwrap();
        let mut settings = AppSettings::default();
        settings.core_backend = CoreBackend::Xray;
        settings.transport_mode = TransportMode::TunOnly;
        settings.advanced.enable_dns_for_tun = false;

        let preview = generate_config(&node, &settings, None, "sec", Some(&binaries_dir())).unwrap();
        let v: serde_json::Value = serde_json::from_str(&preview.primary_config).unwrap();
        let tun = v["inbounds"].as_array().unwrap().iter().find(|i| i["protocol"] == "tun").unwrap();
        assert_eq!(tun["settings"]["autoSystemDnsToGateway"], false);
        if xray_bin().is_file() {
            assert_xray_valid(&preview.primary_config, true);
        }

        settings.advanced.enable_dns_for_tun = true;
        let preview_on = generate_config(&node, &settings, None, "sec", Some(&binaries_dir())).unwrap();
        let v_on: serde_json::Value = serde_json::from_str(&preview_on.primary_config).unwrap();
        let tun_on = v_on["inbounds"].as_array().unwrap().iter().find(|i| i["protocol"] == "tun").unwrap();
        assert_eq!(tun_on["settings"]["autoSystemDnsToGateway"], true);
        if xray_bin().is_file() {
            assert_xray_valid(&preview_on.primary_config, true);
        }
    }

    #[test]
    fn xray_raw_json_node_preserves_provider_tweaks_and_passes_live_check() {
        let json_sub = r#"[{
            "remarks": "Test #1",
            "dns": {
                "tag": "dns_q",
                "servers": ["https://94.140.14.14/dns-query"]
            },
            "inbounds": [
                { "tag": "provider-socks", "protocol": "socks", "listen": "127.0.0.1", "port": 1080 }
            ],
            "outbounds": [
                {
                    "protocol": "vless",
                    "tag": "custom-out",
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
                        },
                        "finalmask": {
                            "tcp": [{
                                "type": "fragment",
                                "settings": { "packets": "tlshello", "length": "50-100", "delay": "5-10" }
                            }]
                        }
                    }
                },
                { "protocol": "freedom", "tag": "direct" }
            ]
        }]"#;
        let payload = parser::parse_text_payload(json_sub, Some("wpn"));
        assert_eq!(payload.servers.len(), 1, "errors: {:?}", payload.errors);
        let node = &payload.servers[0];

        let mut settings = AppSettings::default();
        settings.core_backend = CoreBackend::SingBox;
        settings.transport_mode = TransportMode::TunProxy;
        settings.tunnel.enable_fragmentation = true;
        settings.tunnel.socks.port = 11808;
        settings.tunnel.http.enabled = true;
        settings.tunnel.http.port = 11809;

        let (eff, reason) = resolve_effective_backend(node, &settings);
        assert_eq!(eff, CoreBackend::Xray);
        assert!(reason.is_some());
        assert_eq!(tun2proxy::paired_proxy_backend(node), CoreBackend::Xray);
        assert!(!singbox::can_include_in_selector_pool(node));

        let profile = routing::parse_happ_routing_json(
            r#"{"Name":"WPN","GlobalProxy":"true","RouteOrder":"block-proxy-direct","DirectIp":["geoip:private"],"DirectSites":["domain:example.org"]}"#,
        )
        .unwrap();

        let p_assets = generate_config(node, &settings, Some(&profile), "sec", Some(&binaries_dir())).unwrap();
        let v: serde_json::Value = serde_json::from_str(&p_assets.primary_config).unwrap();
        assert!(v.get("remarks").is_none(), "remarks must be stripped before passing to xray");
        assert_eq!(v["dns"]["tag"], "dns_q");
        assert_eq!(v["dns"]["servers"][0], "https://94.140.14.14/dns-query");
        assert_eq!(v["outbounds"][0]["streamSettings"]["xhttpSettings"]["extra"]["xPaddingBytes"], "100-1000");
        assert_eq!(v["outbounds"][0]["streamSettings"]["finalmask"]["tcp"][0]["settings"]["length"], "50-100");
        assert_eq!(v["log"]["loglevel"], "info");
        assert!(v["stats"].is_object());
        assert_eq!(v["policy"]["system"]["statsOutboundUplink"], true);
        assert_eq!(v["policy"]["system"]["statsOutboundDownlink"], true);

        let inbounds = v["inbounds"].as_array().unwrap();
        assert!(inbounds.iter().any(|i| i["tag"] == "socks-in" && i["port"] == 11808));
        assert!(inbounds.iter().any(|i| i["tag"] == "http-in" && i["port"] == 11809));
        assert!(inbounds.iter().any(|i| i["tag"] == "tun-in"));
        assert!(!inbounds.iter().any(|i| i["tag"] == "provider-socks"));

        let rules = v["routing"]["rules"].as_array().unwrap();
        assert!(rules.iter().any(|r| r["outboundTag"] == "custom-out"), "default routing must point to provider proxy tag");

        if xray_bin().is_file() && binaries_dir().join("geoip.dat").is_file() {
            assert_xray_valid(&p_assets.primary_config, true);
        }
        let p_no_assets = generate_config(node, &settings, Some(&profile), "sec", None).unwrap();
        if xray_bin().is_file() {
            assert_xray_valid(&p_no_assets.primary_config, false);
        }
    }

    #[test]
    fn legacy_server_node_without_raw_json_deserializes() {
        let legacy = serde_json::json!({
            "id": "abc",
            "subscription_id": null,
            "name": "Legacy",
            "protocol": "trojan",
            "address": "example.com",
            "port": 443,
            "raw_uri": "trojan://pw@example.com:443#Legacy",
            "config": {
                "kind": "trojan",
                "password": "pw",
                "tls": { "security": "tls" },
                "transport": { "network": "tcp" }
            },
            "added_at": 1
        });
        let node: ServerNode = serde_json::from_value(legacy).unwrap();
        assert!(node.raw_json.is_none());
        assert_eq!(node.protocol_tag(), "TROJAN / TLS");
    }
}
