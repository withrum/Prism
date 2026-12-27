//! `tun2proxy` CLI generator paired with a local `sing-box` or `xray` proxy core.

use super::*;
use crate::models::*;

fn uses_xhttp(server: &ServerNode) -> bool {
    requires_xray_transport(server)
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
    let socks_port = settings.effective_socks_port();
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
    generate_with_bypasses_and_opts(
        server,
        settings,
        routing,
        api_secret,
        has_geoip,
        has_geosite,
        extra_bypass_ips,
        &CoreGenOptions::default(),
    )
}

pub fn generate_with_bypasses_and_opts(
    server: &ServerNode,
    settings: &AppSettings,
    routing: Option<&RoutingProfile>,
    api_secret: &str,
    has_geoip: bool,
    has_geosite: bool,
    extra_bypass_ips: &[String],
    opts: &CoreGenOptions,
) -> Result<GeneratedConfigPreview, String> {
    let mut local_settings = settings.clone();
    local_settings.transport_mode = TransportMode::ProxyOnly;
    let mut paired_opts = opts.clone();
    paired_opts.for_tun2proxy_paired = true;
    let proxy_backend = paired_proxy_backend(server);
    let proxy_preview = match proxy_backend {
        CoreBackend::Xray => {
            xray::generate_with_opts(server, &local_settings, routing, has_geoip, has_geosite, &paired_opts)?
        }
        _ => singbox::generate_with_opts(server, &local_settings, routing, api_secret, &paired_opts)?,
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

    let bypass_host = if opts.kill_switch_active && !is_ip(&server.address) {
        extra_bypass_ips
            .iter()
            .find(|ip| is_valid_ip_or_cidr(ip) && !is_private_or_loopback_ip(ip))
            .cloned()
            .or_else(|| {
                opts.cached_server_ips
                    .iter()
                    .find(|ip| is_valid_ip_or_cidr(ip) && !is_private_or_loopback_ip(ip))
                    .cloned()
            })
            .unwrap_or_else(|| server.address.clone())
    } else {
        resolve_host_ip(&server.address, server.port)
    };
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
    ];
    let mut seen_bypasses: std::collections::HashSet<String> = std::collections::HashSet::new();
    if is_valid_ip_or_cidr(&bypass_host) || crate::parser::is_valid_host(&bypass_host) {
        if seen_bypasses.insert(bypass_host.clone()) {
            cli_args.push("--bypass".into());
            cli_args.push(bypass_host);
        }
    } else {
        warnings.push(format!(
            "Skipped invalid server bypass host `{}` for tun2proxy.",
            bypass_host
        ));
    }
    let ks_blocks_lan = opts.kill_switch_active && !settings.tunnel.kill_switch.allow_lan;
    cli_args.push("--bypass".into());
    cli_args.push("127.0.0.0/8".into());
    seen_bypasses.insert("127.0.0.0/8".into());
    if settings.advanced.bypass_local_addresses && !ks_blocks_lan {
        for static_bypass in ["10.0.0.0/8", "172.16.0.0/12", "192.168.0.0/16"] {
            cli_args.push("--bypass".into());
            cli_args.push(static_bypass.into());
            seen_bypasses.insert(static_bypass.into());
        }
    }
    if opts.kill_switch_active {
        let mut ks_bootstrap_ips: Vec<String> = opts
            .bootstrap_dns_ips
            .iter()
            .map(|ip| ip.to_string())
            .collect();
        if let Some(spec) = parse_server_resolver(&settings.advanced) {
            if let Some(ip) = spec.ip {
                ks_bootstrap_ips.push(ip.to_string());
            }
        }
        ks_bootstrap_ips.push("1.1.1.1".into());
        for ip in ks_bootstrap_ips {
            if seen_bypasses.len() > 96 {
                break;
            }
            if is_valid_ip_or_cidr(&ip)
                && !is_private_or_loopback_ip(&ip)
                && seen_bypasses.insert(ip.clone())
            {
                cli_args.push("--bypass".into());
                cli_args.push(ip);
            }
        }
    }
    for raw in extra_bypass_ips {
        if seen_bypasses.len() > 96 {
            break;
        }
        let ip = raw.trim();
        if ip.is_empty() || !is_valid_ip_or_cidr(ip) || is_private_or_loopback_ip(ip) {
            continue;
        }
        if seen_bypasses.insert(ip.to_string()) {
            cli_args.push("--bypass".into());
            cli_args.push(ip.to_string());
        }
    }
    // Always enable IPv6 inside tun2proxy so host IPv6 routes are captured instead of leaking.
    cli_args.push("--ipv6-enabled".into());
    for ex in &settings.advanced.excluded_routes {
        let t = ex.trim();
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
        cli_args.push("--bypass".into());
        cli_args.push(t.to_string());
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
