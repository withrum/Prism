import { useId } from "react";
import { ArrowDown, ArrowUp } from "lucide-react";
import { useI18n } from "../i18n";
import { formatBytes, formatSpeed } from "../lib/format";
import { usePrismStore } from "../store/usePrismStore";

const WIDTH = 520;
const HEIGHT = 72;

function buildSmoothPath(values: number[], scaleMax: number): string {
  if (values.length === 0) return "";
  const step = WIDTH / Math.max(values.length - 1, 1);
  const pts = values.map((v, i) => ({
    x: i * step,
    y: HEIGHT - 6 - (Math.min(v, scaleMax) / scaleMax) * (HEIGHT - 14),
  }));
  if (pts.length === 1) return `M ${pts[0].x} ${pts[0].y}`;
  let d = `M ${pts[0].x.toFixed(1)} ${pts[0].y.toFixed(1)}`;
  for (let i = 1; i < pts.length; i++) {
    const prev = pts[i - 1];
    const curr = pts[i];
    const cx = ((prev.x + curr.x) / 2).toFixed(1);
    d += ` C ${cx} ${prev.y.toFixed(1)}, ${cx} ${curr.y.toFixed(1)}, ${curr.x.toFixed(1)} ${curr.y.toFixed(1)}`;
  }
  return d;
}

export function SpeedGraph() {
  const gradId = useId();
  const history = usePrismStore((s) => s.trafficHistory);
  const current = usePrismStore((s) => s.currentTraffic);
  const status = usePrismStore((s) => s.snapshot?.connection.status ?? "disconnected");
  const { t } = useI18n();

  const downValues = history.map((tk) => tk.down_bps);
  const upValues = history.map((tk) => tk.up_bps);
  const rawMax = Math.max(0, ...downValues, ...upValues);
  const scaleMax = Math.max(1024, rawMax);

  const downPath = buildSmoothPath(downValues, scaleMax);
  const upPath = buildSmoothPath(upValues, scaleMax);
  const downArea = downPath ? `${downPath} L ${WIDTH} ${HEIGHT} L 0 ${HEIGHT} Z` : "";

  return (
    <section className="content-card flex shrink-0 flex-wrap items-center gap-5 px-5 py-4">
      <div className="flex min-w-[9.5rem] shrink-0 flex-col gap-2">
        <div className="flex items-center gap-2.5">
          <span className="fluid-stat-icon flex h-8 w-8 items-center justify-center rounded-full bg-[var(--primary-container)] text-[var(--on-primary-container)]">
            <ArrowDown className="h-4 w-4" strokeWidth={2} />
          </span>
          <div className="flex flex-col">
            <span className="font-mono text-[0.875rem] font-semibold tabular-nums text-ink">
              {formatSpeed(current.down_bps)}
            </span>
            <span className="font-mono text-[0.75rem] tabular-nums text-ink-3">
              {formatBytes(current.total_down)}
            </span>
          </div>
        </div>
        <div className="flex items-center gap-2.5">
          <span className="fluid-stat-icon flex h-8 w-8 items-center justify-center rounded-full bg-[var(--tertiary-container)] text-[var(--on-tertiary-container)]">
            <ArrowUp className="h-4 w-4" strokeWidth={2} />
          </span>
          <div className="flex flex-col">
            <span className="font-mono text-[0.875rem] font-semibold tabular-nums text-ink">
              {formatSpeed(current.up_bps)}
            </span>
            <span className="font-mono text-[0.75rem] tabular-nums text-ink-3">
              {formatBytes(current.total_up)}
            </span>
          </div>
        </div>
      </div>

      <div className="relative h-[4.5rem] min-w-[12rem] flex-1 overflow-hidden">
        <svg viewBox={`0 0 ${WIDTH} ${HEIGHT}`} preserveAspectRatio="none" className="h-full w-full" aria-hidden="true">
          <defs>
            <linearGradient id={gradId} x1="0" y1="0" x2="0" y2="1">
              <stop offset="0%" style={{ stopColor: "var(--accent)" }} stopOpacity="0.24" />
              <stop offset="100%" style={{ stopColor: "var(--accent)" }} stopOpacity="0" />
            </linearGradient>
          </defs>
          <line
            x1="0"
            y1={HEIGHT - 6}
            x2={WIDTH}
            y2={HEIGHT - 6}
            stroke="var(--border-card)"
            strokeWidth="1"
            vectorEffect="non-scaling-stroke"
          />
          <line
            x1="0"
            y1={HEIGHT / 2}
            x2={WIDTH}
            y2={HEIGHT / 2}
            stroke="var(--border-subtle)"
            strokeDasharray="3 4"
            strokeWidth="1"
            vectorEffect="non-scaling-stroke"
          />
          {downArea && <path d={downArea} fill={`url(#${gradId})`} />}
          {downPath && (
            <path
              d={downPath}
              fill="none"
              stroke="var(--accent)"
              strokeWidth="1.75"
              strokeLinecap="round"
              vectorEffect="non-scaling-stroke"
            />
          )}
          {upPath && (
            <path
              d={upPath}
              fill="none"
              stroke="var(--accent-2)"
              strokeWidth="1.5"
              strokeLinecap="round"
              opacity="0.88"
              vectorEffect="non-scaling-stroke"
            />
          )}
        </svg>
        <span className="pointer-events-none absolute right-0 top-0 font-mono text-[0.6875rem] tabular-nums text-ink-3">
          {status === "connected" ? `${t.stats.peak} ${formatSpeed(rawMax)}` : t.stats.idle}
        </span>
      </div>
    </section>
  );
}
