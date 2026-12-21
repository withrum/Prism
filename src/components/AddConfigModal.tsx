import { useEffect, useState } from "react";
import { AnimatePresence, motion } from "framer-motion";
import { ClipboardPaste, X } from "lucide-react";
import { useI18n } from "../i18n";
import { usePrismStore } from "../store/usePrismStore";
import { useMotionTokens } from "../lib/motion";
import { ExpressiveLoader } from "./ui/ExpressiveShape";

type ConfigType = "subscription" | "uri" | "raw";

export function AddConfigModal() {
  const open = usePrismStore((s) => s.addModalOpen);
  const setOpen = usePrismStore((s) => s.setAddModalOpen);
  const addSubscription = usePrismStore((s) => s.addSubscription);
  const importFromText = usePrismStore((s) => s.importFromText);
  const importFromClipboard = usePrismStore((s) => s.importFromClipboard);
  const { t } = useI18n();
  const tokens = useMotionTokens();

  const [configType, setConfigType] = useState<ConfigType>("subscription");
  const [name, setName] = useState("");
  const [url, setUrl] = useState("");
  const [hideSettings, setHideSettings] = useState(false);
  const [encrypted, setEncrypted] = useState(false);
  const [allowInsecure, setAllowInsecure] = useState(false);
  const [hwidMode, setHwidMode] = useState<"inherit" | "on" | "off">("inherit");
  const [rawText, setRawText] = useState("");
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    if (!open) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") setOpen(false);
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [open, setOpen]);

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
    <AnimatePresence>
      {open && (
        <motion.div
          initial={{ opacity: 0 }}
          animate={{ opacity: 1 }}
          exit={{ opacity: 0 }}
          transition={tokens.effectsFast}
          onClick={() => setOpen(false)}
          className="modal-scrim fixed inset-0 z-50 flex items-center justify-center p-6"
        >
          <motion.form
            onSubmit={handleSubmit}
            initial={{ opacity: 0, scale: 0.96, y: 8 }}
            animate={{ opacity: 1, scale: 1, y: 0 }}
            exit={{ opacity: 0, scale: 0.96, y: 8 }}
            transition={tokens.spatialSlow}
            onClick={(e) => e.stopPropagation()}
            className="prism-surface-floating flex max-h-[90vh] w-full max-w-[34rem] flex-col gap-4 overflow-y-auto rounded-card p-5"
          >
            <div className="flex items-start justify-between gap-3">
              <div>
                <h2 className="text-[0.9375rem] font-semibold text-ink">{t.addModal.title}</h2>
                <p className="mt-0.5 text-[0.6875rem] text-ink-2">{t.addModal.subtitle}</p>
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

            <label className="flex flex-col gap-1.5">
              <span className="text-[0.6875rem] font-medium text-ink-2">{t.addModal.typeLabel}</span>
              <select
                value={configType}
                onChange={(e) => setConfigType(e.target.value as ConfigType)}
                className="content-input h-11 px-3 text-[0.8125rem]"
              >
                <option value="subscription">{t.addModal.typeSub}</option>
                <option value="uri">{t.addModal.typeUri}</option>
                <option value="raw">{t.addModal.typeRaw}</option>
              </select>
            </label>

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
                    autoFocus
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
                  <label className="mt-1 flex items-center justify-between gap-3 border-t border-line-subtle px-2 pt-2.5">
                    <span className="text-[0.75rem] font-medium text-ink">{t.addModal.hwidMode}</span>
                    <select
                      value={hwidMode}
                      onChange={(e) => setHwidMode(e.target.value as "inherit" | "on" | "off")}
                      className="content-input h-9 px-2.5 text-[0.75rem]"
                    >
                      <option value="inherit">{t.addModal.hwidModeInherit}</option>
                      <option value="on">{t.addModal.hwidModeOn}</option>
                      <option value="off">{t.addModal.hwidModeOff}</option>
                    </select>
                  </label>
                </div>
              </div>
            ) : (
              <textarea
                autoFocus
                value={rawText}
                onChange={(e) => setRawText(e.target.value)}
                spellCheck={false}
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
                className="inline-flex h-11 items-center gap-2 rounded-full border border-line bg-surface-subtle px-4 text-[0.75rem] font-medium text-ink hover:bg-surface-hover"
              >
                <ClipboardPaste className="h-4 w-4" />
                {t.addModal.fromClipboard}
              </button>

              <div className="flex items-center gap-2">
                <button
                  type="button"
                  onClick={() => setOpen(false)}
                  className="h-11 rounded-full border border-line bg-surface-subtle px-4 text-[0.75rem] font-medium text-ink-2 hover:bg-surface-hover hover:text-ink"
                >
                  {t.addModal.cancel}
                </button>
                <button
                  type="submit"
                  disabled={busy || (configType === "subscription" ? !url.trim() : !rawText.trim())}
                  className="inline-flex h-11 items-center gap-2 rounded-full border border-accent-border bg-accent-soft px-5 text-[0.75rem] font-semibold text-ink hover:opacity-90 disabled:opacity-45"
                >
                  {busy && <ExpressiveLoader size={16} />}
                  {t.addModal.add}
                </button>
              </div>
            </div>
          </motion.form>
        </motion.div>
      )}
    </AnimatePresence>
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
      onClick={() => onChange(!checked)}
      className="flex min-h-10 w-full items-center justify-between gap-3 rounded-lg px-2 py-1 text-left hover:bg-surface-hover"
    >
      <div className="flex flex-col">
        <span className="text-[0.75rem] font-medium text-ink">{label}</span>
        <span className="text-[0.6875rem] text-ink-3">{hint}</span>
      </div>
      <span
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
