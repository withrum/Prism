//! Deterministic parametric SVG shape library for Material 3 Expressive.
//! Every shape shares identical topology: `K = 144` vertices, `M x0 y0 L x1 y1 ... L x143 y143 Z`
//! centered at `(50, 50)` inside `viewBox="0 0 100 100"`, bounded by `r_max <= 44` and `r_min >= 29`.

import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { motion, useReducedMotion, type Transition } from "framer-motion";
import { useI18n } from "../../i18n";
import { useAppTheme, useMotionTokens, type AppTheme } from "../../lib/motion";

export const SHAPE_VERTEX_COUNT = 144;

export type ShapeName =
  | "circle"
  | "squircle"
  | "cookie4"
  | "cookie6"
  | "cookie9"
  | "cookie12"
  | "clover4"
  | "sunny"
  | "arch"
  | "pill";

function binarySearchRadius(theta: number, inside: (x: number, y: number) => boolean): number {
  const cos = Math.cos(theta);
  const sin = Math.sin(theta);
  let lo = 0;
  let hi = 44;
  for (let iter = 0; iter < 24; iter++) {
    const mid = (lo + hi) * 0.5;
    if (inside(mid * cos, mid * sin)) lo = mid;
    else hi = mid;
  }
  return lo;
}

function sampleShapeRadius(name: ShapeName, theta: number, phi: number): number {
  switch (name) {
    case "circle":
      return 42;
    case "squircle": {
      const n = 4.5;
      const a = 36;
      const denom = Math.pow(
        Math.pow(Math.abs(Math.cos(theta)), n) + Math.pow(Math.abs(Math.sin(theta)), n),
        1 / n,
      );
      return a / denom;
    }
    case "cookie4":
      return 38.5 + 4.5 * Math.cos(4 * phi);
    case "cookie6":
      return 39.5 + 3.8 * Math.cos(6 * phi);
    case "cookie9":
      return 40.0 + 3.6 * Math.cos(9 * phi);
    case "cookie12":
      return 39.2 + 4.2 * Math.cos(12 * phi);
    case "clover4":
      return 36.5 + 7.2 * Math.cos(4 * phi);
    case "sunny":
      return 38.5 + 5.2 * Math.pow(Math.cos((8 * phi) / 2), 2) - 2.6;
    case "arch":
      return binarySearchRadius(theta, (x, y) => {
        if (y <= -5) return x * x + (y + 5) * (y + 5) <= 35 * 35;
        if (y <= 21) return Math.abs(x) <= 35;
        if (y <= 34) {
          const ax = Math.abs(x);
          if (ax <= 22) return true;
          const dx = ax - 22;
          const dy = y - 21;
          return dx * dx + dy * dy <= 13 * 13;
        }
        return false;
      });
    case "pill":
      return binarySearchRadius(theta, (x, y) => {
        const ax = Math.max(0, Math.abs(x) - 14);
        return ax * ax + y * y <= 29.5 * 29.5;
      });
  }
}

function buildShapePath(name: ShapeName): string {
  const parts: string[] = [];
  for (let i = 0; i < SHAPE_VERTEX_COUNT; i++) {
    const phi = (2 * Math.PI * i) / SHAPE_VERTEX_COUNT;
    const theta = phi - Math.PI / 2;
    const r = sampleShapeRadius(name, theta, phi);
    const x = 50 + r * Math.cos(theta);
    const y = 50 + r * Math.sin(theta);
    parts.push(`${i === 0 ? "M" : "L"} ${x.toFixed(2)} ${y.toFixed(2)}`);
  }
  parts.push("Z");
  return parts.join(" ");
}

export const SHAPE_PATHS: Record<ShapeName, string> = {
  circle: buildShapePath("circle"),
  squircle: buildShapePath("squircle"),
  cookie4: buildShapePath("cookie4"),
  cookie6: buildShapePath("cookie6"),
  cookie9: buildShapePath("cookie9"),
  cookie12: buildShapePath("cookie12"),
  clover4: buildShapePath("clover4"),
  sunny: buildShapePath("sunny"),
  arch: buildShapePath("arch"),
  pill: buildShapePath("pill"),
};

export const ALL_SHAPE_NAMES: readonly ShapeName[] = [
  "circle",
  "squircle",
  "cookie4",
  "cookie6",
  "cookie9",
  "cookie12",
  "clover4",
  "sunny",
  "arch",
  "pill",
] as const;

