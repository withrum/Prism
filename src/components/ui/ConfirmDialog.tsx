import { useId } from "react";
import { AlertTriangle, Info } from "lucide-react";
import { ExpressiveLoader } from "./ExpressiveShape";
import { ModalDialog } from "./ModalDialog";

export function ConfirmDialog({
  open,
  title,
  description,
  confirmLabel,
  cancelLabel,
  danger = false,
  busy = false,
  onConfirm,
  onCancel,
}: {
  open: boolean;
  title: string;
  description: string;
  confirmLabel: string;
  cancelLabel: string;
  danger?: boolean;
  busy?: boolean;
  onConfirm: () => void | Promise<void>;
  onCancel: () => void;
}) {
  const titleId = useId();
  const descId = useId();

  return (
    <ModalDialog
      open={open}
      onClose={onCancel}
      role="alertdialog"
      ariaLabelledBy={titleId}
      ariaDescribedBy={descId}
      maxWidthClass="max-w-[26rem]"
      panelClassName="gap-4"
    >
      <div className="flex items-start gap-3">
        <span
          className={`flex h-9 w-9 shrink-0 items-center justify-center rounded-full ${
            danger ? "badge-error" : "badge-warn"
          }`}
          aria-hidden="true"
        >
          {danger ? (
            <AlertTriangle className="h-4 w-4" strokeWidth={2} />
          ) : (
            <Info className="h-4 w-4" strokeWidth={2} />
          )}
        </span>
        <div className="min-w-0 flex-1">
          <h3 id={titleId} className="text-[0.9375rem] font-semibold text-ink">
            {title}
          </h3>
          <p id={descId} className="mt-1 break-words text-[0.75rem] leading-relaxed text-ink-2">
            {description}
          </p>
        </div>
      </div>

      <div className="flex flex-wrap justify-end gap-2">
        <button
          type="button"
          data-autofocus
          onClick={onCancel}
          className="btn-secondary h-10 rounded-full px-4 text-[0.75rem] font-medium"
        >
          {cancelLabel}
        </button>
        <button
          type="button"
          disabled={busy}
          onClick={() => void onConfirm()}
          className={`inline-flex h-10 items-center gap-2 rounded-full px-5 text-[0.75rem] font-semibold disabled:opacity-50 ${
            danger ? "badge-error hover:opacity-90" : "btn-tonal-primary"
          }`}
        >
          {busy && <ExpressiveLoader size={14} />}
          {confirmLabel}
        </button>
      </div>
    </ModalDialog>
  );
}
