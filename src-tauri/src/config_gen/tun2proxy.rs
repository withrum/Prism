//! `tun2proxy` CLI generator paired with a local `sing-box` or `xray` proxy core.

use super::*;
use crate::models::*;

fn uses_xhttp(server: &ServerNode) -> bool {
    match &server.config {
        ProtocolConfig::Vless(v) => v.transport.network == "xhttp",
        ProtocolConfig::Trojan(t) => t.transport.network == "xhttp",
        _ => false,
    }
}

pub fn paired_proxy_backend(server: &ServerNode) -> CoreBackend {
    if uses_xhttp(server)
        || (server.raw_json.is_some() && server.protocol != ProtocolKind::Hysteria2)
    {
        CoreBackend::Xray
    } else {
        CoreBackend::SingBox
    }
}

fn pct_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}

pub fn build_proxy_url(settings: &AppSettings) -> String {
    let socks_port = if settings.tunnel.socks.port >= 1024 {
        settings.tunnel.socks.port
    } else {
        settings.mixed_port
    };
    if settings.tunnel.socks.auth_mode != InboundAuthMode::None
        && !settings.tunnel.socks.username.is_empty()
        && !settings.tunnel.socks.password.is_empty()
    {
        format!(
            "socks5://{}:{}@127.0.0.1:{}",
            pct_encode(&settings.tunnel.socks.username),
            pct_encode(&settings.tunnel.socks.password),
            socks_port
        )
    } else {
        format!("socks5://127.0.0.1:{}", socks_port)
    }
}

pub fn generate(
    server: &ServerNode,
    settings: &AppSettings,
    routing: Option<&RoutingProfile>,
    api_secret: &str,
    has_geoip: bool,
    has_geosite: bool,
) -> Result<GeneratedConfigPreview, String> {
    generate_with_bypasses(server, settings, routing, api_secret, has_geoip, has_geosite, &[])
}

pub fn generate_with_bypasses(
    server: &ServerNode,
    settings: &AppSettings,
    routing: Option<&RoutingProfile>,
    api_secret: &str,
    has_geoip: bool,
    has_geosite: bool,
    extra_bypass_ips: &[String],
) -> Result<GeneratedConfigPreview, String> {
    let mut local_settings = settings.clone();
    local_settings.transport_mode = TransportMode::ProxyOnly;
    let proxy_backend = paired_proxy_backend(server);
    let proxy_preview = match proxy_backend {
        CoreBackend::Xray => xray::generate(server, &local_settings, routing, has_geoip, has_geosite)?,
        _ => singbox::generate(server, &local_settings, routing, api_secret)?,
    };

    let mut warnings = proxy_preview.warnings;
    if settings.per_app.mode != PerAppMode::SystemDefault && !settings.per_app.selected_apps.is_empty() {
        warnings.push(
            "tun2proxy captures system-wide TUN traffic and cannot enforce per-app process rules. Use `sing-box` TUN mode for split tunneling."
                .into(),
        );
    }

    if !settings.transport_mode.has_tun() {
        warnings.push(
            "tun2proxy is inactive in Proxy Only mode; only the paired local proxy core is started."
                .into(),
        );
        return Ok(GeneratedConfigPreview {
            backend: CoreBackend::Tun2Proxy,
            effective_backend: CoreBackend::Tun2Proxy,
            auto_fallback_reason: None,
            mode: settings.transport_mode,
            primary_name: proxy_preview.primary_name,
            primary_config: proxy_preview.primary_config,
            secondary_name: None,
            secondary_config: None,
            cli_args: proxy_preview.cli_args,
            warnings,
        });
    }

    let proxy_url = build_proxy_url(settings);

    let verbosity = match settings.log_level.as_str() {
        "none" => "off",
        lv @ ("error" | "warn" | "info" | "debug") => lv,
        _ => "info",
    };

    let bypass_host = resolve_host_ip(&server.address, server.port);
    let mut cli_args = vec![
        "--setup".into(),
        "--proxy".into(),
        proxy_url,
        "--tun".into(),
        TUN_INTERFACE_NAME.into(),
        "--dns".into(),
        "virtual".into(),
        "--verbosity".into(),
        verbosity.into(),
        "--exit-on-fatal-error".into(),
        "--bypass".into(),
        bypass_host.clone(),
        "--bypass".into(),
        "127.0.0.0/8".into(),
        "--bypass".into(),
        "10.0.0.0/8".into(),
        "--bypass".into(),
        "172.16.0.0/12".into(),
        "--bypass".into(),
        "192.168.0.0/16".into(),
    ];
    let mut seen_bypasses: std::collections::HashSet<String> = std::collections::HashSet::new();
    seen_bypasses.insert(bypass_host);
    for raw in extra_bypass_ips {
        if seen_bypasses.len() > 96 {
            break;
        }
        let ip = raw.trim();
        if ip.is_empty() || is_private_or_loopback_ip(ip) {
            continue;
        }
        if seen_bypasses.insert(ip.to_string()) {
            cli_args.push("--bypass".into());
            cli_args.push(ip.to_string());
        }
    }
    if settings.tunnel.preferred_ip_type != "ipv4" {
        cli_args.push("--ipv6-enabled".into());
    }
    for ex in &settings.advanced.excluded_routes {
        let t = ex.trim();
        if !t.is_empty() {
            cli_args.push("--bypass".into());
            cli_args.push(t.to_string());
        }
    }

    Ok(GeneratedConfigPreview {
        backend: CoreBackend::Tun2Proxy,
        effective_backend: CoreBackend::Tun2Proxy,
        auto_fallback_reason: None,
        mode: settings.transport_mode,
        primary_name: "tun2proxy CLI".into(),
        primary_config: format!("tun2proxy {}", cli_args.join(" ")),
        secondary_name: Some(proxy_preview.primary_name),
        secondary_config: Some(proxy_preview.primary_config),
        cli_args,
        warnings,
    })
}
