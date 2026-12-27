//! Pure, platform-independent Kill Switch policy, nftables ruleset rendering,
//! locked-down Linux privileged helper script, PolicyKit XML, and resolv.conf parsing.

use crate::models::KillSwitchMode;
use std::net::IpAddr;

/// Firewall mark (`fwmark`) stamped onto outbound sockets of Prism-managed cores on Linux.
/// Fits inside positive `i32` (`<= 0x7FFF_FFFF`) for Xray protobuf compatibility and avoids
/// WireGuard (`0xca6c`) and sing-box `auto_redirect` (`0x2022`..=`0x2024`).
pub const PRISM_FWMARK: u32 = 0x5052_0001; // 1347551233

pub const NFT_TABLE_NAME: &str = "prism_killswitch";
pub const LINUX_HELPER_PATH: &str = "/usr/local/libexec/prism-killswitch-helper";
pub const LINUX_POLKIT_POLICY_PATH: &str =
    "/usr/share/polkit-1/actions/dev.prism.vpn.killswitch.policy";
pub const LINUX_POLKIT_KS_ACTION: &str = "dev.prism.vpn.killswitch";
pub const LINUX_PERSIST_NFT_PATH: &str = "/etc/prism/killswitch.nft";
pub const LINUX_ACTIVE_MARKER_PATH: &str = "/etc/prism/killswitch.active";
pub const LINUX_SESSION_MARKER_PATH: &str = "/run/prism/killswitch.active";
pub const LINUX_SYSTEMD_UNIT_PATH: &str = "/etc/systemd/system/prism-killswitch.service";
pub const LINUX_TRUSTED_NFT_PATHS: &[&str] = &[
    "/usr/sbin/nft",
    "/usr/bin/nft",
    "/sbin/nft",
    "/usr/local/bin/nft",
];

pub const MANUAL_LINUX_RECOVERY_CMD: &str = "sudo nft delete table inet prism_killswitch; sudo systemctl disable --now prism-killswitch.service 2>/dev/null || true; sudo rm -f /etc/systemd/system/prism-killswitch.service /etc/prism/killswitch.nft /etc/prism/killswitch.active /run/prism/killswitch.active";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KillSwitchPolicy {
    pub iface: String,
    pub fwmark: u32,
    pub allow_lan: bool,
    pub allow_ipv6_link_local: bool,
    pub persist_on_reboot: bool,
    pub mode: KillSwitchMode,
}

impl KillSwitchPolicy {
    pub fn from_settings(
        iface: &str,
        settings: &crate::models::KillSwitchSettings,
        mode: KillSwitchMode,
    ) -> Self {
        Self {
            iface: iface.to_string(),
            fwmark: PRISM_FWMARK,
            allow_lan: settings.allow_lan,
            allow_ipv6_link_local: settings.allow_ipv6_link_local,
            persist_on_reboot: settings.persist_on_reboot && mode == KillSwitchMode::AlwaysOn,
            mode,
        }
    }
}

pub fn validate_iface_name(iface: &str) -> Result<&str, String> {
    if iface.is_empty() || iface.len() > 15 {
        return Err(format!("Invalid network interface name length: `{}`", iface));
    }
    if !iface
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
    {
        return Err(format!("Invalid characters in interface name: `{}`", iface));
    }
    Ok(iface)
}

pub fn validate_fwmark(mark: u32) -> Result<u32, String> {
    if mark == 0 || mark > i32::MAX as u32 {
        return Err(format!(
            "Invalid fwmark {} (must be in 1..={})",
            mark,
            i32::MAX
        ));
    }
    Ok(mark)
}

