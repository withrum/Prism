//! Theme-aware Spatial vs Effects motion tokens per `docs/DESIGN.md`.

import type { Transition } from "framer-motion";
import { usePrismStore } from "../store/usePrismStore";

export type AppTheme = "material3" | "liquid-fluid";

export interface ThemeMotionTokens {
  spatialFast: Transition;
  spatialDefault: Transition;
  spatialSlow: Transition;
  effectsFast: Transition;
  effectsDefault: Transition;
}

export const MOTION_TOKENS: Record<AppTheme, ThemeMotionTokens> = {
  material3: {
    spatialFast: { type: "spring", stiffness: 900, damping: 36, mass: 1 },
    spatialDefault: { type: "spring", stiffness: 460, damping: 28, mass: 1 },
    spatialSlow: { type: "spring", stiffness: 280, damping: 24, mass: 1 },
    effectsFast: { duration: 0.16, ease: [0.2, 0, 0, 1] as const },
    effectsDefault: { duration: 0.24, ease: [0.2, 0, 0, 1] as const },
  },
  "liquid-fluid": {
    spatialFast: { type: "spring", stiffness: 520, damping: 38, mass: 1 },
    spatialDefault: { type: "spring", stiffness: 300, damping: 30, mass: 1 },
    spatialSlow: { type: "spring", stiffness: 190, damping: 26, mass: 1 },
    effectsFast: { duration: 0.2, ease: [0.22, 1, 0.36, 1] as const },
    effectsDefault: { duration: 0.28, ease: [0.22, 1, 0.36, 1] as const },
  },
};

export function resolveAppTheme(raw: string | undefined): AppTheme {
  return raw === "liquid-fluid" ? "liquid-fluid" : "material3";
}

export function useAppTheme(): AppTheme {
  const raw = usePrismStore((s) => s.snapshot?.settings.interface.theme);
  return resolveAppTheme(raw);
}

export function useMotionTokens(): ThemeMotionTokens {
  const theme = useAppTheme();
  return MOTION_TOKENS[theme];
}
