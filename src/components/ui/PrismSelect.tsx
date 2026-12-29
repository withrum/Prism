import {
  useEffect,
  useId,
  useLayoutEffect,
  useRef,
  useState,
} from "react";
import { createPortal } from "react-dom";
import { AnimatePresence, motion } from "framer-motion";
import { Check, ChevronDown } from "lucide-react";
import { useMotionTokens } from "../../lib/motion";

export interface PrismSelectOption<T extends string = string> {
  value: T;
  label: string;
  desc?: string;
}

export function PrismSelect<T extends string = string>({
  value,
  options,
  onChange,
  ariaLabel,
  id,
  disabled = false,
  className = "",
  placeholder = "—",
  compact = false,
}: {
  value: T;
  options: PrismSelectOption<T>[];
  onChange: (value: T) => void;
  ariaLabel?: string;
  id?: string;
  disabled?: boolean;
  className?: string;
  placeholder?: string;
  compact?: boolean;
}) {
  const tokens = useMotionTokens();
  const autoId = useId();
  const listboxId = `${autoId}-listbox`;
  const triggerRef = useRef<HTMLButtonElement | null>(null);
  const listRef = useRef<HTMLDivElement | null>(null);

  const [open, setOpen] = useState(false);
  const [activeIndex, setActiveIndex] = useState(-1);
  const [pos, setPos] = useState<{
    top: number;
    left: number;
    minWidth: number;
    maxHeight: number;
    flipped: boolean;
    ready: boolean;
  }>({ top: 0, left: 0, minWidth: 160, maxHeight: 260, flipped: false, ready: false });

  const selectedIndex = options.findIndex((o) => o.value === value);
  const selected = selectedIndex >= 0 ? options[selectedIndex] : undefined;

  useEffect(() => {
    if (open) {
      setActiveIndex(selectedIndex >= 0 ? selectedIndex : 0);
    }
  }, [open, selectedIndex]);

  useLayoutEffect(() => {
    if (!open) {
      setPos((p) => (p.ready ? { ...p, ready: false } : p));
      return;
    }

    const update = () => {
      const trigger = triggerRef.current;
      const list = listRef.current;
      if (!trigger) return;
      const tr = trigger.getBoundingClientRect();
      const vw = window.innerWidth;
      const vh = window.innerHeight;
      const gap = 6;
      const margin = 8;

      const minWidth = Math.max(tr.width, 140);
      const measuredW = Math.max(minWidth, list?.offsetWidth || minWidth);
      const measuredH = list?.offsetHeight || Math.min(options.length * 36 + 12, 260);

      const spaceBelow = vh - tr.bottom - gap - margin;
      const spaceAbove = tr.top - gap - margin;
      const flipped = spaceBelow < Math.min(measuredH, 200) && spaceAbove > spaceBelow;
      const maxHeight = Math.max(110, Math.min(280, Math.floor(flipped ? spaceAbove : spaceBelow)));
      const clampedH = Math.min(measuredH, maxHeight);
      const top = flipped
        ? Math.max(margin, tr.top - gap - clampedH)
        : Math.min(vh - margin - clampedH, tr.bottom + gap);
      const left = Math.max(margin, Math.min(vw - margin - measuredW, tr.left));

      setPos({ top, left, minWidth, maxHeight, flipped, ready: true });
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
  }, [open, options.length]);

  useEffect(() => {
    if (!open) return;
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        e.stopPropagation();
        setOpen(false);
        triggerRef.current?.focus();
        return;
      }
      if (e.key === "ArrowDown") {
        e.preventDefault();
        setActiveIndex((i) => (i + 1) % Math.max(1, options.length));
      } else if (e.key === "ArrowUp") {
        e.preventDefault();
        setActiveIndex((i) => (i - 1 + options.length) % Math.max(1, options.length));
      } else if (e.key === "Home") {
        e.preventDefault();
        setActiveIndex(0);
      } else if (e.key === "End") {
        e.preventDefault();
        setActiveIndex(options.length - 1);
      } else if (e.key === "Enter" || e.key === " ") {
        e.preventDefault();
        const opt = options[activeIndex];
        if (opt) {
          onChange(opt.value);
          setOpen(false);
          triggerRef.current?.focus();
        }
      } else if (e.key === "Tab") {
        setOpen(false);
      }
    };
    window.addEventListener("keydown", onKeyDown, true);
    return () => window.removeEventListener("keydown", onKeyDown, true);
  }, [open, activeIndex, options, onChange]);

  useEffect(() => {
    if (!open || activeIndex < 0) return;
    const list = listRef.current;
    const el = list?.querySelector<HTMLElement>(`[data-opt-idx="${activeIndex}"]`);
    el?.scrollIntoView({ block: "nearest" });
  }, [open, activeIndex]);

  const heightCls = compact ? "h-9 px-2.5 text-[0.75rem]" : "h-11 px-3 text-[0.8125rem]";

  return (
    <>
      <button
        ref={triggerRef}
        id={id}
        type="button"
        role="combobox"
        disabled={disabled}
        aria-label={ariaLabel}
        aria-expanded={open}
        aria-haspopup="listbox"
        aria-controls={open ? listboxId : undefined}
        aria-activedescendant={open && activeIndex >= 0 ? `${listboxId}-opt-${activeIndex}` : undefined}
        onClick={() => !disabled && setOpen((v) => !v)}
        onKeyDown={(e) => {
          if (!open && (e.key === "ArrowDown" || e.key === "ArrowUp")) {
            e.preventDefault();
            setOpen(true);
          }
        }}
        className={`content-input flex items-center justify-between gap-2 text-left disabled:opacity-50 ${heightCls} ${className}`}
      >
        <span className={`min-w-0 flex-1 truncate ${selected ? "text-ink" : "text-ink-3"}`}>
          {selected?.label ?? placeholder}
        </span>
        <motion.span
          animate={{ rotate: open ? 180 : 0 }}
          transition={tokens.effectsFast}
          className="shrink-0 text-ink-2"
          aria-hidden="true"
        >
          <ChevronDown className="h-4 w-4" strokeWidth={1.85} />
        </motion.span>
      </button>

      {typeof document !== "undefined" &&
        createPortal(
          <AnimatePresence>
            {open && (
              <div
                key="select-backdrop"
                className="fixed inset-0 z-[65]"
                onClick={(e) => {
                  e.stopPropagation();
                  setOpen(false);
                }}
                aria-hidden="true"
              />
            )}
            {open && (
              <motion.div
                key="select-listbox"
                ref={listRef}
                id={listboxId}
                role="listbox"
                aria-label={ariaLabel}
                initial={{ opacity: 0, y: pos.flipped ? 4 : -4, scale: 0.97 }}
                animate={{ opacity: pos.ready ? 1 : 0, y: 0, scale: 1 }}
                exit={{ opacity: 0, y: pos.flipped ? 4 : -4, scale: 0.97 }}
                transition={tokens.effectsFast}
                onClick={(e) => e.stopPropagation()}
                style={{
                  position: "fixed",
                  top: pos.top,
                  left: pos.left,
                  minWidth: pos.minWidth,
                  maxWidth: "calc(100vw - 16px)",
                  maxHeight: pos.maxHeight,
                }}
                className="prism-surface-floating z-[70] flex flex-col gap-0.5 overflow-y-auto rounded-2xl p-1.5"
              >
                {options.map((opt, idx) => {
                  const isSelected = opt.value === value;
                  const isActive = idx === activeIndex;
                  return (
                    <button
                      key={opt.value}
                      id={`${listboxId}-opt-${idx}`}
                      type="button"
                      role="option"
                      data-opt-idx={idx}
                      aria-selected={isSelected}
                      onMouseEnter={() => setActiveIndex(idx)}
                      onClick={() => {
                        onChange(opt.value);
                        setOpen(false);
                        triggerRef.current?.focus();
                      }}
                      className={`flex min-h-9 w-full items-center justify-between gap-2 rounded-[0.625rem] px-2.5 py-1.5 text-left text-[0.75rem] transition-colors ${
                        isSelected
                          ? "bg-[var(--group-selected-bg)] text-[var(--group-selected-fg)] font-semibold"
                          : isActive
                            ? "bg-surface-hover text-ink"
                            : "text-ink hover:bg-surface-hover"
                      }`}
                    >
                      <div className="flex min-w-0 flex-1 flex-col">
                        <span className="truncate">{opt.label}</span>
                        {opt.desc && (
                          <span className="truncate text-[0.6875rem] opacity-75">{opt.desc}</span>
                        )}
                      </div>
                      {isSelected && <Check className="h-3.5 w-3.5 shrink-0" strokeWidth={2.2} />}
                    </button>
                  );
                })}
              </motion.div>
            )}
          </AnimatePresence>,
          document.body,
        )}
    </>
  );
}
