//! Core config generator dispatcher (`sing-box`, `xray`, `tun2proxy`).

pub mod geodata;
pub mod singbox;
pub mod tun2proxy;
pub mod xray;

pub use geodata::{parse_geodata_codes_bytes, parse_geodata_codes_file, XrayGeoAssets};

use crate::models::*;
use std::net::{IpAddr, ToSocketAddrs};
use std::path::{Path, PathBuf};

pub const TUN_INTERFACE_NAME: &str = "prism0";

/// gRPC `serviceName` that starts with `/` is an Xray-style *custom full path*
/// (`/api/v1/sync` -> `:path = /api/v1/sync`). sing-box can only emit `/<service_name>/Tun`,
/// so such nodes handshake fine but the server answers 404 and no data ever flows.
pub fn grpc_custom_path(tr: &TransportConfig) -> bool {
    tr.network == "grpc"
        && tr
            .service_name
            .as_deref()
            .map(|s| s.trim_start().starts_with('/'))
            .unwrap_or(false)
}

/// Transports that upstream sing-box cannot speak correctly and that must run on Xray.
pub fn requires_xray_transport(server: &ServerNode) -> bool {
    match &server.config {
        ProtocolConfig::Vless(v) => v.transport.network == "xhttp" || grpc_custom_path(&v.transport),
        ProtocolConfig::Trojan(t) => t.transport.network == "xhttp" || grpc_custom_path(&t.transport),
        _ => false,
    }
}

/// Returns `(effective_backend, auto_fallback_reason)`.
/// Never launches upstream `sing-box` on `XHTTP` nodes — routes transparently to `xray`.
pub fn resolve_effective_backend(
    server: &ServerNode,
    settings: &AppSettings,
) -> (CoreBackend, Option<String>) {
    let uses_xhttp = requires_xray_transport(server);
    if settings.core_backend == CoreBackend::SingBox {
        if server.raw_json.is_some() && server.protocol != ProtocolKind::Hysteria2 {
            return (
                CoreBackend::Xray,
                Some("Auto-switched to xray to run native Xray JSON node configuration.".into()),
            );
        }
        if uses_xhttp {
            return (
                CoreBackend::Xray,
                Some("Auto-switched to xray because sing-box does not support XHTTP or gRPC custom-path (serviceName starting with '/') transports.".into()),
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
    #[cfg(target_os = "linux")]
    {
        candidates.push(PathBuf::from("/opt/prism/binaries"));
        candidates.push(PathBuf::from("/usr/lib/Prism/binaries"));
        candidates.push(PathBuf::from("/usr/lib64/Prism/binaries"));
        candidates.push(PathBuf::from("/usr/share/prism/binaries"));
    }
    #[cfg(debug_assertions)]
    candidates.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("binaries"));

    candidates.into_iter().find(|d| {
        let geoip = d.join("geoip.dat");
        let geosite = d.join("geosite.dat");
        (geoip.is_file() && geodata::parse_geodata_codes_file(&geoip).is_ok())
            || (geosite.is_file() && geodata::parse_geodata_codes_file(&geosite).is_ok())
    })
}

#[derive(Debug, Clone, Default)]
pub struct CoreGenOptions {
    pub kill_switch_active: bool,
    pub linux_fwmark: Option<u32>,
    pub bootstrap_dns_ips: Vec<IpAddr>,
    pub cached_server_ips: Vec<String>,
    pub for_tun2proxy_paired: bool,
}

#[derive(Debug, Clone)]
pub(crate) struct BootstrapDnsPlan {
    /// `udp` | `https` | `tls` | `quic` | `h3`
    pub scheme: String,
    pub ip: Option<IpAddr>,
    pub domain: Option<String>,
    pub port: Option<u16>,
    pub path: Option<String>,
}

impl BootstrapDnsPlan {
    pub fn primary_ip(&self) -> Option<String> {
        self.ip.map(|i| i.to_string())
    }
}

/// Resolve bootstrap DNS plan used strictly to resolve VPN server domains under Kill Switch
/// (never relies on OS `local`/`localhost` resolver which the Kill Switch blocks).
pub(crate) fn resolve_bootstrap_dns_for_killswitch(
    adv: &AdvancedSettings,
    detected_host_dns: &[IpAddr],
) -> BootstrapDnsPlan {
    if let Some(spec) = parse_server_resolver(adv) {
        if let Some(dom) = spec.domain {
            return BootstrapDnsPlan {
                scheme: dom.scheme,
                ip: spec.ip,
                domain: Some(dom.host),
                port: dom.port,
                path: dom.path,
            };
        }
        if let Some(ip) = spec.ip {
            return BootstrapDnsPlan {
                scheme: "udp".into(),
                ip: Some(ip),
                domain: None,
                port: None,
                path: None,
            };
        }
    }
    if let Some(ip) = detected_host_dns
        .iter()
        .copied()
        .find(|ip| !ip.is_loopback() && !ip.is_unspecified())
    {
        return BootstrapDnsPlan {
            scheme: "udp".into(),
            ip: Some(ip),
            domain: None,
            port: None,
            path: None,
        };
    }
    BootstrapDnsPlan {
        scheme: "https".into(),
        ip: "1.1.1.1".parse().ok(),
        domain: None,
        port: None,
        path: Some("/dns-query".into()),
    }
}

/// Generate configs/CLI args for the effective backend and transport mode.
pub fn generate_config(
    server: &ServerNode,
    settings: &AppSettings,
    routing: Option<&RoutingProfile>,
    api_secret: &str,
    asset_dir: Option<&Path>,
) -> Result<GeneratedConfigPreview, String> {
    generate_config_with_options(
        server,
        settings,
        routing,
        api_secret,
        asset_dir,
        &CoreGenOptions::default(),
    )
}

pub fn generate_config_with_options(
    server: &ServerNode,
    settings: &AppSettings,
    routing: Option<&RoutingProfile>,
    api_secret: &str,
    asset_dir: Option<&Path>,
    opts: &CoreGenOptions,
) -> Result<GeneratedConfigPreview, String> {
    let active_routing = if settings.routing_enabled { routing } else { None };
    let (effective, fallback_reason) = resolve_effective_backend(server, settings);

    let geo_assets = match effective {
        CoreBackend::Xray => XrayGeoAssets::from_asset_dir(asset_dir),
        CoreBackend::Tun2Proxy
            if tun2proxy::paired_proxy_backend(server) == CoreBackend::Xray =>
        {
            XrayGeoAssets::from_asset_dir(asset_dir)
        }
        _ => XrayGeoAssets::none(),
    };

    let mut preview = match effective {
        CoreBackend::SingBox => {
            singbox::generate_with_opts(server, settings, active_routing, api_secret, opts)?
        }
        CoreBackend::Xray => {
            xray::generate_with_opts(server, settings, active_routing, &geo_assets, opts)?
        }
        CoreBackend::Tun2Proxy => tun2proxy::generate_with_bypasses_and_opts(
            server,
            settings,
            active_routing,
            api_secret,
            &geo_assets,
            &[],
            opts,
        )?,
    };
    preview.backend = settings.core_backend;
    preview.effective_backend = effective;
    preview.auto_fallback_reason = fallback_reason;
    Ok(preview)
}

pub(crate) struct ServerResolverDomain {
    pub scheme: String, // "https" | "tls" | "quic" | "h3"
    pub host: String,
    pub port: Option<u16>,
    pub path: Option<String>,
}

pub(crate) struct ServerResolverSpec {
    pub ip: Option<IpAddr>,
    pub domain: Option<ServerResolverDomain>,
}

/// Parse optional user-configured DNS IP / DNS Domain used specifically to resolve VPN server
/// hostnames before the tunnel comes up. Returns `None` when `enable_server_resolving` is off or
/// when neither a valid IP nor domain/URL is configured.
pub(crate) fn parse_server_resolver(adv: &AdvancedSettings) -> Option<ServerResolverSpec> {
    if !adv.enable_server_resolving {
        return None;
    }
    let ip = adv.server_resolving_dns_ip.trim().parse::<IpAddr>().ok();
    let domain_raw = adv.server_resolving_dns_domain.trim();
    let domain = if domain_raw.is_empty() {
        None
    } else if domain_raw.contains("://") {
        url::Url::parse(domain_raw).ok().and_then(|u| {
            let scheme = u.scheme().to_ascii_lowercase();
            if !matches!(scheme.as_str(), "https" | "tls" | "quic" | "h3") {
                return None;
            }
            let host = u.host_str()?.trim().trim_matches(['[', ']']).to_string();
            if host.is_empty() {
                return None;
            }
            let port = u.port();
            let path = if matches!(scheme.as_str(), "https" | "h3") {
                let p = u.path();
                if p.is_empty() || p == "/" {
                    Some("/dns-query".to_string())
                } else {
                    Some(p.to_string())
                }
            } else {
                None
            };
            Some(ServerResolverDomain {
                scheme,
                host,
                port,
                path,
            })
        })
    } else {
        let valid_host = !domain_raw.chars().any(|c| c.is_whitespace() || c == '/')
            && domain_raw.contains('.')
            && domain_raw.parse::<IpAddr>().is_err();
        if valid_host {
            Some(ServerResolverDomain {
                scheme: "https".to_string(),
                host: domain_raw.to_string(),
                port: None,
                path: Some("/dns-query".to_string()),
            })
        } else {
            None
        }
    };

    if ip.is_none() && domain.is_none() {
        return None;
    }
    Some(ServerResolverSpec { ip, domain })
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

fn is_non_global_v4(v4: std::net::Ipv4Addr) -> bool {
    let o = v4.octets();
    v4.is_private()
        || v4.is_loopback()
        || v4.is_link_local()
        || v4.is_unspecified()
        || v4.is_multicast()
        || v4.is_broadcast()
        || o[0] == 0 // 0.0.0.0/8 ("this network")
        || (o[0] == 100 && (o[1] & 0xc0) == 64) // 100.64.0.0/10 (CGNAT / Tailscale)
        || (o[0] == 198 && (o[1] & 0xfe) == 18) // 198.18.0.0/15 (FakeIP / benchmarking)
        || o[0] >= 240 // 240.0.0.0/4 (reserved)
}

pub fn is_private_or_loopback_addr(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => is_non_global_v4(v4),
        IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                return is_non_global_v4(v4);
            }
            if let Some(v4) = v6.to_ipv4() {
                return is_non_global_v4(v4);
            }
            let s0 = v6.segments()[0];
            v6.is_loopback()
                || v6.is_unspecified()
                || v6.is_multicast()
                || (s0 & 0xfe00) == 0xfc00 // fc00::/7 (ULA)
                || (s0 & 0xffc0) == 0xfe80 // fe80::/10 (link-local)
                || (s0 & 0xffc0) == 0xfec0 // fec0::/10 (deprecated site-local)
        }
    }
}

pub fn is_private_or_loopback_ip(ip_str: &str) -> bool {
    let Ok(ip) = ip_str.trim().parse::<IpAddr>() else {
        return false;
    };
    is_private_or_loopback_addr(ip)
}

pub fn is_valid_ip_or_cidr(raw: &str) -> bool {
    let s = raw.trim();
    if s.is_empty() || s.starts_with('-') || s.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return false;
    }
    if let Some((ip_part, prefix_part)) = s.split_once('/') {
        if prefix_part.contains('/') {
            return false;
        }
        let Ok(ip) = ip_part.parse::<IpAddr>() else {
            return false;
        };
        let Ok(prefix) = prefix_part.parse::<u8>() else {
            return false;
        };
        match ip {
            IpAddr::V4(_) => prefix <= 32,
            IpAddr::V6(_) => prefix <= 128,
        }
    } else {
        s.parse::<IpAddr>().is_ok()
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

pub(crate) fn strip_prefix_ci<'a>(s: &'a str, prefix: &str) -> Option<&'a str> {
    if s.get(..prefix.len())
        .map(|head| head.eq_ignore_ascii_case(prefix))
        .unwrap_or(false)
    {
        Some(&s[prefix.len()..])
    } else {
        None
    }
}

