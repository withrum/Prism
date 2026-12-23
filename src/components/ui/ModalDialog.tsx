import { useEffect, useRef, type FormEventHandler, type ReactNode } from "react";
import { createPortal } from "react-dom";
import { AnimatePresence, motion } from "framer-motion";
import { useMotionTokens } from "../../lib/motion";

const FOCUSABLE_SELECTOR = [
  'a[href]',
  'button:not([disabled])',
  'input:not([disabled])',
  'select:not([disabled])',
  'textarea:not([disabled])',
  '[tabindex]:not([tabindex="-1"])',
].join(",");

function getFocusable(root: HTMLElement): HTMLElement[] {
  return Array.from(root.querySelectorAll<HTMLElement>(FOCUSABLE_SELECTOR)).filter(
    (el) => el.offsetParent !== null || el === document.activeElement,
  );
}

export function ModalDialog({
  open,
  onClose,
  role = "dialog",
  ariaLabelledBy,
  ariaDescribedBy,
  maxWidthClass = "max-w-[34rem]",
  panelClassName = "",
  asForm = false,
  onSubmit,
  children,
}: {
  open: boolean;
  onClose: () => void;
  role?: "dialog" | "alertdialog";
  ariaLabelledBy: string;
  ariaDescribedBy?: string;
  maxWidthClass?: string;
  panelClassName?: string;
  asForm?: boolean;
  onSubmit?: FormEventHandler<HTMLFormElement>;
  children: ReactNode;
}) {
  const tokens = useMotionTokens();
  const panelRef = useRef<HTMLElement | null>(null);
  const previousFocusRef = useRef<HTMLElement | null>(null);
  const onCloseRef = useRef(onClose);
  onCloseRef.current = onClose;

  useEffect(() => {
    if (!open) return;
    previousFocusRef.current = document.activeElement instanceof HTMLElement ? document.activeElement : null;

    const raf = requestAnimationFrame(() => {
      const panel = panelRef.current;
      if (!panel) return;
      const auto = panel.querySelector<HTMLElement>("[data-autofocus], [autofocus]");
      if (auto) {
        auto.focus();
      } else {
        const focusable = getFocusable(panel);
        if (focusable.length > 0) focusable[0].focus();
        else panel.focus();
      }
    });

    const onKeyDown = (e: KeyboardEvent) => {
      if (e.defaultPrevented) return;
      if (e.key === "Escape") {
        e.preventDefault();
        onCloseRef.current();
        return;
      }
      if (e.key === "Tab") {
        const panel = panelRef.current;
        if (!panel) return;
        const focusable = getFocusable(panel);
        if (focusable.length === 0) {
          e.preventDefault();
          panel.focus();
          return;
        }
        const first = focusable[0];
        const last = focusable[focusable.length - 1];
        const active = document.activeElement as HTMLElement | null;
        if (e.shiftKey) {
          if (!active || active === first || !panel.contains(active)) {
            e.preventDefault();
            last.focus();
          }
        } else if (!active || active === last || !panel.contains(active)) {
          e.preventDefault();
          first.focus();
        }
      }
    };

    window.addEventListener("keydown", onKeyDown);
    return () => {
      cancelAnimationFrame(raf);
      window.removeEventListener("keydown", onKeyDown);
      const prev = previousFocusRef.current;
      if (prev && document.contains(prev)) {
        prev.focus();
      }
    };
  }, [open]);

  if (typeof document === "undefined") return null;

  const sharedProps = {
    role,
    "aria-modal": true as const,
    "aria-labelledby": ariaLabelledBy,
    "aria-describedby": ariaDescribedBy,
    tabIndex: -1,
    initial: { opacity: 0, scale: 0.96, y: 8 },
    animate: { opacity: 1, scale: 1, y: 0 },
    exit: { opacity: 0, scale: 0.96, y: 8 },
    transition: tokens.spatialSlow,
    onClick: (e: React.MouseEvent) => e.stopPropagation(),
    className: `prism-surface-floating flex max-h-[90vh] w-full flex-col overflow-y-auto rounded-card p-5 outline-none ${maxWidthClass} ${panelClassName}`,
  };

  return createPortal(
    <AnimatePresence>
      {open && (
        <motion.div
          initial={{ opacity: 0 }}
          animate={{ opacity: 1 }}
          exit={{ opacity: 0 }}
          transition={tokens.effectsFast}
          onClick={onClose}
          className="modal-scrim fixed inset-0 z-50 flex items-center justify-center p-5"
        >
          {asForm ? (
            <motion.form
              ref={(el) => {
                panelRef.current = el;
              }}
              onSubmit={onSubmit}
              {...sharedProps}
            >
              {children}
            </motion.form>
          ) : (
            <motion.div
              ref={(el) => {
                panelRef.current = el;
              }}
              {...sharedProps}
            >
              {children}
            </motion.div>
          )}
        </motion.div>
      )}
    </AnimatePresence>,
    document.body,
  );
}
