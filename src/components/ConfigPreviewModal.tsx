import { useEffect, useId, useRef, useState } from "react";
import { AlertTriangle, Copy, Eye, EyeOff, Info, X } from "lucide-react";
import { useI18n } from "../i18n";
import { copyTextSafe } from "../lib/clipboard";
import { formatBackendMessage } from "../lib/errors";
import { formatConfigPreviewText, redactProxyUrlsAndSecrets } from "../lib/format";
import { api } from "../lib/tauri";
import { usePrismStore } from "../store/usePrismStore";
import type { GeneratedConfigPreview } from "../types/prism";
import { ModalDialog } from "./ui/ModalDialog";

export function ConfigPreviewModal() {
  const open = usePrismStore((s) => s.previewOpen);
  const serverId = usePrismStore((s) => s.previewServerId);
  const close = usePrismStore((s) => s.closeConfigPreview);
  const pushToast = usePrismStore((s) => s.pushToast);
  const privacy = usePrismStore((s) => s.snapshot?.settings.privacy_mode ?? false);
  const { t } = useI18n();
  const titleId = useId();

  const [preview, setPreview] = useState<GeneratedConfigPreview | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const [revealed, setRevealed] = useState(false);
  const reqIdRef = useRef(0);

  useEffect(() => {
    const reqId = ++reqIdRef.current;
    if (!open) {
      setPreview(null);
      setErr(null);
      setRevealed(false);
      return;
    }
    setPreview(null);
    setErr(null);
    setRevealed(false);
    api
      .previewCoreConfig(serverId)
      .then((res) => {
        if (reqId !== reqIdRef.current) return;
        setPreview(res);
      })
      .catch((e) => {
        if (reqId !== reqIdRef.current) return;
        setErr(String(e));
      });
    return () => {
      if (reqId === reqIdRef.current) {
        reqIdRef.current += 1;
      }
    };
  }, [open, serverId, privacy]);

  const masked = privacy && !revealed;

  const copy = async () => {
    if (!preview || masked) return;
    const combined = formatConfigPreviewText(preview, t.logs.pairedConfig);
    const text = redactProxyUrlsAndSecrets(combined, privacy);
    const res = await copyTextSafe(text);
    if (res.ok) pushToast("success", t.configModal.copied);
    else pushToast("error", t.errors.clipboardWriteFailed);
  };

  return (
    <ModalDialog
      open={open}
      onClose={close}
      ariaLabelledBy={titleId}
      maxWidthClass="max-w-[46rem]"
      panelClassName="max-h-[84vh] gap-3 overflow-hidden"
    >
      <div className="flex shrink-0 items-center justify-between gap-2">
        <div className="flex flex-wrap items-center gap-2">
          <h2 id={titleId} className="text-[0.9375rem] font-semibold text-ink">
            {t.configModal.title}
          </h2>
          {preview && (
            <span className="rounded-tag bg-surface-subtle px-2 py-0.5 font-mono text-[0.6875rem] text-ink-2">
              {preview.primary_name}
            </span>
          )}
        </div>
        <div className="flex items-center gap-1">
          {privacy && (
            <button
              type="button"
              onClick={() => setRevealed((v) => !v)}
              className="hit-target inline-flex items-center gap-1.5 rounded-full px-3 text-[0.6875rem] font-medium text-ink-2 hover:bg-surface-hover hover:text-ink"
            >
              {revealed ? <EyeOff className="h-3.5 w-3.5" /> : <Eye className="h-3.5 w-3.5" />}
              {revealed ? t.common.hideSensitive : t.common.revealSensitive}
            </button>
          )}
          <button
            type="button"
            onClick={() => void copy()}
            disabled={!preview || masked}
            title={masked ? t.logs.privacyHiddenHint : t.configModal.copy}
            className="hit-target inline-flex items-center gap-1.5 rounded-full px-3 text-[0.6875rem] font-medium text-ink-2 hover:bg-surface-hover hover:text-ink disabled:opacity-40"
          >
            <Copy className="h-3.5 w-3.5" />
            {t.configModal.copy}
          </button>
          <button
            type="button"
            onClick={close}
            aria-label={t.common.close}
            className="hit-target flex items-center justify-center rounded-full text-ink-2 hover:bg-surface-hover hover:text-ink"
          >
            <X className="h-4 w-4" />
          </button>
        </div>
      </div>

      {preview?.auto_fallback_reason && (
        <div className="badge-info flex shrink-0 items-start gap-2 rounded-row px-3.5 py-2 text-[0.6875rem]">
          <Info className="mt-0.5 h-3.5 w-3.5 shrink-0" />
          <span>{formatBackendMessage(preview.auto_fallback_reason, t)}</span>
        </div>
      )}

      {preview && preview.warnings.length > 0 && (
        <div className="badge-warn flex shrink-0 flex-col gap-1 rounded-row px-3.5 py-2.5 text-[0.6875rem]">
          {preview.warnings.map((w, i) => (
            <div key={i} className="flex items-start gap-2">
              <AlertTriangle className="mt-0.5 h-3.5 w-3.5 shrink-0" />
              <span className="break-words">{w}</span>
            </div>
          ))}
        </div>
      )}

      <div className="relative min-h-0 flex-1 overflow-hidden rounded-row">
        <pre
          aria-hidden={masked}
          className={`content-pane h-full overflow-auto p-4 font-mono text-[0.6875rem] leading-relaxed transition-[filter] duration-150 ${
            masked ? "pointer-events-none select-none blur-sm" : "selectable"
          }`}
        >
          {err
            ? err
            : preview
              ? formatConfigPreviewText(preview, t.logs.pairedConfig)
              : t.configModal.generating}
        </pre>
        {masked && (
          <div className="pointer-events-none absolute inset-0 flex items-center justify-center">
            <span className="prism-surface-floating rounded-full px-3.5 py-1.5 text-[0.6875rem] font-medium text-ink">
              {t.logs.privacyHiddenHint}
            </span>
          </div>
        )}
      </div>
    </ModalDialog>
  );
}