export function getShapePath(name: ShapeName): string {
  return SHAPE_PATHS[name];
}

export function verifyExpressiveShapes() {
  const expectedCmds = ["M", ...Array(SHAPE_VERTEX_COUNT - 1).fill("L"), "Z"].join("");
  const details = ALL_SHAPE_NAMES.map((name) => {
    const tokens = SHAPE_PATHS[name].trim().split(/\s+/);
    const cmds = tokens.filter((t) => /^[MLZ]$/.test(t));
    const xs: number[] = [];
    const ys: number[] = [];
    const rs: number[] = [];
    for (let i = 0; i < tokens.length; i++) {
      if (tokens[i] === "M" || tokens[i] === "L") {
        const x = parseFloat(tokens[i + 1]);
        const y = parseFloat(tokens[i + 2]);
        xs.push(x);
        ys.push(y);
        rs.push(Math.hypot(x - 50, y - 50));
      }
    }
    const minCoord = Math.min(...xs, ...ys);
    const maxCoord = Math.max(...xs, ...ys);
    const rMin = Math.min(...rs);
    const rMax = Math.max(...rs);
    const ok =
      cmds.join("") === expectedCmds &&
      xs.length === SHAPE_VERTEX_COUNT &&
      minCoord >= 5 &&
      maxCoord <= 95 &&
      rMin >= 29 &&
      rMax <= 44;
    return { name, vertices: xs.length, minCoord, maxCoord, rMin, rMax, ok };
  });
  return { ok: details.every((d) => d.ok), details };
}

export function ExpressiveShape({
  shape,
  className = "",
  fill = "currentColor",
  stroke,
  strokeWidth = 0,
  transition,
}: {
  shape: ShapeName;
  className?: string;
  fill?: string;
  stroke?: string;
  strokeWidth?: number;
  transition?: Transition;
}) {
  const tokens = useMotionTokens();
  return (
    <svg
      viewBox="0 0 100 100"
      overflow="visible"
      className={className}
      aria-hidden="true"
    >
      <motion.path
        d={SHAPE_PATHS[shape]}
        animate={{ d: SHAPE_PATHS[shape] }}
        transition={transition ?? tokens.spatialDefault}
        fill={fill}
        stroke={stroke}
        strokeWidth={strokeWidth}
        strokeLinejoin="round"
      />
    </svg>
  );
}

export function ExpressiveShapeBadge({
  shape = "cookie9",
  size = 44,
  fill = "var(--accent-soft)",
  color = "var(--accent-on-soft)",
  stroke,
  strokeWidth = 0,
  className = "",
  children,
}: {
  shape?: ShapeName;
  size?: number;
  fill?: string;
  color?: string;
  stroke?: string;
  strokeWidth?: number;
  className?: string;
  children: ReactNode;
}) {
  const theme = useAppTheme();

  if (theme === "liquid-fluid") {
    const isDefaultFill = fill === "var(--accent-soft)";
    return (
      <span
        className={`fluid-shape-badge relative inline-flex shrink-0 items-center justify-center rounded-[28%] ${className}`}
        style={{
          width: `${size / 16}rem`,
          height: `${size / 16}rem`,
          color,
          ...(isDefaultFill ? {} : { background: fill }),
          ...(stroke ? { borderColor: stroke } : {}),
        }}
      >
        <span className="pointer-events-none relative z-10 flex items-center justify-center">
          {children}
        </span>
      </span>
    );
  }

  return (
    <span
      className={`relative inline-flex shrink-0 items-center justify-center ${className}`}
      style={{ width: `${size / 16}rem`, height: `${size / 16}rem`, color }}
    >
      <ExpressiveShape
        shape={shape}
        fill={fill}
        stroke={stroke}
        strokeWidth={strokeWidth}
        className="pointer-events-none absolute inset-0 h-full w-full"
      />
      <span className="pointer-events-none relative z-10 flex items-center justify-center">
        {children}
      </span>
    </span>
  );
}

const LOADER_SEQUENCE: ShapeName[] = ["cookie4", "cookie9", "clover4", "circle"];

let loaderStep = 0;
let loaderTimer: ReturnType<typeof setInterval> | null = null;
const loaderListeners = new Set<(step: number) => void>();

