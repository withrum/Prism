import { useEffect, useState } from "react";
import { motion } from "framer-motion";
import { ArrowDown, ArrowUp, BarChart3, Clock, Layers, ShieldCheck } from "lucide-react";
import { useI18n } from "../i18n";
import { formatBytes, formatUptime, maskSensitive } from "../lib/format";
import { useMotionTokens } from "../lib/motion";
import { usePrismStore } from "../store/usePrismStore";
import { DiagnosticsView } from "./DiagnosticsView";
import { SpeedGraph } from "./SpeedGraph";

export function StatisticsView() {
  const snapshot = usePrismStore((s) => s.snapshot);
  const current = usePrismStore((s) => s.currentTraffic);
  const section = usePrismStore((s) => s.statisticsSection);
  const setSection = usePrismStore((s) => s.setStatisticsSection);
  const sidebarCollapsed = usePrismStore((s) => s.sidebarCollapsed);
  const [now, setNow] = useState(Date.now());
  const { t } = useI18n();
  const tokens = useMotionTokens();

  const connectedAt = snapshot?.connection.connected_at ?? null;
  const isConnected = snapshot?.connection.status === "connected";

  useEffect(() => {
    if (!isConnected) return;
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
    <div className="flex h-full min-h-0 flex-1 flex-col gap-4 overflow-y-auto pr-1 pb-2">
      {sidebarCollapsed && (
        <div className="flex shrink-0 items-center gap-1 self-start rounded-full border border-line bg-surface-pane p-1">
          <button
            type="button"
            onClick={() => setSection("traffic")}
            className={`inline-flex h-8 items-center gap-1.5 rounded-full px-3 text-[0.75rem] font-medium transition-colors ${
              section === "traffic"
                ? "bg-accent-soft text-[var(--accent-on-soft)]"
                : "text-ink-2 hover:text-ink"
            }`}
          >
            <BarChart3 className="h-3.5 w-3.5" />
            {t.sidebar.statsTraffic}
          </button>
          <button
            type="button"
            onClick={() => setSection("diagnostics")}
            className={`inline-flex h-8 items-center gap-1.5 rounded-full px-3 text-[0.75rem] font-medium transition-colors ${
              section === "diagnostics"
                ? "bg-accent-soft text-[var(--accent-on-soft)]"
                : "text-ink-2 hover:text-ink"
            }`}
          >
            <ShieldCheck className="h-3.5 w-3.5" />
            {t.sidebar.statsDiagnostics}
          </button>
        </div>
      )}

      <motion.div
        key={section}
        initial={{ opacity: 0, y: 6 }}
        animate={{ opacity: 1, y: 0 }}
        transition={tokens.effectsFast}
        className="flex shrink-0 flex-col gap-4"
      >
        {section === "diagnostics" ? (
          <DiagnosticsView />
        ) : (
          <>
            <div className="shrink-0">
              <h1 className="text-[1.125rem] font-semibold text-ink">{t.stats.title}</h1>
              <p className="text-[0.75rem] text-ink-2">{t.stats.subtitle}</p>
            </div>

            <SpeedGraph />

            <div className="grid shrink-0 grid-cols-2 gap-3 lg:grid-cols-4">
              <StatCard
                label={t.stats.downloaded}
                value={formatBytes(current.total_down)}
                icon={<ArrowDown className="h-4 w-4 text-accent" />}
                bg="var(--accent-soft)"
              />
              <StatCard
                label={t.stats.uploaded}
                value={formatBytes(current.total_up)}
                icon={<ArrowUp className="h-4 w-4 text-accent-2" />}
                bg="var(--accent-2-soft)"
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
              <h2 className="text-[0.8125rem] font-semibold text-ink">{t.stats.sessionDetails}</h2>
              <div className="grid grid-cols-2 gap-3 text-[0.75rem] sm:grid-cols-4">
                <Detail label={t.stats.statusLabel} value={t.status[connection.status]} />
                <Detail
                  label={t.stats.serverLabel}
                  value={connection.server_name ? maskSensitive(connection.server_name, privacy) : "—"}
                />
                <Detail label={t.stats.coreLabel} value={connection.effective_backend} />
                <Detail label={t.stats.modeLabel} value={modeLabel} />
              </div>
              {connection.server_tag && (
                <p className="font-mono text-[0.6875rem] text-ink-3">{connection.server_tag}</p>
              )}
            </section>
          </>
        )}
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
    <div className="content-card flex flex-col gap-2 p-4">
      <div className="flex items-center justify-between">
        <span className="text-[0.6875rem] font-medium text-ink-2">{label}</span>
        <span className="flex h-7 w-7 items-center justify-center rounded-full" style={{ backgroundColor: bg }}>
          {icon}
        </span>
      </div>
      <span className="font-mono text-[1.125rem] font-semibold tabular-nums text-ink">{value}</span>
    </div>
  );
}

function Detail({ label, value }: { label: string; value: string }) {
  return (
    <div className="content-pane flex flex-col gap-0.5 px-3 py-2">
      <span className="text-[0.6875rem] text-ink-3">{label}</span>
      <span className="truncate font-medium text-ink">{value}</span>
    </div>
  );
}
