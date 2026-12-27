# PROTOCOLS_AND_CORES.md — URI Parsers, Cores, Config Schemas

## 1. Supported Inputs

| Input | Handling |
|---|---|
| `vless://`, `hysteria2://`, `hy2://`, `trojan://`, `wg://`, `wireguard://`, `amneziawg://`, `awg://` | single link → `ServerNode` |
| `[Interface]/[Peer]` INI text (WireGuard / AmneziaWG) | one `ServerNode` |
| `http(s)://…` subscription URL | fetched for real, body parsed as below |
| Multi-line URI list | each line parsed, invalid lines reported |
| Base64 body (std/url-safe, padded/unpadded) | decoded then re-detected (URI list, JSON array/object, INI, HTML) |
| Xray / sing-box JSON-array or single config object | parsed into `ServerNode` (preserves `raw_json` for native Xray configs) |
| Mixed NDJSON / JSON-lines + URIs | each line parsed as JSON config object or URI |
| HTML response (`<!DOCTYPE`, `<html`, `<…>`) | rejected cleanly with `[sub:html]` before URI parsing |
| `happ://routing/add/<base64>` / routing JSON | stored as `RoutingProfile` |

Fragment (`#name`) is percent-decoded **without** treating `+` as space. All parsers (`split_uri`, `wireguard::parse_ini`, `json_config::parse_config_object`) validate hostnames with `parser::is_valid_host` (non-empty, `<= 253` chars, never starts with `-`, no whitespace/control chars, valid `IpAddr` or RFC-1123 domain name). `pinger::probe_icmp` re-validates hosts and passes `"--"` before the target host on non-Windows platforms to prevent argument injection.

## 2. URI Specs

### VLESS
`vless://<uuid>@<host>:<port>?<params>#<name>` (host may be `[ipv6]`)

| Param | Meaning |
|---|---|
| `type` | `tcp`/`raw` (default), `ws`, `grpc`, `xhttp`/`splithttp` |
| `security` | `none`, `tls`, `reality` |
| `sni`, `fp`, `alpn`, `allowInsecure`/`insecure` | TLS/Reality |
| `pbk`, `sid`, `spx` | Reality public key / short id / spider path |
| `flow` | e.g. `xtls-rprx-vision` |
| `encryption` | `none` (default) |
| `path`, `host` | ws / xhttp |
| `ed` | ws early data |
| `mode` | xhttp mode (`auto`, `packet-up`, `stream-up`, `stream-one`) or grpc `gun`/`multi` |
| `extra` | xhttp extra JSON |
| `serviceName`, `authority` | grpc |
| `headerType` | tcp header (`none`/`http`) |

### Hysteria2
`hysteria2://[auth@]host:port[,range]/?sni=&insecure=&obfs=salamander&obfs-password=&pinSHA256=&mport=&upmbps=&downmbps=&alpn=#name`
`hy2://` is an alias. Auth may be `user:pass` (kept as `user:pass`).

### Trojan
`trojan://<password>@host:port?security=tls&sni=&peer=&alpn=&fp=&allowInsecure=&type=tcp|ws|grpc|xhttp&path=&host=&serviceName=#name`; `security=reality` accepted with `pbk/sid`.

### WireGuard / AmneziaWG
Link form: `wg://<private_key>@host:port?publickey=&presharedkey=&address=&mtu=&reserved=&dns=&allowedips=&keepalive=#name`
(`amneziawg://`, `awg://` identical + `jc,jmin,jmax,s1,s2,h1,h2,h3,h4`; plus optional `s3,s4,i1..i5` stored verbatim).
INI form: standard `[Interface]` (`PrivateKey, Address, DNS, MTU, Jc, Jmin, Jmax, S1, S2, H1–H4`) and `[Peer]`
(`PublicKey, PresharedKey, Endpoint, AllowedIPs, PersistentKeepalive`).
A server with any AWG parameter is classified `AmneziaWG`.

