import { ArrowDown, ArrowUp } from "lucide-react";
import { formatBytes, formatSpeed } from "../lib/format";
import { usePrismStore } from "../store/usePrismStore";

const WIDTH = 520;
const HEIGHT = 68;

function buildSmoothPath(values: number[], maxVal: number): string {
  if (values.length === 0) return "";
  const step = WIDTH / Math.max(values.length - 1, 1);
  const pts = values.map((v, i) => ({
    x: i * step,
    y: HEIGHT - 6 - (Math.min(v, maxVal) / maxVal) * (HEIGHT - 14),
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
  const history = usePrismStore((s) => s.trafficHistory);
  const current = usePrismStore((s) => s.currentTraffic);
  const status = usePrismStore((s) => s.snapshot?.connection.status ?? "disconnected");

  const downValues = history.map((t) => t.down_bps);
  const upValues = history.map((t) => t.up_bps);
  const maxVal = Math.max(1024, ...downValues, ...upValues);

  const downPath = buildSmoothPath(downValues, maxVal);
  const upPath = buildSmoothPath(upValues, maxVal);
  const downArea = `${downPath} L ${WIDTH} ${HEIGHT} L 0 ${HEIGHT} Z`;

  return (
    <section className="content-card flex items-center gap-5 px-5 py-3.5">
      <div className="flex shrink-0 flex-col gap-2 min-w-[148px]">
        <div className="flex items-center gap-2">
          <span className="flex h-6 w-6 items-center justify-center rounded-full bg-[#0A84FF]/15 text-[#0A84FF]">
            <ArrowDown className="h-3.5 w-3.5" strokeWidth={2} />
          </span>
          <div className="flex flex-col">
            <span className="font-mono text-[13px] font-semibold text-ink">
              {formatSpeed(current.down_bps)}
            </span>
            <span className="font-mono text-[11px] text-ink-3">
              Total {formatBytes(current.total_down)}
            </span>
          </div>
        </div>
        <div className="flex items-center gap-2">
          <span className="flex h-6 w-6 items-center justify-center rounded-full bg-[#64D2FF]/15 text-[#64D2FF]">
            <ArrowUp className="h-3.5 w-3.5" strokeWidth={2} />
          </span>
          <div className="flex flex-col">
            <span className="font-mono text-[13px] font-semibold text-ink">
              {formatSpeed(current.up_bps)}
            </span>
            <span className="font-mono text-[11px] text-ink-3">
              Total {formatBytes(current.total_up)}
            </span>
          </div>
        </div>
      </div>

      <div className="relative h-[68px] flex-1 overflow-hidden">
        <svg viewBox={`0 0 ${WIDTH} ${HEIGHT}`} preserveAspectRatio="none" className="h-full w-full">
          <defs>
            <linearGradient id="prism-down-fill" x1="0" y1="0" x2="0" y2="1">
              <stop offset="0%" stopColor="#0A84FF" stopOpacity="0.24" />
              <stop offset="100%" stopColor="#0A84FF" stopOpacity="0" />
            </linearGradient>
          </defs>
          <line x1="0" y1={HEIGHT - 6} x2={WIDTH} y2={HEIGHT - 6} stroke="rgba(255,255,255,0.06)" strokeWidth="1" />
          <line x1="0" y1={HEIGHT / 2} x2={WIDTH} y2={HEIGHT / 2} stroke="rgba(255,255,255,0.04)" strokeDasharray="3 4" strokeWidth="1" />
          <path d={downArea} fill="url(#prism-down-fill)" />
          <path d={downPath} fill="none" stroke="#0A84FF" strokeWidth="1.75" strokeLinecap="round" />
          <path d={upPath} fill="none" stroke="#64D2FF" strokeWidth="1.5" strokeLinecap="round" opacity="0.88" />
        </svg>
        <span className="pointer-events-none absolute right-0 top-0 font-mono text-[11px] text-ink-3">
          {status === "connected" ? `peak ${formatSpeed(maxVal)}` : "idle"}
        </span>
      </div>
    </section>
  );
}
