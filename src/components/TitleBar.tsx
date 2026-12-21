import { getCurrentWindow } from "@tauri-apps/api/window";
import { ClipboardPaste, Eye, EyeOff, Minus, Square, X } from "lucide-react";
import { motion } from "framer-motion";
import { useI18n } from "../i18n";
import { usePrismStore } from "../store/usePrismStore";

export function TitleBar() {
  const snapshot = usePrismStore((s) => s.snapshot);
  const updateSettings = usePrismStore((s) => s.updateSettings);
  const importFromClipboard = usePrismStore((s) => s.importFromClipboard);
  const { t } = useI18n();

  const privacy = snapshot?.settings.privacy_mode ?? false;
  const status = snapshot?.connection.status ?? "disconnected";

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
          whileTap={{ scale: 0.94 }}
          onClick={() => updateSettings({ privacy_mode: !privacy }, true)}
          title={privacy ? t.titlebar.showSensitive : t.titlebar.hideSensitive}
          aria-label={privacy ? t.titlebar.showSensitive : t.titlebar.hideSensitive}
          className={`hit-target flex items-center justify-center rounded-full transition-colors ${
            privacy ? "badge-info" : "text-ink-2 hover:bg-surface-hover hover:text-ink"
          }`}
        >
          {privacy ? <EyeOff className="h-4 w-4" strokeWidth={1.85} /> : <Eye className="h-4 w-4" strokeWidth={1.85} />}
        </motion.button>
        <motion.button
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
          whileTap={{ scale: 0.94 }}
          onClick={() => win().minimize()}
          aria-label={t.titlebar.minimize}
          title={t.titlebar.minimize}
          className="hit-target flex items-center justify-center rounded-full text-ink-2 transition-colors hover:bg-surface-hover hover:text-ink"
        >
          <Minus className="h-4 w-4" strokeWidth={1.85} />
        </motion.button>
        <motion.button
          whileTap={{ scale: 0.94 }}
          onClick={() => win().toggleMaximize()}
          aria-label={t.titlebar.maximize}
          title={t.titlebar.maximize}
          className="hit-target flex items-center justify-center rounded-full text-ink-2 transition-colors hover:bg-surface-hover hover:text-ink"
        >
          <Square className="h-3.5 w-3.5" strokeWidth={1.85} />
        </motion.button>
        <motion.button
          whileTap={{ scale: 0.94 }}
          onClick={() => win().close()}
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
