import { useEffect, useState } from "react";
import { writeText } from "@tauri-apps/plugin-clipboard-manager";
import { AnimatePresence, motion } from "framer-motion";
import { AlertTriangle, Copy, X } from "lucide-react";
import { api } from "../lib/tauri";
import { usePrismStore } from "../store/usePrismStore";
import type { GeneratedConfigPreview } from "../types/prism";

export function ConfigPreviewModal() {
  const open = usePrismStore((s) => s.previewOpen);
  const serverId = usePrismStore((s) => s.previewServerId);
  const close = usePrismStore((s) => s.closeConfigPreview);
  const pushToast = usePrismStore((s) => s.pushToast);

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
    pushToast("success", "Config copied to clipboard");
  };

  return (
    <AnimatePresence>
      {open && (
        <motion.div
          initial={{ opacity: 0 }}
          animate={{ opacity: 1 }}
          exit={{ opacity: 0 }}
          transition={{ duration: 0.15 }}
          onClick={close}
          className="fixed inset-0 z-50 flex items-center justify-center bg-black/55 p-6"
        >
          <motion.div
            initial={{ opacity: 0, scale: 0.96, y: 8 }}
            animate={{ opacity: 1, scale: 1, y: 0 }}
            exit={{ opacity: 0, scale: 0.96, y: 8 }}
            transition={{ type: "spring", stiffness: 380, damping: 30 }}
            onClick={(e) => e.stopPropagation()}
            className="glass-regular flex max-h-[84vh] w-full max-w-[740px] flex-col gap-3 rounded-[20px] p-5"
          >
            <div className="flex items-center justify-between gap-2">
              <div className="flex items-center gap-2">
                <h2 className="text-[15px] font-semibold text-ink">Generated Core Config</h2>
                {preview && (
                  <span className="rounded-[6px] bg-white/[0.1] px-2 py-0.5 font-mono text-[11px] text-ink-2">
                    {preview.primary_name}
                  </span>
                )}
              </div>
              <div className="flex items-center gap-1">
                <button
                  onClick={copy}
                  disabled={!preview}
                  className="hit-target inline-flex items-center gap-1.5 rounded-full px-3 text-[11px] font-medium text-ink-2 hover:bg-white/[0.1] hover:text-ink disabled:opacity-40"
                >
                  <Copy className="h-3.5 w-3.5" />
                  Copy
                </button>
                <button
                  onClick={close}
                  aria-label="Close config preview"
                  className="hit-target flex items-center justify-center rounded-full text-ink-2 hover:bg-white/[0.1] hover:text-ink"
                >
                  <X className="h-4 w-4" />
                </button>
              </div>
            </div>

            {preview && preview.warnings.length > 0 && (
              <div className="flex flex-col gap-1 rounded-[12px] border border-[#FF9F0A]/35 bg-[#FF9F0A]/12 px-3.5 py-2.5 text-[11px] text-[#FFD08A]">
                {preview.warnings.map((w, i) => (
                  <div key={i} className="flex items-start gap-2">
                    <AlertTriangle className="mt-0.5 h-3.5 w-3.5 shrink-0" />
                    <span>{w}</span>
                  </div>
                ))}
              </div>
            )}

            <pre className="content-pane selectable min-h-0 flex-1 overflow-auto p-4 font-mono text-[11px] leading-relaxed text-ink">
              {err
                ? err
                : preview
                  ? preview.secondary_config
                    ? `# ${preview.primary_name}\n${preview.primary_config}\n\n# Paired ${preview.secondary_name}\n${preview.secondary_config}`
                    : preview.primary_config
                  : "Generating…"}
            </pre>
          </motion.div>
        </motion.div>
      )}
    </AnimatePresence>
  );
}
