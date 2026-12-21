# DESIGN.md — Liquid Glass Design System (Tauri 2.0 / React + Tailwind)

Adapted from Apple HIG Liquid Glass principles for cross-platform desktop (Windows + Linux) using CSS, SVG filters, and Framer Motion.

## 1. The Three-Layer Model (Strict Rule)

```text
┌─────────────────────────────────────────┐
│     GLASS LAYER (Navigation/Controls)   │  ← Liquid Glass lives here ONLY
├─────────────────────────────────────────┤
│                                         │
│         CONTENT LAYER (Your App)        │  ← Never apply heavy glass here
│                                         │
└─────────────────────────────────────────┘
```

- **Glass Layer:** Navigation chrome, floating action pills, connection toggle, transport mode switcher, modal sheets.
- **Content Layer:** Server lists, logs, speed graphs, settings forms. Keep these clean, semi-solid or subtle tinted rows so readability never suffers.
- **Rule of No Stacking:** Never nest glass-on-glass without a grouping container. Never apply glass to full-screen backgrounds.

---

## 2. Core Principles
1. **Clarity:** Legible, precise, zero legacy VPN dashboard bloat. Minimum text size `11px`, avoid Ultralight/Thin/Light weights.
2. **Deference:** Controls float above content without distracting from status, ping, and speed data.
3. **Depth Through Light:** Use lensing/refraction and directional rim highlights rather than heavy opacity.
4. **Semantic Emphasis:** Tint only **primary actions** and **active states** (`Connect`, selected server, active mode pill). Secondary actions stay neutral glass.
5. **Accessibility & Fallback:** Respect `prefers-reduced-transparency` and `prefers-reduced-motion`. Always fall back to a clean semi-opaque dark surface (`rgba(18, 18, 22, 0.90)`) when OS/compositor blur-behind is unavailable.

---

## 3. Optical Glass Tokens (CSS / SVG)

### Regular Glass (Floating Panels, Toolbars, Status Badges)
```css
.glass-regular {
  background: rgba(255, 255, 255, 0.06);
  backdrop-filter: blur(24px) saturate(180%) brightness(1.05);
  -webkit-backdrop-filter: blur(24px) saturate(180%) brightness(1.05);
  border: 1px solid rgba(255, 255, 255, 0.14);
  box-shadow:
    inset 0 1px 0 0 rgba(255, 255, 255, 0.28),
    inset 0 -1px 0 0 rgba(255, 255, 255, 0.05),
    0 12px 32px -8px rgba(0, 0, 0, 0.45);
}
```

### Clear Glass (Hero Pill, Floating Interactive Buttons)
```css
.glass-clear {
  background: rgba(255, 255, 255, 0.03);
  backdrop-filter: blur(12px) saturate(200%) brightness(1.12);
  -webkit-backdrop-filter: blur(12px) saturate(200%) brightness(1.12);
  border: 1px solid rgba(255, 255, 255, 0.16);
}
```

### Refraction Overlay (SVG Displacement Filter — Hero Controls Only)
Keep `scale` subtle (`4`–`8`) and apply to background/rim pseudo-elements so inner text stays sharp:
```html
<svg class="hidden" aria-hidden="true">
  <defs>
    <filter id="liquid-refraction" x="-10%" y="-10%" width="120%" height="120%">
      <feTurbulence type="fractalNoise" baseFrequency="0.015" numOctaves="2" result="noise" />
      <feDisplacementMap in="SourceGraphic" in2="noise" scale="6" xChannelSelector="R" yChannelSelector="G" />
    </filter>
  </defs>
</svg>
```

---

## 4. Geometry, Spacing & 8pt Grid
- **Border Radii (Smooth/Continuous Feel):**
  - Outer Window / Main Sheet: `24px`
  - Large Containers / Cards: `16px`
  - Medium Elements (rows, inputs): `12px` / `10px`
  - Small Badges / Tags: `8px` / `6px`
  - Pills, Mode Switchers, Action Buttons: `9999px` (capsule)
- **8pt Spacing Grid:** `4px` (fine), `8px` (min), `12px` (tight), `16px` (standard), `20px` (comfortable), `24px` (section), `32px` (large gap).
- **Internal ≤ External Rule:** Gap between cards/sections must be equal to or larger than internal card padding (e.g. `gap: 24px`, `padding: 20px`).
- **Minimum Hit Target:** `44px × 44px` for all interactive icon buttons and controls.

---

## 5. Semantic Colors & Iconography
- **Primary Text:** `#F5F5F7`
- **Secondary Text:** `rgba(235, 235, 245, 0.60)`
- **Tertiary Text (timestamps, counts):** `rgba(235, 235, 245, 0.36)`
- **Subtle Surfaces (rows/dividers):** `rgba(255, 255, 255, 0.04)` (`hover: rgba(255, 255, 255, 0.07)`)
- **Semantic Accents (use at 15% opacity for icon circle backgrounds):**
  - Primary / Selection: `#0A84FF` (`blue`)
  - Connected / Success: `#30D158` (`green`)
  - Connecting / Warning: `#FF9F0A` (`orange`)
  - Error / Disconnect: `#FF453A` (`red`)
  - Security / Privacy / Routing: `#64D2FF` (`cyan`)
- **Icons:** Lucide Icons (`strokeWidth: 1.75`–`2`), matched to adjacent text weight. Never mix heavy multicolor raster images on glass surfaces.

---

