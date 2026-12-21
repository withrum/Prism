# ROADMAP.md

Legend: ✅ done · 🟡 partial · ⬜ pending

## Phase 1 — MVP (first pass)
- ✅ Docs: ARCHITECTURE, DESIGN, PROTOCOLS_AND_CORES, ROUTING, ROADMAP
- ✅ Tauri 2 + React + TS + Tailwind scaffold (with Prism PNG/ICO icon set and capabilities)
- ✅ Parsers: vless (reality; tcp/xhttp/grpc/ws), hysteria2, trojan, wg/awg (+INI)
- ✅ Subscription fetcher (Base64 / raw, headers, directives, embedded routing, loopback proxy bypass, announce, User-Agent presets, per-subscription insecure toggle)
- ✅ Concurrent real pinger (TCP, ICMP, via Proxy GET/HEAD, concurrency cap, double mode, sorting)
- ✅ Config generators: sing-box (1.11+/1.12+) / xray (xhttp + TUN) / tun2proxy (paired local proxy CLI) with Inbounds, Fragmentation, Multiplexer, LAN bind, Blocklist, DNS/TUN presets, log level
- ✅ Core manager (bundled sidecar + downloaded + custom + PATH discovery, privilege detection, spawn, exit monitor, logs, orphan cleanup, Clash API & `/proc/net/dev` traffic polling, HWID/About, Linux autostart)
- ✅ Auto-update scheduler (Off, 15 min–24 h)
- ✅ Happ-style system tray (privacy toggle, status line, connect/disconnect, server submenu with pings, transport mode + core selector, clipboard import, routing toggle, show window, quit)
- ✅ Verification (initial MVP): `tsc --noEmit`, `vite build`, `cargo test` (33/33), `cargo build`

## Phase 1.5 — Happ-Style UI Overhaul, Opacity Fix & Pre-Bundled Cores
- ✅ High-contrast opacity fix in `DESIGN.md` & `index.css` (window `rgba(14,15,20,0.86)` / fallback `0.96`; content cards `0.94`, rows `0.92`, editors/logs `0.96`; glass strictly on floating chrome)
- ✅ Collapsible left glass sidebar (`64px` / `212px`: `+ Add`, `Servers`, `Settings`, `Statistics`, `Logs`, bottom-pinned `About`)
- ✅ Two-column `Servers` screen (collapsible subscription cards + traffic/expiry/announce + server rows with flags/icons/ping/chevron; right panel with mode dropdown, Connect hero control + live `HH:MM:SS` timer, active node, `Ping Test` button)
- ✅ `Add Configuration` modal (Subscription / URI / Raw JSON + hide settings, encrypted, allow insecure toggles)
- ✅ Full hierarchical `Settings > Subsection` breadcrumbs: Interface, Tunnel (UA, Fragmentation, Multiplexer, Preferred IP, Allow LAN, SOCKS5/HTTP Inbounds, Blocklist, Routing JSON & Per-App), Advanced (DNS, Sniffing, Startup, System Proxy, Exclusions, Excluded Routes, TUN), Subscriptions (disallow duplicates, auto-update), Ping, Cores & Updates, Logs (level), Reset (with confirmations), About (versions, HWID, OS, licenses)
- ✅ Pre-bundled official Linux x64 sidecars in `src-tauri/binaries/` (`sing-box 1.14.10`, `Xray 26.11.9`, `tun2proxy 0.8.10`), registered under `bundle.externalBin`, excluded via `.gitignore`
- ✅ Reproducible fetch scripts: `scripts/fetch-cores.sh` & `scripts/fetch-cores.ps1` (Linux x64 + Windows x64 + `wintun.dll`)
- ✅ Optional in-app GitHub Release updater (`src-tauri/src/cores.rs`) with download progress events + Linux `pkexec setcap` helper
- ✅ Verification: `tsc --noEmit`, `vite build`, `cargo test` (36/36 passed including bundled sidecar auto-detection), `cargo build` (0 warnings)

