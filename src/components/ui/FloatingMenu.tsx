import {
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
  type ReactNode,
  type RefObject,
} from "react";
import { createPortal } from "react-dom";
import { AnimatePresence, motion } from "framer-motion";
import { useMotionTokens } from "../../lib/motion";

export function FloatingMenu({
  open,
  anchorRef,
  onClose,
  align = "right",
  matchWidth = false,
  className = "",
  ariaLabel,
  children,
}: {
  open: boolean;
  anchorRef: RefObject<HTMLElement | null>;
  onClose: () => void;
  align?: "left" | "right";
  matchWidth?: boolean;
  className?: string;
  ariaLabel?: string;
  children: ReactNode;
}) {
  const tokens = useMotionTokens();
  const menuRef = useRef<HTMLDivElement | null>(null);
  const wasOpenRef = useRef(false);
  const onCloseRef = useRef(onClose);
  onCloseRef.current = onClose;

  const [pos, setPos] = useState<{
    top: number;
    left: number;
    width?: number;
    maxHeight: number;
    flipped: boolean;
    ready: boolean;
  }>({ top: 0, left: 0, maxHeight: 320, flipped: false, ready: false });

  useLayoutEffect(() => {
    if (!open) {
      setPos((p) => (p.ready ? { ...p, ready: false } : p));
      return;
    }

    const update = () => {
      const anchor = anchorRef.current;
      const menu = menuRef.current;
      if (!anchor) return;
      const ar = anchor.getBoundingClientRect();
      const vw = window.innerWidth;
      const vh = window.innerHeight;
      const gap = 6;
      const margin = 8;

      const measuredW = matchWidth ? ar.width : menu?.offsetWidth || 208;
      const measuredH = menu?.offsetHeight || 220;

      const spaceBelow = vh - ar.bottom - gap - margin;
      const spaceAbove = ar.top - gap - margin;
      const flipped = spaceBelow < Math.min(measuredH, 240) && spaceAbove > spaceBelow;

      const maxHeight = Math.max(120, Math.floor(flipped ? spaceAbove : spaceBelow));
      const clampedH = Math.min(measuredH, maxHeight);
      const top = flipped
        ? Math.max(margin, ar.top - gap - clampedH)
        : Math.min(vh - margin - clampedH, ar.bottom + gap);

      let left = align === "right" ? ar.right - measuredW : ar.left;
      left = Math.max(margin, Math.min(vw - margin - measuredW, left));

      setPos({
        top,
        left,
        width: matchWidth ? ar.width : undefined,
        maxHeight,
        flipped,
        ready: true,
      });
    };

    update();
    const raf = requestAnimationFrame(update);
    window.addEventListener("resize", update);
    window.addEventListener("scroll", update, true);
    return () => {
      cancelAnimationFrame(raf);
      window.removeEventListener("resize", update);
      window.removeEventListener("scroll", update, true);
    };
  }, [open, anchorRef, align, matchWidth]);

  useEffect(() => {
    const justOpened = open && !wasOpenRef.current;
    wasOpenRef.current = open;
    if (!open) return;

    let raf: number | null = null;
    if (justOpened) {
      raf = requestAnimationFrame(() => {
        const menu = menuRef.current;
        if (!menu) return;
        const items = menu.querySelectorAll<HTMLElement>(
          '[role="menuitem"]:not([disabled]), button:not([disabled])',
        );
        items[0]?.focus();
      });
    }

    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        e.stopPropagation();
        onCloseRef.current();
        anchorRef.current?.focus();
        return;
      }
      if (!["ArrowDown", "ArrowUp", "Home", "End"].includes(e.key)) return;
      const menu = menuRef.current;
      if (!menu) return;
      const items = Array.from(
        menu.querySelectorAll<HTMLElement>(
          '[role="menuitem"]:not([disabled]), button:not([disabled])',
        ),
      );
      if (items.length === 0) return;
      e.preventDefault();
      const idx = items.indexOf(document.activeElement as HTMLElement);
      if (e.key === "Home") items[0].focus();
      else if (e.key === "End") items[items.length - 1].focus();
      else if (e.key === "ArrowDown") items[(idx + 1 + items.length) % items.length].focus();
      else if (e.key === "ArrowUp") items[(idx - 1 + items.length) % items.length].focus();
    };

    window.addEventListener("keydown", onKeyDown, true);
    return () => {
      if (raf !== null) cancelAnimationFrame(raf);
      window.removeEventListener("keydown", onKeyDown, true);
    };
  }, [open, anchorRef]);

  if (typeof document === "undefined") return null;

  return createPortal(
    <AnimatePresence>
      {open && (
        <div
          key="floating-menu-backdrop"
          className="fixed inset-0 z-[65]"
          onClick={(e) => {
            e.stopPropagation();
            onClose();
          }}
          aria-hidden="true"
        />
      )}
      {open && (
        <motion.div
          key="floating-menu-panel"
          ref={menuRef}
          role="menu"
          aria-label={ariaLabel}
          initial={{ opacity: 0, y: pos.flipped ? 4 : -4, scale: 0.96 }}
          animate={{ opacity: pos.ready ? 1 : 0, y: 0, scale: 1 }}
          exit={{ opacity: 0, y: pos.flipped ? 4 : -4, scale: 0.96 }}
          transition={tokens.effectsFast}
          onClick={(e) => e.stopPropagation()}
          style={{
            position: "fixed",
            top: pos.top,
            left: pos.left,
            width: pos.width,
            maxHeight: pos.maxHeight,
          }}
          className={`prism-surface-floating z-[70] flex flex-col overflow-y-auto rounded-card p-1.5 ${className}`}
        >
          {children}
        </motion.div>
      )}
    </AnimatePresence>,
    document.body,
  );
}
