//! Independent OKLCH accent & aurora palette generator for Liquid Fluid.
//! Writes strictly to `--fluid-*` custom properties so tokens can never leak into Material 3.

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
  const h2 = wrapHue(h + 40);
  const h3 = wrapHue(h - 38);
  const c1 = isNeutral ? 0.018 : 0.16;
  const c2 = isNeutral ? 0.016 : 0.15;
  if (isDark) {
    return `linear-gradient(135deg, ${oklchToHex(0.135, isNeutral ? 0.004 : 0.01, h)}, ${oklchToRgba(0.62, c1, h, 0.46)} 52%, ${oklchToRgba(0.64, c2, h2, 0.44)})`;
  }
  const lc1 = isNeutral ? 0.012 : 0.055;
  const lc2 = isNeutral ? 0.014 : 0.075;
  const lc3 = isNeutral ? 0.012 : 0.06;
  return `linear-gradient(135deg, ${oklchToHex(0.9, lc1, h3)}, ${oklchToHex(0.88, lc2, h)} 52%, ${oklchToHex(0.9, lc3, h2)})`;
}

/** Return OKLCH-calibrated Liquid Fluid aurora swatch & mini-mockup colors for a given seed + mode. */
export function getFluidSwatchTokens(seedHex: string, isDark: boolean) {
  const { c: seedC, h: rawH } = hexToOklch(seedHex, DEFAULT_FLUID_ACCENT);
  const isNeutral = seedC < 0.035;
  const h = isNeutral ? 250 : rawH;
  const h2 = wrapHue(h + 40);
  const h3 = wrapHue(h - 38);
  const pc = isNeutral ? 0.014 : Math.max(0.12, Math.min(seedC, 0.21));
  const nc = isNeutral ? 0.004 : 0.01;
  const secC = isNeutral ? 0.012 : Math.max(0.09, Math.min(0.17, pc * 0.82));

  const orbStop1 = oklchToHex(isDark ? 0.72 : 0.66, isNeutral ? 0.018 : Math.min(0.21, pc * 0.96), h);
  const orbStop2 = oklchToHex(isDark ? 0.68 : 0.63, isNeutral ? 0.016 : Math.min(0.18, secC * 0.94), h2);
  const orbStop3 = oklchToHex(isDark ? 0.56 : 0.58, isNeutral ? 0.015 : Math.min(0.16, secC * 0.86), h3);
  const vivid = isDark
    ? oklchToHex(0.74, isNeutral ? 0.022 : Math.min(0.21, pc * 0.95), h)
    : oklchToHex(0.63, isNeutral ? 0.018 : Math.max(0.14, Math.min(pc * 0.98, 0.21)), h);

  return {
    vivid,
    accent2: oklchToHex(isDark ? 0.78 : 0.58, secC * 0.88, h2),
    onVivid: contrastInkForHex(vivid, "#0b1324", "#ffffff"),
    orbGradient: `radial-gradient(circle at 30% 26%, rgba(255, 255, 255, ${isDark ? 0.36 : 0.52}) 0%, transparent 48%), linear-gradient(135deg, ${orbStop1} 0%, ${orbStop2} 54%, ${orbStop3} 100%)`,
    glassCard: isDark ? oklchToRgba(0.18, nc * 1.15, h, 0.72) : "rgba(255, 255, 255, 0.78)",
    glassRow: isDark ? oklchToRgba(0.24, nc * 1.2, h, 0.78) : "rgba(255, 255, 255, 0.92)",
    glassBorder: isDark ? oklchToRgba(0.9, nc * 1.4, h, 0.16) : oklchToRgba(0.32, isNeutral ? 0.01 : 0.035, h, 0.12),
    orbFill: isDark ? oklchToRgba(0.24, nc * 1.4, h, 0.86) : "rgba(255, 255, 255, 0.92)",
    ink: isDark ? "#f4f7ff" : "#0b1324",
  };
}

