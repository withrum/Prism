//! Single-source-of-truth Connect hero button.
//! Locked 1:1 square wrapper (`aspect-square`) with identical `d` path string shared
//! across the breathing halo, fill, state layer, focus ring, and press ripple.

import { useEffect, useId, useState, type CSSProperties } from "react";
import { AnimatePresence, motion, useReducedMotion } from "framer-motion";
import { Power } from "lucide-react";
import { useAppTheme, useMotionTokens } from "../../lib/motion";
import { usePrismStore } from "../../store/usePrismStore";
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
  const solidFallback = usePrismStore((s) => s.snapshot?.settings.solid_glass_fallback ?? false);
  const uid = useId();
  const [hovered, setHovered] = useState(false);
  const [focusVisible, setFocusVisible] = useState(false);
  const [windowInactive, setWindowInactive] = useState(false);
  const [phase, setPhase] = useState(0);
  const [rippleKey, setRippleKey] = useState(0);

  const isM3 = theme === "material3";
  const isConnected = status === "connected";
  const isConnecting = status === "connecting" || isBusy;
  const isError = status === "error";
  const isEmptyIdle = !hasServer && !isConnected && !isConnecting && !isError;

  useEffect(() => {
    if (isM3) {
      setWindowInactive(false);
      return;
    }
    const sync = () => {
      setWindowInactive(document.visibilityState === "hidden" || !document.hasFocus());
    };
    sync();
    document.addEventListener("visibilitychange", sync);
    window.addEventListener("blur", sync);
    window.addEventListener("focus", sync);
    return () => {
      document.removeEventListener("visibilitychange", sync);
      window.removeEventListener("blur", sync);
      window.removeEventListener("focus", sync);
    };
  }, [isM3]);

  useEffect(() => {
    if (!isM3 || !isConnecting || reduced) {
      setPhase(0);
      return;
    }
    const timer = setInterval(() => setPhase((p) => (p === 0 ? 1 : 0)), 850);
    return () => clearInterval(timer);
  }, [isM3, isConnecting, reduced]);

  const labelIsLong = label.length > 9;

  // ── Liquid Fluid: Double-Ringed Refractive Liquid Crystal Orb (zero M3 cookie shapes) ──
  if (!isM3) {
    const pauseMotion = Boolean(reduced) || windowInactive || solidFallback;
    const lensState = isConnected
      ? "connected"
      : isConnecting
        ? "connecting"
        : isError
          ? "error"
          : isEmptyIdle
            ? "empty"
            : "idle";

    const lens = (() => {
      if (isConnected) {
        return {
          glow: "var(--fluid-lens-connected-glow)",
          mid: "var(--fluid-lens-connected-mid)",
          edge: "var(--fluid-lens-connected-edge)",
          aura: "var(--fluid-lens-connected-aura)",
          accent: "var(--fluid-lens-connected-rim)",
          pulse: "var(--fluid-lens-connected-pulse)",
          rimAccent: "var(--fluid-lens-connected-rim)",
          rimSecondary: "var(--fluid-lens-connected-rim-2)",
          caustic: "var(--fluid-lens-connected-caustic)",
          iconColor: "var(--fluid-lens-connected-ink)",
          labelColor: "var(--fluid-lens-connected-ink)",
          inkGlow: "var(--fluid-lens-connected-ink-glow)",
        };
      }
      if (isConnecting) {
        return {
          glow: "var(--fluid-lens-connecting-glow)",
          mid: "var(--fluid-lens-connecting-mid)",
          edge: "var(--fluid-lens-connecting-edge)",
          aura: "var(--fluid-lens-connecting-aura)",
          accent: "var(--fluid-lens-connecting-rim)",
          pulse: "var(--fluid-lens-connecting-pulse)",
          rimAccent: "var(--fluid-lens-connecting-rim)",
          rimSecondary: "var(--fluid-lens-connecting-rim-2)",
          caustic: "var(--fluid-lens-connecting-caustic)",
          iconColor: "var(--fluid-lens-connecting-ink)",
          labelColor: "var(--fluid-lens-connecting-ink)",
          inkGlow: "var(--fluid-lens-connecting-ink-glow)",
        };
      }
      if (isError) {
        return {
          glow: "var(--fluid-lens-error-glow)",
          mid: "var(--fluid-lens-error-mid)",
          edge: "var(--fluid-lens-error-edge)",
          aura: "var(--fluid-lens-error-aura)",
          accent: "var(--fluid-lens-error-rim)",
          pulse: "var(--fluid-lens-error-pulse)",
          rimAccent: "var(--fluid-lens-error-rim)",
          rimSecondary: "var(--fluid-lens-error-rim-2)",
          caustic: "var(--fluid-lens-error-caustic)",
          iconColor: "var(--fluid-lens-error-ink)",
          labelColor: "var(--fluid-lens-error-ink)",
          inkGlow: "var(--fluid-lens-error-ink-glow)",
        };
      }
      if (isEmptyIdle) {
        return {
          glow: "transparent",
          mid: "var(--fluid-lens-core-mid)",
          edge: "var(--fluid-lens-core-edge)",
          aura: "transparent",
          accent: "var(--border-card)",
          pulse: "var(--border-card)",
          rimAccent: "var(--border-strong)",
          rimSecondary: "var(--border-card)",
          caustic: "rgba(255, 255, 255, 0.36)",
          iconColor: "var(--text-tertiary)",
          labelColor: "var(--text-tertiary)",
          inkGlow: "transparent",
        };
      }
      return {
        glow: "var(--fluid-lens-core-glow)",
        mid: "var(--fluid-lens-core-mid)",
        edge: "var(--fluid-lens-core-edge)",
        aura: "var(--fluid-lens-aura)",
        accent: "var(--accent-vivid, var(--accent))",
        pulse: "var(--accent-vivid, var(--accent))",
        rimAccent: "var(--fluid-lens-rim-accent)",
        rimSecondary: "var(--fluid-lens-rim-accent-2)",
        caustic: "var(--fluid-lens-caustic)",
        iconColor: "var(--fluid-lens-ink)",
        labelColor: "var(--fluid-lens-ink)",
        inkGlow: "var(--fluid-lens-ink-glow)",
      };
    })();

    const cssVars = {
      "--lens-glow": lens.glow,
      "--lens-mid": lens.mid,
      "--lens-edge": lens.edge,
      "--lens-aura": lens.aura,
      "--lens-accent": lens.accent,
      "--lens-rim-accent": lens.rimAccent,
      "--lens-rim-secondary": lens.rimSecondary,
      "--lens-caustic": lens.caustic,
      "--lens-ink-glow": lens.inkGlow,
    } as CSSProperties;

    const ids = {
      domeClip: `${uid}-dome-clip`,
      outerRim: `${uid}-outer-rim`,
      outerLip: `${uid}-outer-lip`,
      outerGlossTop: `${uid}-outer-gloss-top`,
      outerGlossBot: `${uid}-outer-gloss-bot`,
      innerRim: `${uid}-inner-rim`,
      innerFresnel: `${uid}-inner-fresnel`,
      specBloom: `${uid}-spec-bloom`,
      specCrescent: `${uid}-spec-crescent`,
      specCore: `${uid}-spec-core`,
      causticPool: `${uid}-caustic-pool`,
      causticArc: `${uid}-caustic-arc`,
      chromaArc: `${uid}-chroma-arc`,
    };

    return (
      <div
        className="relative aspect-square w-[min(calc(100%-1.5rem),clamp(9.25rem,24vh,12rem))] shrink-0 select-none"
        style={cssVars}
      >
        {/* Soft breathing ambient luminous aura cast onto the panel behind the crystal droplet */}
        {!isEmptyIdle && !solidFallback && (
          <motion.span
            aria-hidden="true"
            className="fluid-lens-aura pointer-events-none absolute -inset-5 rounded-full"
            animate={
              pauseMotion
                ? { scale: 1, opacity: isConnected || isConnecting ? 0.92 : hovered ? 0.92 : 0.7 }
                : isConnected
                  ? { scale: [0.96, 1.09], opacity: [0.72, 0.98] }
                  : isConnecting
                    ? { scale: [0.96, 1.08], opacity: [0.6, 0.94] }
                    : hovered
                      ? { scale: 1.09, opacity: 0.96 }
                      : { scale: [0.98, 1.04], opacity: [0.6, 0.82] }
            }
            transition={
              pauseMotion || hovered
                ? tokens.effectsDefault
                : {
                    duration: isConnecting ? 1.3 : isConnected ? 2.8 : 4.2,
                    repeat: Infinity,
                    repeatType: "reverse",
                    ease: "easeInOut",
                  }
            }
          />
        )}

        {/* Concentric expanding soft breathing pulse for connected / connecting states */}
        {(isConnected || isConnecting) && !pauseMotion && (
          <motion.span
            aria-hidden="true"
            className="pointer-events-none absolute inset-0 rounded-full"
            style={{
              boxShadow: `0 0 0 1.5px ${lens.pulse}, 0 0 20px color-mix(in srgb, ${lens.pulse} 55%, transparent)`,
            }}
            animate={{ scale: [1, 1.13], opacity: [0.54, 0] }}
            transition={{
              duration: isConnecting ? 1.45 : 2.8,
              repeat: Infinity,
              ease: [0.22, 1, 0.36, 1],
            }}
          />
        )}

        <motion.button
          type="button"
          data-lens-state={lensState}
          data-hovered={hovered ? "true" : "false"}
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
          whileHover={isBusy || isEmptyIdle ? undefined : { scale: 1.038, transition: tokens.spatialDefault }}
          whileTap={isBusy ? undefined : { scale: 0.948, transition: tokens.spatialFast }}
          animate={isError && !reduced ? { x: [0, -6, 6, -4, 4, 0] } : { x: 0 }}
          transition={isError ? { duration: 0.36 } : tokens.spatialSlow}
          className={`fluid-lens-btn relative flex h-full w-full cursor-pointer items-center justify-center rounded-full border-0 bg-transparent p-0 focus:outline-none focus-visible:outline-none disabled:cursor-wait ${
            focusVisible ? "fluid-lens-focus" : ""
          }`}
        >
          {/* 1. Outer 3D curved translucent crystal glass ring + recessed meniscus channel */}
          <span aria-hidden="true" className="fluid-lens-outer-shell pointer-events-none absolute inset-0 rounded-full" />

          {/* 2. Inner raised convex liquid-crystal dome (77% diameter, leaving a clear recessed channel matching the reference) */}
          <span aria-hidden="true" className="fluid-lens-body pointer-events-none absolute inset-[11.5%] rounded-full">
            {/* Subtle living internal caustic light shimmer */}
            {!isEmptyIdle && !solidFallback && (
              <motion.span
                className="fluid-lens-sheen pointer-events-none absolute inset-0 rounded-full"
                animate={
                  pauseMotion
                    ? { opacity: hovered ? 0.95 : 0.72 }
                    : isConnecting
                      ? { opacity: [0.55, 1], scale: [0.96, 1.05] }
                      : isConnected
                        ? { opacity: [0.68, 0.96], scale: [0.98, 1.04] }
                        : { opacity: hovered ? 0.98 : 0.74, scale: hovered ? 1.04 : 1 }
                }
                transition={
                  pauseMotion || (!isConnecting && !isConnected)
                    ? tokens.effectsDefault
                    : {
                        duration: isConnecting ? 1.2 : 3.4,
                        repeat: Infinity,
                        repeatType: "reverse",
                        ease: "easeInOut",
                      }
                }
              />
            )}
          </span>

          {/* 3. Gliding iridescent Fresnel rim shimmer along the inner dome edge (orbital spinner when connecting) */}
          {!solidFallback && (
            <span aria-hidden="true" className="fluid-lens-edge pointer-events-none absolute inset-[11.5%] rounded-full">
              <span className="fluid-lens-edge-spin" />
            </span>
          )}

          {/* 4. Precision optical glass speculars, outer ring reflections, top-left droplet sheen & bottom-right caustic */}
          <svg
            viewBox="0 0 200 200"
            aria-hidden="true"
            className="fluid-lens-optics pointer-events-none absolute inset-0 h-full w-full"
          >
            <defs>
              <clipPath id={ids.domeClip}>
                <circle cx="100" cy="100" r="76.5" />
              </clipPath>

              {/* Soft optical blur strictly within generous SVG bounds for organic ray-traced glass reflections */}
              {!solidFallback && (
                <>
                  <filter id={`${uid}-soft`} x="-35%" y="-35%" width="170%" height="170%">
                    <feGaussianBlur stdDeviation="3.6" />
                  </filter>
                  <filter id={`${uid}-crisp`} x="-30%" y="-30%" width="160%" height="160%">
                    <feGaussianBlur stdDeviation="1.6" />
                  </filter>
                  <filter id={`${uid}-micro`} x="-25%" y="-25%" width="150%" height="150%">
                    <feGaussianBlur stdDeviation="0.85" />
                  </filter>
                </>
              )}

              {/* Outer crystal ring outer edge */}
              <linearGradient id={ids.outerRim} x1="14%" y1="10%" x2="86%" y2="90%">
                <stop offset="0%" stopColor="#ffffff" stopOpacity="0.86" />
                <stop offset="28%" style={{ stopColor: "var(--lens-caustic)" }} stopOpacity="0.54" />
                <stop offset="52%" stopColor="#ffffff" stopOpacity="0.22" />
                <stop offset="78%" style={{ stopColor: "var(--lens-rim-accent)" }} stopOpacity="0.62" />
                <stop offset="100%" stopColor="#ffffff" stopOpacity="0.84" />
              </linearGradient>

              {/* Outer crystal ring inner lip facing the recessed channel */}
              <linearGradient id={ids.outerLip} x1="16%" y1="14%" x2="84%" y2="86%">
                <stop offset="0%" stopColor="#ffffff" stopOpacity="0.68" />
                <stop offset="38%" stopColor="#ffffff" stopOpacity="0.12" />
                <stop offset="68%" style={{ stopColor: "var(--lens-rim-accent)" }} stopOpacity="0.28" />
                <stop offset="100%" stopColor="#ffffff" stopOpacity="0.68" />
              </linearGradient>

              {/* Outer ring broad top-left glass reflection */}
              <linearGradient id={ids.outerGlossTop} x1="8%" y1="54%" x2="64%" y2="4%">
                <stop offset="0%" stopColor="#ffffff" stopOpacity="0" />
                <stop offset="26%" stopColor="#ffffff" stopOpacity="0.62" />
                <stop offset="54%" stopColor="#ffffff" stopOpacity="0.92" />
                <stop offset="82%" style={{ stopColor: "var(--lens-caustic)" }} stopOpacity="0.46" />
                <stop offset="100%" stopColor="#ffffff" stopOpacity="0" />
              </linearGradient>

              {/* Outer ring bottom-right bounce glint */}
              <linearGradient id={ids.outerGlossBot} x1="94%" y1="48%" x2="42%" y2="96%">
                <stop offset="0%" stopColor="#ffffff" stopOpacity="0" />
                <stop offset="30%" style={{ stopColor: "var(--lens-caustic)" }} stopOpacity="0.68" />
                <stop offset="56%" stopColor="#ffffff" stopOpacity="0.84" />
                <stop offset="84%" style={{ stopColor: "var(--lens-rim-accent)" }} stopOpacity="0.34" />
                <stop offset="100%" stopColor="#ffffff" stopOpacity="0" />
              </linearGradient>

              {/* Inner dome luminous aqua Fresnel rim */}
              <linearGradient id={ids.innerRim} x1="18%" y1="12%" x2="84%" y2="88%">
                <stop offset="0%" stopColor="#ffffff" stopOpacity="0.9" />
                <stop offset="22%" style={{ stopColor: "var(--lens-caustic)" }} stopOpacity="0.96" />
                <stop offset="50%" style={{ stopColor: "var(--lens-rim-accent)" }} stopOpacity="0.9" />
                <stop offset="78%" style={{ stopColor: "var(--lens-caustic)" }} stopOpacity="0.98" />
                <stop offset="100%" stopColor="#ffffff" stopOpacity="0.92" />
              </linearGradient>

              {/* Inner dome thick luminous Fresnel inner halo */}
              <radialGradient id={ids.innerFresnel} cx="50%" cy="50%" r="50%">
                <stop offset="72%" style={{ stopColor: "var(--lens-rim-accent)" }} stopOpacity="0" />
                <stop offset="86%" style={{ stopColor: "var(--lens-rim-accent)" }} stopOpacity="0.22" />
                <stop offset="95%" style={{ stopColor: "var(--lens-caustic)" }} stopOpacity="0.44" />
                <stop offset="100%" stopColor="#ffffff" stopOpacity="0.52" />
              </radialGradient>

              {/* Soft broad top-left dome reflection wash (kept strictly in upper-left quadrant, off center) */}
              <radialGradient id={ids.specBloom} cx="42%" cy="42%" r="54%">
                <stop offset="0%" stopColor="#ffffff" stopOpacity="0.38" />
                <stop offset="46%" stopColor="#ffffff" stopOpacity="0.14" />
                <stop offset="80%" stopColor="#ffffff" stopOpacity="0.02" />
                <stop offset="100%" stopColor="#ffffff" stopOpacity="0" />
              </radialGradient>

              {/* Plump curved glossy top-left water-droplet specular bubble (10:30, above-left of Power icon) */}
              <radialGradient id={ids.specCrescent} cx="44%" cy="38%" r="58%">
                <stop offset="0%" stopColor="#ffffff" stopOpacity="0.78" />
                <stop offset="44%" stopColor="#ffffff" stopOpacity="0.54" />
                <stop offset="76%" stopColor="#ffffff" stopOpacity="0.16" />
                <stop offset="100%" stopColor="#ffffff" stopOpacity="0" />
              </radialGradient>

              {/* Bottom-right refractive lens caustic pool inside glass dome */}
              <radialGradient id={ids.causticPool} cx="62%" cy="62%" r="50%">
                <stop offset="0%" stopColor="#ffffff" stopOpacity="0.48" />
                <stop offset="34%" style={{ stopColor: "var(--lens-caustic)" }} stopOpacity="0.42" />
                <stop offset="70%" style={{ stopColor: "var(--lens-rim-accent)" }} stopOpacity="0.14" />
                <stop offset="100%" style={{ stopColor: "var(--lens-rim-accent)" }} stopOpacity="0" />
              </radialGradient>

              {/* Crisp bottom-right caustic exit crescent */}
              <linearGradient id={ids.causticArc} x1="92%" y1="22%" x2="22%" y2="92%">
                <stop offset="0%" style={{ stopColor: "var(--lens-caustic)" }} stopOpacity="0" />
                <stop offset="28%" style={{ stopColor: "var(--lens-caustic)" }} stopOpacity="0.66" />
                <stop offset="52%" stopColor="#ffffff" stopOpacity="0.78" />
                <stop offset="76%" style={{ stopColor: "var(--lens-caustic)" }} stopOpacity="0.62" />
                <stop offset="100%" style={{ stopColor: "var(--lens-rim-accent)" }} stopOpacity="0" />
              </linearGradient>

              {/* Softly tapered white core of the bottom-right caustic arc (zero abrupt stroke caps) */}
              <linearGradient id={ids.specCore} x1="90%" y1="26%" x2="26%" y2="90%">
                <stop offset="0%" stopColor="#ffffff" stopOpacity="0" />
                <stop offset="30%" stopColor="#ffffff" stopOpacity="0.5" />
                <stop offset="52%" stopColor="#ffffff" stopOpacity="0.72" />
                <stop offset="74%" stopColor="#ffffff" stopOpacity="0.46" />
                <stop offset="100%" stopColor="#ffffff" stopOpacity="0" />
              </linearGradient>

              {/* Delicate bottom-left optical chromatic dispersion edge (strictly state-harmonized, zero hardcoded hues) */}
              <linearGradient id={ids.chromaArc} x1="16%" y1="62%" x2="62%" y2="96%">
                <stop offset="0%" style={{ stopColor: "var(--lens-rim-secondary)" }} stopOpacity="0" />
                <stop offset="46%" style={{ stopColor: "var(--lens-rim-secondary)" }} stopOpacity="0.44" />
                <stop offset="74%" style={{ stopColor: "var(--lens-caustic)" }} stopOpacity="0.34" />
                <stop offset="100%" style={{ stopColor: "var(--lens-rim-accent)" }} stopOpacity="0" />
              </linearGradient>
            </defs>

            {/* Outer glass ring crisp outer edge + inner lip bordering the recessed groove */}
            <circle cx="100" cy="100" r="98.4" fill="none" stroke={`url(#${ids.outerRim})`} strokeWidth="1.6" />
            <circle cx="100" cy="100" r="88.5" fill="none" stroke={`url(#${ids.outerLip})`} strokeWidth="1.35" />

            {/* Outer glass ring curved glossy meniscus highlights (top-left & bottom-right) */}
            {!solidFallback && (
              <g filter={`url(#${uid}-crisp)`}>
                <path
                  d="M 6.5 91 A 94 94 0 0 1 116 7.4"
                  fill="none"
                  stroke={`url(#${ids.outerGlossTop})`}
                  strokeWidth="5.6"
                  strokeLinecap="round"
                />
                <path
                  d="M 192.6 116 A 94 94 0 0 1 92 193.6"
                  fill="none"
                  stroke={`url(#${ids.outerGlossBot})`}
                  strokeWidth="4.6"
                  strokeLinecap="round"
                />
              </g>
            )}

            {/* Clipped inner raised crystal dome optics */}
            <g clipPath={`url(#${ids.domeClip})`}>
              {/* Soft Fresnel interior rim glow */}
              <circle cx="100" cy="100" r="76.5" fill={`url(#${ids.innerFresnel})`} />

              {/* Soft upper-left shoulder glow (kept cleanly off the central icon) */}
              <ellipse
                cx="60"
                cy="55"
                rx="34"
                ry="22"
                transform="rotate(-40 60 55)"
                fill={`url(#${ids.specBloom})`}
                filter={solidFallback ? undefined : `url(#${uid}-soft)`}
              />

              {/* Signature glossy curved water-drop specular bean tucked cleanly at 10:30 */}
              {!solidFallback && (
                <g filter={`url(#${uid}-crisp)`}>
                  <path
                    d="M 33.5 76 C 34.5 50, 54.5 31.5, 81.5 29.5 C 88.5 29, 90 36.5, 83.5 40.5 C 68.5 49, 55.5 61.5, 45.5 77.5 C 40.5 84.5, 33.2 82.5, 33.5 76 Z"
                    fill={`url(#${ids.specCrescent})`}
                  />
                  {/* Tiny crisp lower-left meniscus droplet glint at ~8:45 */}
                  <ellipse
                    cx="33.5"
                    cy="88"
                    rx="3.4"
                    ry="7.2"
                    transform="rotate(-10 33.5 88)"
                    fill="#ffffff"
                    opacity="0.52"
                  />
                </g>
              )}

              {/* Opposite bottom-right refracted lens caustic pool (4:30) */}
              <ellipse
                cx="143"
                cy="143"
                rx="36"
                ry="24"
                transform="rotate(-45 143 143)"
                fill={`url(#${ids.causticPool})`}
                filter={solidFallback ? undefined : `url(#${uid}-soft)`}
              />
              {/* Crisp curved bottom-right caustic exit crescent */}
              {!solidFallback && (
                <>
                  <g filter={`url(#${uid}-crisp)`}>
                    <path
                      d="M 173.4 114 A 74.5 74.5 0 0 1 114 173.4"
                      fill="none"
                      stroke={`url(#${ids.causticArc})`}
                      strokeWidth="4.4"
                      strokeLinecap="round"
                    />
                  </g>
                  <g filter={`url(#${uid}-micro)`}>
                    <path
                      d="M 171.8 119 A 73.6 73.6 0 0 1 119 171.8"
                      fill="none"
                      stroke={`url(#${ids.specCore})`}
                      strokeWidth="2"
                      strokeLinecap="round"
                    />
                  </g>
                </>
              )}

              {/* Subtle bottom-left chromatic glass dispersion shimmer */}
              <path
                d="M 31 124 A 73.5 73.5 0 0 0 92 173"
                fill="none"
                stroke={`url(#${ids.chromaArc})`}
                strokeWidth="3.6"
                strokeLinecap="round"
              />
            </g>

            {/* Inner dome crisp glowing Fresnel edge ring */}
            <circle cx="100" cy="100" r="76.5" fill="none" stroke={`url(#${ids.innerRim})`} strokeWidth="2.3" />
          </svg>

          {/* 5. Tactile pure-CSS circular light ripple on press */}
          <AnimatePresence>
            {rippleKey > 0 && !reduced && !solidFallback && (
              <motion.span
                key={rippleKey}
                aria-hidden="true"
                className="pointer-events-none absolute inset-0 rounded-full"
                style={{
                  boxShadow: `0 0 0 2px color-mix(in srgb, ${lens.pulse} 72%, rgba(255,255,255,0.45)), 0 0 20px color-mix(in srgb, ${lens.pulse} 44%, transparent)`,
                }}
                initial={{ scale: 0.94, opacity: 0.62 }}
                animate={{ scale: 1.15, opacity: 0 }}
                exit={{ opacity: 0 }}
                transition={{ duration: 0.44, ease: [0.22, 1, 0.36, 1] }}
              />
            )}
          </AnimatePresence>

          {/* 6. Strictly centered luminous Power icon + Connect label */}
          <span className="fluid-lens-content pointer-events-none absolute inset-[14%] z-10 flex flex-col items-center justify-center gap-1.5 px-2 text-center leading-none">
            <motion.span
              className="fluid-lens-icon flex items-center justify-center"
              style={{ color: lens.iconColor }}
              animate={
                isConnecting && !pauseMotion
                  ? { scale: [0.92, 1.08], opacity: [0.75, 1] }
                  : { scale: 1, opacity: 1 }
              }
              transition={
                isConnecting && !pauseMotion
                  ? { duration: 0.75, repeat: Infinity, repeatType: "reverse", ease: "easeInOut" }
                  : tokens.effectsFast
              }
            >
              <Power className="block h-8 w-8" strokeWidth={2.05} />
            </motion.span>
            <span
              style={{ color: lens.labelColor }}
              className={`fluid-lens-label block max-w-full truncate font-medium leading-none tracking-[0.01em] ${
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
