//! Single-source-of-truth Connect hero button.
//! Locked 1:1 square wrapper (`aspect-square`) with identical `d` path string shared
//! across the breathing halo, fill, state layer, focus ring, and press ripple.

import { useEffect, useId, useState } from "react";
import { AnimatePresence, motion, useReducedMotion } from "framer-motion";
import { Power } from "lucide-react";
import { useAppTheme, useMotionTokens } from "../../lib/motion";
import type { ConnectionStatus } from "../../types/prism";
import { getShapePath, type ShapeName } from "./ExpressiveShape";

export function ConnectHeroButton({
  status,
  isBusy,
  hasServer = true,
  label,
  cancelLabel,
  onClick,
}: {
  status: ConnectionStatus;
  isBusy: boolean;
  hasServer?: boolean;
  label: string;
  cancelLabel?: string;
  onClick: () => void;
}) {
  const theme = useAppTheme();
  const tokens = useMotionTokens();
  const reduced = useReducedMotion();
  const uid = useId();
  const [hovered, setHovered] = useState(false);
  const [focusVisible, setFocusVisible] = useState(false);
  const [phase, setPhase] = useState(0);
  const [rippleKey, setRippleKey] = useState(0);

  const isM3 = theme === "material3";
  const isConnected = status === "connected";
  const isConnecting = status === "connecting" || isBusy;
  const isError = status === "error";
  const isEmptyIdle = !hasServer && !isConnected && !isConnecting && !isError;

  useEffect(() => {
    if (!isM3 || !isConnecting || reduced) {
      setPhase(0);
      return;
    }
    const timer = setInterval(() => setPhase((p) => (p === 0 ? 1 : 0)), 850);
    return () => clearInterval(timer);
  }, [isM3, isConnecting, reduced]);

  const labelIsLong = label.length > 9;

  // ── Liquid Fluid: Optical Multi-Layer Luminous Glass Orb (zero M3 cookie shapes) ──
  if (!isM3) {
    const orb = (() => {
      if (isConnected) {
        return {
          top: "var(--fluid-orb-connected-top)",
          bottom: "var(--fluid-orb-connected-bottom)",
          ringStart: "var(--sem-green)",
          ringEnd: "#6ee7b7",
          bloom: "rgba(16, 185, 129, 0.42)",
          iconColor: "var(--fluid-orb-connected-ink)",
          labelColor: "var(--fluid-orb-connected-ink)",
          waveColor: "var(--sem-green)",
        };
      }
      if (isConnecting) {
        return {
          top: "var(--fluid-orb-connecting-top)",
          bottom: "var(--fluid-orb-connecting-bottom)",
          ringStart: "var(--sem-orange)",
          ringEnd: "var(--accent-vivid, var(--accent))",
          bloom: "rgba(251, 191, 36, 0.34)",
          iconColor: "var(--sem-orange-fg)",
          labelColor: "var(--sem-orange-fg)",
          waveColor: "var(--sem-orange)",
        };
      }
      if (isError) {
        return {
          top: "var(--fluid-orb-error-top)",
          bottom: "var(--fluid-orb-error-bottom)",
          ringStart: "var(--sem-red)",
          ringEnd: "var(--sem-red-fg)",
          bloom: "rgba(248, 113, 113, 0.36)",
          iconColor: "var(--sem-red-fg)",
          labelColor: "var(--sem-red-fg)",
          waveColor: "var(--sem-red)",
        };
      }
      if (isEmptyIdle) {
        return {
          top: "var(--surface-subtle)",
          bottom: "var(--surface-pane)",
          ringStart: "var(--border-card)",
          ringEnd: "var(--border-subtle)",
          bloom: "transparent",
          iconColor: "var(--text-tertiary)",
          labelColor: "var(--text-tertiary)",
          waveColor: "var(--border-card)",
        };
      }
      // Ready / Disconnected: cool neutral frosted orb with vivid accent perimeter & icon
      // so even a green accent stays unmistakably distinct from the awakened emerald Connected state.
      return {
        top: "var(--fluid-orb-idle-top)",
        bottom: "var(--fluid-orb-idle-bottom)",
        ringStart: "var(--accent-vivid, var(--accent))",
        ringEnd: "var(--accent-2)",
        bloom: "var(--fluid-orb-idle-bloom)",
        iconColor: "var(--accent)",
        labelColor: "var(--text-primary)",
        waveColor: "var(--accent-vivid, var(--accent))",
      };
    })();

    const fillGradId = `${uid}-orb-fill`;
    const ringGradId = `${uid}-orb-ring`;
    const specGradId = `${uid}-orb-spec`;
    const rimGradId = `${uid}-orb-rim`;
    const arcGradId = `${uid}-orb-arc`;
    const clipId = `${uid}-orb-clip`;

    return (
      <div className="relative aspect-square w-[min(100%,clamp(8.75rem,24vh,11.5rem))] shrink-0 select-none">
        {/* Soft ambient radial bloom cast onto the glass panel behind the orb */}
        {!isEmptyIdle && (
          <motion.div
            aria-hidden="true"
            className="pointer-events-none absolute -inset-4 rounded-full"
            style={{
              background: `radial-gradient(circle, ${orb.bloom} 0%, transparent 68%)`,
            }}
            animate={
              reduced
                ? { scale: 1, opacity: isConnected || isConnecting ? 0.85 : hovered ? 0.8 : 0.5 }
                : isConnected
                  ? { scale: [0.96, 1.12], opacity: [0.65, 1] }
                  : isConnecting
                    ? { scale: [0.94, 1.08], opacity: [0.55, 0.92] }
                    : { scale: hovered ? 1.1 : 1, opacity: hovered ? 0.95 : 0.58 }
            }
            transition={
              reduced || (!isConnected && !isConnecting)
                ? tokens.effectsDefault
                : {
                    duration: isConnecting ? 1.25 : 2.6,
                    repeat: Infinity,
                    repeatType: "reverse",
                    ease: "easeInOut",
                  }
            }
          />
        )}

        {/* Concentric breathing luminous wave ring for active states */}
        {(isConnected || isConnecting) && !reduced && (
          <motion.svg
            viewBox="0 0 100 100"
            overflow="visible"
            aria-hidden="true"
            className="pointer-events-none absolute inset-0 h-full w-full"
            style={{ transformOrigin: "50% 50%" }}
            animate={{ scale: [1.01, 1.15], opacity: [0.46, 0] }}
            transition={{
              duration: isConnecting ? 1.35 : 2.5,
              repeat: Infinity,
              ease: [0.22, 1, 0.36, 1],
            }}
          >
            <circle
              cx="50"
              cy="50"
              r="42.5"
              fill="none"
              stroke={orb.waveColor}
              strokeWidth="1.6"
            />
          </motion.svg>
        )}

        <motion.button
          type="button"
          onClick={() => {
            if (!reduced && !isBusy) setRippleKey((k) => k + 1);
            onClick();
          }}
          disabled={isBusy}
          title={status === "connecting" && cancelLabel ? cancelLabel : undefined}
          aria-label={status === "connecting" && cancelLabel ? `${label} — ${cancelLabel}` : label}
          onHoverStart={() => setHovered(true)}
          onHoverEnd={() => setHovered(false)}
          onFocus={(e) =>
            setFocusVisible(
              document.documentElement.dataset.focusModality === "keyboard" &&
                e.currentTarget.matches(":focus-visible"),
            )
          }
          onBlur={() => setFocusVisible(false)}
          whileHover={isBusy || isEmptyIdle ? undefined : { scale: 1.035, transition: tokens.spatialDefault }}
          whileTap={isBusy ? undefined : { scale: 0.945, transition: tokens.spatialFast }}
          animate={isError && !reduced ? { x: [0, -6, 6, -4, 4, 0] } : { x: 0 }}
          transition={isError ? { duration: 0.36 } : tokens.spatialSlow}
          className="relative h-full w-full cursor-pointer bg-transparent p-0 focus:outline-none focus-visible:outline-none disabled:cursor-wait"
        >
          <svg
            viewBox="0 0 100 100"
            overflow="visible"
            className="h-full w-full"
            aria-hidden="true"
          >
            <defs>
              <radialGradient id={fillGradId} cx="35%" cy="26%" r="74%">
                <stop offset="0%" stopColor={orb.top} />
                <stop offset="100%" stopColor={orb.bottom} />
              </radialGradient>
              <linearGradient id={ringGradId} x1="15%" y1="10%" x2="85%" y2="90%">
                <stop offset="0%" stopColor={orb.ringStart} />
                <stop offset="100%" stopColor={orb.ringEnd} />
              </linearGradient>
              <linearGradient id={specGradId} x1="50%" y1="0%" x2="50%" y2="100%">
                <stop offset="0%" stopColor="var(--fluid-orb-specular)" />
                <stop offset="100%" stopColor="rgba(255, 255, 255, 0)" />
              </linearGradient>
              <linearGradient id={rimGradId} x1="50%" y1="0%" x2="50%" y2="100%">
                <stop offset="0%" stopColor="rgba(255, 255, 255, 0.45)" />
                <stop offset="55%" stopColor="rgba(255, 255, 255, 0.08)" />
                <stop offset="100%" stopColor="rgba(255, 255, 255, 0.02)" />
              </linearGradient>
              <linearGradient id={arcGradId} x1="0%" y1="0%" x2="100%" y2="100%">
                <stop offset="0%" stopColor={orb.ringStart} stopOpacity="0" />
                <stop offset="55%" stopColor={orb.ringStart} stopOpacity="0.85" />
                <stop offset="100%" stopColor={orb.ringEnd} stopOpacity="1" />
              </linearGradient>
              <clipPath id={clipId}>
                <circle cx="50" cy="50" r="41.4" />
              </clipPath>
            </defs>

            {/* Keyboard focus-visible concentric ring */}
            {focusVisible && (
              <circle
                cx="50"
                cy="50"
                r="47.5"
                fill="none"
                stroke="var(--accent)"
                strokeWidth="2.2"
              />
            )}

            {/* Main optical glass orb core */}
            <circle cx="50" cy="50" r="42" fill={`url(#${fillGradId})`} />

            {/* Overhead glass specular reflection + subtle hover luminance */}
            <g clipPath={`url(#${clipId})`}>
              <ellipse cx="50" cy="23" rx="24" ry="11.5" fill={`url(#${specGradId})`} />
              {!isEmptyIdle && (
                <motion.circle
                  cx="50"
                  cy="50"
                  r="41.4"
                  fill={orb.ringStart}
                  animate={{ fillOpacity: hovered ? 0.1 : 0 }}
                  transition={tokens.effectsFast}
                />
              )}
            </g>

            {/* Crisp top-weighted inner glass rim */}
            <circle
              cx="50"
              cy="50"
              r="41.1"
              fill="none"
              stroke={`url(#${rimGradId})`}
              strokeWidth="0.9"
            />

            {/* Gradient perimeter ring */}
            <circle
              cx="50"
              cy="50"
              r="42"
              fill="none"
              stroke={`url(#${ringGradId})`}
              strokeWidth={isConnected || hovered ? "2.1" : "1.8"}
              strokeOpacity={isConnecting ? 0.35 : 1}
              style={{ transition: "stroke-width 200ms ease, stroke-opacity 200ms ease" }}
            />

            {/* Silky spinning luminous arc while connecting */}
            {isConnecting && (
              <g className={!reduced ? "fluid-orb-spin-arc" : undefined}>
                <circle
                  cx="50"
                  cy="50"
                  r="42"
                  fill="none"
                  stroke={`url(#${arcGradId})`}
                  strokeWidth="2.6"
                  strokeLinecap="round"
                  strokeDasharray="76 190"
                />
              </g>
            )}

            {/* Smooth circular press ripple */}
            <AnimatePresence>
              {rippleKey > 0 && !reduced && (
                <motion.circle
                  key={rippleKey}
                  cx="50"
                  cy="50"
                  r="42"
                  fill="none"
                  stroke={orb.waveColor}
                  strokeWidth="2.2"
                  style={{ transformOrigin: "50px 50px" }}
                  initial={{ scale: 0.96, opacity: 0.48 }}
                  animate={{ scale: 1.18, opacity: 0 }}
                  exit={{ opacity: 0 }}
                  transition={{ duration: 0.44, ease: [0.22, 1, 0.36, 1] }}
                />
              )}
            </AnimatePresence>
          </svg>

          {/* Centered Power icon + status label */}
          <span className="pointer-events-none absolute inset-0 flex flex-col items-center justify-center gap-1.5 px-4">
            <motion.span
              style={{ color: orb.iconColor }}
              animate={
                isConnecting && !reduced
                  ? { scale: [0.92, 1.08], opacity: [0.75, 1] }
                  : { scale: 1, opacity: 1 }
              }
              transition={
                isConnecting && !reduced
                  ? { duration: 0.75, repeat: Infinity, repeatType: "reverse", ease: "easeInOut" }
                  : tokens.effectsFast
              }
            >
              <Power className="h-8 w-8" strokeWidth={2.05} />
            </motion.span>
            <span
              style={{ color: orb.labelColor }}
              className={`max-w-full truncate font-semibold tracking-tight ${
                labelIsLong ? "text-[0.75rem]" : "text-[0.875rem]"
              }`}
            >
              {label}
            </span>
          </span>
        </motion.button>
      </div>
    );
  }

  // ── Material 3 Expressive: Pure Filled Morphable Parametric Shape (unchanged) ──
  let shapeName: ShapeName;
  if (isError) {
    shapeName = "cookie6";
  } else if (isConnecting) {
    shapeName = phase === 0 ? "cookie9" : "cookie12";
  } else if (isConnected) {
    shapeName = hovered ? "sunny" : "cookie12";
  } else if (isEmptyIdle) {
    shapeName = "squircle";
  } else {
    shapeName = hovered ? "cookie12" : "cookie9";
  }

  const d = getShapePath(shapeName);

  const palette = (() => {
    if (isConnected) {
      return {
        fill: "var(--hero-connected-bg)",
        ink: "var(--hero-connected-ink)",
        halo: "var(--hero-connected-bg)",
      };
    }
    if (isConnecting) {
      return {
        fill: "var(--warning-container)",
        ink: "var(--on-warning-container)",
        halo: "var(--warning)",
      };
    }
    if (isError) {
      return {
        fill: "var(--hero-error-bg)",
        ink: "var(--hero-error-ink)",
        halo: "var(--hero-error-bg)",
      };
    }
    if (isEmptyIdle) {
      return {
        fill: "var(--surface-container-highest)",
        ink: "var(--on-surface-variant)",
        halo: "var(--outline)",
      };
    }
    return {
      fill: "var(--hero-idle-bg)",
      ink: "var(--hero-idle-ink)",
      halo: "var(--hero-idle-bg)",
    };
  })();

  const showHalo = isConnected || isConnecting;

  return (
    <div className="relative aspect-square w-[min(100%,clamp(8.75rem,24vh,11.5rem))] shrink-0 select-none">
      {/* Halo layer uses the exact same `d` path string and viewBox — zero ring mismatch */}
      {showHalo && (
        <motion.svg
          viewBox="0 0 100 100"
          overflow="visible"
          aria-hidden="true"
          className="pointer-events-none absolute inset-0 h-full w-full"
          style={{ transformOrigin: "50% 50%" }}
          animate={
            reduced
              ? { scale: 1.09, opacity: 0.24 }
              : {
                  scale: [1.06, 1.14],
                  opacity: [0.28, 0.12],
                }
          }
          transition={
            reduced
              ? tokens.effectsFast
              : {
                  duration: isConnecting ? 1.1 : 2.4,
                  repeat: Infinity,
                  repeatType: "reverse",
                  ease: "easeInOut",
                }
          }
        >
          <g
            className={
              !reduced
                ? isConnected
                  ? "m3-hero-spin-halo-counter"
                  : isConnecting
                    ? "m3-hero-spin-connecting"
                    : undefined
                : undefined
            }
          >
            {/* In M3 use a soft filled double-petal aura (no messy crossed wireframe stroke) */}
            <motion.path
              d={d}
              animate={{ d }}
              transition={tokens.spatialSlow}
              fill={palette.halo}
              stroke="none"
            />
          </g>
        </motion.svg>
      )}

      <motion.button
        type="button"
        onClick={() => {
          if (!reduced && !isBusy) setRippleKey((k) => k + 1);
          onClick();
        }}
        disabled={isBusy}
        title={status === "connecting" && cancelLabel ? cancelLabel : undefined}
        aria-label={status === "connecting" && cancelLabel ? `${label} — ${cancelLabel}` : label}
        onHoverStart={() => setHovered(true)}
        onHoverEnd={() => setHovered(false)}
        onFocus={(e) =>
          setFocusVisible(
            document.documentElement.dataset.focusModality === "keyboard" &&
              e.currentTarget.matches(":focus-visible"),
          )
        }
        onBlur={() => setFocusVisible(false)}
        whileHover={isBusy || isEmptyIdle ? undefined : { scale: 1.04, transition: tokens.spatialDefault }}
        whileTap={isBusy ? undefined : { scale: 0.94, transition: tokens.spatialFast }}
        animate={isError && !reduced ? { x: [0, -6, 6, -4, 4, 0] } : { x: 0 }}
        transition={isError ? { duration: 0.36 } : tokens.spatialSlow}
        className="relative h-full w-full cursor-pointer bg-transparent p-0 focus:outline-none focus-visible:outline-none disabled:cursor-wait"
      >
        <svg
          viewBox="0 0 100 100"
          overflow="visible"
          className="h-full w-full"
          aria-hidden="true"
        >
          <g
            className={
              !reduced
                ? isConnecting
                  ? "m3-hero-spin-connecting"
                  : isConnected
                    ? "m3-hero-spin-connected"
                    : undefined
                : undefined
            }
          >
            {/* Keyboard focus-visible ring follows the exact organic SVG path `d` (never a square box) */}
            {focusVisible && (
              <motion.path
                d={d}
                animate={{ d }}
                transition={tokens.spatialSlow}
                fill="none"
                stroke="var(--secondary)"
                strokeWidth="2.4"
                strokeLinejoin="round"
                transform="translate(50 50) scale(1.1) translate(-50 -50)"
              />
            )}

            {/* Primary filled expressive shape */}
            <motion.path
              d={d}
              animate={{ d, fill: palette.fill }}
              transition={{ d: tokens.spatialSlow, fill: tokens.effectsFast }}
              stroke="none"
            />

            {/* M3 Hover State Layer (8% on-color overlay matching exact `d`) */}
            {!isEmptyIdle && (
              <motion.path
                d={d}
                animate={{ d, fill: palette.ink, fillOpacity: hovered ? 0.08 : 0 }}
                transition={{ d: tokens.spatialSlow, fillOpacity: tokens.effectsFast }}
                stroke="none"
              />
            )}

            {/* Press ripple layer sharing the exact same `d` path string */}
            <AnimatePresence>
              {rippleKey > 0 && !reduced && (
                <motion.path
                  key={rippleKey}
                  d={d}
                  fill="none"
                  stroke={palette.halo}
                  strokeWidth="2.4"
                  strokeLinejoin="round"
                  style={{ transformOrigin: "50px 50px" }}
                  initial={{ scale: 0.96, opacity: 0.45 }}
                  animate={{ scale: 1.18, opacity: 0 }}
                  exit={{ opacity: 0 }}
                  transition={{ duration: 0.42, ease: [0.2, 0, 0, 1] }}
                />
              )}
            </AnimatePresence>
          </g>
        </svg>

        {/* Centered overlay fits safely inside r_min >= 29 inscribed circle */}
        <span
          className="pointer-events-none absolute inset-0 flex flex-col items-center justify-center gap-1 px-4"
          style={{ color: palette.ink }}
        >
          <motion.span
            animate={
              isConnecting && !reduced
                ? { scale: [0.92, 1.08], opacity: [0.75, 1] }
                : { scale: 1, opacity: 1 }
            }
            transition={
              isConnecting && !reduced
                ? { duration: 0.75, repeat: Infinity, repeatType: "reverse", ease: "easeInOut" }
                : tokens.effectsFast
            }
          >
            <Power className="h-8 w-8" strokeWidth={2.15} />
          </motion.span>
          <span
            className={`max-w-full truncate font-semibold tracking-tight ${
              labelIsLong ? "text-[0.75rem]" : "text-[0.875rem]"
            }`}
          >
            {label}
          </span>
        </span>
      </motion.button>
    </div>
  );
}