function buildGaussianBlob(l: number, c: number, h: number, peakAlpha: number): string {
  const a1 = +peakAlpha.toFixed(3);
  const a2 = +(peakAlpha * 0.72).toFixed(3);
  const a3 = +(peakAlpha * 0.34).toFixed(3);
  const a4 = +(peakAlpha * 0.1).toFixed(3);
  return `radial-gradient(circle, ${oklchToRgba(l, c, h, a1)} 0%, ${oklchToRgba(l, c, h, a2)} 24%, ${oklchToRgba(l, c, h, a3)} 48%, ${oklchToRgba(l, c, h, a4)} 65%, transparent 76%)`;
}

/** Generate Liquid Fluid accent, aurora blob, surface, border, and shadow tokens under `--fluid-*` on `<html>`. */
export function applyLiquidFluidPalette(seedHex: string, mode: "dark" | "light") {
  const { c: seedC, h: rawH } = hexToOklch(seedHex, DEFAULT_FLUID_ACCENT);
  const root = document.documentElement.style;
  const isNeutral = seedC < 0.035;
  // Use crisp cool-slate hue for monochrome/neutral seeds so OKLCH h=0 never turns magenta.
  const h = isNeutral ? 250 : rawH;
  const pc = isNeutral ? 0.014 : Math.max(0.12, Math.min(seedC, 0.21));
  const nc = isNeutral ? 0.004 : 0.01;
  const h2 = wrapHue(h + 40);
  const h3 = wrapHue(h - 38);
  const secC = isNeutral ? 0.012 : Math.max(0.09, Math.min(0.17, pc * 0.82));

  // Derive blob chromas from pc/secC so neutral seeds produce smoky silver aurora instead of hot pink.
  const blob1C = isNeutral ? 0.018 : Math.min(0.17, pc * 0.9);
  const blob2C = isNeutral ? 0.015 : Math.min(0.15, secC * 0.94);
  const blob3C = isNeutral ? 0.014 : Math.min(0.14, secC * 0.88);

  if (mode === "dark") {
    const canvasBg = oklchToHex(0.135, nc, h);
    const canvasSolid = oklchToHex(0.15, nc, h);
    const cardSolid = oklchToHex(0.178, nc * 1.1, h);

    const accent = ensureContrastHex(0.75, pc * 0.85, h, cardSolid, 6.2, "lighten");
    const accentVivid = oklchToHex(0.72, isNeutral ? 0.022 : Math.min(0.21, pc * 0.95), h);
    const onAccent = contrastInkForHex(accent, "#0b1324", "#ffffff");
    const accent2 = ensureContrastHex(0.78, secC * 0.82, h2, cardSolid, 6.0, "lighten");
    const onSoft = ensureContrastHex(0.93, pc * 0.2, h, cardSolid, 7.2, "lighten");
    const onSoft2 = ensureContrastHex(0.92, secC * 0.36, h2, cardSolid, 7.0, "lighten");

    const fabStart = ensureContrastHex(0.76, pc * 0.9, h, "#0b1324", 6.5, "lighten");
    const fabEnd = ensureContrastHex(0.68, pc * 0.92, h, "#0b1324", 5.5, "lighten");
    const onFab = contrastInkForHex(fabEnd, "#0b1324", "#ffffff");

    root.setProperty("--fluid-canvas-bg", canvasBg);
    root.setProperty("--fluid-canvas-solid", canvasSolid);

    // Hue-harmonized translucent obsidian glass surfaces so aurora currents breathe through.
    root.setProperty("--fluid-surface-card", oklchToRgba(0.175, nc * 1.15, h, 0.68));
    root.setProperty("--fluid-surface-row", oklchToRgba(0.22, nc * 1.15, h, 0.72));
    root.setProperty("--fluid-surface-row-hover", oklchToRgba(0.27, nc * 1.2, h, 0.84));
    root.setProperty("--fluid-surface-pane", oklchToRgba(0.14, nc, h, 0.84));
    root.setProperty("--fluid-sidebar-bg", oklchToRgba(0.16, nc * 1.1, h, 0.62));
    root.setProperty("--fluid-floating-bg", oklchToRgba(0.195, nc * 1.1, h, 0.86));
    root.setProperty("--fluid-floating-rim", oklchToRgba(0.95, isNeutral ? 0.005 : pc * 0.16, h, 0.18));
    root.setProperty("--fluid-card-rim", oklchToRgba(0.96, isNeutral ? 0.004 : pc * 0.14, h, 0.12));
    root.setProperty("--fluid-row-rim", "rgba(255, 255, 255, 0.055)");
    root.setProperty(
      "--fluid-card-sheen",
      "linear-gradient(180deg, rgba(255, 255, 255, 0.045) 0%, rgba(255, 255, 255, 0) 44%)",
    );
    root.setProperty("--fluid-progress-track", "rgba(255, 255, 255, 0.1)");
    root.setProperty("--fluid-scroll-thumb", oklchToRgba(0.86, nc * 1.4, h, 0.24));
    root.setProperty("--fluid-scroll-thumb-hover", oklchToRgba(0.88, nc * 1.6, h, 0.38));
    root.setProperty("--fluid-switch-track-off", oklchToRgba(0.86, nc * 1.2, h, 0.16));
    root.setProperty("--fluid-switch-thumb-off", oklchToRgba(0.9, nc, h, 0.74));

    // Harmonized solid-fallback dark surfaces.
    root.setProperty("--fluid-card-solid", cardSolid);
    root.setProperty("--fluid-row-solid", oklchToHex(0.215, nc * 1.1, h));
    root.setProperty("--fluid-row-hover-solid", oklchToHex(0.265, nc * 1.2, h));
    root.setProperty("--fluid-pane-solid", oklchToHex(0.145, nc, h));
    root.setProperty("--fluid-sidebar-solid", oklchToHex(0.155, nc * 1.1, h));
    root.setProperty("--fluid-floating-solid", oklchToHex(0.195, nc * 1.1, h));

    root.setProperty("--fluid-accent", accent);
    root.setProperty("--fluid-accent-vivid", accentVivid);
    root.setProperty("--fluid-on-accent", onAccent);
    root.setProperty("--fluid-fab-bg", `linear-gradient(135deg, ${fabStart}, ${fabEnd})`);
    root.setProperty("--fluid-fab-hover-bg", `linear-gradient(135deg, ${oklchToHex(0.79, pc * 0.9, h)}, ${oklchToHex(0.71, pc * 0.92, h)})`);
    root.setProperty("--fluid-fab-active-bg", `linear-gradient(135deg, ${oklchToHex(0.72, pc * 0.9, h)}, ${oklchToHex(0.64, pc * 0.92, h)})`);
    root.setProperty("--fluid-on-fab", onFab);
    root.setProperty("--fluid-fab-shadow", `0 6px 18px -6px ${oklchToRgba(0.64, pc * 0.9, h, 0.42)}`);

    root.setProperty("--fluid-accent-soft", oklchToRgba(0.68, pc * 0.85, h, 0.19));
    root.setProperty("--fluid-accent-soft-hover", oklchToRgba(0.7, pc * 0.88, h, 0.27));
    root.setProperty("--fluid-accent-soft-active", oklchToRgba(0.72, pc * 0.9, h, 0.34));
    root.setProperty("--fluid-accent-border", oklchToRgba(0.74, pc * 0.85, h, 0.48));
    root.setProperty("--fluid-accent-on-soft", onSoft);
    root.setProperty("--fluid-accent-2", accent2);
    root.setProperty("--fluid-accent-2-soft", oklchToRgba(0.72, secC * 0.82, h2, 0.17));
    root.setProperty("--fluid-accent-2-border", oklchToRgba(0.76, secC * 0.82, h2, 0.44));
    root.setProperty("--fluid-accent-2-on-soft", onSoft2);

    root.setProperty("--fluid-surface-subtle", oklchToRgba(0.78, nc * 2.2, h, 0.09));
    root.setProperty("--fluid-surface-hover", oklchToRgba(0.8, nc * 2.2, h, 0.14));
    root.setProperty("--fluid-surface-active", oklchToRgba(0.72, secC * 0.5, h2, 0.22));
    root.setProperty("--fluid-border-card", oklchToRgba(0.88, nc * 1.4, h, 0.13));
    root.setProperty("--fluid-border-subtle", oklchToRgba(0.88, nc * 1.2, h, 0.08));
    root.setProperty("--fluid-border-strong", oklchToRgba(0.84, isNeutral ? 0.012 : pc * 0.42, h, 0.28));
    root.setProperty("--fluid-border-input", oklchToRgba(0.88, nc * 1.4, h, 0.16));
    root.setProperty("--fluid-floating-shadow", "0 16px 40px -10px rgba(0, 0, 0, 0.62)");

    // Nav active glass pill, segmented glass thumb & Connect orb optical tokens (Dark).
    root.setProperty("--fluid-nav-active-bg", oklchToRgba(0.32, nc * 1.6, h, 0.52));
    root.setProperty("--fluid-nav-active-border", oklchToRgba(0.9, nc * 1.4, h, 0.16));
    root.setProperty(
      "--fluid-nav-active-shadow",
      "0 4px 14px -4px rgba(0, 0, 0, 0.42), inset 0 1px 0 0 rgba(255, 255, 255, 0.11)",
    );
    root.setProperty("--fluid-seg-active-bg", oklchToRgba(0.68, pc * 0.85, h, 0.24));
    root.setProperty("--fluid-seg-active-border", oklchToRgba(0.76, pc * 0.85, h, 0.42));
    root.setProperty(
      "--fluid-seg-active-shadow",
      "0 2px 10px -3px rgba(0, 0, 0, 0.45), inset 0 1px 0 0 rgba(255, 255, 255, 0.14)",
    );
    root.setProperty("--fluid-orb-idle-top", oklchToRgba(0.3, nc * 1.6, h, 0.82));
    root.setProperty("--fluid-orb-idle-bottom", oklchToRgba(0.17, nc * 1.2, h, 0.92));
    root.setProperty("--fluid-orb-idle-bloom", oklchToRgba(0.66, pc * 0.9, h, 0.34));
    root.setProperty("--fluid-orb-specular", "rgba(255, 255, 255, 0.24)");
    root.setProperty("--fluid-orb-connected-top", "rgba(32, 210, 146, 0.44)");
    root.setProperty("--fluid-orb-connected-bottom", "rgba(5, 118, 82, 0.34)");
    root.setProperty("--fluid-orb-connected-ink", "#ecfdf5");
    root.setProperty("--fluid-orb-connecting-top", "rgba(251, 191, 36, 0.34)");
    root.setProperty("--fluid-orb-connecting-bottom", "rgba(180, 83, 9, 0.24)");
    root.setProperty("--fluid-orb-error-top", "rgba(248, 113, 113, 0.36)");
    root.setProperty("--fluid-orb-error-bottom", "rgba(153, 27, 27, 0.26)");

    root.setProperty("--fluid-blob-1", buildGaussianBlob(0.64, blob1C, h, 0.48));
    root.setProperty("--fluid-blob-2", buildGaussianBlob(0.65, blob2C, h2, 0.46));
    root.setProperty("--fluid-blob-3", buildGaussianBlob(0.68, blob3C, h3, 0.38));
  } else {
    // Worst-case slightly tinted light card reference so text inks pass WCAG AA (>= 4.7:1) everywhere.
    const lightCardRef = "#edf3fa";
    const accent = ensureContrastHex(0.49, pc * 0.92, h, lightCardRef, 4.7, "darken");
    // Vibrant, clean graphic accent for large strokes, hero ring, and borders (never muddy olive/brown).
    const accentVivid = oklchToHex(0.63, isNeutral ? 0.018 : Math.max(0.14, Math.min(pc * 0.98, 0.21)), h);
    const onAccent = contrastInkForHex(accent, "#0b1324", "#ffffff");
    const accent2 = ensureContrastHex(0.48, secC * 0.92, h2, lightCardRef, 4.7, "darken");
    const onSoft = ensureContrastHex(0.27, pc * 0.65, h, "#e6eef8", 7.0, "darken");
    const onSoft2 = ensureContrastHex(0.29, secC * 0.68, h2, "#e6eef8", 6.5, "darken");

    const fabStart = ensureContrastHex(0.53, pc * 0.95, h, "#ffffff", 4.6, "darken");
    const fabEnd = ensureContrastHex(0.45, pc * 0.96, h, "#ffffff", 5.8, "darken");
    const onFab = contrastInkForHex(fabStart, "#0b1324", "#ffffff");

    const bgC1 = isNeutral ? 0.01 : 0.042;
    const bgC2 = isNeutral ? 0.009 : 0.038;
    const bgC3 = isNeutral ? 0.009 : 0.036;

    // Richer, denser pastel mesh backdrop so translucent frosted cards read as a distinct glass layer.
    root.setProperty(
      "--fluid-canvas-bg",
      `linear-gradient(135deg, ${oklchToHex(0.895, bgC1, h)} 0%, ${oklchToHex(0.905, bgC2, h2)} 52%, ${oklchToHex(0.898, bgC3, h3)} 100%)`,
    );
    root.setProperty("--fluid-canvas-solid", oklchToHex(0.91, isNeutral ? 0.008 : 0.024, h));

    root.setProperty("--fluid-surface-card", "rgba(255, 255, 255, 0.72)");
    root.setProperty("--fluid-surface-row", "rgba(255, 255, 255, 0.8)");
    root.setProperty("--fluid-surface-row-hover", "rgba(255, 255, 255, 0.94)");
    root.setProperty("--fluid-surface-pane", "rgba(255, 255, 255, 0.86)");
    root.setProperty("--fluid-sidebar-bg", "rgba(255, 255, 255, 0.68)");
    root.setProperty("--fluid-floating-bg", "rgba(255, 255, 255, 0.9)");
    root.setProperty("--fluid-floating-rim", "rgba(255, 255, 255, 0.96)");
    root.setProperty("--fluid-card-rim", "rgba(255, 255, 255, 0.92)");
    root.setProperty("--fluid-row-rim", "rgba(255, 255, 255, 0.84)");
    root.setProperty(
      "--fluid-card-sheen",
      "linear-gradient(180deg, rgba(255, 255, 255, 0.42) 0%, rgba(255, 255, 255, 0) 48%)",
    );
    root.setProperty("--fluid-progress-track", "rgba(15, 23, 42, 0.09)");
    root.setProperty("--fluid-scroll-thumb", "rgba(15, 23, 42, 0.26)");
    root.setProperty("--fluid-scroll-thumb-hover", "rgba(15, 23, 42, 0.42)");
    root.setProperty("--fluid-switch-track-off", "rgba(15, 23, 42, 0.18)");
    root.setProperty("--fluid-switch-thumb-off", "#475569");

    root.setProperty("--fluid-card-solid", "#f7f9fc");
    root.setProperty("--fluid-row-solid", "#ffffff");
    root.setProperty("--fluid-row-hover-solid", "#eef2f9");
    root.setProperty("--fluid-pane-solid", "#ffffff");
    root.setProperty("--fluid-sidebar-solid", "#eef2f8");
    root.setProperty("--fluid-floating-solid", "#ffffff");

    root.setProperty("--fluid-accent", accent);
    root.setProperty("--fluid-accent-vivid", accentVivid);
    root.setProperty("--fluid-on-accent", onAccent);
    root.setProperty("--fluid-fab-bg", `linear-gradient(135deg, ${fabStart}, ${fabEnd})`);
    root.setProperty("--fluid-fab-hover-bg", `linear-gradient(135deg, ${oklchToHex(0.56, pc * 0.95, h)}, ${oklchToHex(0.48, pc * 0.96, h)})`);
    root.setProperty("--fluid-fab-active-bg", `linear-gradient(135deg, ${oklchToHex(0.48, pc * 0.95, h)}, ${oklchToHex(0.41, pc * 0.96, h)})`);
    root.setProperty("--fluid-on-fab", onFab);
    root.setProperty("--fluid-fab-shadow", `0 6px 16px -6px ${oklchToRgba(0.48, pc * 0.9, h, 0.42)}`);

    root.setProperty("--fluid-accent-soft", oklchToRgba(0.62, pc * 0.85, h, 0.14));
    root.setProperty("--fluid-accent-soft-hover", oklchToRgba(0.58, pc * 0.88, h, 0.22));
    root.setProperty("--fluid-accent-soft-active", oklchToRgba(0.54, pc * 0.9, h, 0.28));
    root.setProperty("--fluid-accent-border", oklchToRgba(0.58, pc * 0.9, h, 0.4));
    root.setProperty("--fluid-accent-on-soft", onSoft);
    root.setProperty("--fluid-accent-2", accent2);
    root.setProperty("--fluid-accent-2-soft", oklchToRgba(0.62, secC * 0.82, h2, 0.14));
    root.setProperty("--fluid-accent-2-border", oklchToRgba(0.55, secC * 0.88, h2, 0.38));
    root.setProperty("--fluid-accent-2-on-soft", onSoft2);

    root.setProperty("--fluid-surface-subtle", oklchToRgba(0.45, pc * 0.35, h, 0.09));
    root.setProperty("--fluid-surface-hover", oklchToRgba(0.45, pc * 0.35, h, 0.15));
    root.setProperty("--fluid-surface-active", oklchToRgba(0.48, secC * 0.42, h2, 0.18));
    // Whisper-soft glass borders in Light Mode — elevation & specular highlight carry depth instead of 1px wireframe soup.
    root.setProperty("--fluid-border-card", oklchToRgba(0.32, isNeutral ? 0.01 : 0.035, h, 0.11));
    root.setProperty("--fluid-border-subtle", "rgba(15, 23, 42, 0.075)");
    root.setProperty("--fluid-border-strong", oklchToRgba(0.32, isNeutral ? 0.012 : 0.04, h, 0.19));
    root.setProperty("--fluid-border-input", oklchToRgba(0.32, isNeutral ? 0.01 : 0.035, h, 0.16));
    root.setProperty("--fluid-floating-shadow", `0 16px 38px -10px ${oklchToRgba(0.3, isNeutral ? 0.015 : 0.05, h, 0.2)}`);

    // Nav active glass pill, segmented glass thumb & Connect orb optical tokens (Light).
    root.setProperty("--fluid-nav-active-bg", "rgba(255, 255, 255, 0.82)");
    root.setProperty("--fluid-nav-active-border", oklchToRgba(0.32, isNeutral ? 0.01 : 0.035, h, 0.12));
    root.setProperty(
      "--fluid-nav-active-shadow",
      "0 4px 14px -4px rgba(15, 23, 42, 0.1), inset 0 1px 0 0 rgba(255, 255, 255, 0.96)",
    );
    root.setProperty("--fluid-seg-active-bg", "rgba(255, 255, 255, 0.92)");
    root.setProperty("--fluid-seg-active-border", oklchToRgba(0.32, isNeutral ? 0.01 : 0.035, h, 0.11));
    root.setProperty(
      "--fluid-seg-active-shadow",
      "0 2px 8px -2px rgba(15, 23, 42, 0.12), inset 0 1px 0 0 rgba(255, 255, 255, 0.98)",
    );
    root.setProperty("--fluid-orb-idle-top", "rgba(255, 255, 255, 0.96)");
    root.setProperty("--fluid-orb-idle-bottom", oklchToRgba(0.94, isNeutral ? 0.008 : 0.028, h, 0.84));
    root.setProperty("--fluid-orb-idle-bloom", oklchToRgba(0.64, pc * 0.9, h, 0.28));
    root.setProperty("--fluid-orb-specular", "rgba(255, 255, 255, 0.72)");
    root.setProperty("--fluid-orb-connected-top", "#0d8c60");
    root.setProperty("--fluid-orb-connected-bottom", "#046c4e");
    root.setProperty("--fluid-orb-connected-ink", "#ffffff");
    root.setProperty("--fluid-orb-connecting-top", "rgba(254, 243, 199, 0.96)");
    root.setProperty("--fluid-orb-connecting-bottom", "rgba(253, 230, 138, 0.84)");
    root.setProperty("--fluid-orb-error-top", "rgba(254, 226, 226, 0.96)");
    root.setProperty("--fluid-orb-error-bottom", "rgba(254, 202, 202, 0.84)");

    root.setProperty("--fluid-blob-1", buildGaussianBlob(0.72, blob1C, h, 0.5));
    root.setProperty("--fluid-blob-2", buildGaussianBlob(0.74, blob2C, h2, 0.45));
    root.setProperty("--fluid-blob-3", buildGaussianBlob(0.71, blob3C, h3, 0.42));
  }
}
