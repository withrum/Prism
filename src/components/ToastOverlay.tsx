import { AnimatePresence, motion } from "framer-motion";
import { AlertCircle, CheckCircle2, Info, X } from "lucide-react";
import { usePrismStore } from "../store/usePrismStore";

export function ToastOverlay() {
  const toasts = usePrismStore((s) => s.toasts);
  const dismiss = usePrismStore((s) => s.dismissToast);

  return (
    <div className="pointer-events-none fixed bottom-5 right-5 z-[60] flex max-w-[380px] flex-col gap-2">
      <AnimatePresence>
        {toasts.map((t) => {
          const meta =
            t.level === "success"
              ? { icon: CheckCircle2, color: "#30D158" }
              : t.level === "error"
                ? { icon: AlertCircle, color: "#FF453A" }
                : t.level === "warn"
                  ? { icon: AlertCircle, color: "#FF9F0A" }
                  : { icon: Info, color: "#64D2FF" };
          const Icon = meta.icon;

          return (
            <motion.div
              key={t.id}
              initial={{ opacity: 0, y: 12, scale: 0.96 }}
              animate={{ opacity: 1, y: 0, scale: 1 }}
              exit={{ opacity: 0, y: 8, scale: 0.96 }}
              transition={{ type: "spring", stiffness: 380, damping: 30 }}
              className="glass-regular pointer-events-auto flex items-start gap-2.5 rounded-[14px] px-3.5 py-2.5"
            >
              <Icon className="mt-0.5 h-4 w-4 shrink-0" style={{ color: meta.color }} strokeWidth={2} />
              <span className="selectable flex-1 text-[12px] text-ink leading-snug">{t.message}</span>
              <button
                onClick={() => dismiss(t.id)}
                aria-label="Dismiss notification"
                className="flex h-6 w-6 shrink-0 items-center justify-center rounded-full text-ink-3 hover:bg-white/10 hover:text-ink"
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
