# ARCHITECTURE.md — Prism System Design

Prism is a Tauri 2.0 desktop VPN client (Windows + Linux). It does **not** implement tunnelling itself: it parses
real server links/subscriptions, generates real configs and supervises third‑party **core binaries** (`sing-box`,
`xray`, `tun2proxy`) as child processes ("sidecars").

## 1. Process Model

```text
┌────────────────────────── Prism (single Tauri process) ───────────────────────────┐
│  WebView (React/TS/Tailwind/Zustand)  ◄── IPC commands / events ──►  Rust core    │
│                                                                      │            │
│   tray (native menu) ◄────────── same AppState (Arc<Mutex>) ─────────┤            │
│                                                                      ▼            │
│                                      core_manager ── spawn/supervise ──► sing-box │
│                                                                         ► xray    │
│                                                                         ► tun2proxy│
└────────────────────────────────────────────────────────────────────────────────────┘
```

* UI never touches the network cores directly. Every action is a `#[tauri::command]`.
* WebView enforces a strict Content Security Policy in `src-tauri/tauri.conf.json` (`default-src 'self'`, `script-src 'self'`, `style-src 'self' 'unsafe-inline'`, `font-src 'self' data:`, `img-src 'self' asset: http://asset.localhost data: blob:`, `connect-src 'self' ipc: http://ipc.localhost`, `object-src 'none'`, `base-uri 'self'`, `frame-ancestors 'none'`).
* Rust is the single source of truth. After any mutation Rust emits `state-changed` with a full
  `AppStateSnapshot`; the Zustand store replaces its snapshot. High-frequency data (traffic, logs, pings) has its own event.

## 2. Rust Module Layout (`src-tauri/src`)

| Module | Responsibility |
|---|---|
| `models` | Serde data model (servers, subscriptions, routing profile, settings, telemetry, snapshot). |
| `storage` | Mutex-serialized atomic `state.json` persistence (`ensure_private_dir` `0o700`, unique `state.json.<pid>.<seq>.tmp` written with `0o600`, `flush` + `sync_all`, `rename`), legacy theme migration, `ui_scale` clamp (`85..=150`), `core.pid` (`0o600`) helpers. |
| `parser/{vless,hysteria2,trojan,wireguard}` | URI / INI parsers → `ServerNode`. `parser::parse_text_payload` handles Base64, URI lists, INI, `#` directives, `happ://routing` lines. |
| `subscription` | Real HTTP fetcher (reqwest/rustls), HWID device headers (`x-hwid`, `x-device-os`, `x-ver-os`, `x-device-model`), sanitized `[sub:http]` errors, header + body-directive extraction, embedded routing. |
| `hwid` | Deterministic salted SHA-256 HWID generation (`prism-hwid-v1:<raw>`, 32 lowercase hex chars), OS machine ID reader (Linux `/etc/machine-id`, Windows `winreg` `MachineGuid`, persisted UUID v4 fallback), ASCII-sanitized device metadata headers. |
| `pinger` | Real concurrent latency probe (`TCP`, `ICMP`, `via Proxy GET`, `via Proxy HEAD`) with honest `ping_method` reporting and visible TCP fallback when no tunnel is active. |
| `diagnostics` | On-demand Service & Leak Check: external IPv4/IPv6 + geo lookup with fallbacks, DNS leak probe (`bash.ws`), parallel availability checks for popular services and custom domains, reusing `pinger` HTTP/SOCKS5 relay or TUN/direct transport. |
| `routing` | Happ routing JSON parsing/validation with flexible serde deserializers (`RouteOrder` array or `"block-proxy-direct"` string, delimited lists, bool strings, nulls), installed-app discovery. |
| `config_gen/{singbox,xray,tun2proxy}` | Pure config/CLI generators plus `resolve_effective_backend` (auto-routes `XHTTP` away from `sing-box` to `xray`) and `find_xray_asset_dir` (`geoip.dat`/`geosite.dat` discovery). |
| `core_manager` | Binary discovery (custom + downloaded + dev/prod sidecars + PATH; bundled-only when Windows elevated), exact-path Linux `CAP_NET_ADMIN` pre-flight check, TCP port conflict check, ordered paired startup (`xray` TCP-ready before `tun2proxy`), CLI password redaction, ANSI stripping, immediate `stdout`+`stderr` capture, bidirectional cleanup, orphan cleanup (`tasklist` image check on Windows), traffic polling, HWID/About info. |
| `cores` | Optional in-app GitHub release downloader/updater (HTTPS-only, 120 MB archive / 150 MB extracted limits, SHA-256 verification via GitHub `digest` or sidecar `.dgst`/checksum files, `.tar.gz`/`.zip` extraction, `geoip.dat`/`geosite.dat` extraction, `chmod 0700`, progress events) + Linux `pkexec setcap` helper refusing `custom` paths and symlinks. |
| `scheduler` | Subscription auto-update loop (Off / 15 min … 24 h). |
| `tray` | Happ-style native tray menu in EN/RU, rebuilt live on state or language change. |
| `commands` | IPC surface. |

