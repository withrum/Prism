# Prism Design System (`docs/DESIGN.md`)

## 1. Philosophy & Active Theme Families (4 Themes Total)
**Liquid Glass is REMOVED completely.** Do NOT ship or reference `liquid-glass`, `#liquid-refraction` SVG displacement filters, `.glass-sidebar`, `.glass-clear`, or `.glass-regular`.

Prism ships **exactly 2 cohesive theme families**, each in **Dark** and **Light** mode (`data-theme` × `data-mode`):

1. **`material3` — Material 3 Expressive (`Dark` & `Light`, DEFAULT)**
   - Playful, tactile, expressive geometry built on **strictly monotonic tonal surface layering** (no frosted blur, no 1px border soup, no Slate shadows), M3 typography hierarchy (`.m3-headline-small`, `.m3-title-*`, `.m3-body-*`, `.m3-label-*`), borderless tonal cards & badges, **parametric morphable shapes**, **M3 State Layers (`color-mix()`)**, and **spring physics**.
   - Driven by an independent **Color Seed Picker** (`src/theme/material3.ts`: `accent_color` persisted in `state.json` + `localStorage["prism.theme.m3Accent"]`) using perceptual **OKLCH** tonal generation aligned to M3 HCT tones (`surface-container-lowest/low/default/high/highest`, `inverse-surface/on-surface/primary`, `surface-dim/bright`, solid `outline/outline-variant`) with automated **WCAG AA (`>= 4.5:1`)** contrast enforcement across all presets, writing strictly to **`--m3-*`** CSS variables mapped only under `html[data-theme="material3"]`.
   - M3 Large Screen shell: `TitleBar` and `Sidebar` share a seamless tonal chrome surface (`--chrome-bg`, zero 1px dividers) framing `<main>` (`.prism-main-sheet`, `--surface` with `28px` top-left corner). Sidebar collapse toggle sits in `TitleBar`; `+ Add` is a `rounded-2xl` M3 Extended FAB (`.btn-fab-primary`) distinct from `rounded-full` nav destinations.

2. **`liquid-fluid` — Liquid Fluid (`Dark` & `Light`)**
   - Organic, silky ambient aesthetic powered by GPU-composited multi-stop Gaussian radial mesh blobs & sweeping silk ribbons (`transform` / `opacity` keyframes only, paused when hidden/unfocused or under `prefers-reduced-motion`, disabled when `Solid Fallback` is on) paired with a static cached SVG aurora veil (`FluidBackdrop.tsx`, `viewBox="0 0 720 450"`, wide `userSpaceOnUse` filter bounds so blur never clips or re-rasterizes per frame) behind frosted glass surfaces (`backdrop-filter: blur(22px) saturate(165%)` on top-level `.content-card`, floating frosted `Sidebar` island aligned with `<main>`, and nested-blur-free inner controls).
   - Driven by its own independent **Liquid Fluid Accent Picker** (`src/theme/liquidFluid.ts`: `fluid_accent_color` persisted in `state.json` + `localStorage["prism.theme.fluidAccent"]`) using OKLCH + WCAG AA contrast helpers writing strictly to **`--fluid-*`** CSS variables mapped only under `html[data-theme="liquid-fluid"]` (splitting contrast-enforced text `--fluid-accent` from vibrant graphic `--fluid-accent-vivid`, hue-harmonized obsidian/ice neutrals, cool-slate monochrome handling, dedicated `--fluid-accent-2-border` / `--fluid-accent-2-on-soft`, full `idle`/`connected`/`connecting`/`error` Connect Orb palettes, distinct `+ Add` CTA vs active nav tokens, and complete `*-solid` fallback tokens bound via stylesheet indirection).
   - **Dark:** Hue-harmonized deep obsidian glass (`0.66` opacity cards, `0.62` sidebar, vertical light sheen, directional specular bevels, and elevation shadow) letting aurora currents breathe smoothly underneath while preserving `>= 6.3:1` tertiary contrast (`rgba(232, 239, 250, 0.78)`).
   - **Light:** Pastel gradient mesh backdrop with frosted ice-white glass cards (`0.64` opacity, `0.60` sidebar), soft beveled glass rims, airy atmospheric shadows, and crisp dark slate text (`#0a1220` / `#1e2d44` / `#35455e`).
   - Concentric corner scale (`24px` sheet → `22px` cards/panels/floating sidebar → `16px` rows/snackbars → `14px` fields/callouts → `9999px` capsules), double-ringed refractive liquid crystal Connect Orb (outer 3D crystal ring + inner convex dome with state-harmonized Fresnel rims/caustics across `idle`, `connected`, `connecting`, `error`, and zero-blur Solid Fallback mode; zero M3 cookie shapes), sleek ring `<ExpressiveLoader />`, frosted squircle `<ExpressiveShapeBadge />`, scale-invariant spring `<PrismSwitch />`, frosted pearl `<M3Slider />`, unified segmented glass capsule tracks (`.m3-connected-group`), and calm `.callout-info` subscription announcements.
   - *Settings → Interface* smoothly slides between Material 3 3-tone swatches and Liquid Fluid 3-hue aurora orb swatches (with independent custom HEX inputs).

