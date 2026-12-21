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
    if uses_xhttp(server) {
        CoreBackend::Xray
    } else {
        CoreBackend::SingBox
    }
}

pub fn generate(
    server: &ServerNode,
    settings: &AppSettings,
    routing: Option<&RoutingProfile>,
    api_secret: &str,
) -> Result<GeneratedConfigPreview, String> {
    let mut local_settings = settings.clone();
    local_settings.transport_mode = TransportMode::ProxyOnly;
    let proxy_backend = paired_proxy_backend(server);
    let proxy_preview = match proxy_backend {
        CoreBackend::Xray => xray::generate(server, &local_settings, routing)?,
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
            mode: settings.transport_mode,
            primary_name: proxy_preview.primary_name,
            primary_config: proxy_preview.primary_config,
            secondary_name: None,
            secondary_config: None,
            cli_args: proxy_preview.cli_args,
            warnings,
        });
    }

    let socks_port = if settings.tunnel.socks.port >= 1024 {
        settings.tunnel.socks.port
    } else {
        settings.mixed_port
    };
    let bypass_host = resolve_host_ip(&server.address, server.port);
    let mut cli_args = vec![
        "--setup".into(),
        "--proxy".into(),
        format!("socks5://127.0.0.1:{}", socks_port),
        "--tun".into(),
        TUN_INTERFACE_NAME.into(),
        "--dns".into(),
        "virtual".into(),
        "--bypass".into(),
        bypass_host,
        "--bypass".into(),
        "127.0.0.0/8".into(),
        "--bypass".into(),
        "10.0.0.0/8".into(),
        "--bypass".into(),
        "172.16.0.0/12".into(),
        "--bypass".into(),
        "192.168.0.0/16".into(),
    ];
    for ex in &settings.advanced.excluded_routes {
        let t = ex.trim();
        if !t.is_empty() {
            cli_args.push("--bypass".into());
            cli_args.push(t.to_string());
        }
    }

    Ok(GeneratedConfigPreview {
        backend: CoreBackend::Tun2Proxy,
        mode: settings.transport_mode,
        primary_name: "tun2proxy CLI".into(),
        primary_config: format!("tun2proxy-bin {}", cli_args.join(" ")),
        secondary_name: Some(proxy_preview.primary_name),
        secondary_config: Some(proxy_preview.primary_config),
        cli_args,
        warnings,
    })
}
