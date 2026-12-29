import { useEffect, useRef } from "react";
import { motion, MotionConfig } from "framer-motion";
import { AboutView } from "./components/AboutView";
import { AddConfigModal } from "./components/AddConfigModal";
import { ConfigPreviewModal } from "./components/ConfigPreviewModal";
import { EditSubscriptionModal } from "./components/EditSubscriptionModal";
import { FluidBackdrop } from "./components/FluidBackdrop";
import { KillSwitchBanner } from "./components/KillSwitchBanner";
import { LogsPanel } from "./components/LogsPanel";
import { RoutingView } from "./components/RoutingView";
import { ServersView } from "./components/ServersView";
import { SettingsView } from "./components/SettingsView";
import { Sidebar } from "./components/Sidebar";
import { StatisticsView } from "./components/StatisticsView";
import { TitleBar } from "./components/TitleBar";
import { ToastOverlay } from "./components/ToastOverlay";
import { ExpressiveLoader } from "./components/ui/ExpressiveShape";
import { TabErrorBoundary } from "./components/ui/TabErrorBoundary";
import { useI18n } from "./i18n";
import { usePrismStore } from "./store/usePrismStore";
import { applyLiquidFluidPalette, DEFAULT_FLUID_ACCENT } from "./theme/liquidFluid";
import { applyMaterial3Palette, DEFAULT_M3_ACCENT } from "./theme/material3";
import { MOTION_TOKENS, resolveAppTheme } from "./lib/motion";

const MIN_SCALE = 85;
const MAX_SCALE = 150;
const STEP_SCALE = 5;

function readStoredAccent(key: string, fallback: string): string {
  try {
    const val = localStorage.getItem(key);
    return val && val.trim() ? val.trim() : fallback;
  } catch {
    return fallback;
  }
}

