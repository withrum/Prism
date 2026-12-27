//! Single-source-of-truth Connect hero button.
//! Locked 1:1 square wrapper (`aspect-square w-[11.5rem]`) with identical `d` path string shared
//! across the breathing halo, fill, stroke, and inner sheen — zero circular CSS ring mismatch.

import { useEffect, useState } from "react";
import { AnimatePresence, motion, useReducedMotion } from "framer-motion";
import { Power } from "lucide-react";
import { useAppTheme, useMotionTokens } from "../../lib/motion";
import type { ConnectionStatus } from "../../types/prism";
import { getShapePath, type ShapeName } from "./ExpressiveShape";

export function ConnectHeroButton({
  status,
  isBusy,
  label,
  cancelLabel,
  onClick,
}: {
  status: ConnectionStatus;
  isBusy: boolean;
  label: string;
  cancelLabel?: string;
  onClick: () => void;
}) {
  const theme = useAppTheme();
  const tokens = useMotionTokens();
  const reduced = useReducedMotion();
  const [hovered, setHovered] = useState(false);
  const [phase, setPhase] = useState(0);
  const [rippleKey, setRippleKey] = useState(0);

  const isConnected = status === "connected";
  const isConnecting = status === "connecting" || isBusy;
  const isError = status === "error";

  useEffect(() => {
    if (!isConnecting || reduced) {
      setPhase(0);
      return;
    }
    const timer = setInterval(() => setPhase((p) => (p === 0 ? 1 : 0)), 850);
    return () => clearInterval(timer);
  }, [isConnecting, reduced]);

  let shapeName: ShapeName;
  if (isError) {
    shapeName = "cookie6";
  } else if (isConnecting) {
    shapeName =
      theme === "material3"
        ? phase === 0
          ? "cookie9"
          : "cookie12"
        : phase === 0
          ? "circle"
          : "cookie12";
  } else if (isConnected) {
    shapeName = theme === "material3" ? (hovered ? "clover4" : "squircle") : "circle";
  } else {
    shapeName = theme === "material3" ? (hovered ? "cookie12" : "cookie9") : hovered ? "squircle" : "circle";
  }

  const d = getShapePath(shapeName);

  const palette = (() => {
    if (theme === "material3") {
      if (isConnected) {
        return {
          fill: "var(--success-container)",
          ink: "var(--on-success-container)",
          stroke: "var(--success)",
          halo: "var(--success)",
        };
      }
      if (isConnecting) {
        return {
          fill: "var(--warning-container)",
          ink: "var(--on-warning-container)",
          stroke: "var(--warning)",
          halo: "var(--warning)",
        };
      }
      if (isError) {
        return {
          fill: "var(--error-container)",
          ink: "var(--on-error-container)",
          stroke: "var(--error)",
          halo: "var(--error)",
        };
      }
      return {
        fill: "var(--primary-container)",
        ink: "var(--on-primary-container)",
        stroke: "var(--primary)",
        halo: "var(--primary)",
      };
    }

    // liquid-fluid
    if (isConnected) {
      return {
        fill: "var(--sem-green-soft)",
        ink: "var(--text-primary)",
        stroke: "var(--sem-green)",
        halo: "var(--sem-green)",
      };
    }
    if (isConnecting) {
      return {
        fill: "var(--sem-orange-soft)",
        ink: "var(--text-primary)",
        stroke: "var(--sem-orange)",
        halo: "var(--sem-orange)",
      };
    }
    if (isError) {
      return {
        fill: "var(--sem-red-soft)",
        ink: "var(--text-primary)",
        stroke: "var(--sem-red)",
        halo: "var(--sem-red)",
      };
    }
    return {
      fill: "var(--accent-soft)",
      ink: "var(--text-primary)",
      stroke: "var(--accent)",
      halo: "var(--accent)",
    };
  })();

  const showHalo = isConnected || isConnecting || theme === "liquid-fluid";

  return (
    <div className="relative aspect-square w-[min(100%,clamp(8.5rem,24vh,11.5rem))] shrink-0 select-none">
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
              ? { scale: 1.07, opacity: isConnected || isConnecting ? 0.34 : 0.16 }
              : {
                  scale: isConnected || isConnecting ? [1.04, 1.13] : [1.02, 1.08],
                  opacity: isConnected || isConnecting ? [0.42, 0.12] : [0.22, 0.08],
                }
          }
          transition={
            reduced
              ? tokens.effectsFast
              : {
                  duration: isConnecting ? 1.1 : isConnected ? 2.2 : 3.2,
                  repeat: Infinity,
                  repeatType: "reverse",
                  ease: "easeInOut",
                }
          }
        >
          <motion.path
            d={d}
            animate={{ d }}
            transition={tokens.spatialSlow}
            fill="none"
            stroke={palette.halo}
            strokeWidth={isConnected || isConnecting ? "2.6" : "1.8"}
            strokeLinejoin="round"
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
        whileHover={isBusy ? undefined : { scale: 1.04, transition: tokens.spatialDefault }}
        whileTap={isBusy ? undefined : { scale: 0.94, transition: tokens.spatialFast }}
        animate={isError && !reduced ? { x: [0, -6, 6, -4, 4, 0] } : { x: 0 }}
        transition={isError ? { duration: 0.36 } : tokens.spatialSlow}
        className="relative h-full w-full cursor-pointer bg-transparent p-0 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-accent focus-visible:ring-offset-4 focus-visible:ring-offset-transparent disabled:cursor-wait"
      >
        <svg
          viewBox="0 0 100 100"
          overflow="visible"
          className="h-full w-full"
          aria-hidden="true"
        >
          <motion.g
            style={{ transformOrigin: "50px 50px" }}
            animate={isConnecting && !reduced ? { rotate: 360 } : { rotate: 0 }}
            transition={
              isConnecting && !reduced
                ? { duration: 7, repeat: Infinity, ease: "linear" }
                : tokens.spatialDefault
            }
          >
            {/* Primary fill layer */}
            <motion.path
              d={d}
              animate={{ d, fill: palette.fill }}
              transition={{ d: tokens.spatialSlow, fill: tokens.effectsFast }}
              stroke="none"
            />
            {/* Inner subtle rim sheen (identical `d`, adapts cleanly to Dark & Light) */}
            <motion.path
              d={d}
              animate={{ d, stroke: palette.ink }}
              transition={{ d: tokens.spatialSlow, stroke: tokens.effectsFast }}
              fill="none"
              strokeOpacity={0.14}
              strokeWidth="0.9"
              strokeLinejoin="round"
              transform="translate(50 50) scale(0.955) translate(-50 -50)"
            />
            {/* Crisp outer stroke layer (identical `d`) */}
            <motion.path
              d={d}
              animate={{ d, stroke: palette.stroke }}
              transition={{ d: tokens.spatialSlow, stroke: tokens.effectsFast }}
              fill="none"
              strokeWidth="2.1"
              strokeLinejoin="round"
            />
            {/* Press ripple layer sharing the exact same `d` path string */}
            <AnimatePresence>
              {rippleKey > 0 && !reduced && (
                <motion.path
                  key={rippleKey}
                  d={d}
                  fill="none"
                  stroke={palette.stroke}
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
          </motion.g>
        </svg>

        {/* Centered overlay fits safely inside r_min >= 29 inscribed circle */}
        <span
          className="pointer-events-none absolute inset-0 flex flex-col items-center justify-center gap-1.5 px-5"
          style={{ color: palette.ink }}
        >
          <motion.span
            animate={
              isConnecting && !reduced
                ? { scale: [0.92, 1.08], opacity: [0.7, 1] }
                : { scale: 1, opacity: 1 }
            }
            transition={
              isConnecting && !reduced
                ? { duration: 0.75, repeat: Infinity, repeatType: "reverse", ease: "easeInOut" }
                : tokens.effectsFast
            }
          >
            <Power className="h-9 w-9" strokeWidth={2.0} />
          </motion.span>
          <span className="whitespace-nowrap text-[0.8125rem] font-semibold tracking-tight">
            {label}
          </span>
        </span>
      </motion.button>
    </div>
  );
}
