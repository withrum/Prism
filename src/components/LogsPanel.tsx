import { useEffect, useMemo, useRef, useState } from "react";
import { writeText } from "@tauri-apps/plugin-clipboard-manager";
import { motion } from "framer-motion";
import { ArrowDownToLine, Copy, Eye, EyeOff, Info, RefreshCw, Search, Trash2 } from "lucide-react";
import { useI18n } from "../i18n";
import { formatTime } from "../lib/format";
import { useMotionTokens } from "../lib/motion";
import { api } from "../lib/tauri";
import { usePrismStore } from "../store/usePrismStore";
import type { GeneratedConfigPreview } from "../types/prism";
import { PrismSelect } from "./ui/PrismSelect";

const LEVELS = ["all", "info", "warn", "error", "debug"] as const;
const CORE_LOG_LEVELS = ["none", "error", "warn", "info", "debug"] as const;

export function LogsPanel() {
  const logs = usePrismStore((s) => s.logs);
  const clearLogs = usePrismStore((s) => s.clearLogs);
  const snapshot = usePrismStore((s) => s.snapshot);
  const updateSettings = usePrismStore((s) => s.updateSettings);
  const pushToast = usePrismStore((s) => s.pushToast);
  const { t, lang } = useI18n();
  const tokens = useMotionTokens();

  const [level, setLevel] = useState<(typeof LEVELS)[number]>("all");
  const [search, setSearch] = useState("");
  const [follow, setFollow] = useState(true);
  const [revealed, setRevealed] = useState(false);
  const [config, setConfig] = useState<GeneratedConfigPreview | null>(null);
  const [cfgError, setCfgError] = useState<string | null>(null);

  const logScrollRef = useRef<HTMLDivElement | null>(null);

  const privacy = snapshot?.settings.privacy_mode ?? false;
  const masked = privacy && !revealed;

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
    snapshot?.settings.privacy_mode,
    snapshot?.servers.length,
  ]);

  const filtered = useMemo(() => {
    const q = search.trim().toLowerCase();
    return logs.filter((l) => {
      if (level !== "all" && l.level !== level) return false;
      if (!q) return true;
      return l.message.toLowerCase().includes(q) || l.source.toLowerCase().includes(q);
    });
  }, [logs, level, search]);

  useEffect(() => {
    if (!follow) return;
    const el = logScrollRef.current;
    if (el) el.scrollTop = el.scrollHeight;
  }, [filtered.length, follow]);

  const levelLabel = (lv: (typeof LEVELS)[number] | (typeof CORE_LOG_LEVELS)[number]) => {
    switch (lv) {
      case "all":
        return t.logs.all;
      case "none":
        return t.logs.levelNone;
      case "info":
        return t.logs.levelInfo;
      case "warn":
        return t.logs.levelWarn;
      case "error":
        return t.logs.levelError;
      case "debug":
        return t.logs.levelDebug;
    }
  };

  const copyLogs = async () => {
    const text = filtered
      .map((l) => `[${formatTime(l.timestamp_ms, lang)}] [${l.source}] [${l.level}] ${l.message}`)
      .join("\n");
    await writeText(text);
    pushToast("success", t.logs.logsCopied);
  };

  const copyConfig = async () => {
    if (!config) return;
    const text = config.primary_config.replace(
      /([a-z][a-z0-9+.-]*:\/\/[^:\s/@]+:)([^@\s/]+)(@)/gi,
      "$1***$3",
    );
    await writeText(text);
    pushToast("success", t.logs.configCopied);
  };

  return (
    <div className="grid h-full min-h-0 flex-1 grid-cols-1 grid-rows-[minmax(0,1fr)_minmax(0,1fr)] gap-4 md:grid-cols-2 md:grid-rows-[minmax(0,1fr)]">
      <section className="content-card flex h-full min-h-0 min-w-0 flex-col gap-3 p-4">
        <div className="flex shrink-0 flex-wrap items-center justify-between gap-2">
          <h2 className="text-[0.875rem] font-semibold text-ink">{t.logs.coreLogs}</h2>
          <div className="flex flex-wrap items-center gap-1.5">
            <PrismSelect
              compact
              ariaLabel={t.logs.coreLogLevel}
              value={snapshot?.settings.log_level ?? "info"}
              onChange={(lv) => updateSettings({ log_level: lv }, true)}
              className="w-[6.75rem]"
              options={CORE_LOG_LEVELS.map((lv) => ({ value: lv, label: levelLabel(lv) }))}
            />
            {privacy && (
              <button
                type="button"
                onClick={() => setRevealed((v) => !v)}
                title={revealed ? t.common.hideSensitive : t.common.revealSensitive}
                aria-label={revealed ? t.common.hideSensitive : t.common.revealSensitive}
                className={`hit-target flex items-center justify-center rounded-full ${
                  revealed ? "badge-info" : "text-ink-2 hover:bg-surface-hover hover:text-ink"
                }`}
              >
                {revealed ? <EyeOff className="h-3.5 w-3.5" /> : <Eye className="h-3.5 w-3.5" />}
              </button>
            )}
            <button
              type="button"
              onClick={copyLogs}
              title={t.logs.copy}
              aria-label={t.logs.copy}
              className="hit-target flex items-center justify-center rounded-full text-ink-2 hover:bg-surface-hover hover:text-ink"
            >
              <Copy className="h-3.5 w-3.5" />
            </button>
            <button
              type="button"
              onClick={clearLogs}
              title={t.logs.clear}
              aria-label={t.logs.clear}
              className="hit-target flex items-center justify-center rounded-full text-ink-2 hover:bg-[var(--sem-red-soft)] hover:text-[var(--sem-red-fg)]"
            >
              <Trash2 className="h-3.5 w-3.5" />
            </button>
          </div>
        </div>

        <div className="flex shrink-0 flex-wrap items-center gap-2">
          <div className="m3-connected-group">
            {LEVELS.map((lv) => {
              const active = level === lv;
              return (
                <button
                  type="button"
                  key={lv}
                  onClick={() => setLevel(lv)}
                  className={`m3-connected-btn m3-connected-btn-pill px-2.5 py-1 text-[0.6875rem] font-medium ${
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
                  <span className="relative z-10">{levelLabel(lv)}</span>
                </button>
              );
            })}
          </div>

          <div className="relative min-w-[7rem] flex-1">
            <Search className="pointer-events-none absolute left-2.5 top-1/2 h-3.5 w-3.5 -translate-y-1/2 text-ink-3" />
            <input
              value={search}
              onChange={(e) => setSearch(e.target.value)}
              placeholder={t.logs.searchPlaceholder}
              aria-label={t.logs.searchPlaceholder}
              className="content-input h-8 w-full pl-8 pr-2.5 text-[0.6875rem] placeholder:text-ink-3"
            />
          </div>

          <button
            type="button"
            onClick={() => setFollow((v) => !v)}
            aria-pressed={follow}
            className={`inline-flex h-8 shrink-0 items-center gap-1 rounded-full border px-2.5 text-[0.6875rem] font-medium transition-colors ${
              follow
                ? "badge-info"
                : "border-line bg-surface-subtle text-ink-2 hover:bg-surface-hover hover:text-ink"
            }`}
          >
            <ArrowDownToLine className="h-3.5 w-3.5" />
            {t.logs.followLogs}
          </button>
        </div>

        <div className="relative min-h-0 flex-1 overflow-hidden rounded-row">
          <div
            ref={logScrollRef}
            className={`content-pane selectable flex h-full flex-col gap-1 overflow-y-auto p-3.5 font-mono text-[0.6875rem] transition-[filter] duration-150 ${
              masked ? "select-none blur-sm" : ""
            }`}
          >
            {filtered.length === 0 ? (
              <span className="text-ink-3">{logs.length === 0 ? t.logs.empty : t.logs.noMatches}</span>
            ) : (
              filtered.map((l, i) => (
                <div key={`${l.timestamp_ms}-${i}`} className="flex gap-2 leading-relaxed">
                  <span className="shrink-0 tabular-nums text-ink-3">{formatTime(l.timestamp_ms, lang)}</span>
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
          {masked && (
            <div className="pointer-events-none absolute inset-0 flex items-center justify-center">
              <span className="prism-surface-floating rounded-full px-3 py-1 text-[0.6875rem] font-medium text-ink">
                {t.logs.privacyHiddenHint}
              </span>
            </div>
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
              type="button"
              onClick={loadConfig}
              title={t.logs.refresh}
              aria-label={t.logs.refresh}
              className="hit-target flex items-center justify-center rounded-full text-ink-2 hover:bg-surface-hover hover:text-ink"
            >
              <RefreshCw className="h-3.5 w-3.5" />
            </button>
            <button
              type="button"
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

        <div className="relative min-h-0 flex-1 overflow-hidden rounded-row">
          <pre
            className={`content-pane selectable h-full overflow-auto p-3.5 font-mono text-[0.6875rem] leading-relaxed transition-[filter] duration-150 ${
              masked ? "select-none blur-sm" : ""
            }`}
          >
            {cfgError
              ? cfgError
              : config
                ? config.secondary_config
                  ? `# ${config.primary_name}\n${config.primary_config}\n\n# ${t.logs.pairedConfig} ${config.secondary_name}\n${config.secondary_config}`
                  : config.primary_config
                : t.configModal.generating}
          </pre>
          {masked && (
            <div className="pointer-events-none absolute inset-0 flex items-center justify-center">
              <span className="prism-surface-floating rounded-full px-3 py-1 text-[0.6875rem] font-medium text-ink">
                {t.logs.privacyHiddenHint}
              </span>
            </div>
          )}
        </div>
      </section>
    </div>
  );
}
