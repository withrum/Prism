import { useEffect, useState } from "react";
import { AnimatePresence, motion } from "framer-motion";
import { ClipboardPaste, Loader2, X } from "lucide-react";
import { usePrismStore } from "../store/usePrismStore";

type ConfigType = "subscription" | "uri" | "raw";

export function AddConfigModal() {
  const open = usePrismStore((s) => s.addModalOpen);
  const setOpen = usePrismStore((s) => s.setAddModalOpen);
  const addSubscription = usePrismStore((s) => s.addSubscription);
  const importFromText = usePrismStore((s) => s.importFromText);
  const importFromClipboard = usePrismStore((s) => s.importFromClipboard);

  const [configType, setConfigType] = useState<ConfigType>("subscription");
  const [name, setName] = useState("");
  const [url, setUrl] = useState("");
  const [hideSettings, setHideSettings] = useState(false);
  const [encrypted, setEncrypted] = useState(false);
  const [allowInsecure, setAllowInsecure] = useState(false);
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
          transition={{ duration: 0.15 }}
          onClick={() => setOpen(false)}
          className="fixed inset-0 z-50 flex items-center justify-center bg-black/65 p-6"
        >
          <motion.form
            onSubmit={handleSubmit}
            initial={{ opacity: 0, scale: 0.96, y: 8 }}
            animate={{ opacity: 1, scale: 1, y: 0 }}
            exit={{ opacity: 0, scale: 0.96, y: 8 }}
            transition={{ type: "spring", stiffness: 380, damping: 30 }}
            onClick={(e) => e.stopPropagation()}
            className="glass-regular flex w-full max-w-[540px] flex-col gap-4 rounded-[20px] p-5"
          >
            <div className="flex items-start justify-between gap-3">
              <div>
                <h2 className="text-[15px] font-semibold text-ink">Add Configuration</h2>
                <p className="mt-0.5 text-[11px] text-ink-2">
                  Import a real subscription URL, server link, WireGuard/AWG config, or Happ routing JSON.
                </p>
              </div>
              <button
                type="button"
                onClick={() => setOpen(false)}
                aria-label="Close modal"
                className="hit-target flex items-center justify-center rounded-full text-ink-2 hover:bg-white/[0.1] hover:text-ink"
              >
                <X className="h-4 w-4" />
              </button>
            </div>

            {/* Type dropdown */}
            <label className="flex flex-col gap-1.5">
              <span className="text-[11px] font-medium text-ink-2">Configuration Type</span>
              <select
                value={configType}
                onChange={(e) => setConfigType(e.target.value as ConfigType)}
                className="content-input h-[44px] px-3 text-[13px]"
              >
                <option value="subscription">Subscription (URL)</option>
                <option value="uri">Single URI / Multi-Link (Base64 or Plain)</option>
                <option value="raw">Raw JSON / WireGuard / AmneziaWG INI</option>
              </select>
            </label>

            {configType === "subscription" ? (
              <div className="flex flex-col gap-3">
                <label className="flex flex-col gap-1.5">
                  <span className="text-[11px] font-medium text-ink-2">Subscription Name</span>
                  <input
                    value={name}
                    onChange={(e) => setName(e.target.value)}
                    placeholder="Optional (auto-filled from profile-title)"
                    className="content-input h-[44px] px-3.5 text-[13px] placeholder:text-ink-3"
                  />
                </label>

                <label className="flex flex-col gap-1.5">
                  <span className="text-[11px] font-medium text-ink-2">Subscription URL</span>
                  <input
                    autoFocus
                    required
                    value={url}
                    onChange={(e) => setUrl(e.target.value)}
                    placeholder="https://example.com/sub/…"
                    className="content-input h-[44px] px-3.5 font-mono text-[12px] placeholder:text-ink-3"
                  />
                </label>

                <div className="flex flex-col gap-2 rounded-[12px] border border-white/[0.08] bg-[#16171E]/95 p-3">
                  <ToggleRow
                    label="Hide server settings"
                    hint="Keep servers in this subscription read-only"
                    checked={hideSettings}
                    onChange={setHideSettings}
                  />
                  <ToggleRow
                    label="Encrypted subscription"
                    hint="Mark subscription as encrypted profile"
                    checked={encrypted}
                    onChange={setEncrypted}
                  />
                  <ToggleRow
                    label="Allow insecure connection"
                    hint="Skip TLS certificate verification when fetching this URL"
                    checked={allowInsecure}
                    onChange={setAllowInsecure}
                  />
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
                    ? "vless://…  hysteria2://…  trojan://…  wg://…  amneziawg://…  or Base64 list"
                    : "[Interface] / [Peer] WireGuard/AmneziaWG config or Happ routing JSON"
                }
                className="content-input selectable h-[170px] w-full resize-none p-3.5 font-mono text-[12px] placeholder:text-ink-3"
              />
            )}

            <div className="flex items-center justify-between gap-2 pt-1">
              <button
                type="button"
                onClick={async () => {
                  await importFromClipboard();
                  setOpen(false);
                }}
                className="inline-flex h-[44px] items-center gap-2 rounded-full border border-white/12 bg-white/[0.07] px-4 text-[12px] font-medium text-ink hover:bg-white/[0.12]"
              >
                <ClipboardPaste className="h-4 w-4" />
                From Clipboard
              </button>

              <div className="flex items-center gap-2">
                <button
                  type="button"
                  onClick={() => setOpen(false)}
                  className="h-[44px] rounded-full border border-white/10 bg-white/[0.05] px-4 text-[12px] font-medium text-ink-2 hover:bg-white/[0.1] hover:text-ink"
                >
                  Cancel
                </button>
                <button
                  type="submit"
                  disabled={busy || (configType === "subscription" ? !url.trim() : !rawText.trim())}
                  className="inline-flex h-[44px] items-center gap-2 rounded-full border border-[#0A84FF]/55 bg-[#0A84FF]/30 px-5 text-[12px] font-semibold text-ink hover:bg-[#0A84FF]/42 disabled:opacity-45"
                >
                  {busy && <Loader2 className="h-4 w-4 animate-spin" />}
                  Add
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
      className="flex min-h-[40px] w-full items-center justify-between gap-3 rounded-[8px] px-2 py-1 text-left hover:bg-white/[0.04]"
    >
      <div className="flex flex-col">
        <span className="text-[12px] font-medium text-ink">{label}</span>
        <span className="text-[11px] text-ink-3">{hint}</span>
      </div>
      <span
        className={`flex h-6 w-11 shrink-0 items-center rounded-full p-0.5 transition-colors ${
          checked ? "bg-[#0A84FF]" : "bg-white/[0.14]"
        }`}
      >
        <span
          className={`h-5 w-5 rounded-full bg-white transition-transform ${
            checked ? "translate-x-5" : "translate-x-0"
          }`}
        />
      </span>
    </button>
  );
}
