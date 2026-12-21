//! Independent accent & aurora palette generator for Liquid Fluid.
//! Writes strictly to `--fluid-*` custom properties so tokens can never leak into Material 3.

import { hexToHsl, hsl, hsla, wrapHue } from "./material3";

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
  const { h } = hexToHsl(seedHex, DEFAULT_FLUID_ACCENT);
  const h2 = wrapHue(h + 38);
  const h3 = wrapHue(h - 36);
  if (isDark) {
    return `linear-gradient(135deg, #090b14, ${hsla(h, 82, 56, 0.42)} 50%, ${hsla(h2, 78, 60, 0.42)})`;
  }
  return `linear-gradient(135deg, ${hsl(h3, 48, 86)}, ${hsl(h, 62, 84)} 52%, ${hsl(h2, 56, 86)})`;
}

/** Generate Liquid Fluid accent, aurora blob, border, and shadow tokens under `--fluid-*` on `<html>`. */
export function applyLiquidFluidPalette(seedHex: string, mode: "dark" | "light") {
  const { h, s } = hexToHsl(seedHex, DEFAULT_FLUID_ACCENT);
  const root = document.documentElement.style;
  const isNeutral = s < 14;
  const ps = isNeutral ? Math.min(s + 8, 22) : Math.max(58, Math.min(s, 88));
  const h2 = wrapHue(h + 38);
  const h3 = wrapHue(h - 36);
  const secSat = isNeutral ? 14 : Math.max(52, Math.min(82, Math.round(ps * 0.92)));

  if (mode === "dark") {
    root.setProperty("--fluid-canvas-bg", "#090b14");
    root.setProperty("--fluid-canvas-solid", "#0b0e18");

    root.setProperty("--fluid-accent", hsl(h, ps, 64));
    root.setProperty("--fluid-on-accent", hsl(h, Math.min(ps, 72), 11));
    root.setProperty("--fluid-accent-soft", hsla(h, ps, 60, 0.2));
    root.setProperty("--fluid-accent-border", hsla(h, ps, 64, 0.5));
    root.setProperty("--fluid-accent-on-soft", hsl(h, Math.min(ps, 86), 92));
    root.setProperty("--fluid-accent-2", hsl(h2, secSat, 74));
    root.setProperty("--fluid-accent-2-soft", hsla(h2, secSat, 70, 0.18));

    root.setProperty("--fluid-surface-subtle", hsla(h, 60, 74, 0.08));
    root.setProperty("--fluid-surface-hover", hsla(h, 60, 74, 0.13));
    root.setProperty("--fluid-surface-active", hsla(h2, 62, 70, 0.22));
    root.setProperty("--fluid-border-card", "rgba(148, 163, 255, 0.16)");
    root.setProperty("--fluid-border-strong", hsla(h, 70, 74, 0.32));
    root.setProperty("--fluid-floating-shadow", "0 14px 36px -8px rgba(0, 0, 0, 0.58)");

    root.setProperty("--fluid-blob-1", `radial-gradient(circle, ${hsla(h, 86, 60, 0.34)}, transparent 68%)`);
    root.setProperty("--fluid-blob-2", `radial-gradient(circle, ${hsla(h2, 76, 62, 0.34)}, transparent 68%)`);
    root.setProperty("--fluid-blob-3", `radial-gradient(circle, ${hsla(h3, 72, 66, 0.26)}, transparent 68%)`);
  } else {
    // Richer, denser pastel mesh backdrop so translucent frosted cards read as a distinct glass layer.
    root.setProperty(
      "--fluid-canvas-bg",
      `linear-gradient(135deg, ${hsl(h, 36, 84)} 0%, ${hsl(h2, 34, 86)} 52%, ${hsl(h3, 32, 85)} 100%)`,
    );
    root.setProperty("--fluid-canvas-solid", hsl(h, 24, 87));

    root.setProperty("--fluid-accent", hsl(h, ps, 38));
    root.setProperty("--fluid-on-accent", "#ffffff");
    root.setProperty("--fluid-accent-soft", hsla(h, ps, 44, 0.15));
    root.setProperty("--fluid-accent-border", hsla(h, ps, 38, 0.44));
    root.setProperty("--fluid-accent-on-soft", hsl(h, Math.min(ps, 86), 20));
    root.setProperty("--fluid-accent-2", hsl(h2, secSat, 40));
    root.setProperty("--fluid-accent-2-soft", hsla(h2, secSat, 46, 0.15));

    root.setProperty("--fluid-surface-subtle", hsla(h, 55, 42, 0.09));
    root.setProperty("--fluid-surface-hover", hsla(h, 55, 42, 0.15));
    root.setProperty("--fluid-surface-active", hsla(h2, 58, 46, 0.18));
    root.setProperty("--fluid-border-card", hsla(h, 42, 34, 0.24));
    root.setProperty("--fluid-border-strong", hsla(h, 48, 32, 0.42));
    root.setProperty("--fluid-floating-shadow", `0 14px 34px -10px ${hsla(h, 48, 30, 0.22)}`);

    root.setProperty("--fluid-blob-1", `radial-gradient(circle, ${hsla(h, 82, 60, 0.5)}, transparent 68%)`);
    root.setProperty("--fluid-blob-2", `radial-gradient(circle, ${hsla(h2, 76, 64, 0.44)}, transparent 68%)`);
    root.setProperty("--fluid-blob-3", `radial-gradient(circle, ${hsla(h3, 72, 58, 0.4)}, transparent 68%)`);
  }
}
