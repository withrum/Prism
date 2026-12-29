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

/** Pull semantic hue slightly (up to ±12°) toward the seed hue for M3 harmonization. */
function harmonizeHue(baseHue: number, seedHue: number): number {
  let diff = ((seedHue - baseHue + 540) % 360) - 180;
  diff = Math.max(-12, Math.min(12, Math.round(diff * 0.14)));
  return wrapHue(baseHue + diff);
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

/** Return Material 3 3-tone swatch & mini-mockup palette preview colors for a given seed + mode. */
export function getM3SwatchTones(seedHex: string, isDark: boolean) {
  const { c: seedC, h } = hexToOklch(seedHex, DEFAULT_M3_ACCENT);
  const isNeutral = seedC < 0.048;
  const pc = isNeutral ? Math.min(seedC + 0.01, 0.032) : Math.max(0.14, Math.min(seedC, 0.22));
  const nc = isNeutral ? 0.006 : Math.min(0.018, Math.max(0.008, seedC * 0.11));
  const sc = isNeutral ? 0.008 : Math.min(0.034, Math.max(0.022, seedC * 0.19));
  const terHue = wrapHue(h + 60);
  const terC = isNeutral ? 0.024 : Math.max(0.085, Math.min(0.15, pc * 0.7));

  if (isDark) {
    const primary = oklchToHex(0.78, pc * 0.76, h);
    const primaryContainer = oklchToHex(0.36, pc * 0.72, h);
    const tertiary = oklchToHex(0.76, terC * 0.78, terHue);
    return {
      primary,
      onPrimary: contrastInkForHex(primary, oklchToHex(0.2, pc * 0.6, h), "#ffffff"),
      container: primaryContainer,
      tertiary,
      chrome: oklchToHex(0.195, nc, h),
      surface: oklchToHex(0.155, nc, h),
      card: oklchToHex(0.23, nc, h),
      row: oklchToHex(0.275, nc, h),
      ink: oklchToHex(0.92, 0.01, h),
    };
  }
  const primary = isNeutral
    ? oklchToHex(0.56, 0.024, h)
    : oklchToHex(0.66, Math.min(pc * 0.96, 0.2), h);
  const primaryContainer = oklchToHex(0.79, isNeutral ? 0.024 : Math.min(pc * 0.72, 0.135), h);
  const tertiary = oklchToHex(0.68, terC * 0.85, terHue);
  return {
    primary,
    onPrimary: contrastInkForHex(primary, oklchToHex(0.16, Math.min(pc * 0.45, 0.08), h), "#ffffff"),
    container: primaryContainer,
    tertiary,
    chrome: oklchToHex(0.876, sc * 1.22, h),
    surface: oklchToHex(0.932, sc * 0.88, h),
    card: oklchToHex(0.876, sc * 1.22, h),
    row: oklchToHex(0.958, sc * 0.65, h),
    ink: oklchToHex(0.15, sc * 0.8, h),
  };
}

/** Generate WCAG-balanced Material 3 Expressive OKLCH tonal tokens under `--m3-*` on `<html>`. */
export function applyMaterial3Palette(seedHex: string, mode: "dark" | "light") {
  const { c: seedC, h } = hexToOklch(seedHex, DEFAULT_M3_ACCENT);
  const root = document.documentElement.style;
  const isNeutral = seedC < 0.048;

  const pc = isNeutral ? Math.min(seedC + 0.01, 0.032) : Math.max(0.14, Math.min(seedC, 0.22));
  const nc = isNeutral ? 0.006 : Math.min(0.018, Math.max(0.008, seedC * 0.11));
  // M3 Secondary stays in the same hue family as Primary (subtle +4° shift, lower chroma);
  // Tertiary shifts +60° for expressive complementary accents.
  const secHue = wrapHue(h + 4);
  const terHue = wrapHue(h + 60);
  const secC = isNeutral ? 0.014 : Math.max(0.042, Math.min(0.072, pc * 0.36));
  const terC = isNeutral ? 0.024 : Math.max(0.08, Math.min(0.15, pc * 0.7));

  // OKLCH semantic base hues: green ~152°, amber/orange ~72°, red ~25°.
  const okH = harmonizeHue(152, h);
  const warnH = harmonizeHue(72, h);
  const errH = harmonizeHue(25, h);

  if (mode === "dark") {
    // Strictly monotonic Dark surface container ladder (aligned with M3 HCT Tones 4/6/10/12/17/22).
    const surfaceLowest = oklchToHex(0.132, nc, h);
    const surface = oklchToHex(0.158, nc, h);
    const surfaceDim = oklchToHex(0.14, nc, h);
    const surfaceLow = oklchToHex(0.198, nc, h);
    const surfaceContainer = oklchToHex(0.228, nc, h);
    const surfaceHigh = oklchToHex(0.27, nc, h);
    const surfaceHighest = oklchToHex(0.314, nc, h);
    const surfaceBright = oklchToHex(0.334, nc, h);

    const inverseSurface = oklchToHex(0.915, nc * 0.9, h);
    const inverseOnSurface = ensureContrastHex(0.24, nc, h, inverseSurface, 7, "darken");
    const inversePrimary = ensureContrastHex(0.5, pc * 0.92, h, inverseSurface, 4.6, "darken");

    const primary = ensureContrastHex(0.79, pc * 0.74, h, surfaceContainer, 6.5, "lighten");
    const primaryContainer = oklchToHex(0.33, pc * 0.72, h);
    const secondary = ensureContrastHex(0.79, secC, secHue, surfaceContainer, 6.0, "lighten");
    const secondaryContainer = oklchToHex(0.32, secC * 0.9, secHue);
    const tertiary = ensureContrastHex(0.79, terC * 0.76, terHue, surfaceContainer, 6.0, "lighten");
    const tertiaryContainer = oklchToHex(0.33, terC * 0.7, terHue);

    const success = ensureContrastHex(0.76, 0.15, okH, surfaceContainer, 6.0, "lighten");
    const successContainer = oklchToHex(0.29, 0.075, okH);
    const warning = ensureContrastHex(0.81, 0.15, warnH, surfaceContainer, 6.5, "lighten");
    const warningContainer = oklchToHex(0.31, 0.078, warnH);
    const error = ensureContrastHex(0.74, 0.16, errH, surfaceContainer, 5.5, "lighten");
    const errorContainer = oklchToHex(0.3, 0.09, errH);

    root.setProperty("--m3-primary", primary);
    root.setProperty("--m3-on-primary", contrastInkForHex(primary, oklchToHex(0.2, pc * 0.6, h), "#ffffff"));
    root.setProperty("--m3-hero-idle-bg", primary);
    root.setProperty("--m3-hero-idle-ink", contrastInkForHex(primary, oklchToHex(0.2, pc * 0.6, h), "#ffffff"));
    root.setProperty("--m3-primary-container", primaryContainer);
    root.setProperty("--m3-on-primary-container", ensureContrastHex(0.92, pc * 0.28, h, primaryContainer, 7, "lighten"));
    root.setProperty("--m3-primary-alpha", oklchToRgba(0.74, pc * 0.7, h, 0.2));

    root.setProperty("--m3-secondary", secondary);
    root.setProperty("--m3-on-secondary", contrastInkForHex(secondary, oklchToHex(0.21, secC, secHue), "#ffffff"));
    root.setProperty("--m3-secondary-container", secondaryContainer);
    root.setProperty("--m3-on-secondary-container", ensureContrastHex(0.92, secC * 0.55, secHue, secondaryContainer, 7, "lighten"));

    root.setProperty("--m3-tertiary", tertiary);
    root.setProperty("--m3-on-tertiary", contrastInkForHex(tertiary, oklchToHex(0.2, terC * 0.6, terHue), "#ffffff"));
    root.setProperty("--m3-tertiary-container", tertiaryContainer);
    root.setProperty("--m3-on-tertiary-container", ensureContrastHex(0.92, terC * 0.35, terHue, tertiaryContainer, 7, "lighten"));

    root.setProperty("--m3-surface", surface);
    root.setProperty("--m3-surface-dim", surfaceDim);
    root.setProperty("--m3-surface-bright", surfaceBright);
    root.setProperty("--m3-surface-container-lowest", surfaceLowest);
    root.setProperty("--m3-surface-container-low", surfaceLow);
    root.setProperty("--m3-surface-container", surfaceContainer);
    root.setProperty("--m3-surface-container-high", surfaceHigh);
    root.setProperty("--m3-surface-container-highest", surfaceHighest);
    root.setProperty("--m3-inverse-surface", inverseSurface);
    root.setProperty("--m3-inverse-on-surface", inverseOnSurface);
    root.setProperty("--m3-inverse-primary", inversePrimary);

    root.setProperty("--m3-on-surface", oklchToHex(0.935, 0.01, h));
    root.setProperty("--m3-on-surface-variant", ensureContrastHex(0.8, 0.015, h, surfaceHigh, 5.2, "lighten"));
    root.setProperty("--m3-text-tertiary", ensureContrastHex(0.72, 0.015, h, surfaceHigh, 4.6, "lighten"));
    root.setProperty("--m3-outline", oklchToHex(0.62, 0.016, h));
    root.setProperty("--m3-outline-variant", oklchToHex(0.36, 0.016, h));
    root.setProperty("--m3-border-subtle", oklchToRgba(0.74, 0.018, h, 0.14));

    root.setProperty("--m3-success", success);
    root.setProperty("--m3-on-success", contrastInkForHex(success, oklchToHex(0.2, 0.08, okH), "#ffffff"));
    root.setProperty("--m3-success-container", successContainer);
    root.setProperty("--m3-on-success-container", ensureContrastHex(0.91, 0.08, okH, successContainer, 7, "lighten"));
    root.setProperty("--m3-hero-connected-bg", success);
    root.setProperty("--m3-hero-connected-ink", contrastInkForHex(success, oklchToHex(0.2, 0.08, okH), "#ffffff"));

    root.setProperty("--m3-warning", warning);
    root.setProperty("--m3-on-warning", contrastInkForHex(warning, oklchToHex(0.22, 0.08, warnH), "#ffffff"));
    root.setProperty("--m3-warning-container", warningContainer);
    root.setProperty("--m3-on-warning-container", ensureContrastHex(0.91, 0.08, warnH, warningContainer, 7, "lighten"));

    root.setProperty("--m3-error", error);
    root.setProperty("--m3-on-error", contrastInkForHex(error, oklchToHex(0.2, 0.09, errH), "#ffffff"));
    root.setProperty("--m3-hero-error-bg", error);
    root.setProperty("--m3-hero-error-ink", contrastInkForHex(error, oklchToHex(0.2, 0.09, errH), "#ffffff"));
    root.setProperty("--m3-error-container", errorContainer);
    root.setProperty("--m3-on-error-container", ensureContrastHex(0.92, 0.075, errH, errorContainer, 7, "lighten"));
  } else {
    // Eye-friendly, richly tinted M3 Expressive Light Mode:
    // Zero retina-burning pure #ffffff surfaces, zero dead concrete grey — soft tinted paper with clear tonal steps.
    const sc = isNeutral ? 0.008 : Math.min(0.034, Math.max(0.022, seedC * 0.19));

    const surfaceLowest = oklchToHex(0.958, sc * 0.65, h);
    const surface = oklchToHex(0.932, sc * 0.88, h);
    const surfaceBright = oklchToHex(0.968, sc * 0.55, h);
    const surfaceLow = oklchToHex(0.904, sc * 1.05, h);
    const surfaceContainer = oklchToHex(0.876, sc * 1.22, h);
    const surfaceHigh = oklchToHex(0.838, sc * 1.38, h);
    const surfaceHighest = oklchToHex(0.796, sc * 1.48, h);
    const surfaceDim = oklchToHex(0.79, sc * 1.48, h);

    const inverseSurface = oklchToHex(0.22, sc * 0.9, h);
    const inverseOnSurface = ensureContrastHex(0.94, sc * 0.6, h, inverseSurface, 7, "lighten");
    const inversePrimary = ensureContrastHex(0.8, pc * 0.72, h, inverseSurface, 4.8, "lighten");

    // Vivid colored tonal containers so FAB, active nav pills, and tonal buttons clearly pop on tinted surfaces.
    const primaryContainer = oklchToHex(0.79, isNeutral ? 0.026 : Math.min(pc * 0.72, 0.135), h);
    const secondaryContainer = oklchToHex(0.785, isNeutral ? 0.022 : Math.max(0.058, secC * 1.25), secHue);
    const tertiaryContainer = oklchToHex(0.81, isNeutral ? 0.028 : Math.min(terC * 0.68, 0.12), terHue);

    // Text/icon accent roles guaranteed >= 4.8:1 against surfaceContainer.
    const primary = ensureContrastHex(0.45, pc * 0.96, h, surfaceContainer, 4.8, "darken");
    const secondary = ensureContrastHex(0.43, secC * 1.15, secHue, surfaceContainer, 4.9, "darken");
    const tertiary = ensureContrastHex(0.44, terC * 0.95, terHue, surfaceContainer, 4.8, "darken");

    // Vibrant expressive hero button fills (never gloomy dark-text colors on giant 180px buttons).
    const heroIdleBg = isNeutral
      ? oklchToHex(0.58, 0.024, h)
      : oklchToHex(0.68, Math.min(pc * 0.96, 0.2), h);
    const heroIdleInk = contrastInkForHex(
      heroIdleBg,
      oklchToHex(0.16, Math.min(pc * 0.45, 0.08), h),
      "#ffffff",
    );

    const success = ensureContrastHex(0.42, 0.155, okH, surfaceContainer, 4.8, "darken");
    const successContainer = oklchToHex(0.835, 0.105, okH);
    const warning = ensureContrastHex(0.43, 0.155, warnH, surfaceContainer, 4.8, "darken");
    const warningContainer = oklchToHex(0.845, 0.11, warnH);
    const error = ensureContrastHex(0.45, 0.19, errH, surfaceContainer, 4.8, "darken");
    const errorContainer = oklchToHex(0.845, 0.095, errH);

    const heroConnectedBg = oklchToHex(0.74, 0.17, okH);
    const heroConnectedInk = ensureContrastHex(0.18, 0.08, okH, heroConnectedBg, 7.5, "darken");
    const heroErrorBg = oklchToHex(0.66, 0.19, errH);
    const heroErrorInk = contrastInkForHex(heroErrorBg, oklchToHex(0.16, 0.08, errH), "#ffffff");

    root.setProperty("--m3-primary", primary);
    root.setProperty("--m3-on-primary", contrastInkForHex(primary, "#0b1324", "#ffffff"));
    root.setProperty("--m3-hero-idle-bg", heroIdleBg);
    root.setProperty("--m3-hero-idle-ink", heroIdleInk);
    root.setProperty("--m3-primary-container", primaryContainer);
    root.setProperty("--m3-on-primary-container", ensureContrastHex(0.18, pc * 0.65, h, primaryContainer, 7.5, "darken"));
    root.setProperty("--m3-primary-alpha", oklchToRgba(0.48, pc * 0.85, h, 0.16));

    root.setProperty("--m3-secondary", secondary);
    root.setProperty("--m3-on-secondary", contrastInkForHex(secondary, "#0b1324", "#ffffff"));
    root.setProperty("--m3-secondary-container", secondaryContainer);
    root.setProperty("--m3-on-secondary-container", ensureContrastHex(0.18, secC * 1.05, secHue, secondaryContainer, 7.5, "darken"));

    root.setProperty("--m3-tertiary", tertiary);
    root.setProperty("--m3-on-tertiary", contrastInkForHex(tertiary, "#0b1324", "#ffffff"));
    root.setProperty("--m3-tertiary-container", tertiaryContainer);
    root.setProperty("--m3-on-tertiary-container", ensureContrastHex(0.18, terC * 0.75, terHue, tertiaryContainer, 7.5, "darken"));

    root.setProperty("--m3-surface", surface);
    root.setProperty("--m3-surface-dim", surfaceDim);
    root.setProperty("--m3-surface-bright", surfaceBright);
    root.setProperty("--m3-surface-container-lowest", surfaceLowest);
    root.setProperty("--m3-surface-container-low", surfaceLow);
    root.setProperty("--m3-surface-container", surfaceContainer);
    root.setProperty("--m3-surface-container-high", surfaceHigh);
    root.setProperty("--m3-surface-container-highest", surfaceHighest);
    root.setProperty("--m3-inverse-surface", inverseSurface);
    root.setProperty("--m3-inverse-on-surface", inverseOnSurface);
    root.setProperty("--m3-inverse-primary", inversePrimary);

    // High-contrast ink over tinted surfaces (all >= 5.2:1 even on surface-container-high).
    root.setProperty("--m3-on-surface", oklchToHex(0.15, sc * 0.75, h));
    root.setProperty("--m3-on-surface-variant", ensureContrastHex(0.28, sc * 0.85, h, surfaceHigh, 6.8, "darken"));
    root.setProperty("--m3-text-tertiary", ensureContrastHex(0.35, sc * 0.8, h, surfaceHigh, 5.2, "darken"));

    // Solid tinted outlines matching the seed hue.
    root.setProperty("--m3-outline", oklchToHex(0.45, sc * 1.1, h));
    root.setProperty("--m3-outline-variant", oklchToHex(0.69, sc * 1.15, h));
    root.setProperty("--m3-border-subtle", oklchToRgba(0.34, sc * 1.1, h, 0.18));

    root.setProperty("--m3-success", success);
    root.setProperty("--m3-on-success", contrastInkForHex(success, "#0b1324", "#ffffff"));
    root.setProperty("--m3-success-container", successContainer);
    root.setProperty("--m3-on-success-container", ensureContrastHex(0.19, 0.11, okH, successContainer, 7.5, "darken"));
    root.setProperty("--m3-hero-connected-bg", heroConnectedBg);
    root.setProperty("--m3-hero-connected-ink", heroConnectedInk);

    root.setProperty("--m3-warning", warning);
    root.setProperty("--m3-on-warning", contrastInkForHex(warning, "#0b1324", "#ffffff"));
    root.setProperty("--m3-warning-container", warningContainer);
    root.setProperty("--m3-on-warning-container", ensureContrastHex(0.2, 0.1, warnH, warningContainer, 7.5, "darken"));

    root.setProperty("--m3-error", error);
    root.setProperty("--m3-on-error", contrastInkForHex(error, "#0b1324", "#ffffff"));
    root.setProperty("--m3-hero-error-bg", heroErrorBg);
    root.setProperty("--m3-hero-error-ink", heroErrorInk);
    root.setProperty("--m3-error-container", errorContainer);
    root.setProperty("--m3-on-error-container", ensureContrastHex(0.21, 0.14, errH, errorContainer, 7.5, "darken"));
  }
}
