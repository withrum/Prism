use super::*;

fn num(u: &RawUri, keys: &[&str]) -> Option<u32> {
    u.first(keys).and_then(|v| v.trim().parse().ok())
}

fn parse_reserved(s: &str) -> Option<Vec<u8>> {
    let parts: Vec<&str> = s.split(',').map(|p| p.trim()).filter(|p| !p.is_empty()).collect();
    if parts.len() == 3 && parts.iter().all(|p| p.parse::<u8>().is_ok()) {
        return Some(parts.iter().map(|p| p.parse::<u8>().unwrap()).collect());
    }
    decode_base64_flexible(s).filter(|b| b.len() == 3)
}

fn awg_from_pairs(get: impl Fn(&str) -> Option<String>) -> Option<AmneziaWgParams> {
    let n = |k: &str| get(k).and_then(|v| v.trim().parse::<u32>().ok());
    let s = |k: &str| get(k).map(|v| v.trim().to_string()).filter(|v| !v.is_empty());
    let mut p = AmneziaWgParams {
        jc: n("jc"),
        jmin: n("jmin"),
        jmax: n("jmax"),
        s1: n("s1"),
        s2: n("s2"),
        s3: n("s3"),
        s4: n("s4"),
        h1: s("h1"),
        h2: s("h2"),
        h3: s("h3"),
        h4: s("h4"),
        extra: Default::default(),
    };
    for k in ["i1", "i2", "i3", "i4", "i5"] {
        if let Some(v) = s(k) {
            p.extra.insert(k.to_string(), v);
        }
    }
    if p.is_empty() {
        None
    } else {
        Some(p)
    }
}

/// `wg://` / `wireguard://` / `amneziawg://` / `awg://`
pub fn parse_link(line: &str) -> Result<ServerNode, String> {
    let u = split_uri(line)?;
    let port = u.port.ok_or("missing/invalid port")?;
    let private_key = u
        .userinfo
        .clone()
        .filter(|s| !s.is_empty())
        .or_else(|| u.first(&["privatekey", "private_key", "secretkey", "secret"]))
        .ok_or("missing private key")?;
    let public_key = u
        .first(&["publickey", "public_key", "peer_public_key", "peerpublickey", "pbk"])
        .ok_or("missing peer public key (`publickey`)")?;
    let addresses = u
        .first(&["address", "ip", "local_address", "localaddress"])
        .map(|s| split_csv(&s))
        .unwrap_or_default();
    let awg = awg_from_pairs(|k| u.first(&[k]));
    let is_awg_scheme = matches!(u.scheme.as_str(), "amneziawg" | "awg");
    let protocol = if awg.is_some() || is_awg_scheme { ProtocolKind::AmneziaWG } else { ProtocolKind::WireGuard };
    let cfg = WireGuardConfig {
        private_key,
        public_key,
        preshared_key: u.first(&["presharedkey", "preshared_key", "psk"]),
        addresses,
        mtu: num(&u, &["mtu"]),
        reserved: u.first(&["reserved"]).and_then(|r| parse_reserved(&r)),
        dns: u.first(&["dns"]).map(|s| split_csv(&s)).unwrap_or_default(),
        allowed_ips: u
            .first(&["allowedips", "allowed_ips", "allowedip"])
            .map(|s| split_csv(&s))
            .unwrap_or_else(|| vec!["0.0.0.0/0".into(), "::/0".into()]),
        keepalive: num(&u, &["keepalive", "persistentkeepalive", "persistent_keepalive"]),
        awg,
    };
    Ok(ServerNode {
        id: String::new(),
        subscription_id: None,
        name: display_name(&u.fragment, &u.host, port),
        protocol,
        address: u.host,
        port,
        raw_uri: line.trim().to_string(),
        raw_json: None,
        config: ProtocolConfig::WireGuard(cfg),
        ping_ms: None,
        ping_error: None,
        ping_method: None,
        last_pinged_at: None,
        added_at: 0,
    })
}

