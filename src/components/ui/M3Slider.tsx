//! Material 3 Expressive segmented slider with handle gap cutout, step stops, and value indicator.

import { useEffect, useRef, useState } from "react";
import { AnimatePresence, motion } from "framer-motion";
import { useAppTheme, useMotionTokens } from "../../lib/motion";

export function M3Slider({
  value,
  min,
  max,
  step = 1,
  onChange,
  onCommit,
  ariaLabel,
  formatValue = (v) => String(v),
  marks,
  className = "",
}: {
  value: number;
  min: number;
  max: number;
  step?: number;
  onChange: (value: number) => void;
  /** Called once when a pointer drag finishes, a mark is clicked, or keyboard adjusts the value. */
  onCommit?: (value: number) => void;
  ariaLabel: string;
  formatValue?: (v: number) => string;
  marks?: number[];
  className?: string;
}) {
  const theme = useAppTheme();
  const tokens = useMotionTokens();
  const isM3 = theme === "material3";

  const [active, setActive] = useState(false);
  const [focusVisible, setFocusVisible] = useState(false);
  const draggingRef = useRef(false);
  const latestRef = useRef(value);
  const committedRef = useRef(value);
  const onCommitRef = useRef(onCommit);
  onCommitRef.current = onCommit;

  useEffect(() => {
    if (!draggingRef.current) {
      latestRef.current = value;
      committedRef.current = value;
    }
  }, [value]);

  const finishDragRef = useRef<() => void>(() => {});
  finishDragRef.current = () => {
    if (!draggingRef.current) return;
    draggingRef.current = false;
    setActive(false);
    const next = latestRef.current;
    if (next !== committedRef.current) {
      committedRef.current = next;
      onCommitRef.current?.(next);
    }
  };

  useEffect(() => {
    const onWinUp = () => finishDragRef.current();
    window.addEventListener("pointerup", onWinUp);
    window.addEventListener("pointercancel", onWinUp);
    return () => {
      window.removeEventListener("pointerup", onWinUp);
      window.removeEventListener("pointercancel", onWinUp);
    };
  }, []);

  const clamped = Math.min(max, Math.max(min, value));
  const pct = max > min ? ((clamped - min) / (max - min)) * 100 : 0;

  return (
    <div className={`flex flex-col gap-1.5 select-none ${className}`}>
      <div className="relative flex h-9 w-full items-center">
        {isM3 ? (
          <>
            {/* M3 Expressive Visual Track Layer */}
            <div className="pointer-events-none relative flex h-3 w-full items-center">
              {/* Active track segment (stops cleanly with 6px gap before handle) */}
              <div
                className="h-full rounded-l-[6px] rounded-r-[3px] transition-[width] duration-75"
                style={{
                  width: `max(0px, calc(${pct}% - 7px))`,
                  backgroundColor: "var(--primary)",
                }}
              />

              {/* Inactive track segment (starts 6px after handle) */}
              <div
                className="ml-auto h-full rounded-l-[3px] rounded-r-[6px] transition-[width] duration-75"
                style={{
                  width: `max(0px, calc(${100 - pct}% - 7px))`,
                  backgroundColor: "var(--secondary-container)",
                }}
              />

              {/* Subtle M3 stop dots inset cleanly inside the rounded track caps */}
              {marks &&
                marks.map((m) => {
                  const mp = ((m - min) / (max - min)) * 100;
                  if (Math.abs(mp - pct) < 4) return null;
                  const passed = m < clamped;
                  return (
                    <span
                      key={m}
                      aria-hidden="true"
                      className="absolute top-1/2 h-1 w-1 -translate-x-1/2 -translate-y-1/2 rounded-full"
                      style={{
                        left: `calc(6px + (100% - 12px) * ${mp / 100})`,
                        backgroundColor: passed
                          ? "color-mix(in srgb, var(--on-primary) 55%, transparent)"
                          : "color-mix(in srgb, var(--on-secondary-container) 45%, transparent)",
                      }}
                    />
                  );
                })}
            </div>

            {/* M3 Expressive Vertical Handle + Floating Value Indicator */}
            <div
              aria-hidden="true"
              className="pointer-events-none absolute top-1/2 -translate-x-1/2 -translate-y-1/2 transition-[left] duration-75"
              style={{ left: `calc(3px + (100% - 6px) * ${pct / 100})` }}
            >
              <AnimatePresence>
                {active && (
                  <motion.span
                    initial={{ opacity: 0, y: 4, scale: 0.85 }}
                    animate={{ opacity: 1, y: 0, scale: 1 }}
                    exit={{ opacity: 0, y: 4, scale: 0.85 }}
                    transition={tokens.spatialFast}
                    className={`absolute bottom-full mb-2 whitespace-nowrap rounded-full bg-[var(--inverse-surface)] px-2.5 py-0.5 font-mono text-[0.6875rem] font-semibold tabular-nums text-[var(--inverse-on-surface)] shadow-md ${
                      pct < 12
                        ? "left-0"
                        : pct > 88
                          ? "right-0"
                          : "left-1/2 -translate-x-1/2"
                    }`}
                  >
                    {formatValue(clamped)}
                  </motion.span>
                )}
              </AnimatePresence>

              <motion.span
                animate={{
                  width: active ? 6 : 4,
                  height: active ? 30 : 26,
                }}
                transition={tokens.spatialFast}
                className="block rounded-full bg-[var(--primary)]"
              />
            </div>
          </>
        ) : (
          <>
            {/* Liquid Fluid Sleek Glass Track + Luminous Gradient Fill */}
            <div
              className="pointer-events-none relative h-1.5 w-full overflow-hidden rounded-full"
              style={{
                backgroundColor: "var(--fluid-progress-track, var(--surface-subtle))",
                boxShadow: "inset 0 1px 2px rgba(0, 0, 0, 0.14)",
              }}
            >
              <div
                className="h-full rounded-full transition-[width] duration-75"
                style={{
                  width: pct <= 0 ? "0%" : `calc(0.5625rem + (100% - 1.125rem) * ${pct / 100})`,
                  background: "linear-gradient(90deg, var(--accent-vivid, var(--accent)), var(--accent-2))",
                  boxShadow:
                    pct > 0
                      ? "0 0 10px color-mix(in srgb, var(--accent-vivid, var(--accent)) 45%, transparent)"
                      : undefined,
                }}
              />
              {marks &&
                marks.map((m) => {
                  const mp = ((m - min) / (max - min)) * 100;
                  if (Math.abs(mp - pct) < 4) return null;
                  return (
                    <span
                      key={m}
                      aria-hidden="true"
                      className="absolute top-1/2 h-1 w-1 -translate-x-1/2 -translate-y-1/2 rounded-full"
                      style={{
                        left: `calc(0.5625rem + (100% - 1.125rem) * ${mp / 100})`,
                        backgroundColor:
                          m < clamped ? "rgba(255, 255, 255, 0.55)" : "var(--text-tertiary)",
                        opacity: m < clamped ? 0.75 : 0.4,
                      }}
                    />
                  );
                })}
            </div>

            {/* Liquid Fluid Glossy Pearl Handle + Frosted Glass Value Pill */}
            <div
              aria-hidden="true"
              className="pointer-events-none absolute top-1/2 -translate-x-1/2 -translate-y-1/2 transition-[left] duration-75"
              style={{ left: `calc(0.5625rem + (100% - 1.125rem) * ${pct / 100})` }}
            >
              <AnimatePresence>
                {active && (
                  <motion.span
                    initial={{ opacity: 0, y: 4, scale: 0.88 }}
                    animate={{ opacity: 1, y: 0, scale: 1 }}
                    exit={{ opacity: 0, y: 4, scale: 0.88 }}
                    transition={tokens.spatialFast}
                    className={`prism-surface-floating absolute bottom-full z-20 mb-1.5 whitespace-nowrap rounded-full px-2.5 py-0.5 font-mono text-[0.6875rem] font-semibold tabular-nums text-ink ${
                      pct < 12
                        ? "left-0"
                        : pct > 88
                          ? "right-0"
                          : "left-1/2 -translate-x-1/2"
                    }`}
                  >
                    {formatValue(clamped)}
                  </motion.span>
                )}
              </AnimatePresence>

              <motion.span
                animate={{ scale: active ? 1.12 : 1 }}
                transition={tokens.spatialFast}
                className="block h-[1.125rem] w-[1.125rem] rounded-full border-2"
                style={{
                  backgroundColor: "#ffffff",
                  borderColor: "var(--accent)",
                  boxShadow: focusVisible
                    ? "0 0 0 3px var(--focus-ring), 0 2px 10px color-mix(in srgb, var(--accent-vivid, var(--accent)) 45%, transparent)"
                    : active
                      ? "0 2px 10px color-mix(in srgb, var(--accent-vivid, var(--accent)) 45%, transparent), 0 1px 3px rgba(0,0,0,0.22)"
                      : "0 2px 6px rgba(0, 0, 0, 0.24)",
                }}
              />
            </div>
          </>
        )}

        {/* Native accessible range input overlaid for full keyboard / pointer / screen-reader support */}
        <input
          type="range"
          min={min}
          max={max}
          step={step}
          value={clamped}
          aria-label={ariaLabel}
          aria-valuetext={formatValue(clamped)}
          onChange={(e) => {
            const next = Number(e.target.value);
            latestRef.current = next;
            onChange(next);
            if (!draggingRef.current) {
              committedRef.current = next;
              onCommit?.(next);
            }
          }}
          onPointerDown={() => {
            draggingRef.current = true;
            setActive(true);
          }}
          onPointerUp={() => finishDragRef.current()}
          onPointerCancel={() => finishDragRef.current()}
          onFocus={(e) => {
            setActive(true);
            setFocusVisible(
              document.documentElement.dataset.focusModality === "keyboard" &&
                e.currentTarget.matches(":focus-visible"),
            );
          }}
          onBlur={() => {
            setFocusVisible(false);
            if (!draggingRef.current) setActive(false);
          }}
          className="absolute inset-0 h-full w-full cursor-pointer opacity-0"
        />
      </div>

      {marks && marks.length > 0 && (
        <div className="relative h-4 w-full font-mono text-[0.6875rem] tabular-nums text-ink-3">
          {marks.map((m, idx) => {
            const mp = ((m - min) / (max - min)) * 100;
            const align =
              idx === 0
                ? "translate-x-0"
                : idx === marks.length - 1
                  ? "-translate-x-full"
                  : "-translate-x-1/2";
            const isCurrent = m === clamped;
            const isEdge = idx === 0 || idx === marks.length - 1;
            const markLeft =
              !isM3 && !isEdge
                ? `calc(0.5625rem + (100% - 1.125rem) * ${mp / 100})`
                : `${mp}%`;
            return (
              <button
                key={m}
                type="button"
                tabIndex={-1}
                onClick={() => {
                  latestRef.current = m;
                  committedRef.current = m;
                  onChange(m);
                  onCommit?.(m);
                }}
                style={{ left: markLeft }}
                className={`absolute top-0 ${align} transition-colors hover:text-ink ${
                  isCurrent ? "font-semibold text-accent" : ""
                }`}
              >
                {formatValue(m)}
              </button>
            );
          })}
        </div>
      )}
    </div>
  );
}
