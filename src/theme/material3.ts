//! Perceptual HSL tonal palette generator for Material 3 Expressive dynamic theming.
//! Writes strictly to `--m3-*` custom properties so tokens can never leak into Liquid Fluid.

export const DEFAULT_M3_ACCENT = "#7c6cf7";

export const M3_PRESETS = [
  { name: "Violet", hex: "#7c6cf7" },
  { name: "Ocean", hex: "#2563eb" },
  { name: "Emerald", hex: "#0d9488" },
  { name: "Coral", hex: "#f97316" },
  { name: "Rose", hex: "#e11d48" },
  { name: "Amber", hex: "#d97706" },
  { name: "Graphite", hex: "#64748b" },
] as const;

export interface Hsl {
  h: number;
  s: number;
  l: number;
}

export function normalizeHex(hex: string, fallback = DEFAULT_M3_ACCENT): string {
  const clean = hex.trim().replace(/^#/, "");
  if (/^[0-9a-fA-F]{6}$/.test(clean)) return `#${clean.toLowerCase()}`;
  if (/^[0-9a-fA-F]{3}$/.test(clean)) {
    const [r, g, b] = clean.split("");
    return `#${r}${r}${g}${g}${b}${b}`.toLowerCase();
  }
  return fallback;
}

export function hexToHsl(hex: string, fallback = DEFAULT_M3_ACCENT): Hsl {
  const h = normalizeHex(hex, fallback).slice(1);
  const r = parseInt(h.slice(0, 2), 16) / 255;
  const g = parseInt(h.slice(2, 4), 16) / 255;
  const b = parseInt(h.slice(4, 6), 16) / 255;
  const max = Math.max(r, g, b);
  const min = Math.min(r, g, b);
  const l = (max + min) / 2;
  let hue = 0;
  let s = 0;
  if (max !== min) {
    const d = max - min;
    s = l > 0.5 ? d / (2 - max - min) : d / (max + min);
    switch (max) {
      case r:
        hue = ((g - b) / d + (g < b ? 6 : 0)) / 6;
        break;
      case g:
        hue = ((b - r) / d + 2) / 6;
        break;
      default:
        hue = ((r - g) / d + 4) / 6;
    }
  }
  return { h: Math.round(hue * 360), s: Math.round(s * 100), l: Math.round(l * 100) };
}

export function wrapHue(h: number): number {
  return ((h % 360) + 360) % 360;
}

/** Pull semantic hue slightly (up to ±12°) toward the seed hue for M3 harmonization. */
function harmonizeHue(baseHue: number, seedHue: number): number {
  let diff = ((seedHue - baseHue + 540) % 360) - 180;
  diff = Math.max(-12, Math.min(12, Math.round(diff * 0.14)));
  return wrapHue(baseHue + diff);
}

export function hsl(h: number, s: number, l: number): string {
  const hh = wrapHue(h);
  const ss = Math.max(0, Math.min(100, s));
  const ll = Math.max(0, Math.min(100, l));
  return `hsl(${hh} ${ss}% ${ll}%)`;
}

export function hsla(h: number, s: number, l: number, a: number): string {
  const hh = wrapHue(h);
  const ss = Math.max(0, Math.min(100, s));
  const ll = Math.max(0, Math.min(100, l));
  return `hsla(${hh} ${ss}% ${ll}% / ${a})`;
}

/** Generate WCAG-balanced Material 3 Expressive tonal tokens under `--m3-*` on `<html>`. */
export function applyMaterial3Palette(seedHex: string, mode: "dark" | "light") {
  const { h, s } = hexToHsl(seedHex, DEFAULT_M3_ACCENT);
  const root = document.documentElement.style;
  const isNeutral = s < 14;
  const ps = isNeutral ? Math.min(s + 4, 18) : Math.max(54, Math.min(s, 86));
  const ns = isNeutral ? 6 : Math.min(20, Math.max(10, Math.round(s * 0.24)));
  const secHue = wrapHue(h + 22);
  const terHue = wrapHue(h + 62);
  const secSat = isNeutral ? 10 : Math.max(24, Math.min(38, Math.round(ps * 0.48)));
  const terSat = isNeutral ? 18 : Math.max(46, Math.min(72, Math.round(ps * 0.85)));

  const okH = harmonizeHue(142, h);
  const warnH = harmonizeHue(38, h);
  const errH = harmonizeHue(6, h);

  if (mode === "dark") {
    root.setProperty("--m3-primary", hsl(h, ps, 79));
    root.setProperty("--m3-on-primary", hsl(h, Math.min(ps, 68), 14));
    root.setProperty("--m3-primary-container", hsl(h, Math.min(ps, 60), 27));
    root.setProperty("--m3-on-primary-container", hsl(h, ps, 92));
    root.setProperty("--m3-primary-alpha", hsla(h, ps, 72, 0.2));

    root.setProperty("--m3-secondary", hsl(secHue, secSat, 78));
    root.setProperty("--m3-on-secondary", hsl(secHue, secSat, 15));
    root.setProperty("--m3-secondary-container", hsl(secHue, secSat, 25));
    root.setProperty("--m3-on-secondary-container", hsl(secHue, Math.max(20, secSat), 91));

    root.setProperty("--m3-tertiary", hsl(terHue, terSat, 78));
    root.setProperty("--m3-on-tertiary", hsl(terHue, terSat, 15));
    root.setProperty("--m3-tertiary-container", hsl(terHue, Math.min(terSat, 54), 27));
    root.setProperty("--m3-on-tertiary-container", hsl(terHue, terSat, 92));

    root.setProperty("--m3-surface", hsl(h, ns, 8));
    root.setProperty("--m3-surface-container-lowest", hsl(h, ns, 6));
    root.setProperty("--m3-surface-container-low", hsl(h, ns, 11));
    root.setProperty("--m3-surface-container", hsl(h, ns, 14));
    root.setProperty("--m3-surface-container-high", hsl(h, ns, 18));
    root.setProperty("--m3-surface-container-highest", hsl(h, ns, 22));
    root.setProperty("--m3-on-surface", hsl(h, 12, 93));
    root.setProperty("--m3-on-surface-variant", hsl(h, 10, 74));
    root.setProperty("--m3-text-tertiary", hsl(h, 10, 68));
    root.setProperty("--m3-outline", hsl(h, 10, 48));
    root.setProperty("--m3-outline-variant", hsla(h, 14, 68, 0.18));
    root.setProperty("--m3-border-subtle", hsla(h, 14, 68, 0.14));

    root.setProperty("--m3-success", hsl(okH, 68, 66));
    root.setProperty("--m3-on-success", hsl(okH, 70, 12));
    root.setProperty("--m3-success-container", hsl(okH, 42, 20));
    root.setProperty("--m3-on-success-container", hsl(okH, 72, 86));

    root.setProperty("--m3-warning", hsl(warnH, 92, 68));
    root.setProperty("--m3-on-warning", hsl(warnH, 90, 12));
    root.setProperty("--m3-warning-container", hsl(warnH, 52, 21));
    root.setProperty("--m3-on-warning-container", hsl(warnH, 90, 88));

    root.setProperty("--m3-error", hsl(errH, 86, 70));
    root.setProperty("--m3-on-error", hsl(errH, 85, 13));
    root.setProperty("--m3-error-container", hsl(errH, 50, 22));
    root.setProperty("--m3-on-error-container", hsl(errH, 90, 89));
  } else {
    root.setProperty("--m3-primary", hsl(h, Math.min(ps, 82), 38));
    root.setProperty("--m3-on-primary", "#ffffff");
    root.setProperty("--m3-primary-container", hsl(h, Math.min(ps, 78), 86));
    root.setProperty("--m3-on-primary-container", hsl(h, Math.min(ps, 84), 16));
    root.setProperty("--m3-primary-alpha", hsla(h, Math.min(ps, 82), 40, 0.16));

    root.setProperty("--m3-secondary", hsl(secHue, secSat, 34));
    root.setProperty("--m3-on-secondary", "#ffffff");
    root.setProperty("--m3-secondary-container", hsl(secHue, Math.max(28, secSat), 85));
    root.setProperty("--m3-on-secondary-container", hsl(secHue, Math.max(30, secSat), 16));

    root.setProperty("--m3-tertiary", hsl(terHue, Math.min(terSat, 72), 36));
    root.setProperty("--m3-on-tertiary", "#ffffff");
    root.setProperty("--m3-tertiary-container", hsl(terHue, Math.min(terSat, 74), 87));
    root.setProperty("--m3-on-tertiary-container", hsl(terHue, Math.min(terSat, 76), 16));

    // Denser tinted canvas so elevated cards (96.5%) and crisp white rows (#fff) stand out clearly.
    root.setProperty("--m3-surface", hsl(h, Math.min(ns + 4, 24), 90));
    root.setProperty("--m3-surface-container-lowest", "#ffffff");
    root.setProperty("--m3-surface-container-low", hsl(h, Math.min(ns + 2, 20), 94));
    root.setProperty("--m3-surface-container", hsl(h, Math.min(ns, 18), 96.5));
    root.setProperty("--m3-surface-container-high", hsl(h, Math.min(ns + 4, 24), 91));
    root.setProperty("--m3-surface-container-highest", hsl(h, Math.min(ns + 6, 26), 85));

    // High-contrast ink & clearly legible secondary/tertiary labels.
    root.setProperty("--m3-on-surface", hsl(h, 20, 10));
    root.setProperty("--m3-on-surface-variant", hsl(h, 16, 25));
    root.setProperty("--m3-text-tertiary", hsl(h, 14, 35));

    // Stronger borders for cards, inputs, buttons, and grouped items.
    root.setProperty("--m3-outline", hsla(h, 18, 24, 0.44));
    root.setProperty("--m3-outline-variant", hsla(h, 20, 22, 0.22));
    root.setProperty("--m3-border-subtle", hsla(h, 20, 22, 0.15));

    root.setProperty("--m3-success", hsl(okH, 74, 30));
    root.setProperty("--m3-on-success", "#ffffff");
    root.setProperty("--m3-success-container", hsl(okH, 58, 87));
    root.setProperty("--m3-on-success-container", hsl(okH, 76, 15));

    root.setProperty("--m3-warning", hsl(warnH, 92, 34));
    root.setProperty("--m3-on-warning", "#ffffff");
    root.setProperty("--m3-warning-container", hsl(warnH, 86, 87));
    root.setProperty("--m3-on-warning-container", hsl(warnH, 86, 16));

    root.setProperty("--m3-error", hsl(errH, 78, 40));
    root.setProperty("--m3-on-error", "#ffffff");
    root.setProperty("--m3-error-container", hsl(errH, 80, 89));
    root.setProperty("--m3-on-error-container", hsl(errH, 80, 17));
  }
}

export function isValidHex(hex: string): boolean {
  return /^#([0-9a-fA-F]{6}|[0-9a-fA-F]{3})$/.test(hex.trim());
}
