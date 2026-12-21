import { AnimatePresence, motion } from "framer-motion";
import { AlertCircle, CheckCircle2, Info, X } from "lucide-react";
import { useI18n } from "../i18n";
import { formatBackendMessage } from "../lib/errors";
import { usePrismStore } from "../store/usePrismStore";
import { useMotionTokens } from "../lib/motion";

export function ToastOverlay() {
  const toasts = usePrismStore((s) => s.toasts);
  const dismiss = usePrismStore((s) => s.dismissToast);
  const { t } = useI18n();
  const tokens = useMotionTokens();

  return (
    <div className="pointer-events-none fixed bottom-4 right-4 z-[60] flex max-w-[24rem] flex-col gap-2">
      <AnimatePresence>
        {toasts.map((toast) => {
          const meta =
            toast.level === "success"
              ? { icon: CheckCircle2, color: "var(--sem-green)" }
              : toast.level === "error"
                ? { icon: AlertCircle, color: "var(--sem-red)" }
                : toast.level === "warn"
                  ? { icon: AlertCircle, color: "var(--sem-orange)" }
                  : { icon: Info, color: "var(--accent-2)" };
          const Icon = meta.icon;

          return (
            <motion.div
              key={toast.id}
              layout
              initial={{ opacity: 0, y: 12, scale: 0.95 }}
              animate={{ opacity: 1, y: 0, scale: 1 }}
              exit={{ opacity: 0, y: 8, scale: 0.95 }}
              transition={tokens.spatialDefault}
              className="prism-surface-floating pointer-events-auto flex items-start gap-2.5 rounded-row px-3.5 py-2.5"
            >
              <Icon className="mt-0.5 h-4 w-4 shrink-0" style={{ color: meta.color }} strokeWidth={2} />
              <div className="selectable flex min-w-0 flex-1 items-start gap-2 text-[0.75rem] leading-snug text-ink [overflow-wrap:anywhere]">
                <span className="flex-1">{formatBackendMessage(toast.message, t)}</span>
                {toast.count > 1 && (
                  <span className="shrink-0 rounded-full bg-surface-active px-1.5 py-0.5 font-mono text-[0.6875rem] font-semibold text-ink">
                    ×{toast.count}
                  </span>
                )}
              </div>
              <button
                onClick={() => dismiss(toast.id)}
                aria-label={t.common.dismiss}
                className="flex h-6 w-6 shrink-0 items-center justify-center rounded-full text-ink-3 hover:bg-surface-hover hover:text-ink"
              >
                <X className="h-3.5 w-3.5" />
              </button>
            </motion.div>
          );
        })}
      </AnimatePresence>
    </div>
  );
}