## Phase 1.8 — Stabilization, Multi-Theme Engine, Localization & UI Scale
- ✅ `sing-box 1.14.10` schema fixes (`route.default_domain_resolver: "local"`, neutral `type: "local"` instead of `223.5.5.5`, `dns.servers[].type: "hosts"` instead of removed `"predefined"`, no `ENABLE_DEPRECATED_*` env hacks) — validated via live `sing-box check --disable-color -c`
- ✅ Transparent `VLESS XHTTP` auto-routing (`resolve_effective_backend` never spawns `sing-box` on `XHTTP`; routes to `xray` with effective-core badge + synced Config Preview)
- ✅ `xray 26.11.9` exit `23` root cause fixed: `geoip.dat` & `geosite.dat` bundled in `src-tauri/binaries/` (`bundle.resources` + `fetch-cores.{sh,ps1}` + in-app updater), `XRAY_LOCATION_ASSET` passed, graceful expansion/omission when `.dat` files are absent, `streamSettings.finalmask.tcp` fragment, live `xray run -test -config` checks with and without `.dat`
- ✅ Ordered `tun2proxy 0.8.10` paired lifecycle (port conflict check, spawn paired proxy with immediate `stdout`+`stderr` capture, `wait_for_port_or_exit()` before `tun2proxy`, bidirectional cleanup, `--verbosity`, `--exit-on-fatal-error`, `--ipv6-enabled`)
- ✅ Exact-path Linux `getcap` / `pkexec setcap` targeting and pre-flight `CAP_NET_ADMIN` check with `Grant TUN Access` UI prompt
- ✅ Flexible Happ routing parser (`RouteOrder` string `"block-proxy-direct"` or array, delimited string lists, bool strings, null handling)
- ✅ Mutex-serialized atomic `state.json` persistence (unique `<pid>.<seq>.tmp`, `create_dir_all`, `sync_all`) + debounced frontend saves + deduplicated toast count badge
- ✅ UI scroll-lock fix (`min-h-0`, `shrink-0`, `grid-rows-[minmax(0,1fr)]`), wrapped error banners, ANSI escape stripping in Rust, StrictMode-safe event listeners (zero duplicate logs)
- ✅ Honest pinger (`ping_method` tracking + visible TCP fallback note for `Proxy GET`/`HEAD` without an active tunnel)
- ✅ Complete EN/RU localization (`src/i18n/{en,ru}.ts` strict key parity, live `document.documentElement.lang` sync, live Rust system tray rebuild)
- ✅ Real `rem`-based `UI Scale` (`85%`–`150%` + `Ctrl + = / - / 0` + `Ctrl + Wheel`)
- ✅ Multi-theme CSS token foundation, dynamic palette generator, visual Theme Picker, GPU-only aurora backdrop, `<MotionConfig reducedMotion="user">`, and Light-mode contrast audit (subsequently streamlined to 4 themes in Phase 2.0)
- ✅ Verification: `cargo test` (42/42 passed), `cargo build` (succeeded), `cargo clippy` (0 errors, 11 minor style warnings), `npx tsc --noEmit && npm run build` (0 errors), zero orphan core processes, `src-tauri/binaries/*` gitignored

## Phase 1.9 — Zero Repeated Linux Polkit Prompts & Hot Server Switching
- ✅ Audited all privileged and DNS calls across `src-tauri/src/` and bundled core binaries (`xray 26.11.9` `tun_system_dns.go` calls `resolvectl` → `org.freedesktop.resolve1.*` `auth_admin_keep` actions; `sing-box` uses netlink + `auto_route` + `hijack-dns`; `tun2proxy` uses `rtnetlink` + `setup_resolv_conf`)
- ✅ Dev capability persistence: debug builds resolve `src-tauri/binaries/*` before `target/debug/` so `setcap` survives `cargo build` / `tauri dev` rebuilds
- ✅ Serialized `PKEXEC_LOCK` + `getcap` pre-checks + one-time batched `setup_linux_privileges` (`setcap` + narrowly scoped `/etc/polkit-1/rules.d/49-prism-vpn.rules` + world-readable `/etc/polkit-1/prism-vpn.meta` + `remove_linux_polkit_rule`)
- ✅ `xray.rs` honors `advanced.enable_dns_for_tun` via `tun-in.settings.autoSystemDnsToGateway`
- ✅ Hot server switching without tearing down `prism0`/DNS: `tun2proxy` swaps only unprivileged `PairedProxy` (pre-bypassing server IPs up to 96 entries + `/proc/net/dev` stats continuity); standalone `sing-box` switches selector `"proxy"` via `clash_api` `PUT /proxies/proxy` (up to 100 poolable non-XHTTP nodes)
- ✅ One-time Linux setup UI card in `Settings > Cores & Updates`, action button in `ServersView`, and full EN/RU translations
- ✅ Verification: `cargo test` (49/49 passed, including live `sing-box` `clash_api` hot-switch & `tun2proxy` paired-proxy hot-swap tests), `cargo build`, `cargo clippy` (0 errors, 11 pre-existing style warnings), `npx tsc --noEmit && npm run build`, zero orphan core processes

## Phase 2.0 — Material 3 Expressive & Liquid Fluid Design System
- ✅ Removed legacy single-theme refraction/glass assets and migrated persisted legacy settings to `"material3"` in Rust (`models.rs`, `storage.rs`, `commands.rs`, unit test `legacy_liquid_glass_migrates_to_material3`)
- ✅ Shipped 4 cohesive themes (`material3` Dark/Light default + `liquid-fluid` Dark/Light) with full WCAG-balanced dynamic tonal palette (`--primary*`, `--secondary*`, `--tertiary*`, `--surface-container-*`, `--outline*`, `--success*`, `--warning*`, `--error*`)
- ✅ Built deterministic parametric SVG shape library (`src/components/ui/ExpressiveShape.tsx`, `K = 144`, coords in `[5, 95]`, `r ∈ [29, 44]`, 10 morph-compatible shapes), automated verifier (`npm run verify:shapes`), `<ExpressiveLoader />`, `<WavyProgress />`, and `<ExpressiveShapeBadge />`
- ✅ Replaced Connect button with locked 1:1 single-geometry `<ConnectHeroButton />` (identical `d` path for halo, fill, inner sheen, press ripple, and stroke; zero ring mismatch)
- ✅ Added theme-aware Spatial vs Effects spring tokens (`src/lib/motion.ts`), `layoutId` sliding indicators across Sidebar / Dark-Light / Sort / Interval / Ping / Log / Per-App controls, M3 Expressive segmented grouped lists (`.m3-group-list` / `.m3-group-item`), connected button groups (`.m3-connected-group`), Light-mode switch contrast fixes, and `tabular-nums` on timers/pings/speeds/quotas/timestamps
- ✅ Audited Linux `DNS over TLS` polkit prompt (`sing-box 1.14` `sing-tun` calls `resolvectl dnsovertls <iface> no` when `strict_route: true`; Prism itself never toggles DoT) and added `org.freedesktop.resolve1.set-dns-over-tls` to `49-prism-vpn.rules` (v2)

