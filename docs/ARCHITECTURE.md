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
* Rust is the single source of truth. After any mutation Rust emits `state-changed` with a full
  `AppStateSnapshot`; the Zustand store replaces its snapshot. High-frequency data (traffic, logs, pings) has its own event.

## 2. Rust Module Layout (`src-tauri/src`)

| Module | Responsibility |
|---|---|
| `models` | Serde data model (servers, subscriptions, routing profile, settings, telemetry, snapshot). |
| `storage` | Atomic `state.json` persistence (write tmp → rename), `core.pid` helpers. |
| `parser/{vless,hysteria2,trojan,wireguard}` | URI / INI parsers → `ServerNode`. `parser::parse_text_payload` handles Base64, URI lists, INI, `#` directives, `happ://routing` lines. |
| `subscription` | Real HTTP fetcher (reqwest/rustls), header + body-directive extraction, embedded routing. |
| `pinger` | Real concurrent TCP connect latency probe. |
| `routing` | Happ routing JSON parsing/validation, installed-app discovery. |
| `config_gen/{singbox,xray,tun2proxy}` | Pure functions: `(server, settings, routing) → config JSON / CLI args`. |
| `core_manager` | Binary discovery (bundled sidecars + downloaded updates + custom + PATH), privilege detection, spawn/stop, log capture, orphan cleanup, traffic polling, HWID/About info. |
| `cores` | Optional in-app GitHub release downloader/updater (`.tar.gz` / `.zip` extraction, `chmod +x`, progress events) + Linux `pkexec setcap` helper. |
| `scheduler` | Subscription auto-update loop (Off / 15 min … 24 h). |
| `tray` | Happ-style native tray menu, rebuilt on every state change. |
| `commands` | IPC surface. |

## 3. IPC Contract

### Commands
`get_state_snapshot`, `import_from_text`, `import_from_clipboard`, `add_subscription`, `update_subscription`,
`delete_subscription`, `refresh_subscription`, `refresh_all_subscriptions`, `delete_server`, `select_server`,
`ping_server`, `ping_all_servers`, `connect_vpn`, `disconnect_vpn`, `update_settings`, `save_routing_profile`,
`delete_routing_profile`, `select_routing_profile`, `validate_routing_json`, `discover_installed_apps`,
`preview_core_config`, `detect_cores`, `download_core`, `grant_tun_privilege`, `get_about_info`,
`reset_user_data`, `reset_settings`, `reset_tun_config`, `restart_background_service`,
`regenerate_inbound_credentials`, `get_core_logs`, `clear_core_logs`, `quit_app`.

### Events (Rust → UI)
| Event | Payload |
|---|---|
| `state-changed` | `AppStateSnapshot` |
| `ping-result` | `{ id, ping_ms, ping_error }` (live, one per server as it finishes) |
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

Binaries are excluded from Git (`.gitignore`); fetch or refresh them reproducibly with:
* Linux / macOS: `./scripts/fetch-cores.sh --target linux|windows|all`
* Windows PowerShell: `./scripts/fetch-cores.ps1`

`src-tauri/tauri.conf.json` declares `"externalBin": ["binaries/sing-box", "binaries/xray", "binaries/tun2proxy"]`.

1. **Discovery** (`detect_core_binaries` with `source` tag):
   1. Custom path override from settings → `"custom"`
   2. `<app_data>/cores/<bin>[.exe]` (in-app updated binary) → `"downloaded"`
   3. `<exe_dir>/<bin>-<target_triple>[.exe]` (Tauri dev sidecar) → `"bundled"`
   4. `<exe_dir>/<bin>[.exe]` (Tauri production bundle) → `"bundled"`
   5. `<exe_dir>/cores/<bin>[.exe]` → `"bundled"`
   6. `<CARGO_MANIFEST_DIR>/binaries/<bin>-<target_triple>[.exe]` (direct cargo run/test fallback) → `"bundled"`
   7. `$PATH` (`which`) → `"system"`
   The in-app downloader (`cores.rs`) in *Settings → Cores* installs/updates into `<app_data>/cores/` without replacing read-only bundle files.
2. **Orphan cleanup**: PIDs of children are written to `<app_data>/core.pid` (`pid:exe_name` lines). On
   startup `cleanup_orphaned_processes` kills those PIDs if `/proc/<pid>/exe` (Linux) or the process name
   still matches a core binary, then deletes the file.
3. **Start**: generate configs into `<app_data>/runtime/`, validate, spawn with piped stdout/stderr. Linux
   children get `PR_SET_PDEATHSIG(SIGTERM)` so they die with Prism. `tun2proxy` mode spawns two children (local
   proxy core + tun2proxy).
4. **Logs**: each line is pushed to a 500-line ring buffer and emitted as `core-log`.
5. **Supervision**: a task `wait()`s on each child; unexpected exit ⇒ status `Error`, other children are stopped.
6. **Stats**: `sing-box` → Clash API `GET /traffic` stream (secret bearer). Other backends on Linux →
   `/proc/net/dev` delta of `prism0` once per second; Proxy-only xray → xray stats are not exposed without the API
   port so only `/proc` of the TUN is available (documented limitation: no graph in xray Proxy Only).
7. **Stop**: `SIGTERM` (Linux) / `taskkill`-equivalent (Windows) → wait 3 s → `SIGKILL`. PID file cleared, traffic reset.
8. **Quit**: tray `Quit` / `quit_app` stops cores first. `CloseRequested` hides to tray while connected.

## 5. Privilege Escalation

TUN creation needs `CAP_NET_ADMIN`.

### Linux
* Preferred: grant the capability once to the core binary
  `sudo setcap cap_net_admin,cap_net_bind_service,cap_net_raw+ep /path/to/sing-box` (Prism shows this exact command
  with the resolved path in *Settings → Cores*; it can also run it through `pkexec` on user request).
* Alternative: run Prism as root (`geteuid()==0`) — detected automatically.
* `Proxy Only` mode never needs privileges.
* `tun2proxy --setup` modifies routing tables ⇒ needs `CAP_NET_ADMIN` as well; same `setcap` flow.
* Detection: `getcap <path>` output contains `cap_net_admin`, or euid 0.

### Windows
* `wintun.dll` must sit next to `sing-box.exe`/`xray.exe`/`tun2proxy.exe` (Prism checks presence).
* TUN modes require an elevated process (UAC). Prism detects elevation via `net session` exit code; if not elevated
  it reports the requirement in the UI. A privileged helper service is a Phase 2 item.
* `Proxy Only` runs unprivileged.

## 6. Persistence
`<app_data_dir>/state.json` (servers, subscriptions, routing profiles, settings). Atomic write: serialize to
`state.json.tmp`, `fsync`, `rename`. Runtime state (connection, traffic, logs) is memory only.

## 7. Window / Glass
See `DESIGN.md` §8. Frameless transparent window; Windows Mica/Acrylic via `window-vibrancy`; Linux relies on
compositor transparency with a solid fallback.