/// Render an isolated, atomic `inet prism_killswitch` nftables ruleset.
///
/// Design invariants:
/// - Never emits `flush ruleset` (coexists safely with UFW / firewalld / Docker).
/// - Uses `oifname`/`iifname` so rules load cleanly before `prism0` exists and survive recreation.
/// - Hard-blocks ALL non-loopback / non-tunnel / non-marked DNS (TCP/UDP 53 & 853) **strictly
///   before** RFC1918 and IPv6 link-local allow rules, preventing `systemd-resolved` or app leaks
///   to the LAN router (`192.168.1.1:53`, `fe80::1:53`).
/// - Intentionally omits `ct state established,related accept` from `chain output` so pre-existing
///   non-tunnel connections are cut off immediately when the Kill Switch engages.
pub fn render_nftables_ruleset(policy: &KillSwitchPolicy) -> Result<String, String> {
    let iface = validate_iface_name(&policy.iface)?;
    let fwmark = validate_fwmark(policy.fwmark)?;
    let mark_hex = format!("0x{:08x}", fwmark);

    let mut out = String::new();
    out.push_str(&format!("table inet {}\n", NFT_TABLE_NAME));
    out.push_str(&format!("delete table inet {}\n", NFT_TABLE_NAME));
    out.push_str(&format!("table inet {} {{\n", NFT_TABLE_NAME));

    // ── output chain ──
    out.push_str("    chain output {\n");
    out.push_str("        type filter hook output priority 0; policy drop;\n");
    out.push_str("        oifname \"lo\" accept\n");
    out.push_str(&format!("        oifname \"{}\" accept\n", iface));
    out.push_str(&format!("        meta mark {} accept\n", mark_hex));
    out.push_str("        ip protocol udp udp sport 68 udp dport 67 accept\n");
    out.push_str("        ip6 nexthdr udp udp sport 546 udp dport 547 accept\n");
    if policy.allow_ipv6_link_local {
        out.push_str(
            "        ip6 daddr { fe80::/10, ff02::/16 } icmpv6 type { nd-router-solicit, nd-neighbor-solicit, nd-neighbor-advert } accept\n",
        );
    }
    // Hard-block DNS & local name resolution outside lo/prism0/marked core sockets BEFORE permitting LAN/link-local.
    out.push_str(
        "        meta l4proto { tcp, udp } th dport { 53, 853, 137, 138, 5353, 5355 } counter drop\n",
    );
    if policy.allow_lan {
        out.push_str(
            "        ip daddr { 10.0.0.0/8, 172.16.0.0/12, 192.168.0.0/16, 169.254.0.0/16 } accept\n",
        );
    }
    if policy.allow_ipv6_link_local {
        out.push_str("        ip6 daddr fe80::/10 accept\n");
    }
    out.push_str("        counter drop\n");
    out.push_str("    }\n");

    // ── input chain ──
    out.push_str("    chain input {\n");
    out.push_str("        type filter hook input priority 0; policy drop;\n");
    out.push_str("        iifname \"lo\" accept\n");
    out.push_str(&format!("        iifname \"{}\" accept\n", iface));
    out.push_str("        ct state established,related accept\n");
    out.push_str("        ip protocol udp udp sport 67 udp dport 68 accept\n");
    out.push_str("        ip6 nexthdr udp udp sport 547 udp dport 546 accept\n");
    if policy.allow_ipv6_link_local {
        out.push_str(
            "        icmpv6 type { nd-router-advert, nd-neighbor-solicit, nd-neighbor-advert } accept\n",
        );
    }
    if policy.allow_lan {
        out.push_str(
            "        ip saddr { 10.0.0.0/8, 172.16.0.0/12, 192.168.0.0/16, 169.254.0.0/16 } accept\n",
        );
    }
    if policy.allow_ipv6_link_local {
        out.push_str("        ip6 saddr fe80::/10 accept\n");
    }
    out.push_str("        counter drop\n");
    out.push_str("    }\n");

    // ── forward chain ──
    out.push_str("    chain forward {\n");
    out.push_str("        type filter hook forward priority 0; policy drop;\n");
    out.push_str(&format!("        oifname \"{}\" accept\n", iface));
    out.push_str(&format!(
        "        iifname \"{}\" ct state established,related accept\n",
        iface
    ));
    if policy.allow_lan {
        out.push_str(
            "        iifname { \"docker*\", \"br-*\", \"virbr*\", \"podman*\", \"cni-*\" } oifname { \"docker*\", \"br-*\", \"virbr*\", \"podman*\", \"cni-*\" } accept\n",
        );
    }
    out.push_str("        counter drop\n");
    out.push_str("    }\n");

    out.push_str("}\n");
    Ok(out)
}