## 3. IPC Contract

### Commands
`get_state_snapshot`, `import_from_text`, `import_from_clipboard`, `add_subscription`, `update_subscription`,
`set_subscription_hwid_override`, `delete_subscription`, `refresh_subscription`, `refresh_all_subscriptions`, `delete_server`, `select_server`,
`ping_server`, `ping_all_servers`, `connect_vpn`, `disconnect_vpn`, `update_settings`, `save_routing_profile`,
`delete_routing_profile`, `select_routing_profile`, `validate_routing_json`, `discover_installed_apps`,
`preview_core_config`, `detect_cores`, `download_core`, `grant_tun_privilege`, `setup_linux_privileges`, `remove_linux_polkit_rule`, `get_about_info`,
`regenerate_hwid`, `reset_hwid`, `reset_user_data`, `reset_settings`, `reset_tun_config`, `restart_background_service`,
`regenerate_inbound_credentials`, `get_core_logs`, `clear_core_logs`, `run_network_diagnostics`, `check_service_availability`, `quit_app`.

### Events (Rust → UI)
| Event | Payload |
|---|---|
| `state-changed` | `AppStateSnapshot` |
| `ping-result` | `{ id, ping_ms, ping_error, ping_method }` (live, one per server as it finishes) |
| `traffic-tick` | `TrafficTick { up_bps, down_bps, total_up, total_down, timestamp_ms }` |
| `core-log` | `LogEntry` |
| `core-download-progress` | `CoreDownloadProgress { backend, stage, downloaded_bytes, total_bytes, percent, version, message }` |
| `toast` | `{ level, message }` |

## 4. Pre-Bundled Sidecars & Core Process Lifecycle

Prism ships **ready to run out of the box** with real core binaries pre-bundled via Tauri `bundle.externalBin`
(`src-tauri/binaries/`):
* `sing-box-x86_64-unknown-linux-gnu` / `sing-box-x86_64-pc-windows-msvc.exe`
* `xray-x86_64-unknown-linux-gnu` / `xray-x86_64-pc-windows-msvc.exe`
* `tun2proxy-x86_64-unknown-linux-gnu` / `tun2proxy-x86_64-pc-windows-msvc.exe`
* `wintun.dll` (Windows x64)
* `geoip.dat` and `geosite.dat` (Xray geo-assets, extracted from `Xray-*.zip` and listed in `bundle.resources`)

Binaries and `.dat` assets are excluded from Git (`.gitignore`: `src-tauri/binaries/*`). `scripts/ensure-cores.mjs` runs automatically via Tauri `beforeDevCommand` / `beforeBuildCommand` (`npm run ensure-cores`) and downloads missing assets for the host OS (`linux/x64`, `win32/x64`). You can also fetch or refresh them manually:
* Automatic check / forced refresh: `npm run ensure-cores` / `npm run fetch-cores` (skip with `PRISM_SKIP_CORE_FETCH=1`)
* Linux / macOS: `./scripts/fetch-cores.sh --target linux|windows|all`
* Windows PowerShell: `./scripts/fetch-cores.ps1`

`src-tauri/tauri.conf.json` declares `"externalBin": ["binaries/sing-box", "binaries/xray", "binaries/tun2proxy"]` and `"resources": ["binaries/geoip.dat", "binaries/geosite.dat"]`.

