import { useEffect, useState } from "react";
import { ArrowDown, ArrowUp, Clock, Layers } from "lucide-react";
import { formatBytes, formatUptime, maskSensitive, transportLabel } from "../lib/format";
import { usePrismStore } from "../store/usePrismStore";
import { SpeedGraph } from "./SpeedGraph";

export function StatisticsView() {
  const snapshot = usePrismStore((s) => s.snapshot);
  const current = usePrismStore((s) => s.currentTraffic);
  const [now, setNow] = useState(Date.now());

  const connectedAt = snapshot?.connection.connected_at ?? null;
  const isConnected = snapshot?.connection.status === "connected";

  useEffect(() => {
    if (!isConnected) return;
    const t = setInterval(() => setNow(Date.now()), 1000);
    return () => clearInterval(t);
  }, [isConnected]);

  if (!snapshot) return null;
  const { connection, settings } = snapshot;
  const privacy = settings.privacy_mode;

  return (
    <div className="flex min-h-0 flex-1 flex-col gap-4 overflow-y-auto pr-1">
      <div>
        <h1 className="text-[18px] font-semibold text-ink">Statistics</h1>
        <p className="text-[12px] text-ink-2">
          Live session throughput reported directly by the active core (`clash_api /traffic` or TUN interface counters).
        </p>
      </div>

      <SpeedGraph />

      <div className="grid grid-cols-2 gap-3 lg:grid-cols-4">
        <StatCard
          label="Downloaded"
          value={formatBytes(current.total_down)}
          icon={<ArrowDown className="h-4 w-4 text-[#0A84FF]" />}
          accent="#0A84FF"
        />
        <StatCard
          label="Uploaded"
          value={formatBytes(current.total_up)}
          icon={<ArrowUp className="h-4 w-4 text-[#64D2FF]" />}
          accent="#64D2FF"
        />
        <StatCard
          label="Session Total"
          value={formatBytes(current.total_down + current.total_up)}
          icon={<Layers className="h-4 w-4 text-[#30D158]" />}
          accent="#30D158"
        />
        <StatCard
          label="Uptime"
          value={isConnected ? formatUptime(connectedAt, now) : "00:00:00"}
          icon={<Clock className="h-4 w-4 text-[#FF9F0A]" />}
          accent="#FF9F0A"
        />
      </div>

      <section className="content-card flex flex-col gap-2.5 p-5">
        <h2 className="text-[13px] font-semibold text-ink">Active Session Details</h2>
        <div className="grid grid-cols-2 gap-3 text-[12px] sm:grid-cols-4">
          <Detail label="Status" value={connection.status.toUpperCase()} />
          <Detail
            label="Server"
            value={
              connection.server_name
                ? maskSensitive(connection.server_name, privacy)
                : "—"
            }
          />
          <Detail label="Core Backend" value={connection.backend} />
          <Detail label="Transport Mode" value={transportLabel(connection.mode)} />
        </div>
        {connection.server_tag && (
          <p className="font-mono text-[11px] text-ink-3">{connection.server_tag}</p>
        )}
      </section>
    </div>
  );
}

function StatCard({
  label,
  value,
  icon,
  accent,
}: {
  label: string;
  value: string;
  icon: React.ReactNode;
  accent: string;
}) {
  return (
    <div className="content-card flex flex-col gap-2 p-4">
      <div className="flex items-center justify-between">
        <span className="text-[11px] font-medium text-ink-2">{label}</span>
        <span
          className="flex h-7 w-7 items-center justify-center rounded-full"
          style={{ backgroundColor: `${accent}24` }}
        >
          {icon}
        </span>
      </div>
      <span className="font-mono text-[18px] font-semibold text-ink">{value}</span>
    </div>
  );
}

function Detail({ label, value }: { label: string; value: string }) {
  return (
    <div className="flex flex-col gap-0.5 rounded-[10px] border border-white/[0.06] bg-black/25 px-3 py-2">
      <span className="text-[11px] text-ink-3">{label}</span>
      <span className="truncate font-medium text-ink">{value}</span>
    </div>
  );
}
