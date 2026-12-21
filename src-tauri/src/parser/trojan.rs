use super::*;

pub fn parse(line: &str) -> Result<ServerNode, String> {
    let u = split_uri(line)?;
    let password = u.userinfo.clone().ok_or("missing password")?;
    let port = u.port.ok_or("missing/invalid port")?;
    let tls = parse_tls(&u, "tls");
    let transport = parse_transport(&u);
    if tls.security == "reality" && tls.reality_public_key.is_none() {
        return Err("Reality requires `pbk`".into());
    }
    Ok(ServerNode {
        id: String::new(),
        subscription_id: None,
        name: display_name(&u.fragment, &u.host, port),
        protocol: ProtocolKind::Trojan,
        address: u.host,
        port,
        raw_uri: line.trim().to_string(),
        raw_json: None,
        config: ProtocolConfig::Trojan(TrojanConfig { password, tls, transport }),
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

    #[test]
    fn tls_ws() {
        let n = parse("trojan://pa%24s@t.example.com:443?security=tls&sni=t.example.com&alpn=h2%2Chttp%2F1.1&fp=firefox&allowInsecure=1&type=ws&path=%2Ftr&host=t.example.com#T").unwrap();
        match n.config {
            ProtocolConfig::Trojan(c) => {
                assert_eq!(c.password, "pa$s");
                assert_eq!(c.tls.security, "tls");
                assert_eq!(c.tls.alpn, vec!["h2", "http/1.1"]);
                assert!(c.tls.insecure);
                assert_eq!(c.transport.network, "ws");
                assert_eq!(c.transport.path.as_deref(), Some("/tr"));
            }
            _ => panic!(),
        }
    }

    #[test]
    fn default_tls() {
        let n = parse("trojan://pw@h.com:443#x").unwrap();
        match n.config {
            ProtocolConfig::Trojan(c) => assert_eq!(c.tls.security, "tls"),
            _ => panic!(),
        }
    }
}
