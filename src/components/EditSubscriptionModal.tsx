import { useEffect, useId, useState } from "react";
import { X } from "lucide-react";
import { useI18n } from "../i18n";
import { isValidHttpUrl } from "../lib/validation";
import { usePrismStore } from "../store/usePrismStore";
import { ExpressiveLoader } from "./ui/ExpressiveShape";
import { ModalDialog } from "./ui/ModalDialog";
import { PrismSelect } from "./ui/PrismSelect";
import { PrismSwitchRow } from "./ui/PrismSwitch";

type HwidMode = "inherit" | "on" | "off";

export function EditSubscriptionModal() {
  const editingId = usePrismStore((s) => s.editingSubscriptionId);
  const setEditingId = usePrismStore((s) => s.setEditingSubscriptionId);
  const sub = usePrismStore((s) =>
    editingId ? s.snapshot?.subscriptions.find((x) => x.id === editingId) ?? null : null,
  );
  const updateSubscription = usePrismStore((s) => s.updateSubscription);
  const setSubscriptionHwidOverride = usePrismStore((s) => s.setSubscriptionHwidOverride);
  const pushToast = usePrismStore((s) => s.pushToast);
  const { t } = useI18n();
  const titleId = useId();
  const descId = useId();
  const hwidId = useId();

  const [name, setName] = useState("");
  const [url, setUrl] = useState("");
  const [enabled, setEnabled] = useState(true);
  const [hideSettings, setHideSettings] = useState(false);
  const [encrypted, setEncrypted] = useState(false);
  const [allowInsecure, setAllowInsecure] = useState(false);
  const [hwidMode, setHwidMode] = useState<HwidMode>("inherit");
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    if (!sub) return;
    setName(sub.name);
    setUrl(sub.url);
    setEnabled(sub.enabled);
    setHideSettings(sub.hide_settings);
    setEncrypted(sub.encrypted);
    setAllowInsecure(sub.allow_insecure);
    setHwidMode(
      sub.send_hwid_override === true
        ? "on"
        : sub.send_hwid_override === false
          ? "off"
          : "inherit",
    );
  }, [sub]);

  const close = () => setEditingId(null);

  const trimmedUrl = url.trim();
  const urlValid = isValidHttpUrl(trimmedUrl);
  const showUrlError = trimmedUrl.length > 0 && !urlValid;

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!sub || !trimmedUrl || !urlValid || busy) return;
    setBusy(true);
    try {
      const ok = await updateSubscription(sub.id, name.trim() || sub.name, trimmedUrl, enabled, {
        hideSettings,
        encrypted,
        allowInsecure,
      });
      if (!ok) return;
      const nextHwid = hwidMode === "on" ? true : hwidMode === "off" ? false : null;
      const curHwid = sub.send_hwid_override ?? null;
      if (nextHwid !== curHwid) {
        const hwidOk = await setSubscriptionHwidOverride(sub.id, nextHwid);
        if (!hwidOk) return;
      }
      pushToast("success", t.editSubModal.subSaved);
      close();
    } finally {
      setBusy(false);
    }
  };

  return (
    <ModalDialog
      open={Boolean(sub)}
      onClose={close}
      asForm
      onSubmit={handleSubmit}
      ariaLabelledBy={titleId}
      ariaDescribedBy={descId}
      maxWidthClass="max-w-[34rem]"
      panelClassName="gap-4"
    >
      <div className="flex items-start justify-between gap-3">
        <div>
          <h2 id={titleId} className="text-[0.9375rem] font-semibold text-ink">
            {t.editSubModal.title}
          </h2>
          <p id={descId} className="mt-0.5 text-[0.6875rem] text-ink-2">
            {t.editSubModal.subtitle}
          </p>
        </div>
        <button
          type="button"
          onClick={close}
          aria-label={t.common.close}
          className="hit-target flex items-center justify-center rounded-full text-ink-2 hover:bg-surface-hover hover:text-ink"
        >
          <X className="h-4 w-4" />
        </button>
      </div>

      <div className="flex flex-col gap-3">
        <label className="flex flex-col gap-1.5">
          <span className="text-[0.6875rem] font-medium text-ink-2">{t.addModal.subName}</span>
          <input
            data-autofocus
            value={name}
            onChange={(e) => setName(e.target.value)}
            placeholder={t.addModal.subNamePlaceholder}
            className="content-input h-11 px-3.5 text-[0.8125rem] placeholder:text-ink-3"
          />
        </label>

        <label className="flex flex-col gap-1.5">
          <span className="text-[0.6875rem] font-medium text-ink-2">{t.addModal.subUrl}</span>
          <input
            required
            value={url}
            onChange={(e) => setUrl(e.target.value)}
            placeholder="https://example.com/sub/…"
            aria-invalid={showUrlError}
            className={`content-input h-11 px-3.5 font-mono text-[0.75rem] placeholder:text-ink-3 ${
              showUrlError ? "!border-[var(--sem-red-fg)]" : ""
            }`}
          />
          {showUrlError && (
            <span className="text-[0.6875rem] text-[var(--sem-red-fg)]">
              {t.errors.invalidSubUrl}
            </span>
          )}
        </label>

        <div className="content-pane flex flex-col gap-1.5 p-2.5">
          <PrismSwitchRow
            compact
            label={t.editSubModal.enabled}
            hint={t.editSubModal.enabledHint}
            checked={enabled}
            onChange={setEnabled}
          />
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

      <div className="flex justify-end gap-2 pt-1">
        <button
          type="button"
          onClick={close}
          className="btn-secondary h-11 rounded-full px-4 text-[0.75rem] font-medium text-ink-2 hover:text-ink"
        >
          {t.addModal.cancel}
        </button>
        <button
          type="submit"
          disabled={busy || !urlValid}
          className="btn-tonal-primary inline-flex h-11 items-center gap-2 rounded-full px-5 text-[0.75rem] font-semibold"
        >
          {busy && <ExpressiveLoader size={16} />}
          {t.editSubModal.save}
        </button>
      </div>
    </ModalDialog>
  );
}
