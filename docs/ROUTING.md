# ROUTING.md — Routing Rules & Split Tunneling

## 1. Happ-compatible JSON Routing Profile

```json
{
  "Name": "My Profile",
  "GlobalProxy": "true",
  "RouteOrder": ["block", "proxy", "direct"],
  "DomainStrategy": "IPIfNonMatch",
  "EnableFakeDNS": "false",
  "RemoteDNSType": "DoH", "RemoteDNSDomain": "https://cloudflare-dns.com/dns-query", "RemoteDNSIP": "1.1.1.1",
  "DomesticDNSType": "Local", "DomesticDNSDomain": "", "DomesticDNSIP": "",
  "Geoipurl": "https://github.com/Loyalsoldier/v2ray-rules-dat/releases/latest/download/geoip.dat",
  "Geositeurl": "https://github.com/Loyalsoldier/v2ray-rules-dat/releases/latest/download/geosite.dat",
  "DnsHosts": {"example.com": "1.2.3.4"},
  "DirectSites": ["geosite:category-gov-ru", "domain:example.com"],
  "DirectIp": ["geoip:private", "192.168.0.0/16"],
  "ProxySites": [], "ProxyIp": [],
  "BlockSites": ["geosite:category-ads-all"], "BlockIp": []
}
```
* `GlobalProxy` accepts `"true"/"false"` or JSON booleans: `true` ⇒ unmatched traffic goes to proxy, otherwise direct.
* `RouteOrder`: evaluation priority of `block | proxy | direct` (default `block, proxy, direct`).
* `EnableFakeDNS`: accepts `"true"/"false"` or boolean; enables `fakeip` (`198.18.0.0/15`, `fc00::/18`, `independent_cache: true`) in `sing-box` and `fakedns` (`198.18.0.0/15` + sniffing `destOverride`) in `xray`.
* Entry syntax: `domain:`, `full:`, `keyword:`, `regexp:`, `geosite:`, plain domain (⇒ suffix), CIDR / IP, `geoip:`.

## 2. Dedicated Routing Tab (`src/components/RoutingView.tsx`)
Prism ships a dedicated top-level **Routing** tab inspired by Happ's multi-level routing workflow:
1. **Profiles Overview:** User-Agent selector (`Default (Prism)`, `Happ`, `INCY`, `Custom`), profiles grouped by Subscription + `Server List`, radio activation (auto-reconnects active VPN), and `...` menu (`Add Routing Profile`, `Import Profile from Clipboard`, `Import from Link / JSON`).
2. **Profile Editor:** Visual editor (default) + Raw JSON mode toggle. Includes Title (`0/127`), `geoip`/`geosite` URL & live downloader (`download_geo_asset` preserving sibling `.dat` files in `data_dir/cores/`), `Domain settings` (`Enable fake DNS`, `Domain strategy`), `Remote DNS`, `Domestic DNS`, `DNS Hosts` key-value editor, `happ://routing/add/<b64>` export, and Delete configuration.
3. **Edit rules:** `Global proxy` toggle, `Rule order` selector (all 6 permutations), and drill-down into `Proxy`, `Direct`, and `Block`.
4. **Bucket Editor:** Prefixed domain input (`domain:`, `full:`, `keyword:`, `regexp:`, `geosite:`, plain), bulk comma/newline paste, IP/CIDR input, quick preset chips, filterable removable chip lists.
5. **Per-App & Blocklist Sub-tab:** Split tunneling mode (`System Default`, `Only Selected`, `Bypass Selected`), installed app discovery, and Per-App Blocklist.

## 3. Embedded Routing in Subscriptions
Extraction order: HTTP header `routing` → body directive `#routing:` → body line `happ://routing/add/<b64>`.
Value may be: `happ://routing/add/<base64 json>` (also `onadd`), raw Base64 JSON, or raw JSON.
Extracted profile is stored with `source: Subscription(<id>)` and linked from `Subscription.embedded_routing_id`.
It is re-extracted (replaced) on every refresh.

## 4. Compilation

### sing-box
| Happ | sing-box |
|---|---|
| `domain:x` / plain `x` | `domain_suffix: [x]` |
| `full:x` | `domain: [x]` |
| `keyword:x` | `domain_keyword` |
| `regexp:x` | `domain_regex` |
| `geosite:x` / `geoip:x` | `rule_set` remote `.srs` (`SagerNet/sing-geosite`, `sing-geoip`), `geoip:private` ⇒ `ip_is_private: true`, `geosite:ru` ⇒ mapped to `geosite-category-ru` (since `geosite-ru.srs` does not exist in `SagerNet/sing-geosite`); tag suffix restricted to `[a-zA-Z0-9_@-]` without `..` or `/` (invalid tags skipped with warning) |
| CIDR/IP | `ip_cidr` |
| `RemoteDNS*` / `DomesticDNS*` | `dns.servers[]` tags `remote` (detour `proxy`) and `local` (direct), supporting `DoH`/`DoT`/`DoU`/`DoQ`/`Local`; `DirectSites` routed to `local` |
| `EnableFakeDNS` | `dns.servers[]` `type: "fakeip"` (`198.18.0.0/15`, `fc00::/18`) + `query_type: ["A", "AAAA"]` rule + `independent_cache: true` |

### xray
Same mapping to `routing.rules[]` (`type: field`, `domain: [...]`, `ip: [...]`, `outboundTag`). `geosite:`/`geoip:`/`ext:` tags are validated against the protobuf `country_code` index of `geosite.dat`/`geoip.dat` in `XRAY_LOCATION_ASSET` (`config_gen::geodata`):
* When `geosite:ru` is requested but `RU` is absent in `geosite.dat` (standard v2fly/Loyalsoldier archives), it is automatically remapped to `geosite:category-ru` (or `geosite:tld-ru`) with a warning; custom `.dat` archives that define `RU` keep `geosite:ru` verbatim.
* Any `geosite:*`, `geoip:*`, or `ext:*` tag missing from the active `.dat` archive (or when a `.dat` file is missing/corrupted) is omitted cleanly with a warning (with `geoip:private` expanded to literal RFC1918/ULA CIDRs) across `routing.rules`, `dns.servers[].domains`, `dns.servers[].expectIPs`/`unexpectedIPs`, and `dns.hosts` so Xray never exits with code `23` (`failed to check code ... > EOF`).
* `RemoteDNS*`, `DomesticDNS*` (scoped to `DirectSites`), `DnsHosts`, and `EnableFakeDNS` compile directly into Xray's `dns`, `fakedns`, and `sniffing.destOverride`.

* `download_geo_asset` requires `https://`, applies the same anti-downgrade / anti-SSRF redirect policy as subscriptions, caps downloads at **64 MB**, verifies `.sha256sum` on GitHub hosts, validates protobuf `GeoIPList`/`GeoSiteList` framing before writing, and writes into `0o700` `<data_dir>/cores/` while preserving valid sibling `.dat` files.
* `excluded_routes` entries passed to `sing-box` `route_exclude_address` and `tun2proxy --bypass` are strictly validated as IP addresses or CIDRs (`is_valid_ip_or_cidr`); invalid strings or flag-like tokens (e.g. `--proxy`) are skipped with a warning.

## 5. Auto-Reconnect
`save_routing_profile`, `import_routing_profile`, `select_routing_profile`, and deleting the active profile automatically reconnect an active VPN session so rule changes take effect immediately.
