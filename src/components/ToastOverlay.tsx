import { AnimatePresence, motion } from "framer-motion";
import { AlertCircle, CheckCircle2, Info, X } from "lucide-react";
import { useI18n } from "../i18n";
import { formatBackendMessage } from "../lib/errors";
import { usePrismStore } from "../store/usePrismStore";
import { useAppTheme, useMotionTokens } from "../lib/motion";

export function ToastOverlay() {
  const toasts = usePrismStore((s) => s.toasts);
  const dismiss = usePrismStore((s) => s.dismissToast);
  const pause = usePrismStore((s) => s.pauseToast);
  const resume = usePrismStore((s) => s.resumeToast);
  const { t } = useI18n();
  const theme = useAppTheme();
  const tokens = useMotionTokens();
  const isM3 = theme === "material3";

  return (
    <div
      role="region"
      aria-live="polite"
      aria-atomic="false"
      aria-label={t.common.notifications}
      className="pointer-events-none fixed bottom-4 right-4 z-[60] flex max-w-[26rem] flex-col gap-2"
    >
      <AnimatePresence>
        {toasts.map((toast) => {
          const meta =
            toast.level === "success"
              ? { icon: CheckCircle2, color: isM3 ? "var(--inverse-primary)" : "var(--sem-green)" }
              : toast.level === "error"
                ? { icon: AlertCircle, color: "var(--sem-red)" }
                : toast.level === "warn"
                  ? { icon: AlertCircle, color: "var(--sem-orange)" }
                  : { icon: Info, color: isM3 ? "var(--inverse-primary)" : "var(--accent-2)" };
          const Icon = meta.icon;

          return (
            <motion.div
              key={toast.id}
              role="status"
              layout
              initial={{ opacity: 0, y: 12, scale: 0.95 }}
              animate={{ opacity: 1, y: 0, scale: 1 }}
              exit={{ opacity: 0, y: 8, scale: 0.95 }}
              transition={tokens.spatialDefault}
              onMouseEnter={() => pause(toast.id)}
              onMouseLeave={() => resume(toast.id)}
              onFocus={() => pause(toast.id)}
              onBlur={() => resume(toast.id)}
              className="m3-snackbar pointer-events-auto flex items-center gap-2.5 px-4 py-2.5"
            >
              <Icon className="h-4 w-4 shrink-0" style={{ color: meta.color }} strokeWidth={2} />
              <div className="selectable flex min-w-0 flex-1 items-center gap-2 text-[0.8125rem] leading-snug [overflow-wrap:anywhere]">
                <span className="min-w-0 flex-1">{formatBackendMessage(toast.message, t)}</span>
                {toast.count > 1 && (
                  <span
                    className="shrink-0 rounded-full px-2 py-0.5 font-mono text-[0.6875rem] font-semibold tabular-nums"
                    style={{ backgroundColor: "color-mix(in srgb, currentColor 14%, transparent)" }}
                  >
                    ×{toast.count}
                  </span>
                )}
                {toast.action && (
                  <button
                    type="button"
                    onClick={() => {
                      toast.action?.onClick();
                      dismiss(toast.id);
                    }}
                    className={
                      isM3
                        ? "m3-snackbar-action shrink-0 rounded-full px-2.5 py-1 text-[0.8125rem] font-semibold"
                        : "btn-tonal-primary shrink-0 rounded-full px-2.5 py-1 text-[0.75rem] font-semibold"
                    }
                  >
                    {toast.action.label}
                  </button>
                )}
              </div>
              <button
                type="button"
                onClick={() => dismiss(toast.id)}
                aria-label={t.common.dismiss}
                className={`flex h-8 w-8 shrink-0 items-center justify-center rounded-full opacity-75 transition-all hover:opacity-100 ${
                  isM3 ? "" : "hover:bg-surface-hover"
                }`}
              >
                <X className="h-4 w-4" />
              </button>
            </motion.div>
          );
        })}
      </AnimatePresence>
    </div>
  );
}