## 2. Material 3 Expressive Shape System (`src/components/ui/ExpressiveShape.tsx`)
Never fake M3 Expressive with plain `rounded-xl` boxes everywhere. Prism uses a **single deterministic parametric SVG shape library** normalized to `viewBox="0 0 100 100"` centered at `(50, 50)`:

### Parametric Generation Contract (Smooth Morphing)
Every shape outputs a closed SVG path string with the **exact same vertex count `K = 144`** (divisible by `2, 3, 4, 6, 8, 9, 12` so radial lobes align cleanly across morphs) and the **exact same command format** (`M x0 y0 L x1 y1 ... L x143 y143 Z`). Verified automatically via `npm run verify:shapes` (`scripts/verify-shapes.mjs`), enforcing `K === 144`, coordinates strictly in `[5, 95]`, and polar radius within `[29, 44]`.

Every shape stays within radius `<= 44` (`6px` safe padding inside `0..100`) and inscribed minimum radius `>= 29`.

Shapes (`ShapeName`):
- `circle`: constant radius `r(θ) = 42`
- `squircle`: superellipse (`n = 4.5`, `a = 36`) scaled so corners stay inside `[8, 92]` (`r_max <= 44`)
- `cookie4`: `r(φ) = 38.5 + 4.5 * cos(4φ)`
- `cookie6`: `r(φ) = 39.5 + 3.8 * cos(6φ)`
- `cookie9`: `r(φ) = 40.0 + 3.6 * cos(9φ)` (signature M3 Expressive badge/button silhouette)
- `cookie12`: `r(φ) = 39.2 + 4.2 * cos(12φ)` (soft scalloped burst)
- `clover4`: `r(φ) = 36.5 + 7.2 * cos(4φ)`
- `sunny`: `r(φ) = 38.5 + 5.2 * Math.cos(4φ)^2 - 2.6` (smooth 8-point rounded sunburst)
- `arch`: upper semicircle dome + rounded bottom edge (uniformly sampled by angle via ray binary search)
- `pill`: rounded stadium capsule (`width ~ 87`, `height ~ 59`, corner radius `29.5`) uniformly sampled radially from `(50, 50)`

### Usage Map
- **Connect Hero Button (`ConnectHeroButton.tsx`):**
  - Pure **Filled Expressive Shape** in `material3` (zero heavy outer stroke; `--primary`/`--on-primary` when server ready, muted `--surface-container-highest` when no server selected, `--warning-container` when connecting, `--success`/`--on-success` when connected, `--error`/`--on-error` on error), with 8% hover State Layer and exact SVG `d`-path keyboard `:focus-visible` ring.
  - `idle`: `cookie9` (`material3`) / `circle` (`liquid-fluid`); empty no-server idle: `squircle` (`material3`)
  - `hover`: morphs gently toward `cookie12` (`material3`) / `squircle` (`liquid-fluid`) + `scale(1.04)`
  - `pressed`: `scale(0.94)` with `spatialFast` spring
  - `connecting`: slow continuous rotation morphing `cookie9` ↔ `cookie12` (`material3`) / `circle` ↔ `cookie12` (`liquid-fluid`)
  - `connected`: settles into calmly rotating `cookie12` (`Soft Burst`, `18s` GPU CSS spin, hover morphs to `sunny`) in `material3` / `circle` in `liquid-fluid`, with a calm counter-rotating (`26s`) breathing halo matching the **exact same `d` path**
  - `error`: brief horizontal shake + `--error` fill + `cookie6`
