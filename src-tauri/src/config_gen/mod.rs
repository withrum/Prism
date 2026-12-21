//! Core config generator dispatcher (`sing-box`, `xray`, `tun2proxy`).

pub mod singbox;
pub mod tun2proxy;
pub mod xray;

use crate::models::*;
use std::net::{IpAddr, ToSocketAddrs};

pub const TUN_INTERFACE_NAME: &str = "prism0";

/// Generate configs/CLI args for the selected backend and transport mode.
pub fn generate_config(
    server: &ServerNode,
    settings: &AppSettings,
    routing: Option<&RoutingProfile>,
    api_secret: &str,
) -> Result<GeneratedConfigPreview, String> {
    let active_routing = if settings.routing_enabled { routing } else { None };
    match settings.core_backend {
        CoreBackend::SingBox => singbox::generate(server, settings, active_routing, api_secret),
        CoreBackend::Xray => xray::generate(server, settings, active_routing),
        CoreBackend::Tun2Proxy => tun2proxy::generate(server, settings, active_routing, api_secret),
    }
}

/// Resolve a hostname to an IPv4/IPv6 string for loop-prevention bypass rules.
/// Falls back to the raw host string if it is already an IP or DNS fails.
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

/// Parsed Happ rule entry classification.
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

    #[test]
    fn singbox_vless_reality_modern_schema() {
        let node = parser::parse_uri(
            "vless://11111111-1111-1111-1111-111111111111@vpn.example.com:443?security=reality&pbk=PUBKEY&sid=0102&sni=www.microsoft.com&fp=chrome&type=tcp&flow=xtls-rprx-vision#Test",
            None,
        )
        .unwrap();
        let mut settings = AppSettings::default();
        settings.transport_mode = TransportMode::TunProxy;
        settings.core_backend = CoreBackend::SingBox;
        settings.per_app = PerAppConfig {
            mode: PerAppMode::BypassSelectedApps,
            selected_apps: vec!["steam".into(), "/usr/bin/qbittorrent".into()],
            blocked_apps: vec!["telemetry".into()],
        };
        let mut profile = RoutingProfile::default_profile();
        profile.direct_sites = vec!["domain:local.test".into(), "geosite:cn".into()];
        profile.block_sites = vec!["keyword:doubleclick".into()];

        let preview = generate_config(&node, &settings, Some(&profile), "secret123").unwrap();
        let v: serde_json::Value = serde_json::from_str(&preview.primary_config).unwrap();

        let inbounds = v["inbounds"].as_array().unwrap();
        assert_eq!(inbounds.len(), 2);
        let tun = inbounds.iter().find(|i| i["type"] == "tun").unwrap();
        assert!(tun.get("sniff").is_none(), "deprecated sniff must not be on inbound");
        assert!(tun.get("inet4_address").is_none(), "deprecated inet4_address must not be used");
        assert!(tun["address"].is_array());
        assert_eq!(tun["interface_name"], "prism0");

        let rules = v["route"]["rules"].as_array().unwrap();
        assert_eq!(rules[0]["action"], "sniff");
        assert_eq!(rules[1]["action"], "hijack-dns");
        assert!(rules.iter().any(|r| r["process_name"] == serde_json::json!(["steam"])));
        assert!(rules.iter().any(|r| r["process_path"] == serde_json::json!(["/usr/bin/qbittorrent"])));
        assert!(rules.iter().any(|r| r["process_name"] == serde_json::json!(["telemetry"]) && r["action"] == "reject"));
        assert!(rules.iter().any(|r| r["action"] == "reject"));
        assert!(rules.iter().any(|r| r["ip_is_private"] == true && r["outbound"] == "direct"));
        assert!(v["route"]["rule_set"].as_array().unwrap().iter().any(|rs| rs["tag"] == "geosite-cn"));
        assert_eq!(v["experimental"]["clash_api"]["secret"], "secret123");
    }

    #[test]
    fn singbox_awg_emits_endpoint_and_warning() {
        let node = parser::parse_uri(
            "awg://PRIV@198.51.100.10:51820?publickey=PUB&address=10.0.0.2/32&jc=4&jmin=40&jmax=70&s1=15&s2=60&h1=11&h2=22&h3=33&h4=44#AWG",
            None,
        )
        .unwrap();
        let settings = AppSettings::default();
        let preview = generate_config(&node, &settings, None, "sec").unwrap();
        let v: serde_json::Value = serde_json::from_str(&preview.primary_config).unwrap();
        assert_eq!(v["endpoints"][0]["type"], "wireguard");
        assert_eq!(v["endpoints"][0]["tag"], "proxy");
        assert_eq!(v["endpoints"][0]["awg"]["jc"], 4);
        assert!(preview.warnings.iter().any(|w| w.contains("AmneziaWG")));
    }

    #[test]
    fn singbox_only_selected_apps_sets_final_direct() {
        let node = parser::parse_uri("hysteria2://pw@hy.example.com:443?sni=hy.example.com#HY", None).unwrap();
        let mut settings = AppSettings::default();
        settings.per_app = PerAppConfig {
            mode: PerAppMode::OnlySelectedApps,
            selected_apps: vec!["firefox".into()],
            blocked_apps: vec![],
        };
        let preview = generate_config(&node, &settings, None, "sec").unwrap();
        let v: serde_json::Value = serde_json::from_str(&preview.primary_config).unwrap();
        assert_eq!(v["route"]["final"], "direct");
        assert_eq!(v["outbounds"][0]["type"], "hysteria2");
        assert!(v["route"]["rules"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["process_name"] == serde_json::json!(["firefox"]) && r["outbound"] == "proxy"));
    }

    #[test]
    fn xray_xhttp_and_tun_and_rejects_hy2() {
        let node = parser::parse_uri(
            "vless://11111111-1111-1111-1111-111111111111@x.example.com:443?security=reality&pbk=PUB&sid=ab&sni=x.example.com&fp=chrome&type=xhttp&path=%2Fxhttp&host=x.example.com&mode=packet-up#X",
            None,
        )
        .unwrap();
        let mut settings = AppSettings::default();
        settings.core_backend = CoreBackend::Xray;
        settings.transport_mode = TransportMode::TunProxy;
        let preview = generate_config(&node, &settings, None, "sec").unwrap();
        let v: serde_json::Value = serde_json::from_str(&preview.primary_config).unwrap();
        let s = &v["outbounds"][0]["streamSettings"];
        assert_eq!(s["network"], "xhttp");
        assert_eq!(s["security"], "reality");
        assert_eq!(s["xhttpSettings"]["path"], "/xhttp");
        assert_eq!(s["xhttpSettings"]["mode"], "packet-up");
        assert!(v["inbounds"].as_array().unwrap().iter().any(|i| i["protocol"] == "tun"));

        let hy = parser::parse_uri("hysteria2://pw@h.example.com:443#HY", None).unwrap();
        assert!(generate_config(&hy, &settings, None, "sec").is_err());
    }

    #[test]
    fn tun2proxy_pairs_local_xray_for_xhttp() {
        let node = parser::parse_uri(
            "vless://11111111-1111-1111-1111-111111111111@198.51.100.5:443?security=reality&pbk=PUB&sid=ab&type=xhttp&path=%2Fx#X",
            None,
        )
        .unwrap();
        let mut settings = AppSettings::default();
        settings.core_backend = CoreBackend::Tun2Proxy;
        settings.transport_mode = TransportMode::TunProxy;
        let preview = generate_config(&node, &settings, None, "sec").unwrap();
        assert_eq!(preview.secondary_name.as_deref(), Some("xray.json"));
        assert!(preview.secondary_config.is_some());
        assert!(preview.cli_args.contains(&"--setup".to_string()));
        assert!(preview.cli_args.contains(&"198.51.100.5".to_string()));
        assert!(preview.cli_args.iter().any(|a| a.starts_with("socks5://127.0.0.1:")));
    }
}