### Core Schema & Asset Notes
* **`sing-box 1.14`:** Always emits `route.default_domain_resolver: "local"`, neutral `{"tag":"local","type":"local"}` (legacy `223.5.5.5` default ignored), and `dns.servers[].type: "hosts"` instead of removed `"predefined"`. No `ENABLE_DEPRECATED_*` environment overrides are used.
* **`VLESS XHTTP` auto-routing:** `resolve_effective_backend()` never spawns upstream `sing-box` on `XHTTP` nodes; it transparently routes to `xray` and reports `effective_backend` + `auto_fallback_reason` in both `ConnectionInfo` and `GeneratedConfigPreview`.
* **`xray 26.11`:** Uses `streamSettings.finalmask.tcp` for fragmentation. `find_xray_asset_dir()` searches `<app_data>/cores`, `<xray_bin parent>`, `<exe_dir>/binaries`, `<exe_dir>`, Linux package dirs (`/opt/prism/binaries`, `/usr/lib/Prism/binaries`, `/usr/lib64/Prism/binaries`, `/usr/share/prism/binaries`), and `<CARGO_MANIFEST_DIR>/binaries`, passing `XRAY_LOCATION_ASSET` when found. If `geoip.dat`/`geosite.dat` are absent, `xray.rs` expands `geoip:private` to literal private CIDRs and omits non-private `geoip:*`/`geosite:*` tags with a warning rather than crashing with exit code `23`.
* **`tun2proxy 0.8`:** Always passes `--verbosity`, `--exit-on-fatal-error`, `--ipv6-enabled` (so host IPv6 routes are always captured into TUN instead of leaking via the physical interface), validated IP/CIDR `--bypass` entries, and percent-encoded SOCKS5 auth credentials (masked as `***` in logs and privacy-mode previews).
* **Supply-chain integrity (`cores.rs`, `scripts/fetch-cores.*`):** Downloads enforce HTTPS-only redirects, a 120 MB archive limit, a 150 MB per-file extraction limit (blocking zip-bombs), and SHA-256 verification via GitHub Releases API `digest` or sidecar `.dgst`/checksum files. `fetch-cores.sh` and `fetch-cores.ps1` verify SHA-256 for every core archive plus the pinned official checksum for `wintun-0.14.1.zip` (`07c256185d6ee3652e09fa55c0b673e2624b565e02c4b9091c79ca7d2f24ef51`).

1. **Discovery** (`resolve_binary_with_source` with `source` tag):
   1. Custom path override from settings → `"custom"`
   2. `<app_data>/cores/<bin>[.exe]` (in-app updated binary) → `"downloaded"`
   3. **Debug builds (`cfg(debug_assertions)`):** `<CARGO_MANIFEST_DIR>/binaries/<bin>-<target_triple>[.exe]` FIRST so `setcap` extended attributes persist across `cargo build` / `tauri dev` rebuilds instead of getting wiped in `target/debug/` → `"bundled"`
   4. `<exe_dir>/<bin>[.exe]` / `<exe_dir>/<bin>-<target_triple>[.exe]` / `<exe_dir>/cores/<bin>[.exe]` (production bundle & dev fallback) → `"bundled"`
   5. **Release builds (`cfg(not(debug_assertions))`):** `<CARGO_MANIFEST_DIR>/binaries/` fallback if missing next to exe → `"bundled"`
   6. `$PATH` (`which`) → `"system"`
   The in-app downloader (`cores.rs`) in *Settings → Cores* installs/updates into `<app_data>/cores/` (`0o700` dir, `0o700` binary permissions on Unix) without replacing read-only bundle files. When running elevated on Windows (Administrator), `resolve_binary_with_source` restricts resolution strictly to `bundled` sidecars next to `current_exe()`, ignoring `%APPDATA%` `downloaded`, `custom`, and `$PATH` entries to prevent UAC/LPE hijacking.
2. **Orphan cleanup**: PIDs of children are written to `<app_data>/core.pid` (`pid:exe_name` lines, `0o600`). On
   startup `cleanup_orphaned_processes` kills those PIDs only if `/proc/<pid>/exe` (Linux) or `tasklist /FI "PID eq <pid>" /FO CSV /NH` image name (Windows)
   still matches the expected core binary, then deletes the file.
3. **Start**:
   - Check Linux `CAP_NET_ADMIN` (or euid 0) on the **exact resolved executable path** before spawning any TUN-mode binary (`needs_tun_privilege` surfaces a `Grant TUN Access` action).
   - Check for local SOCKS/HTTP port conflicts before spawning.
   - Generate configs into `<app_data>/runtime/` for the effective backend, attach ANSI-stripping `stdout` **and** `stderr` readers immediately (keeping a startup tail buffer for exit error messages), and spawn with `PR_SET_PDEATHSIG(SIGTERM)` on Linux.
   - In `tun2proxy` mode, spawn the paired local proxy core first (`xray` or `sing-box`) and run `wait_for_port_or_exit()` polling both process liveness and TCP readiness on `127.0.0.1:<socks_port>`; abort immediately with captured logs if the proxy exits early instead of launching `tun2proxy`.
