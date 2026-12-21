import { useEffect, useState } from "react";
import { writeText } from "@tauri-apps/plugin-clipboard-manager";
import { motion } from "framer-motion";
import { Copy, Info, RefreshCw, Trash2 } from "lucide-react";
import { useI18n } from "../i18n";
import { formatTime } from "../lib/format";
import { useMotionTokens } from "../lib/motion";
import { api } from "../lib/tauri";
import { usePrismStore } from "../store/usePrismStore";
import type { GeneratedConfigPreview } from "../types/prism";

const LEVELS = ["all", "info", "warn", "error", "debug"] as const;

export function LogsPanel() {
  const logs = usePrismStore((s) => s.logs);
  const clearLogs = usePrismStore((s) => s.clearLogs);
  const snapshot = usePrismStore((s) => s.snapshot);
  const pushToast = usePrismStore((s) => s.pushToast);
  const { t } = useI18n();
  const tokens = useMotionTokens();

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
    void loadConfig();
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
    const text = filtered
      .map((l) => `[${formatTime(l.timestamp_ms)}] [${l.source}] [${l.level}] ${l.message}`)
      .join("\n");
    await writeText(text);
    pushToast("success", t.logs.logsCopied);
  };

  const copyConfig = async () => {
    if (!config) return;
    await writeText(config.primary_config);
    pushToast("success", t.logs.configCopied);
  };

  return (
    <div className="grid h-full min-h-0 flex-1 grid-cols-1 gap-4 lg:grid-cols-2 lg:grid-rows-[minmax(0,1fr)]">
      <section className="content-card flex h-full min-h-0 min-w-0 flex-col gap-3 p-4">
        <div className="flex shrink-0 flex-wrap items-center justify-between gap-2">
          <h2 className="text-[0.875rem] font-semibold text-ink">{t.logs.coreLogs}</h2>
          <div className="flex flex-wrap items-center gap-1.5">
            <div className="m3-connected-group">
              {LEVELS.map((lv) => {
                const active = level === lv;
                return (
                  <button
                    key={lv}
                    onClick={() => setLevel(lv)}
                    className={`m3-connected-btn m3-connected-btn-pill px-2.5 py-1 text-[0.6875rem] font-medium capitalize ${
                      active ? "m3-connected-btn-pill-active" : ""
                    }`}
                  >
                    {active && (
                      <motion.span
                        layoutId="logs-level-pill"
                        transition={tokens.spatialFast}
                        className="m3-connected-btn-thumb"
                      />
                    )}
                    <span className="relative z-10">{lv === "all" ? t.logs.all : lv}</span>
                  </button>
                );
              })}
            </div>
            <button
              onClick={copyLogs}
              title={t.logs.copy}
              aria-label={t.logs.copy}
              className="hit-target flex items-center justify-center rounded-full text-ink-2 hover:bg-surface-hover hover:text-ink"
            >
              <Copy className="h-3.5 w-3.5" />
            </button>
            <button
              onClick={clearLogs}
              title={t.logs.clear}
              aria-label={t.logs.clear}
              className="hit-target flex items-center justify-center rounded-full text-ink-2 hover:bg-[var(--sem-red-soft)] hover:text-[var(--sem-red-fg)]"
            >
              <Trash2 className="h-3.5 w-3.5" />
            </button>
          </div>
        </div>

        <div className="content-pane selectable flex min-h-0 flex-1 flex-col gap-1 overflow-y-auto p-3.5 font-mono text-[0.6875rem]">
          {filtered.length === 0 ? (
            <span className="text-ink-3">{t.logs.empty}</span>
          ) : (
            filtered.map((l, i) => (
              <div key={`${l.timestamp_ms}-${i}`} className="flex gap-2 leading-relaxed">
                <span className="shrink-0 tabular-nums text-ink-3">{formatTime(l.timestamp_ms)}</span>
                <span
                  className="shrink-0 uppercase"
                  style={{
                    color:
                      l.level === "error"
                        ? "var(--sem-red-fg)"
                        : l.level === "warn"
                          ? "var(--sem-orange-fg)"
                          : l.level === "debug"
                            ? "var(--text-tertiary)"
                            : "var(--accent-2)",
                  }}
                >
                  [{l.source}]
                </span>
                <span className="break-words text-ink [overflow-wrap:anywhere]">{l.message}</span>
              </div>
            ))
          )}
        </div>
      </section>

      <section className="content-card flex h-full min-h-0 min-w-0 flex-col gap-3 p-4">
        <div className="flex shrink-0 items-center justify-between gap-2">
          <div className="flex min-w-0 items-center gap-2">
            <h2 className="truncate text-[0.875rem] font-semibold text-ink">{t.logs.generatedConfig}</h2>
            {config && (
              <span className="shrink-0 rounded-tag bg-surface-subtle px-2 py-0.5 font-mono text-[0.6875rem] text-ink-2">
                {config.primary_name}
              </span>
            )}
          </div>
          <div className="flex shrink-0 items-center gap-1">
            <button
              onClick={loadConfig}
              title={t.logs.refresh}
              aria-label={t.logs.refresh}
              className="hit-target flex items-center justify-center rounded-full text-ink-2 hover:bg-surface-hover hover:text-ink"
            >
              <RefreshCw className="h-3.5 w-3.5" />
            </button>
            <button
              onClick={copyConfig}
              disabled={!config}
              title={t.logs.copy}
              aria-label={t.logs.copy}
              className="hit-target flex items-center justify-center rounded-full text-ink-2 hover:bg-surface-hover hover:text-ink disabled:opacity-40"
            >
              <Copy className="h-3.5 w-3.5" />
            </button>
          </div>
        </div>

        {config?.auto_fallback_reason && (
          <div className="badge-info flex shrink-0 items-start gap-2 rounded-field px-3 py-2 text-[0.6875rem]">
            <Info className="mt-0.5 h-3.5 w-3.5 shrink-0" />
            <span className="break-words">{config.auto_fallback_reason}</span>
          </div>
        )}

        {config && config.warnings.length > 0 && (
          <div className="badge-warn flex shrink-0 flex-col gap-1 rounded-field px-3 py-2 text-[0.6875rem]">
            {config.warnings.map((w, i) => (
              <span key={i} className="break-words">
                {w}
              </span>
            ))}
          </div>
        )}

        <pre className="content-pane selectable min-h-0 flex-1 overflow-auto p-3.5 font-mono text-[0.6875rem] leading-relaxed">
          {cfgError
            ? cfgError
            : config
              ? config.secondary_config
                ? `# ${config.primary_name}\n${config.primary_config}\n\n# Paired ${config.secondary_name}\n${config.secondary_config}`
                : config.primary_config
              : t.configModal.generating}
        </pre>
      </section>
    </div>
  );
}