- **Loading / Refreshing Indicator (`<ExpressiveLoader />`):** morphs through `cookie4` → `cookie9` → `clover4` → `circle` while rotating slowly (subscription fetch, core download, Ping All).
- **Wavy Progress / Traffic Indicator (`<WavyProgress />`):** SVG sine-wave track in `material3`; sleek capsule bar in `liquid-fluid`.
- **Sidebar Active Indicator & Icon Badges:** tonal pill in `material3`, luminous capsule in `liquid-fluid`; subtle `cookie9`/`squircle` badges behind About logo, Settings category icons, and empty-state hero icon.

## 3. Connect Button Single-Source-of-Truth Geometry
1. Locked **1:1 square box**: `relative aspect-square w-[clamp(8.5rem,24vh,11.5rem)] shrink-0` across every state (`idle`, `connecting`, `connected`, `error`) so it scales comfortably at `880×600` and `UI Scale 150%`.
2. ALL visual layers — **fill shape**, **outline stroke**, **inner sheen**, **press ripple**, and **breathing pulse halo** — render the **exact same `d` path string** inside centered `viewBox="0 0 100 100"` SVGs (`overflow: visible` on the halo SVG).
3. Zero CSS `border-radius: 9999px` rings mixed with morphing inner shapes.
4. Text label and Power icon sit in a centered `absolute inset-0 flex flex-col items-center justify-center pointer-events-none` overlay above the SVG stack with `whitespace-nowrap`.
5. Connection timer (`00:00:00`) sits **below** the button in `tabular-nums`, never shifting the button vertically.

## 4. Motion & Spring Tokens (`src/lib/motion.ts`)
Motion splits into **Spatial** (position, size, scale, rotation, shape morph) and **Effects** (color, opacity, background — critically damped, zero overshoot):

| Token | Use Case | `material3` | `liquid-fluid` |
| --- | --- | --- | --- |
| `spatialFast` | Presses, toggles, chips, icon swaps | `{ type: "spring", stiffness: 900, damping: 36, mass: 1 }` | `{ type: "spring", stiffness: 520, damping: 38, mass: 1 }` |
| `spatialDefault` | Shape morphs, sidebar width, accordions, dropdowns | `{ type: "spring", stiffness: 460, damping: 28, mass: 1 }` | `{ type: "spring", stiffness: 300, damping: 30, mass: 1 }` |
| `spatialSlow` | Connect hero morph, modals, page switches | `{ type: "spring", stiffness: 280, damping: 24, mass: 1 }` | `{ type: "spring", stiffness: 190, damping: 26, mass: 1 }` |
| `effectsFast` | Hover/active color, opacity fades | `{ duration: 0.16, ease: [0.2, 0, 0, 1] }` | `{ duration: 0.2, ease: [0.22, 1, 0.36, 1] }` |
| `effectsDefault` | Route content opacity, toast fade | `{ duration: 0.24, ease: [0.2, 0, 0, 1] }` | `{ duration: 0.28, ease: [0.22, 1, 0.36, 1] }` |

- Root wrapped in `<MotionConfig reducedMotion="user">`.
- Animate only GPU-friendly properties (`transform`, `opacity`, SVG `d` on small single-path icons/buttons). Never animate `backdrop-filter` blur radius.
- Framer Motion `layoutId` powers sliding active indicators (sidebar nav pill, Dark/Light switch, segmented controls).

## 5. Grouped Containers & Connected Controls (M3 Expressive Lists)
- **Segmented List Grouping (`.m3-group-list` / `.m3-group-item`):**
  - Declared inside `@layer components` with CSS-variable-driven radii so responsive variants (`md:m3-group-item-selected`) work reliably.
  - Tight `3px` gap in `material3` (`6px` in `liquid-fluid`).
  - First item: top corners `20px`, bottom `6px`. Middle: `6px`. Last: top `6px`, bottom `20px`.
  - Hover preserves outer `20px` corners on first/last items while smoothly morphing inner corners `6px → 14px`; selected row morphs all corners to `20px` with tonal `--secondary-container` / `--on-secondary-container` fill and cascades ink tokens to children.
