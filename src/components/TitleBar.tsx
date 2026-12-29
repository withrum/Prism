import { useEffect, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import {
  ClipboardPaste,
  Eye,
  EyeOff,
  Menu,
  Minus,
  PanelLeftClose,
  Square,
  X,
} from "lucide-react";
import { motion } from "framer-motion";
import { useI18n } from "../i18n";
import { useAppTheme, useMotionTokens } from "../lib/motion";
import { usePrismStore } from "../store/usePrismStore";

export function TitleBar() {
  const snapshot = usePrismStore((s) => s.snapshot);
  const sidebarCollapsed = usePrismStore((s) => s.sidebarCollapsed);
  const toggleSidebar = usePrismStore((s) => s.toggleSidebar);
  const updateSettings = usePrismStore((s) => s.updateSettings);
  const importFromClipboard = usePrismStore((s) => s.importFromClipboard);
  const flushPendingMutations = usePrismStore((s) => s.flushPendingMutations);
  const { t } = useI18n();
  const theme = useAppTheme();
  const tokens = useMotionTokens();
  const [isMaximized, setIsMaximized] = useState(false);

  const privacy = snapshot?.settings.privacy_mode ?? false;
  const status = snapshot?.connection.status ?? "disconnected";

  useEffect(() => {
    let unlisten: (() => void) | undefined;
    let cancelled = false;
    const syncMax = async () => {
      try {
        const w = getCurrentWindow();
        const max = await w.isMaximized();
        if (!cancelled) setIsMaximized(max);
      } catch {
        // ignore in non-Tauri preview
      }
    };
    void syncMax();
    try {
      const w = getCurrentWindow();
      w.onResized(() => {
        void syncMax();
      })
        .then((fn) => {
          if (cancelled) fn();
          else unlisten = fn;
        })
        .catch(() => {});
    } catch {
      // ignore
    }
    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, []);

  useEffect(() => {
    document.documentElement.dataset.maximized = isMaximized ? "true" : "false";
  }, [isMaximized]);

  // Refracted rays of the Prism triangle subtly reflect live connection status
  // without a noisy dashboard status pill.
  const rayMeta =
    status === "connected"
      ? { color: "var(--sem-green)", label: t.status.connected }
      : status === "connecting"
        ? { color: "var(--sem-orange)", label: t.status.connecting }
        : status === "error"
          ? { color: "var(--sem-red)", label: t.status.error }
          : { color: "var(--text-tertiary)", label: t.status.disconnected };

  const win = () => getCurrentWindow();

  return (
    <header
      data-tauri-drag-region
      className={`prism-chrome-top relative flex h-12 shrink-0 items-center justify-between pr-3 select-none ${
        theme === "liquid-fluid" ? "pl-8" : "pl-4"
      }`}
    >
      {/* Left: Sidebar rail toggle aligned with the collapsed rail center (36px) */}
      <div className="flex items-center">
        <motion.button
          type="button"
          whileTap={{ scale: 0.94, transition: tokens.spatialFast }}
          onClick={toggleSidebar}
          title={sidebarCollapsed ? t.sidebar.expand : t.sidebar.collapse}
          aria-label={sidebarCollapsed ? t.sidebar.expand : t.sidebar.collapse}
          aria-expanded={!sidebarCollapsed}
          className="hit-target flex items-center justify-center rounded-full text-ink-2 transition-colors hover:bg-surface-hover hover:text-ink"
        >
          {sidebarCollapsed ? (
            <Menu className="h-[1.125rem] w-[1.125rem]" strokeWidth={1.9} />
          ) : (
            <PanelLeftClose className="h-[1.125rem] w-[1.125rem]" strokeWidth={1.9} />
          )}
        </motion.button>
      </div>

      {/* Center: Material 3 Center-Aligned App Title & Status-Tinted Prism Logo */}
      <div
        data-tauri-drag-region
        title={`${t.appName} — ${rayMeta.label}`}
        aria-label={`${t.appName}: ${rayMeta.label}`}
        className="absolute left-1/2 top-1/2 flex -translate-x-1/2 -translate-y-1/2 items-center gap-2"
      >
        <svg
          data-tauri-drag-region
          width="24"
          height="21"
          viewBox="0 0 28 24"
          fill="none"
          aria-hidden="true"
          className="pointer-events-none shrink-0"
        >
          {/* Soft subtle glow behind active rays so status reads cleanly without screaming */}
          {status !== "disconnected" && (
            <g stroke={rayMeta.color} strokeWidth="4.4" strokeLinecap="round" opacity={0.24}>
              <path d="M14.2 10.6L26 12.6" />
              <path d="M15.8 14.2L26 17.6" />
            </g>
          )}
          <path
            d="M10.5 3L2.5 20H18.5L10.5 3Z"
            stroke="currentColor"
            className="text-ink"
            strokeWidth="1.9"
            strokeLinejoin="round"
          />
          <path
            d="M14.2 10.6L26 12.6"
            stroke={rayMeta.color}
            strokeWidth="2.15"
            strokeLinecap="round"
            opacity={status === "disconnected" ? 0.78 : 1}
            style={{ transition: "stroke 200ms ease, opacity 200ms ease" }}
          />
          <path
            d="M15.8 14.2L26 17.6"
            stroke={rayMeta.color}
            strokeWidth="2.15"
            strokeLinecap="round"
            opacity={status === "disconnected" ? 0.6 : 0.95}
            style={{ transition: "stroke 200ms ease, opacity 200ms ease" }}
          />
        </svg>
        <span
          data-tauri-drag-region
          className="text-[0.9375rem] font-semibold tracking-[-0.015em] text-ink"
        >
          {t.appName}
        </span>
      </div>

      {/* Right: Quick utilities + Window controls */}
      <div className="flex items-center gap-0.5">
        <motion.button
          type="button"
          whileTap={{ scale: 0.94 }}
          onClick={() => updateSettings({ privacy_mode: !privacy }, true)}
          title={privacy ? t.titlebar.showSensitive : t.titlebar.hideSensitive}
          aria-label={privacy ? t.titlebar.showSensitive : t.titlebar.hideSensitive}
          aria-pressed={privacy}
          className={`hit-target flex items-center justify-center rounded-full transition-colors ${
            privacy ? "badge-info" : "text-ink-2 hover:bg-surface-hover hover:text-ink"
          }`}
        >
          {privacy ? <EyeOff className="h-4 w-4" strokeWidth={1.85} /> : <Eye className="h-4 w-4" strokeWidth={1.85} />}
        </motion.button>
        <motion.button
          type="button"
          whileTap={{ scale: 0.94 }}
          onClick={importFromClipboard}
          title={t.titlebar.importClipboard}
          aria-label={t.titlebar.importClipboard}
          className="hit-target flex items-center justify-center rounded-full text-ink-2 transition-colors hover:bg-surface-hover hover:text-ink"
        >
          <ClipboardPaste className="h-4 w-4" strokeWidth={1.85} />
        </motion.button>

        <div className="mx-1 h-4 w-px bg-line-subtle" />

        <motion.button
          type="button"
          whileTap={{ scale: 0.94 }}
          onClick={() => win().minimize()}
          aria-label={t.titlebar.minimize}
          title={t.titlebar.minimize}
          className="hit-target flex items-center justify-center rounded-full text-ink-2 transition-colors hover:bg-surface-hover hover:text-ink"
        >
          <Minus className="h-4 w-4" strokeWidth={1.85} />
        </motion.button>
        <motion.button
          type="button"
          whileTap={{ scale: 0.94 }}
          onClick={() => win().toggleMaximize()}
          aria-label={isMaximized ? t.titlebar.restore : t.titlebar.maximize}
          title={isMaximized ? t.titlebar.restore : t.titlebar.maximize}
          className="hit-target flex items-center justify-center rounded-full text-ink-2 transition-colors hover:bg-surface-hover hover:text-ink"
        >
          {isMaximized ? (
            <svg width="13" height="13" viewBox="0 0 16 16" fill="none" aria-hidden="true">
              <rect x="2.5" y="5" width="8.5" height="8.5" rx="1.4" stroke="currentColor" strokeWidth="1.6" />
              <path
                d="M5.5 5V3.9C5.5 3.1268 6.1268 2.5 6.9 2.5H12.1C12.8732 2.5 13.5 3.1268 13.5 3.9V9.1C13.5 9.8732 12.8732 10.5 12.1 10.5H11"
                stroke="currentColor"
                strokeWidth="1.6"
                strokeLinecap="round"
              />
            </svg>
          ) : (
            <Square className="h-3.5 w-3.5" strokeWidth={1.85} />
          )}
        </motion.button>
        <motion.button
          type="button"
          whileTap={{ scale: 0.94 }}
          onClick={async () => {
            await flushPendingMutations();
            await win().close();
          }}
          aria-label={t.titlebar.close}
          title={t.titlebar.close}
          className="hit-target flex items-center justify-center rounded-full text-ink-2 transition-colors hover:bg-[var(--sem-red-soft)] hover:text-[var(--sem-red-fg)]"
        >
          <X className="h-4 w-4" strokeWidth={1.85} />
        </motion.button>
      </div>
    </header>
  );
}
