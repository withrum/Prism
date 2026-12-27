import { useEffect, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { ClipboardPaste, Eye, EyeOff, Minus, Square, X } from "lucide-react";
import { motion } from "framer-motion";
import { useI18n } from "../i18n";
import { usePrismStore } from "../store/usePrismStore";

export function TitleBar() {
  const snapshot = usePrismStore((s) => s.snapshot);
  const updateSettings = usePrismStore((s) => s.updateSettings);
  const importFromClipboard = usePrismStore((s) => s.importFromClipboard);
  const flushPendingMutations = usePrismStore((s) => s.flushPendingMutations);
  const { t } = useI18n();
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

  const statusMeta =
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
      className="flex h-12 shrink-0 items-center justify-between border-b border-line-subtle px-3 select-none"
    >
      <div data-tauri-drag-region className="flex items-center gap-2.5 pl-1">
        <div
          data-tauri-drag-region
          className="flex h-7 w-7 items-center justify-center rounded-lg border border-line bg-surface-subtle"
        >
          <svg width="16" height="16" viewBox="0 0 24 24" fill="none" aria-hidden="true">
            <path d="M12 3L3.5 19H20.5L12 3Z" stroke="currentColor" className="text-ink" strokeWidth="1.75" strokeLinejoin="round" />
            <path d="M14.5 11.5L21 13.5" stroke="var(--accent-2)" strokeWidth="1.75" strokeLinecap="round" />
            <path d="M15.8 14L21 16.8" stroke="var(--accent)" strokeWidth="1.75" strokeLinecap="round" />
          </svg>
        </div>
        <span data-tauri-drag-region className="text-[0.8125rem] font-semibold tracking-tight text-ink">
          {t.appName}
        </span>
        <div className="flex items-center gap-1.5 rounded-full border border-line bg-surface-subtle px-2.5 py-0.5">
          <span className="h-1.5 w-1.5 rounded-full" style={{ backgroundColor: statusMeta.color }} />
          <span className="text-[0.6875rem] font-medium text-ink-2">{statusMeta.label}</span>
        </div>
      </div>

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

        <div className="mx-1 h-4 w-px bg-line" />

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
