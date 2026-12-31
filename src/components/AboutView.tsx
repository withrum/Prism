import { useEffect, useRef, useState } from "react";
import { motion } from "framer-motion";
import { CheckCircle2, Copy, Download, Info, RefreshCw, Shield, ShieldAlert } from "lucide-react";
import { useI18n } from "../i18n";
import { copyTextSafe } from "../lib/clipboard";
import { formatCoreSource } from "../lib/errors";
import { maskSensitive } from "../lib/format";
import { api } from "../lib/tauri";
import { usePrismStore } from "../store/usePrismStore";
import type { SystemAboutInfo } from "../types/prism";
import { ExpressiveLoader, ExpressiveShapeBadge } from "./ui/ExpressiveShape";

const LICENSES = [
  { name: "sing-box", license: "GPL-3.0+ (+ name clause)", repo: "github.com/SagerNet/sing-box" },
  { name: "Xray-core", license: "MPL-2.0", repo: "github.com/XTLS/Xray-core" },
  { name: "geoip.dat / geosite.dat", license: "GPL-3.0 / CC-BY-SA-4.0 / MIT", repo: "github.com/XTLS/Xray-rules-dat" },
  { name: "tun2proxy", license: "MIT", repo: "github.com/tun2proxy/tun2proxy" },
  { name: "Wintun", license: "PBL (binary) / GPL-2.0 (source)", repo: "wintun.net" },
  { name: "Inter & JetBrains Mono", license: "OFL-1.1", repo: "fontsource.org" },
  { name: "Tauri 2", license: "MIT / Apache-2.0", repo: "tauri.app" },
  { name: "React / Tailwind / Framer Motion / Lucide", license: "MIT / ISC", repo: "npmjs.com" },
];