pub fn render_systemd_unit(nft_bin_path: &str) -> String {
    format!(
        "[Unit]\n\
         Description=Prism VPN Always-On Kill Switch\n\
         DefaultDependencies=no\n\
         Before=network-pre.target\n\
         Wants=network-pre.target\n\
         \n\
         [Service]\n\
         Type=oneshot\n\
         ExecStart={} -f {}\n\
         RemainAfterExit=yes\n\
         \n\
         [Install]\n\
         WantedBy=sysinit.target network-pre.target\n",
        nft_bin_path, LINUX_PERSIST_NFT_PATH
    )
}

/// Generates the PolicyKit `.policy` XML binding `dev.prism.vpn.killswitch` strictly
/// to the root-owned helper executable.
pub fn build_polkit_ks_policy_xml() -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <!DOCTYPE policyconfig PUBLIC\n\
           \"-//freedesktop//DTD PolicyKit Policy Configuration 1.0//EN\"\n\
           \"http://www.freedesktop.org/standards/PolicyKit/1/policyconfig.dtd\">\n\
         <policyconfig>\n\
           <vendor>Prism VPN</vendor>\n\
           <vendor_url>https://github.com/withrum/Prism</vendor_url>\n\
           <action id=\"{action}\">\n\
             <description>Manage Prism VPN Kill Switch firewall rules</description>\n\
             <message>Authentication is required to update the Prism Kill Switch firewall table.</message>\n\
             <defaults>\n\
               <allow_any>auth_admin</allow_any>\n\
               <allow_inactive>auth_admin</allow_inactive>\n\
               <allow_active>auth_admin_keep</allow_active>\n\
             </defaults>\n\
             <annotate key=\"org.freedesktop.policykit.exec.path\">{helper}</annotate>\n\
             <annotate key=\"org.freedesktop.policykit.exec.allow_gui\">true</annotate>\n\
           </action>\n\
         </policyconfig>\n",
        action = LINUX_POLKIT_KS_ACTION,
        helper = LINUX_HELPER_PATH
    )
}

/// Generates the locked-down root-owned POSIX `/bin/sh` helper script installed at
/// `/usr/local/libexec/prism-killswitch-helper`.
///
/// Accepts ONLY validated subcommands (`apply-session`, `apply-strict`, `disable`, `status`)
/// and strictly validated scalar flags — never arbitrary nftables rules or shell commands.
pub fn build_linux_helper_script() -> String {
    format!(
        r#"#!/bin/sh
set -eu

PATH="/usr/sbin:/usr/bin:/sbin:/usr/local/bin"
export PATH

NFT=""
for cand in /usr/sbin/nft /usr/bin/nft /sbin/nft /usr/local/bin/nft; do
    if [ -x "$cand" ]; then
        NFT="$cand"
        break
    fi
done

if [ -z "$NFT" ]; then
    echo "prism-killswitch-helper: nft binary not found" >&2
    exit 127
fi

TABLE="{table}"
PERSIST_DIR="/etc/prism"
PERSIST_NFT="{persist_nft}"
ACTIVE_MARKER="{active_marker}"
SESSION_DIR="/run/prism"
SESSION_MARKER="{session_marker}"
SYSTEMD_UNIT="{systemd_unit}"

CMD="${{1:-}}"
if [ "$#" -gt 0 ]; then
    shift
fi

FWMARK="{default_mark}"
ALLOW_LAN="1"
ALLOW_IPV6_LL="1"
PERSIST_BOOT="1"
IFACE="prism0"

while [ "$#" -gt 0 ]; do
    case "$1" in
        --fwmark)
            [ "$#" -ge 2 ] || {{ echo "missing value for --fwmark" >&2; exit 2; }}
            FWMARK="$2"
            shift 2
            ;;
        --allow-lan)
            [ "$#" -ge 2 ] || {{ echo "missing value for --allow-lan" >&2; exit 2; }}
            ALLOW_LAN="$2"
            shift 2
            ;;
        --allow-ipv6-ll)
            [ "$#" -ge 2 ] || {{ echo "missing value for --allow-ipv6-ll" >&2; exit 2; }}
            ALLOW_IPV6_LL="$2"
            shift 2
            ;;
        --persist-boot)
            [ "$#" -ge 2 ] || {{ echo "missing value for --persist-boot" >&2; exit 2; }}
            PERSIST_BOOT="$2"
            shift 2
            ;;
        --iface)
            [ "$#" -ge 2 ] || {{ echo "missing value for --iface" >&2; exit 2; }}
            IFACE="$2"
            shift 2
            ;;
        *)
            echo "prism-killswitch-helper: unknown argument: $1" >&2
            exit 2
            ;;
    esac
