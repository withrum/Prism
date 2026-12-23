import { useId, useState } from "react";
import { ClipboardPaste, X } from "lucide-react";
import { useI18n } from "../i18n";
import { usePrismStore } from "../store/usePrismStore";
import { ExpressiveLoader } from "./ui/ExpressiveShape";
import { ModalDialog } from "./ui/ModalDialog";
import { PrismSelect } from "./ui/PrismSelect";

type ConfigType = "subscription" | "uri" | "raw";
type HwidMode = "inherit" | "on" | "off";

export function AddConfigModal() {
  const open = usePrismStore((s) => s.addModalOpen);
  const setOpen = usePrismStore((s) => s.setAddModalOpen);
  const addSubscription = usePrismStore((s) => s.addSubscription);
  const importFromText = usePrismStore((s) => s.importFromText);
  const importFromClipboard = usePrismStore((s) => s.importFromClipboard);
  const { t } = useI18n();
  const titleId = useId();
  const descId = useId();
  const typeId = useId();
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

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    setBusy(true);
    let ok = false;
    if (configType === "subscription") {
      if (!url.trim()) {
        setBusy(false);
        return;
      }
      ok = await addSubscription(url.trim(), {
        name: name.trim() || undefined,
        hideSettings,
        encrypted,
        allowInsecure,
        sendHwidOverride: hwidMode === "on" ? true : hwidMode === "off" ? false : null,
      });
    } else {
      if (!rawText.trim()) {
        setBusy(false);
        return;
      }
      ok = await importFromText(rawText.trim());
    }
    setBusy(false);
    if (ok) {
      setName("");
      setUrl("");
      setRawText("");
      setHideSettings(false);
      setEncrypted(false);
      setAllowInsecure(false);
      setHwidMode("inherit");
      setOpen(false);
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
          <h2 id={titleId} className="text-[0.9375rem] font-semibold text-ink">
            {t.addModal.title}
          </h2>
          <p id={descId} className="mt-0.5 text-[0.6875rem] text-ink-2">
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
        <label htmlFor={typeId} className="text-[0.6875rem] font-medium text-ink-2">
          {t.addModal.typeLabel}
        </label>
        <PrismSelect<ConfigType>
          id={typeId}
          value={configType}
          onChange={setConfigType}
          ariaLabel={t.addModal.typeLabel}
          options={[
            { value: "subscription", label: t.addModal.typeSub },
            { value: "uri", label: t.addModal.typeUri },
            { value: "raw", label: t.addModal.typeRaw },
          ]}
        />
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
              className="content-input h-11 px-3.5 font-mono text-[0.75rem] placeholder:text-ink-3"
            />
          </label>

          <div className="content-pane flex flex-col gap-1.5 p-2.5">
            <ToggleRow
              label={t.addModal.hideSettings}
              hint={t.addModal.hideSettingsHint}
              checked={hideSettings}
              onChange={setHideSettings}
            />
            <ToggleRow
              label={t.addModal.encrypted}
              hint={t.addModal.encryptedHint}
              checked={encrypted}
              onChange={setEncrypted}
            />
            <ToggleRow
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
          onClick={async () => {
            await importFromClipboard();
            setOpen(false);
          }}
          className="btn-secondary inline-flex h-11 items-center gap-2 rounded-full px-4 text-[0.75rem] font-medium"
        >
          <ClipboardPaste className="h-4 w-4" />
          {t.addModal.fromClipboard}
        </button>

        <div className="flex items-center gap-2">
          <button
            type="button"
            onClick={() => setOpen(false)}
            className="btn-secondary h-11 rounded-full px-4 text-[0.75rem] font-medium text-ink-2 hover:text-ink"
          >
            {t.addModal.cancel}
          </button>
          <button
            type="submit"
            disabled={busy || (configType === "subscription" ? !url.trim() : !rawText.trim())}
            className="btn-tonal-primary inline-flex h-11 items-center gap-2 rounded-full px-5 text-[0.75rem] font-semibold"
          >
            {busy && <ExpressiveLoader size={16} />}
            {t.addModal.add}
          </button>
        </div>
      </div>
    </ModalDialog>
  );
}

function ToggleRow({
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