4. **Logs**: ANSI CSI/OSC sequences are stripped in Rust before pushing each line to the 500-line ring buffer and emitting `core-log`. The frontend uses StrictMode-safe listener lifecycle (`initGeneration` + `activeUnlisteners`) and log deduplication to prevent duplicate lines.
5. **Hot Server Switching & Pre-Bypass DNS Hygiene:**
   - **`tun2proxy` + paired proxy (`sing-box`/`xray`):** On initial TUN connect Prism pre-bypasses the **active** server's resolved IP(s) plus already-literal IP addresses from inactive servers (never resolving inactive server domains via plaintext system DNS before tunnel startup, up to 96 non-private entries). When switching servers with identical TUN/proxy settings and an already-bypassed IP, Prism kills and respawns **only** the unprivileged `PairedProxy` process on `127.0.0.1:<socks_port>`, keeping `tun2proxy` (`prism0`, routes, virtual DNS) and the `/proc/net/dev` traffic poller alive with zero polkit prompts. If the target resolves to a brand-new IP not yet bypassed, it falls back cleanly to a full reconnect.
   - **Standalone `sing-box`:** Bundles up to 100 poolable non-XHTTP nodes into a `"type": "selector", "tag": "proxy"` outbound (`interrupt_exist_connections: true`) and hot-switches via `clash_api` `PUT /proxies/proxy` + best-effort `DELETE /connections`, keeping the same `sing-box` PID and `prism0` interface alive.
   - **LAN Proxy Safety:** Enabling `tunnel.allow_lan` automatically upgrades `InboundAuthMode::None` (or incomplete `Custom`) SOCKS5/HTTP inbounds to `InboundAuthMode::Auto` with a generated random password.
   - **Secret Redaction:** `core_manager::redact_cli_args` masks credentials in `socks5://user:pass@host:port` before logging; `preview_core_config` additionally redacts JSON secret fields (`password`, `secret`, `private_key`, `uuid`, etc.) when `privacy_mode` is enabled.
6. **Supervision**: a task `wait()`s on each child; unexpected exit of either process in a paired session stops the sibling process cleanly (`kill_spawned`) and transitions status to `Error`.
7. **Stats**: standalone `sing-box` (and `tun2proxy` Proxy Only with `sing-box`) → Clash API `GET /traffic` stream (secret bearer). `tun2proxy` TUN mode on Linux always polls `/proc/net/dev` of `prism0` so metrics survive paired proxy hot-swaps between `sing-box` and `xray`.
8. **Stop**: `SIGTERM` (Linux) / `taskkill`-equivalent (Windows) → wait 2–3 s → `SIGKILL`. PID file cleared, traffic reset.
9. **Quit**: tray `Quit` / `quit_app` stops cores first. `CloseRequested` hides to tray while connected.

## 5. Privilege Escalation

TUN creation needs `CAP_NET_ADMIN`.

### Linux
* **Two separate privilege mechanisms:**
  1. Minimal `cap_net_admin+ep` via `setcap` for creating `prism0` and editing netlink routes (`cap_net_bind_service` and `cap_net_raw` are omitted because all Prism inbounds use ports `>= 1024`). Automatic `pkexec setcap` strictly **refuses** `source == "custom"` overrides and symbolic links, and canonicalizes every target path via `fs::canonicalize` before invoking `setcap`.
  2. `systemd-resolved` D-Bus polkit authorization for **both** TUN engines:
     - **Xray TUN** (`proxy/tun/tun_system_dns.go`) calls `resolvectl dns`, `resolvectl domain`, `resolvectl default-route`, and `resolvectl revert`.
     - **`sing-box 1.14` TUN** (`sing-tun` `NativeTun.setSearchDomainForSystemdResolved`) calls `resolvectl dnsovertls <iface> no` whenever `auto_route: true` and `strict_route: true` (to prevent `systemd-resolved` from bypassing `hijack-dns` on port 853). Selecting the `Minimal` TUN preset sets `strict_route: false`, skipping that call. Prism's own code and generated configs **never** toggle system DNS-over-TLS (`org.freedesktop.resolve1.set-dns-over-tls`), and neither `xray` nor `tun2proxy` emits `dnsovertls`.
     - Each command hits a distinct `auth_admin_keep` action ID that `CAP_NET_ADMIN` does **not** bypass.
  *(Note: `tun2proxy` uses `rtnetlink` + `tproxy_config::linux::setup_resolv_conf`, not `resolvectl`.)*
