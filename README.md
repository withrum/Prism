<div align="center">

<img src="src-tauri/icons/128x128@2x.png" alt="Prism" width="96" height="96" />

# Prism

**Cross-platform desktop VPN client built with Tauri 2, Rust, and React.**

`sing-box` · `Xray-core` · `tun2proxy` · `VLESS Reality / XHTTP` · `Hysteria2` · `Trojan` · `WireGuard / AmneziaWG`

[![Tauri 2](https://img.shields.io/badge/Tauri-2.0-24C8DB?logo=tauri&logoColor=white)](https://tauri.app/)
[![Rust](https://img.shields.io/badge/Rust-2021-DEA584?logo=rust&logoColor=black)](https://www.rust-lang.org/)
[![React](https://img.shields.io/badge/React-18-61DAFB?logo=react&logoColor=black)](https://react.dev/)
[![Platform](https://img.shields.io/badge/Platform-Linux%20%7C%20Windows-7C6CF7)](#build-from-source)
[![License: GPL-3.0-only](https://img.shields.io/badge/License-GPL--3.0--only-blue.svg)](LICENSE)

</div>

---

## Screenshots

<table>
  <tr>
    <td width="50%">
      <img src="docs/screenshots/material3-dark.jpg" alt="Prism — Material 3 Expressive (Dark)" width="100%" />
      <p align="center"><sub><b>Material 3 Expressive (Dark)</b> — tonal surface layering, morphing parametric shapes &amp; dynamic color seed</sub></p>
    </td>
    <td width="50%">
      <img src="docs/screenshots/material3-light.jpg" alt="Prism — Material 3 Expressive (Light)" width="100%" />
      <p align="center"><sub><b>Material 3 Expressive (Light)</b> — soft tinted tonal elevation &amp; high-contrast surfaces</sub></p>
    </td>
  </tr>
  <tr>
    <td width="50%">
      <img src="docs/screenshots/liquid-fluid-dark.jpg" alt="Prism — Liquid Fluid (Beta) (Dark)" width="100%" />
      <p align="center"><sub><b>Liquid (Beta) — Dark</b> — dynamic accent-adaptive aurora &amp; frosted glass lens</sub></p>
    </td>
    <td width="50%">
      <img src="docs/screenshots/liquid-fluid-light.jpg" alt="Prism — Liquid Fluid (Beta) (Light)" width="100%" />
      <p align="center"><sub><b>Liquid (Beta) — Light</b> — frosted translucent glass over calm adaptive aurora</sub></p>
    </td>
  </tr>
</table>

---

## Features

### Protocols & Subscriptions
- **Protocols:** `VLESS` (TCP / WS / gRPC / XHTTP + TLS / Reality), `Hysteria2` (`hy2://` + Salamander obfs), `Trojan`, `WireGuard` & `AmneziaWG` (`wg://`, `awg://`, and standard `[Interface]/[Peer]` INI).
- **Subscriptions:** Real HTTP fetching (Base64, plain URI lists, Happ/Xray JSON arrays & single config objects, mixed JSON-lines + URIs), traffic/expiry headers, auto-update scheduler (`15 min` – `24 h`), embedded routing rules, and custom User-Agent presets.
- **Real Latency Probing:** Concurrent `TCP`, `ICMP`, `Proxy GET`, and `Proxy HEAD` pings with live per-node updates.

### Multi-Core Architecture & Hot Switching
- **Three Engines:** `sing-box` (1.14+), `Xray-core` (26.11+), and `tun2proxy` (0.8+) as paired TUN wrapper.
- **Smart Auto-Routing:** Automatically routes `VLESS XHTTP`, custom-path gRPC, and native Xray JSON nodes to `Xray-core` without manual core switching.
- **Hot Server Switching:** Switch servers without tearing down the `prism0` TUN interface or DNS (`clash_api` selector hot-switch in `sing-box`, unprivileged paired-proxy swap in `tun2proxy`).
- **Routing & Split Tunneling:** Happ-compatible JSON routing profiles, `geoip.dat` / `geosite.dat` support, and per-app split tunneling.

### Interface & Desktop Integration
- **4 Built-In Themes:** **Material 3 Expressive** (Dark & Light, dynamic seed color picker, morphing parametric SVG shapes, spring motion) and **Liquid Fluid (Beta)** (Dark & Light, GPU-only aurora mesh backdrop with frosted glass & Solid Fallback).
- **Localization & Scaling:** Full **English / Russian** UI + native system tray menu, real `rem`-based UI Scale (`85%`–`150%`, `Ctrl + = / - / 0`, `Ctrl + Wheel`).
- **One-Time Linux Privilege Setup:** Batched `setcap` + narrowly scoped `systemd-resolved` polkit rule (`Settings → Cores & Updates`) so TUN mode runs without repeated password prompts.

---

## Build from Source

### Prerequisites

- **Node.js** 18+ & `npm`
- **Rust** toolchain (`rustup` / `cargo`)
- **Tauri 2 system dependencies:**
  - **Arch / EndeavourOS:**
    ```bash
    sudo pacman -S --needed webkit2gtk-4.1 base-devel curl wget file openssl appmenu-gtk-module libappindicator-gtk3 librsvg unzip
    ```
  - **Ubuntu / Debian:**
    ```bash
    sudo apt install -y libwebkit2gtk-4.1-dev build-essential curl wget file libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev unzip
    ```
  - **Windows:** [Microsoft C++ Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/) + WebView2 (pre-installed on Windows 10/11).

### Quick Start

Core binaries (`sing-box`, `xray`, `tun2proxy`, `geoip.dat`, `geosite.dat`, and `wintun.dll` on Windows) are **not** committed to Git — they are downloaded automatically before the first `dev` or `build` run via [scripts/ensure-cores.mjs](scripts/ensure-cores.mjs).

```bash
git clone https://github.com/withrum/Prism.git
cd Prism
npm install

# Run in development mode (auto-downloads cores if missing)
npm run tauri dev

# Build release binary & platform bundles (.deb, .rpm, .AppImage / .exe, .msi)
npm run tauri build
```

> **Arch tip:** If `linuxdeploy` fails during `.AppImage` bundling, run:
> ```bash
> NO_STRIP=true npm run tauri build
> ```

### Core Management Scripts

| Command | Description |
| --- | --- |
| `npm run ensure-cores` | Verify core binaries exist in `src-tauri/binaries/`, downloading any missing ones |
| `npm run fetch-cores` | Force re-download the latest official `sing-box`, `xray`, `tun2proxy` releases |
| `./scripts/fetch-cores.sh --target linux\|windows\|all` | Manually fetch Linux/Windows core binaries on Unix |
| `./scripts/fetch-cores.ps1` | Manually fetch Windows x64 binaries + `wintun.dll` in PowerShell |
| `PRISM_SKIP_CORE_FETCH=1 npm run tauri build` | Skip automatic core fetch (e.g., offline builds) |

---

## Linux TUN Mode Privileges

- **Proxy Only** mode works without any elevated privileges.
- **TUN** modes require `CAP_NET_ADMIN` on the core binaries (and `systemd-resolved` D-Bus permission when managing system DNS).
- Open **Settings → Cores & Updates → Run One-Time Setup** inside Prism to apply `setcap` and install a minimal polkit rule for the current user (can be reverted in one click).

---

## License

Prism's own source code is licensed under the **GNU General Public License v3.0 only (`GPL-3.0-only`)** — see [LICENSE](LICENSE).

Pre-bundled third-party sidecar executables (`sing-box`, `Xray-core`, `tun2proxy`), geo-routing databases (`geoip.dat`, `geosite.dat`), `wintun.dll` (Windows), fonts, and libraries remain under their respective licenses. See [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) for full details, including `sing-box`'s additional name/association clause and the Wintun Prebuilt Binaries License (PBL).
