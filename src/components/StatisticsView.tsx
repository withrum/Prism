import { useEffect, useState } from "react";
import { motion } from "framer-motion";
import { ArrowDown, ArrowUp, BarChart3, Clock, Layers, ShieldCheck } from "lucide-react";
import { useI18n } from "../i18n";
import { formatBytes, formatUptime, maskSensitive } from "../lib/format";
import { useMotionTokens } from "../lib/motion";
import { usePrismStore } from "../store/usePrismStore";
import { DiagnosticsView } from "./DiagnosticsView";
import { SpeedGraph } from "./SpeedGraph";

function TrafficSection() {
  const snapshot = usePrismStore((s) => s.snapshot);
  const current = usePrismStore((s) => s.currentTraffic);
  const [now, setNow] = useState(Date.now());
  const { t } = useI18n();

  const connectedAt = snapshot?.connection.connected_at ?? null;
  const isConnected = snapshot?.connection.status === "connected";

  useEffect(() => {
    if (!isConnected) return;
    setNow(Date.now());
    const timer = setInterval(() => setNow(Date.now()), 1000);
    return () => clearInterval(timer);
  }, [isConnected]);

  if (!snapshot) return null;
  const { connection, settings } = snapshot;
  const privacy = settings.privacy_mode;
  const modeLabel =
    connection.mode === "tun_proxy"
      ? t.servers.modeMixed
      : connection.mode === "proxy_only"
        ? t.servers.modeProxy
        : t.servers.modeTun;

  return (
    <>
      <div className="shrink-0">
        <h1 className="m3-headline-small text-ink">{t.stats.title}</h1>
        <p className="mt-0.5 text-[0.8125rem] text-ink-2">{t.stats.subtitle}</p>
      </div>

      <SpeedGraph />

      <div className="grid shrink-0 grid-cols-2 gap-3 lg:grid-cols-4">
        <StatCard
          label={t.stats.downloaded}
          value={formatBytes(current.total_down)}
          icon={<ArrowDown className="h-4 w-4 text-[var(--on-primary-container)]" />}
          bg="var(--primary-container)"
        />
        <StatCard
          label={t.stats.uploaded}
          value={formatBytes(current.total_up)}
          icon={<ArrowUp className="h-4 w-4 text-[var(--on-tertiary-container)]" />}
          bg="var(--tertiary-container)"
        />
        <StatCard
          label={t.stats.total}
          value={formatBytes(current.total_down + current.total_up)}
          icon={<Layers className="h-4 w-4 text-[var(--sem-green-fg)]" />}
          bg="var(--sem-green-soft)"
        />
        <StatCard
          label={t.stats.uptime}
          value={isConnected ? formatUptime(connectedAt, now) : "00:00:00"}
          icon={<Clock className="h-4 w-4 text-[var(--sem-orange-fg)]" />}
          bg="var(--sem-orange-soft)"
        />
      </div>

      <section className="content-card flex shrink-0 flex-col gap-3 p-5">
        <h2 className="m3-title-medium text-ink">{t.stats.sessionDetails}</h2>
        <div className="grid grid-cols-2 gap-3 text-[0.8125rem] sm:grid-cols-4">
          <Detail label={t.stats.statusLabel} value={t.status[connection.status]} />
          <Detail
            label={t.stats.serverLabel}
            value={connection.server_name ? maskSensitive(connection.server_name, privacy) : "—"}
          />
          <Detail label={t.stats.coreLabel} value={connection.effective_backend} />
          <Detail label={t.stats.modeLabel} value={modeLabel} />
        </div>
        {connection.server_tag && (
          <p className="font-mono text-[0.75rem] text-ink-3">{connection.server_tag}</p>
        )}
      </section>
    </>
  );
}

export function StatisticsView() {
  const hasSnapshot = usePrismStore((s) => Boolean(s.snapshot));
  const section = usePrismStore((s) => s.statisticsSection);
  const setSection = usePrismStore((s) => s.setStatisticsSection);
  const { t } = useI18n();
  const tokens = useMotionTokens();

  if (!hasSnapshot) return null;

  return (
    <div className="flex h-full min-h-0 flex-1 flex-col gap-4 overflow-y-auto pr-1 pb-2">
      {/* Always-visible M3 Connected Segmented Control (replaces nested sidebar accordion) */}
      <div className="m3-connected-group shrink-0 self-start" role="tablist" aria-label={t.sidebar.statistics}>
        <button
          type="button"
          role="tab"
          aria-selected={section === "traffic"}
          onClick={() => setSection("traffic")}
          className={`m3-connected-btn m3-connected-btn-pill inline-flex h-10 items-center gap-2 px-4 text-[0.8125rem] font-medium ${
            section === "traffic" ? "m3-connected-btn-pill-active" : ""
          }`}
        >
          {section === "traffic" && (
            <motion.span
              layoutId="stats-section-pill"
              transition={tokens.spatialFast}
              className="m3-connected-btn-thumb"
            />
          )}
          <BarChart3 className="relative z-10 h-4 w-4" />
          <span className="relative z-10">{t.sidebar.statsTraffic}</span>
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={section === "diagnostics"}
          onClick={() => setSection("diagnostics")}
          className={`m3-connected-btn m3-connected-btn-pill inline-flex h-10 items-center gap-2 px-4 text-[0.8125rem] font-medium ${
            section === "diagnostics" ? "m3-connected-btn-pill-active" : ""
          }`}
        >
          {section === "diagnostics" && (
            <motion.span
              layoutId="stats-section-pill"
              transition={tokens.spatialFast}
              className="m3-connected-btn-thumb"
            />
          )}
          <ShieldCheck className="relative z-10 h-4 w-4" />
          <span className="relative z-10">{t.sidebar.statsDiagnostics}</span>
        </button>
      </div>

      <motion.div
        key={section}
        initial={{ opacity: 0, y: 6 }}
        animate={{ opacity: 1, y: 0 }}
        transition={tokens.effectsFast}
        className="flex shrink-0 flex-col gap-4"
      >
        {section === "diagnostics" ? <DiagnosticsView /> : <TrafficSection />}
      </motion.div>
    </div>
  );
}

function StatCard({
  label,
  value,
  icon,
  bg,
}: {
  label: string;
  value: string;
  icon: React.ReactNode;
  bg: string;
}) {
  return (
    <div className="content-card flex flex-col gap-2.5 p-4">
      <div className="flex items-center justify-between gap-2">
        <span className="text-[0.75rem] font-medium text-ink-2">{label}</span>
        <span className="fluid-stat-icon flex h-8 w-8 shrink-0 items-center justify-center rounded-full" style={{ backgroundColor: bg }}>
          {icon}
        </span>
      </div>
      <span className="font-mono text-[1.375rem] font-semibold tracking-tight tabular-nums text-ink">
        {value}
      </span>
    </div>
  );
}

function Detail({ label, value }: { label: string; value: string }) {
  return (
    <div className="content-pane flex flex-col gap-0.5 px-3.5 py-2.5">
      <span className="text-[0.75rem] text-ink-3">{label}</span>
      <span className="truncate font-medium text-ink">{value}</span>
    </div>
  );
}