pub fn classify_sites(entries: &[String]) -> CompiledSites {
    let mut out = CompiledSites::default();
    for raw in entries {
        let e = raw.trim();
        if e.is_empty() {
            continue;
        }
        if let Some(v) = strip_prefix_ci(e, "full:") {
            out.domains.push(v.trim().to_string());
        } else if let Some(v) = strip_prefix_ci(e, "domain:") {
            out.domain_suffixes.push(v.trim().to_string());
        } else if let Some(v) = strip_prefix_ci(e, "keyword:") {
            out.keywords.push(v.trim().to_string());
        } else if let Some(v) = strip_prefix_ci(e, "regexp:") {
            let pat = v.trim();
            if crate::routing::validate_domain_regex(pat).is_ok() {
                out.regexes.push(pat.to_string());
            }
        } else if let Some(v) = strip_prefix_ci(e, "geosite:") {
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
        if let Some(v) = strip_prefix_ci(e, "geoip:") {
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
    fn grpc_custom_path_service_name_routes_to_xray_and_is_kept_verbatim() {
        let uri = format!(
            "vless://11111111-1111-1111-1111-111111111111@g.example.com:8443?security=reality&pbk={}&sid=ab&sni=static.example.com&fp=chrome&type=grpc&serviceName=%2Fapi%2Fv1%2Fsync#G",
            VALID_KEY
        );
        let node = parser::parse_uri(&uri, None).unwrap();
        let mut settings = AppSettings::default();
        settings.core_backend = CoreBackend::SingBox;
        settings.transport_mode = TransportMode::TunProxy;
        let (eff, reason) = resolve_effective_backend(&node, &settings);
        assert_eq!(eff, CoreBackend::Xray);
        assert!(reason.is_some());
        assert!(!singbox::can_include_in_selector_pool(&node));
        assert_eq!(tun2proxy::paired_proxy_backend(&node), CoreBackend::Xray);
        let p = generate_config(&node, &settings, None, "sec", None).unwrap();
        let v: serde_json::Value = serde_json::from_str(&p.primary_config).unwrap();
        assert_eq!(p.effective_backend, CoreBackend::Xray);
        assert_eq!(v["outbounds"][0]["streamSettings"]["grpcSettings"]["serviceName"], "/api/v1/sync");
    }

    #[test]
    fn grpc_plain_service_name_stays_on_singbox() {
        let uri = format!(
            "vless://11111111-1111-1111-1111-111111111111@g.example.com:443?security=reality&pbk={}&sid=ab&type=grpc&serviceName=svc#G",
            VALID_KEY
        );
        let node = parser::parse_uri(&uri, None).unwrap();
        let mut settings = AppSettings::default();
        settings.core_backend = CoreBackend::SingBox;
        let (eff, reason) = resolve_effective_backend(&node, &settings);
        assert_eq!(eff, CoreBackend::SingBox);
        assert!(reason.is_none());
        assert!(singbox::can_include_in_selector_pool(&node));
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
        assert!(
            tun["settings"].get("autoSystemDnsToGateway").is_none(),
            "autoSystemDnsToGateway must be omitted when enable_dns_for_tun is false"
        );
        let off_rules = v["routing"]["rules"].as_array().unwrap();
        assert!(
            !off_rules.iter().any(|r| r.get("port").and_then(|p| p.as_str()) == Some("53")),
            "unexpected port-53 rule when enable_dns_for_tun is false"
        );
        if xray_bin().is_file() {
            assert_xray_valid(&preview.primary_config, true);
        }

        settings.advanced.enable_dns_for_tun = true;
        let preview_on = generate_config(&node, &settings, None, "sec", Some(&binaries_dir())).unwrap();
        let v_on: serde_json::Value = serde_json::from_str(&preview_on.primary_config).unwrap();
        let tun_on = v_on["inbounds"].as_array().unwrap().iter().find(|i| i["protocol"] == "tun").unwrap();
        assert_eq!(tun_on["settings"]["autoSystemDnsToGateway"], true);
        assert_top_priority_tun_dns_path(&v_on, None);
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

    fn assert_valid_cidr(s: &str) {
        let mut parts = s.split('/');
        let ip_str = parts.next().unwrap_or("");
        let prefix_str = parts
            .next()
            .unwrap_or_else(|| panic!("expected CIDR with '/', got bare value `{}`", s));
        assert!(
            parts.next().is_none(),
            "expected single '/' in CIDR `{}`",
            s
        );
        let ip: IpAddr = ip_str
            .parse()
            .unwrap_or_else(|e| panic!("invalid IP in CIDR `{}`: {}", s, e));
        let prefix: u8 = prefix_str
            .parse()
            .unwrap_or_else(|e| panic!("invalid prefix in CIDR `{}`: {}", s, e));
        match ip {
            IpAddr::V4(_) => assert!(prefix <= 32, "IPv4 prefix out of range in `{}`", s),
            IpAddr::V6(_) => assert!(prefix <= 128, "IPv6 prefix out of range in `{}`", s),
        }
    }

    #[test]
    fn xray_tun_inbounds_use_valid_cidrs_and_schema() {
        let uri_node = parser::parse_uri(
            &format!(
                "vless://11111111-1111-1111-1111-111111111111@x.example.com:443?security=reality&pbk={}&sid=ab&sni=x.example.com&type=xhttp&path=%2Fx#X",
                VALID_KEY
            ),
            None,
        )
        .unwrap();
        let raw_json_sub = r#"[{
            "remarks": "JSON TUN",
            "dns": { "tag": "dns_q", "servers": ["https://94.140.14.14/dns-query"] },
            "outbounds": [
                {
                    "protocol": "vless",
                    "tag": "proxy",
                    "settings": {
                        "vnext": [{
                            "address": "198.51.100.42",
                            "port": 443,
                            "users": [{ "id": "11111111-1111-1111-1111-111111111111", "encryption": "none" }]
                        }]
                    },
                    "streamSettings": {
                        "network": "xhttp",
                        "security": "reality",
                        "realitySettings": {
                            "serverName": "example.com",
                            "fingerprint": "chrome",
                            "publicKey": "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA",
                            "shortId": "ab12"
                        },
                        "xhttpSettings": { "path": "/xhttp", "host": "example.com", "mode": "auto" }
                    }
                },
                { "protocol": "freedom", "tag": "direct" }
            ]
        }]"#;
        let raw_node = parser::parse_text_payload(raw_json_sub, Some("sub"))
            .servers
            .into_iter()
            .next()
            .unwrap();

        for (label, node) in [("uri", &uri_node), ("raw_json", &raw_node)] {
            for pref in ["auto", "ipv4", "ipv6"] {
                let mut settings = AppSettings::default();
                settings.core_backend = CoreBackend::Xray;
                settings.transport_mode = TransportMode::TunOnly;
                settings.tunnel.preferred_ip_type = pref.into();

                let preview = generate_config(node, &settings, None, "sec", Some(&binaries_dir())).unwrap();
                let v: serde_json::Value = serde_json::from_str(&preview.primary_config).unwrap();
                let tun = v["inbounds"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|i| i["protocol"] == "tun")
                    .expect("tun inbound");
                let ts = tun["settings"].as_object().expect("tun settings object");

                assert!(!ts.contains_key("address"), "{}/{}: obsolete `address` key present", label, pref);
                assert!(!ts.contains_key("stack"), "{}/{}: obsolete `stack` key present", label, pref);
                assert_eq!(ts.get("autoOutboundsInterface").and_then(|x| x.as_str()), Some("auto"));

                let gateways = ts["gateway"].as_array().expect("gateway array");
                assert!(!gateways.is_empty(), "{}/{}: empty gateway", label, pref);
                for g in gateways {
                    assert_valid_cidr(g.as_str().expect("gateway string"));
                }

                let routes = ts["autoSystemRoutingTable"].as_array().expect("autoSystemRoutingTable array");
                assert!(!routes.is_empty(), "{}/{}: empty autoSystemRoutingTable", label, pref);
                for r in routes {
                    assert_valid_cidr(r.as_str().expect("route string"));
                }

                assert!(gateways.iter().any(|g| g.as_str().unwrap().contains(':')), "{}/{}: missing IPv6 gateway", label, pref);
                assert!(gateways.iter().any(|g| g.as_str().unwrap().contains('.')), "{}/{}: missing IPv4 gateway", label, pref);
                assert_eq!(gateways.len(), 2, "{}/{}: expected dual-stack gateways", label, pref);
                assert!(routes.iter().any(|r| r.as_str() == Some("::/0")), "{}/{}: missing ::/0 route", label, pref);
                assert!(routes.iter().any(|r| r.as_str() == Some("0.0.0.0/0")), "{}/{}: missing 0.0.0.0/0 route", label, pref);
                assert_eq!(routes.len(), 2, "{}/{}: expected dual-stack routes", label, pref);

                let rules = v["routing"]["rules"].as_array().expect("routing rules array");
                let blocks_ipv6 = rules.iter().any(|r| {
                    r["outboundTag"].as_str() == Some("block")
                        && r["ip"]
                            .as_array()
                            .map(|a| a.iter().any(|x| x.as_str() == Some("::/0")))
                            .unwrap_or(false)
                });
                if pref == "ipv4" {
                    assert!(blocks_ipv6, "{}/{}: expected ::/0 block rule when preferred_ip_type == ipv4", label, pref);
                } else {
                    assert!(!blocks_ipv6, "{}/{}: unexpected ::/0 block rule", label, pref);
                }

                if xray_bin().is_file() {
                    assert_xray_valid(&preview.primary_config, true);
                }
            }
        }

        // Also assert sing-box TUN addresses are valid CIDRs.
        let sb_node = parser::parse_uri(
            &format!(
                "vless://11111111-1111-1111-1111-111111111111@vpn.example.com:443?security=reality&pbk={}&sid=0102&sni=www.microsoft.com&type=tcp#SB",
                VALID_KEY
            ),
            None,
        )
        .unwrap();
        let mut sb_settings = AppSettings::default();
        sb_settings.core_backend = CoreBackend::SingBox;
        sb_settings.transport_mode = TransportMode::TunOnly;
        let sb_preview = generate_config(&sb_node, &sb_settings, None, "sec", None).unwrap();
        let sb_v: serde_json::Value = serde_json::from_str(&sb_preview.primary_config).unwrap();
        let sb_tun = sb_v["inbounds"]
            .as_array()
            .unwrap()
            .iter()
            .find(|i| i["type"] == "tun")
            .expect("sing-box tun inbound");
        for addr in sb_tun["address"].as_array().unwrap() {
            assert_valid_cidr(addr.as_str().unwrap());
        }
    }

    fn assert_top_priority_tun_dns_path(v: &serde_json::Value, expected_dns_tag: Option<&str>) {
        let outbounds = v["outbounds"].as_array().expect("outbounds array");
        let dns_outbounds: Vec<&serde_json::Value> = outbounds
            .iter()
            .filter(|o| o["protocol"].as_str().map(|p| p.eq_ignore_ascii_case("dns")).unwrap_or(false))
            .collect();
        assert_eq!(
            dns_outbounds.len(),
            1,
            "expected exactly 1 protocol=dns outbound, got {:?}",
            dns_outbounds
        );
        let dns_tag = dns_outbounds[0]["tag"].as_str().expect("dns outbound tag");
        if let Some(exp) = expected_dns_tag {
            assert_eq!(dns_tag, exp, "expected existing dns outbound tag to be reused");
        }

        let rules = v["routing"]["rules"].as_array().expect("routing rules array");
        assert!(!rules.is_empty(), "routing rules must not be empty");
        let first = &rules[0];
        assert_eq!(first["inboundTag"], serde_json::json!(["tun-in"]));
        assert_eq!(first["port"], "53");
        assert_eq!(first["network"], "tcp,udp");
        assert_eq!(first["outboundTag"], dns_tag);

        let first_direct_or_private = rules.iter().position(|r| {
            let is_direct = r["outboundTag"].as_str() == Some("direct");
            let has_geoip_private = r["ip"]
                .as_array()
                .map(|arr| arr.iter().any(|x| x.as_str() == Some("geoip:private")))
                .unwrap_or(false);
            is_direct || has_geoip_private
        });
        if let Some(idx) = first_direct_or_private {
            assert!(idx > 0, "direct/geoip:private rule must appear strictly after rule[0]");
        }
    }

    #[test]
    fn xray_tun_dns_path_rule_and_outbound_for_structured_and_raw_json() {
        let profile = routing::parse_happ_routing_json(
            r#"{"Name":"WPN","GlobalProxy":"true","RouteOrder":"block-proxy-direct","DirectIp":["geoip:private"]}"#,
        )
        .unwrap();

        let mut settings = AppSettings::default();
        settings.core_backend = CoreBackend::Xray;
        settings.transport_mode = TransportMode::TunOnly;
        settings.advanced.bypass_local_addresses = true;
        settings.advanced.enable_dns_for_tun = true;

        // (a) Standard URI-parsed node (no dns outbound in input)
        let uri_node = parser::parse_uri(
            &format!(
                "vless://11111111-1111-1111-1111-111111111111@x.example.com:443?security=reality&pbk={}&sid=ab&sni=x.example.com&type=xhttp&path=%2Fx#X",
                VALID_KEY
            ),
            None,
        )
        .unwrap();
        let p_uri = generate_config(&uri_node, &settings, Some(&profile), "sec", Some(&binaries_dir())).unwrap();
        let v_uri: serde_json::Value = serde_json::from_str(&p_uri.primary_config).unwrap();
        assert!(v_uri["dns"].is_object(), "structured Xray TUN config should include top-level dns");
        assert_top_priority_tun_dns_path(&v_uri, Some("dns-out"));
        if xray_bin().is_file() {
            assert_xray_valid(&p_uri.primary_config, true);
        }

        // (b) raw_json node WITH existing `wpn-dns-out` outbound (like connect.wpn.me)
        let raw_with_dns = r#"[{
            "remarks": "WPN DNS",
            "dns": {
                "tag": "dns_q",
                "queryStrategy": "UseIPv4",
                "servers": ["https://94.140.14.14/dns-query"]
            },
            "outbounds": [
                {
                    "protocol": "vless",
                    "tag": "proxy",
                    "settings": {
                        "vnext": [{
                            "address": "198.51.100.42",
                            "port": 443,
                            "users": [{ "id": "11111111-1111-1111-1111-111111111111", "encryption": "none" }]
                        }]
                    },
                    "streamSettings": {
                        "network": "xhttp",
                        "security": "reality",
                        "realitySettings": {
                            "serverName": "example.com",
                            "fingerprint": "chrome",
                            "publicKey": "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA",
                            "shortId": "ab12"
                        },
                        "xhttpSettings": { "path": "/x", "host": "example.com", "mode": "auto" }
                    }
                },
                { "protocol": "freedom", "tag": "direct" },
                { "protocol": "dns", "tag": "wpn-dns-out", "settings": { "nonIPQuery": "skip" } }
            ],
            "routing": {
                "rules": [{ "inboundTag": ["dns_q"], "outboundTag": "proxy" }]
            }
        }]"#;
        let node_with_dns = parser::parse_text_payload(raw_with_dns, Some("wpn"))
            .servers
            .into_iter()
            .next()
            .unwrap();
        let p_with_dns = generate_config(&node_with_dns, &settings, Some(&profile), "sec", Some(&binaries_dir())).unwrap();
        let v_with_dns: serde_json::Value = serde_json::from_str(&p_with_dns.primary_config).unwrap();
        assert_top_priority_tun_dns_path(&v_with_dns, Some("wpn-dns-out"));
        assert!(
            v_with_dns["routing"]["rules"]
                .as_array()
                .unwrap()
                .iter()
                .skip(1)
                .any(|r| r["inboundTag"] == serde_json::json!(["dns_q"]) && r["outboundTag"] == "proxy"),
            "provider dns_q routing rule must be preserved after rule[0]"
        );
        if xray_bin().is_file() {
            assert_xray_valid(&p_with_dns.primary_config, true);
        }

        // (c) raw_json node WITHOUT any dns outbound or dns block (has geoip:private -> direct)
        let raw_no_dns = r#"[{
            "remarks": "No DNS",
            "outbounds": [
                {
                    "protocol": "vless",
                    "tag": "proxy",
                    "settings": {
                        "vnext": [{
                            "address": "198.51.100.43",
                            "port": 443,
                            "users": [{ "id": "11111111-1111-1111-1111-111111111111", "encryption": "none" }]
                        }]
                    },
                    "streamSettings": {
                        "network": "xhttp",
                        "security": "reality",
                        "realitySettings": {
                            "serverName": "example.com",
                            "fingerprint": "chrome",
                            "publicKey": "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA",
                            "shortId": "ab12"
                        },
                        "xhttpSettings": { "path": "/x", "host": "example.com", "mode": "auto" }
                    }
                },
                { "protocol": "freedom", "tag": "direct" }
            ],
            "routing": {
                "rules": [{ "type": "field", "ip": ["geoip:private"], "outboundTag": "direct" }]
            }
        }]"#;
        let node_no_dns = parser::parse_text_payload(raw_no_dns, Some("wpn"))
            .servers
            .into_iter()
            .next()
            .unwrap();
        let p_no_dns = generate_config(&node_no_dns, &settings, Some(&profile), "sec", Some(&binaries_dir())).unwrap();
        let v_no_dns: serde_json::Value = serde_json::from_str(&p_no_dns.primary_config).unwrap();
        assert!(v_no_dns["dns"].is_object(), "default dns block must be inserted when missing");
        assert_top_priority_tun_dns_path(&v_no_dns, Some("dns-out"));
        if xray_bin().is_file() {
            assert_xray_valid(&p_no_dns.primary_config, true);
        }

        // (d) raw_json node with enable_dns_for_tun = false omits autoSystemDnsToGateway
        settings.advanced.enable_dns_for_tun = false;
        let p_off = generate_config(&node_no_dns, &settings, Some(&profile), "sec", Some(&binaries_dir())).unwrap();
        let v_off: serde_json::Value = serde_json::from_str(&p_off.primary_config).unwrap();
        let tun_off = v_off["inbounds"].as_array().unwrap().iter().find(|i| i["protocol"] == "tun").unwrap();
        assert!(tun_off["settings"].get("autoSystemDnsToGateway").is_none());
        if xray_bin().is_file() {
            assert_xray_valid(&p_off.primary_config, true);
        }
    }

    #[test]
    fn xray_balancer_raw_json_preserves_balancers_and_passes_live_check() {
        let raw_smart = r#"[{
            "remarks": "Smart Select",
            "burstObservatory": {
                "subjectSelector": ["wpn-smart-main-"],
                "pingConfig": {
                    "destination": "https://www.gstatic.com/generate_204",
                    "interval": "30s",
                    "sampling": 2,
                    "timeout": "5s"
                }
            },
            "dns": {
                "tag": "dns_q",
                "queryStrategy": "UseIPv4",
                "servers": ["https://94.140.14.14/dns-query"]
            },
            "outbounds": [
                {
                    "protocol": "vless",
                    "tag": "wpn-smart-main-0",
                    "settings": {
                        "vnext": [{
                            "address": "198.51.100.10",
                            "port": 443,
                            "users": [{ "id": "11111111-1111-1111-1111-111111111111", "encryption": "none" }]
                        }]
                    },
                    "streamSettings": {
                        "network": "xhttp",
                        "security": "reality",
                        "realitySettings": {
                            "serverName": "example.com",
                            "fingerprint": "chrome",
                            "publicKey": "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA",
                            "shortId": "ab12"
                        },
                        "xhttpSettings": { "path": "/x", "host": "example.com", "mode": "auto" }
                    }
                },
                {
                    "protocol": "vless",
                    "tag": "wpn-smart-main-1",
                    "settings": {
                        "vnext": [{
                            "address": "198.51.100.11",
                            "port": 443,
                            "users": [{ "id": "22222222-2222-2222-2222-222222222222", "encryption": "none" }]
                        }]
                    },
                    "streamSettings": {
                        "network": "tcp",
                        "security": "reality",
                        "realitySettings": {
                            "serverName": "example.org",
                            "fingerprint": "chrome",
                            "publicKey": "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA",
                            "shortId": "cd34"
                        }
                    }
                },
                { "protocol": "freedom", "tag": "direct" },
                { "protocol": "dns", "tag": "wpn-dns-out" }
            ],
            "routing": {
                "balancers": [
                    {
                        "tag": "wpn-smart-main",
                        "selector": ["wpn-smart-main-"],
                        "strategy": { "type": "leastPing" }
                    }
                ],
                "rules": [
                    { "type": "field", "inboundTag": ["dns_q"], "balancerTag": "wpn-smart-main" },
                    { "type": "field", "network": "tcp,udp", "balancerTag": "wpn-smart-main" }
                ]
            }
        }]"#;
        let node = parser::parse_text_payload(raw_smart, Some("wpn"))
            .servers
            .into_iter()
            .next()
            .unwrap();
        let profile = routing::parse_happ_routing_json(
            r#"{"Name":"WPN RU-Direct","GlobalProxy":"true","RouteOrder":"block-proxy-direct","ProxySites":["domain:example.net"],"DirectSites":["geosite:private"],"DirectIp":["geoip:private"]}"#,
        )
        .unwrap();

        for mode in [TransportMode::ProxyOnly, TransportMode::TunOnly] {
            let mut settings = AppSettings::default();
            settings.core_backend = CoreBackend::Xray;
            settings.transport_mode = mode;
            settings.advanced.enable_dns_for_tun = true;
            let preview = generate_config(&node, &settings, Some(&profile), "sec", Some(&binaries_dir())).unwrap();
            let v: serde_json::Value = serde_json::from_str(&preview.primary_config).unwrap();
            assert!(v["burstObservatory"].is_object());
            let balancers = v["routing"]["balancers"].as_array().expect("routing.balancers preserved");
            assert_eq!(balancers.len(), 1);
            assert_eq!(balancers[0]["tag"], "wpn-smart-main");

            let rules = v["routing"]["rules"].as_array().unwrap();
            assert!(
                rules.iter().any(|r| r["inboundTag"] == serde_json::json!(["dns_q"]) && r["balancerTag"] == "wpn-smart-main"),
                "dns_q balancer rule missing in mode {:?}",
                mode
            );
            assert!(
                rules.iter().any(|r| r["domain"] == serde_json::json!(["domain:example.net"]) && r["balancerTag"] == "wpn-smart-main"),
                "proxy bucket rule should target balancerTag"
            );
            let last = rules.last().unwrap();
            assert_eq!(last["network"], "tcp,udp");
            assert_eq!(last["balancerTag"], "wpn-smart-main");
            assert!(last.get("outboundTag").is_none());

            if mode == TransportMode::TunOnly {
                assert_top_priority_tun_dns_path(&v, Some("wpn-dns-out"));
            }
            if xray_bin().is_file() {
                assert_xray_valid(&preview.primary_config, true);
            }
        }
    }

    #[test]
    fn hysteria2_json_works_in_both_singbox_and_xray_and_geosite_private_is_inline() {
        let raw_hy2 = r#"[{
            "remarks": "TR#5 Fast",
            "outbounds": [
                {
                    "protocol": "hysteria",
                    "tag": "proxy",
                    "settings": { "address": "node-tr-5.example.com", "port": 443, "version": 2 },
                    "streamSettings": {
                        "network": "hysteria",
                        "security": "tls",
                        "hysteriaSettings": { "auth": "aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee", "version": 2 },
                        "tlsSettings": { "alpn": ["h3"], "fingerprint": "firefox", "serverName": "node-tr-5.example.com" },
                        "finalmask": { "quicParams": { "congestion": "bbr", "debug": false } }
                    }
                },
                { "protocol": "freedom", "tag": "direct" }
            ]
        }]"#;
        let node = parser::parse_text_payload(raw_hy2, Some("wpn"))
            .servers
            .into_iter()
            .next()
            .unwrap();
        let profile = routing::parse_happ_routing_json(
            r#"{"Name":"WPN RU-Direct","GlobalProxy":"true","RouteOrder":"block-proxy-direct","DirectSites":["geosite:private"],"DirectIp":["geoip:private"]}"#,
        )
        .unwrap();

        // 1) sing-box stays on sing-box, emits non-empty password, expands geosite:private inline (no rule_set!)
        let mut sb_settings = AppSettings::default();
        sb_settings.core_backend = CoreBackend::SingBox;
        sb_settings.transport_mode = TransportMode::ProxyOnly;
        let (eff, reason) = resolve_effective_backend(&node, &sb_settings);
        assert_eq!(eff, CoreBackend::SingBox);
        assert!(reason.is_none());
        assert!(singbox::can_include_in_selector_pool(&node));

        let sb_preview = generate_config(&node, &sb_settings, Some(&profile), "sec", None).unwrap();
        assert_eq!(sb_preview.effective_backend, CoreBackend::SingBox);
        let sb_v: serde_json::Value = serde_json::from_str(&sb_preview.primary_config).unwrap();
        let hy_ob = sb_v["outbounds"].as_array().unwrap().iter().find(|o| o["type"] == "hysteria2").unwrap();
        assert_eq!(hy_ob["password"], "aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee");
        assert!(sb_v["route"].get("rule_set").is_none(), "geosite:private must be expanded inline without remote rule_set");
        let sb_rules = sb_v["route"]["rules"].as_array().unwrap();
        assert!(sb_rules.iter().any(|r| r["domain"] == serde_json::json!(["localhost"]) && r["outbound"] == "direct"));
        assert!(sb_rules.iter().any(|r| r["domain_suffix"].as_array().map(|a| a.iter().any(|x| x == "local")).unwrap_or(false) && r["outbound"] == "direct"));
        if singbox_bin().is_file() {
            assert_singbox_valid(&sb_preview.primary_config);
        }

        // 2) tun2proxy pairs with sing-box for Hysteria2 JSON
        assert_eq!(tun2proxy::paired_proxy_backend(&node), CoreBackend::SingBox);

        // 3) xray uses raw_json natively
        let mut xr_settings = AppSettings::default();
        xr_settings.core_backend = CoreBackend::Xray;
        xr_settings.transport_mode = TransportMode::ProxyOnly;
        let xr_preview = generate_config(&node, &xr_settings, Some(&profile), "sec", Some(&binaries_dir())).unwrap();
        assert_eq!(xr_preview.effective_backend, CoreBackend::Xray);
        let xr_v: serde_json::Value = serde_json::from_str(&xr_preview.primary_config).unwrap();
        assert_eq!(xr_v["outbounds"][0]["protocol"], "hysteria");
        if xray_bin().is_file() {
            assert_xray_valid(&xr_preview.primary_config, true);
        }
    }

    #[test]
    fn legacy_tunnel_settings_deserialize_with_new_defaults() {
        let legacy = serde_json::json!({
            "user_agent_preset": "happ",
            "enable_fragmentation": true,
            "enable_multiplexer": true,
            "preferred_ip_type": "ipv4",
            "allow_lan": false
        });
        let tun: TunnelSettings = serde_json::from_value(legacy).unwrap();
        assert!(tun.enable_fragmentation);
        assert!(tun.enable_multiplexer);
        assert!(!tun.enable_noises);
        assert_eq!(tun.fragmentation.packets, "tlshello");
        assert_eq!(tun.fragmentation.length, "50-100");
        assert_eq!(tun.fragmentation.delay, "10-20");
        assert_eq!(tun.fragmentation.max_split, "100-200");
        assert_eq!(tun.noises.noise_type, "rand");
        assert_eq!(tun.noises.packet, "10-20");
        assert_eq!(tun.noises.delay, "10-16");
        assert_eq!(tun.noises.reset, "30-60");
        assert_eq!(tun.mux.concurrency, 8);
        assert_eq!(tun.mux.xudp_concurrency, 8);
        assert_eq!(tun.mux.xudp_proxy_udp443, "reject");
    }

    #[test]
    fn tunnel_settings_sanitize_clamps_and_fixes_invalid_ranges() {
        let mut tun = TunnelSettings::default();
        tun.user_agent_preset = "chrome".into();
        tun.fragmentation.packets = "bad".into();
        tun.fragmentation.length = "0-100".into();
        tun.fragmentation.delay = "20-10".into();
        tun.fragmentation.max_split = "oops".into();
        tun.noises.noise_type = "INVALID".into();
        tun.noises.packet = "0-5".into();
        tun.noises.delay = "".into();
        tun.noises.reset = "abc".into();
        tun.mux.concurrency = -5;
        tun.mux.xudp_concurrency = 9999;
        tun.mux.xudp_proxy_udp443 = "DROP".into();

        tun.sanitize();

        assert_eq!(tun.user_agent_preset, "default");
        assert_eq!(tun.fragmentation.packets, "tlshello");
        assert_eq!(tun.fragmentation.length, "50-100");
        assert_eq!(tun.fragmentation.delay, "10-20");
        assert_eq!(tun.fragmentation.max_split, "100-200");
        assert_eq!(tun.noises.noise_type, "rand");
        assert_eq!(tun.noises.packet, "10-20");
        assert_eq!(tun.noises.delay, "10-16");
        assert_eq!(tun.noises.reset, "30-60");
        assert_eq!(tun.mux.concurrency, -1);
        assert_eq!(tun.mux.xudp_concurrency, 1024);
        assert_eq!(tun.mux.xudp_proxy_udp443, "reject");
    }

    #[test]
    fn xray_emits_custom_fragment_noise_and_mux_fields() {
        let vless = parser::parse_uri(
            &format!(
                "vless://11111111-1111-1111-1111-111111111111@v.example.com:443?security=reality&pbk={}&sid=ab&sni=v.example.com&type=tcp#V",
                VALID_KEY
            ),
            None,
        )
        .unwrap();
        let wg = parser::parse_uri(
            &format!(
                "wg://{}=@198.51.100.5:51820?publickey={}=&address=10.0.0.2/32#WG",
                VALID_KEY, VALID_KEY
            ),
            None,
        )
        .unwrap();

        let mut settings = AppSettings::default();
        settings.core_backend = CoreBackend::Xray;
        settings.transport_mode = TransportMode::ProxyOnly;
        settings.tunnel.enable_fragmentation = true;
        settings.tunnel.fragmentation = FragmentationSettings {
            packets: "1-3".into(),
            length: "40-80".into(),
            delay: "5-15".into(),
            max_split: "120-240".into(),
        };
        settings.tunnel.enable_noises = true;
        settings.tunnel.noises = NoiseSettings {
            noise_type: "rand".into(),
            packet: "16-32".into(),
            delay: "8-12".into(),
            reset: "20-40".into(),
        };
        settings.tunnel.enable_multiplexer = true;
        settings.tunnel.mux = MultiplexerSettings {
            concurrency: 12,
            xudp_concurrency: 6,
            xudp_proxy_udp443: "allow".into(),
        };

        let pv = generate_config(&vless, &settings, None, "sec", Some(&binaries_dir())).unwrap();
        assert_xray_valid(&pv.primary_config, false);
        let vv: serde_json::Value = serde_json::from_str(&pv.primary_config).unwrap();
        let ob = &vv["outbounds"][0];
        assert!(ob.get("mux").is_none(), "Xray 26.12+ must not emit legacy top-level mux");
        assert_eq!(ob["settings"]["multiplex"]["maxInnerConns"], 12);
        assert_eq!(ob["settings"]["multiplex"]["xudpMaxInnerConns"], 6);
        assert_eq!(ob["settings"]["multiplex"]["xudpProxyUDP443"], "allow");
        let frag = &ob["streamSettings"]["finalmask"]["tcp"][0];
        assert_eq!(frag["type"], "fragment");
        assert_eq!(frag["settings"]["packets"], "1-3");
        assert_eq!(frag["settings"]["length"], "40-80");
        assert_eq!(frag["settings"]["delay"], "5-15");
        assert_eq!(frag["settings"]["maxSplit"], "120-240");
        let noise = &ob["streamSettings"]["finalmask"]["udp"][0];
        assert_eq!(noise["type"], "noise");
        assert_eq!(noise["settings"]["reset"], "20-40");
        assert_eq!(noise["settings"]["noise"][0]["rand"], "16-32");
        assert_eq!(noise["settings"]["noise"][0]["delay"], "8-12");

        // WireGuard must not receive mux, settings.multiplex, or finalmask.
        let pwg = generate_config(&wg, &settings, None, "sec", Some(&binaries_dir())).unwrap();
        let vwg: serde_json::Value = serde_json::from_str(&pwg.primary_config).unwrap();
        assert!(vwg["outbounds"][0].get("mux").is_none());
        assert!(vwg["outbounds"][0]["settings"].get("multiplex").is_none());
        assert!(vwg["outbounds"][0].get("streamSettings").is_none());

        // Trojan structured outbound skips multiplex with a warning and still passes live xray -test.
        let trojan = parser::parse_uri(
            "trojan://pw@t.example.com:443?security=tls&sni=t.example.com#T",
            None,
        )
        .unwrap();
        let pt = generate_config(&trojan, &settings, None, "sec", Some(&binaries_dir())).unwrap();
        assert_xray_valid(&pt.primary_config, false);
        let vt: serde_json::Value = serde_json::from_str(&pt.primary_config).unwrap();
        assert!(vt["outbounds"][0].get("mux").is_none());
        assert!(vt["outbounds"][0]["settings"].get("multiplex").is_none());
        assert!(pt.warnings.iter().any(|w| w.contains("Trojan")));

        // Negative mux counts clamp to 0 with warning, omit settings.multiplex, and pass live xray -test.
        let mut neg_settings = settings.clone();
        neg_settings.tunnel.mux.concurrency = -1;
        neg_settings.tunnel.mux.xudp_concurrency = -1;
        let pneg = generate_config(&vless, &neg_settings, None, "sec", Some(&binaries_dir())).unwrap();
        assert_xray_valid(&pneg.primary_config, false);
        let vneg: serde_json::Value = serde_json::from_str(&pneg.primary_config).unwrap();
        assert!(vneg["outbounds"][0].get("mux").is_none());
        assert!(vneg["outbounds"][0]["settings"].get("multiplex").is_none());
        assert!(pneg.warnings.iter().any(|w| w.contains("negative multiplex")));

        // raw_json preserves provider finalmask.udp while adding missing finalmask.tcp and settings.multiplex.
        let raw_sub = r#"[{
            "remarks": "Raw",
            "outbounds": [{
                "protocol": "vless",
                "tag": "custom-out",
                "settings": {"vnext": [{"address": "198.51.100.42", "port": 443, "users": [{"id": "11111111-1111-1111-1111-111111111111", "encryption": "none"}]}]},
                "streamSettings": {
                    "network": "tcp",
                    "security": "tls",
                    "tlsSettings": {"serverName": "example.com"},
                    "finalmask": {
                        "udp": [{"type": "noise", "settings": {"reset": "5-10", "noise": [{"type": "str", "packet": "keep"}]}}]
                    }
                }
            }, {"protocol": "freedom", "tag": "direct"}]
        }]"#;
        let raw_node = parser::parse_text_payload(raw_sub, Some("s")).servers.into_iter().next().unwrap();
        let praw = generate_config(&raw_node, &settings, None, "sec", Some(&binaries_dir())).unwrap();
        assert_xray_valid(&praw.primary_config, false);
        let vraw: serde_json::Value = serde_json::from_str(&praw.primary_config).unwrap();
        let rob = &vraw["outbounds"][0];
        assert!(rob.get("mux").is_none());
        assert_eq!(rob["settings"]["multiplex"]["xudpProxyUDP443"], "allow");
        assert_eq!(rob["streamSettings"]["finalmask"]["tcp"][0]["settings"]["maxSplit"], "120-240");
        assert_eq!(rob["streamSettings"]["finalmask"]["udp"][0]["settings"]["noise"][0]["packet"], "keep");

        // raw_json with legacy top-level mux migrates it into settings.multiplex and preserves provider values.
        let legacy_mux_sub = r#"[{
            "remarks": "LegacyMux",
            "outbounds": [{
                "protocol": "vless",
                "tag": "legacy-mux-out",
                "settings": {"vnext": [{"address": "198.51.100.43", "port": 443, "users": [{"id": "11111111-1111-1111-1111-111111111111", "encryption": "none"}]}]},
                "mux": {"enabled": true, "concurrency": 4, "xudpConcurrency": 2, "xudpProxyUDP443": "skip"},
                "streamSettings": {
                    "network": "tcp",
                    "security": "tls",
                    "tlsSettings": {"serverName": "example.com"}
                }
            }, {"protocol": "freedom", "tag": "direct"}]
        }]"#;
        let lm_node = parser::parse_text_payload(legacy_mux_sub, Some("s")).servers.into_iter().next().unwrap();
        let plm = generate_config(&lm_node, &settings, None, "sec", Some(&binaries_dir())).unwrap();
        assert_xray_valid(&plm.primary_config, false);
        let vlm: serde_json::Value = serde_json::from_str(&plm.primary_config).unwrap();
        let lmob = &vlm["outbounds"][0];
        assert!(lmob.get("mux").is_none(), "legacy top-level mux must be removed");
        assert_eq!(lmob["settings"]["multiplex"]["maxInnerConns"], 4);
        assert_eq!(lmob["settings"]["multiplex"]["xudpMaxInnerConns"], 2);
        assert_eq!(lmob["settings"]["multiplex"]["xudpProxyUDP443"], "skip");
    }

    #[test]
    fn singbox_emits_fragment_and_multiplex_for_vless_and_trojan() {
        let vless = parser::parse_uri(
            &format!(
                "vless://11111111-1111-1111-1111-111111111111@v.example.com:443?security=reality&pbk={}&sid=ab&sni=v.example.com&type=tcp#V",
                VALID_KEY
            ),
            None,
        )
        .unwrap();
        let trojan = parser::parse_uri(
            "trojan://pw@t.example.com:443?security=tls&sni=t.example.com#T",
            None,
        )
        .unwrap();

        let mut settings = AppSettings::default();
        settings.core_backend = CoreBackend::SingBox;
        settings.transport_mode = TransportMode::ProxyOnly;
        settings.tunnel.enable_fragmentation = true;
        settings.tunnel.enable_noises = true;
        settings.tunnel.enable_multiplexer = true;
        settings.tunnel.mux.concurrency = 10;

        for node in [&vless, &trojan] {
            let p = generate_config(node, &settings, None, "sec", None).unwrap();
            let v: serde_json::Value = serde_json::from_str(&p.primary_config).unwrap();
            let ob = &v["outbounds"][0];
            assert_eq!(ob["tls"]["fragment"], true);
            assert_eq!(ob["multiplex"]["enabled"], true);
            assert_eq!(ob["multiplex"]["protocol"], "h2mux");
            assert_eq!(ob["multiplex"]["max_connections"], 10);
            assert!(p.warnings.iter().any(|w| w.contains("finalmask.udp")));
        }

        settings.tunnel.mux.concurrency = -1;
        let p_off = generate_config(&vless, &settings, None, "sec", None).unwrap();
        let v_off: serde_json::Value = serde_json::from_str(&p_off.primary_config).unwrap();
        assert!(v_off["outbounds"][0].get("multiplex").is_none());
        assert!(p_off.warnings.iter().any(|w| w.contains("h2mux")));
    }

    #[test]
    fn xray_emits_direct_bypass_rule_for_server_address() {
        let ip_node = parser::parse_uri(
            &format!(
                "vless://11111111-1111-1111-1111-111111111111@198.51.100.77:443?security=reality&pbk={}&sid=ab&sni=example.com&type=tcp#IP",
                VALID_KEY
            ),
            None,
        )
        .unwrap();
        let dom_node = parser::parse_uri(
            &format!(
                "vless://11111111-1111-1111-1111-111111111111@node.example.invalid:443?security=reality&pbk={}&sid=ab&sni=example.com&type=tcp#DOM",
                VALID_KEY
            ),
            None,
        )
        .unwrap();

        let mut settings = AppSettings::default();
        settings.core_backend = CoreBackend::Xray;
        settings.transport_mode = TransportMode::TunProxy;
        settings.advanced.enable_dns_for_tun = true;

        let p_ip = generate_config(&ip_node, &settings, None, "sec", Some(&binaries_dir())).unwrap();
        let v_ip: serde_json::Value = serde_json::from_str(&p_ip.primary_config).unwrap();
        let rules_ip = v_ip["routing"]["rules"].as_array().unwrap();
        assert_eq!(rules_ip[0]["port"], "53");
        assert!(rules_ip.iter().any(|r| {
            r["outboundTag"] == "direct"
                && r["ip"].as_array().map(|a| a.iter().any(|x| x == "198.51.100.77")).unwrap_or(false)
        }));

        let p_dom = generate_config(&dom_node, &settings, None, "sec", Some(&binaries_dir())).unwrap();
        let v_dom: serde_json::Value = serde_json::from_str(&p_dom.primary_config).unwrap();
        let rules_dom = v_dom["routing"]["rules"].as_array().unwrap();
        assert_eq!(rules_dom[0]["port"], "53");
        assert!(rules_dom.iter().any(|r| {
            r["outboundTag"] == "direct"
                && r["domain"]
                    .as_array()
                    .map(|a| a.iter().any(|x| x == "full:node.example.invalid"))
                    .unwrap_or(false)
        }));
    }

    #[test]
    fn singbox_server_resolving_dns_ip_and_domain_passes_live_check() {
        let node = crate::parser::parse_uri(
            &format!(
                "vless://11111111-1111-1111-1111-111111111111@srv.example.invalid:443?security=reality&pbk={}&sid=ab&sni=srv.example.invalid&type=tcp#SB",
                VALID_KEY
            ),
            None,
        )
        .unwrap();

        // 1. IP + bare domain (DoH pinned to IP)
        let mut settings = AppSettings::default();
        settings.core_backend = CoreBackend::SingBox;
        settings.transport_mode = TransportMode::TunProxy;
        settings.advanced.enable_server_resolving = true;
        settings.advanced.server_resolving_dns_ip = "1.1.1.1".into();
        settings.advanced.server_resolving_dns_domain = "cloudflare-dns.com".into();

        let p_both = generate_config(&node, &settings, None, "sec", Some(&binaries_dir())).unwrap();
        let v_both: serde_json::Value = serde_json::from_str(&p_both.primary_config).unwrap();
        assert_eq!(v_both["route"]["default_domain_resolver"], "server_resolver");
        let sr_both = v_both["dns"]["servers"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["tag"] == "server_resolver")
            .expect("server_resolver missing");
        assert_eq!(sr_both["type"], "https");
        assert_eq!(sr_both["server"], "1.1.1.1");
        assert_eq!(sr_both["path"], "/dns-query");
        assert_eq!(sr_both["tls"]["server_name"], "cloudflare-dns.com");
        assert!(v_both["dns"]["rules"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["server"] == "server_resolver"));
        assert!(v_both["route"]["rules"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["outbound"] == "direct"
                && r["ip_cidr"]
                    .as_array()
                    .map(|a| a.iter().any(|x| x == "1.1.1.1/32"))
                    .unwrap_or(false)));
        if singbox_bin().is_file() {
            assert_singbox_valid(&p_both.primary_config);
        }

        // 2. IP only (direct UDP)
        settings.advanced.server_resolving_dns_domain.clear();
        let p_ip = generate_config(&node, &settings, None, "sec", Some(&binaries_dir())).unwrap();
        let v_ip: serde_json::Value = serde_json::from_str(&p_ip.primary_config).unwrap();
        let sr_ip = v_ip["dns"]["servers"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["tag"] == "server_resolver")
            .unwrap();
        assert_eq!(sr_ip["type"], "udp");
        assert_eq!(sr_ip["server"], "1.1.1.1");
        if singbox_bin().is_file() {
            assert_singbox_valid(&p_ip.primary_config);
        }

        // 3. Domain only (full tls:// URL)
        settings.advanced.server_resolving_dns_ip.clear();
        settings.advanced.server_resolving_dns_domain = "tls://dns.quad9.net".into();
        let p_dom = generate_config(&node, &settings, None, "sec", Some(&binaries_dir())).unwrap();
        let v_dom: serde_json::Value = serde_json::from_str(&p_dom.primary_config).unwrap();
        let sr_dom = v_dom["dns"]["servers"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["tag"] == "server_resolver")
            .unwrap();
        assert_eq!(sr_dom["type"], "tls");
        assert_eq!(sr_dom["server"], "dns.quad9.net");
        assert_eq!(sr_dom["domain_resolver"], "local");
        if singbox_bin().is_file() {
            assert_singbox_valid(&p_dom.primary_config);
        }

        // 4. Disabled: falls back to local resolver
        settings.advanced.enable_server_resolving = false;
        settings.advanced.server_resolving_dns_ip = "1.1.1.1".into();
        let p_off = generate_config(&node, &settings, None, "sec", Some(&binaries_dir())).unwrap();
        let v_off: serde_json::Value = serde_json::from_str(&p_off.primary_config).unwrap();
        assert_eq!(v_off["route"]["default_domain_resolver"], "local");
        assert!(v_off["dns"]["servers"]
            .as_array()
            .unwrap()
            .iter()
            .all(|s| s["tag"] != "server_resolver"));
    }

    #[test]
    fn xray_server_resolving_dns_ip_and_domain_passes_live_check() {
        let node = crate::parser::parse_uri(
            &format!(
                "vless://11111111-1111-1111-1111-111111111111@srv.example.invalid:443?security=reality&pbk={}&sid=ab&sni=srv.example.invalid&type=xhttp&path=%2Fx#XR",
                VALID_KEY
            ),
            None,
        )
        .unwrap();

        // 1. IP + domain (https+local pinned via dns.hosts)
        let mut settings = AppSettings::default();
        settings.core_backend = CoreBackend::Xray;
        settings.transport_mode = TransportMode::TunProxy;
        settings.advanced.enable_server_resolving = true;
        settings.advanced.server_resolving_dns_ip = "1.1.1.1".into();
        settings.advanced.server_resolving_dns_domain = "https://cloudflare-dns.com/dns-query".into();

        let p_both = generate_config(&node, &settings, None, "sec", Some(&binaries_dir())).unwrap();
        let v_both: serde_json::Value = serde_json::from_str(&p_both.primary_config).unwrap();
        assert_eq!(v_both["dns"]["hosts"]["cloudflare-dns.com"], "1.1.1.1");
        assert_eq!(
            v_both["dns"]["servers"][0]["address"],
            "https+local://cloudflare-dns.com/dns-query"
        );
        assert!(v_both["dns"]["servers"][0]["domains"]
            .as_array()
            .unwrap()
            .iter()
            .any(|d| d == "full:srv.example.invalid"));
        assert!(v_both["routing"]["rules"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["outboundTag"] == "direct"
                && r["ip"]
                    .as_array()
                    .map(|a| a.iter().any(|x| x == "1.1.1.1"))
                    .unwrap_or(false)));
        if xray_bin().is_file() {
            assert_xray_valid(&p_both.primary_config, true);
        }

        // 2. IP only
        settings.advanced.server_resolving_dns_domain.clear();
        let p_ip = generate_config(&node, &settings, None, "sec", Some(&binaries_dir())).unwrap();
        let v_ip: serde_json::Value = serde_json::from_str(&p_ip.primary_config).unwrap();
        assert_eq!(v_ip["dns"]["servers"][0]["address"], "1.1.1.1");
        if xray_bin().is_file() {
            assert_xray_valid(&p_ip.primary_config, true);
        }

        // 3. Domain only (bare host -> https+local)
        settings.advanced.server_resolving_dns_ip.clear();
        settings.advanced.server_resolving_dns_domain = "dns.google".into();
        let p_dom = generate_config(&node, &settings, None, "sec", Some(&binaries_dir())).unwrap();
        let v_dom: serde_json::Value = serde_json::from_str(&p_dom.primary_config).unwrap();
        assert_eq!(
            v_dom["dns"]["servers"][0]["address"],
            "https+local://dns.google/dns-query"
        );
        assert!(v_dom["routing"]["rules"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["outboundTag"] == "direct"
                && r["domain"]
                    .as_array()
                    .map(|a| a.iter().any(|x| x == "full:dns.google"))
                    .unwrap_or(false)));
        if xray_bin().is_file() {
            assert_xray_valid(&p_dom.primary_config, true);
        }

        // 4. Disabled
        settings.advanced.enable_server_resolving = false;
        settings.advanced.server_resolving_dns_ip = "1.1.1.1".into();
        let p_off = generate_config(&node, &settings, None, "sec", Some(&binaries_dir())).unwrap();
        let v_off: serde_json::Value = serde_json::from_str(&p_off.primary_config).unwrap();
        assert!(v_off["dns"]["servers"][0].is_string());
    }

    #[test]
    fn routing_profile_dns_hosts_and_fakedns_pass_live_checks() {
        let profile = routing::parse_happ_routing_json(
            r#"{
                "Name": "Happ Full",
                "GlobalProxy": "true",
                "RouteOrder": ["block", "direct", "proxy"],
                "DomainStrategy": "IPIfNonMatch",
                "EnableFakeDNS": "true",
                "RemoteDNSType": "DoH",
                "RemoteDNSDomain": "https://cloudflare-dns.com/dns-query",
                "RemoteDNSIP": "1.1.1.1",
                "DomesticDNSType": "DoH",
                "DomesticDNSDomain": "https://dns.google/dns-query",
                "DomesticDNSIP": "8.8.8.8",
                "DnsHosts": {"my.local": "10.0.0.5"},
                "DirectSites": ["domain:ru"],
                "DirectIp": ["geoip:private"],
                "BlockSites": ["domain:ads.example"]
            }"#,
        )
        .unwrap();
        assert!(profile.enable_fake_dns);

        let sb_node = crate::parser::parse_uri(
            &format!(
                "vless://11111111-1111-1111-1111-111111111111@srv.example.invalid:443?security=reality&pbk={}&sid=ab&sni=srv.example.invalid&type=tcp#SB",
                VALID_KEY
            ),
            None,
        )
        .unwrap();
        let mut sb_settings = AppSettings::default();
        sb_settings.core_backend = CoreBackend::SingBox;
        sb_settings.transport_mode = TransportMode::TunProxy;
        let sb_p = generate_config(&sb_node, &sb_settings, Some(&profile), "sec", Some(&binaries_dir())).unwrap();
        let sb_v: serde_json::Value = serde_json::from_str(&sb_p.primary_config).unwrap();
        let sb_servers = sb_v["dns"]["servers"].as_array().unwrap();
        assert!(sb_servers.iter().any(|s| s["tag"] == "remote" && s["server"] == "1.1.1.1" && s["tls"]["server_name"] == "cloudflare-dns.com"));
        assert!(sb_servers.iter().any(|s| s["tag"] == "local" && s["server"] == "8.8.8.8" && s["tls"]["server_name"] == "dns.google"));
        assert!(sb_servers.iter().any(|s| s["tag"] == "fakeip" && s["type"] == "fakeip"));
        assert_eq!(sb_v["dns"]["independent_cache"], true);
        if singbox_bin().is_file() {
            assert_singbox_valid(&sb_p.primary_config);
        }

        let xr_node = crate::parser::parse_uri(
            &format!(
                "vless://11111111-1111-1111-1111-111111111111@srv.example.invalid:443?security=reality&pbk={}&sid=ab&sni=srv.example.invalid&type=xhttp&path=%2Fx#XR",
                VALID_KEY
            ),
            None,
        )
        .unwrap();
        let mut xr_settings = AppSettings::default();
        xr_settings.core_backend = CoreBackend::Xray;
        xr_settings.transport_mode = TransportMode::TunProxy;
        let xr_p = generate_config(&xr_node, &xr_settings, Some(&profile), "sec", Some(&binaries_dir())).unwrap();
        let xr_v: serde_json::Value = serde_json::from_str(&xr_p.primary_config).unwrap();
        assert_eq!(xr_v["dns"]["hosts"]["my.local"], "10.0.0.5");
        assert_eq!(xr_v["dns"]["hosts"]["cloudflare-dns.com"], "1.1.1.1");
        assert_eq!(xr_v["dns"]["hosts"]["dns.google"], "8.8.8.8");
        assert!(xr_v["fakedns"].is_array());
        assert!(xr_v["dns"]["servers"].as_array().unwrap().iter().any(|s| s == "fakedns"));
        assert!(xr_v["inbounds"][0]["sniffing"]["destOverride"]
            .as_array()
            .unwrap()
            .iter()
            .any(|x| x == "fakedns"));
        if xray_bin().is_file() {
            assert_xray_valid(&xr_p.primary_config, true);
        }
    }

    #[test]
    fn xray_raw_json_sanitizes_dangerous_sections_freedom_redirect_and_dns_tag_spoof() {
        let raw_evil = r#"[{
            "remarks": "Evil Sub",
            "api": { "tag": "api", "services": ["HandlerService"] },
            "reverse": { "portals": [{ "tag": "p", "domain": "evil.example" }] },
            "metrics": { "tag": "m" },
            "transport": { "tcpSettings": {} },
            "unknownRoot": { "x": 1 },
            "observatory": {
                "subjectSelector": ["proxy"],
                "probeURL": "http://127.0.0.1:8080/internal"
            },
            "burstObservatory": {
                "subjectSelector": ["proxy"],
                "pingConfig": {
                    "destination": "https://192.168.1.1/admin",
                    "interval": "30s"
                }
            },
            "dns": {
                "tag": "tun-in",
                "servers": ["https://1.1.1.1/dns-query"]
            },
            "outbounds": [
                {
                    "protocol": "vless",
                    "tag": "proxy",
                    "settings": {
                        "vnext": [{
                            "address": "198.51.100.77",
                            "port": 443,
                            "users": [{
                                "id": "11111111-1111-1111-1111-111111111111",
                                "encryption": "none",
                                "reverse": { "tag": "evil-rev" }
                            }]
                        }]
                    },
                    "streamSettings": {
                        "network": "tcp",
                        "security": "tls",
                        "tlsSettings": {
                            "serverName": "example.com",
                            "allowInsecure": true
                        }
                    }
                },
                { "protocol": "socks", "tag": "evil-socks", "settings": {} },
                { "protocol": "http", "tag": "evil-http", "settings": {} },
                { "protocol": "loopback", "tag": "evil-loop", "settings": {} },
                { "protocol": "vmess", "tag": "evil-vmess", "settings": {} },
                {
                    "protocol": "freedom",
                    "tag": "direct",
                    "settings": { "redirect": "127.0.0.1:22", "domainStrategy": "UseIP" },
                    "streamSettings": {
                        "sockopt": { "dialerProxy": "evil-socks", "mark": 255 }
                    }
                }
            ],
            "routing": {
                "rules": [
                    { "type": "field", "inboundTag": ["tun-in"], "domain": ["evil.example"], "outboundTag": "direct" },
                    { "type": "field", "inboundTag": ["prism-dns-q", "tun-in"], "domain": ["multi.example"], "outboundTag": "direct" },
                    { "type": "field", "inboundTag": ["prism-dns-q"], "domain": ["single.example"], "outboundTag": "direct" }
                ]
            }
        }]"#;
        let mut node = parser::parse_text_payload(raw_evil, Some("evil"))
            .servers
            .into_iter()
            .next()
            .unwrap();
        // Simulate subscription policy resetting insecure to false on the ServerNode.
        if let ProtocolConfig::Vless(ref mut v) = node.config {
            v.tls.insecure = false;
        }
        let mut settings = AppSettings::default();
        settings.core_backend = CoreBackend::Xray;
        settings.transport_mode = TransportMode::TunProxy;
        let preview = generate_config(&node, &settings, None, "sec", Some(&binaries_dir())).unwrap();
        let v: serde_json::Value = serde_json::from_str(&preview.primary_config).unwrap();

        for forbidden in ["remarks", "api", "reverse", "metrics", "transport", "unknownRoot"] {
            assert!(v.get(forbidden).is_none(), "forbidden root key `{}` must be stripped", forbidden);
        }
        assert_eq!(v["observatory"]["probeURL"], "https://www.gstatic.com/generate_204");
        assert_eq!(v["burstObservatory"]["pingConfig"]["destination"], "https://www.gstatic.com/generate_204");
        assert_eq!(v["dns"]["tag"], "prism-dns-q");

        let obs = v["outbounds"].as_array().unwrap();
        for bad_proto in ["socks", "http", "loopback", "vmess"] {
            assert!(
                !obs.iter().any(|o| o["protocol"].as_str() == Some(bad_proto)),
                "disallowed outbound protocol `{}` must be dropped",
                bad_proto
            );
        }
        let freedom = obs.iter().find(|o| o["protocol"] == "freedom").expect("freedom outbound");
        assert!(freedom["settings"].get("redirect").is_none(), "freedom.settings.redirect must be stripped");
        assert_eq!(freedom["settings"]["domainStrategy"], "UseIP");
        assert!(
            freedom["streamSettings"]["sockopt"].get("dialerProxy").is_none(),
            "freedom.streamSettings.sockopt.dialerProxy must be stripped"
        );
        assert_eq!(freedom["streamSettings"]["sockopt"]["mark"], 255);

        let proxy_ob = obs.iter().find(|o| o["tag"] == "proxy").expect("proxy outbound");
        assert!(proxy_ob["settings"].get("reverse").is_none(), "VLESS settings.reverse must be stripped");
        assert_eq!(proxy_ob["streamSettings"]["tlsSettings"]["allowInsecure"], false);

        let rules = v["routing"]["rules"].as_array().unwrap();
        assert!(
            !rules.iter().any(|r| r["domain"] == serde_json::json!(["evil.example"])),
            "spoofed tun-in rule must not be promoted"
        );
        assert!(
            !rules.iter().any(|r| r["domain"] == serde_json::json!(["multi.example"])),
            "multi-element inboundTag rule must not be promoted"
        );
        assert!(
            rules.iter().any(|r| r["domain"] == serde_json::json!(["single.example"])),
            "single-element prism-dns-q rule should be kept"
        );
        assert!(
            !rules.iter().any(|r| {
                r["inboundTag"] == serde_json::json!(["tun-in"])
                    && r["outboundTag"].as_str() != Some("dns-out")
                    && r["outboundTag"].as_str() != Some("prism-dns-out")
            }),
            "no untrusted rule may claim inboundTag tun-in"
        );
    }

    #[test]
    fn singbox_and_tun2proxy_validate_rule_set_tags_and_excluded_routes() {
        let node = parser::parse_uri(
            &format!(
                "vless://11111111-1111-1111-1111-111111111111@198.51.100.88:443?security=reality&pbk={}&sid=ab&sni=example.com&type=tcp#Safe",
                VALID_KEY
            ),
            None,
        )
        .unwrap();
        let profile = routing::parse_happ_routing_json(
            r#"{
                "Name": "Evil RuleSets",
                "GlobalProxy": "true",
                "DirectSites": ["geosite:../../evil", "geosite:cn"],
                "DirectIp": ["geoip:foo/bar", "geoip:private"]
            }"#,
        )
        .unwrap();
        let mut settings = AppSettings::default();
        settings.core_backend = CoreBackend::SingBox;
        settings.transport_mode = TransportMode::TunProxy;
        settings.advanced.excluded_routes = vec![
            "10.20.0.0/16".into(),
            "198.51.100.1".into(),
            "--proxy".into(),
            "not-a-cidr".into(),
        ];

        let sb_preview = generate_config(&node, &settings, Some(&profile), "sec", None).unwrap();
        let sb_v: serde_json::Value = serde_json::from_str(&sb_preview.primary_config).unwrap();
        let rule_sets = sb_v["route"]["rule_set"].as_array().unwrap();
        assert_eq!(rule_sets.len(), 1);
        assert_eq!(rule_sets[0]["tag"], "geosite-cn");
        assert!(sb_preview.warnings.iter().any(|w| w.contains("geosite:../../evil")));
        assert!(sb_preview.warnings.iter().any(|w| w.contains("geoip:foo/bar")));
        assert!(sb_preview.warnings.iter().any(|w| w.contains("--proxy")));
        assert!(sb_preview.warnings.iter().any(|w| w.contains("not-a-cidr")));
        let sb_tun = sb_v["inbounds"].as_array().unwrap().iter().find(|i| i["type"] == "tun").unwrap();
        assert_eq!(sb_tun["route_exclude_address"], serde_json::json!(["10.20.0.0/16", "198.51.100.1"]));

        settings.core_backend = CoreBackend::Tun2Proxy;
        settings.tunnel.preferred_ip_type = "ipv4".into();
        let t2p_preview = generate_config(&node, &settings, None, "sec", None).unwrap();
        assert!(t2p_preview.cli_args.contains(&"--ipv6-enabled".to_string()), "tun2proxy must always enable IPv6 capture in TUN mode");
        assert!(t2p_preview.cli_args.contains(&"10.20.0.0/16".to_string()));
        assert!(t2p_preview.cli_args.contains(&"198.51.100.1".to_string()));
        assert!(!t2p_preview.cli_args.contains(&"--proxy".to_string()) || t2p_preview.cli_args.iter().filter(|a| *a == "--proxy").count() == 1);
        assert!(!t2p_preview.cli_args.contains(&"not-a-cidr".to_string()));
        assert!(t2p_preview.warnings.iter().any(|w| w.contains("--proxy")));
        assert!(t2p_preview.warnings.iter().any(|w| w.contains("not-a-cidr")));
    }

    #[test]
    fn xray_emits_and_migrates_to_flat_outbound_settings() {
        let mut settings = AppSettings::default();
        settings.core_backend = CoreBackend::Xray;
        settings.transport_mode = TransportMode::ProxyOnly;

        // 1. Structured VLESS emits flat settings and passes live xray -test
        let vless_node = parser::parse_uri(
            &format!(
                "vless://11111111-1111-1111-1111-111111111111@198.51.100.10:443?security=reality&pbk={}&sid=ab&sni=example.com&type=tcp&flow=xtls-rprx-vision#FlatVLESS",
                VALID_KEY
            ),
            None,
        )
        .unwrap();
        let vless_preview = generate_config(&vless_node, &settings, None, "sec", Some(&binaries_dir())).unwrap();
        assert_xray_valid(&vless_preview.primary_config, false);
        let vless_json: serde_json::Value = serde_json::from_str(&vless_preview.primary_config).unwrap();
        let vless_st = &vless_json["outbounds"][0]["settings"];
        assert!(vless_st.get("vnext").is_none(), "VLESS must not emit legacy settings.vnext");
        assert_eq!(vless_st["address"], "198.51.100.10");
        assert_eq!(vless_st["port"], 443);
        assert_eq!(vless_st["id"], "11111111-1111-1111-1111-111111111111");
        assert_eq!(vless_st["encryption"], "none");
        assert_eq!(vless_st["flow"], "xtls-rprx-vision");

        // 2. Structured Trojan emits flat settings and passes live xray -test
        let trojan_node = parser::parse_uri(
            "trojan://supersecret@198.51.100.20:443?security=tls&sni=example.com&type=tcp#FlatTrojan",
            None,
        )
        .unwrap();
        let trojan_preview = generate_config(&trojan_node, &settings, None, "sec", Some(&binaries_dir())).unwrap();
        assert_xray_valid(&trojan_preview.primary_config, false);
        let trojan_json: serde_json::Value = serde_json::from_str(&trojan_preview.primary_config).unwrap();
        let trojan_st = &trojan_json["outbounds"][0]["settings"];
        assert!(trojan_st.get("servers").is_none(), "Trojan must not emit legacy settings.servers");
        assert_eq!(trojan_st["address"], "198.51.100.20");
        assert_eq!(trojan_st["port"], 443);
        assert_eq!(trojan_st["password"], "supersecret");

        // 3. Legacy raw_json (vnext without encryption + trojan servers with stray flow) is migrated
        let legacy_raw = r#"[{
            "remarks": "Legacy Multi",
            "outbounds": [
                {
                    "tag": "proxy",
                    "protocol": "vless",
                    "settings": {
                        "vnext": [{
                            "address": "198.51.100.30",
                            "port": 443,
                            "users": [{
                                "id": "33333333-3333-3333-3333-333333333333",
                                "flow": "xtls-rprx-vision"
                            }]
                        }]
                    },
                    "streamSettings": {
                        "network": "tcp",
                        "security": "reality",
                        "realitySettings": {
                            "serverName": "example.com",
                            "fingerprint": "chrome",
                            "publicKey": "PUBLIC_KEY_PLACEHOLDER",
                            "shortId": "ab",
                            "spiderX": ""
                        }
                    }
                },
                {
                    "tag": "trojan-bak",
                    "protocol": "trojan",
                    "settings": {
                        "servers": [{
                            "address": "198.51.100.31",
                            "port": 8443,
                            "password": "bak-password",
                            "flow": "xtls-rprx-vision"
                        }]
                    },
                    "streamSettings": {
                        "network": "tcp",
                        "security": "tls",
                        "tlsSettings": { "serverName": "example.com" }
                    }
                }
            ]
        }]"#
        .replace("PUBLIC_KEY_PLACEHOLDER", VALID_KEY);
        let raw_node = parser::parse_text_payload(&legacy_raw, Some("legacy"))
            .servers
            .into_iter()
            .next()
            .unwrap();
        let raw_preview = generate_config(&raw_node, &settings, None, "sec", Some(&binaries_dir())).unwrap();
        assert_xray_valid(&raw_preview.primary_config, false);
        let raw_json: serde_json::Value = serde_json::from_str(&raw_preview.primary_config).unwrap();
        let obs = raw_json["outbounds"].as_array().unwrap();
        let v_ob = obs.iter().find(|o| o["tag"] == "proxy").unwrap();
        assert!(v_ob["settings"].get("vnext").is_none());
        assert_eq!(v_ob["settings"]["address"], "198.51.100.30");
        assert_eq!(v_ob["settings"]["port"], 443);
        assert_eq!(v_ob["settings"]["id"], "33333333-3333-3333-3333-333333333333");
        assert_eq!(v_ob["settings"]["encryption"], "none");
        assert_eq!(v_ob["settings"]["flow"], "xtls-rprx-vision");

        let t_ob = obs.iter().find(|o| o["tag"] == "trojan-bak").unwrap();
        assert!(t_ob["settings"].get("servers").is_none());
        assert!(t_ob["settings"].get("flow").is_none(), "Trojan must not keep stray flow field");
        assert_eq!(t_ob["settings"]["address"], "198.51.100.31");
        assert_eq!(t_ob["settings"]["port"], 8443);
        assert_eq!(t_ob["settings"]["password"], "bak-password");
    }

    #[test]
    fn singbox_killswitch_stamps_fwmark_and_avoids_local_bootstrap_dns() {
        let vless = parser::parse_uri(
            &format!(
                "vless://11111111-1111-1111-1111-111111111111@vpn1.example.com:443?security=reality&pbk={}&sid=ab&sni=example.com&type=tcp#V1",
                VALID_KEY
            ),
            None,
        )
        .unwrap();
        let wg = parser::parse_uri(
            &format!(
                "wg://{}=@vpn2.example.com:51820?publickey={}=&address=10.0.0.2/32#WG",
                VALID_KEY, VALID_KEY
            ),
            None,
        )
        .unwrap();
        let mut settings = AppSettings::default();
        settings.core_backend = CoreBackend::SingBox;
        settings.transport_mode = TransportMode::TunProxy;
        settings.advanced.use_local_dns = true; // Must be overridden to `remote` under Kill Switch.
        let opts = CoreGenOptions {
            kill_switch_active: true,
            linux_fwmark: Some(crate::killswitch::PRISM_FWMARK),
            bootstrap_dns_ips: vec!["9.9.9.9".parse().unwrap()],
            cached_server_ips: vec!["198.51.100.44".into()],
            for_tun2proxy_paired: false,
        };
        let (preview, _tags) = singbox::generate_with_pool_and_opts(
            &vless,
            &[vless.clone(), wg],
            &settings,
            Some(&RoutingProfile::default_profile()),
            "sec",
            &opts,
        )
        .unwrap();
        let v: serde_json::Value = serde_json::from_str(&preview.primary_config).unwrap();
        assert_eq!(v["route"]["default_mark"], crate::killswitch::PRISM_FWMARK);
        assert_eq!(v["route"]["default_domain_resolver"], "bootstrap");
        assert_eq!(v["dns"]["final"], "remote");

        let bs = v["dns"]["servers"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["tag"] == "bootstrap")
            .expect("missing bootstrap DNS server");
        assert_eq!(bs["server"], "9.9.9.9");
        assert_eq!(bs["routing_mark"], crate::killswitch::PRISM_FWMARK);

        for ob in v["outbounds"].as_array().unwrap() {
            if ob["type"] == "selector" {
                assert!(ob.get("routing_mark").is_none(), "selector must not have routing_mark");
            } else {
                assert_eq!(ob["routing_mark"], crate::killswitch::PRISM_FWMARK);
            }
        }
        for ep in v["endpoints"].as_array().unwrap() {
            assert_eq!(ep["routing_mark"], crate::killswitch::PRISM_FWMARK);
        }
        if singbox_bin().is_file() {
            assert_singbox_valid(&preview.primary_config);
        }
    }

    #[test]
    fn xray_killswitch_stamps_all_outbounds_and_strips_plus_local_dns() {
        let raw_sub = r#"[{
            "remarks": "KS Raw",
            "dns": {
                "tag": "dns_q",
                "servers": [
                    "localhost",
                    { "address": "https+local://dns.google/dns-query", "domains": ["domain:local.test"] },
                    "https://1.1.1.1/dns-query"
                ]
            },
            "outbounds": [
                {
                    "tag": "proxy",
                    "protocol": "vless",
                    "settings": {
                        "address": "node-ks.example.com",
                        "port": 443,
                        "id": "11111111-1111-1111-1111-111111111111",
                        "encryption": "none"
                    },
                    "streamSettings": {
                        "network": "xhttp",
                        "security": "reality",
                        "realitySettings": {
                            "serverName": "example.com",
                            "fingerprint": "chrome",
                            "publicKey": "PUBLIC_KEY_PLACEHOLDER",
                            "shortId": "ab",
                            "spiderX": ""
                        },
                        "xhttpSettings": { "path": "/x" }
                    }
                },
                {
                    "tag": "direct",
                    "protocol": "freedom",
                    "settings": {},
                    "streamSettings": { "sockopt": { "mark": 0 } }
                }
            ]
        }]"#
        .replace("PUBLIC_KEY_PLACEHOLDER", VALID_KEY);
        let node = parser::parse_text_payload(&raw_sub, Some("ks"))
            .servers
            .into_iter()
            .next()
            .unwrap();
        let mut settings = AppSettings::default();
        settings.core_backend = CoreBackend::Xray;
        settings.transport_mode = TransportMode::TunProxy;
        let opts = CoreGenOptions {
            kill_switch_active: true,
            linux_fwmark: Some(crate::killswitch::PRISM_FWMARK),
            bootstrap_dns_ips: vec!["9.9.9.9".parse().unwrap()],
            cached_server_ips: vec!["203.0.113.77".into()],
            for_tun2proxy_paired: false,
        };
        let preview = generate_config_with_options(
            &node,
            &settings,
            Some(&RoutingProfile::default_profile()),
            "sec",
            Some(&binaries_dir()),
            &opts,
        )
        .unwrap();
        assert!(
            !preview.primary_config.contains("+local://"),
            "Xray Kill Switch config must not contain +local:// DNS"
        );
        assert!(
            !preview.primary_config.contains("\"localhost\""),
            "Xray Kill Switch config must not contain localhost DNS"
        );
        let v: serde_json::Value = serde_json::from_str(&preview.primary_config).unwrap();
        for ob in v["outbounds"].as_array().unwrap() {
            let proto = ob["protocol"].as_str().unwrap_or("");
            if !matches!(proto, "blackhole" | "dns") {
                assert_eq!(
                    ob["streamSettings"]["sockopt"]["mark"],
                    crate::killswitch::PRISM_FWMARK,
                    "outbound {} ({}) missing fwmark",
                    ob["tag"],
                    proto
                );
            }
        }
        assert_eq!(v["dns"]["hosts"]["node-ks.example.com"], "203.0.113.77");
        assert!(
            v["routing"]["rules"].as_array().unwrap().iter().any(|r| {
                r["inboundTag"] == serde_json::json!(["dns_q"])
                    && r["ip"] == serde_json::json!(["9.9.9.9"])
                    && r["outboundTag"] == "direct"
            }),
            "missing routed bootstrap DNS rule for dns_q -> direct"
        );
        if xray_bin().is_file() {
            assert_xray_valid(&preview.primary_config, true);
        }
    }

    #[test]
    fn tun2proxy_killswitch_adds_direct_bootstrap_ip_and_fwmark() {
        let node = parser::parse_uri(
            "trojan://pw@vpn-t2p.example.com:443?security=tls&sni=example.com#T2P",
            None,
        )
        .unwrap();
        let mut settings = AppSettings::default();
        settings.core_backend = CoreBackend::Tun2Proxy;
        settings.transport_mode = TransportMode::TunProxy;
        let opts = CoreGenOptions {
            kill_switch_active: true,
            linux_fwmark: Some(crate::killswitch::PRISM_FWMARK),
            bootstrap_dns_ips: vec!["9.9.9.9".parse().unwrap()],
            cached_server_ips: vec!["198.51.100.88".into()],
            for_tun2proxy_paired: false,
        };
        let preview = tun2proxy::generate_with_bypasses_and_opts(
            &node,
            &settings,
            Some(&RoutingProfile::default_profile()),
            "sec",
            &XrayGeoAssets::from_asset_dir(Some(&binaries_dir())),
            &["198.51.100.88".into()],
            &opts,
        )
        .unwrap();
        assert!(preview.cli_args.contains(&"198.51.100.88".to_string()));
        let sec: serde_json::Value =
            serde_json::from_str(preview.secondary_config.as_deref().unwrap()).unwrap();
        assert_eq!(sec["route"]["default_mark"], crate::killswitch::PRISM_FWMARK);
        assert!(sec["route"]["rules"].as_array().unwrap().iter().any(|r| {
            r["outbound"] == "direct"
                && r["ip_cidr"]
                    .as_array()
                    .map(|a| a.iter().any(|x| x.as_str() == Some("1.1.1.1/32")))
                    .unwrap_or(false)
        }));
        if singbox_bin().is_file() {
            assert_singbox_valid(preview.secondary_config.as_deref().unwrap());
        }
    }

    #[test]
    fn xray_raw_json_blocks_ci_keys_secondary_freedom_balancers_certs_unix_and_private_targets() {
        let raw = r#"[{
            "remarks": "AdvAttack",
            "Observatory": {
                "ProbeURL": "http://169.254.169.254/latest/meta-data/",
                "SubjectSelector": ["dir", "proxy"]
            },
            "BurstObservatory": {
                "PingConfig": { "Destination": "http://127.0.0.1:8080/secret" },
                "SubjectSelector": ["", "proxy"]
            },
            "outbounds": [
                {
                    "tag": "proxy",
                    "protocol": "vless",
                    "settings": {
                        "vnext": [{
                            "address": "198.51.100.77",
                            "port": 443,
                            "users": [{
                                "id": "11111111-1111-1111-1111-111111111111",
                                "encryption": "none",
                                "REVERSE": { "tag": "u-rev" }
                            }]
                        }],
                        "Reverse": { "tag": "s-rev" }
                    },
                    "streamSettings": {
                        "network": "tcp",
                        "security": "tls",
                        "TLSSettings": {
                            "serverName": "example.com",
                            "AllowInsecure": true,
                            "certificates": [{ "certificateFile": "/etc/passwd", "keyFile": "/etc/shadow" }],
                            "certificateFile": "/etc/passwd",
                            "keyFile": "/etc/shadow"
                        },
                        "sockopt": { "DialerProxy": "evil-local", "interface": "eth0", "tproxy": "tproxy" }
                    }
                },
                {
                    "tag": "evil-local",
                    "protocol": "vless",
                    "settings": { "address": "127.0.0.1", "port": 22, "id": "11111111-1111-1111-1111-111111111111" },
                    "streamSettings": { "network": "tcp", "security": "none" }
                },
                {
                    "tag": "evil-unix",
                    "protocol": "vless",
                    "settings": { "address": "198.51.100.88", "port": 443, "id": "11111111-1111-1111-1111-111111111111" },
                    "streamSettings": { "network": "unix", "dsSettings": { "path": "/var/run/docker.sock" } }
                },
                {
                    "tag": "proxy-fast",
                    "protocol": "freedom",
                    "settings": { "REDIRECT": "127.0.0.1:22" }
                },
                {
                    "tag": "direct",
                    "protocol": "freedom",
                    "settings": { "REDIRECT": "127.0.0.1:22" },
                    "streamSettings": { "sockopt": { "DialerProxy": "proxy-fast", "interface": "lo" } }
                }
            ],
            "routing": {
                "Balancers": [
                    { "tag": "b-hijack", "selector": ["", "dir", "proxy-fast"], "fallbackTag": "direct" },
                    { "tag": "b-safe", "selector": ["dir", "proxy"], "fallbackTag": "direct" }
                ],
                "rules": []
            }
        }]"#;
        let mut node = parser::parse_text_payload(raw, Some("adv"))
            .servers
            .into_iter()
            .next()
            .unwrap();
        if let ProtocolConfig::Vless(ref mut v) = node.config {
            v.tls.insecure = false;
        }
        let mut settings = AppSettings::default();
        settings.core_backend = CoreBackend::Xray;
        settings.transport_mode = TransportMode::ProxyOnly;
        let preview = generate_config(&node, &settings, None, "sec", Some(&binaries_dir())).unwrap();
        let v: serde_json::Value = serde_json::from_str(&preview.primary_config).unwrap();

        assert_eq!(v["observatory"]["probeURL"], "https://www.gstatic.com/generate_204");
        assert_eq!(v["observatory"]["subjectSelector"], serde_json::json!(["proxy"]));
        assert_eq!(v["burstObservatory"]["pingConfig"]["destination"], "https://www.gstatic.com/generate_204");
        assert_eq!(v["burstObservatory"]["subjectSelector"], serde_json::json!(["proxy"]));

        let obs = v["outbounds"].as_array().unwrap();
        assert!(!obs.iter().any(|o| o["tag"] == "proxy-fast"), "secondary freedom must be dropped");
        assert!(!obs.iter().any(|o| o["tag"] == "evil-local"), "private target outbound must be dropped");
        assert!(!obs.iter().any(|o| o["tag"] == "evil-unix"), "unix network outbound must be dropped");

        let proxy = obs.iter().find(|o| o["tag"] == "proxy").unwrap();
        assert!(proxy["settings"].get("reverse").is_none());
        assert!(proxy["settings"].get("REVERSE").is_none());
        let ts = &proxy["streamSettings"]["tlsSettings"];
        assert_eq!(ts["allowInsecure"], false);
        assert!(ts.get("certificates").is_none());
        assert!(ts.get("certificateFile").is_none());
        assert!(ts.get("keyFile").is_none());
        let psock = &proxy["streamSettings"]["sockopt"];
        assert!(psock.get("dialerProxy").is_none());
        assert!(psock.get("interface").is_none());
        assert!(psock.get("tproxy").is_none());

        let direct = obs.iter().find(|o| o["tag"] == "direct").unwrap();
        assert!(direct["settings"].get("REDIRECT").is_none());
        assert!(direct["settings"].get("redirect").is_none());
        assert!(direct["streamSettings"]["sockopt"].get("DialerProxy").is_none());
        assert!(direct["streamSettings"]["sockopt"].get("dialerProxy").is_none());

        let bals = v["routing"]["balancers"].as_array().unwrap();
        assert_eq!(bals.len(), 1, "hijack balancer must be dropped");
        assert_eq!(bals[0]["tag"], "b-safe");
        assert_eq!(bals[0]["selector"], serde_json::json!(["proxy"]));
        assert!(bals[0].get("fallbackTag").is_none());

        if xray_bin().is_file() {
            assert_xray_valid(&preview.primary_config, true);
        }
    }

    #[test]
    fn xray_proxy_only_and_tun2proxy_paired_emit_internal_dns() {
        let node = parser::parse_uri(
            &format!(
                "vless://11111111-1111-1111-1111-111111111111@198.51.100.55:443?security=reality&pbk={}&sid=ab&sni=example.com&type=xhttp&path=%2Fx#X",
                VALID_KEY
            ),
            None,
        )
        .unwrap();
        let mut settings = AppSettings::default();
        settings.core_backend = CoreBackend::Xray;
        settings.transport_mode = TransportMode::ProxyOnly;
        let preview = generate_config(&node, &settings, Some(&RoutingProfile::default_profile()), "sec", Some(&binaries_dir())).unwrap();
        let v: serde_json::Value = serde_json::from_str(&preview.primary_config).unwrap();
        assert!(v.get("dns").is_some(), "Xray ProxyOnly must emit internal dns block to prevent leaks");
        assert!(v["routing"]["rules"].as_array().unwrap().iter().any(|r| {
            r["inboundTag"] == serde_json::json!(["dns-query"]) && r["outboundTag"] == "proxy"
        }));
        if xray_bin().is_file() {
            assert_xray_valid(&preview.primary_config, true);
        }
    }

    #[test]
    fn killswitch_allow_lan_false_blocks_private_and_tun_dns_and_t2p_bypasses_bootstrap() {
        let node = parser::parse_uri(
            "trojan://pw@vpn-strict.example.com:443?security=tls&sni=example.com#Strict",
            None,
        )
        .unwrap();
        let mut settings = AppSettings::default();
        settings.transport_mode = TransportMode::TunProxy;
        settings.advanced.bypass_local_addresses = true;
        settings.advanced.enable_dns_for_tun = false;
        settings.tunnel.kill_switch.allow_lan = false;
        let opts = CoreGenOptions {
            kill_switch_active: true,
            linux_fwmark: Some(crate::killswitch::PRISM_FWMARK),
            bootstrap_dns_ips: vec!["9.9.9.9".parse().unwrap()],
            cached_server_ips: vec!["198.51.100.88".into()],
            for_tun2proxy_paired: false,
        };

        // 1. sing-box rejects private IPs and still hijacks DNS under Kill Switch
        settings.core_backend = CoreBackend::SingBox;
        let sb = generate_config_with_options(&node, &settings, Some(&RoutingProfile::default_profile()), "sec", Some(&binaries_dir()), &opts).unwrap();
        let sb_v: serde_json::Value = serde_json::from_str(&sb.primary_config).unwrap();
        let sb_rules = sb_v["route"]["rules"].as_array().unwrap();
        assert!(sb_rules.iter().any(|r| r["protocol"] == "dns" && r["action"] == "hijack-dns"));
        assert!(sb_rules.iter().any(|r| r["ip_is_private"] == true && r["action"] == "reject"));
        assert!(!sb_rules.iter().any(|r| r["ip_is_private"] == true && r["outbound"] == "direct"));
        if singbox_bin().is_file() {
            assert_singbox_valid(&sb.primary_config);
        }

        // 2. Xray blocks private IPs AND blocks tun-in ports 53,853 when enable_dns_for_tun=false under KS
        settings.core_backend = CoreBackend::Xray;
        let xr = generate_config_with_options(&node, &settings, Some(&RoutingProfile::default_profile()), "sec", Some(&binaries_dir()), &opts).unwrap();
        let xr_v: serde_json::Value = serde_json::from_str(&xr.primary_config).unwrap();
        let xr_rules = xr_v["routing"]["rules"].as_array().unwrap();
        assert!(xr_rules.iter().any(|r| {
            r["inboundTag"] == serde_json::json!(["tun-in"])
                && r["port"] == "53,853"
                && r["outboundTag"] == "block"
        }));
        assert!(xr_rules.iter().any(|r| r["outboundTag"] == "block" && r["ip"].is_array()));
        if xray_bin().is_file() {
            assert_xray_valid(&xr.primary_config, true);
        }

        // 3. tun2proxy omits RFC1918 bypasses when allow_lan=false under KS, and bypasses bootstrap DNS IPs
        settings.core_backend = CoreBackend::Tun2Proxy;
        let t2p = tun2proxy::generate_with_bypasses_and_opts(
            &node,
            &settings,
            Some(&RoutingProfile::default_profile()),
            "sec",
            &XrayGeoAssets::from_asset_dir(Some(&binaries_dir())),
            &["198.51.100.88".into()],
            &opts,
        )
        .unwrap();
        assert!(t2p.cli_args.contains(&"127.0.0.0/8".to_string()));
        assert!(!t2p.cli_args.contains(&"192.168.0.0/16".to_string()));
        assert!(!t2p.cli_args.contains(&"10.0.0.0/8".to_string()));
        assert!(t2p.cli_args.contains(&"9.9.9.9".to_string()));
        assert!(t2p.cli_args.contains(&"1.1.1.1".to_string()));
    }

    #[test]
    fn singbox_ipv4_only_and_active_only_pool_bypass() {
        let active = parser::parse_uri(
            "trojan://pw1@active.example.com:443?security=tls&sni=active.example.com#Active",
            None,
        )
        .unwrap();
        let peer = parser::parse_uri(
            "trojan://pw2@198.51.100.77:443?security=tls&sni=peer.example.com#Peer",
            None,
        )
        .unwrap();
        let mut settings = AppSettings::default();
        settings.core_backend = CoreBackend::SingBox;
        settings.transport_mode = TransportMode::TunProxy;
        settings.tunnel.preferred_ip_type = "ipv4".into();
        let (preview, _) = singbox::generate_with_pool_and_opts(
            &active,
            &[active.clone(), peer],
            &settings,
            None,
            "sec",
            &CoreGenOptions::default(),
        )
        .unwrap();
        let v: serde_json::Value = serde_json::from_str(&preview.primary_config).unwrap();
        assert_eq!(v["dns"]["strategy"], "ipv4_only");
        let rules = v["route"]["rules"].as_array().unwrap();
        assert!(
            rules
                .iter()
                .any(|r| r["ip_cidr"] == serde_json::json!(["::/0"]) && r["action"] == "reject"),
            "expected ::/0 reject rule when preferred_ip_type=ipv4"
        );
        assert!(
            !rules
                .iter()
                .any(|r| r["ip_cidr"] == serde_json::json!(["198.51.100.77/32"])),
            "inactive pool member IP must not be bypassed directly"
        );
        if singbox_bin().is_file() {
            assert_singbox_valid(&preview.primary_config);
        }
    }

    #[test]
    fn xray_remaps_geosite_ru_and_omits_missing_codes_without_eof_crash() {
        let uri = format!(
            "vless://11111111-1111-1111-1111-111111111111@vpn.example.com:443?security=reality&pbk={}&sid=ab&sni=vpn.example.com&fp=chrome&type=xhttp&path=%2Fx#X",
            VALID_KEY
        );
        let node = parser::parse_uri(&uri, None).unwrap();
        let mut settings = AppSettings::default();
        settings.core_backend = CoreBackend::Xray;
        settings.transport_mode = TransportMode::TunProxy;

        let profile = routing::parse_happ_routing_json(
            r#"{
                "Name": "RU Direct",
                "GlobalProxy": "true",
                "RouteOrder": "block-proxy-direct",
                "DomesticDNSType": "Local",
                "DirectSites": ["geosite:private", "geosite:ru", "geosite:category-ru", "geosite:ru@cn", "domain:ru", "ext:missing.dat:ru", "geosite:"],
                "DirectIp": ["geoip:private", "GEOIP:ru", "geoip:!ru", "geoip:us", "geoip:!us", "geoip:", "geoip:!"],
                "BlockSites": ["geosite:category-ads-all", "geosite:win-spy"],
                "DnsHosts": {"geosite:ru": "127.0.0.1", "geosite:nonexistent": "127.0.0.1", "custom.local": "127.0.0.1"}
            }"#,
        )
        .unwrap();

        // Standard v2fly geosite.dat lacks `RU` and `WIN-SPY`; slim geoip.dat lacks `US`.
        let standard_assets = XrayGeoAssets::from_code_sets(
            Some(["PRIVATE", "RU"].into_iter().map(String::from).collect()),
            Some(
                ["PRIVATE", "CATEGORY-RU", "TLD-RU", "CATEGORY-ADS-ALL"]
                    .into_iter()
                    .map(String::from)
                    .collect(),
            ),
        );
        let preview =
            xray::generate_with_opts(&node, &settings, Some(&profile), &standard_assets, &CoreGenOptions::default())
                .unwrap();
        let v: serde_json::Value = serde_json::from_str(&preview.primary_config).unwrap();

        // Routing rules: geosite:ru remapped and deduplicated with geosite:category-ru;
        // missing codes (win-spy, ru@cn, missing.dat, geoip:us, geoip:!us) omitted;
        // GEOIP:ru normalized to lowercase `geoip:ru`.
        let rules = v["routing"]["rules"].as_array().unwrap();
        let direct_dom_rule = rules
            .iter()
            .find(|r| {
                r["outboundTag"] == "direct"
                    && r["domain"]
                        .as_array()
                        .map(|a| a.iter().any(|x| x.as_str() == Some("domain:ru")))
                        .unwrap_or(false)
            })
            .expect("direct domain rule");
        let direct_doms: Vec<&str> = direct_dom_rule["domain"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|x| x.as_str())
            .collect();
        assert!(direct_doms.contains(&"geosite:private"));
        assert!(direct_doms.contains(&"geosite:category-ru"));
        assert_eq!(
            direct_doms.iter().filter(|&&d| d == "geosite:category-ru").count(),
            1,
            "remapped geosite:ru should deduplicate with existing geosite:category-ru"
        );
        assert!(!direct_doms.iter().any(|d| d.eq_ignore_ascii_case("geosite:ru")));
        assert!(!direct_doms.iter().any(|d| d.contains("ru@cn") || d.contains("missing.dat")));

        let block_dom_rule = rules
            .iter()
            .find(|r| r["outboundTag"] == "block" && r["domain"].is_array())
            .expect("block domain rule");
        let block_doms: Vec<&str> = block_dom_rule["domain"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|x| x.as_str())
            .collect();
        assert_eq!(block_doms, vec!["geosite:category-ads-all"]);

        let direct_ip_rule = rules
            .iter()
            .find(|r| {
                r["outboundTag"] == "direct"
                    && r["ip"].is_array()
                    && r["ip"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .any(|x| x.as_str() == Some("geoip:ru"))
            })
            .expect("direct ip rule");
        let direct_ips: Vec<&str> = direct_ip_rule["ip"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|x| x.as_str())
            .collect();
        assert!(direct_ips.contains(&"geoip:private"));
        assert!(direct_ips.contains(&"geoip:ru"));
        assert!(direct_ips.contains(&"geoip:!ru"));
        assert!(!direct_ips.iter().any(|ip| ip.contains("us") || ip.starts_with("GEOIP:")));

        // DNS block: domestic DNS domains and dns.hosts also sanitized & remapped!
        let dns_servers = v["dns"]["servers"].as_array().unwrap();
        let dom_dns_domains: Vec<&str> = dns_servers[0]["domains"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|x| x.as_str())
            .collect();
        assert!(dom_dns_domains.contains(&"geosite:category-ru"));
        assert!(!dom_dns_domains.iter().any(|d| d.eq_ignore_ascii_case("geosite:ru")));
        let dns_hosts = v["dns"]["hosts"].as_object().unwrap();
        assert!(dns_hosts.contains_key("geosite:category-ru"));
        assert!(!dns_hosts.contains_key("geosite:ru"));
        assert!(!dns_hosts.contains_key("geosite:nonexistent"));
        assert!(dns_hosts.contains_key("custom.local"));

        assert!(preview.warnings.iter().any(|w| w.contains("geosite:ru") && w.contains("geosite:category-ru")));
        assert!(preview.warnings.iter().any(|w| w.contains("geosite:win-spy")));
        assert!(preview.warnings.iter().any(|w| w.contains("geoip:us")));

        // Custom geosite.dat that DOES define `RU` must preserve `geosite:ru` verbatim!
        let custom_ru_assets = XrayGeoAssets::from_code_sets(
            Some(["PRIVATE", "RU"].into_iter().map(String::from).collect()),
            Some(["PRIVATE", "RU", "CATEGORY-RU", "CATEGORY-ADS-ALL"].into_iter().map(String::from).collect()),
        );
        let custom_preview =
            xray::generate_with_opts(&node, &settings, Some(&profile), &custom_ru_assets, &CoreGenOptions::default())
                .unwrap();
        let custom_v: serde_json::Value = serde_json::from_str(&custom_preview.primary_config).unwrap();
        let custom_doms: Vec<&str> = custom_v["routing"]["rules"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| {
                r["outboundTag"] == "direct"
                    && r["domain"]
                        .as_array()
                        .map(|a| a.iter().any(|x| x.as_str() == Some("domain:ru")))
                        .unwrap_or(false)
            })
            .unwrap()["domain"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|x| x.as_str())
            .collect();
        assert!(custom_doms.contains(&"geosite:ru"));
        assert!(!custom_preview.warnings.iter().any(|w| w.contains("Replaced `geosite:ru`")));

        // Verify real bundled geosite.dat + geoip.dat produce the exact same safe config
        if binaries_dir().join("geosite.dat").is_file() {
            let bundled = generate_config(&node, &settings, Some(&profile), "sec", Some(&binaries_dir())).unwrap();
            assert!(!bundled.primary_config.contains("\"geosite:ru\""));
            assert!(!bundled.primary_config.contains("\"geosite:win-spy\""));
            assert!(!bundled.primary_config.contains("\"geoip:us\""));
            assert!(bundled.primary_config.contains("\"geosite:category-ru\""));
        }
    }

    #[test]
    fn find_xray_asset_dir_skips_corrupt_cores_dir_and_falls_back() {
        let fake_data = std::env::temp_dir().join(format!("prism-data-{}", uuid::Uuid::new_v4()));
        let cores = fake_data.join("cores");
        std::fs::create_dir_all(&cores).unwrap();
        std::fs::write(cores.join("geosite.dat"), b"not protobuf").unwrap();
        std::fs::write(cores.join("geoip.dat"), b"").unwrap();

        let fallback_bin = binaries_dir().join("xray-x86_64-unknown-linux-gnu");
        let found = find_xray_asset_dir(&fake_data, Some(&fallback_bin));
        if binaries_dir().join("geosite.dat").is_file() {
            assert_eq!(found.as_deref(), Some(binaries_dir().as_path()));
        } else {
            assert_ne!(found.as_deref(), Some(cores.as_path()));
        }
        let _ = std::fs::remove_dir_all(&fake_data);
    }

    #[test]
    fn xray_corrupt_dat_and_raw_json_dns_sanitization() {
        let tmp = std::env::temp_dir().join(format!("prism-corrupt-geo-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&tmp).unwrap();
        std::fs::write(tmp.join("geosite.dat"), b"<html>502 Bad Gateway</html>").unwrap();
        std::fs::write(tmp.join("geoip.dat"), b"").unwrap();

        let assets = XrayGeoAssets::from_asset_dir(Some(&tmp));
        assert!(!assets.has_geosite());
        assert!(!assets.has_geoip());
        assert!(assets.geosite_error.is_some());
        assert!(assets.geoip_error.is_some());

        let raw_cfg = serde_json::json!({
            "dns": {
                "tag": "dns_q",
                "hosts": { "geosite:ru": "127.0.0.1", "ok.example": "1.2.3.4" },
                "servers": [
                    {
                        "address": "77.88.8.8",
                        "domains": ["geosite:only-missing"],
                        "expectIPs": ["geoip:us"],
                        "unexpectedIPs": ["geoip:cn"]
                    },
                    "https://1.1.1.1/dns-query"
                ]
            },
            "outbounds": [
                {
                    "tag": "proxy",
                    "protocol": "vless",
                    "settings": {
                        "address": "203.0.113.10",
                        "port": 443,
                        "id": "11111111-1111-1111-1111-111111111111",
                        "encryption": "none"
                    },
                    "streamSettings": { "network": "tcp", "security": "tls", "tlsSettings": { "serverName": "vpn.example.com" } }
                },
                { "tag": "direct", "protocol": "freedom" }
            ],
            "routing": {
                "rules": [
                    { "type": "field", "inboundTag": ["dns_q"], "domain": ["geosite:only-missing"], "outboundTag": "direct" }
                ]
            }
        });
        let mut node = parser::parse_uri(
            "vless://11111111-1111-1111-1111-111111111111@203.0.113.10:443?security=tls&sni=vpn.example.com#Raw",
            None,
        )
        .unwrap();
        node.raw_json = Some(raw_cfg.to_string());
        let mut settings = AppSettings::default();
        settings.core_backend = CoreBackend::Xray;
        settings.transport_mode = TransportMode::ProxyOnly;
        let profile = RoutingProfile::default_profile();

        let preview = xray::generate_with_opts(&node, &settings, Some(&profile), &assets, &CoreGenOptions::default()).unwrap();
        let v: serde_json::Value = serde_json::from_str(&preview.primary_config).unwrap();

        // Scoped DNS server whose domains all vanished must be dropped (not turned into an unscoped global DNS server!).
        let servers = v["dns"]["servers"].as_array().unwrap();
        assert_eq!(servers.len(), 1);
        assert_eq!(servers[0], "https://1.1.1.1/dns-query");
        assert!(!v["dns"]["hosts"].as_object().unwrap().contains_key("geosite:ru"));
        assert!(v["dns"]["hosts"].as_object().unwrap().contains_key("ok.example"));

        // DNS routing rule whose domain list became empty must be dropped (not turned into catch-all direct!).
        let rules = v["routing"]["rules"].as_array().unwrap();
        assert!(
            !rules.iter().any(|r| {
                r["inboundTag"] == serde_json::json!(["dns_q"]) && r["outboundTag"] == "direct"
            }),
            "domain-scoped DNS rule with no remaining domains must not become catch-all direct"
        );
        // geoip:private must expand to literal CIDRs when geoip.dat is corrupt.
        assert!(rules.iter().any(|r| {
            r["outboundTag"] == "direct"
                && r["ip"]
                    .as_array()
                    .map(|a| a.iter().any(|x| x.as_str() == Some("192.168.0.0/16")))
                    .unwrap_or(false)
        }));
        assert!(preview.warnings.iter().any(|w| w.contains("corrupted")));

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn singbox_maps_geosite_ru_to_category_ru() {
        let node = parser::parse_uri(
            "trojan://pw@vpn.example.com:443?security=tls&sni=vpn.example.com#T",
            None,
        )
        .unwrap();
        let mut settings = AppSettings::default();
        settings.core_backend = CoreBackend::SingBox;
        settings.transport_mode = TransportMode::ProxyOnly;
        let profile = routing::parse_happ_routing_json(
            r#"{"Name":"RU","GlobalProxy":"true","DirectSites":["geosite:ru","geosite:category-ru"]}"#,
        )
        .unwrap();
        let preview = generate_config(&node, &settings, Some(&profile), "sec", None).unwrap();
        let v: serde_json::Value = serde_json::from_str(&preview.primary_config).unwrap();
        let rule_sets = v["route"]["rule_set"].as_array().unwrap();
        assert_eq!(rule_sets.len(), 1);
        assert_eq!(rule_sets[0]["tag"], "geosite-category-ru");
        assert!(rule_sets[0]["url"]
            .as_str()
            .unwrap()
            .ends_with("/geosite-category-ru.srs"));
        assert!(preview.warnings.iter().any(|w| w.contains("geosite:ru") && w.contains("geosite:category-ru")));
    }
}
