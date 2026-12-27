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
      className={`flex w-full items-center justify-between gap-3 text-left hover:bg-surface-hover disabled:opacity-50 ${
        compact
          ? "min-h-10 rounded-lg px-2 py-1"
          : "min-h-11 rounded-field px-2 py-1.5"
      } ${className}`}
    >
      <div className="flex min-w-0 flex-col">
        <span
          className={`font-medium text-ink ${
            compact ? "text-[0.75rem]" : "text-[0.8125rem]"
          }`}
        >
          {label}
        </span>
        {hint && <span className="text-[0.6875rem] text-ink-3">{hint}</span>}
      </div>
      <span
        aria-hidden="true"
        className={`flex h-6 w-11 shrink-0 items-center rounded-full border p-0.5 transition-colors ${
          checked
            ? "border-transparent bg-accent"
            : "border-[var(--switch-thumb-off)] bg-[var(--switch-track-off)]"
        }`}
      >
        <span
          className={`h-4 w-4 rounded-full shadow transition-transform ${
            checked
              ? "translate-x-5 bg-[var(--on-accent)]"
              : "translate-x-0.5 bg-[var(--switch-thumb-off)]"
          }`}
        />
      </span>
    </button>
  );
}
