//! Happ-compatible routing profiles + installed application discovery.

use crate::models::*;
use crate::parser;

pub fn parse_happ_routing_json(json: &str) -> Result<RoutingProfile, String> {
    let v: serde_json::Value = serde_json::from_str(json).map_err(|e| format!("Invalid JSON: {}", e))?;
    if !v.is_object() {
        return Err("Routing profile must be a JSON object".into());
    }
    let mut p: RoutingProfile = serde_json::from_value(v).map_err(|e| format!("Invalid routing profile: {}", e))?;
    validate(&mut p)?;
    Ok(p)
}

pub fn validate_domain_regex(pattern: &str) -> Result<(), String> {
    if pattern.is_empty() {
        return Err("Domain regex must not be empty".into());
    }
    if pattern.len() > 512 {
        return Err("Domain regex exceeds maximum length (512 chars)".into());
    }
    if pattern.chars().any(|c| c.is_control()) {
        return Err("Domain regex must not contain control characters".into());
    }
    let mut escaped = false;
    let mut in_class = false;
    let mut class_just_opened = false;
    let mut class_has_char = false;
    let mut paren_depth: usize = 0;
    let mut in_brace = false;
    let mut atom_allowed_quantifier = false;

    for ch in pattern.chars() {
        if escaped {
            escaped = false;
            if in_class {
                class_just_opened = false;
                class_has_char = true;
            } else {
                atom_allowed_quantifier = true;
            }
            continue;
        }
        if ch == '\\' {
            escaped = true;
            continue;
        }
        if in_class {
            if class_just_opened && ch == '^' {
                class_just_opened = false;
                continue;
            }
            if ch == ']' {
                if !class_has_char {
                    return Err("Domain regex contains empty character class `[]`".into());
                }
                in_class = false;
                atom_allowed_quantifier = true;
            } else {
                class_just_opened = false;
                class_has_char = true;
            }
            continue;
        }
        match ch {
            '[' => {
                in_class = true;
                class_just_opened = true;
                class_has_char = false;
                atom_allowed_quantifier = false;
            }
            ']' => {
                return Err("Domain regex has unmatched `]`".into());
            }
            '(' => {
                paren_depth += 1;
                atom_allowed_quantifier = false;
            }
            ')' => {
                if paren_depth == 0 {
                    return Err("Domain regex has unmatched `)`".into());
                }
                paren_depth -= 1;
                atom_allowed_quantifier = true;
            }
            '{' => {
                if in_brace {
                    return Err("Domain regex has nested `{`".into());
                }
                if !atom_allowed_quantifier {
                    return Err("Domain regex has invalid leading quantifier `{`".into());
                }
                in_brace = true;
            }
            '}' => {
                if !in_brace {
                    return Err("Domain regex has unmatched `}`".into());
                }
                in_brace = false;
                atom_allowed_quantifier = false;
            }
            '*' | '+' | '?' => {
                if !atom_allowed_quantifier {
                    return Err(format!(
                        "Domain regex has invalid leading quantifier `{}`",
                        ch
                    ));
                }
                atom_allowed_quantifier = false;
            }
            '|' => {
                atom_allowed_quantifier = false;
            }
            _ => {
                atom_allowed_quantifier = !in_brace;
            }
        }
    }
    if escaped {
        return Err("Domain regex ends with dangling escape `\\`".into());
    }
    if in_class {
        return Err("Domain regex has unclosed `[`".into());
    }
    if paren_depth != 0 {
        return Err("Domain regex has unclosed `(`".into());
    }
    if in_brace {
        return Err("Domain regex has unclosed `{`".into());
    }
    Ok(())
}

fn validate(p: &mut RoutingProfile) -> Result<(), String> {
    if p.name.trim().is_empty() {
        p.name = "Imported routing".into();
    }
    p.route_order = p.route_order.iter().map(|s| s.trim().to_lowercase()).collect();
    for r in &p.route_order {
        if !matches!(r.as_str(), "block" | "proxy" | "direct") {
            return Err(format!("RouteOrder entry `{}` must be block, proxy or direct", r));
        }
    }
    for needed in ["block", "proxy", "direct"] {
        if !p.route_order.iter().any(|r| r == needed) {
            p.route_order.push(needed.to_string());
        }
    }
    if !matches!(p.domain_strategy.as_str(), "AsIs" | "IPIfNonMatch" | "IPOnDemand" | "") {
        return Err(format!("DomainStrategy `{}` must be AsIs, IPIfNonMatch or IPOnDemand", p.domain_strategy));
    }
    if p.domain_strategy.is_empty() {
        p.domain_strategy = "IPIfNonMatch".into();
    }
    for (field, list) in [
        ("BlockSites", &p.block_sites),
        ("ProxySites", &p.proxy_sites),
        ("DirectSites", &p.direct_sites),
    ] {
        for raw in list {
            if let Some(pat) = raw.trim().strip_prefix("regexp:") {
                validate_domain_regex(pat.trim())
                    .map_err(|e| format!("Invalid regex in {}: {}", field, e))?;
            }
        }
    }
    Ok(())
}