* **One-Time Batched Setup (`cores.rs`):** *Settings → Cores & Updates* provides a single **Run One-Time Setup** button (`setup_linux_privileges`) serialized behind `PKEXEC_LOCK`. It checks `getcap` on every binary first (skipping cores that already have `CAP_NET_ADMIN` and skipping `pkexec` altogether if everything is ready), refuses `custom` paths and symlinks, then runs **one** `pkexec sh -c` script that:
  - Applies `setcap 'cap_net_admin+ep'` to missing canonicalized core binaries (in dev mode pointing directly at `src-tauri/binaries/*` so caps survive rebuilds).
  - Atomically installs a narrowly scoped polkit rule (v2) at `/etc/polkit-1/rules.d/49-prism-vpn.rules` granting **only** these 6 `org.freedesktop.resolve1.*` actions to `subject.local && subject.active && subject.user === "<current_user>"`:
    - `org.freedesktop.resolve1.set-dns-servers`
    - `org.freedesktop.resolve1.set-domains`
    - `org.freedesktop.resolve1.set-default-route`
    - `org.freedesktop.resolve1.set-dns-over-tls`
    - `org.freedesktop.resolve1.revert`
    - `org.freedesktop.resolve1.flush-caches`
    plus a world-readable marker `/etc/polkit-1/prism-vpn.meta` (`version=2`, `0644` inside `0755` `/etc/polkit-1/`) since `rules.d/` is `0750` on Arch/Fedora.
  - Cross-checks both `set-dns-servers` and `set-dns-over-tls` non-interactively via `pkcheck` (without `--allow-user-interaction`). A **Remove DNS Rule** button (`remove_linux_polkit_rule`) reverts the rule cleanly.
* `xray.rs` also sets `tun-in.settings.autoSystemDnsToGateway` from `advanced.enable_dns_for_tun`, so turning off "Enable DNS for TUN" stops Xray from invoking `resolvectl` altogether.
* `grant_tun_capability` also checks `getcap` before and after acquiring `PKEXEC_LOCK` so `pkexec` is never invoked twice or concurrently.
* `Proxy Only` mode never needs privileges.
* Alternative: run Prism as root (`geteuid()==0`) — detected automatically.

### Windows
* `wintun.dll` must sit next to `sing-box.exe`/`xray.exe`/`tun2proxy.exe` (Prism checks presence).
* TUN modes require an elevated process (UAC). Prism detects elevation via `net session` exit code; if not elevated
  it reports the requirement in the UI. A privileged helper service is a Phase 2 item.
* `Proxy Only` runs unprivileged.

## 6. Persistence
`<app_data_dir>/state.json` (servers, subscriptions, routing profiles, settings). Prism enforces private permissions on Unix (`0o700` on `<app_data_dir>`, `runtime/`, and `cores/`; `0o600` on `state.json`, `core.pid`, `device-id`, and generated runtime core configs, tightening existing files on load). Mutex-serialized (`STATE_WRITE_LOCK`) atomic write: `ensure_private_dir`, write to unique `state.json.<pid>.<seq>.tmp` (`0o600`), `flush` + `sync_all`, `rename`. The frontend applies `UI Scale`, theme, mode, accent, and language optimistically and debounces `update_settings` IPC writes (`250ms`) with coalescing; identical active error toasts deduplicate with a count badge. Runtime state (connection, traffic, logs) is memory only.

## 7. Window & Theme System
See `DESIGN.md`. Frameless transparent window (`decorations: false`, `transparent: true`, `shadow: false`) with an explicit `RGBA(0, 0, 0, 0)` WebView background on Windows 10/11 (WebView2) and Linux (compositor transparency) so custom CSS `border-radius` corners never show rectangular DWM Mica/Acrylic artifacts; no `window-vibrancy` DWM backdrop is applied. Linux also supports a solid fallback. Two active theme families ship across Dark & Light modes:
`material3` (Material 3 Expressive, default, solid tonal layering + dynamic seed palette + parametric morphable SVG shapes)
and `liquid-fluid` (GPU-only drifting aurora backdrop behind high-contrast translucent surfaces). Legacy `"dark"` and
`"liquid-glass"` persisted themes migrate automatically to `"material3"` in `storage.rs`.