done

case "$FWMARK" in
    ''|*[!0-9]*)
        echo "prism-killswitch-helper: invalid --fwmark" >&2
        exit 2
        ;;
esac
if [ "$FWMARK" -le 0 ] || [ "$FWMARK" -gt 2147483647 ]; then
    echo "prism-killswitch-helper: --fwmark out of range" >&2
    exit 2
fi
MARK_HEX=$(printf '0x%08x' "$FWMARK")

case "$ALLOW_LAN" in 0|1) ;; *) echo "invalid --allow-lan" >&2; exit 2 ;; esac
case "$ALLOW_IPV6_LL" in 0|1) ;; *) echo "invalid --allow-ipv6-ll" >&2; exit 2 ;; esac
case "$PERSIST_BOOT" in 0|1) ;; *) echo "invalid --persist-boot" >&2; exit 2 ;; esac

case "$IFACE" in
    ''|*[!a-zA-Z0-9_-]*)
        echo "prism-killswitch-helper: invalid --iface" >&2
        exit 2
        ;;
esac
if [ "${{#IFACE}}" -gt 15 ]; then
    echo "prism-killswitch-helper: --iface too long" >&2
    exit 2
fi

remove_boot_persistence() {{
    if command -v systemctl >/dev/null 2>&1; then
        systemctl disable prism-killswitch.service >/dev/null 2>&1 || true
    fi
    if [ -f "$SYSTEMD_UNIT" ]; then
        rm -f "$SYSTEMD_UNIT"
        if command -v systemctl >/dev/null 2>&1; then
            systemctl daemon-reload >/dev/null 2>&1 || true
        fi
    fi
    rm -f "$PERSIST_NFT"
}}

emit_ruleset() {{
    cat <<EOF
table inet $TABLE
delete table inet $TABLE
table inet $TABLE {{
    chain output {{
        type filter hook output priority 0; policy drop;
        oifname "lo" accept
        oifname "$IFACE" accept
        meta mark $MARK_HEX accept
        ip protocol udp udp sport 68 udp dport 67 accept
        ip6 nexthdr udp udp sport 546 udp dport 547 accept
EOF
    if [ "$ALLOW_IPV6_LL" = "1" ]; then
        echo '        ip6 daddr {{ fe80::/10, ff02::/16 }} icmpv6 type {{ nd-router-solicit, nd-neighbor-solicit, nd-neighbor-advert }} accept'
    fi
    echo '        meta l4proto {{ tcp, udp }} th dport {{ 53, 853, 137, 138, 5353, 5355 }} counter drop'
    if [ "$ALLOW_LAN" = "1" ]; then
        echo '        ip daddr {{ 10.0.0.0/8, 172.16.0.0/12, 192.168.0.0/16, 169.254.0.0/16 }} accept'
    fi
    if [ "$ALLOW_IPV6_LL" = "1" ]; then
        echo '        ip6 daddr fe80::/10 accept'
    fi
    cat <<EOF
        counter drop
    }}
    chain input {{
        type filter hook input priority 0; policy drop;
        iifname "lo" accept
        iifname "$IFACE" accept
        ct state established,related accept
        ip protocol udp udp sport 67 udp dport 68 accept
        ip6 nexthdr udp udp sport 547 udp dport 546 accept
EOF
    if [ "$ALLOW_IPV6_LL" = "1" ]; then
        echo '        icmpv6 type {{ nd-router-advert, nd-neighbor-solicit, nd-neighbor-advert }} accept'
    fi
    if [ "$ALLOW_LAN" = "1" ]; then
        echo '        ip saddr {{ 10.0.0.0/8, 172.16.0.0/12, 192.168.0.0/16, 169.254.0.0/16 }} accept'
    fi
    if [ "$ALLOW_IPV6_LL" = "1" ]; then
        echo '        ip6 saddr fe80::/10 accept'
    fi
    cat <<EOF
        counter drop
    }}
    chain forward {{
        type filter hook forward priority 0; policy drop;
        oifname "$IFACE" accept
        iifname "$IFACE" ct state established,related accept
EOF
    if [ "$ALLOW_LAN" = "1" ]; then
        echo '        iifname {{ "docker*", "br-*", "virbr*", "podman*", "cni-*" }} oifname {{ "docker*", "br-*", "virbr*", "podman*", "cni-*" }} accept'
    fi
    cat <<EOF
        counter drop
    }}
}}
EOF
}}

