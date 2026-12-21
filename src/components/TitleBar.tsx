import { getCurrentWindow } from "@tauri-apps/api/window";
import { ClipboardPaste, Eye, EyeOff, Minus, Square, X } from "lucide-react";
import { motion } from "framer-motion";
import { usePrismStore } from "../store/usePrismStore";

export function TitleBar() {
  const snapshot = usePrismStore((s) => s.snapshot);
  const updateSettings = usePrismStore((s) => s.updateSettings);
  const importFromClipboard = usePrismStore((s) => s.importFromClipboard);

  const privacy = snapshot?.settings.privacy_mode ?? false;
  const status = snapshot?.connection.status ?? "disconnected";

  const statusMeta =
    status === "connected"
      ? { color: "#30D158", label: "Connected" }
      : status === "connecting"
        ? { color: "#FF9F0A", label: "Connecting" }
        : status === "error"
          ? { color: "#FF453A", label: "Error" }
          : { color: "rgba(235,235,245,0.4)", label: "Disconnected" };

  const win = () => getCurrentWindow();

  return (
    <header
      data-tauri-drag-region
      className="flex h-[48px] shrink-0 items-center justify-between border-b border-white/[0.07] px-3 select-none"
    >
      <div data-tauri-drag-region className="flex items-center gap-2.5 pl-1">
        <div
          data-tauri-drag-region
          className="flex h-7 w-7 items-center justify-center rounded-[8px] border border-white/15 bg-white/[0.09]"
        >
          <svg width="16" height="16" viewBox="0 0 24 24" fill="none" aria-hidden="true">
            <path d="M12 3L3.5 19H20.5L12 3Z" stroke="#F5F5F7" strokeWidth="1.75" strokeLinejoin="round" />
            <path d="M14.5 11.5L21 13.5" stroke="#64D2FF" strokeWidth="1.75" strokeLinecap="round" />
            <path d="M15.8 14L21 16.8" stroke="#0A84FF" strokeWidth="1.75" strokeLinecap="round" />
          </svg>
        </div>
        <span data-tauri-drag-region className="text-[13px] font-semibold tracking-tight text-ink">
          Prism
        </span>
        <div className="flex items-center gap-1.5 rounded-full border border-white/10 bg-white/[0.05] px-2.5 py-0.5">
          <span className="h-1.5 w-1.5 rounded-full" style={{ backgroundColor: statusMeta.color }} />
          <span className="text-[11px] font-medium text-ink-2">{statusMeta.label}</span>
        </div>
      </div>

      <div className="flex items-center gap-0.5">
        <motion.button
          whileTap={{ scale: 0.95 }}
          onClick={() => updateSettings({ privacy_mode: !privacy })}
          title={privacy ? "Show sensitive info" : "Hide sensitive info"}
          aria-label="Toggle privacy mode"
          className={`hit-target flex items-center justify-center rounded-full transition-colors ${
            privacy ? "bg-[#64D2FF]/15 text-[#64D2FF]" : "text-ink-2 hover:bg-white/[0.08] hover:text-ink"
          }`}
        >
          {privacy ? <EyeOff className="h-4 w-4" strokeWidth={1.85} /> : <Eye className="h-4 w-4" strokeWidth={1.85} />}
        </motion.button>
        <motion.button
          whileTap={{ scale: 0.95 }}
          onClick={importFromClipboard}
          title="Import from clipboard"
          aria-label="Import from clipboard"
          className="hit-target flex items-center justify-center rounded-full text-ink-2 transition-colors hover:bg-white/[0.08] hover:text-ink"
        >
          <ClipboardPaste className="h-4 w-4" strokeWidth={1.85} />
        </motion.button>

        <div className="mx-1 h-4 w-px bg-white/10" />

        <motion.button
          whileTap={{ scale: 0.95 }}
          onClick={() => win().minimize()}
          aria-label="Minimize window"
          className="hit-target flex items-center justify-center rounded-full text-ink-2 transition-colors hover:bg-white/[0.08] hover:text-ink"
        >
          <Minus className="h-4 w-4" strokeWidth={1.85} />
        </motion.button>
        <motion.button
          whileTap={{ scale: 0.95 }}
          onClick={() => win().toggleMaximize()}
          aria-label="Toggle maximize window"
          className="hit-target flex items-center justify-center rounded-full text-ink-2 transition-colors hover:bg-white/[0.08] hover:text-ink"
        >
          <Square className="h-3.5 w-3.5" strokeWidth={1.85} />
        </motion.button>
        <motion.button
          whileTap={{ scale: 0.95 }}
          onClick={() => win().close()}
          aria-label="Close window"
          className="hit-target flex items-center justify-center rounded-full text-ink-2 transition-colors hover:bg-[#FF453A]/20 hover:text-[#FF453A]"
        >
          <X className="h-4 w-4" strokeWidth={1.85} />
        </motion.button>
      </div>
    </header>
  );
}