/// Accepts `happ://routing/add/<b64>` (or `onadd`), raw Base64 JSON, or raw JSON.
pub fn parse_routing_value(raw: &str) -> Result<RoutingProfile, String> {
    let t = raw.trim();
    if t.starts_with('{') {
        return parse_happ_routing_json(t);
    }
    let payload = if t.to_lowercase().starts_with("happ://") {
        let after = &t["happ://".len()..];
        let after = after.strip_prefix("routing/").ok_or("unsupported happ:// link (expected routing)")?;
        let after = after
            .strip_prefix("onadd/")
            .or_else(|| after.strip_prefix("add/"))
            .unwrap_or(after);
        parser::percent_decode(after.trim_matches('/'))
    } else {
        t.to_string()
    };
    if payload.trim_start().starts_with('{') {
        return parse_happ_routing_json(&payload);
    }
    let decoded = parser::decode_base64_string(&payload).ok_or("Routing value is neither JSON nor Base64")?;
    parse_happ_routing_json(&decoded)
}

pub fn parse_happ_routing_link(link: &str) -> Result<RoutingProfile, String> {
    parse_routing_value(link)
}

pub fn validate_routing_json(json: &str) -> Result<RoutingProfile, String> {
    parse_happ_routing_json(json)
}

// ───────────────────────────── app discovery ─────────────────────────────

pub fn discover_installed_apps() -> Vec<InstalledApp> {
    let mut apps = discover_platform();
    apps.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    apps.dedup_by(|a, b| a.process == b.process);
    apps
}

#[cfg(target_os = "linux")]
fn discover_platform() -> Vec<InstalledApp> {
    let mut dirs: Vec<std::path::PathBuf> = vec![
        "/usr/share/applications".into(),
        "/usr/local/share/applications".into(),
        "/var/lib/flatpak/exports/share/applications".into(),
    ];
    if let Some(home) = std::env::var_os("HOME") {
        let home = std::path::PathBuf::from(home);
        dirs.push(home.join(".local/share/applications"));
        dirs.push(home.join(".local/share/flatpak/exports/share/applications"));
    }
    let mut out = Vec::new();
    for d in dirs {
        let Ok(rd) = std::fs::read_dir(&d) else { continue };
        for e in rd.flatten() {
            if e.path().extension().and_then(|x| x.to_str()) != Some("desktop") {
                continue;
            }
            if let Ok(text) = std::fs::read_to_string(e.path()) {
                if let Some(app) = parse_desktop_entry(&text) {
                    out.push(app);
                }
            }
        }
    }
    out
}

pub fn parse_desktop_entry(text: &str) -> Option<InstalledApp> {
    let mut in_entry = false;
    let (mut name, mut exec) = (None, None);
    let mut hidden = false;
    for l in text.lines() {
        let l = l.trim();
        if l.starts_with('[') {
            in_entry = l == "[Desktop Entry]";
            continue;
        }
        if !in_entry {
            continue;
        }
        if let Some(v) = l.strip_prefix("Name=") {
            name.get_or_insert(v.trim().to_string());
        } else if let Some(v) = l.strip_prefix("Exec=") {
            exec.get_or_insert(v.trim().to_string());
        } else if l == "NoDisplay=true" || l == "Hidden=true" {
            hidden = true;
        }
    }
    if hidden {
        return None;
    }
    let exec = exec?;
    let mut tokens = exec.split_whitespace().filter(|t| !t.starts_with('%'));
    let mut first = tokens.next()?.trim_matches('"').to_string();
    if first == "env" {
        // skip VAR=value tokens
        first = tokens.find(|t| !t.contains('='))?.trim_matches('"').to_string();
    }
    if first.ends_with("flatpak") {
        return None;
    }
    let process = first.rsplit('/').next()?.to_string();
    if process.is_empty() {
        return None;
    }
    Some(InstalledApp { name: name?, process })
}

#[cfg(target_os = "windows")]
fn discover_platform() -> Vec<InstalledApp> {
    let mut out = Vec::new();
    let roots = [
        std::env::var("ProgramFiles").unwrap_or_default(),
        std::env::var("ProgramFiles(x86)").unwrap_or_default(),
        std::env::var("LOCALAPPDATA").map(|l| format!("{}\\Programs", l)).unwrap_or_default(),
    ];
    for root in roots.iter().filter(|r| !r.is_empty()) {
        let Ok(rd) = std::fs::read_dir(root) else { continue };
        for dir in rd.flatten() {
            let Ok(files) = std::fs::read_dir(dir.path()) else { continue };
            for f in files.flatten() {
                let p = f.path();
                if p.extension().and_then(|e| e.to_str()).map(|e| e.eq_ignore_ascii_case("exe")).unwrap_or(false) {
                    let fname = p.file_name().unwrap().to_string_lossy().to_string();
                    let low = fname.to_lowercase();
                    if low.contains("unins") || low.contains("update") || low.contains("crash") {
                        continue;
                    }
                    out.push(InstalledApp { name: dir.file_name().to_string_lossy().to_string(), process: fname });
                }
            }
        }
    }
    out
}

