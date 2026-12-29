import { useEffect, useId, useState } from "react";
import { motion } from "framer-motion";
import { ClipboardPaste, X } from "lucide-react";
import { useI18n } from "../i18n";
import { useAppTheme, useMotionTokens } from "../lib/motion";
import { isValidHttpUrl } from "../lib/validation";
import { usePrismStore } from "../store/usePrismStore";
import { ExpressiveLoader } from "./ui/ExpressiveShape";
import { ModalDialog } from "./ui/ModalDialog";
import { PrismSelect } from "./ui/PrismSelect";
import { PrismSwitchRow } from "./ui/PrismSwitch";

type ConfigType = "subscription" | "uri" | "raw";
type HwidMode = "inherit" | "on" | "off";

export function AddConfigModal() {
  const open = usePrismStore((s) => s.addModalOpen);
  const setOpen = usePrismStore((s) => s.setAddModalOpen);
  const addSubscription = usePrismStore((s) => s.addSubscription);
  const updateSubscription = usePrismStore((s) => s.updateSubscription);
  const setSubscriptionHwidOverride = usePrismStore((s) => s.setSubscriptionHwidOverride);
  const refreshSubscription = usePrismStore((s) => s.refreshSubscription);
  const importFromText = usePrismStore((s) => s.importFromText);
  const importFromClipboard = usePrismStore((s) => s.importFromClipboard);
  const { t } = useI18n();
  const isFluid = useAppTheme() === "liquid-fluid";
  const tokens = useMotionTokens();
  const titleId = useId();
  const descId = useId();
  const hwidId = useId();

  const [configType, setConfigType] = useState<ConfigType>("subscription");
  const [name, setName] = useState("");
  const [url, setUrl] = useState("");
  const [hideSettings, setHideSettings] = useState(false);
  const [encrypted, setEncrypted] = useState(false);
  const [allowInsecure, setAllowInsecure] = useState(false);
  const [hwidMode, setHwidMode] = useState<HwidMode>("inherit");
  const [rawText, setRawText] = useState("");
  const [busy, setBusy] = useState(false);
  const [createdSubId, setCreatedSubId] = useState<string | null>(null);

  useEffect(() => {
    if (!open) {
      setCreatedSubId(null);
    }
  }, [open]);

  const trimmedUrl = url.trim();
  const subUrlValid = isValidHttpUrl(trimmedUrl);
  const showSubUrlError = configType === "subscription" && trimmedUrl.length > 0 && !subUrlValid;

  const resetAndClose = () => {
    setName("");
    setUrl("");
    setRawText("");
    setHideSettings(false);
    setEncrypted(false);
    setAllowInsecure(false);
    setHwidMode("inherit");
    setCreatedSubId(null);
    setOpen(false);
  };

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (busy) return;
    setBusy(true);
    let ok = false;
    try {
      if (configType === "subscription") {
        if (!trimmedUrl || !subUrlValid) return;
        const sendHwidOverride = hwidMode === "on" ? true : hwidMode === "off" ? false : null;
        const existingSub = createdSubId
          ? usePrismStore.getState().snapshot?.subscriptions.find((s) => s.id === createdSubId)
          : undefined;

        if (existingSub) {
          const updated = await updateSubscription(
            existingSub.id,
            name.trim() || existingSub.name,
            trimmedUrl,
            existingSub.enabled,
            { hideSettings, encrypted, allowInsecure },
          );
          if (!updated) return;
          const hwidOk = await setSubscriptionHwidOverride(existingSub.id, sendHwidOverride);
          if (!hwidOk) return;
          ok = await refreshSubscription(existingSub.id);
        } else {
          const beforeIds = new Set(
            (usePrismStore.getState().snapshot?.subscriptions ?? []).map((s) => s.id),
          );
          ok = await addSubscription(trimmedUrl, {
            name: name.trim() || undefined,
            hideSettings,
            encrypted,
            allowInsecure,
            sendHwidOverride,
          });
          if (!ok) {
            const created = (usePrismStore.getState().snapshot?.subscriptions ?? []).find(
              (s) => !beforeIds.has(s.id) && s.url === trimmedUrl,
            );
            if (created) {
              setCreatedSubId(created.id);
            }
          }
        }
      } else {
        if (!rawText.trim()) return;
        ok = await importFromText(rawText.trim());
      }
    } finally {
      setBusy(false);
    }
    if (ok) {
      resetAndClose();
    }
  };

  return (
    <ModalDialog
      open={open}
      onClose={() => setOpen(false)}
      asForm
      onSubmit={handleSubmit}
      ariaLabelledBy={titleId}
      ariaDescribedBy={descId}
      maxWidthClass="max-w-[34rem]"
      panelClassName="gap-4"
    >
      <div className="flex items-start justify-between gap-3">
        <div>
          <h2 id={titleId} className="m3-title-large text-ink">
            {t.addModal.title}
          </h2>
          <p id={descId} className="mt-1 text-[0.75rem] text-ink-2">
            {t.addModal.subtitle}
          </p>
        </div>
        <button
          type="button"
          onClick={() => setOpen(false)}
          aria-label={t.common.close}
          className="hit-target flex items-center justify-center rounded-full text-ink-2 hover:bg-surface-hover hover:text-ink"
        >
          <X className="h-4 w-4" />
        </button>
      </div>

      <div className="flex flex-col gap-1.5">
        <span className="m3-label-medium text-ink-2">{t.addModal.typeLabel}</span>
        <div className="m3-connected-group w-full" role="radiogroup" aria-label={t.addModal.typeLabel}>
          {(
            [
              { value: "subscription", label: t.addModal.typeSub },
              { value: "uri", label: t.addModal.typeUri },
              { value: "raw", label: t.addModal.typeRaw },
            ] as const
          ).map((opt) => {
            const active = configType === opt.value;
            return (
              <button
                key={opt.value}
                type="button"
                role="radio"
                aria-checked={active}
                onClick={() => {
                  setConfigType(opt.value);
                  setCreatedSubId(null);
                }}
                className={`m3-connected-btn m3-connected-btn-pill h-10 text-[0.75rem] font-medium ${
                  isFluid ? "flex-auto px-3.5 whitespace-nowrap" : "flex-1 px-3"
                } ${
                  active ? "m3-connected-btn-pill-active" : ""
                }`}
              >
                {active && (
                  <motion.span
                    layoutId="add-config-type-pill"
                    transition={tokens.spatialFast}
                    className="m3-connected-btn-thumb"
                  />
                )}
                <span className="relative z-10 block truncate">{opt.label}</span>
              </button>
            );
          })}
        </div>
      </div>

      {configType === "subscription" ? (
        <div className="flex flex-col gap-3">
          <label className="flex flex-col gap-1.5">
            <span className="text-[0.6875rem] font-medium text-ink-2">{t.addModal.subName}</span>
            <input
              value={name}
              onChange={(e) => setName(e.target.value)}
              placeholder={t.addModal.subNamePlaceholder}
              className="content-input h-11 px-3.5 text-[0.8125rem] placeholder:text-ink-3"
            />
          </label>

          <label className="flex flex-col gap-1.5">
            <span className="text-[0.6875rem] font-medium text-ink-2">{t.addModal.subUrl}</span>
            <input
              data-autofocus
              required
              value={url}
              onChange={(e) => setUrl(e.target.value)}
              placeholder="https://example.com/sub/…"
              aria-invalid={showSubUrlError}
              className={`content-input h-11 px-3.5 font-mono text-[0.75rem] placeholder:text-ink-3 ${
                showSubUrlError ? "!border-[var(--sem-red-fg)]" : ""
              }`}
            />
            {showSubUrlError && (
              <span className="text-[0.6875rem] text-[var(--sem-red-fg)]">
                {t.errors.invalidSubUrl}
              </span>
            )}
          </label>

          <div className="content-pane flex flex-col gap-1.5 p-2.5">
            <PrismSwitchRow
              compact
              label={t.addModal.hideSettings}
              hint={t.addModal.hideSettingsHint}
              checked={hideSettings}
              onChange={setHideSettings}
            />
            <PrismSwitchRow
              compact
              label={t.addModal.encrypted}
              hint={t.addModal.encryptedHint}
              checked={encrypted}
              onChange={setEncrypted}
            />
            <PrismSwitchRow
              compact
              label={t.addModal.allowInsecure}
              hint={t.addModal.allowInsecureHint}
              checked={allowInsecure}
              onChange={setAllowInsecure}
            />
            <div className="mt-1 flex flex-wrap items-center justify-between gap-3 border-t border-line-subtle px-2 pt-2.5">
              <label htmlFor={hwidId} className="text-[0.75rem] font-medium text-ink">
                {t.addModal.hwidMode}
              </label>
              <PrismSelect<HwidMode>
                id={hwidId}
                compact
                value={hwidMode}
                onChange={setHwidMode}
                ariaLabel={t.addModal.hwidMode}
                className="w-56 max-w-full"
                options={[
                  { value: "inherit", label: t.addModal.hwidModeInherit },
                  { value: "on", label: t.addModal.hwidModeOn },
                  { value: "off", label: t.addModal.hwidModeOff },
                ]}
              />
            </div>
          </div>
        </div>
      ) : (
        <textarea
          data-autofocus
          value={rawText}
          onChange={(e) => setRawText(e.target.value)}
          spellCheck={false}
          aria-label={t.addModal.typeLabel}
          placeholder={
            configType === "uri"
              ? "vless://…  hysteria2://…  trojan://…  wg://…  amneziawg://…  Base64"
              : "Xray JSON / [Interface] WireGuard INI / Happ routing JSON"
          }
          className="content-input selectable h-44 w-full resize-none p-3.5 font-mono text-[0.75rem] placeholder:text-ink-3"
        />
      )}

      <div className="flex flex-wrap items-center justify-between gap-2 pt-1">
        <button
          type="button"
          disabled={busy}
          onClick={async () => {
            setBusy(true);
            let ok = false;
            try {
              ok = await importFromClipboard();
            } finally {
              setBusy(false);
            }
            if (ok) resetAndClose();
          }}
          className={`btn-secondary inline-flex items-center gap-2 rounded-full px-4 text-[0.75rem] font-medium disabled:opacity-50 ${
            isFluid ? "h-10" : "h-11"
          }`}
        >
          <ClipboardPaste className="h-4 w-4" />
          {t.addModal.fromClipboard}
        </button>

        <div className="flex items-center gap-2">
          <button
            type="button"
            onClick={() => setOpen(false)}
            className="btn-text h-10 rounded-full px-4 text-[0.8125rem] font-semibold"
          >
            {t.addModal.cancel}
          </button>
          <button
            type="submit"
            disabled={busy || (configType === "subscription" ? !subUrlValid : !rawText.trim())}
            className="btn-filled-primary inline-flex h-10 items-center gap-2 rounded-full px-5 text-[0.8125rem] font-semibold"
          >
            {busy && <ExpressiveLoader size={16} />}
            {t.addModal.add}
          </button>
        </div>
      </div>
    </ModalDialog>
  );
}