case "$CMD" in
    apply-session)
        emit_ruleset | "$NFT" -f -
        remove_boot_persistence
        rm -f "$ACTIVE_MARKER"
        mkdir -p "$SESSION_DIR"
        chmod 755 "$SESSION_DIR"
        SESSION_TMP=$(mktemp "$SESSION_DIR/.killswitch.active.XXXXXX")
        printf 'mode=session\n' > "$SESSION_TMP"
        chmod 644 "$SESSION_TMP"
        mv -f "$SESSION_TMP" "$SESSION_MARKER"
        ;;
    apply-strict)
        emit_ruleset | "$NFT" -f -
        if [ "$PERSIST_BOOT" = "1" ]; then
            rm -f "$SESSION_MARKER"
            mkdir -p "$PERSIST_DIR"
            chmod 755 "$PERSIST_DIR"
            ACTIVE_TMP=$(mktemp "$PERSIST_DIR/.killswitch.active.XXXXXX")
            printf 'mode=always_on\n' > "$ACTIVE_TMP"
            chmod 644 "$ACTIVE_TMP"
            mv -f "$ACTIVE_TMP" "$ACTIVE_MARKER"
            NFT_TMP=$(mktemp "$PERSIST_DIR/.killswitch.nft.XXXXXX")
            emit_ruleset > "$NFT_TMP"
            chmod 600 "$NFT_TMP"
            mv -f "$NFT_TMP" "$PERSIST_NFT"
            UNIT_TMP=$(mktemp "/etc/systemd/system/.prism-killswitch.service.XXXXXX")
            cat <<UNIT_EOF > "$UNIT_TMP"
[Unit]
Description=Prism VPN Always-On Kill Switch
DefaultDependencies=no
Before=network-pre.target
Wants=network-pre.target

[Service]
Type=oneshot
ExecStart=$NFT -f $PERSIST_NFT
RemainAfterExit=yes

[Install]
WantedBy=sysinit.target network-pre.target
UNIT_EOF
            chmod 644 "$UNIT_TMP"
            mv -f "$UNIT_TMP" "$SYSTEMD_UNIT"
            if command -v systemctl >/dev/null 2>&1; then
                systemctl daemon-reload >/dev/null 2>&1 || true
                systemctl enable prism-killswitch.service >/dev/null 2>&1 || true
            fi
        else
            remove_boot_persistence
            rm -f "$ACTIVE_MARKER"
            mkdir -p "$SESSION_DIR"
            chmod 755 "$SESSION_DIR"
            SESSION_TMP=$(mktemp "$SESSION_DIR/.killswitch.active.XXXXXX")
            printf 'mode=always_on\n' > "$SESSION_TMP"
            chmod 644 "$SESSION_TMP"
            mv -f "$SESSION_TMP" "$SESSION_MARKER"
        fi
        ;;
    disable)
        if "$NFT" list table inet "$TABLE" >/dev/null 2>&1; then
            "$NFT" delete table inet "$TABLE"
        fi
        remove_boot_persistence
        rm -f "$ACTIVE_MARKER" "$SESSION_MARKER"
        ;;
    status)
        if "$NFT" list table inet "$TABLE" >/dev/null 2>&1; then
            echo "active"
        else
            echo "inactive"
        fi
        ;;
    *)
        echo "prism-killswitch-helper: invalid command (expected apply-session|apply-strict|disable|status)" >&2
        exit 2
        ;;
esac
"#,
        table = NFT_TABLE_NAME,
        persist_nft = LINUX_PERSIST_NFT_PATH,
        active_marker = LINUX_ACTIVE_MARKER_PATH,
        session_marker = LINUX_SESSION_MARKER_PATH,
        systemd_unit = LINUX_SYSTEMD_UNIT_PATH,
        default_mark = PRISM_FWMARK
    )
}

