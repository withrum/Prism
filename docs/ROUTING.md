# ROUTING.md — Routing Rules & Split Tunneling

## 1. Happ-compatible JSON Routing Profile

```json
{
  "Name": "My Profile",
  "GlobalProxy": "true",
  "RouteOrder": ["block", "proxy", "direct"],
  "DomainStrategy": "IPIfNonMatch",
  "RemoteDNSType": "DoH", "RemoteDNSDomain": "", "RemoteDNSIP": "1.1.1.1",
  "DomesticDNSType": "DoU", "DomesticDNSDomain": "", "DomesticDNSIP": "223.5.5.5",
  "Geoipurl": "", "Geositeurl": "",
  "DnsHosts": {"example.com": "1.2.3.4"},
  "DirectSites": ["geosite:category-gov", "domain:example.com"],
  "DirectIp": ["geoip:private", "192.168.0.0/16"],
  "ProxySites": [], "ProxyIp": [],
  "BlockSites": ["geosite:category-ads-all"], "BlockIp": []
}
```
* `GlobalProxy` accepts `"true"/"false"` or JSON booleans: `true` ⇒ unmatched traffic goes to proxy, otherwise direct.
* `RouteOrder`: evaluation priority of `block | proxy | direct` (default `block, proxy, direct`).
* Entry syntax: `domain:`, `full:`, `keyword:`, `regexp:`, `geosite:`, plain domain (⇒ suffix), CIDR / IP, `geoip:`.

## 2. Embedded Routing in Subscriptions
Extraction order: HTTP header `routing` → body directive `#routing:` → body line `happ://routing/add/<b64>`.
Value may be: `happ://routing/add/<base64 json>` (also `onadd`), raw Base64 JSON, or raw JSON.
Extracted profile is stored with `source: Subscription(<id>)` and linked from `Subscription.embedded_routing_id`.
It is re-extracted (replaced) on every refresh.

## 3. Compilation

### sing-box
| Happ | sing-box |
|---|---|
| `domain:x` / plain `x` | `domain_suffix: [x]` |
| `full:x` | `domain: [x]` |
| `keyword:x` | `domain_keyword` |
| `regexp:x` | `domain_regex` |
| `geosite:x` / `geoip:x` | `rule_set` remote `.srs` (`SagerNet/sing-geosite`, `sing-geoip`), `geoip:private` ⇒ `ip_is_private: true` |
| CIDR/IP | `ip_cidr` |
Each category becomes a rule with outbound `block` (action `reject`), `proxy` or `direct`, emitted in `RouteOrder`.
`final` = `proxy` if `GlobalProxy` else `direct`. `DnsHosts` → `dns.rules` predefined; Remote/Domestic DNS → DNS servers.

### xray
Same mapping to `routing.rules[]` (`type: field`, `domain: [...]`, `ip: [...]`, `outboundTag`). `geosite:`/`geoip:` pass through
unchanged (requires `geosite.dat`/`geoip.dat` next to the core). Last rule `network: tcp,udp → proxy|direct`.

## 4. Per-App Split Tunneling
| Mode | Behaviour |
|---|---|
| `SystemDefault` | no process rules |
| `OnlySelectedApps` | rules `process_name ∈ apps → proxy`; everything else `direct` (route `final` = `direct`) |
| `BypassSelectedApps` | rules `process_name ∈ apps → direct`; rest follows routing |

Process rules are emitted **before** domain/IP rules. Entries ending in a path separator-containing string
(`/usr/bin/x`, `C:\\x.exe`) become `process_path`, otherwise `process_name`.
Support matrix: **sing-box only** (process matching needs the TUN/inbound to resolve PIDs; works in TUN modes).
For xray/tun2proxy backends the UI warns that per-app rules are ignored.

App discovery: Linux parses `.desktop` files from `/usr/share/applications`, `/usr/local/share/applications`,
`~/.local/share/applications` (`Name=`, `Exec=` basename). Windows scans Start Menu `.lnk` names and common
`Program Files` executables; users can always type a process name manually.
