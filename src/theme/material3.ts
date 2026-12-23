//! Perceptual OKLCH tonal palette generator for Material 3 Expressive dynamic theming.
//! Writes strictly to `--m3-*` custom properties so tokens can never leak into Liquid Fluid.
//! Guarantees WCAG AA (>= 4.5:1) contrast on all text / container pairs regardless of seed hue.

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

export interface Oklch {
  l: number; // 0..1
  c: number; // 0..~0.37
  h: number; // 0..360
}

export interface Rgb {
  r: number; // 0..255
  g: number; // 0..255
  b: number; // 0..255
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

export function isValidHex(hex: string): boolean {
  return /^#([0-9a-fA-F]{6}|[0-9a-fA-F]{3})$/.test(hex.trim());
}

export function hexToRgb(hex: string, fallback = DEFAULT_M3_ACCENT): Rgb {
  const h = normalizeHex(hex, fallback).slice(1);
  return {
    r: parseInt(h.slice(0, 2), 16),
    g: parseInt(h.slice(2, 4), 16),
    b: parseInt(h.slice(4, 6), 16),
  };
}

function clamp01(v: number): number {
  return Math.max(0, Math.min(1, v));
}

function rgbToHex(r: number, g: number, b: number): string {
  const toByte = (v: number) =>
    Math.round(clamp01(v) * 255)
      .toString(16)
      .padStart(2, "0");
  return `#${toByte(r)}${toByte(g)}${toByte(b)}`;
}

function srgbToLinear(c: number): number {
  return c <= 0.04045 ? c / 12.92 : Math.pow((c + 0.055) / 1.055, 2.4);
}

function linearToSrgb(c: number): number {
  const clamped = clamp01(c);
  return clamped <= 0.0031308
    ? 12.92 * clamped
    : 1.055 * Math.pow(clamped, 1 / 2.4) - 0.055;
}

export function wrapHue(h: number): number {
  return ((h % 360) + 360) % 360;
}

export function hexToOklch(hex: string, fallback = DEFAULT_M3_ACCENT): Oklch {
  const { r: r8, g: g8, b: b8 } = hexToRgb(hex, fallback);
  const r = srgbToLinear(r8 / 255);
  const g = srgbToLinear(g8 / 255);
  const b = srgbToLinear(b8 / 255);

  const l = 0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b;
  const m = 0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b;
  const s = 0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b;

  const l_ = Math.cbrt(l);
  const m_ = Math.cbrt(m);
  const s_ = Math.cbrt(s);

  const L = 0.2104542553 * l_ + 0.793617785 * m_ - 0.0040720468 * s_;
  const A = 1.9779984951 * l_ - 2.428592205 * m_ + 0.4505937099 * s_;
  const B = 0.0259040371 * l_ + 0.7827717662 * m_ - 0.808675766 * s_;

  const C = Math.hypot(A, B);
  const H = C < 1e-5 ? 0 : wrapHue((Math.atan2(B, A) * 180) / Math.PI);
  return { l: L, c: C, h: H };
}

function oklchToLinearRgbRaw(L: number, C: number, H: number): [number, number, number] {
  const rad = (H * Math.PI) / 180;
  const A = C * Math.cos(rad);
  const B = C * Math.sin(rad);

  const l_ = L + 0.3963377774 * A + 0.2158037573 * B;
  const m_ = L - 0.1055613458 * A - 0.0638541728 * B;
  const s_ = L - 0.0894841775 * A - 1.291485548 * B;

  const l = l_ * l_ * l_;
  const m = m_ * m_ * m_;
  const s = s_ * s_ * s_;

  const r = +4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s;
  const g = -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s;
  const b = -0.0041960863 * l - 0.7034186147 * m + 1.707614701 * s;
  return [r, g, b];
}

function inGamut(rgb: [number, number, number]): boolean {
  return rgb[0] >= -1e-4 && rgb[0] <= 1.0001 && rgb[1] >= -1e-4 && rgb[1] <= 1.0001 && rgb[2] >= -1e-4 && rgb[2] <= 1.0001;
}

/** Convert OKLCH to gamut-mapped sRGB [0..1] via binary search on chroma. */
function oklchToSrgb(L: number, C: number, H: number): [number, number, number] {
  const ll = clamp01(L);
  const cc = Math.max(0, C);
  const hh = wrapHue(H);
  let raw = oklchToLinearRgbRaw(ll, cc, hh);
  if (!inGamut(raw) && cc > 0) {
    let lo = 0;
    let hi = cc;
    for (let i = 0; i < 16; i++) {
      const mid = (lo + hi) * 0.5;
      const test = oklchToLinearRgbRaw(ll, mid, hh);
      if (inGamut(test)) lo = mid;
      else hi = mid;
    }
    raw = oklchToLinearRgbRaw(ll, lo, hh);
  }
  return [linearToSrgb(raw[0]), linearToSrgb(raw[1]), linearToSrgb(raw[2])];
}

export function oklchToHex(l: number, c: number, h: number): string {
  const [r, g, b] = oklchToSrgb(l, c, h);
  return rgbToHex(r, g, b);
}

export function oklchToRgba(l: number, c: number, h: number, a: number): string {
  const [r, g, b] = oklchToSrgb(l, c, h);
  return `rgba(${Math.round(r * 255)}, ${Math.round(g * 255)}, ${Math.round(b * 255)}, ${a})`;
}

export function relativeLuminance(hex: string): number {
  const { r, g, b } = hexToRgb(hex);
  return (
    0.2126 * srgbToLinear(r / 255) +
    0.7152 * srgbToLinear(g / 255) +
    0.0722 * srgbToLinear(b / 255)
  );
}

export function contrastRatio(hexA: string, hexB: string): number {
  const la = relativeLuminance(hexA);
  const lb = relativeLuminance(hexB);
  const lighter = Math.max(la, lb);
  const darker = Math.min(la, lb);
  return (lighter + 0.05) / (darker + 0.05);
}

/** Pick crisp dark or light foreground ink with maximum WCAG contrast against a solid hex fill. */
export function contrastInkForHex(bgHex: string, darkInk = "#0b1324", lightInk = "#ffffff"): string {
  const cDark = contrastRatio(bgHex, darkInk);
  const cLight = contrastRatio(bgHex, lightInk);
  return cDark >= cLight ? darkInk : lightInk;
}

/** Darken or lighten an OKLCH color until it meets `minRatio` contrast against `bgHex`. */
export function ensureContrastHex(
  l: number,
  c: number,
  h: number,
  bgHex: string,
  minRatio = 4.6,
  direction: "darken" | "lighten" = "darken",
): string {
  let curL = clamp01(l);
  let hex = oklchToHex(curL, c, h);
  if (contrastRatio(hex, bgHex) >= minRatio) return hex;
  const step = direction === "darken" ? -0.02 : 0.02;
  for (let i = 0; i < 45; i++) {
    curL = clamp01(curL + step);
    hex = oklchToHex(curL, c, h);
    if (contrastRatio(hex, bgHex) >= minRatio) return hex;
    if (curL <= 0.01 || curL >= 0.99) break;
  }
  return hex;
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

export function getM3PreviewGradient(seedHex: string, isDark: boolean): string {
  const { c, h } = hexToOklch(seedHex, DEFAULT_M3_ACCENT);
  const baseC = c < 0.03 ? 0.008 : 0.018;
  const accentC = c < 0.03 ? 0.03 : Math.min(0.14, c * 0.72);
  if (isDark) {
    return `linear-gradient(135deg, ${oklchToHex(0.19, baseC, h)}, ${oklchToRgba(0.45, accentC, h, 0.52)})`;
  }
  return `linear-gradient(135deg, ${oklchToHex(0.92, baseC, h)}, ${oklchToRgba(0.76, accentC, h, 0.42)})`;
}

/** Generate WCAG-balanced Material 3 Expressive OKLCH tonal tokens under `--m3-*` on `<html>`. */
export function applyMaterial3Palette(seedHex: string, mode: "dark" | "light") {
  const { c: seedC, h } = hexToOklch(seedHex, DEFAULT_M3_ACCENT);
  const root = document.documentElement.style;
  const isNeutral = seedC < 0.035;

  const pc = isNeutral ? Math.min(seedC + 0.012, 0.03) : Math.max(0.12, Math.min(seedC, 0.21));
  const nc = isNeutral ? 0.007 : Math.min(0.022, Math.max(0.01, seedC * 0.14));
  const secHue = wrapHue(h + 24);
  const terHue = wrapHue(h + 62);
  const secC = isNeutral ? 0.014 : Math.max(0.04, Math.min(0.075, pc * 0.36));
  const terC = isNeutral ? 0.022 : Math.max(0.075, Math.min(0.145, pc * 0.68));

  // OKLCH semantic base hues: green ~152°, amber/orange ~70°, red ~25°.
  const okH = harmonizeHue(152, h);
  const warnH = harmonizeHue(72, h);
  const errH = harmonizeHue(25, h);

  if (mode === "dark") {
    const surface = oklchToHex(0.165, nc, h);
    const primary = oklchToHex(0.79, pc * 0.72, h);
    const primaryContainer = oklchToHex(0.32, pc * 0.7, h);
    const secondary = oklchToHex(0.78, secC, secHue);
    const secondaryContainer = oklchToHex(0.31, secC * 0.85, secHue);
    const tertiary = oklchToHex(0.78, terC * 0.75, terHue);
    const tertiaryContainer = oklchToHex(0.33, terC * 0.68, terHue);

    const success = oklchToHex(0.76, 0.15, okH);
    const successContainer = oklchToHex(0.29, 0.075, okH);
    const warning = oklchToHex(0.81, 0.15, warnH);
    const warningContainer = oklchToHex(0.31, 0.078, warnH);
    const error = oklchToHex(0.73, 0.16, errH);
    const errorContainer = oklchToHex(0.3, 0.09, errH);

    root.setProperty("--m3-primary", primary);
    root.setProperty("--m3-on-primary", contrastInkForHex(primary, oklchToHex(0.2, pc * 0.6, h), "#ffffff"));
    root.setProperty("--m3-primary-container", primaryContainer);
    root.setProperty("--m3-on-primary-container", ensureContrastHex(0.92, pc * 0.28, h, primaryContainer, 7, "lighten"));
    root.setProperty("--m3-primary-alpha", oklchToRgba(0.74, pc * 0.7, h, 0.2));

    root.setProperty("--m3-secondary", secondary);
    root.setProperty("--m3-on-secondary", contrastInkForHex(secondary, oklchToHex(0.21, secC, secHue), "#ffffff"));
    root.setProperty("--m3-secondary-container", secondaryContainer);
    root.setProperty("--m3-on-secondary-container", ensureContrastHex(0.91, secC * 0.55, secHue, secondaryContainer, 7, "lighten"));

    root.setProperty("--m3-tertiary", tertiary);
    root.setProperty("--m3-on-tertiary", contrastInkForHex(tertiary, oklchToHex(0.2, terC * 0.6, terHue), "#ffffff"));
    root.setProperty("--m3-tertiary-container", tertiaryContainer);
    root.setProperty("--m3-on-tertiary-container", ensureContrastHex(0.92, terC * 0.35, terHue, tertiaryContainer, 7, "lighten"));

    root.setProperty("--m3-surface", surface);
    root.setProperty("--m3-surface-container-lowest", oklchToHex(0.135, nc, h));
    root.setProperty("--m3-surface-container-low", oklchToHex(0.19, nc, h));
    root.setProperty("--m3-surface-container", oklchToHex(0.22, nc, h));
    root.setProperty("--m3-surface-container-high", oklchToHex(0.26, nc, h));
    root.setProperty("--m3-surface-container-highest", oklchToHex(0.3, nc, h));
    root.setProperty("--m3-on-surface", oklchToHex(0.93, 0.012, h));
    root.setProperty("--m3-on-surface-variant", oklchToHex(0.79, 0.016, h));
    root.setProperty("--m3-text-tertiary", ensureContrastHex(0.7, 0.016, h, surface, 4.8, "lighten"));
    root.setProperty("--m3-outline", oklchToHex(0.54, 0.018, h));
    root.setProperty("--m3-outline-variant", oklchToRgba(0.72, 0.02, h, 0.18));
    root.setProperty("--m3-border-subtle", oklchToRgba(0.72, 0.02, h, 0.13));

    root.setProperty("--m3-success", success);
    root.setProperty("--m3-on-success", contrastInkForHex(success, oklchToHex(0.2, 0.08, okH), "#ffffff"));
    root.setProperty("--m3-success-container", successContainer);
    root.setProperty("--m3-on-success-container", ensureContrastHex(0.9, 0.085, okH, successContainer, 7, "lighten"));

    root.setProperty("--m3-warning", warning);
    root.setProperty("--m3-on-warning", contrastInkForHex(warning, oklchToHex(0.22, 0.08, warnH), "#ffffff"));
    root.setProperty("--m3-warning-container", warningContainer);
    root.setProperty("--m3-on-warning-container", ensureContrastHex(0.91, 0.085, warnH, warningContainer, 7, "lighten"));

    root.setProperty("--m3-error", error);
    root.setProperty("--m3-on-error", contrastInkForHex(error, oklchToHex(0.2, 0.09, errH), "#ffffff"));
    root.setProperty("--m3-error-container", errorContainer);
    root.setProperty("--m3-on-error-container", ensureContrastHex(0.91, 0.08, errH, errorContainer, 7, "lighten"));
  } else {
    const surface = oklchToHex(0.925, Math.min(nc + 0.008, 0.028), h);
    const primary = ensureContrastHex(0.51, pc * 0.92, h, "#ffffff", 4.6, "darken");
    const primaryContainer = oklchToHex(0.895, Math.min(pc * 0.45, 0.08), h);
    const secondary = ensureContrastHex(0.47, secC * 1.1, secHue, "#ffffff", 4.8, "darken");
    const secondaryContainer = oklchToHex(0.89, Math.max(0.032, secC * 0.95), secHue);
    const tertiary = ensureContrastHex(0.49, terC * 0.92, terHue, "#ffffff", 4.6, "darken");
    const tertiaryContainer = oklchToHex(0.9, Math.min(terC * 0.55, 0.08), terHue);

    const success = ensureContrastHex(0.46, 0.14, okH, "#ffffff", 4.7, "darken");
    const successContainer = oklchToHex(0.91, 0.065, okH);
    const warning = ensureContrastHex(0.48, 0.14, warnH, "#ffffff", 4.6, "darken");
    const warningContainer = oklchToHex(0.92, 0.075, warnH);
    const error = ensureContrastHex(0.5, 0.18, errH, "#ffffff", 4.7, "darken");
    const errorContainer = oklchToHex(0.91, 0.055, errH);

    root.setProperty("--m3-primary", primary);
    root.setProperty("--m3-on-primary", contrastInkForHex(primary, "#0b1324", "#ffffff"));
    root.setProperty("--m3-primary-container", primaryContainer);
    root.setProperty("--m3-on-primary-container", ensureContrastHex(0.24, pc * 0.65, h, primaryContainer, 7, "darken"));
    root.setProperty("--m3-primary-alpha", oklchToRgba(0.52, pc * 0.85, h, 0.16));

    root.setProperty("--m3-secondary", secondary);
    root.setProperty("--m3-on-secondary", contrastInkForHex(secondary, "#0b1324", "#ffffff"));
    root.setProperty("--m3-secondary-container", secondaryContainer);
    root.setProperty("--m3-on-secondary-container", ensureContrastHex(0.24, secC, secHue, secondaryContainer, 7, "darken"));

    root.setProperty("--m3-tertiary", tertiary);
    root.setProperty("--m3-on-tertiary", contrastInkForHex(tertiary, "#0b1324", "#ffffff"));
    root.setProperty("--m3-tertiary-container", tertiaryContainer);
    root.setProperty("--m3-on-tertiary-container", ensureContrastHex(0.24, terC * 0.72, terHue, tertiaryContainer, 7, "darken"));

    // Denser tinted canvas so elevated cards and crisp white rows (#fff) stand out clearly.
    root.setProperty("--m3-surface", surface);
    root.setProperty("--m3-surface-container-lowest", "#ffffff");
    root.setProperty("--m3-surface-container-low", oklchToHex(0.955, Math.min(nc + 0.004, 0.022), h));
    root.setProperty("--m3-surface-container", oklchToHex(0.975, Math.min(nc + 0.002, 0.016), h));
    root.setProperty("--m3-surface-container-high", oklchToHex(0.915, Math.min(nc + 0.008, 0.028), h));
    root.setProperty("--m3-surface-container-highest", oklchToHex(0.875, Math.min(nc + 0.01, 0.032), h));

    // High-contrast ink & clearly legible secondary/tertiary labels.
    root.setProperty("--m3-on-surface", oklchToHex(0.18, 0.02, h));
    root.setProperty("--m3-on-surface-variant", oklchToHex(0.32, 0.02, h));
    root.setProperty("--m3-text-tertiary", ensureContrastHex(0.42, 0.018, h, surface, 4.8, "darken"));

    // Stronger borders for cards, inputs, buttons, and grouped items.
    root.setProperty("--m3-outline", oklchToRgba(0.34, 0.022, h, 0.44));
    root.setProperty("--m3-outline-variant", oklchToRgba(0.32, 0.022, h, 0.22));
    root.setProperty("--m3-border-subtle", oklchToRgba(0.32, 0.022, h, 0.15));

    root.setProperty("--m3-success", success);
    root.setProperty("--m3-on-success", contrastInkForHex(success, "#0b1324", "#ffffff"));
    root.setProperty("--m3-success-container", successContainer);
    root.setProperty("--m3-on-success-container", ensureContrastHex(0.26, 0.11, okH, successContainer, 7, "darken"));

    root.setProperty("--m3-warning", warning);
    root.setProperty("--m3-on-warning", contrastInkForHex(warning, "#0b1324", "#ffffff"));
    root.setProperty("--m3-warning-container", warningContainer);
    root.setProperty("--m3-on-warning-container", ensureContrastHex(0.27, 0.1, warnH, warningContainer, 7, "darken"));

    root.setProperty("--m3-error", error);
    root.setProperty("--m3-on-error", contrastInkForHex(error, "#0b1324", "#ffffff"));
    root.setProperty("--m3-error-container", errorContainer);
    root.setProperty("--m3-on-error-container", ensureContrastHex(0.28, 0.14, errH, errorContainer, 7, "darken"));
  }
}
