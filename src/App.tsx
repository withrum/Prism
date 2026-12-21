import { useEffect } from "react";
import { AboutView } from "./components/AboutView";
import { AddConfigModal } from "./components/AddConfigModal";
import { ConfigPreviewModal } from "./components/ConfigPreviewModal";
import { LogsPanel } from "./components/LogsPanel";
import { RefractionSvg } from "./components/RefractionSvg";
import { ServersView } from "./components/ServersView";
import { SettingsView } from "./components/SettingsView";
import { Sidebar } from "./components/Sidebar";
import { StatisticsView } from "./components/StatisticsView";
import { TitleBar } from "./components/TitleBar";
import { ToastOverlay } from "./components/ToastOverlay";
import { usePrismStore } from "./store/usePrismStore";

export default function App() {
  const init = usePrismStore((s) => s.init);
  const initialized = usePrismStore((s) => s.initialized);
  const activeTab = usePrismStore((s) => s.activeTab);
  const solidFallback = usePrismStore((s) => s.snapshot?.settings.solid_glass_fallback ?? false);
  const uiScale = usePrismStore((s) => s.snapshot?.settings.interface.ui_scale ?? 100);

  useEffect(() => {
    let cleanup: (() => void) | undefined;
    init().then((fn) => {
      cleanup = fn;
    });
    return () => {
      cleanup?.();
    };
  }, [init]);

  const zoom = Math.min(1.5, Math.max(1.0, uiScale / 100));

  return (
    <div className="h-screen w-screen bg-transparent p-0" style={{ fontSize: `${Math.round(13 * zoom)}px` }}>
      <RefractionSvg />
      <div
        className={`prism-sheet flex h-full w-full flex-col overflow-hidden ${
          solidFallback ? "solid-fallback" : ""
        }`}
      >
        <TitleBar />

        <div className="flex min-h-0 flex-1 overflow-hidden">
          <Sidebar />

          <main className="flex min-h-0 flex-1 flex-col gap-4 overflow-hidden p-5">
            {!initialized ? (
              <div className="flex flex-1 items-center justify-center text-[12px] text-ink-3">
                Loading Prism…
              </div>
            ) : activeTab === "servers" ? (
              <ServersView />
            ) : activeTab === "settings" ? (
              <SettingsView />
            ) : activeTab === "statistics" ? (
              <StatisticsView />
            ) : activeTab === "logs" ? (
              <LogsPanel />
            ) : (
              <AboutView />
            )}
          </main>
        </div>
      </div>

      <AddConfigModal />
      <ConfigPreviewModal />
      <ToastOverlay />
    </div>
  );
}
