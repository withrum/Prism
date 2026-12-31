# Third-Party Notices

Prism itself is licensed under the **GNU General Public License v3.0 only (`GPL-3.0-only`)** — see [LICENSE](LICENSE).

Prism invokes external proxy/TUN engines as **unmodified separate sidecar executables** (configured in `src-tauri/tauri.conf.json`) and bundles geo-routing data, platform drivers (Windows), and fonts in release builds. Each third-party component remains under its own license listed below.

---

## Bundled Core Executables & Platform Assets

### 1. sing-box
- **Upstream:** <https://github.com/SagerNet/sing-box>
- **License:** **GPL-3.0-or-later** with an additional restriction (`LICENSE` in upstream repo):
  > Copyright (C) 2022 by nekohasekai \<contact-sagernet@sekai.icu\>
  >
  > *In addition, no derivative work may use the name or imply association with this application without prior consent.*
- **Distribution & Source Code:** Prism downloads and bundles the official unmodified `sing-box` release binary at build time (`scripts/fetch-cores.sh` / `scripts/fetch-cores.ps1`). Corresponding source code for the bundled version is available from <https://github.com/SagerNet/sing-box/releases>.
- Prism is an independent frontend and does not imply endorsement by or association with the `sing-box` project.

### 2. Xray-core
- **Upstream:** <https://github.com/XTLS/Xray-core>
- **License:** **Mozilla Public License 2.0 (`MPL-2.0`)**
- **Source Code:** <https://github.com/XTLS/Xray-core/releases>
- Distributed as an unmodified standalone sidecar executable.

### 3. GeoIP & GeoSite Databases (`geoip.dat`, `geosite.dat`)
- **Fetched from:** Official `XTLS/Xray-core` release archives.
- **Related upstream rule repositories & licenses:**
  - `XTLS/Xray-rules-dat` (<https://github.com/XTLS/Xray-rules-dat>): **GPL-3.0**
  - `v2fly/geoip` (<https://github.com/v2fly/geoip>): **CC-BY-SA-4.0**
  - `v2fly/domain-list-community` (<https://github.com/v2fly/domain-list-community>): **MIT**

### 4. tun2proxy
- **Upstream:** <https://github.com/tun2proxy/tun2proxy>
- **Copyright:** Copyright (c) @ssrlive, B. Blechschmidt and contributors
- **License:** **MIT**
- **Source Code:** <https://github.com/tun2proxy/tun2proxy/releases>

### 5. Wintun (`wintun.dll`, Windows only)
- **Upstream:** <https://www.wintun.net/> (version `0.14.1`, amd64)
- **License:**
  - **Prebuilt signed binary (`wintun.dll`):** **Wintun Prebuilt Binaries License (PBL)** — permits redistributing the official, unmodified binary alongside software that uses it via its public API (`wintun.h`). Modifying, reverse engineering, decompiling, extracting from, or redistributing `wintun.dll` standalone is prohibited; WireGuard/Wintun names may not be used to endorse or promote the product without written consent.
  - **Source code:** **GPL-2.0**

---

## Bundled Fonts

- **Inter Variable** (`@fontsource-variable/inter`): **SIL Open Font License 1.1 (`OFL-1.1`)**
- **JetBrains Mono Variable** (`@fontsource-variable/jetbrains-mono`): **SIL Open Font License 1.1 (`OFL-1.1`)**

---

## Application Frameworks & Libraries

- **Tauri 2** (`tauri`, `@tauri-apps/api`, `@tauri-apps/plugin-clipboard-manager`): **MIT OR Apache-2.0**
- **React**, **React DOM**, **Framer Motion**, **Tailwind CSS**, **Zustand**, **country-flag-icons**: **MIT**
- **Lucide React** (`lucide-react`): **ISC**
- **Rust crates** (`src-tauri/Cargo.toml`): Standard Rust ecosystem crates (see `src-tauri/Cargo.lock` for exact versions).
- **Linux system libraries** (dynamically linked, not bundled): `webkit2gtk-4.1`, `gtk3`, `dbus`, `libcap`, `polkit`.
