# Project Context & Rules

## Documentation-First Workflow
All architecture, design, protocol, and routing decisions live in `/docs/`:
- `/docs/ARCHITECTURE.md` — Tauri IPC, process lifecycle, privileges (Linux `setcap`/`pkexec`, Windows `wintun`).
- `/docs/DESIGN.md` — Liquid Glass design system (blur, refraction, borders, motion).
- `/docs/PROTOCOLS_AND_CORES.md` — URI parsers and config schemas (`sing-box`, `xray`, `tun2proxy`).
- `/docs/ROUTING.md` — JSON routing rules, subscription rules, per-app split tunneling.
- `/docs/ROADMAP.md` — current progress and pending tasks.

Always read the relevant `/docs/*.md` file before modifying a subsystem, and update it after making architectural or feature changes.

## Hard Constraints
- **NO DEMO / NO MOCK DATA:** Always use real URI parsers, real subscription fetching, and real TCP/HTTP pings.
- **Stack:** Tauri 2.0 (Rust + React + TypeScript + Tailwind CSS).
- **UI Style:** Strict adherence to Liquid Glass tokens defined in `/docs/DESIGN.md`.