## 6. Motion & Micro-Interactions (Framer Motion)
- **Hover Transitions:** `duration: 0.15`, `ease: "easeInOut"` (e.g. revealing row actions on hover).
- **Spring Physics (Mode Switches, Morphing Pills, Expanding Controls):**
  - Default: `type: "spring", stiffness: 380, damping: 30`
  - Bouncy (morphing connect button / expanding toolbar): `type: "spring", stiffness: 420, damping: 24`
- **Active Connection Pulse:** Subtle ambient pulse (`duration: 1.0`, `repeat: Infinity`, `repeatType: "reverse"`).
- **Press Feedback:** `whileTap={{ scale: 0.95 }}`.

---

## 7. Do's and Don'ts for UI Agents
**DO:**
- Use `glass-regular` for floating toolbars, mode switchers, and modal sheets.
- Use `44×44px` minimum hit targets and `11px` minimum font size.
- Reveal secondary row actions (copy, delete, ping) smoothly on hover.
- Combine color with icons/text for all statuses (never rely on color alone).

**DON'T:**
- Apply glass blur to server lists, logs, or dense data tables.
- Stack two blurred glass layers directly on top of each other.
- Tint every button or badge — keep accents strictly semantic.
- Use sharp corners (`border-radius: 0` or `2px`).

---

## 8. Window Vibrancy, High-Contrast Opacity & Happ-Style Layout

### Window
`transparent: true`, `decorations: false`, `shadow: false`, `1080×720` (min `880×600`). The app root draws an outer
rounded sheet (`24px`, `1px solid rgba(255,255,255,0.12)`).

### Opacity & High-Contrast Surfaces (Wallpaper Legibility Fix)
To prevent desktop wallpaper bleed-through on server lists, logs, JSON editors, and settings forms:
- **Window Base Canvas (`.prism-sheet`):** `rgba(14, 15, 20, 0.86)` with OS blur-behind; `rgba(14, 15, 20, 0.96)` when Solid Fallback or `prefers-reduced-transparency` is active.
- **Content Layer (Opaque/Near-Opaque, NO blur):**
  - Cards (`.content-card`): `rgba(22, 23, 30, 0.94)`, border `rgba(255, 255, 255, 0.08)`, radius `16px`.
  - Rows (`.content-row`): `rgba(28, 30, 39, 0.92)` (`hover: rgba(36, 39, 50, 0.96)`), selected `rgba(10, 132, 255, 0.18)` + border `rgba(10, 132, 255, 0.45)`, radius `12px`.
  - Inputs / JSON editors / Log panes (`.content-input`): `rgba(16, 17, 23, 0.96)`, border `rgba(255, 255, 255, 0.10)`, radius `10px`.
- **Glass Layer (Floating Chrome ONLY):**
  - Collapsible Left Sidebar (`.glass-sidebar`): `rgba(24, 26, 35, 0.74)`, `backdrop-filter: blur(20px) saturate(180%)`, right specular border `1px solid rgba(255, 255, 255, 0.10)`.
  - Mode Selector Dropdown, Hero Connect Orb (`.glass-clear` + `#liquid-refraction` rim), Modal Sheets (`.glass-regular`), Status Badges, Toasts.

### Platform blur
- **Windows:** `window-vibrancy` — `apply_mica(&window, Some(true))` (Win11), on failure `apply_acrylic(&window, Some((14,15,20,215)))` (Win10).
- **Linux:** WebKitGTK transparent window; blur-behind is provided by the compositor (KWin, Hyprland, Mutter + blur extensions). Settings → Interface exposes **Solid Fallback** (`rgba(14,15,20,0.96)` sheet). `prefers-reduced-transparency` forces the same fallback automatically.

### Happ-Style Layout Architecture
- **Collapsible Left Sidebar:** Collapsed icon rail (`64px`) ↔ expanded (`212px`) with toggle arrow at top.
  - Items: **Add** (`+` modal), **Servers** (default two-column view), **Settings** (breadcrumb hub), **Statistics**, **Logs**.
  - Bottom pinned: **About**.
- **Servers (Two-Column View):**
  - Left column: Search bar, Ping All button, `...` menu (sort / collapse-expand all / Smart Select), collapsible Subscription cards (title, updated time, auto-update badge, traffic bar, expiry, announcement banner, server rows with flag/globe + protocol + ping/icon + chevron).
  - Right column: Glass Mode Selector dropdown (`Mixed`, `Proxy`, `TUN` + Core backend), centered Liquid Glass Connect orb with live `HH:MM:SS` timer, active server badge, primary `Ping Test` button.
- **Settings Breadcrumbs (`Settings > Subsection`):** Interface, Tunnel (Routing, Per-App Proxy + Blocklist, Inbounds), Advanced (DNS, Sniffing, Startup, System Proxy, TUN), Subscriptions, Ping, Cores (bundled + one-click updater), Logs, Reset, About.

### Layer mapping
| Component | Layer |
|---|---|
| Left Sidebar, Mode Selector Dropdown, Hero Connect Orb, Add/Config/Confirm Modals, Toasts | **Glass** (`glass-sidebar` / `glass-regular` / `glass-clear`) |
| Servers list, Subscription cards, Statistics, Settings hierarchy, JSON Editor, Logs pane | **Content** (high-contrast opaque/near-opaque, no blur) |

Glass is never nested in glass: modals sit above a flat dimmer, and the right Control Panel sits on the base canvas hosting glass chrome controls.
