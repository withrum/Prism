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
- ✅ Two-column `Servers` screen (collapsible subscription cards + traffic/expiry/announce + server rows with flags/icons/ping/chevron; right panel with glass mode dropdown, Liquid Glass Connect orb + live `HH:MM:SS` timer, active node, `Ping Test` button)
- ✅ `Add Configuration` modal (Subscription / URI / Raw JSON + hide settings, encrypted, allow insecure toggles)
- ✅ Full hierarchical `Settings > Subsection` breadcrumbs: Interface, Tunnel (UA, Fragmentation, Multiplexer, Preferred IP, Allow LAN, SOCKS5/HTTP Inbounds, Blocklist, Routing JSON & Per-App), Advanced (DNS, Sniffing, Startup, System Proxy, Exclusions, Excluded Routes, TUN), Subscriptions (disallow duplicates, auto-update), Ping, Cores & Updates, Logs (level), Reset (with confirmations), About (versions, HWID, OS, licenses)
- ✅ Pre-bundled official Linux x64 sidecars in `src-tauri/binaries/` (`sing-box 1.14.10`, `Xray 26.11.9`, `tun2proxy 0.8.10`), registered under `bundle.externalBin`, excluded via `.gitignore`
- ✅ Reproducible fetch scripts: `scripts/fetch-cores.sh` & `scripts/fetch-cores.ps1` (Linux x64 + Windows x64 + `wintun.dll`)
- ✅ Optional in-app GitHub Release updater (`src-tauri/src/cores.rs`) with download progress events + Linux `pkexec setcap` helper
- ✅ Verification: `tsc --noEmit`, `vite build`, `cargo test` (36/36 passed including bundled sidecar auto-detection), `cargo build` (0 warnings)

## Phase 2
- ⬜ Privileged helper (polkit action on Linux, Windows service) instead of `setcap` / UAC
- ⬜ OS system-proxy integration for Proxy mode (currently stored as setting)
- ⬜ GeoIP / GeoSite `.dat` asset updater for xray
- ⬜ Windows sidecar bundling & NSIS/MSI + Linux AppImage/deb/rpm installers

## Phase 3
- ⬜ Kill-switch, DNS leak protection toggles
- ⬜ Per-subscription routing override, QR import, full Russian/English i18n dictionary
