//! Independent OKLCH optical glass & aurora palette generator for Liquid Fluid.
//! Writes strictly to `--fluid-*` custom properties so tokens can never leak into Material 3.
//! Zero hardcoded theme colors — every wave, refraction glint, halo, and glass surface adapts live to `seedHex`.

import {
  contrastInkForHex,
  ensureContrastHex,
  hexToOklch,
  oklchToHex,
  oklchToRgba,
  wrapHue,
} from "./material3";

export const DEFAULT_FLUID_ACCENT = "#0ea5e9";

export const FLUID_PRESETS = [
  { name: "Arctic Cyan", hex: "#0ea5e9" },
  { name: "Aurora Indigo", hex: "#6366f1" },
  { name: "Lagoon Teal", hex: "#14b8a6" },
  { name: "Amethyst", hex: "#8b5cf6" },
  { name: "Glacier Mint", hex: "#10b981" },
  { name: "Sunset Rose", hex: "#f43f5e" },
  { name: "Solar Amber", hex: "#f59e0b" },
] as const;

export function getFluidPreviewGradient(seedHex: string, isDark: boolean): string {
  const { c: seedC, h: rawH } = hexToOklch(seedHex, DEFAULT_FLUID_ACCENT);
  const isNeutral = seedC < 0.035;
  const h = isNeutral ? 250 : rawH;
  const h2 = wrapHue(h + 34);
  const h3 = wrapHue(h - 34);
  const c1 = isNeutral ? 0.018 : 0.16;
  const c2 = isNeutral ? 0.016 : 0.15;
  if (isDark) {
    return `linear-gradient(135deg, ${oklchToHex(0.115, isNeutral ? 0.004 : 0.01, h)}, ${oklchToRgba(0.64, c1, h, 0.48)} 52%, ${oklchToRgba(0.66, c2, h2, 0.44)})`;
  }
  const lc1 = isNeutral ? 0.01 : 0.032;
  const lc2 = isNeutral ? 0.012 : 0.045;
  const lc3 = isNeutral ? 0.01 : 0.034;
  return `linear-gradient(135deg, ${oklchToHex(0.835, lc1, h3)}, ${oklchToHex(0.795, lc2, h)} 52%, ${oklchToHex(0.825, lc3, h2)})`;
}

/** Return OKLCH-calibrated Liquid Fluid aurora swatch & mini-mockup colors for a given seed + mode. */
export function getFluidSwatchTokens(seedHex: string, isDark: boolean) {
  const { c: seedC, h: rawH } = hexToOklch(seedHex, DEFAULT_FLUID_ACCENT);
  const isNeutral = seedC < 0.035;
  const h = isNeutral ? 250 : rawH;
  const h2 = wrapHue(h + 34);
  const h3 = wrapHue(h - 34);
  const pc = isNeutral ? 0.014 : Math.max(0.12, Math.min(seedC, 0.21));
  const nc = isNeutral ? 0.004 : 0.01;
  const secC = isNeutral ? 0.012 : Math.max(0.09, Math.min(0.17, pc * 0.82));

  const orbStop1 = oklchToHex(isDark ? 0.72 : 0.64, isNeutral ? 0.018 : Math.min(0.21, pc * 0.96), h);
  const orbStop2 = oklchToHex(isDark ? 0.68 : 0.6, isNeutral ? 0.016 : Math.min(0.18, secC * 0.94), h2);
  const orbStop3 = oklchToHex(isDark ? 0.56 : 0.54, isNeutral ? 0.015 : Math.min(0.16, secC * 0.86), h3);
  const vivid = isDark
    ? oklchToHex(0.75, isNeutral ? 0.022 : Math.min(0.21, pc * 0.95), h)
    : oklchToHex(0.6, isNeutral ? 0.018 : Math.max(0.14, Math.min(pc * 0.98, 0.21)), h);

  return {
    vivid,
    accent2: oklchToHex(isDark ? 0.78 : 0.55, secC * 0.88, h2),
    onVivid: contrastInkForHex(vivid, "#0b1324", "#ffffff"),
    orbGradient: `radial-gradient(circle at 30% 26%, rgba(255, 255, 255, ${isDark ? 0.42 : 0.56}) 0%, transparent 48%), linear-gradient(135deg, ${orbStop1} 0%, ${orbStop2} 54%, ${orbStop3} 100%)`,
    glassCard: isDark ? oklchToRgba(0.16, nc * 1.1, h, 0.58) : oklchToRgba(0.935, isNeutral ? 0.004 : 0.012, h, 0.66),
    glassRow: isDark ? oklchToRgba(0.24, nc * 1.1, h, 0.54) : oklchToRgba(0.965, isNeutral ? 0.003 : 0.009, h, 0.76),
    glassBorder: isDark ? "rgba(255, 255, 255, 0.22)" : "rgba(15, 23, 42, 0.16)",
    orbFill: isDark ? oklchToRgba(0.24, nc * 1.3, h, 0.72) : oklchToRgba(0.95, isNeutral ? 0.004 : 0.012, h, 0.8),
    ink: isDark ? "#f5f8ff" : "#0a1220",
  };
}

function buildGaussianBlob(l: number, c: number, h: number, peakAlpha: number): string {
  const s = (f: number) => +(peakAlpha * f).toFixed(3);
  return `radial-gradient(ellipse closest-side, ${oklchToRgba(l, c, h, s(1))} 0%, ${oklchToRgba(l, c, h, s(0.95))} 10%, ${oklchToRgba(l, c, h, s(0.84))} 20%, ${oklchToRgba(l, c, h, s(0.69))} 31%, ${oklchToRgba(l, c, h, s(0.52))} 42%, ${oklchToRgba(l, c, h, s(0.36))} 53%, ${oklchToRgba(l, c, h, s(0.22))} 64%, ${oklchToRgba(l, c, h, s(0.115))} 74%, ${oklchToRgba(l, c, h, s(0.05))} 83%, ${oklchToRgba(l, c, h, s(0.014))} 92%, transparent 100%)`;
}