export function AboutView() {
  const pushToast = usePrismStore((s) => s.pushToast);
  const setActiveTab = usePrismStore((s) => s.setActiveTab);
  const privacy = usePrismStore((s) => s.snapshot?.settings.privacy_mode ?? false);
  const [info, setInfo] = useState<SystemAboutInfo | null>(null);
  const [loading, setLoading] = useState(true);
  const mountedRef = useRef(true);
  const reqIdRef = useRef(0);
  const { t } = useI18n();

  const load = async () => {
    const reqId = ++reqIdRef.current;
    setLoading(true);
    try {
      const data = await api.getAboutInfo();
      if (mountedRef.current && reqId === reqIdRef.current) {
        setInfo(data);
      }
    } catch (e) {
      if (mountedRef.current && reqId === reqIdRef.current) {
        pushToast("error", String(e));
      }
    } finally {
      if (mountedRef.current && reqId === reqIdRef.current) {
        setLoading(false);
      }
    }
  };

  useEffect(() => {
    mountedRef.current = true;
    void load();
    return () => {
      mountedRef.current = false;
    };
  }, []);

  const copyHwid = async () => {
    if (!info) return;
    const res = await copyTextSafe(info.hwid);
    if (res.ok) pushToast("success", t.about.hwidCopied);
    else pushToast("error", t.errors.clipboardWriteFailed);
  };

  return (
    <div className="flex h-full min-h-0 flex-1 flex-col gap-4 overflow-y-auto pr-1 pb-2">
      <div className="content-card flex shrink-0 flex-wrap items-center justify-between gap-4 p-5">
        <div className="flex items-center gap-4">
          <ExpressiveShapeBadge shape="cookie9" size={56}>
            <Info className="h-6 w-6" strokeWidth={1.9} />
          </ExpressiveShapeBadge>
          <div>
            <div className="flex flex-wrap items-center gap-2">
              <h1 className="m3-headline-small text-ink">
                {t.appName} {info ? `v${info.app_version}` : ""}
              </h1>
              <span className="rounded-tag bg-surface-subtle px-2 py-0.5 text-[0.6875rem] font-medium text-ink-2">
                GPL-3.0-only
              </span>
            </div>
            <p className="mt-0.5 text-[0.8125rem] text-ink-2">{t.about.subtitle}</p>
          </div>
        </div>
        <button
          type="button"
          disabled={loading}
          onClick={load}
          className="btn-secondary hit-target inline-flex items-center gap-2 rounded-full px-4 text-[0.8125rem] font-medium"
        >
          {loading ? <ExpressiveLoader size={14} /> : <RefreshCw className="h-3.5 w-3.5" />}
          {t.about.refresh}
        </button>
      </div>

      <section className="content-card grid shrink-0 grid-cols-1 gap-3 p-5 sm:grid-cols-3">
        <div className="content-pane p-3">
          <span className="text-[0.6875rem] text-ink-3">{t.about.os}</span>
          <p className="mt-1 text-[0.8125rem] font-medium text-ink">{info?.os_pretty ?? "…"}</p>
          <p className="font-mono text-[0.6875rem] text-ink-3">{info ? `${info.os} / ${info.arch}` : ""}</p>
        </div>

        <div className="content-pane p-3 sm:col-span-2">
          <span className="text-[0.6875rem] text-ink-3">{t.about.hwid}</span>
          <div className="mt-1 flex items-center justify-between gap-2">
            <code className="selectable font-mono text-[0.875rem] font-semibold tracking-wider text-ink">
              {info ? maskSensitive(info.hwid, privacy, "••••••••••••") : "…"}
            </code>
            <button
              type="button"
              onClick={copyHwid}
              disabled={!info}
              className="btn-secondary inline-flex h-8 items-center gap-1.5 rounded-full px-3 text-[0.6875rem] font-medium"
            >
              <Copy className="h-3.5 w-3.5" />
              {t.about.copy}
            </button>
          </div>
        </div>
      </section>

      <section className="content-card flex shrink-0 flex-col gap-3 p-5">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <h2 className="m3-title-medium text-ink">{t.about.installedCores}</h2>
          <motion.button
            type="button"
            whileTap={{ scale: 0.95 }}
            onClick={() => setActiveTab("settings", "cores")}
            className="btn-tonal-primary inline-flex h-9 items-center gap-1.5 rounded-full px-3.5 text-[0.6875rem] font-semibold"
          >
            <Download className="h-3.5 w-3.5" />
            {t.about.manageCores}
          </motion.button>
        </div>

        <div className="m3-group-list">
          {(info?.cores ?? []).map((core) => (
            <div
              key={core.backend}
              className="m3-group-item flex flex-wrap items-center justify-between gap-2 px-3.5 py-2.5"
            >
              <div className="flex items-center gap-2.5">
                {core.available ? (
                  <CheckCircle2 className="h-4 w-4 text-[var(--sem-green)]" />
                ) : (
                  <ShieldAlert className="h-4 w-4 text-[var(--sem-red)]" />
                )}
                <div>
                  <div className="flex items-center gap-2">
                    <span className="font-mono text-[0.8125rem] font-semibold text-ink">{core.backend}</span>
                    <span className="rounded-tag bg-surface-subtle px-2 py-0.5 text-[0.6875rem] text-ink-2">
                      {formatCoreSource(core.source, t)}
                    </span>
                  </div>
                  <span className="selectable font-mono text-[0.6875rem] text-ink-3">
                    {core.version ?? t.settings.cores.notFound}
                  </span>
                </div>
              </div>
              <span
                className={`inline-flex items-center gap-1 rounded-tag px-2 py-0.5 text-[0.6875rem] font-medium ${
                  core.has_tun_privilege ? "badge-ok" : "badge-warn"
                }`}
              >
                <Shield className="h-3 w-3" />
                {core.has_tun_privilege ? t.about.tunReady : t.about.privNeeded}
              </span>
            </div>
          ))}
          <div className="m3-group-item flex items-center justify-between gap-2 px-3.5 py-2.5">
            <div>
              <span className="font-mono text-[0.8125rem] font-semibold text-ink">WireGuard / AmneziaWG</span>
              <p className="text-[0.6875rem] text-ink-3">{t.about.wgHint}</p>
            </div>
            <span className="badge-info rounded-tag px-2 py-0.5 text-[0.6875rem] font-medium">
              {t.about.integrated}
            </span>
          </div>
        </div>
      </section>

      <section className="content-card flex shrink-0 flex-col gap-2.5 p-5">
        <h2 className="m3-title-medium text-ink">{t.about.licenses}</h2>
        <div className="grid grid-cols-1 gap-2 sm:grid-cols-2">
          {LICENSES.map((l) => (
            <div key={l.name} className="content-pane px-3 py-2">
              <div className="flex items-center justify-between gap-2">
                <span className="text-[0.75rem] font-medium text-ink">{l.name}</span>
                <span className="rounded-tag bg-surface-subtle px-2 py-0.5 text-[0.6875rem] text-ink-2">
                  {l.license}
                </span>
              </div>
              <p className="mt-0.5 font-mono text-[0.6875rem] text-ink-3">{l.repo}</p>
            </div>
          ))}
        </div>
      </section>
    </div>
  );
}