export default function App() {
  const init = usePrismStore((s) => s.init);
  const initialized = usePrismStore((s) => s.initialized);
  const activeTab = usePrismStore((s) => s.activeTab);
  const snapshot = usePrismStore((s) => s.snapshot);
  const updateSettings = usePrismStore((s) => s.updateSettings);
  const setSidebarCollapsed = usePrismStore((s) => s.setSidebarCollapsed);
  const { t, lang } = useI18n();
  const autoCollapsedRef = useRef(false);

  const solidFallback = snapshot?.settings.solid_glass_fallback ?? false;
  const iface = snapshot?.settings.interface;
  const uiScale = Math.min(MAX_SCALE, Math.max(MIN_SCALE, iface?.ui_scale ?? 100));
  const theme = resolveAppTheme(iface?.theme);
  const tokens = MOTION_TOKENS[theme];
  const themeMode = iface?.theme_mode === "light" ? "light" : "dark";
  const m3Accent = iface?.accent_color || readStoredAccent("prism.theme.m3Accent", DEFAULT_M3_ACCENT);
  const fluidAccent =
    iface?.fluid_accent_color || readStoredAccent("prism.theme.fluidAccent", DEFAULT_FLUID_ACCENT);

  // Strictly guarded mount for React StrictMode so Tauri event listeners never duplicate.
  useEffect(() => {
    let cancelled = false;
    let cleanup: (() => void) | undefined;
    init().then((fn) => {
      if (cancelled) fn();
      else cleanup = fn;
    });
    return () => {
      cancelled = true;
      cleanup?.();
    };
  }, [init]);

  // Apply root theme, mode, solid-fallback flag (for portals/toasts), isolated M3 & Liquid Fluid palettes, language & real rem UI scale.
  useEffect(() => {
    const html = document.documentElement;
    html.dataset.theme = theme;
    html.dataset.mode = themeMode;
    html.dataset.solidFallback = solidFallback ? "true" : "false";
    html.lang = lang;
    applyMaterial3Palette(m3Accent, themeMode);
    applyLiquidFluidPalette(fluidAccent, themeMode);
    try {
      localStorage.setItem("prism.theme.m3Accent", m3Accent);
      localStorage.setItem("prism.theme.fluidAccent", fluidAccent);
    } catch {
      // ignore storage errors
    }
  }, [theme, themeMode, solidFallback, m3Accent, fluidAccent, lang]);

  useEffect(() => {
    document.documentElement.style.fontSize = `${(16 * uiScale) / 100}px`;
    if (uiScale >= 125 && !autoCollapsedRef.current) {
      autoCollapsedRef.current = true;
      setSidebarCollapsed(true);
    } else if (uiScale < 125 && autoCollapsedRef.current) {
      autoCollapsedRef.current = false;
    }
  }, [uiScale, setSidebarCollapsed]);

  // Pause ambient Liquid Fluid aurora drift when the window is hidden or unfocused to minimize idle GPU usage.
  useEffect(() => {
    const syncInactive = () => {
      document.documentElement.dataset.windowInactive =
        document.hidden || !document.hasFocus() ? "true" : "false";
    };
    syncInactive();
    document.addEventListener("visibilitychange", syncInactive);
    window.addEventListener("blur", syncInactive);
    window.addEventListener("focus", syncInactive);
    return () => {
      document.removeEventListener("visibilitychange", syncInactive);
      window.removeEventListener("blur", syncInactive);
      window.removeEventListener("focus", syncInactive);
    };
  }, []);

  // Genuine keyboard navigation modality tracking so OS keys (Super/Meta, Alt+Tab)
  // and window focus restoration never paint stray focus rings on mouse-clicked buttons.
  useEffect(() => {
    const NAV_KEYS = new Set([
      "Tab",
      "ArrowUp",
      "ArrowDown",
      "ArrowLeft",
      "ArrowRight",
      "Home",
      "End",
    ]);
    const setKeyboard = () => {
      document.documentElement.dataset.focusModality = "keyboard";
    };
    const clearKeyboard = () => {
      delete document.documentElement.dataset.focusModality;
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.metaKey || e.ctrlKey || e.altKey) return;
      if (NAV_KEYS.has(e.key)) setKeyboard();
    };
    window.addEventListener("keydown", onKeyDown, true);
    window.addEventListener("pointerdown", clearKeyboard, true);
    window.addEventListener("blur", clearKeyboard);
    return () => {
      window.removeEventListener("keydown", onKeyDown, true);
      window.removeEventListener("pointerdown", clearKeyboard, true);
      window.removeEventListener("blur", clearKeyboard);
    };
  }, []);

  // Global scale shortcuts: Ctrl + = / +, Ctrl + -, Ctrl + 0, Ctrl + Wheel
  useEffect(() => {
    if (!iface) return;
    const applyScale = (next: number) => {
      const clamped = Math.min(MAX_SCALE, Math.max(MIN_SCALE, Math.round(next / STEP_SCALE) * STEP_SCALE));
      if (clamped === uiScale) return;
      void updateSettings({ interface: { ui_scale: clamped } });
    };
    const onKey = (e: KeyboardEvent) => {
      if (!e.ctrlKey && !e.metaKey) return;
      if (e.key === "=" || e.key === "+") {
        e.preventDefault();
        applyScale(uiScale + STEP_SCALE);
      } else if (e.key === "-") {
        e.preventDefault();
        applyScale(uiScale - STEP_SCALE);
      } else if (e.key === "0") {
        e.preventDefault();
        applyScale(100);
      }
    };
    const onWheel = (e: WheelEvent) => {
      if (!e.ctrlKey && !e.metaKey) return;
      e.preventDefault();
      applyScale(uiScale + (e.deltaY < 0 ? STEP_SCALE : -STEP_SCALE));
    };
    window.addEventListener("keydown", onKey);
    window.addEventListener("wheel", onWheel, { passive: false });
    return () => {
      window.removeEventListener("keydown", onKey);
      window.removeEventListener("wheel", onWheel);
    };
  }, [iface, uiScale, updateSettings]);

  return (
    <MotionConfig reducedMotion="user">
      <div className="h-screen w-screen bg-transparent p-0">
        <div
          className={`prism-sheet flex h-full w-full flex-col overflow-hidden ${
            solidFallback ? "solid-fallback" : ""
          }`}
        >
          {theme === "liquid-fluid" && !solidFallback && <FluidBackdrop />}

          <div className="relative z-10 flex min-h-0 flex-1 flex-col overflow-hidden">
            <TitleBar />

            <div className="flex min-h-0 flex-1 overflow-hidden">
              <Sidebar />

              <div className="prism-main-sheet flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden">
                <KillSwitchBanner />

                <main className="flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden p-4">
                  {!initialized ? (
                    <div className="flex flex-1 flex-col items-center justify-center gap-3 text-xs text-ink-3">
                      <ExpressiveLoader size={32} color="var(--accent)" />
                      <span>{t.loading}</span>
                    </div>
                  ) : (
                    <TabErrorBoundary resetKey={activeTab}>
                      <motion.div
                        key={activeTab}
                        initial={{ opacity: 0, y: 6 }}
                        animate={{ opacity: 1, y: 0 }}
                        transition={tokens.effectsFast}
                        className={`flex min-h-0 min-w-0 flex-1 flex-col ${
                          theme === "liquid-fluid" ? "overflow-visible" : "overflow-hidden"
                        }`}
                      >
                        {activeTab === "servers" ? (
                          <ServersView />
                        ) : activeTab === "routing" ? (
                          <RoutingView />
                        ) : activeTab === "settings" ? (
                          <SettingsView />
                        ) : activeTab === "statistics" ? (
                          <StatisticsView />
                        ) : activeTab === "logs" ? (
                          <LogsPanel />
                        ) : (
                          <AboutView />
                        )}
                      </motion.div>
                    </TabErrorBoundary>
                  )}
                </main>
              </div>
            </div>
          </div>
        </div>

        <AddConfigModal />
        <EditSubscriptionModal />
        <ConfigPreviewModal />
        <ToastOverlay />
      </div>
    </MotionConfig>
  );
}