function buildAuroraRibbon(
  l1: number,
  c1: number,
  h1: number,
  l2: number,
  c2: number,
  h2: number,
  peakAlpha: number,
): string {
  const s = (f: number) => +(peakAlpha * f).toFixed(3);
  return `radial-gradient(ellipse closest-side, ${oklchToRgba(l1, c1, h1, s(1))} 0%, ${oklchToRgba(l1, c1, h1, s(0.88))} 14%, ${oklchToRgba(l1, c1, h1, s(0.7))} 28%, ${oklchToRgba(l2, c2, h2, s(0.48))} 44%, ${oklchToRgba(l2, c2, h2, s(0.28))} 59%, ${oklchToRgba(l2, c2, h2, s(0.135))} 73%, ${oklchToRgba(l2, c2, h2, s(0.045))} 85%, ${oklchToRgba(l2, c2, h2, s(0.01))} 93%, transparent 100%)`;
}

/** Generate Liquid Fluid optical glass, directional bevel, lens, and aurora tokens under `--fluid-*` on `<html>`. */
export function applyLiquidFluidPalette(seedHex: string, mode: "dark" | "light") {
  const { c: seedC, h: rawH } = hexToOklch(seedHex, DEFAULT_FLUID_ACCENT);
  const root = document.documentElement.style;
  const isNeutral = seedC < 0.035;
  // Use cool silver-slate hue for monochrome/neutral seeds so OKLCH h=0 never turns magenta.
  const h = isNeutral ? 250 : rawH;
  const pc = isNeutral ? 0.014 : Math.max(0.12, Math.min(seedC, 0.21));
  const nc = isNeutral ? 0.004 : 0.011;
  const h2 = wrapHue(h + 34);
  const h3 = wrapHue(h - 34);
  const hAurora3 = !isNeutral && h >= 120 && h <= 178 ? wrapHue(h + 56) : h3;
  const secC = isNeutral ? 0.012 : Math.max(0.09, Math.min(0.17, pc * 0.84));

  const blob1C = isNeutral ? 0.018 : Math.min(0.18, pc * 0.94);
  const blob2C = isNeutral ? 0.016 : Math.min(0.16, secC * 0.96);
  const blob3C = isNeutral ? 0.014 : Math.min(0.15, secC * 0.9);

  if (mode === "dark") {
    const canvasBg = `radial-gradient(ellipse 96% 88% at 18% 20%, ${oklchToHex(0.195, nc * 2.1, h)} 0%, ${oklchToHex(0.135, nc * 1.4, h)} 48%, ${oklchToHex(0.105, nc * 1.05, h3)} 100%)`;
    const canvasSolid = oklchToHex(0.135, nc, h);
    const cardSolid = oklchToHex(0.175, nc * 1.1, h);
    const litCardRef = oklchToHex(0.24, nc * 1.4, h);

    const accent = ensureContrastHex(0.79, pc * 0.85, h, litCardRef, 5.4, "lighten");
    const accentVivid = oklchToHex(0.74, isNeutral ? 0.022 : Math.min(0.21, pc * 0.95), h);
    const onAccent = contrastInkForHex(accent, "#0b1324", "#ffffff");
    const accent2 = ensureContrastHex(0.81, secC * 0.82, h2, litCardRef, 5.4, "lighten");
    const onSoft = ensureContrastHex(0.95, pc * 0.16, h, cardSolid, 7.8, "lighten");
    const onSoft2 = ensureContrastHex(0.93, secC * 0.3, h2, cardSolid, 7.2, "lighten");

    // Primary dialog CTA fill (refined deep-to-luminous glass accent, never flat acid).
    const primaryStart = ensureContrastHex(0.74, pc * 0.86, h, "#0b1324", 6.2, "lighten");
    const primaryEnd = ensureContrastHex(0.65, pc * 0.88, h, "#0b1324", 5.2, "lighten");
    const onPrimaryBtn = contrastInkForHex(primaryEnd, "#0b1324", "#ffffff");

    root.setProperty("--fluid-canvas-bg", canvasBg);
    root.setProperty("--fluid-canvas-solid", canvasSolid);

    // Smoked translucent frosted glass layers (aurora silk waves glow organically while preserving WCAG AA contrast).
    root.setProperty("--fluid-surface-card", oklchToRgba(0.155, nc * 1.1, h, 0.66));
    root.setProperty("--fluid-surface-row", oklchToRgba(0.215, nc * 1.1, h, 0.52));
    root.setProperty("--fluid-surface-row-hover", oklchToRgba(0.275, nc * 1.2, h, 0.66));
    root.setProperty("--fluid-surface-pane", oklchToRgba(0.135, nc, h, 0.76));
    root.setProperty("--fluid-sidebar-bg", oklchToRgba(0.15, nc * 1.1, h, 0.62));
    root.setProperty("--fluid-floating-bg", oklchToRgba(0.175, nc * 1.1, h, 0.86));

    // Directional optical glass refraction bevels (brighter top & left light edge, subtle bottom & right).
    root.setProperty("--fluid-rim-top", "rgba(255, 255, 255, 0.24)");
    root.setProperty("--fluid-rim-left", "rgba(255, 255, 255, 0.16)");
    root.setProperty("--fluid-rim-right", "rgba(255, 255, 255, 0.08)");
    root.setProperty("--fluid-rim-bottom", "rgba(255, 255, 255, 0.06)");
    root.setProperty("--fluid-bevel-tl", "rgba(255, 255, 255, 0.2)");
    root.setProperty("--fluid-bevel-left", "rgba(255, 255, 255, 0.11)");
    root.setProperty("--fluid-bevel-br", "rgba(255, 255, 255, 0.04)");
    root.setProperty("--fluid-bevel-glow", "rgba(255, 255, 255, 0.07)");
    root.setProperty("--fluid-floating-rim", "rgba(255, 255, 255, 0.28)");
    root.setProperty(
      "--fluid-card-sheen",
      "linear-gradient(148deg, rgba(255, 255, 255, 0.075) 0%, rgba(255, 255, 255, 0.01) 42%, rgba(255, 255, 255, 0.03) 100%)",
    );
    root.setProperty(
      "--fluid-capsule-sheen",
      "linear-gradient(180deg, rgba(255, 255, 255, 0.085) 0%, rgba(255, 255, 255, 0.015) 55%, rgba(255, 255, 255, 0.03) 100%)",
    );

    // Server capsules & selected glass glow (zero heavy solid colored borders).
    root.setProperty(
      "--fluid-capsule-selected-bg",
      `linear-gradient(112deg, ${oklchToRgba(0.68, pc * 0.85, h, 0.26)} 0%, ${oklchToRgba(0.64, secC * 0.78, h2, 0.14)} 100%)`,
    );
    root.setProperty(
      "--fluid-capsule-selected-hover-bg",
      `linear-gradient(112deg, ${oklchToRgba(0.7, pc * 0.88, h, 0.34)} 0%, ${oklchToRgba(0.66, secC * 0.8, h2, 0.2)} 100%)`,
    );
    root.setProperty("--fluid-capsule-selected-glow", oklchToRgba(0.7, pc * 0.9, h, 0.22));
    root.setProperty("--fluid-capsule-selected-rim", oklchToRgba(0.84, pc * 0.52, h, 0.34));

    // Unified neutral glass pill tokens (Effective core, Kill Switch, search, info callout).
    root.setProperty("--fluid-glass-pill-bg", "rgba(255, 255, 255, 0.065)");
    root.setProperty("--fluid-glass-pill-hover-bg", "rgba(255, 255, 255, 0.115)");
    root.setProperty("--fluid-glass-pill-ink", "#eef3ff");

    root.setProperty("--fluid-progress-track", "rgba(255, 255, 255, 0.12)");
    root.setProperty("--fluid-scroll-thumb", "rgba(255, 255, 255, 0.22)");
    root.setProperty("--fluid-scroll-thumb-hover", "rgba(255, 255, 255, 0.36)");
    root.setProperty("--fluid-switch-track-off", "rgba(255, 255, 255, 0.12)");
    root.setProperty("--fluid-switch-thumb-off", "rgba(236, 242, 255, 0.78)");

    // Harmonized solid-fallback dark surfaces.
    root.setProperty("--fluid-card-solid", cardSolid);
    root.setProperty("--fluid-row-solid", oklchToHex(0.215, nc * 1.1, h));
    root.setProperty("--fluid-row-hover-solid", oklchToHex(0.265, nc * 1.2, h));
    root.setProperty("--fluid-pane-solid", oklchToHex(0.145, nc, h));
    root.setProperty("--fluid-sidebar-solid", oklchToHex(0.155, nc * 1.1, h));
    root.setProperty("--fluid-floating-solid", oklchToHex(0.195, nc * 1.1, h));
    root.setProperty("--fluid-pill-solid", oklchToHex(0.22, nc * 1.1, h));
    root.setProperty("--fluid-pill-hover-solid", oklchToHex(0.27, nc * 1.2, h));
    root.setProperty(
      "--fluid-capsule-selected-solid",
      oklchToHex(0.27, isNeutral ? 0.012 : Math.min(0.065, pc * 0.34), h),
    );
    root.setProperty(
      "--fluid-capsule-selected-hover-solid",
      oklchToHex(0.32, isNeutral ? 0.014 : Math.min(0.075, pc * 0.38), h),
    );
    root.setProperty(
      "--fluid-seg-active-solid",
      oklchToHex(0.28, isNeutral ? 0.012 : Math.min(0.06, pc * 0.32), h),
    );
    root.setProperty(
      "--fluid-nav-active-solid",
      oklchToHex(0.245, isNeutral ? 0.01 : Math.min(0.045, pc * 0.24), h),
    );
    root.setProperty(
      "--fluid-badge-info-solid",
      oklchToHex(0.255, isNeutral ? 0.012 : Math.min(0.06, pc * 0.32), h),
    );
    root.setProperty(
      "--fluid-fab-solid",
      oklchToHex(0.41, isNeutral ? 0.02 : Math.min(0.14, pc * 0.72), h),
    );
    root.setProperty(
      "--fluid-fab-hover-solid",
      oklchToHex(0.46, isNeutral ? 0.022 : Math.min(0.15, pc * 0.76), h),
    );
    root.setProperty(
      "--fluid-fab-active-solid",
      oklchToHex(0.37, isNeutral ? 0.02 : Math.min(0.14, pc * 0.72), h),
    );

    root.setProperty("--fluid-accent", accent);
    root.setProperty("--fluid-accent-vivid", accentVivid);
    root.setProperty("--fluid-on-accent", onAccent);

    // `+ Add` luminous primary CTA glass capsule (clearly distinct from subtle active navigation pill).
    root.setProperty(
      "--fluid-fab-bg",
      `linear-gradient(135deg, ${oklchToRgba(0.56, pc * 0.86, h, 0.46)} 0%, ${oklchToRgba(0.5, secC * 0.8, h2, 0.3)} 60%, ${oklchToRgba(0.46, pc * 0.65, h, 0.22)} 100%)`,
    );
    root.setProperty(
      "--fluid-fab-hover-bg",
      `linear-gradient(135deg, ${oklchToRgba(0.6, pc * 0.9, h, 0.56)} 0%, ${oklchToRgba(0.54, secC * 0.84, h2, 0.38)} 60%, ${oklchToRgba(0.5, pc * 0.7, h, 0.28)} 100%)`,
    );
    root.setProperty(
      "--fluid-fab-active-bg",
      `linear-gradient(135deg, ${oklchToRgba(0.52, pc * 0.9, h, 0.62)} 0%, ${oklchToRgba(0.46, secC * 0.84, h2, 0.44)} 100%)`,
    );
    root.setProperty("--fluid-on-fab", "#ffffff");
    root.setProperty("--fluid-fab-border", oklchToRgba(0.84, pc * 0.62, h, 0.46));
    root.setProperty("--fluid-fab-shadow", `0 6px 18px -6px ${oklchToRgba(0.62, pc * 0.92, h, 0.46)}`);

    // Primary dialog CTA (e.g. Save / Add inside modals) & Switch ON fill.
    root.setProperty("--fluid-primary-btn-bg", `linear-gradient(135deg, ${primaryStart}, ${primaryEnd})`);
    root.setProperty("--fluid-primary-btn-hover-bg", `linear-gradient(135deg, ${oklchToHex(0.78, pc * 0.86, h)}, ${oklchToHex(0.69, pc * 0.88, h)})`);
    root.setProperty("--fluid-primary-btn-active-bg", `linear-gradient(135deg, ${oklchToHex(0.7, pc * 0.86, h)}, ${oklchToHex(0.62, pc * 0.88, h)})`);
    root.setProperty("--fluid-on-primary-btn", onPrimaryBtn);

    root.setProperty("--fluid-accent-soft", oklchToRgba(0.68, pc * 0.82, h, 0.2));
    root.setProperty("--fluid-accent-soft-hover", oklchToRgba(0.7, pc * 0.85, h, 0.28));
    root.setProperty("--fluid-accent-soft-active", oklchToRgba(0.72, pc * 0.88, h, 0.35));
    root.setProperty("--fluid-accent-border", oklchToRgba(0.82, pc * 0.48, h, 0.32));
    root.setProperty("--fluid-accent-on-soft", onSoft);
    root.setProperty("--fluid-accent-2", accent2);
    root.setProperty("--fluid-accent-2-soft", oklchToRgba(0.72, secC * 0.78, h2, 0.16));
    root.setProperty("--fluid-accent-2-border", oklchToRgba(0.82, secC * 0.48, h2, 0.28));
    root.setProperty("--fluid-accent-2-on-soft", onSoft2);

    root.setProperty("--fluid-surface-subtle", "rgba(255, 255, 255, 0.06)");
    root.setProperty("--fluid-surface-hover", "rgba(255, 255, 255, 0.11)");
    root.setProperty("--fluid-surface-active", oklchToRgba(0.72, secC * 0.46, h2, 0.2));
    root.setProperty("--fluid-border-card", "rgba(255, 255, 255, 0.13)");
    root.setProperty("--fluid-border-subtle", "rgba(255, 255, 255, 0.08)");
    root.setProperty("--fluid-border-strong", "rgba(255, 255, 255, 0.22)");
    root.setProperty("--fluid-border-input", "rgba(255, 255, 255, 0.15)");
    root.setProperty("--fluid-floating-shadow", "0 18px 46px -12px rgba(0, 0, 0, 0.68)");

    // Active sidebar glass pill (calmer neutral frosted surface vs vibrant `+ Add` CTA) & segmented control thumb.
    root.setProperty(
      "--fluid-nav-active-bg",
      `linear-gradient(115deg, rgba(255, 255, 255, 0.13) 0%, ${oklchToRgba(0.66, pc * 0.56, h, 0.12)} 100%)`,
    );
    root.setProperty("--fluid-nav-active-border", "rgba(255, 255, 255, 0.18)");
    root.setProperty(
      "--fluid-nav-active-shadow",
      "0 5px 14px -5px rgba(0, 0, 0, 0.44), inset 1px 1px 0 0 rgba(255, 255, 255, 0.2)",
    );
    root.setProperty(
      "--fluid-seg-active-bg",
      `linear-gradient(135deg, rgba(255, 255, 255, 0.16), ${oklchToRgba(0.68, pc * 0.76, h, 0.22)})`,
    );
    root.setProperty("--fluid-seg-active-border", "rgba(255, 255, 255, 0.24)");
    root.setProperty(
      "--fluid-seg-active-shadow",
      "0 3px 12px -4px rgba(0, 0, 0, 0.52), inset 0 1px 0 0 rgba(255, 255, 255, 0.22)",
    );

    // 3D Optical Glass Connect Lens tokens (Dark — double-ringed liquid crystal droplet).
    root.setProperty("--fluid-lens-core-glow", oklchToRgba(0.72, pc * 0.92, h, 0.44));
    root.setProperty("--fluid-lens-core-mid", oklchToRgba(0.28, isNeutral ? 0.01 : pc * 0.36, h2, 0.44));
    root.setProperty("--fluid-lens-core-edge", oklchToRgba(0.18, isNeutral ? 0.01 : pc * 0.32, h, 0.56));
    root.setProperty("--fluid-lens-aura", oklchToRgba(0.68, pc * 0.95, h, 0.44));
    root.setProperty("--fluid-lens-rim-accent", oklchToRgba(0.86, isNeutral ? 0.018 : Math.min(0.16, pc * 0.78), h2, 0.94));
    root.setProperty("--fluid-lens-rim-accent-2", oklchToRgba(0.84, isNeutral ? 0.016 : Math.min(0.15, secC * 0.76), h, 0.82));
    root.setProperty("--fluid-lens-caustic", oklchToRgba(0.94, isNeutral ? 0.01 : Math.min(0.1, pc * 0.44), h2, 0.92));
    root.setProperty("--fluid-lens-ink", oklchToHex(0.92, isNeutral ? 0.008 : Math.min(0.085, pc * 0.42), h2));
    root.setProperty("--fluid-lens-ink-glow", oklchToRgba(0.82, isNeutral ? 0.014 : pc * 0.82, h2, 0.54));
    root.setProperty("--fluid-lens-connected-glow", "rgba(16, 185, 138, 0.44)");
    root.setProperty("--fluid-lens-connected-mid", "rgba(10, 82, 68, 0.62)");
    root.setProperty("--fluid-lens-connected-edge", "rgba(6, 48, 42, 0.72)");
    root.setProperty("--fluid-lens-connected-aura", "rgba(32, 226, 168, 0.48)");
    root.setProperty("--fluid-lens-connected-ink", "#f0fffa");
    root.setProperty("--fluid-lens-connected-ink-glow", "rgba(94, 246, 206, 0.5)");
    root.setProperty("--fluid-lens-connected-rim", "rgba(120, 250, 224, 0.92)");
    root.setProperty("--fluid-lens-connected-rim-2", "rgba(94, 234, 212, 0.66)");
    root.setProperty("--fluid-lens-connected-caustic", "rgba(202, 255, 242, 0.86)");
    root.setProperty("--fluid-lens-connected-pulse", "rgba(52, 211, 153, 0.64)");
    root.setProperty("--fluid-lens-connecting-glow", "rgba(245, 158, 11, 0.42)");
    root.setProperty("--fluid-lens-connecting-mid", "rgba(92, 52, 10, 0.62)");
    root.setProperty("--fluid-lens-connecting-edge", "rgba(56, 30, 6, 0.7)");
    root.setProperty("--fluid-lens-connecting-aura", "rgba(245, 158, 11, 0.38)");
    root.setProperty("--fluid-lens-connecting-ink", "#fff7db");
    root.setProperty("--fluid-lens-connecting-ink-glow", "rgba(251, 191, 36, 0.42)");
    root.setProperty("--fluid-lens-connecting-rim", "rgba(252, 211, 77, 0.88)");
    root.setProperty("--fluid-lens-connecting-rim-2", "rgba(245, 158, 11, 0.66)");
    root.setProperty("--fluid-lens-connecting-caustic", "rgba(254, 240, 188, 0.76)");
    root.setProperty("--fluid-lens-connecting-pulse", "rgba(251, 191, 36, 0.62)");
    root.setProperty("--fluid-lens-error-glow", "rgba(248, 113, 113, 0.42)");
    root.setProperty("--fluid-lens-error-mid", "rgba(104, 22, 28, 0.62)");
    root.setProperty("--fluid-lens-error-edge", "rgba(64, 14, 18, 0.7)");
    root.setProperty("--fluid-lens-error-aura", "rgba(248, 113, 113, 0.38)");
    root.setProperty("--fluid-lens-error-ink", "#fff0f0");
    root.setProperty("--fluid-lens-error-ink-glow", "rgba(248, 113, 113, 0.44)");
    root.setProperty("--fluid-lens-error-rim", "rgba(252, 165, 165, 0.88)");
    root.setProperty("--fluid-lens-error-rim-2", "rgba(248, 113, 113, 0.62)");
    root.setProperty("--fluid-lens-error-caustic", "rgba(254, 226, 226, 0.76)");
    root.setProperty("--fluid-lens-error-pulse", "rgba(248, 113, 113, 0.6)");

    // Flowing aurora silk ribbons + volumetric Gaussian clouds (Dark — pure GPU CSS + cached SVG veil).
    root.setProperty("--fluid-wave-1", oklchToHex(0.68, blob1C, h));
    root.setProperty("--fluid-wave-2", oklchToHex(0.7, blob2C, h2));
    root.setProperty("--fluid-wave-3", oklchToHex(0.66, blob3C, hAurora3));
    root.setProperty("--fluid-wave-core", oklchToHex(0.86, isNeutral ? 0.012 : Math.min(0.09, pc * 0.42), h2));
    root.setProperty("--fluid-blob-1", buildGaussianBlob(0.58, blob1C, h, 0.36));
    root.setProperty("--fluid-blob-2", buildGaussianBlob(0.6, blob2C, h2, 0.4));
    root.setProperty("--fluid-blob-3", buildGaussianBlob(0.56, blob3C, hAurora3, 0.32));
    root.setProperty("--fluid-ribbon-1", buildAuroraRibbon(0.7, blob1C, h, 0.6, blob2C, h2, 0.34));
    root.setProperty("--fluid-ribbon-2", buildAuroraRibbon(0.66, blob2C, h2, 0.56, blob3C, hAurora3, 0.28));
  } else {
    // Eye-friendly, toned misty-slate Light Mode (zero blinding white-out, crisp glass separation & bevel depth).
    const lightNc = isNeutral ? 0.008 : 0.024;
    const lightCardRef = oklchToHex(0.845, lightNc * 0.9, h);
    const accent = ensureContrastHex(0.44, pc * 0.94, h, lightCardRef, 4.8, "darken");
    const accentVivid = oklchToHex(0.58, isNeutral ? 0.018 : Math.max(0.14, Math.min(pc * 0.98, 0.21)), h);
    const onAccent = contrastInkForHex(accent, "#0a1220", "#ffffff");
    const accent2 = ensureContrastHex(0.43, secC * 0.94, h2, lightCardRef, 4.8, "darken");
    const onSoft = ensureContrastHex(0.22, pc * 0.62, h, lightCardRef, 7.5, "darken");
    const onSoft2 = ensureContrastHex(0.24, secC * 0.64, h2, lightCardRef, 7.0, "darken");

    const primaryStart = ensureContrastHex(0.48, pc * 0.92, h, "#ffffff", 5.2, "darken");
    const primaryEnd = ensureContrastHex(0.4, pc * 0.94, h, "#ffffff", 6.5, "darken");
    const onPrimaryBtn = contrastInkForHex(primaryStart, "#0a1220", "#ffffff");

    const bgC1 = isNeutral ? 0.008 : 0.028;
    const bgC2 = isNeutral ? 0.008 : 0.024;
    const bgC3 = isNeutral ? 0.007 : 0.022;

    // Calm, eye-friendly dimmed pastel-mist canvas (L ~ 0.79–0.82) so frosted panels & white specular rims visibly pop.
    root.setProperty(
      "--fluid-canvas-bg",
      `linear-gradient(135deg, ${oklchToHex(0.805, bgC1, h)} 0%, ${oklchToHex(0.825, bgC2, h2)} 48%, ${oklchToHex(0.79, bgC3, h3)} 100%)`,
    );
    root.setProperty("--fluid-canvas-solid", oklchToHex(0.815, isNeutral ? 0.007 : 0.02, h));

    // Softly tinted frosted mist glass (zero glaring pure #ffffff sheets).
    root.setProperty("--fluid-surface-card", oklchToRgba(0.935, lightNc * 0.55, h, 0.64));
    root.setProperty("--fluid-surface-row", oklchToRgba(0.96, lightNc * 0.4, h, 0.68));
    root.setProperty("--fluid-surface-row-hover", oklchToRgba(0.975, lightNc * 0.3, h, 0.86));
    root.setProperty("--fluid-surface-pane", oklchToRgba(0.945, lightNc * 0.45, h, 0.82));
    root.setProperty("--fluid-sidebar-bg", oklchToRgba(0.93, lightNc * 0.55, h, 0.6));
    root.setProperty("--fluid-floating-bg", oklchToRgba(0.955, lightNc * 0.4, h, 0.9));

    // Visible outer glass definition + bright top-left specular refraction on toned mist canvas.
    root.setProperty("--fluid-rim-top", "rgba(255, 255, 255, 0.8)");
    root.setProperty("--fluid-rim-left", "rgba(255, 255, 255, 0.64)");
    root.setProperty("--fluid-rim-right", "rgba(15, 23, 42, 0.11)");
    root.setProperty("--fluid-rim-bottom", "rgba(15, 23, 42, 0.13)");
    root.setProperty("--fluid-bevel-tl", "rgba(255, 255, 255, 0.84)");
    root.setProperty("--fluid-bevel-left", "rgba(255, 255, 255, 0.64)");
    root.setProperty("--fluid-bevel-br", "rgba(15, 23, 42, 0.06)");
    root.setProperty("--fluid-bevel-glow", "rgba(255, 255, 255, 0.45)");
    root.setProperty("--fluid-floating-rim", "rgba(255, 255, 255, 0.84)");
    root.setProperty(
      "--fluid-card-sheen",
      "linear-gradient(148deg, rgba(255, 255, 255, 0.34) 0%, rgba(255, 255, 255, 0.05) 48%, rgba(15, 23, 42, 0.025) 100%)",
    );
    root.setProperty(
      "--fluid-capsule-sheen",
      "linear-gradient(180deg, rgba(255, 255, 255, 0.46) 0%, rgba(255, 255, 255, 0.08) 58%, rgba(15, 23, 42, 0.02) 100%)",
    );

    // Server capsules & selected soft accent wash (high WCAG AA contrast on toned mist glass).
    root.setProperty(
      "--fluid-capsule-selected-bg",
      `linear-gradient(112deg, ${oklchToRgba(0.955, lightNc * 0.35, h, 0.84)} 0%, ${oklchToRgba(0.72, pc * 0.72, h, 0.24)} 100%)`,
    );
    root.setProperty(
      "--fluid-capsule-selected-hover-bg",
      `linear-gradient(112deg, ${oklchToRgba(0.965, lightNc * 0.3, h, 0.9)} 0%, ${oklchToRgba(0.7, pc * 0.76, h, 0.3)} 100%)`,
    );
    root.setProperty("--fluid-capsule-selected-glow", oklchToRgba(0.56, pc * 0.76, h, 0.2));
    root.setProperty("--fluid-capsule-selected-rim", oklchToRgba(0.46, pc * 0.68, h, 0.32));

    // Unified neutral glass pill tokens (distinct soft mist capsules, clearly legible).
    root.setProperty("--fluid-glass-pill-bg", oklchToRgba(0.95, lightNc * 0.4, h, 0.64));
    root.setProperty("--fluid-glass-pill-hover-bg", oklchToRgba(0.975, lightNc * 0.3, h, 0.84));
    root.setProperty("--fluid-glass-pill-ink", "#142033");

    root.setProperty("--fluid-progress-track", "rgba(15, 23, 42, 0.14)");
    root.setProperty("--fluid-scroll-thumb", "rgba(15, 23, 42, 0.28)");
    root.setProperty("--fluid-scroll-thumb-hover", "rgba(15, 23, 42, 0.46)");
    root.setProperty("--fluid-switch-track-off", "rgba(15, 23, 42, 0.2)");
    root.setProperty("--fluid-switch-thumb-off", "#35455e");

    // Eye-friendly solid-fallback light surfaces (no harsh pure #ffffff).
    root.setProperty("--fluid-card-solid", oklchToHex(0.885, lightNc * 0.6, h));
    root.setProperty("--fluid-row-solid", oklchToHex(0.925, lightNc * 0.45, h));
    root.setProperty("--fluid-row-hover-solid", oklchToHex(0.955, lightNc * 0.35, h));
    root.setProperty("--fluid-pane-solid", oklchToHex(0.915, lightNc * 0.45, h));
    root.setProperty("--fluid-sidebar-solid", oklchToHex(0.87, lightNc * 0.65, h));
    root.setProperty("--fluid-floating-solid", oklchToHex(0.93, lightNc * 0.4, h));
    root.setProperty("--fluid-pill-solid", oklchToHex(0.925, lightNc * 0.45, h));
    root.setProperty("--fluid-pill-hover-solid", oklchToHex(0.955, lightNc * 0.35, h));
    root.setProperty(
      "--fluid-capsule-selected-solid",
      oklchToHex(0.84, isNeutral ? 0.014 : Math.min(0.062, pc * 0.34), h),
    );
    root.setProperty(
      "--fluid-capsule-selected-hover-solid",
      oklchToHex(0.805, isNeutral ? 0.016 : Math.min(0.072, pc * 0.4), h),
    );
    root.setProperty("--fluid-seg-active-solid", oklchToHex(0.965, lightNc * 0.3, h));
    root.setProperty("--fluid-nav-active-solid", oklchToHex(0.945, lightNc * 0.35, h));
    root.setProperty(
      "--fluid-badge-info-solid",
      oklchToHex(0.86, isNeutral ? 0.012 : Math.min(0.055, pc * 0.3), h),
    );
    const fabStart = ensureContrastHex(0.5, pc * 0.92, h, "#ffffff", 4.9, "darken");
    const fabEnd = ensureContrastHex(0.42, pc * 0.94, h, "#ffffff", 6.2, "darken");
    const fabHoverStart = ensureContrastHex(0.53, pc * 0.92, h, "#ffffff", 4.6, "darken");
    const fabHoverEnd = ensureContrastHex(0.45, pc * 0.94, h, "#ffffff", 5.8, "darken");
    const fabActiveStart = ensureContrastHex(0.45, pc * 0.92, h, "#ffffff", 5.8, "darken");
    const fabActiveEnd = ensureContrastHex(0.38, pc * 0.94, h, "#ffffff", 7.0, "darken");
    root.setProperty("--fluid-fab-solid", fabStart);
    root.setProperty("--fluid-fab-hover-solid", fabHoverStart);
    root.setProperty("--fluid-fab-active-solid", fabActiveStart);

    root.setProperty("--fluid-accent", accent);
    root.setProperty("--fluid-accent-vivid", accentVivid);
    root.setProperty("--fluid-on-accent", onAccent);

    // `+ Add` luminous primary CTA glass capsule (distinct accent fill vs calm frosted white active nav pill).
    root.setProperty(
      "--fluid-fab-bg",
      `linear-gradient(135deg, ${fabStart} 0%, ${fabEnd} 100%)`,
    );
    root.setProperty(
      "--fluid-fab-hover-bg",
      `linear-gradient(135deg, ${fabHoverStart} 0%, ${fabHoverEnd} 100%)`,
    );
    root.setProperty(
      "--fluid-fab-active-bg",
      `linear-gradient(135deg, ${fabActiveStart} 0%, ${fabActiveEnd} 100%)`,
    );
    root.setProperty("--fluid-on-fab", "#ffffff");
    root.setProperty("--fluid-fab-border", oklchToRgba(0.36, pc * 0.72, h, 0.36));
    root.setProperty("--fluid-fab-shadow", `0 6px 16px -6px ${oklchToRgba(0.44, pc * 0.84, h, 0.42)}`);

    root.setProperty("--fluid-primary-btn-bg", `linear-gradient(135deg, ${primaryStart}, ${primaryEnd})`);
    root.setProperty("--fluid-primary-btn-hover-bg", `linear-gradient(135deg, ${oklchToHex(0.51, pc * 0.92, h)}, ${oklchToHex(0.43, pc * 0.94, h)})`);
    root.setProperty("--fluid-primary-btn-active-bg", `linear-gradient(135deg, ${oklchToHex(0.43, pc * 0.92, h)}, ${oklchToHex(0.36, pc * 0.94, h)})`);
    root.setProperty("--fluid-on-primary-btn", onPrimaryBtn);

    root.setProperty("--fluid-accent-soft", oklchToRgba(0.62, pc * 0.78, h, 0.22));
    root.setProperty("--fluid-accent-soft-hover", oklchToRgba(0.58, pc * 0.82, h, 0.3));
    root.setProperty("--fluid-accent-soft-active", oklchToRgba(0.54, pc * 0.86, h, 0.36));
    root.setProperty("--fluid-accent-border", oklchToRgba(0.48, pc * 0.66, h, 0.34));
    root.setProperty("--fluid-accent-on-soft", onSoft);
    root.setProperty("--fluid-accent-2", accent2);
    root.setProperty("--fluid-accent-2-soft", oklchToRgba(0.62, secC * 0.74, h2, 0.2));
    root.setProperty("--fluid-accent-2-border", oklchToRgba(0.48, secC * 0.66, h2, 0.32));
    root.setProperty("--fluid-accent-2-on-soft", onSoft2);

    root.setProperty("--fluid-surface-subtle", "rgba(15, 23, 42, 0.065)");
    root.setProperty("--fluid-surface-hover", "rgba(15, 23, 42, 0.105)");
    root.setProperty("--fluid-surface-active", oklchToRgba(0.54, secC * 0.42, h2, 0.2));
    root.setProperty("--fluid-border-card", "rgba(15, 23, 42, 0.15)");
    root.setProperty("--fluid-border-subtle", "rgba(15, 23, 42, 0.11)");
    root.setProperty("--fluid-border-strong", "rgba(15, 23, 42, 0.24)");
    root.setProperty("--fluid-border-input", "rgba(15, 23, 42, 0.22)");
    root.setProperty("--fluid-floating-shadow", `0 18px 42px -10px ${oklchToRgba(0.24, isNeutral ? 0.015 : 0.045, h, 0.24)}`);

    // Active sidebar glass pill (clean frosted mist surface with subtle tint vs vibrant `+ Add` CTA) & segmented thumb.
    root.setProperty(
      "--fluid-nav-active-bg",
      `linear-gradient(115deg, ${oklchToRgba(0.975, lightNc * 0.28, h, 0.9)} 0%, ${oklchToRgba(0.76, pc * 0.56, h, 0.18)} 100%)`,
    );
    root.setProperty("--fluid-nav-active-border", "rgba(15, 23, 42, 0.12)");
    root.setProperty(
      "--fluid-nav-active-shadow",
      "0 4px 12px -4px rgba(15, 23, 42, 0.11), inset 1px 1px 0 0 rgba(255, 255, 255, 0.92)",
    );
    root.setProperty("--fluid-seg-active-bg", oklchToRgba(0.965, lightNc * 0.3, h, 0.9));
    root.setProperty("--fluid-seg-active-border", "rgba(15, 23, 42, 0.12)");
    root.setProperty(
      "--fluid-seg-active-shadow",
      "0 2px 8px -3px rgba(15, 23, 42, 0.14), inset 0 1px 0 0 rgba(255, 255, 255, 0.95)",
    );

    // 3D Optical Glass Connect Lens tokens (Light — sculpted, clearly defined crystal dome, never white-on-white).
    root.setProperty("--fluid-lens-core-glow", oklchToRgba(0.64, pc * 0.88, h, 0.46));
    root.setProperty("--fluid-lens-core-mid", oklchToRgba(0.92, lightNc * 0.55, h, 0.66));
    root.setProperty("--fluid-lens-core-edge", oklchToRgba(0.78, lightNc * 1.15, h, 0.72));
    root.setProperty("--fluid-lens-aura", oklchToRgba(0.6, pc * 0.88, h, 0.42));
    root.setProperty("--fluid-lens-rim-accent", oklchToRgba(0.52, isNeutral ? 0.02 : pc * 0.84, h, 0.82));
    root.setProperty("--fluid-lens-rim-accent-2", oklchToRgba(0.54, isNeutral ? 0.018 : secC * 0.78, h2, 0.68));
    root.setProperty("--fluid-lens-caustic", "rgba(255, 255, 255, 0.88)");
    root.setProperty("--fluid-lens-ink", ensureContrastHex(0.24, isNeutral ? 0.012 : pc * 0.62, h, lightCardRef, 7.2, "darken"));
    root.setProperty("--fluid-lens-ink-glow", "rgba(255, 255, 255, 0.72)");
    root.setProperty("--fluid-lens-connected-glow", "rgba(16, 185, 129, 0.46)");
    root.setProperty("--fluid-lens-connected-mid", "rgba(186, 245, 218, 0.72)");
    root.setProperty("--fluid-lens-connected-edge", "rgba(74, 212, 162, 0.66)");
    root.setProperty("--fluid-lens-connected-aura", "rgba(16, 185, 129, 0.36)");
    root.setProperty("--fluid-lens-connected-ink", "#043927");
    root.setProperty("--fluid-lens-connected-ink-glow", "rgba(255, 255, 255, 0.74)");
    root.setProperty("--fluid-lens-connected-rim", "rgba(16, 185, 129, 0.82)");
    root.setProperty("--fluid-lens-connected-rim-2", "rgba(45, 212, 191, 0.62)");
    root.setProperty("--fluid-lens-connected-caustic", "rgba(255, 255, 255, 0.86)");
    root.setProperty("--fluid-lens-connected-pulse", "rgba(16, 185, 129, 0.64)");
    root.setProperty("--fluid-lens-connecting-glow", "rgba(245, 158, 11, 0.38)");
    root.setProperty("--fluid-lens-connecting-mid", "rgba(254, 240, 190, 0.76)");
    root.setProperty("--fluid-lens-connecting-edge", "rgba(246, 200, 96, 0.68)");
    root.setProperty("--fluid-lens-connecting-aura", "rgba(245, 158, 11, 0.32)");
    root.setProperty("--fluid-lens-connecting-ink", "#5c2802");
    root.setProperty("--fluid-lens-connecting-ink-glow", "rgba(255, 255, 255, 0.76)");
    root.setProperty("--fluid-lens-connecting-rim", "rgba(217, 119, 6, 0.78)");
    root.setProperty("--fluid-lens-connecting-rim-2", "rgba(245, 158, 11, 0.58)");
    root.setProperty("--fluid-lens-connecting-caustic", "rgba(255, 255, 255, 0.84)");
    root.setProperty("--fluid-lens-connecting-pulse", "rgba(245, 158, 11, 0.62)");
    root.setProperty("--fluid-lens-error-glow", "rgba(239, 68, 68, 0.34)");
    root.setProperty("--fluid-lens-error-mid", "rgba(254, 215, 215, 0.76)");
    root.setProperty("--fluid-lens-error-edge", "rgba(248, 152, 152, 0.66)");
    root.setProperty("--fluid-lens-error-aura", "rgba(239, 68, 68, 0.3)");
    root.setProperty("--fluid-lens-error-ink", "#691010");
    root.setProperty("--fluid-lens-error-ink-glow", "rgba(255, 255, 255, 0.76)");
    root.setProperty("--fluid-lens-error-rim", "rgba(220, 38, 38, 0.76)");
    root.setProperty("--fluid-lens-error-rim-2", "rgba(248, 113, 113, 0.56)");
    root.setProperty("--fluid-lens-error-caustic", "rgba(255, 255, 255, 0.84)");
    root.setProperty("--fluid-lens-error-pulse", "rgba(239, 68, 68, 0.58)");

    // Richer, clearly visible silk aurora waves over the calm misty Light backdrop (no washed-out glare).
    root.setProperty("--fluid-wave-1", oklchToHex(0.64, blob1C * 0.88, h));
    root.setProperty("--fluid-wave-2", oklchToHex(0.66, blob2C * 0.86, h2));
    root.setProperty("--fluid-wave-3", oklchToHex(0.63, blob3C * 0.84, hAurora3));
    root.setProperty("--fluid-wave-core", oklchToHex(0.96, isNeutral ? 0.005 : 0.025, h2));
    root.setProperty("--fluid-blob-1", buildGaussianBlob(0.68, blob1C * 0.84, h, 0.36));
    root.setProperty("--fluid-blob-2", buildGaussianBlob(0.7, blob2C * 0.82, h2, 0.34));
    root.setProperty("--fluid-blob-3", buildGaussianBlob(0.68, blob3C * 0.78, hAurora3, 0.26));
    root.setProperty("--fluid-ribbon-1", buildAuroraRibbon(0.7, blob1C * 0.86, h, 0.68, blob2C * 0.82, h2, 0.34));
    root.setProperty("--fluid-ribbon-2", buildAuroraRibbon(0.68, blob2C * 0.84, h2, 0.66, blob3C * 0.8, hAurora3, 0.28));
  }
}