function subscribeLoaderStep(cb: (step: number) => void): () => void {
  loaderListeners.add(cb);
  if (loaderTimer === null) {
    loaderTimer = setInterval(() => {
      loaderStep = (loaderStep + 1) % LOADER_SEQUENCE.length;
      for (const listener of loaderListeners) {
        listener(loaderStep);
      }
    }, 650);
  }
  return () => {
    loaderListeners.delete(cb);
    if (loaderListeners.size === 0 && loaderTimer !== null) {
      clearInterval(loaderTimer);
      loaderTimer = null;
    }
  };
}

export function ExpressiveLoader({
  size = 18,
  color = "currentColor",
  ariaLabel,
  className = "",
}: {
  size?: number;
  color?: string;
  ariaLabel?: string;
  className?: string;
}) {
  const { t } = useI18n();
  const theme = useAppTheme();
  const reduced = useReducedMotion();
  const tokens = useMotionTokens();
  const [step, setStep] = useState(() => loaderStep);

  useEffect(() => {
    if (reduced || theme === "liquid-fluid") return;
    setStep(loaderStep);
    return subscribeLoaderStep(setStep);
  }, [reduced, theme]);

  if (theme === "liquid-fluid") {
    return (
      <span
        role="status"
        className={`inline-flex shrink-0 items-center justify-center ${className}`}
        style={{ width: `${size / 16}rem`, height: `${size / 16}rem`, color }}
        aria-label={ariaLabel ?? t.common.loading}
      >
        <svg
          viewBox="0 0 24 24"
          fill="none"
          aria-hidden="true"
          className={`h-full w-full ${reduced ? "" : "fluid-spinner-spin"}`}
        >
          <circle
            cx="12"
            cy="12"
            r="9"
            stroke="currentColor"
            strokeOpacity="0.22"
            strokeWidth="2.5"
          />
          <path
            d="M12 3a9 9 0 0 1 9 9"
            stroke="currentColor"
            strokeWidth="2.5"
            strokeLinecap="round"
          />
        </svg>
      </span>
    );
  }

  const shape = reduced ? "cookie9" : LOADER_SEQUENCE[step];

  return (
    <motion.span
      role="status"
      className={`inline-flex shrink-0 items-center justify-center ${className}`}
      style={{ width: `${size / 16}rem`, height: `${size / 16}rem`, color }}
      animate={reduced ? undefined : { rotate: 360 }}
      transition={reduced ? undefined : { duration: 3.2, repeat: Infinity, ease: "linear" }}
      aria-label={ariaLabel ?? t.common.loading}
    >
      <ExpressiveShape
        shape={shape}
        fill="currentColor"
        transition={tokens.spatialDefault}
        className="h-full w-full"
      />
    </motion.span>
  );
}

const WAVE_HEIGHT = 12;
const WAVE_LENGTH = 24;
const WAVE_AMPLITUDE = 3.1;

function buildSineWavePath(width: number, height: number, wavelength: number, amplitude: number): string {
  const mid = height / 2;
  const totalWidth = Math.max(wavelength, width);
  const stepPx = 2;
  const steps = Math.max(24, Math.ceil(totalWidth / stepPx));
  const segs: string[] = [];
  for (let i = 0; i <= steps; i++) {
    const x = (i / steps) * totalWidth;
    const y = mid + amplitude * Math.sin((x / wavelength) * Math.PI * 2);
    segs.push(`${i === 0 ? "M" : "L"} ${x.toFixed(2)} ${y.toFixed(2)}`);
  }
  return segs.join(" ");
}

