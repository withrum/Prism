use super::*;

pub fn parse(line: &str) -> Result<ServerNode, String> {
    let u = split_uri(line)?;
    let uuid = u.userinfo.clone().ok_or("missing UUID")?;
    if uuid.is_empty() {
        return Err("missing UUID".into());
    }
    let port = u.port.ok_or("missing/invalid port")?;
    let tls = parse_tls(&u, "none");
    let transport = parse_transport(&u);
    let cfg = VlessConfig {
        uuid,
        flow: u.first(&["flow"]),
        encryption: u.first(&["encryption"]).unwrap_or_else(|| "none".into()),
        tls,
        transport,
    };
    if cfg.tls.security == "reality" && cfg.tls.reality_public_key.is_none() {
        return Err("Reality requires `pbk` (public key)".into());
    }
    Ok(ServerNode {
        id: String::new(),
        subscription_id: None,
        name: display_name(&u.fragment, &u.host, port),
        protocol: ProtocolKind::Vless,
        address: u.host,
        port,
        raw_uri: line.trim().to_string(),
        raw_json: None,
        config: ProtocolConfig::Vless(cfg),
        ping_ms: None,
        ping_error: None,
        ping_method: None,
        last_pinged_at: None,
        added_at: 0,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(c: &ServerNode) -> &VlessConfig {
        match &c.config {
            ProtocolConfig::Vless(v) => v,
            _ => panic!(),
        }
    }

    #[test]
    fn reality_tcp() {
        let n = parse("vless://aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee@1.2.3.4:443?encryption=none&flow=xtls-rprx-vision&security=reality&sni=www.microsoft.com&fp=chrome&pbk=PUBKEY&sid=ab12&spx=%2F&type=tcp#My+Server%20%F0%9F%87%A9%F0%9F%87%AA").unwrap();
        assert_eq!(n.name, "My+Server 🇩🇪");
        let c = v(&n);
        assert_eq!(c.tls.security, "reality");
        assert_eq!(c.tls.reality_public_key.as_deref(), Some("PUBKEY"));
        assert_eq!(c.tls.reality_short_id.as_deref(), Some("ab12"));
        assert_eq!(c.tls.reality_spider_x.as_deref(), Some("/"));
        assert_eq!(c.flow.as_deref(), Some("xtls-rprx-vision"));
        assert_eq!(c.transport.network, "tcp");
        assert_eq!(n.protocol_tag(), "VLESS / REALITY");
    }

    #[test]
    fn reality_xhttp() {
        let n = parse("vless://u@host.example:443?security=reality&pbk=K&sid=1&sni=a.com&fp=chrome&type=xhttp&path=%2Fx&host=a.com&mode=packet-up&extra=%7B%22xPaddingBytes%22%3A%22100-1000%22%7D#x").unwrap();
        let c = v(&n);
        assert_eq!(c.transport.network, "xhttp");
        assert_eq!(c.transport.path.as_deref(), Some("/x"));
        assert_eq!(c.transport.mode.as_deref(), Some("packet-up"));
        assert!(c.transport.extra.as_deref().unwrap().contains("xPaddingBytes"));
        assert_eq!(n.protocol_tag(), "VLESS / XHTTP / REALITY");
    }

    #[test]
    fn reality_grpc_ws_ipv6() {
        let g = parse("vless://u@h.com:443?security=reality&pbk=K&type=grpc&serviceName=svc&authority=a.com&mode=multi#g").unwrap();
        assert_eq!(v(&g).transport.service_name.as_deref(), Some("svc"));
        assert_eq!(v(&g).transport.authority.as_deref(), Some("a.com"));
        let w = parse("vless://u@[2001:db8::2]:8443?security=tls&sni=s.com&type=ws&path=%2Fws%3Fed%3D2048&host=s.com&ed=2048#w").unwrap();
        assert_eq!(w.address, "2001:db8::2");
        assert_eq!(v(&w).transport.network, "ws");
        assert_eq!(v(&w).transport.path.as_deref(), Some("/ws?ed=2048"));
        assert_eq!(v(&w).transport.early_data, Some(2048));
    }

    #[test]
    fn reality_without_pbk_fails() {
        assert!(parse("vless://u@h:443?security=reality#x").is_err());
    }
}
