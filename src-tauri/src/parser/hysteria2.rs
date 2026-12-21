use super::*;

pub fn parse(line: &str) -> Result<ServerNode, String> {
    let u = split_uri(line)?;
    let auth = u.userinfo.clone().ok_or("missing auth")?;
    let port = u.port.unwrap_or(443);
    let cfg = Hysteria2Config {
        auth,
        sni: u.first(&["sni", "peer"]),
        insecure: u.flag(&["insecure", "allowInsecure", "skip-cert-verify"]),
        obfs: u.first(&["obfs"]),
        obfs_password: u.first(&["obfs-password", "obfs_password"]),
        pin_sha256: u.first(&["pinSHA256", "pin_sha256"]),
        ports: u
            .first(&["mport"])
            .or_else(|| u.port_spec.clone().filter(|p| p.contains(',') || p.contains('-'))),
        up_mbps: u.get("upmbps").and_then(|v| v.trim_end_matches(|c: char| !c.is_ascii_digit()).parse().ok()),
        down_mbps: u.get("downmbps").and_then(|v| v.trim_end_matches(|c: char| !c.is_ascii_digit()).parse().ok()),
        alpn: u.get("alpn").map(split_csv).unwrap_or_default(),
    };
    Ok(ServerNode {
        id: String::new(),
        subscription_id: None,
        name: display_name(&u.fragment, &u.host, port),
        protocol: ProtocolKind::Hysteria2,
        address: u.host,
        port,
        raw_uri: line.trim().to_string(),
        raw_json: None,
        config: ProtocolConfig::Hysteria2(cfg),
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
    fn full() {
        let n = parse("hysteria2://p%40ss@hy.example.com:8443/?sni=hy.example.com&insecure=1&obfs=salamander&obfs-password=sec&pinSHA256=AA:BB&mport=20000-30000&upmbps=50&downmbps=200#HY").unwrap();
        assert_eq!(n.port, 8443);
        match n.config {
            ProtocolConfig::Hysteria2(c) => {
                assert_eq!(c.auth, "p@ss");
                assert!(c.insecure);
                assert_eq!(c.obfs.as_deref(), Some("salamander"));
                assert_eq!(c.obfs_password.as_deref(), Some("sec"));
                assert_eq!(c.ports.as_deref(), Some("20000-30000"));
                assert_eq!(c.up_mbps, Some(50));
                assert_eq!(c.down_mbps, Some(200));
            }
            _ => panic!(),
        }
    }

    #[test]
    fn hy2_alias_and_port_hopping_in_authority() {
        let n = parse("hy2://user:pw@1.1.1.1:443,5000-6000?sni=x.com#a").unwrap();
        assert_eq!(n.port, 443);
        match n.config {
            ProtocolConfig::Hysteria2(c) => {
                assert_eq!(c.auth, "user:pw");
                assert_eq!(c.ports.as_deref(), Some("443,5000-6000"));
            }
            _ => panic!(),
        }
    }
}