## Phase 2.1 — Xray JSON-Array Subscriptions
- ✅ Added `src-tauri/src/parser/json_config.rs` supporting Happ/Xray JSON arrays (`[{...}]`), single config objects, wrapper objects (`servers`/`configs`/`proxies`), mixed JSON-lines + URIs, Base64-encoded JSON payloads, and UTF-8 BOM stripping — detected before `://` URI splitting
- ✅ Extended `ServerNode` with backwards-compatible `#[serde(default)] pub raw_json: Option<String>` and ` / JSON` protocol badge
- ✅ Preserved provider `outbounds` (`xhttpSettings.extra`, `finalmask`, custom proxy tag) and `dns` in `config_gen::xray::generate_from_raw_json` while overwriting `inbounds`, `log.loglevel`, `stats`/`policy.system`, and Prism routing rules (with safe missing-`.dat` sanitization)
- ✅ Transparently routed `raw_json` nodes away from `sing-box` to `xray` (`resolve_effective_backend`, `tun2proxy::paired_proxy_backend`, `singbox::can_include_in_selector_pool`, `ServersView` preview)
- ✅ Added structured concise subscription errors (`[sub:html]`, `[sub:invalid_json]`, `[sub:no_servers]`, `[sub:empty]`) and EN/RU localization via `src/lib/errors.ts`
- ✅ Added Rust unit & live `xray run -test -config` tests covering plain/Base64 JSON arrays, HTML rejection, truncated malformed JSON, mixed lines, `raw_json` preservation, and legacy `ServerNode` deserialization
- ✅ Fixed Xray 26.11.9 native `proxy/tun` schema (`gateway` CIDR prefix(es), `autoSystemRoutingTable`, `autoOutboundsInterface: "auto"`, removed ignored `address`/`stack` keys and bare `172.19.0.2` crash) with strict CIDR unit tests (`xray_tun_inbounds_use_valid_cidrs_and_schema`)
- ✅ Fixed Xray 26.11.9 `no DNS path at 172.19.0.2:53` error: reuses existing `"protocol": "dns"` outbound (or creates `"dns-out"`), prepends index-`0` `tun-in` port-`53` `tcp,udp` routing rule ahead of `direct`/`geoip:private`, adds default DoH `dns` block when missing, and omits `autoSystemDnsToGateway` when `enable_dns_for_tun` is `false`
- ✅ Fixed Xray `balancer wpn-smart-main not found` (`exit status: 23`): `generate_from_raw_json` preserves `routing.balancers`, validates `balancerTag` in `dns_q` rules, and routes `dns-query`, proxy-bucket, and catch-all rules via `RouteTarget::Balancer`
- ✅ Fixed Hysteria2 JSON empty-password bug (`authentication failed, status code: 404`): `json_config.rs` extracts `streamSettings.hysteriaSettings.auth` (and `finalmask.udp` `salamander` obfs), `storage.rs` auto-repairs legacy empty-`auth` Hysteria2 JSON nodes on load, and dual-core routing keeps Hysteria2 JSON on `sing-box` while preserving native Xray `raw_json` support
- ✅ Fixed `sing-box 1.14` remote `geosite-private.srs` fatal error and deprecated `download_detour` warning: expands `geosite:private` inline (`domain`/`domain_suffix`) and switches remaining remote rule-sets to `"http_client": { "detour": "proxy" }`
- ✅ Verification: `cargo test` (62/62 passed, including live `sing-box check` / `xray run -test -config` for `routing.balancers`, dual-core Hysteria2 JSON, inline `geosite:private`, `http_client`, and legacy empty-`auth` auto-repair), `cargo build`, `npx tsc --noEmit && npm run build`

## Phase 2
- ⬜ Privileged helper (polkit action on Linux, Windows service) instead of `setcap` / UAC
- ⬜ OS system-proxy integration for Proxy mode (currently stored as setting)
- ⬜ Windows sidecar bundling (`wintun.dll` + `.exe` cores) & NSIS/MSI + Linux AppImage/deb/rpm installers

## Phase 3
- ⬜ Kill-switch, DNS leak protection toggles
- ⬜ Per-subscription routing override, QR import
