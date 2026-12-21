import { useEffect, useState } from "react";
import { writeText } from "@tauri-apps/plugin-clipboard-manager";
import { motion } from "framer-motion";
import { CheckCircle2, Copy, Download, Info, RefreshCw, Shield, ShieldAlert } from "lucide-react";
import { api } from "../lib/tauri";
import { usePrismStore } from "../store/usePrismStore";
import type { SystemAboutInfo } from "../types/prism";

const LICENSES = [
  { name: "sing-box", license: "GPL-3.0", repo: "github.com/SagerNet/sing-box" },
  { name: "Xray-core", license: "MPL-2.0", repo: "github.com/XTLS/Xray-core" },
  { name: "tun2proxy", license: "MIT", repo: "github.com/tun2proxy/tun2proxy" },
  { name: "Wintun", license: "MIT / Signed Driver", repo: "wintun.net" },
  { name: "Tauri 2", license: "MIT / Apache-2.0", repo: "tauri.app" },
  { name: "React / Tailwind / Framer Motion / Lucide", license: "MIT / ISC", repo: "npmjs.com" },
];

export function AboutView() {
  const pushToast = usePrismStore((s) => s.pushToast);
  const setActiveTab = usePrismStore((s) => s.setActiveTab);
  const [info, setInfo] = useState<SystemAboutInfo | null>(null);
  const [loading, setLoading] = useState(true);

  const load = async () => {
    setLoading(true);
    try {
      setInfo(await api.getAboutInfo());
    } catch (e) {
      pushToast("error", String(e));
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    load();
  }, []);

  const copyHwid = async () => {
    if (!info) return;
    await writeText(info.hwid);
    pushToast("success", "HWID copied");
  };

  return (
    <div className="flex min-h-0 flex-1 flex-col gap-4 overflow-y-auto pr-1">
      <div className="content-card flex items-center justify-between gap-4 p-5">
        <div className="flex items-center gap-4">
          <div className="flex h-12 w-12 items-center justify-center rounded-[14px] border border-white/15 bg-[#0A84FF]/15">
            <Info className="h-6 w-6 text-[#64D2FF]" strokeWidth={1.85} />
          </div>
          <div>
            <h1 className="text-[18px] font-semibold text-ink">
              Prism {info ? `v${info.app_version}` : ""}
            </h1>
            <p className="text-[12px] text-ink-2">
              Cross-platform desktop VPN client · Liquid Glass UI · Tauri 2 + Rust
            </p>
          </div>
        </div>
        <button
          onClick={load}
          className="hit-target inline-flex items-center gap-2 rounded-full border border-white/12 bg-white/[0.06] px-4 text-[12px] font-medium text-ink hover:bg-white/[0.11]"
        >
          <RefreshCw className={`h-3.5 w-3.5 ${loading ? "animate-spin" : ""}`} />
          Refresh
        </button>
      </div>

      {/* System / Device / HWID */}
      <section className="content-card grid grid-cols-1 gap-3 p-5 sm:grid-cols-3">
        <div className="rounded-[12px] border border-white/[0.06] bg-black/25 p-3">
          <span className="text-[11px] text-ink-3">Operating System</span>
          <p className="mt-1 text-[13px] font-medium text-ink">{info?.os_pretty ?? "Loading…"}</p>
          <p className="font-mono text-[11px] text-ink-3">{info ? `${info.os} / ${info.arch}` : ""}</p>
        </div>

        <div className="rounded-[12px] border border-white/[0.06] bg-black/25 p-3 sm:col-span-2">
          <span className="text-[11px] text-ink-3">Hardware ID (HWID)</span>
          <div className="mt-1 flex items-center justify-between gap-2">
            <code className="selectable font-mono text-[14px] font-semibold tracking-wider text-ink">
              {info?.hwid ?? "Loading…"}
            </code>
            <button
              onClick={copyHwid}
              disabled={!info}
              className="inline-flex h-[34px] items-center gap-1.5 rounded-full border border-white/12 bg-white/[0.06] px-3 text-[11px] font-medium text-ink hover:bg-white/[0.12] disabled:opacity-40"
            >
              <Copy className="h-3.5 w-3.5" />
              Copy
            </button>
          </div>
        </div>
      </section>

      {/* Installed Core Versions */}
      <section className="content-card flex flex-col gap-3 p-5">
        <div className="flex items-center justify-between">
          <h2 className="text-[14px] font-semibold text-ink">Installed Cores & Engines</h2>
          <motion.button
            whileTap={{ scale: 0.95 }}
            onClick={() => setActiveTab("settings", "cores")}
            className="inline-flex h-[36px] items-center gap-1.5 rounded-full border border-[#0A84FF]/40 bg-[#0A84FF]/15 px-3.5 text-[11px] font-medium text-ink hover:bg-[#0A84FF]/25"
          >
            <Download className="h-3.5 w-3.5" />
            Manage / Update Cores
          </motion.button>
        </div>

        <div className="flex flex-col gap-2">
          {(info?.cores ?? []).map((core) => (
            <div
              key={core.backend}
              className="content-row flex flex-wrap items-center justify-between gap-2 px-3.5 py-2.5"
            >
              <div className="flex items-center gap-2.5">
                {core.available ? (
                  <CheckCircle2 className="h-4 w-4 text-[#30D158]" />
                ) : (
                  <ShieldAlert className="h-4 w-4 text-[#FF453A]" />
                )}
                <div>
                  <div className="flex items-center gap-2">
                    <span className="font-mono text-[13px] font-semibold text-ink">{core.backend}</span>
                    <span className="rounded-[6px] bg-white/[0.07] px-2 py-0.5 text-[11px] capitalize text-ink-2">
                      {core.source}
                    </span>
                  </div>
                  <span className="selectable font-mono text-[11px] text-ink-3">
                    {core.version ?? "Not installed"}
                  </span>
                </div>
              </div>
              <span
                className={`inline-flex items-center gap-1 rounded-[6px] px-2 py-0.5 text-[11px] font-medium ${
                  core.has_tun_privilege
                    ? "bg-[#30D158]/15 text-[#7DE89A]"
                    : "bg-[#FF9F0A]/15 text-[#FFD08A]"
                }`}
              >
                <Shield className="h-3 w-3" />
                {core.has_tun_privilege ? "TUN Ready" : "Privilege Needed"}
              </span>
            </div>
          ))}
          <div className="content-row flex items-center justify-between px-3.5 py-2.5">
            <div>
              <span className="font-mono text-[13px] font-semibold text-ink">WireGuard / AmneziaWG</span>
              <p className="text-[11px] text-ink-3">Built-in config support via sing-box endpoints & xray outbound</p>
            </div>
            <span className="rounded-[6px] bg-[#64D2FF]/15 px-2 py-0.5 text-[11px] font-medium text-[#64D2FF]">
              Integrated
            </span>
          </div>
        </div>
      </section>

      {/* Third-Party Licenses */}
      <section className="content-card flex flex-col gap-2.5 p-5">
        <h2 className="text-[14px] font-semibold text-ink">Third-Party Licenses</h2>
        <div className="grid grid-cols-1 gap-2 sm:grid-cols-2">
          {LICENSES.map((l) => (
            <div key={l.name} className="rounded-[10px] border border-white/[0.06] bg-black/25 px-3 py-2">
              <div className="flex items-center justify-between gap-2">
                <span className="text-[12px] font-medium text-ink">{l.name}</span>
                <span className="rounded-[6px] bg-white/[0.07] px-2 py-0.5 text-[11px] text-ink-2">
                  {l.license}
                </span>
              </div>
              <p className="mt-0.5 font-mono text-[11px] text-ink-3">{l.repo}</p>
            </div>
          ))}
        </div>
      </section>
    </div>
  );
}