#[cfg(not(any(target_os = "linux", target_os = "windows")))]
fn discover_platform() -> Vec<InstalledApp> {
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::Engine;

    const J: &str = r#"{"Name":"T","GlobalProxy":"false","RouteOrder":["direct","block","proxy"],"DirectSites":["domain:a.com"],"DirectIp":["geoip:private"],"BlockSites":["geosite:category-ads-all"],"DnsHosts":{"x.com":"1.1.1.1"}}"#;

    #[test]
    fn json_and_flexible_bool() {
        let p = parse_happ_routing_json(J).unwrap();
        assert!(!p.global_proxy);
        assert_eq!(p.route_order, vec!["direct", "block", "proxy"]);
        assert_eq!(p.dns_hosts.get("x.com").unwrap(), "1.1.1.1");
        let p2 = parse_happ_routing_json(r#"{"Name":"b","GlobalProxy":true}"#).unwrap();
        assert!(p2.global_proxy);
    }

    #[test]
    fn wpn_hyphen_route_order_and_flexible_fields() {
        let wpn = r#"{
            "Name": "WPN RU-Direct",
            "GlobalProxy": "true",
            "RouteOrder": "block-proxy-direct",
            "DomainStrategy": null,
            "DirectSites": "domain:ru, geosite:category-ru; ya.ru",
            "DirectIp": ["geoip:private", null, "192.168.0.0/16"],
            "BlockSites": null,
            "ProxySites": "",
            "DnsHosts": {"a.example": "1.2.3.4", "b.example": ["5.6.7.8"]}
        }"#;
        let p = parse_happ_routing_json(wpn).unwrap();
        assert_eq!(p.name, "WPN RU-Direct");
        assert!(p.global_proxy);
        assert_eq!(p.route_order, vec!["block", "proxy", "direct"]);
        assert_eq!(p.domain_strategy, "IPIfNonMatch");
        assert_eq!(p.direct_sites, vec!["domain:ru", "geosite:category-ru", "ya.ru"]);
        assert_eq!(p.direct_ip, vec!["geoip:private", "192.168.0.0/16"]);
        assert!(p.block_sites.is_empty());
        assert!(p.proxy_sites.is_empty());
        assert_eq!(p.dns_hosts.get("a.example").map(String::as_str), Some("1.2.3.4"));
        assert_eq!(p.dns_hosts.get("b.example").map(String::as_str), Some("5.6.7.8"));
    }

    #[test]
    fn link_and_base64() {
        let b = base64::engine::general_purpose::STANDARD.encode(J);
        assert_eq!(parse_routing_value(&format!("happ://routing/add/{}", b)).unwrap().name, "T");
        assert_eq!(parse_routing_value(&format!("happ://routing/onadd/{}", b)).unwrap().name, "T");
        assert_eq!(parse_routing_value(&b).unwrap().name, "T");
        assert_eq!(parse_routing_value(J).unwrap().name, "T");
        assert!(parse_routing_value("happ://other/x").is_err());
    }

    #[test]
    fn rejects_bad_order() {
        assert!(parse_happ_routing_json(r#"{"RouteOrder":["nope"]}"#).is_err());
        assert!(parse_happ_routing_json("[1]").is_err());
        assert!(parse_happ_routing_json("{bad").is_err());
    }

    #[test]
    fn desktop_entry() {
        let t = "[Desktop Entry]\nName=Firefox\nName[de]=Feuerfuchs\nExec=/usr/lib/firefox/firefox %u\nType=Application\n";
        let a = parse_desktop_entry(t).unwrap();
        assert_eq!((a.name.as_str(), a.process.as_str()), ("Firefox", "firefox"));
        assert!(parse_desktop_entry("[Desktop Entry]\nName=X\nExec=x\nNoDisplay=true\n").is_none());
        let e = parse_desktop_entry("[Desktop Entry]\nName=App\nExec=env FOO=1 myapp --x\n").unwrap();
        assert_eq!(e.process, "myapp");
    }

    #[test]
    fn validates_domain_regex_patterns() {
        assert!(validate_domain_regex(r"^([a-z0-9-]+\.)*example\.com$").is_ok());
        assert!(validate_domain_regex("").is_err());
        assert!(validate_domain_regex(&"a".repeat(513)).is_err());
        assert!(validate_domain_regex("foo\0bar").is_err());
        assert!(validate_domain_regex("(unclosed").is_err());
        assert!(validate_domain_regex("[abc").is_err());
        assert!(validate_domain_regex("[]").is_err());
        assert!(validate_domain_regex("foo\\").is_err());
        assert!(validate_domain_regex("*bad").is_err());
        assert!(validate_domain_regex("a{1,2").is_err());
        assert!(parse_happ_routing_json(r#"{"BlockSites":["regexp:(bad"]}"#).is_err());
        assert!(parse_happ_routing_json(r#"{"BlockSites":["regexp:^ads\\.example\\.com$"]}"#).is_ok());
    }
}
