import { useEffect, useState } from "react";
import { writeText } from "@tauri-apps/plugin-clipboard-manager";
import { AnimatePresence, motion } from "framer-motion";
import { AlertTriangle, Copy, Info, X } from "lucide-react";
import { useI18n } from "../i18n";
import { api } from "../lib/tauri";
import { usePrismStore } from "../store/usePrismStore";
import { useMotionTokens } from "../lib/motion";
import type { GeneratedConfigPreview } from "../types/prism";

export function ConfigPreviewModal() {
  const open = usePrismStore((s) => s.previewOpen);
  const serverId = usePrismStore((s) => s.previewServerId);
  const close = usePrismStore((s) => s.closeConfigPreview);
  const pushToast = usePrismStore((s) => s.pushToast);
  const { t } = useI18n();
  const tokens = useMotionTokens();

  const [preview, setPreview] = useState<GeneratedConfigPreview | null>(null);
  const [err, setErr] = useState<string | null>(null);

  useEffect(() => {
    if (!open) return;
    setPreview(null);
    setErr(null);
    api
      .previewCoreConfig(serverId)
      .then(setPreview)
      .catch((e) => setErr(String(e)));

    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") close();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [open, serverId, close]);

  const copy = async () => {
    if (!preview) return;
    await writeText(preview.primary_config);
    pushToast("success", t.configModal.copied);
  };

  return (
    <AnimatePresence>
      {open && (
        <motion.div
          initial={{ opacity: 0 }}
          animate={{ opacity: 1 }}
          exit={{ opacity: 0 }}
          transition={tokens.effectsFast}
          onClick={close}
          className="modal-scrim fixed inset-0 z-50 flex items-center justify-center p-6"
        >
          <motion.div
            initial={{ opacity: 0, scale: 0.96, y: 8 }}
            animate={{ opacity: 1, scale: 1, y: 0 }}
            exit={{ opacity: 0, scale: 0.96, y: 8 }}
            transition={tokens.spatialSlow}
            onClick={(e) => e.stopPropagation()}
            className="prism-surface-floating flex max-h-[84vh] w-full max-w-[46rem] flex-col gap-3 rounded-card p-5"
          >
            <div className="flex items-center justify-between gap-2">
              <div className="flex flex-wrap items-center gap-2">
                <h2 className="text-[0.9375rem] font-semibold text-ink">{t.configModal.title}</h2>
                {preview && (
                  <span className="rounded-tag bg-surface-subtle px-2 py-0.5 font-mono text-[0.6875rem] text-ink-2">
                    {preview.primary_name}
                  </span>
                )}
              </div>
              <div className="flex items-center gap-1">
                <button
                  onClick={copy}
                  disabled={!preview}
                  className="hit-target inline-flex items-center gap-1.5 rounded-full px-3 text-[0.6875rem] font-medium text-ink-2 hover:bg-surface-hover hover:text-ink disabled:opacity-40"
                >
                  <Copy className="h-3.5 w-3.5" />
                  {t.configModal.copy}
                </button>
                <button
                  onClick={close}
                  aria-label={t.common.close}
                  className="hit-target flex items-center justify-center rounded-full text-ink-2 hover:bg-surface-hover hover:text-ink"
                >
                  <X className="h-4 w-4" />
                </button>
              </div>
            </div>

            {preview?.auto_fallback_reason && (
              <div className="badge-info flex items-start gap-2 rounded-row px-3.5 py-2 text-[0.6875rem]">
                <Info className="mt-0.5 h-3.5 w-3.5 shrink-0" />
                <span>{preview.auto_fallback_reason}</span>
              </div>
            )}

            {preview && preview.warnings.length > 0 && (
              <div className="badge-warn flex flex-col gap-1 rounded-row px-3.5 py-2.5 text-[0.6875rem]">
                {preview.warnings.map((w, i) => (
                  <div key={i} className="flex items-start gap-2">
                    <AlertTriangle className="mt-0.5 h-3.5 w-3.5 shrink-0" />
                    <span className="break-words">{w}</span>
                  </div>
                ))}
              </div>
            )}

            <pre className="content-pane selectable min-h-0 flex-1 overflow-auto p-4 font-mono text-[0.6875rem] leading-relaxed">
              {err
                ? err
                : preview
                  ? preview.secondary_config
                    ? `# ${preview.primary_name}\n${preview.primary_config}\n\n# Paired ${preview.secondary_name}\n${preview.secondary_config}`
                    : preview.primary_config
                  : t.configModal.generating}
            </pre>
          </motion.div>
        </motion.div>
      )}
    </AnimatePresence>
  );
}