export function WavyProgress({
  percent = 0,
  indeterminate = false,
  color = "var(--accent)",
  trackColor = "var(--surface-active)",
  theme: themeOverride,
  ariaLabel,
  className = "",
}: {
  percent?: number;
  indeterminate?: boolean;
  color?: string;
  trackColor?: string;
  theme?: AppTheme;
  ariaLabel?: string;
  className?: string;
}) {
  const ctxTheme = useAppTheme();
  const theme = themeOverride ?? ctxTheme;
  const reduced = useReducedMotion();
  const clamped = Math.max(0, Math.min(100, percent));
  const containerRef = useRef<HTMLDivElement | null>(null);
  const [measuredWidth, setMeasuredWidth] = useState(240);

  useEffect(() => {
    const el = containerRef.current;
    if (!el || theme === "liquid-fluid") return;
    const update = () => {
      const w = Math.round(el.getBoundingClientRect().width);
      if (w > 12) setMeasuredWidth(w);
    };
    update();
    if (typeof ResizeObserver === "undefined") return;
    const ro = new ResizeObserver(update);
    ro.observe(el);
    return () => ro.disconnect();
  }, [theme]);

  const waveWidth = indeterminate ? measuredWidth + WAVE_LENGTH * 2 : measuredWidth;
  const wavePath = useMemo(
    () => buildSineWavePath(waveWidth, WAVE_HEIGHT, WAVE_LENGTH, WAVE_AMPLITUDE),
    [waveWidth],
  );

  if (theme === "liquid-fluid") {
    const fluidTrack =
      trackColor === "var(--surface-active)"
        ? "var(--fluid-progress-track, var(--surface-subtle))"
        : trackColor;
    const isDefaultAccent = color === "var(--accent)";
    const fillBg = isDefaultAccent
      ? "linear-gradient(90deg, var(--accent-vivid, var(--accent)), var(--accent-2))"
      : color;
    const trackGlow =
      indeterminate || clamped > 0
        ? `0 0 10px -1px color-mix(in srgb, ${isDefaultAccent ? "var(--accent-vivid, var(--accent))" : color} 42%, transparent)`
        : undefined;

    return (
      <div
        role="progressbar"
        aria-label={ariaLabel}
        aria-valuemin={0}
        aria-valuemax={100}
        aria-valuenow={indeterminate ? undefined : Math.round(clamped)}
        className={`relative h-1.5 w-full overflow-hidden rounded-full ${className}`}
        style={{ backgroundColor: fluidTrack, boxShadow: trackGlow }}
      >
        {indeterminate ? (
          <motion.div
            aria-hidden="true"
            className="h-full w-[42%] rounded-full"
            style={{
              background: fillBg,
              boxShadow: "inset 0 1px 0 rgba(255, 255, 255, 0.35)",
            }}
            animate={reduced ? undefined : { x: ["0%", "138%"] }}
            transition={
              reduced
                ? undefined
                : { duration: 1.15, repeat: Infinity, repeatType: "mirror", ease: "easeInOut" }
            }
          />
        ) : (
          <div
            aria-hidden="true"
            className="h-full rounded-full transition-all duration-300"
            style={{
              width: `${clamped}%`,
              minWidth: clamped > 0 ? "0.375rem" : undefined,
              background: fillBg,
              boxShadow: clamped > 0 ? "inset 0 1px 0 rgba(255, 255, 255, 0.35)" : undefined,
            }}
          />
        )}
      </div>
    );
  }

  return (
    <div
      ref={containerRef}
      role="progressbar"
      aria-label={ariaLabel}
      aria-valuemin={0}
      aria-valuemax={100}
      aria-valuenow={indeterminate ? undefined : Math.round(clamped)}
      className={`relative h-3 w-full overflow-hidden ${className}`}
    >
      {/* Subtle flat background track */}
      <div
        aria-hidden="true"
        className="absolute left-0 right-0 top-1/2 h-[3px] -translate-y-1/2 rounded-full opacity-45"
        style={{ backgroundColor: trackColor }}
      />
      {/* Active wavy track with constant physical wavelength and non-scaling stroke */}
      {indeterminate ? (
        <div aria-hidden="true" className="absolute inset-0 overflow-hidden">
          <svg
            width={waveWidth}
            height={WAVE_HEIGHT}
            viewBox={`0 0 ${waveWidth} ${WAVE_HEIGHT}`}
            className="h-full max-w-none"
          >
            <motion.path
              d={wavePath}
              fill="none"
              stroke={color}
              strokeWidth="2.6"
              strokeLinecap="round"
              vectorEffect="non-scaling-stroke"
              animate={reduced ? undefined : { x: [0, -WAVE_LENGTH] }}
              transition={reduced ? undefined : { duration: 0.9, repeat: Infinity, ease: "linear" }}
            />
          </svg>
        </div>
      ) : (
        <div
          aria-hidden="true"
          className="absolute bottom-0 left-0 top-0 overflow-hidden transition-[width] duration-300"
          style={{ width: `${clamped}%` }}
        >
          <svg
            width={measuredWidth}
            height={WAVE_HEIGHT}
            viewBox={`0 0 ${measuredWidth} ${WAVE_HEIGHT}`}
            className="h-full max-w-none"
          >
            <path
              d={wavePath}
              fill="none"
              stroke={color}
              strokeWidth="2.6"
              strokeLinecap="round"
              vectorEffect="non-scaling-stroke"
            />
          </svg>
        </div>
      )}
    </div>
  );
}
