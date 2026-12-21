//! Perceptual HSL tonal palette generator for Material 3 Expressive dynamic theming.
//! Generates complete primary, secondary, tertiary, surface-container, outline, and
//! harmonized semantic (success/warning/error) roles with WCAG-balanced contrast.

export const M3_PRESETS = [
  { name: "Violet", hex: "#7c6cf7" },
  { name: "Ocean", hex: "#2563eb" },
  { name: "Emerald", hex: "#0d9488" },
  { name: "Coral", hex: "#f97316" },
  { name: "Rose", hex: "#e11d48" },
  { name: "Amber", hex: "#d97706" },
  { name: "Graphite", hex: "#64748b" },
] as const;

interface Hsl {
  h: number;
  s: number;
  l: number;
}

function normalizeHex(hex: string): string {
  const clean = hex.trim().replace(/^#/, "");
  if (/^[0-9a-fA-F]{6}$/.test(clean)) return `#${clean.toLowerCase()}`;
  if (/^[0-9a-fA-F]{3}$/.test(clean)) {
    const [r, g, b] = clean.split("");
    return `#${r}${r}${g}${g}${b}${b}`.toLowerCase();
  }
  return "#7c6cf7";
}

function hexToHsl(hex: string): Hsl {
  const h = normalizeHex(hex).slice(1);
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

function wrapHue(h: number): number {
  return ((h % 360) + 360) % 360;
}

/** Pull semantic hue slightly (up to ±12°) toward the seed hue for M3 harmonization. */
function harmonizeHue(baseHue: number, seedHue: number): number {
  let diff = ((seedHue - baseHue + 540) % 360) - 180;
  diff = Math.max(-12, Math.min(12, Math.round(diff * 0.14)));
  return wrapHue(baseHue + diff);
}

function hsl(h: number, s: number, l: number): string {
  const hh = wrapHue(h);
  const ss = Math.max(0, Math.min(100, s));
  const ll = Math.max(0, Math.min(100, l));
  return `hsl(${hh} ${ss}% ${ll}%)`;
}

function hsla(h: number, s: number, l: number, a: number): string {
  const hh = wrapHue(h);
  const ss = Math.max(0, Math.min(100, s));
  const ll = Math.max(0, Math.min(100, l));
  return `hsla(${hh} ${ss}% ${ll}% / ${a})`;
}

/** Generate WCAG-balanced Material 3 Expressive tonal tokens and apply them to `<html>`. */
export function applyMaterial3Palette(seedHex: string, mode: "dark" | "light") {
  const { h, s } = hexToHsl(seedHex);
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
    root.setProperty("--primary", hsl(h, ps, 79));
    root.setProperty("--on-primary", hsl(h, Math.min(ps, 68), 14));
    root.setProperty("--primary-container", hsl(h, Math.min(ps, 60), 27));
    root.setProperty("--on-primary-container", hsl(h, ps, 92));
    root.setProperty("--primary-alpha", hsla(h, ps, 72, 0.2));

    root.setProperty("--secondary", hsl(secHue, secSat, 78));
    root.setProperty("--on-secondary", hsl(secHue, secSat, 15));
    root.setProperty("--secondary-container", hsl(secHue, secSat, 25));
    root.setProperty("--on-secondary-container", hsl(secHue, Math.max(20, secSat), 91));

    root.setProperty("--tertiary", hsl(terHue, terSat, 78));
    root.setProperty("--on-tertiary", hsl(terHue, terSat, 15));
    root.setProperty("--tertiary-container", hsl(terHue, Math.min(terSat, 54), 27));
    root.setProperty("--on-tertiary-container", hsl(terHue, terSat, 92));

    root.setProperty("--surface", hsl(h, ns, 8));
    root.setProperty("--surface-container-lowest", hsl(h, ns, 6));
    root.setProperty("--surface-container-low", hsl(h, ns, 11));
    root.setProperty("--surface-container", hsl(h, ns, 14));
    root.setProperty("--surface-container-high", hsl(h, ns, 18));
    root.setProperty("--surface-container-highest", hsl(h, ns, 22));
    root.setProperty("--on-surface", hsl(h, 12, 93));
    root.setProperty("--on-surface-variant", hsl(h, 10, 74));
    root.setProperty("--outline", hsl(h, 10, 48));
    root.setProperty("--outline-variant", hsla(h, 14, 68, 0.18));

    root.setProperty("--success", hsl(okH, 68, 66));
    root.setProperty("--on-success", hsl(okH, 70, 12));
    root.setProperty("--success-container", hsl(okH, 42, 20));
    root.setProperty("--on-success-container", hsl(okH, 72, 86));

    root.setProperty("--warning", hsl(warnH, 92, 68));
    root.setProperty("--on-warning", hsl(warnH, 90, 12));
    root.setProperty("--warning-container", hsl(warnH, 52, 21));
    root.setProperty("--on-warning-container", hsl(warnH, 90, 88));

    root.setProperty("--error", hsl(errH, 86, 70));
    root.setProperty("--on-error", hsl(errH, 85, 13));
    root.setProperty("--error-container", hsl(errH, 50, 22));
    root.setProperty("--on-error-container", hsl(errH, 90, 89));
  } else {
    root.setProperty("--primary", hsl(h, Math.min(ps, 82), 40));
    root.setProperty("--on-primary", "#ffffff");
    root.setProperty("--primary-container", hsl(h, Math.min(ps, 82), 90));
    root.setProperty("--on-primary-container", hsl(h, Math.min(ps, 82), 18));
    root.setProperty("--primary-alpha", hsla(h, Math.min(ps, 82), 42, 0.14));

    root.setProperty("--secondary", hsl(secHue, secSat, 36));
    root.setProperty("--on-secondary", "#ffffff");
    root.setProperty("--secondary-container", hsl(secHue, Math.max(24, secSat), 89));
    root.setProperty("--on-secondary-container", hsl(secHue, Math.max(28, secSat), 18));

    root.setProperty("--tertiary", hsl(terHue, Math.min(terSat, 72), 38));
    root.setProperty("--on-tertiary", "#ffffff");
    root.setProperty("--tertiary-container", hsl(terHue, Math.min(terSat, 74), 90));
    root.setProperty("--on-tertiary-container", hsl(terHue, Math.min(terSat, 74), 18));

    root.setProperty("--surface", hsl(h, Math.min(ns, 24), 97));
    root.setProperty("--surface-container-lowest", "#ffffff");
    root.setProperty("--surface-container-low", hsl(h, Math.min(ns, 22), 95));
    root.setProperty("--surface-container", hsl(h, Math.min(ns, 24), 93));
    root.setProperty("--surface-container-high", hsl(h, Math.min(ns, 26), 90));
    root.setProperty("--surface-container-highest", hsl(h, Math.min(ns, 28), 87));
    root.setProperty("--on-surface", hsl(h, 16, 11));
    root.setProperty("--on-surface-variant", hsl(h, 12, 33));
    root.setProperty("--outline", hsl(h, 10, 48));
    root.setProperty("--outline-variant", hsla(h, 16, 20, 0.14));

    root.setProperty("--success", hsl(okH, 72, 33));
    root.setProperty("--on-success", "#ffffff");
    root.setProperty("--success-container", hsl(okH, 55, 89));
    root.setProperty("--on-success-container", hsl(okH, 72, 16));

    root.setProperty("--warning", hsl(warnH, 92, 36));
    root.setProperty("--on-warning", "#ffffff");
    root.setProperty("--warning-container", hsl(warnH, 86, 89));
    root.setProperty("--on-warning-container", hsl(warnH, 86, 18));

    root.setProperty("--error", hsl(errH, 76, 42));
    root.setProperty("--on-error", "#ffffff");
    root.setProperty("--error-container", hsl(errH, 80, 91));
    root.setProperty("--on-error-container", hsl(errH, 78, 19));
  }
}

export function isValidHex(hex: string): boolean {
  return /^#([0-9a-fA-F]{6}|[0-9a-fA-F]{3})$/.test(hex.trim());
}
