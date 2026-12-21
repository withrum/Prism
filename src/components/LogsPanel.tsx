import { useEffect, useState } from "react";
import { writeText } from "@tauri-apps/plugin-clipboard-manager";
import { Copy, RefreshCw, Trash2 } from "lucide-react";
import { formatTime } from "../lib/format";
import { api } from "../lib/tauri";
import { usePrismStore } from "../store/usePrismStore";
import type { GeneratedConfigPreview } from "../types/prism";

const LEVELS = ["all", "info", "warn", "error", "debug"] as const;

export function LogsPanel() {
  const logs = usePrismStore((s) => s.logs);
  const clearLogs = usePrismStore((s) => s.clearLogs);
  const snapshot = usePrismStore((s) => s.snapshot);
  const pushToast = usePrismStore((s) => s.pushToast);

  const [level, setLevel] = useState<(typeof LEVELS)[number]>("all");
  const [config, setConfig] = useState<GeneratedConfigPreview | null>(null);
  const [cfgError, setCfgError] = useState<string | null>(null);

  const loadConfig = async () => {
    try {
      const p = await api.previewCoreConfig(null);
      setConfig(p);
      setCfgError(null);
    } catch (e) {
      setConfig(null);
      setCfgError(String(e));
    }
  };

  useEffect(() => {
    loadConfig();
  }, [
    snapshot?.settings.active_server_id,
    snapshot?.settings.core_backend,
    snapshot?.settings.transport_mode,
    snapshot?.settings.routing_enabled,
    snapshot?.settings.active_routing_id,
    snapshot?.settings.log_level,
    snapshot?.servers.length,
  ]);

  const filtered = level === "all" ? logs : logs.filter((l) => l.level === level);

  const copyLogs = async () => {
    const text = filtered.map((l) => `[${formatTime(l.timestamp_ms)}] [${l.source}] [${l.level}] ${l.message}`).join("\n");
    await writeText(text);
    pushToast("success", "Logs copied");
  };

  const copyConfig = async () => {
    if (!config) return;
    await writeText(config.primary_config);
    pushToast("success", "Config copied");
  };

  return (
    <div className="grid min-h-0 flex-1 grid-cols-1 gap-4 lg:grid-cols-2">
      <section className="content-card flex min-h-0 flex-col gap-3 p-4">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <h2 className="text-[14px] font-semibold text-ink">Core Logs</h2>
          <div className="flex items-center gap-1">
            {LEVELS.map((lv) => (
              <button
                key={lv}
                onClick={() => setLevel(lv)}
                className={`rounded-full px-2.5 py-1 text-[11px] font-medium capitalize transition-colors ${
                  level === lv ? "bg-white/[0.14] text-ink" : "text-ink-2 hover:bg-white/[0.06]"
                }`}
              >
                {lv}
              </button>
            ))}
            <button
              onClick={copyLogs}
              aria-label="Copy logs"
              className="hit-target flex items-center justify-center rounded-full text-ink-2 hover:bg-white/[0.08] hover:text-ink"
            >
              <Copy className="h-3.5 w-3.5" />
            </button>
            <button
              onClick={clearLogs}
              aria-label="Clear logs"
              className="hit-target flex items-center justify-center rounded-full text-ink-2 hover:bg-[#FF453A]/15 hover:text-[#FF453A]"
            >
              <Trash2 className="h-3.5 w-3.5" />
            </button>
          </div>
        </div>

        <div className="content-pane selectable flex min-h-0 flex-1 flex-col gap-1 overflow-y-auto p-3.5 font-mono text-[11px]">
          {filtered.length === 0 ? (
            <span className="text-ink-3">No log entries yet. Core stdout/stderr streams here live when connecting.</span>
          ) : (
            filtered.map((l, i) => (
              <div key={`${l.timestamp_ms}-${i}`} className="flex gap-2 leading-relaxed">
                <span className="shrink-0 text-ink-3">{formatTime(l.timestamp_ms)}</span>
                <span
                  className="shrink-0 uppercase"
                  style={{
                    color:
                      l.level === "error"
                        ? "#FF453A"
                        : l.level === "warn"
                          ? "#FF9F0A"
                          : l.level === "debug"
                            ? "rgba(235,235,245,0.45)"
                            : "#64D2FF",
                  }}
                >
                  [{l.source}]
                </span>
                <span className="break-all text-ink">{l.message}</span>
              </div>
            ))
          )}
        </div>
      </section>

      <section className="content-card flex min-h-0 flex-col gap-3 p-4">
        <div className="flex items-center justify-between gap-2">
          <div className="flex items-center gap-2">
            <h2 className="text-[14px] font-semibold text-ink">Generated Config</h2>
            {config && (
              <span className="rounded-[6px] bg-white/[0.07] px-2 py-0.5 font-mono text-[11px] text-ink-2">
                {config.primary_name}
              </span>
            )}
          </div>
          <div className="flex items-center gap-1">
            <button
              onClick={loadConfig}
              aria-label="Refresh config preview"
              className="hit-target flex items-center justify-center rounded-full text-ink-2 hover:bg-white/[0.08] hover:text-ink"
            >
              <RefreshCw className="h-3.5 w-3.5" />
            </button>
            <button
              onClick={copyConfig}
              disabled={!config}
              aria-label="Copy config"
              className="hit-target flex items-center justify-center rounded-full text-ink-2 hover:bg-white/[0.08] hover:text-ink disabled:opacity-40"
            >
              <Copy className="h-3.5 w-3.5" />
            </button>
          </div>
        </div>

        {config && config.warnings.length > 0 && (
          <div className="flex flex-col gap-1 rounded-[10px] border border-[#FF9F0A]/35 bg-[#FF9F0A]/12 px-3 py-2 text-[11px] text-[#FFD08A]">
            {config.warnings.map((w, i) => (
              <span key={i}>{w}</span>
            ))}
          </div>
        )}

        <pre className="content-pane selectable min-h-0 flex-1 overflow-auto p-3.5 font-mono text-[11px] leading-relaxed text-ink">
          {cfgError
            ? cfgError
            : config
              ? config.secondary_config
                ? `# ${config.primary_name}\n${config.primary_config}\n\n# Paired ${config.secondary_name}\n${config.secondary_config}`
                : config.primary_config
              : "Loading…"}
        </pre>
      </section>
    </div>
  );
}
