import { motion } from "framer-motion";
import { Check } from "lucide-react";
import { useAppTheme, useMotionTokens } from "../../lib/motion";

export function PrismSwitchThumb({
  checked,
}: {
  checked: boolean;
}) {
  const theme = useAppTheme();
  const tokens = useMotionTokens();
  const isM3 = theme === "material3";

  if (!isM3) {
    return (
      <span
        aria-hidden="true"
        className="relative flex h-6 w-11 shrink-0 items-center rounded-full border transition-all duration-200"
        style={
          checked
            ? {
                background: "var(--fluid-fab-bg, var(--accent))",
                borderColor: "transparent",
                boxShadow:
                  "inset 0 1px 0 0 rgba(255, 255, 255, 0.24), 0 0 12px -2px color-mix(in srgb, var(--accent-vivid, var(--accent)) 45%, transparent)",
              }
            : {
                backgroundColor: "var(--switch-track-off)",
                borderColor: "var(--border-card)",
                boxShadow: "inset 0 1px 2px rgba(0, 0, 0, 0.12)",
              }
        }
      >
        <motion.span
          initial={false}
          animate={{
            x: checked ? 22 : 2,
            scale: checked ? 1 : 0.92,
          }}
          transition={tokens.spatialFast}
          className="block h-[1.125rem] w-[1.125rem] rounded-full"
          style={{
            backgroundColor: checked
              ? "var(--fluid-on-fab, var(--on-accent))"
              : "var(--switch-thumb-off)",
            boxShadow: checked
              ? "0 1px 3px rgba(0, 0, 0, 0.28)"
              : "0 1px 2px rgba(0, 0, 0, 0.18)",
          }}
        />
      </span>
    );
  }

  return (
    <span
      aria-hidden="true"
      className={`relative flex h-7 w-12 shrink-0 items-center rounded-full border-2 p-0.5 transition-colors ${
        checked
          ? "border-transparent bg-[var(--primary)]"
          : "border-[var(--outline)] bg-[var(--switch-track-off)]"
      }`}
    >
      <motion.span
        initial={false}
        animate={{
          x: checked ? 20 : 3,
          width: checked ? 20 : 14,
          height: checked ? 20 : 14,
        }}
        transition={tokens.spatialFast}
        className={`flex items-center justify-center rounded-full ${
          checked ? "bg-[var(--on-primary)]" : "bg-[var(--switch-thumb-off)]"
        }`}
      >
        <motion.span
          initial={false}
          animate={{ scale: checked ? 1 : 0, opacity: checked ? 1 : 0 }}
          transition={tokens.effectsFast}
          className="flex items-center justify-center text-[var(--primary)]"
        >
          <Check className="h-3 w-3" strokeWidth={3} />
        </motion.span>
      </motion.span>
    </span>
  );
}

export function PrismSwitch({
  checked,
  onChange,
  ariaLabel,
  disabled = false,
  className = "",
}: {
  checked: boolean;
  onChange: (v: boolean) => void;
  ariaLabel: string;
  disabled?: boolean;
  className?: string;
}) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      aria-label={ariaLabel}
      disabled={disabled}
      onClick={() => onChange(!checked)}
      className={`inline-flex shrink-0 items-center justify-center rounded-full p-1 transition-opacity disabled:opacity-45 ${className}`}
    >
      <PrismSwitchThumb checked={checked} />
    </button>
  );
}

export function PrismSwitchRow({
  label,
  hint,
  checked,
  onChange,
  compact = false,
  disabled = false,
  className = "",
}: {
  label: string;
  hint?: string;
  checked: boolean;
  onChange: (v: boolean) => void;
  compact?: boolean;
  disabled?: boolean;
  className?: string;
}) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      disabled={disabled}
      onClick={() => onChange(!checked)}
      className={`flex w-full items-center justify-between gap-3 text-left transition-colors hover:bg-surface-hover disabled:opacity-50 ${
        compact
          ? "min-h-10 rounded-xl px-2 py-1"
          : "min-h-11 rounded-field px-2 py-1.5"
      } ${className}`}
    >
      <div className="flex min-w-0 flex-col">
        <span
          className={`font-medium text-ink ${
            compact ? "text-[0.75rem]" : "text-[0.875rem]"
          }`}
        >
          {label}
        </span>
        {hint && <span className="text-[0.75rem] text-ink-3">{hint}</span>}
      </div>
      <PrismSwitchThumb checked={checked} />
    </button>
  );
}
