# Project Context & Rules

## Documentation-First Workflow
All architecture, design, protocol, and routing decisions live in `/docs/`:
- `/docs/ARCHITECTURE.md` — Tauri IPC, process lifecycle, privileges (Linux `setcap`/`pkexec`, Windows `wintun`).
- `/docs/DESIGN.md` — Material 3 Expressive & Liquid Fluid design system (shapes, tonal tokens, motion).
- `/docs/PROTOCOLS_AND_CORES.md` — URI parsers and config schemas (`sing-box`, `xray`, `tun2proxy`).
- `/docs/ROUTING.md` — JSON routing rules, subscription rules, per-app split tunneling.

Always read the relevant `/docs/*.md` file before modifying a subsystem, and update it after making architectural or feature changes.