/// wg-quick style INI text (WireGuard or AmneziaWG).
pub fn parse_ini(text: &str) -> Result<ServerNode, String> {
    use std::collections::HashMap;
    let mut section = String::new();
    let mut iface: HashMap<String, String> = HashMap::new();
    let mut peer: HashMap<String, String> = HashMap::new();
    let mut name = String::new();
    for raw in text.lines() {
        let l = raw.trim();
        if l.is_empty() {
            continue;
        }
        if let Some(c) = l.strip_prefix('#').or_else(|| l.strip_prefix(';')) {
            if name.is_empty() {
                let c = c.trim();
                if let Some(n) = c.strip_prefix("name:").or_else(|| c.strip_prefix("Name:")) {
                    name = n.trim().to_string();
                }
            }
            continue;
        }
        if l.starts_with('[') && l.ends_with(']') {
            section = l[1..l.len() - 1].trim().to_lowercase();
            if section == "peer" && !peer.is_empty() {
                break; // only first peer
            }
            continue;
        }
        if let Some((k, v)) = l.split_once('=') {
            let k = k.trim().to_lowercase();
            let v = v.trim().to_string();
            match section.as_str() {
                "interface" => {
                    iface.insert(k, v);
                }
                "peer" => {
                    peer.insert(k, v);
                }
                _ => {}
            }
        }
    }
    let private_key = iface.get("privatekey").cloned().ok_or("[Interface] PrivateKey missing")?;
    let public_key = peer.get("publickey").cloned().ok_or("[Peer] PublicKey missing")?;
    let endpoint = peer.get("endpoint").cloned().ok_or("[Peer] Endpoint missing")?;
    let (host, port) = if let Some(rest) = endpoint.strip_prefix('[') {
        let end = rest.find(']').ok_or("bad IPv6 endpoint")?;
        let p = rest[end + 1..].trim_start_matches(':');
        (rest[..end].to_string(), p.parse::<u16>().map_err(|_| "bad endpoint port")?)
    } else {
        let (h, p) = endpoint.rsplit_once(':').ok_or("Endpoint must be host:port")?;
        (h.to_string(), p.parse::<u16>().map_err(|_| "bad endpoint port")?)
    };
    if !is_valid_host(&host) {
        return Err("invalid endpoint host".into());
    }
    let awg = awg_from_pairs(|k| iface.get(k).cloned());
    let protocol = if awg.is_some() { ProtocolKind::AmneziaWG } else { ProtocolKind::WireGuard };
    let list = |m: &HashMap<String, String>, k: &str| m.get(k).map(|s| split_csv(s)).unwrap_or_default();
    let cfg = WireGuardConfig {
        private_key,
        public_key,
        preshared_key: peer.get("presharedkey").cloned(),
        addresses: list(&iface, "address"),
        mtu: iface.get("mtu").and_then(|v| v.parse().ok()),
        reserved: iface.get("reserved").or_else(|| peer.get("reserved")).and_then(|r| parse_reserved(r)),
        dns: list(&iface, "dns"),
        allowed_ips: {
            let l = list(&peer, "allowedips");
            if l.is_empty() {
                vec!["0.0.0.0/0".into(), "::/0".into()]
            } else {
                l
            }
        },
        keepalive: peer.get("persistentkeepalive").and_then(|v| v.parse().ok()),
        awg,
    };
    Ok(ServerNode {
        id: String::new(),
        subscription_id: None,
        name: display_name(&name, &host, port),
        protocol,
        address: host,
        port,
        raw_uri: text.trim().to_string(),
        raw_json: None,
        config: ProtocolConfig::WireGuard(cfg),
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

    fn w(n: &ServerNode) -> &WireGuardConfig {
        match &n.config {
            ProtocolConfig::WireGuard(w) => w,
            _ => panic!(),
        }
    }

    #[test]
    fn wg_link() {
        let n = parse_link("wg://cHJpdmF0ZUtleVByaXZhdGVLZXlQcml2YXRlS2V5MTI%3D@198.51.100.7:51820?publickey=cHVibGljS2V5&address=10.8.0.2%2F32&mtu=1280&reserved=1,2,3&dns=1.1.1.1&keepalive=25#WG1").unwrap();
        assert_eq!(n.protocol, ProtocolKind::WireGuard);
        let c = w(&n);
        assert!(c.private_key.ends_with('='));
        assert_eq!(c.addresses, vec!["10.8.0.2/32"]);
        assert_eq!(c.reserved, Some(vec![1, 2, 3]));
        assert_eq!(c.keepalive, Some(25));
        assert_eq!(c.allowed_ips.len(), 2);
    }

    #[test]
    fn awg_link() {
        let n = parse_link("awg://PRIV@h.example:4000?publickey=PUB&address=10.0.0.2/32&jc=4&jmin=40&jmax=70&s1=15&s2=60&h1=1&h2=2&h3=3&h4=4#A").unwrap();
        assert_eq!(n.protocol, ProtocolKind::AmneziaWG);
        let a = w(&n).awg.clone().unwrap();
        assert_eq!((a.jc, a.jmin, a.jmax, a.s1, a.s2), (Some(4), Some(40), Some(70), Some(15), Some(60)));
        assert_eq!(a.h4.as_deref(), Some("4"));
        assert_eq!(n.protocol_tag(), "AMNEZIAWG");
    }

    #[test]
    fn ini_awg() {
        let ini = "# Name: Home\n[Interface]\nPrivateKey = PRIV\nAddress = 10.0.0.2/32, fd00::2/128\nDNS = 1.1.1.1\nMTU = 1280\nJc = 5\nJmin = 10\nJmax = 50\nS1 = 20\nS2 = 30\nH1 = 11\nH2 = 22\nH3 = 33\nH4 = 44\n\n[Peer]\nPublicKey = PUB\nPresharedKey = PSK\nEndpoint = [2001:db8::1]:51820\nAllowedIPs = 0.0.0.0/0, ::/0\nPersistentKeepalive = 25\n";
        let n = parse_ini(ini).unwrap();
        assert_eq!(n.name, "Home");
        assert_eq!(n.address, "2001:db8::1");
        assert_eq!(n.port, 51820);
        assert_eq!(n.protocol, ProtocolKind::AmneziaWG);
        assert_eq!(w(&n).addresses.len(), 2);
        assert_eq!(w(&n).awg.as_ref().unwrap().h3.as_deref(), Some("33"));
        assert_eq!(w(&n).preshared_key.as_deref(), Some("PSK"));
    }

    #[test]
    fn ini_plain_wg_through_payload() {
        let ini = "[Interface]\nPrivateKey = P\nAddress = 10.0.0.2/32\n[Peer]\nPublicKey = K\nEndpoint = vpn.example.com:51820\n";
        let p = crate::parser::parse_text_payload(ini, None);
        assert_eq!(p.servers.len(), 1);
        assert_eq!(p.servers[0].protocol, ProtocolKind::WireGuard);
    }
}