- **Canonical M3 Button Roles & Switch / Snackbar / Dialog:**
  - 5 emphasis levels with `color-mix()` State Layers (`8%` hover, `12%` pressed) and opaque M3 disabled (`12%` container / `38%` ink): `.btn-filled-primary` (`--primary`), `.btn-fab-primary` (`--primary-container`, `rounded-2xl`), `.btn-tonal-primary` (`--secondary-container`), `.btn-secondary` (Outlined, `--outline`), `.btn-text` (Text Button), `.btn-filled-error` (`--error`).
  - `<PrismSwitch />` / `<PrismSwitchRow />` renders a spring-animated M3 Switch (`48×28px`, growing `14px → 20px` thumb with `<Check />`).
  - `ToastOverlay` renders M3 Inverse Snackbars (`.m3-snackbar` using `--inverse-surface` / `--inverse-on-surface` / `--inverse-primary`).
  - `ModalDialog` renders `28px` borderless tonal M3 Dialogs (`.m3-dialog`); `FloatingMenu` and `PrismSelect` use concentric `rounded-2xl` + `rounded-[0.625rem]` items.
- **Connected Button Groups (`.m3-connected-group` / `.m3-connected-btn`):**
  - Tight `2px` inner gap, `6px` inner radii, `9999px` outer caps; active button morphs to a full pill (`9999px`) with tonal `--primary-container` fill.
- **Right Control Panel (`ServersView`):** Clean tonal separation (`rounded-panel`: `28px` in `material3`, `22px` in `liquid-fluid`).

## 6. Typography, Readability, UI Scale, Localization & Solid Fallback
- **Tabular numerals (`tabular-nums`)** on connection timer, ping values (`44ms`), speed stats, download percentages, log timestamps, and traffic quotas.
- **Logs & JSON editors:** Monospace stack, crisp contrast in both Dark and Light modes, zero animated background interference.
- **Window & Floating Surfaces:** Frameless transparent window (`1080×720`, min `880×600`). `.prism-sidebar` and `.prism-surface-floating` use tonal surfaces in `material3` (no blur) and smooth translucent frosted layers in `liquid-fluid`.
- **Solid Fallback (`html[data-solid-fallback="true"]`):** Disables animated `.fluid-blob` backdrop, glass sheen gradients, and `backdrop-filter` blur across `.prism-sheet`, floating `Sidebar`, `.content-card`, top-level controls, portals (`ModalDialog`, `ConfirmDialog`, `FloatingMenu`, `PrismSelect`), and `ToastOverlay`, switching tokens to hue-harmonized opaque solid surfaces for low-GPU / X11 systems or `prefers-reduced-transparency`.
- **Unified Buttons & Badges:** `.btn-tonal-primary` renders a borderless tonal `--primary-container` / `--on-primary-container` pill in `material3` and a crisp bordered glass capsule in `liquid-fluid`; `.btn-secondary` handles neutral secondary actions. `.badge-info` binds text to `--on-secondary-container` in `material3`.
- **Custom Accessible Primitives:**
  - All dropdowns replace native `<select>` with portal-rendered `<PrismSelect />` (`role="combobox"` / `listbox`, arrow-key navigation, auto-flip, `z-[70]`).
  - Context menus use portal-rendered `<FloatingMenu />` (no `overflow-y-auto` clipping).
  - Modals and confirmations use `<ModalDialog />` / `<ConfirmDialog />` (`role="dialog"` / `alertdialog`, `aria-modal`, focus trap, autofocus, focus restoration, `Escape`).
  - Global `:focus-visible` ring ensures crisp keyboard navigation.
- **Frameless Maximize (`data-maximized="true"`):** `TitleBar` syncs window maximization state so `.prism-sheet` and `.fluid-backdrop` zero out border-radius/outer border when maximized and swap Square ↔ Restore icons.
- **Bundled Variable Fonts:** `@fontsource-variable/inter` and `@fontsource-variable/jetbrains-mono` loaded offline in `src/main.tsx`.
- **Responsive `md:` Grid & `UI Scale` (`85%`–`150%`):** Two-column layouts (`ServersView`, `LogsPanel`, two-pane `SettingsView`) engage at `md:` (`768px`) to fit `minWidth: 880` cleanly, auto-collapsing the sidebar when `uiScale >= 125%`.
- **EN / RU Localization:** Strictly typed `src/i18n/{en,ru}.ts` sharing `TranslationDict`, localized `format.ts` helpers (`formatRelativeTime`, `formatInterval`, `formatExpire`, `formatTime`), backend toast translation in `errors.ts`, live `document.documentElement.lang` sync, and dynamic Rust system tray menu rebuild.