/// Static cleanup script used as fallback by emergency `--disable-killswitch` when the
/// helper binary is not installed.
pub fn build_linux_fallback_disable_script() -> String {
    format!(
        "for n in /usr/sbin/nft /usr/bin/nft /sbin/nft /usr/local/bin/nft; do \
           if [ -x \"$n\" ]; then \
             \"$n\" list table inet {table} >/dev/null 2>&1 && \"$n\" delete table inet {table} || true; \
             break; \
           fi; \
         done; \
         if command -v systemctl >/dev/null 2>&1; then \
           systemctl disable --now prism-killswitch.service >/dev/null 2>&1 || true; \
         fi; \
         rm -f {unit} {nft} {marker} {session_marker}; \
         if command -v systemctl >/dev/null 2>&1; then \
           systemctl daemon-reload >/dev/null 2>&1 || true; \
         fi",
        table = NFT_TABLE_NAME,
        unit = LINUX_SYSTEMD_UNIT_PATH,
        nft = LINUX_PERSIST_NFT_PATH,
        marker = LINUX_ACTIVE_MARKER_PATH,
        session_marker = LINUX_SESSION_MARKER_PATH
    )
}

/// Parse non-loopback, non-unspecified nameserver IPs from `resolv.conf` text,
/// placing IPv4 entries before IPv6 and stripping IPv6 zone suffixes (`%eth0`).
pub fn parse_host_upstream_dns_from_resolv_conf(text: &str) -> Vec<IpAddr> {
    let mut v4 = Vec::new();
    let mut v6 = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with(';') {
            continue;
        }
        let mut parts = trimmed.split_whitespace();
        let Some(key) = parts.next() else { continue };
        if !key.eq_ignore_ascii_case("nameserver") {
            continue;
        }
        let Some(raw_ip) = parts.next() else { continue };
        let clean = raw_ip.split('%').next().unwrap_or(raw_ip).trim();
        let Ok(ip) = clean.parse::<IpAddr>() else {
            continue;
        };
        if ip.is_loopback() || ip.is_unspecified() {
            continue;
        }
        // Skip fake/virtual DNS pool (198.18.0.0/15) and Prism TUN gateway (172.19.0.1/30).
        if let IpAddr::V4(addr) = ip {
            let o = addr.octets();
            if (o[0] == 198 && (o[1] == 18 || o[1] == 19))
                || (o[0] == 172 && o[1] == 19 && o[2] == 0 && o[3] <= 3)
            {
                continue;
            }
            if !v4.contains(&ip) {
                v4.push(ip);
            }
        } else if !v6.contains(&ip) {
            v6.push(ip);
        }
    }
    v4.extend(v6);
    v4.truncate(4);
    v4
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nftables_ruleset_blocks_dns_before_lan_and_avoids_output_established() {
        let policy = KillSwitchPolicy {
            iface: "prism0".into(),
            fwmark: PRISM_FWMARK,
            allow_lan: true,
            allow_ipv6_link_local: true,
            persist_on_reboot: true,
            mode: KillSwitchMode::AlwaysOn,
        };
        let ruleset = render_nftables_ruleset(&policy).unwrap();

        assert!(!ruleset.contains("flush ruleset"), "must never flush global ruleset");
        assert!(ruleset.contains("table inet prism_killswitch"));
        assert!(ruleset.contains("delete table inet prism_killswitch"));
        assert!(ruleset.contains("oifname \"lo\" accept"));
        assert!(ruleset.contains("oifname \"prism0\" accept"));
        assert!(ruleset.contains(&format!("meta mark 0x{:08x} accept", PRISM_FWMARK)));
        assert!(ruleset.contains("udp sport 68 udp dport 67 accept"));
        assert!(ruleset.contains("udp sport 546 udp dport 547 accept"));

        let output_section = ruleset
            .split("chain output {")
            .nth(1)
            .unwrap()
            .split("chain input {")
            .next()
            .unwrap();
        assert!(
            !output_section.contains("established"),
            "output chain must NOT allow established/related so existing non-VPN flows terminate immediately"
        );
        let dns_drop_pos = output_section
            .find("th dport { 53, 853, 137, 138, 5353, 5355 } counter drop")
            .expect("missing hard DNS drop rule");
        let lan_allow_pos = output_section
            .find("ip daddr { 10.0.0.0/8")
            .expect("missing LAN allow rule");
        let ll_allow_pos = output_section
            .find("ip6 daddr fe80::/10 accept")
            .expect("missing IPv6 link-local allow rule");
        assert!(
            dns_drop_pos < lan_allow_pos && dns_drop_pos < ll_allow_pos,
            "DNS drop must appear strictly BEFORE LAN and IPv6 link-local accept rules"
        );
        assert!(
            ruleset.contains("\"docker*\""),
            "expected inter-bridge forwarding rule when allow_lan is true"
        );

        let strict_no_lan = render_nftables_ruleset(&KillSwitchPolicy {
            allow_lan: false,
            allow_ipv6_link_local: false,
            ..policy
        })
        .unwrap();
        assert!(!strict_no_lan.contains("192.168.0.0/16"));
        assert!(!strict_no_lan.contains("fe80::/10"));
        assert!(!strict_no_lan.contains("\"docker*\""));
        assert!(strict_no_lan.contains("th dport { 53, 853, 137, 138, 5353, 5355 } counter drop"));
    }

    #[test]
    fn validates_iface_and_fwmark() {
        assert!(validate_iface_name("prism0").is_ok());
        assert!(validate_iface_name("tun_1-a").is_ok());
        assert!(validate_iface_name("").is_err());
        assert!(validate_iface_name("bad;iface").is_err());
        assert!(validate_iface_name("this_interface_name_is_too_long").is_err());
        assert!(validate_fwmark(PRISM_FWMARK).is_ok());
        assert!(validate_fwmark(0).is_err());
        assert!(validate_fwmark(u32::MAX).is_err());
    }

    #[test]
    fn helper_script_and_polkit_xml_contain_strict_constraints() {
        let script = build_linux_helper_script();
        assert!(script.starts_with("#!/bin/sh\n"));
        assert!(!script.contains("flush ruleset"));
        assert!(!script.contains("eval "));
        assert!(script.contains("apply-session)"));
        assert!(script.contains("apply-strict)"));
        assert!(script.contains("disable)"));
        assert!(script.contains("status)"));
        assert!(script.contains(LINUX_PERSIST_NFT_PATH));
        assert!(script.contains(LINUX_SYSTEMD_UNIT_PATH));
        assert!(script.contains("th dport { 53, 853, 137, 138, 5353, 5355 } counter drop"));
        assert!(script.contains("mktemp "));
        assert!(!script.contains("$SESSION_MARKER.tmp"));
        assert!(!script.contains("$ACTIVE_MARKER.tmp"));
        assert!(!script.contains("$PERSIST_NFT.tmp"));
        assert!(!script.contains("$SYSTEMD_UNIT.tmp"));
        assert!(script.contains("\"docker*\""));

        let xml = build_polkit_ks_policy_xml();
        assert!(xml.contains(LINUX_POLKIT_KS_ACTION));
        assert!(xml.contains(LINUX_HELPER_PATH));
        assert!(xml.contains("org.freedesktop.policykit.exec.path"));
    }

    #[test]
    fn parses_upstream_dns_and_skips_loopback_and_virtual_pools() {
        let sample = "\
# generated by systemd-resolved
nameserver 127.0.0.53
nameserver 127.0.0.1
nameserver ::1
nameserver 198.18.0.1
nameserver 172.19.0.1
nameserver fe80::1%eth0
nameserver 192.168.1.1
nameserver 1.1.1.1
nameserver 2606:4700:4700::1111
";
        let ips = parse_host_upstream_dns_from_resolv_conf(sample);
        assert_eq!(
            ips,
            vec![
                "192.168.1.1".parse::<IpAddr>().unwrap(),
                "1.1.1.1".parse::<IpAddr>().unwrap(),
                "fe80::1".parse::<IpAddr>().unwrap(),
                "2606:4700:4700::1111".parse::<IpAddr>().unwrap(),
            ]
        );
    }
}