## 3. Subscription Format
* Body: UTF-8 BOM stripped, Base64 or plain list, Happ/Xray JSON array (`[{...}]`), single JSON config object (`{"outbounds":[...]}`), wrapper objects (`servers`/`configs`/`proxies`), or mixed JSON-lines + URIs. JSON detection runs **before** Base64/`://` URI splitting so embedded DoH URLs (`https://...`) never trigger URI errors.
* HTML error/challenge pages are detected early and fail with concise localized `[sub:html]` errors; malformed JSON fails with truncated `[sub:invalid_json]` messages.
* Xray JSON entries display `remarks` (falling back to non-generic outbound `tag` or `host:port`), append ` / JSON` to `protocol_tag()`, and persist `raw_json` on `ServerNode` (`#[serde(default)]`).
* When launching `xray` for a node with `raw_json`, Prism enforces strict security sanitization:
  - **Case-insensitive hardening & root whitelist:** Allowed root keys and nested security-sensitive fields are canonicalized ASCII case-insensitively before validation to defeat Go `encoding/json` case-insensitive matching. Only `log`, `dns`, `fakedns`, `inbounds`, `outbounds`, `routing`, `stats`, `policy`, `observatory`, and `burstObservatory` are retained; `api`, `reverse`, `metrics`, `transport`, `remarks`, and unknown keys are stripped.
  - **Observatory validation:** `observatory.probeURL` and `burstObservatory.pingConfig.destination` must parse as `https://` URLs targeting non-loopback/non-private hosts; otherwise they are rewritten to `https://www.gstatic.com/generate_204`. `subjectSelector` is restricted to safe proxy outbound prefixes.
  - **Outbound whitelist, `freedom` & balancer hardening:** Only `vless`, `trojan`, `wireguard`, `hysteria`, `freedom`, `blackhole`, and `dns` outbounds are kept, and stream networks are restricted to an explicit allowlist (blocking `unix`/`dsSettings`). Every proxy outbound target host must be a valid non-private/non-loopback address. At most one `freedom` outbound with exact `tag == "direct"` is kept (with `redirect`, `dialerProxy`, `interface`, and `tproxy` stripped case-insensitively); at most one `blackhole` (`tag == "block"`) and one `dns` outbound (with `settings` reset to `{}`) are kept. `routing.balancers[].selector` rejects empty prefixes and any prefix matching a utility outbound, and drops unsafe `fallbackTag` values.
  - **`allowInsecure` & TLS cert enforcement:** `tlsSettings.certificates`, `certificateFile`, `keyFile`, and `insecure` are stripped; `tlsSettings.allowInsecure` is forcibly overwritten from the `ServerNode`'s policy across all proxy outbounds so untrusted JSON cannot silently disable TLS verification.
  - **`dns.tag` anti-spoofing:** If provider `dns.tag` matches any reserved Prism inbound tag (`tun-in`, `socks-in`, `http-in`, `mixed-in`, `api`, case-insensitive), it is renamed to `prism-dns-q` before rule extraction. `extract_valid_dns_routing_rules` accepts rules **only** when `inboundTag` has length 1 matching that exact `dns.tag`.
  - Preserves valid provider outbounds (including `xhttpSettings.extra`, `finalmask`, `sockopt`, `burstObservatory`, custom proxy tags), preserves `routing.balancers` (routing `dns_q`, proxy bucket, and catch-all rules to the provider's primary `balancerTag` when present), overwrites `inbounds`, `log.loglevel`, `stats`/`policy.system`, and compiles Prism's routing rules (sanitizing missing `geoip:*`/`geosite:*` assets and dropping rules referencing unknown outbound/balancer tags). Non-Hysteria2 nodes with `raw_json` auto-route away from `sing-box` to `xray` (and pair with `xray` in `tun2proxy` mode); Hysteria2 JSON nodes extract `streamSettings.hysteriaSettings.auth` (and `finalmask.udp` `salamander` obfs password) so they run cleanly on **both** `sing-box` (default) and native `xray` 26.11.9 (`proxy/hysteria`).
* Lines beginning with `#` are directives: `#profile-title:`, `#subscription-userinfo:`,
  `#profile-update-interval:`, `#routing:`, `#profile-web-page-url:`, `#support-url:`.
* Headers (case-insensitive) take precedence over body directives: `profile-title` (supports `base64:` prefix),
  `subscription-userinfo: upload=;download=;total=;expire=`, `profile-update-interval` (hours),
  `routing`, `profile-web-page-url`, `support-url`.
* User-Agent: `Prism/<version>` (default, overridable via Settings → Tunnel → User-Agent Preset). 20 s timeout, 16 MB body size cap (64 KB error body cap), DNS-rebinding protection via `SafeDnsResolver` on non-local URLs, and custom redirect policy (max 8 redirects) that blocks `https` → `http` downgrades and redirects from public hosts to loopback/private/CGNAT/reserved IPs (`0.0.0.0/8`, `10.0.0.0/8`, `100.64.0.0/10`, `127.0.0.0/8`, `169.254.0.0/16`, `172.16.0.0/12`, `192.168.0.0/16`, `198.18.0.0/15`, `240.0.0.0/4`, `::1`, `fc00::/7`, `fe80::/10`, `fec0::/10`, IPv4-mapped/compatible IPv6).
* TLS policy: When a subscription's `allow_insecure` flag is `false`, any imported node with `insecure=true` (`?allowInsecure=1` or JSON `"allowInsecure": true`) is forcibly reset to `false`; when `true`, nodes retain their own `insecure` setting (never flipping a secure node to `insecure=true`). Nodes that retain `insecure=true` show an `INSECURE` warning badge in the server list.
* Device HWID headers (enabled by default, toggleable globally in Settings → Subscriptions and overridable per subscription): `x-hwid` (first 32 lowercase hex chars of `SHA-256("prism-hwid-v1:<raw_id>")`), `x-device-os` (`Linux` / `Windows`), `x-ver-os` (ASCII-sanitized OS/kernel version, capped at 64 chars), `x-device-model` (custom device name or sanitized hostname, fallback `"Prism Desktop"`).
* Non-2xx HTTP responses return `[sub:http] HTTP <status>: <sanitized snippet>` with JSON message extraction, HTML tag stripping, and URL/token redaction.

## 4. Core Comparison & Selection Matrix

| Capability | sing-box (≥1.11) | xray (≥24.11) | tun2proxy |
|---|---|---|---|
| VLESS tcp/ws/grpc + Reality | ✅ | ✅ | via local core |
| VLESS **xhttp** | ❌ (not in upstream) | ✅ | via xray |
| Hysteria2 | ✅ | ❌ | via sing-box |
| Trojan | ✅ | ✅ | via local core |
| WireGuard | ✅ (`endpoints`) | ✅ outbound | via local core |
| AmneziaWG | ⚠ needs AWG fork (`awg` block) | ❌ | ⚠ needs AWG sing-box |
| Native TUN | ✅ | ✅ (`tun` inbound) | ✅ (its job) |
| Per-app routing (`process_name/path`) | ✅ | ❌ | ❌ |
| Traffic stats | Clash API `/traffic` | `/proc/net/dev` | `/proc/net/dev` |

Prism checks compatibility **before** starting and emits a warning/error with an explanation instead of silently
generating a broken config. `tun2proxy` mode runs `sing-box` (or `xray` for xhttp) as a local SOCKS/mixed proxy and
`tun2proxy` as the TUN layer.

## 5. Generated Config Schemas

### sing-box (1.11+/1.12+)
```json
{
  "log": {"level": "info", "timestamp": true},
  "dns": {"servers": [{"tag":"remote","type":"https","server":"1.1.1.1","detour":"proxy"},
                      {"tag":"local","type":"udp","server":"223.5.5.5"}], "final":"remote", "strategy":"prefer_ipv4"},
  "inbounds": [
    {"type":"mixed","tag":"mixed-in","listen":"127.0.0.1","listen_port":10808},
    {"type":"tun","tag":"tun-in","interface_name":"prism0","address":["172.19.0.1/30","fdfe:dcba:9876::1/126"],
     "auto_route":true,"strict_route":true,"stack":"mixed"}
  ],
  "outbounds": [{"type":"vless","tag":"proxy", "...":"..."},{"type":"direct","tag":"direct"},{"type":"block","tag":"block"}],
  "route": {
    "auto_detect_interface": true,
    "rules": [{"action":"sniff"},{"protocol":"dns","action":"hijack-dns"}, "...per-app / routing rules..."],
    "final": "proxy"
  },
  "experimental": {"clash_api": {"external_controller":"127.0.0.1:19090","secret":"<random>"}}
}
```
* No `sniff`/`domain_strategy` in inbounds, no `inet4_address` (removed in 1.11/1.12).
* WireGuard is emitted as `endpoints[]` (`type: wireguard`), the `proxy` tag is the endpoint tag.
* Server domain is resolved by the `local` DNS server; the proxy server address (and, in TUN mode, the active server's resolved IP as `ip_cidr`) always routes `direct`
  (`route.rules: {domain/ip_cidr: <server>, outbound: direct}`) to avoid loops and allow raw TCP latency probes without TLS SNI.
* Transport mapping: `ws` → `{"type":"ws","path","headers":{"Host"},"max_early_data","early_data_header_name":"Sec-WebSocket-Protocol"}`;
  `grpc` → `{"type":"grpc","service_name"}`; Reality → `tls.reality {enabled, public_key, short_id}` + `tls.utls`.
* `sing-box 1.14+` rule-sets: `geosite:private` is expanded inline into `domain` (`["localhost"]`) and `domain_suffix` (`local`, `localhost`, `lan`, `home.arpa`, `localdomain`, `internal`, `intranet`, `corp`, `home`) so `WPN RU-Direct` never fetches a remote `.srs` archive on startup. Remaining remote rule-sets (e.g., `geosite:cn`) use `"http_client": { "detour": "proxy" }` instead of the deprecated `download_detour`.
* When `tunnel.preferred_ip_type == "ipv4"` on `sing-box`, Prism sets `dns.strategy = "ipv4_only"` and emits `{"ip_cidr": ["::/0"], "action": "reject"}` after server bypasses. In selector-pool mode only the active server's address is added to direct bypass rules (avoiding bypass holes for inactive pool nodes). Domain regex entries (`regexp:`) are validated for length, control characters, balanced delimiters, and leading quantifiers in both `routing::validate` and `config_gen::classify_sites`.
* Subscription metadata URLs (`announce_url`, `web_page_url`, `support_url`) are filtered to `http`/`https` only, and `fetch_subscription_with_options` performs a single request on success (falling back to `Happ/1.0` UA only when the primary fetch fails).
* Fragmentation & Multiplexer (`sing-box`): `tunnel.enable_fragmentation` emits `tls.fragment: true` on VLESS/Trojan outbounds; `tunnel.enable_multiplexer` emits `multiplex: { "enabled": true, "protocol": "h2mux", "max_connections": <1..1024> }` on VLESS/Trojan (omitted with a warning when `tunnel.mux.concurrency < 0`). `tunnel.enable_noises` emits a warning because UDP noise injection (`finalmask.udp`) is Xray-specific.

### xray
```json
{
  "log": {"loglevel":"info"},
  "inbounds": [
    {"tag":"socks-in","protocol":"socks","listen":"127.0.0.1","port":10808,"settings":{"udp":true},"sniffing":{"enabled":true,"destOverride":["http","tls","quic"]}},
    {"tag":"http-in","protocol":"http","listen":"127.0.0.1","port":10809},
    {"tag":"tun-in","protocol":"tun","settings":{"name":"prism0","mtu":1500,"gateway":["172.19.0.1/30","fdfe:dcba:9876::1/126"],"autoSystemRoutingTable":["0.0.0.0/0","::/0"],"autoOutboundsInterface":"auto","autoSystemDnsToGateway":true},"sniffing":{"enabled":true,"destOverride":["http","tls","quic"]}}
  ],
  "outbounds": [
    {"tag":"proxy","protocol":"vless","settings":{"address":"h","port":443,"id":"uuid","encryption":"none","level":0},
     "streamSettings":{"network":"xhttp","security":"reality","realitySettings":{"serverName":"","fingerprint":"chrome","publicKey":"","shortId":"","spiderX":""},"xhttpSettings":{"path":"/","host":"","mode":"auto"}}},
    {"tag":"direct","protocol":"freedom"},{"tag":"block","protocol":"blackhole"}
  ],
  "routing": {"domainStrategy":"IPIfNonMatch","rules":[]}
}
```
Network names: `tcp`, `ws` (`wsSettings`), `grpc` (`grpcSettings`), `xhttp` (`xhttpSettings`).
* Xray `26.12+` removed legacy nested outbound arrays (`settings.vnext` for VLESS and `settings.servers` for Trojan) in favor of flat `settings` (`address`, `port`, `id`/`password`, `encryption`, `level`, optional `flow` directly under `settings`). Prism emits flat `settings` natively (compatible with both `26.11.9` and `26.12+`) and automatically migrates legacy `settings.vnext` / `settings.servers` outbounds found in imported `raw_json` subscription configs, defaulting missing/empty VLESS `encryption` to `"none"`, stripping `settings.reverse` from untrusted VLESS outbounds, stripping invalid `flow` fields from Trojan, overwriting `null` keys with migrated values, and warning if multiple `vnext`/`users`/`servers` entries are collapsed to the first entry.
* Xray 26.11.9 `proxy/tun` (`Config` proto) has **no** `address` or `stack` fields: `gateway` carries dual-stack interface CIDR prefixes (`["172.19.0.1/30", "fdfe:dcba:9876::1/126"]`) paired with `autoSystemRoutingTable: ["0.0.0.0/0", "::/0"]` so IPv6 never leaks outside the tunnel. When `preferred_ip_type == "ipv4"`, Prism inserts a high-priority `ip: ["::/0"] → block` rule inside `routing.rules` (after local-bypass rules when enabled) so IPv6 is dropped cleanly inside TUN. `autoOutboundsInterface: "auto"` and `autoSystemDnsToGateway` (included only when `enable_dns_for_tun` is `true`, omitted otherwise) are emitted as configured.
* Prism emits an internal `dns` block and `dns-query -> proxy` rule whenever TUN DNS, FakeIP, `tun2proxy` pairing, Kill Switch, or non-`AsIs` `domainStrategy` is active (including `ProxyOnly` mode) so domain matching never leaks queries to the OS resolver. When `enable_dns_for_tun` is enabled on Xray TUN, Prism guarantees a `"protocol": "dns"` outbound (reusing any existing tag such as `wpn-dns-out` from `raw_json` or appending `dns-out`), and prepends a top-priority index-`0` routing rule (`inboundTag: ["tun-in"]`, `port: "53"`, `network: "tcp,udp"`) ahead of `direct`/`geoip:private` rules so Xray's `172.19.0.2:53` DNS path probe succeeds while port-`443` DoH traffic stays unaffected. Under Kill Switch with `enable_dns_for_tun` disabled, Prism inserts a top-priority `tun-in` port `53,853` `block` rule.
* Prism also inserts `direct` bypass rules for proxy outbound server IP/domain addresses (`full:<domain>` and resolved IP in TUN mode) after the DNS rules so raw TCP latency probes never hairpin back through `proxy`.
* Xray logs warning `This feature "nonIPQuery" and "blockTypes" is deprecated...` only when a provider-supplied `raw_json` config includes a legacy `protocol: "dns"` outbound (e.g. `settings.nonIPQuery: "skip"`); likewise `gRPC transport ... is deprecated` appears only when provider `raw_json` outbounds use `gRPC`. Prism itself does not emit `nonIPQuery`, `blockTypes`, or `gRPC` defaults.
* Fragmentation, Noises & Multiplexer (`xray 26.12+`):
  - Fragmentation (`tunnel.enable_fragmentation`): emits `streamSettings.finalmask.tcp: [{ "type": "fragment", "settings": { "packets", "length", "delay", "maxSplit" } }]` (`packets` supports `"tlshello"` or positive range e.g. `"1-3"`, `length` requires min ≥ 1, `delay`/`maxSplit` allow 0; `maxSplit` omitted when empty).
  - Noises (`tunnel.enable_noises`): emits `streamSettings.finalmask.udp: [{ "type": "noise", "settings": { "reset", "noise": [<item>] } }]` (never deprecated `freedom.settings.noises`), where `<item>` is `{ "rand", "delay" }` or `{ "type": "str"|"base64"|"hex", "packet", "delay" }`.
  - Multiplexer (`tunnel.enable_multiplexer`): Xray `26.12+` ignores top-level `outbounds[].mux` and only supports outbound Multiplex inside `settings.multiplex` on VLESS (not Trojan). Prism emits `settings.multiplex: { "maxInnerConns": <0..1024>, "xudpMaxInnerConns": <0..1024>, "xudpProxyUDP443": "reject"|"allow"|"skip" }`, clamps negative counts to `0` with a warning (omitting `multiplex` when both are `0`), and warns & skips multiplex on Trojan outbounds.
  - Finalmask is applied to `vless`/`trojan` structured outbounds (skipped on `wireguard`). For `raw_json` configs, legacy top-level `mux` is migrated to `settings.multiplex` (or removed with a warning on non-VLESS outbounds), and existing provider `settings.multiplex`, `finalmask.tcp`, and `finalmask.udp` entries (such as Hysteria2 `salamander`) are preserved without overwriting.

### tun2proxy
Companion proxy core listens on `127.0.0.1:<mixed_port>` (automatically protected with ephemeral per-session SOCKS5 credentials when `auth_mode == None` in `Tun2Proxy` mode, reused across hot-swaps and local probes). CLI:
```
tun2proxy-bin --setup --proxy socks5://127.0.0.1:10808 --tun prism0 --dns virtual \
  --bypass <server_ip> --bypass 127.0.0.0/8 --bypass 10.0.0.0/8 --bypass 172.16.0.0/12 --bypass 192.168.0.0/16
```
The server host is resolved at config time; if resolution fails the hostname is passed as-is.
