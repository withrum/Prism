import { useEffect, useId, useState } from "react";
import { X } from "lucide-react";
import { useI18n } from "../i18n";
import { usePrismStore } from "../store/usePrismStore";
import { ExpressiveLoader } from "./ui/ExpressiveShape";
import { ModalDialog } from "./ui/ModalDialog";
import { PrismSelect } from "./ui/PrismSelect";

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

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!sub || !url.trim()) return;
    setBusy(true);
    try {
      await updateSubscription(sub.id, name.trim() || sub.name, url.trim(), enabled, {
        hideSettings,
        encrypted,
        allowInsecure,
      });
      const nextHwid = hwidMode === "on" ? true : hwidMode === "off" ? false : null;
      const curHwid = sub.send_hwid_override ?? null;
      if (nextHwid !== curHwid) {
        await setSubscriptionHwidOverride(sub.id, nextHwid);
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
            className="content-input h-11 px-3.5 font-mono text-[0.75rem] placeholder:text-ink-3"
          />
        </label>

        <div className="content-pane flex flex-col gap-1.5 p-2.5">
          <SubToggleRow
            label={t.editSubModal.enabled}
            hint={t.editSubModal.enabledHint}
            checked={enabled}
            onChange={setEnabled}
          />
          <SubToggleRow
            label={t.addModal.hideSettings}
            hint={t.addModal.hideSettingsHint}
            checked={hideSettings}
            onChange={setHideSettings}
          />
          <SubToggleRow
            label={t.addModal.encrypted}
            hint={t.addModal.encryptedHint}
            checked={encrypted}
            onChange={setEncrypted}
          />
          <SubToggleRow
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
          disabled={busy || !url.trim()}
          className="btn-tonal-primary inline-flex h-11 items-center gap-2 rounded-full px-5 text-[0.75rem] font-semibold"
        >
          {busy && <ExpressiveLoader size={16} />}
          {t.editSubModal.save}
        </button>
      </div>
    </ModalDialog>
  );
}

function SubToggleRow({
  label,
  hint,
  checked,
  onChange,
}: {
  label: string;
  hint: string;
  checked: boolean;
  onChange: (v: boolean) => void;
}) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      onClick={() => onChange(!checked)}
      className="flex min-h-10 w-full items-center justify-between gap-3 rounded-lg px-2 py-1 text-left hover:bg-surface-hover"
    >
      <div className="flex flex-col">
        <span className="text-[0.75rem] font-medium text-ink">{label}</span>
        <span className="text-[0.6875rem] text-ink-3">{hint}</span>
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
