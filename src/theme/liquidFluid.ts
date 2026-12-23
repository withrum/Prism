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
  const { h } = hexToOklch(seedHex, DEFAULT_FLUID_ACCENT);
  const h2 = wrapHue(h + 40);
  const h3 = wrapHue(h - 38);
  if (isDark) {
    return `linear-gradient(135deg, #090b14, ${oklchToRgba(0.62, 0.16, h, 0.46)} 52%, ${oklchToRgba(0.64, 0.15, h2, 0.44)})`;
  }
  return `linear-gradient(135deg, ${oklchToHex(0.9, 0.055, h3)}, ${oklchToHex(0.88, 0.075, h)} 52%, ${oklchToHex(0.9, 0.06, h2)})`;
}

/** Generate Liquid Fluid accent, aurora blob, border, and shadow tokens under `--fluid-*` on `<html>`. */
export function applyLiquidFluidPalette(seedHex: string, mode: "dark" | "light") {
  const { c: seedC, h } = hexToOklch(seedHex, DEFAULT_FLUID_ACCENT);
  const root = document.documentElement.style;
  const isNeutral = seedC < 0.035;
  const pc = isNeutral ? Math.min(seedC + 0.015, 0.035) : Math.max(0.12, Math.min(seedC, 0.21));
  const h2 = wrapHue(h + 40);
  const h3 = wrapHue(h - 38);
  const secC = isNeutral ? 0.02 : Math.max(0.09, Math.min(0.17, pc * 0.82));

  if (mode === "dark") {
    const accent = oklchToHex(0.74, pc * 0.85, h);
    const accent2 = oklchToHex(0.78, secC * 0.82, h2);
    const onSoft = ensureContrastHex(0.93, pc * 0.22, h, "#141a30", 7, "lighten");

    root.setProperty("--fluid-canvas-bg", "#090b14");
    root.setProperty("--fluid-canvas-solid", "#0b0e18");

    root.setProperty("--fluid-accent", accent);
    root.setProperty("--fluid-on-accent", contrastInkForHex(accent, "#0b1324", "#ffffff"));
    root.setProperty("--fluid-accent-soft", oklchToRgba(0.68, pc * 0.85, h, 0.2));
    root.setProperty("--fluid-accent-border", oklchToRgba(0.74, pc * 0.85, h, 0.52));
    root.setProperty("--fluid-accent-on-soft", onSoft);
    root.setProperty("--fluid-accent-2", accent2);
    root.setProperty("--fluid-accent-2-soft", oklchToRgba(0.72, secC * 0.82, h2, 0.18));

    root.setProperty("--fluid-surface-subtle", oklchToRgba(0.76, pc * 0.38, h, 0.09));
    root.setProperty("--fluid-surface-hover", oklchToRgba(0.76, pc * 0.38, h, 0.14));
    root.setProperty("--fluid-surface-active", oklchToRgba(0.72, secC * 0.5, h2, 0.22));
    root.setProperty("--fluid-border-card", "rgba(148, 163, 255, 0.16)");
    root.setProperty("--fluid-border-strong", oklchToRgba(0.74, pc * 0.55, h, 0.34));
    root.setProperty("--fluid-floating-shadow", "0 14px 36px -8px rgba(0, 0, 0, 0.58)");

    root.setProperty("--fluid-blob-1", `radial-gradient(circle, ${oklchToRgba(0.64, 0.17, h, 0.36)}, transparent 68%)`);
    root.setProperty("--fluid-blob-2", `radial-gradient(circle, ${oklchToRgba(0.65, 0.15, h2, 0.34)}, transparent 68%)`);
    root.setProperty("--fluid-blob-3", `radial-gradient(circle, ${oklchToRgba(0.68, 0.14, h3, 0.26)}, transparent 68%)`);
  } else {
    const accent = ensureContrastHex(0.51, pc * 0.92, h, "#ffffff", 4.6, "darken");
    const accent2 = ensureContrastHex(0.49, secC * 0.92, h2, "#ffffff", 4.6, "darken");
    const onSoft = ensureContrastHex(0.27, pc * 0.65, h, "#eef4fc", 7, "darken");

    // Richer, denser pastel mesh backdrop so translucent frosted cards read as a distinct glass layer.
    root.setProperty(
      "--fluid-canvas-bg",
      `linear-gradient(135deg, ${oklchToHex(0.895, 0.042, h)} 0%, ${oklchToHex(0.905, 0.038, h2)} 52%, ${oklchToHex(0.898, 0.036, h3)} 100%)`,
    );
    root.setProperty("--fluid-canvas-solid", oklchToHex(0.91, 0.024, h));

    root.setProperty("--fluid-accent", accent);
    root.setProperty("--fluid-on-accent", contrastInkForHex(accent, "#0b1324", "#ffffff"));
    root.setProperty("--fluid-accent-soft", oklchToRgba(0.56, pc * 0.85, h, 0.16));
    root.setProperty("--fluid-accent-border", oklchToRgba(0.49, pc * 0.9, h, 0.44));
    root.setProperty("--fluid-accent-on-soft", onSoft);
    root.setProperty("--fluid-accent-2", accent2);
    root.setProperty("--fluid-accent-2-soft", oklchToRgba(0.56, secC * 0.8, h2, 0.15));

    root.setProperty("--fluid-surface-subtle", oklchToRgba(0.45, pc * 0.35, h, 0.09));
    root.setProperty("--fluid-surface-hover", oklchToRgba(0.45, pc * 0.35, h, 0.15));
    root.setProperty("--fluid-surface-active", oklchToRgba(0.48, secC * 0.42, h2, 0.18));
    root.setProperty("--fluid-border-card", oklchToRgba(0.36, 0.04, h, 0.22));
    root.setProperty("--fluid-border-strong", oklchToRgba(0.32, 0.048, h, 0.38));
    root.setProperty("--fluid-floating-shadow", `0 14px 34px -10px ${oklchToRgba(0.32, 0.055, h, 0.22)}`);

    root.setProperty("--fluid-blob-1", `radial-gradient(circle, ${oklchToRgba(0.72, 0.16, h, 0.46)}, transparent 68%)`);
    root.setProperty("--fluid-blob-2", `radial-gradient(circle, ${oklchToRgba(0.74, 0.15, h2, 0.42)}, transparent 68%)`);
    root.setProperty("--fluid-blob-3", `radial-gradient(circle, ${oklchToRgba(0.71, 0.14, h3, 0.38)}, transparent 68%)`);
  }
}
