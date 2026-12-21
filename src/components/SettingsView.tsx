import { useEffect, useState } from "react";
import { writeText } from "@tauri-apps/plugin-clipboard-manager";
import { AnimatePresence, motion } from "framer-motion";
import {
  Activity,
  AlertTriangle,
  CheckCircle2,
  ChevronRight,
  Copy,
  Cpu,
  Download,
  Info,
  Loader2,
  Palette,
  RefreshCw,
  RotateCcw,
  Rss,
  Shield,
  ShieldAlert,
  Sliders,
  Terminal,
  Trash2,
  Waypoints,
} from "lucide-react";
import { formatBytes, formatInterval } from "../lib/format";
import { api } from "../lib/tauri";
import { usePrismStore } from "../store/usePrismStore";
import type {
  CoreBackend,
  InboundAuthMode,
  PingDisplayMode,
  PingType,
  ProxyPingMode,
  SettingsSection,
} from "../types/prism";
import { AboutView } from "./AboutView";
import { RoutingPanel } from "./RoutingPanel";

const HUB_ITEMS: { id: SettingsSection; label: string; desc: string; icon: typeof Palette }[] = [
  { id: "interface", label: "Interface Settings", desc: "Language, theme, UI scale, graphics & privacy", icon: Palette },
  { id: "tunnel", label: "Tunnel Settings", desc: "Routing JSON, User-Agent, Per-App & Blocklist, SOCKS5/HTTP inbounds", icon: Waypoints },
  { id: "advanced", label: "Advanced Settings", desc: "DNS, sniffing, autostart, system proxy & TUN config", icon: Sliders },
  { id: "subscriptions", label: "Subscriptions", desc: "Duplicate prevention & auto-update interval", icon: Rss },
  { id: "ping", label: "Ping", desc: "Ping type, test URL, concurrency & display mode", icon: Activity },
  { id: "cores", label: "Cores & Updates", desc: "Bundled sing-box / xray / tun2proxy, updater & TUN privileges", icon: Cpu },
  { id: "logs", label: "Logs", desc: "Core verbosity level", icon: Terminal },
  { id: "reset", label: "Reset", desc: "Reset data, settings, TUN or restart service", icon: RotateCcw },
  { id: "about", label: "About", desc: "App version, core versions, HWID & licenses", icon: Info },
];

const INTERVAL_PRESETS = [0, 15, 30, 60, 120, 360, 720, 1440];
const LOG_LEVELS = ["none", "error", "warn", "info", "debug"];
const UA_PRESETS = [
  { id: "default", label: "Default (Prism/0.1.0)" },
  { id: "chrome", label: "Chrome" },
  { id: "happ", label: "Happ" },
  { id: "incy", label: "INCY" },
  { id: "custom", label: "Custom" },
];

export function SettingsView() {
  const section = usePrismStore((s) => s.settingsSection);
  const setSection = usePrismStore((s) => s.setSettingsSection);

  const sectionLabel = HUB_ITEMS.find((i) => i.id === section)?.label;

  return (
    <div className="flex min-h-0 flex-1 flex-col gap-3">
      {/* Breadcrumb bar */}
      <div className="flex items-center gap-2 text-[14px]">
        <button
          onClick={() => setSection(null)}
          className={`font-semibold transition-colors ${
            section ? "text-ink-2 hover:text-ink" : "text-ink"
          }`}
        >
          Settings
        </button>
        {section && (
          <>
            <ChevronRight className="h-4 w-4 text-ink-3" />
            <span className="font-semibold text-ink">{sectionLabel}</span>
          </>
        )}
      </div>

      {/* Content */}
      {!section ? (
        <div className="flex min-h-0 flex-1 flex-col gap-2 overflow-y-auto pr-1">
          {HUB_ITEMS.map(({ id, label, desc, icon: Icon }) => (
            <button
              key={id}
              onClick={() => setSection(id)}
              className="content-row flex items-center justify-between gap-4 px-4 py-3.5 text-left"
            >
              <div className="flex items-center gap-3.5">
                <span className="flex h-9 w-9 shrink-0 items-center justify-center rounded-[10px] bg-white/[0.07] text-[#64D2FF]">
                  <Icon className="h-4 w-4" strokeWidth={1.85} />
                </span>
                <div className="flex flex-col">
                  <span className="text-[13px] font-semibold text-ink">{label}</span>
                  <span className="text-[11px] text-ink-2">{desc}</span>
                </div>
              </div>
              <ChevronRight className="h-4 w-4 text-ink-3" />
            </button>
          ))}
        </div>
      ) : (
        <div className="flex min-h-0 flex-1 flex-col overflow-y-auto pr-1">
          {section === "interface" && <InterfaceSection />}
          {section === "tunnel" && <TunnelSection />}
          {section === "advanced" && <AdvancedSection />}
          {section === "subscriptions" && <SubscriptionsSection />}
          {section === "ping" && <PingSection />}
          {section === "cores" && <CoresSection />}
          {section === "logs" && <LogsSection />}
          {section === "reset" && <ResetSection />}
          {section === "about" && <AboutView />}
        </div>
      )}
    </div>
  );
}

// ───────────────────────────── shared controls ─────────────────────────────

function SwitchRow({
  label,
  hint,
  checked,
  onChange,
}: {
  label: string;
  hint?: string;
  checked: boolean;
  onChange: (v: boolean) => void;
}) {
  return (
    <button
      type="button"
      onClick={() => onChange(!checked)}
      className="flex min-h-[44px] w-full items-center justify-between gap-3 rounded-[10px] px-2 py-1.5 text-left hover:bg-white/[0.04]"
    >
      <div className="flex flex-col">
        <span className="text-[13px] font-medium text-ink">{label}</span>
        {hint && <span className="text-[11px] text-ink-3">{hint}</span>}
      </div>
      <span
        className={`flex h-6 w-11 shrink-0 items-center rounded-full p-0.5 transition-colors ${
          checked ? "bg-[#0A84FF]" : "bg-white/[0.16]"
        }`}
      >
        <span
          className={`h-5 w-5 rounded-full bg-white transition-transform ${
            checked ? "translate-x-5" : "translate-x-0"
          }`}
        />
      </span>
    </button>
  );
}

function ListEditor({
  title,
  items,
  placeholder,
  onChange,
}: {
  title: string;
  items: string[];
  placeholder: string;
  onChange: (next: string[]) => void;
}) {
  const [draft, setDraft] = useState("");
  const add = () => {
    const clean = draft.trim();
    if (!clean) return;
    if (!items.includes(clean)) onChange([...items, clean]);
    setDraft("");
  };
  return (
    <div className="flex flex-col gap-2">
      <span className="text-[12px] font-medium text-ink-2">{title}</span>
      <div className="flex gap-2">
        <input
          value={draft}
          onChange={(e) => setDraft(e.target.value)}
          onKeyDown={(e) => e.key === "Enter" && (e.preventDefault(), add())}
          placeholder={placeholder}
          className="content-input h-[38px] flex-1 px-3 font-mono text-[12px] placeholder:text-ink-3"
        />
        <button
          type="button"
          onClick={add}
          className="h-[38px] rounded-full border border-white/12 bg-white/[0.07] px-4 text-[11px] font-medium text-ink hover:bg-white/[0.12]"
        >
          + Add...
        </button>
      </div>
      <div className="flex flex-wrap gap-1.5">
        {items.length === 0 ? (
          <span className="text-[11px] text-ink-3">Empty</span>
        ) : (
          items.map((item) => (
            <span
              key={item}
              className="inline-flex items-center gap-1.5 rounded-full border border-white/12 bg-white/[0.06] px-2.5 py-1 font-mono text-[11px] text-ink"
            >
              {item}
              <button
                type="button"
                onClick={() => onChange(items.filter((x) => x !== item))}
                className="text-ink-3 hover:text-[#FF453A]"
              >
                ×
              </button>
            </span>
          ))
        )}
      </div>
    </div>
  );
}

// ───────────────────────────── subsections ─────────────────────────────

function InterfaceSection() {
  const snapshot = usePrismStore((s) => s.snapshot);
  const updateSettings = usePrismStore((s) => s.updateSettings);
  if (!snapshot) return null;
  const { settings } = snapshot;
  const iface = settings.interface;

  return (
    <div className="content-card flex flex-col gap-4 p-5">
      <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
        <label className="flex flex-col gap-1.5">
          <span className="text-[12px] font-medium text-ink-2">Language</span>
          <select
            value={iface.language}
            onChange={(e) => updateSettings({ interface: { ...iface, language: e.target.value } })}
            className="content-input h-[42px] px-3 text-[13px]"
          >
            <option value="en">English</option>
            <option value="ru">Русский</option>
          </select>
        </label>
        <label className="flex flex-col gap-1.5">
          <span className="text-[12px] font-medium text-ink-2">Theme</span>
          <select
            value={iface.theme}
            onChange={(e) => updateSettings({ interface: { ...iface, theme: e.target.value } })}
            className="content-input h-[42px] px-3 text-[13px]"
          >
            <option value="dark">Dark (Liquid Glass)</option>
          </select>
        </label>
        <label className="flex flex-col gap-1.5">
          <span className="text-[12px] font-medium text-ink-2">UI Scale ({iface.ui_scale}%)</span>
          <input
            type="range"
            min={100}
            max={150}
            step={5}
            value={iface.ui_scale}
            onChange={(e) => updateSettings({ interface: { ...iface, ui_scale: Number(e.target.value) } })}
            className="mt-2 accent-[#0A84FF]"
          />
        </label>
        <label className="flex flex-col gap-1.5">
          <span className="text-[12px] font-medium text-ink-2">Graphics Backend</span>
          <select
            value={iface.graphics_backend}
            onChange={(e) => updateSettings({ interface: { ...iface, graphics_backend: e.target.value } })}
            className="content-input h-[42px] px-3 text-[13px]"
          >
            <option value="auto">Auto (OS default)</option>
            <option value="hardware">Hardware Accelerated</option>
            <option value="software">Software</option>
          </select>
        </label>
      </div>
      <div className="border-t border-white/[0.06] pt-2">
        <SwitchRow
          label="Platform Plugin / Solid Glass Fallback"
          hint="Use higher-opacity solid canvas when Wayland/X11 compositor blur-behind is unavailable"
          checked={settings.solid_glass_fallback}
          onChange={(v) => updateSettings({ solid_glass_fallback: v })}
        />
        <SwitchRow
          label="Privacy Mode"
          hint="Mask server names, endpoints, and subscription URLs across UI and tray"
          checked={settings.privacy_mode}
          onChange={(v) => updateSettings({ privacy_mode: v })}
        />
      </div>
    </div>
  );
}

function TunnelSection() {
  const snapshot = usePrismStore((s) => s.snapshot);
  const updateSettings = usePrismStore((s) => s.updateSettings);
  const pushToast = usePrismStore((s) => s.pushToast);
  if (!snapshot) return null;
  const { settings } = snapshot;
  const tun = settings.tunnel;
  const perApp = settings.per_app;

  const copyText = async (txt: string, label: string) => {
    await writeText(txt);
    pushToast("success", `${label} copied`);
  };

  return (
    <div className="flex flex-col gap-4">
      {/* User-Agent + Flags */}
      <section className="content-card flex flex-col gap-3 p-5">
        <h3 className="text-[14px] font-semibold text-ink">Tunnel & Subscription Headers</h3>
        <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
          <label className="flex flex-col gap-1.5">
            <span className="text-[12px] font-medium text-ink-2">User-Agent Preset</span>
            <select
              value={tun.user_agent_preset}
              onChange={(e) => updateSettings({ tunnel: { ...tun, user_agent_preset: e.target.value } })}
              className="content-input h-[42px] px-3 text-[13px]"
            >
              {UA_PRESETS.map((p) => (
                <option key={p.id} value={p.id}>
                  {p.label}
                </option>
              ))}
            </select>
          </label>
          <label className="flex flex-col gap-1.5">
            <span className="text-[12px] font-medium text-ink-2">Preferred IP Type</span>
            <select
              value={tun.preferred_ip_type}
              onChange={(e) => updateSettings({ tunnel: { ...tun, preferred_ip_type: e.target.value } })}
              className="content-input h-[42px] px-3 text-[13px]"
            >
              <option value="auto">Auto</option>
              <option value="ipv4">IPv4</option>
              <option value="ipv6">IPv6</option>
            </select>
          </label>
        </div>
        {tun.user_agent_preset === "custom" && (
          <input
            value={tun.custom_user_agent}
            onChange={(e) => updateSettings({ tunnel: { ...tun, custom_user_agent: e.target.value } })}
            placeholder="Custom User-Agent header"
            className="content-input h-[40px] px-3 font-mono text-[12px]"
          />
        )}
        <div className="border-t border-white/[0.06] pt-2">
          <SwitchRow
            label="Enable Fragmentation"
            hint="Fragment TLS ClientHello packets (xray dialerProxy)"
            checked={tun.enable_fragmentation}
            onChange={(v) => updateSettings({ tunnel: { ...tun, enable_fragmentation: v } })}
          />
          <SwitchRow
            label="Enable Multiplexer"
            hint="Multiplex connections (sing-box h2mux / xray mux)"
            checked={tun.enable_multiplexer}
            onChange={(v) => updateSettings({ tunnel: { ...tun, enable_multiplexer: v } })}
          />
          <SwitchRow
            label="Allow LAN Connections"
            hint="Bind local SOCKS5/HTTP inbounds to 0.0.0.0 instead of 127.0.0.1"
            checked={tun.allow_lan}
            onChange={(v) => updateSettings({ tunnel: { ...tun, allow_lan: v } })}
          />
        </div>
      </section>

      {/* Inbounds */}
      <section className="content-card flex flex-col gap-4 p-5">
        <h3 className="text-[14px] font-semibold text-ink">Inbounds</h3>

        <div className="grid grid-cols-1 gap-4 md:grid-cols-2">
          {/* SOCKS5 */}
          <div className="flex flex-col gap-2.5 rounded-[12px] border border-white/[0.08] bg-black/25 p-3.5">
            <span className="text-[13px] font-semibold text-ink">SOCKS5 Inbound</span>
            <div className="grid grid-cols-2 gap-2">
              <label className="flex flex-col gap-1 text-[11px] text-ink-2">
                Port
                <input
                  type="number"
                  min={1024}
                  max={65535}
                  value={tun.socks.port}
                  onChange={(e) =>
                    updateSettings({
                      tunnel: { ...tun, socks: { ...tun.socks, port: Number(e.target.value) || 10808 } },
                    })
                  }
                  className="content-input h-[38px] px-2.5 font-mono text-[12px]"
                />
              </label>
              <label className="flex flex-col gap-1 text-[11px] text-ink-2">
                Auth Mode
                <select
                  value={tun.socks.auth_mode}
                  onChange={(e) =>
                    updateSettings({
                      tunnel: {
                        ...tun,
                        socks: { ...tun.socks, auth_mode: e.target.value as InboundAuthMode },
                      },
                    })
                  }
                  className="content-input h-[38px] px-2 text-[12px]"
                >
                  <option value="none">None</option>
                  <option value="auto">Auto</option>
                  <option value="custom">Custom</option>
                </select>
              </label>
            </div>
            {tun.socks.auth_mode !== "none" && (
              <div className="flex flex-col gap-2">
                <div className="flex gap-1.5">
                  <input
                    value={tun.socks.username}
                    readOnly={tun.socks.auth_mode === "auto"}
                    onChange={(e) =>
                      updateSettings({
                        tunnel: { ...tun, socks: { ...tun.socks, username: e.target.value } },
                      })
                    }
                    placeholder="Username"
                    className="content-input h-[36px] flex-1 px-2.5 font-mono text-[11px]"
                  />
                  <button
                    onClick={() => copyText(tun.socks.username, "Username")}
                    className="hit-target flex items-center justify-center rounded-[10px] bg-white/[0.06] text-ink-2 hover:text-ink"
                  >
                    <Copy className="h-3.5 w-3.5" />
                  </button>
                </div>
                <div className="flex gap-1.5">
                  <input
                    value={tun.socks.password}
                    readOnly={tun.socks.auth_mode === "auto"}
                    onChange={(e) =>
                      updateSettings({
                        tunnel: { ...tun, socks: { ...tun.socks, password: e.target.value } },
                      })
                    }
                    placeholder="Password"
                    className="content-input h-[36px] flex-1 px-2.5 font-mono text-[11px]"
                  />
                  <button
                    onClick={() => copyText(tun.socks.password, "Password")}
                    className="hit-target flex items-center justify-center rounded-[10px] bg-white/[0.06] text-ink-2 hover:text-ink"
                  >
                    <Copy className="h-3.5 w-3.5" />
                  </button>
                  {tun.socks.auth_mode === "auto" && (
                    <button
                      onClick={() => api.regenerateInboundCredentials("socks")}
                      className="hit-target flex items-center justify-center rounded-[10px] bg-white/[0.06] text-ink-2 hover:text-ink"
                      title="Regenerate"
                    >
                      <RefreshCw className="h-3.5 w-3.5" />
                    </button>
                  )}
                </div>
              </div>
            )}
          </div>

          {/* HTTP */}
          <div className="flex flex-col gap-2.5 rounded-[12px] border border-white/[0.08] bg-black/25 p-3.5">
            <div className="flex items-center justify-between">
              <span className="text-[13px] font-semibold text-ink">HTTP Inbound</span>
              <button
                onClick={() =>
                  updateSettings({
                    tunnel: { ...tun, http: { ...tun.http, enabled: !tun.http.enabled } },
                  })
                }
                className={`rounded-full px-2.5 py-0.5 text-[11px] font-medium ${
                  tun.http.enabled ? "bg-[#30D158]/20 text-[#7DE89A]" : "bg-white/[0.08] text-ink-3"
                }`}
              >
                {tun.http.enabled ? "Enabled" : "Disabled"}
              </button>
            </div>
            <div className="grid grid-cols-2 gap-2">
              <label className="flex flex-col gap-1 text-[11px] text-ink-2">
                Port
                <input
                  type="number"
                  min={1024}
                  max={65535}
                  value={tun.http.port}
                  onChange={(e) =>
                    updateSettings({
                      tunnel: { ...tun, http: { ...tun.http, port: Number(e.target.value) || 10809 } },
                    })
                  }
                  className="content-input h-[38px] px-2.5 font-mono text-[12px]"
                />
              </label>
              <label className="flex flex-col gap-1 text-[11px] text-ink-2">
                Auth Mode
                <select
                  value={tun.http.auth_mode}
                  onChange={(e) =>
                    updateSettings({
                      tunnel: {
                        ...tun,
                        http: { ...tun.http, auth_mode: e.target.value as InboundAuthMode },
                      },
                    })
                  }
                  className="content-input h-[38px] px-2 text-[12px]"
                >
                  <option value="none">None</option>
                  <option value="auto">Auto</option>
                  <option value="custom">Custom</option>
                </select>
              </label>
            </div>
            {tun.http.auth_mode !== "none" && (
              <div className="flex gap-1.5">
                <input
                  value={tun.http.password}
                  readOnly={tun.http.auth_mode === "auto"}
                  onChange={(e) =>
                    updateSettings({
                      tunnel: { ...tun, http: { ...tun.http, password: e.target.value } },
                    })
                  }
                  placeholder="Password"
                  className="content-input h-[36px] flex-1 px-2.5 font-mono text-[11px]"
                />
                <button
                  onClick={() => copyText(tun.http.password, "HTTP password")}
                  className="hit-target flex items-center justify-center rounded-[10px] bg-white/[0.06] text-ink-2 hover:text-ink"
                >
                  <Copy className="h-3.5 w-3.5" />
                </button>
                {tun.http.auth_mode === "auto" && (
                  <button
                    onClick={() => api.regenerateInboundCredentials("http")}
                    className="hit-target flex items-center justify-center rounded-[10px] bg-white/[0.06] text-ink-2 hover:text-ink"
                    title="Regenerate"
                  >
                    <RefreshCw className="h-3.5 w-3.5" />
                  </button>
                )}
              </div>
            )}
          </div>
        </div>
      </section>

      {/* Blocklist */}
      <section className="content-card flex flex-col gap-3 p-5">
        <h3 className="text-[14px] font-semibold text-ink">Per-App Blocklist</h3>
        <ListEditor
          title="Blocked Apps (Traffic dropped in sing-box TUN mode)"
          items={perApp.blocked_apps}
          placeholder="e.g. telemetry-app or /usr/bin/tracker"
          onChange={(blocked_apps) => updateSettings({ per_app: { ...perApp, blocked_apps } })}
        />
      </section>

      {/* Full Happ Routing JSON Editor + Per-App Proxy Modes */}
      <RoutingPanel />
    </div>
  );
}

function AdvancedSection() {
  const snapshot = usePrismStore((s) => s.snapshot);
  const updateSettings = usePrismStore((s) => s.updateSettings);
  if (!snapshot) return null;
  const { settings } = snapshot;
  const adv = settings.advanced;
  const patch = (partial: Partial<typeof adv>) =>
    updateSettings({ advanced: { ...adv, ...partial } });

  return (
    <div className="flex flex-col gap-4">
      <section className="content-card flex flex-col gap-1 p-5">
        <h3 className="mb-1 text-[14px] font-semibold text-ink">DNS, Sniffing & System</h3>
        <SwitchRow label="Use Local DNS" checked={adv.use_local_dns} onChange={(v) => patch({ use_local_dns: v })} />
        <SwitchRow label="Use DNS from JSON" checked={adv.use_dns_from_json} onChange={(v) => patch({ use_dns_from_json: v })} />
        <SwitchRow label="Enable Server Resolving" checked={adv.enable_server_resolving} onChange={(v) => patch({ enable_server_resolving: v })} />
        <SwitchRow label="Packet Sniffing" checked={adv.packet_sniffing} onChange={(v) => patch({ packet_sniffing: v })} />
        <SwitchRow label="Launch at Startup" checked={adv.launch_at_startup} onChange={(v) => patch({ launch_at_startup: v })} />
        <SwitchRow label="System Proxy" checked={adv.system_proxy} onChange={(v) => patch({ system_proxy: v })} />
        <SwitchRow label="Bypass Local Addresses" checked={adv.bypass_local_addresses} onChange={(v) => patch({ bypass_local_addresses: v })} />
      </section>

      <section className="content-card flex flex-col gap-4 p-5">
        <h3 className="text-[14px] font-semibold text-ink">Exclusions & Routes</h3>
        <ListEditor
          title="System Proxy Exclusions"
          items={adv.system_proxy_exclusions}
          placeholder="localhost, 127.*, *.local"
          onChange={(system_proxy_exclusions) => patch({ system_proxy_exclusions })}
        />
        <ListEditor
          title="Excluded Routes (CIDR)"
          items={adv.excluded_routes}
          placeholder="e.g. 10.0.0.0/8"
          onChange={(excluded_routes) => patch({ excluded_routes })}
        />
      </section>

      <section className="content-card flex flex-col gap-3 p-5">
        <h3 className="text-[14px] font-semibold text-ink">TUN Configuration</h3>
        <SwitchRow label="TUN Enabled" checked={adv.tun_enabled} onChange={(v) => patch({ tun_enabled: v })} />
        <SwitchRow label="Enable DNS for TUN" checked={adv.enable_dns_for_tun} onChange={(v) => patch({ enable_dns_for_tun: v })} />
        <div className="grid grid-cols-1 gap-3 sm:grid-cols-3">
          <label className="flex flex-col gap-1.5 text-[11px] text-ink-2">
            TUN Provider
            <select
              value={settings.core_backend}
              onChange={(e) => updateSettings({ core_backend: e.target.value as CoreBackend })}
              className="content-input h-[40px] px-3 text-[12px]"
            >
              <option value="sing-box">Sing-box</option>
              <option value="xray">Xray TUN</option>
              <option value="tun2proxy">tun2proxy</option>
            </select>
          </label>
          <label className="flex flex-col gap-1.5 text-[11px] text-ink-2">
            TUN Stack
            <select
              value={adv.tun_stack}
              onChange={(e) => patch({ tun_stack: e.target.value })}
              className="content-input h-[40px] px-3 text-[12px]"
            >
              <option value="mixed">Mixed</option>
              <option value="system">System</option>
              <option value="gvisor">gVisor</option>
            </select>
          </label>
          <label className="flex flex-col gap-1.5 text-[11px] text-ink-2">
            TUN Config Preset
            <select
              value={adv.tun_config_preset}
              onChange={(e) => patch({ tun_config_preset: e.target.value })}
              className="content-input h-[40px] px-3 text-[12px]"
            >
              <option value="default">Default</option>
              <option value="strict">Strict</option>
              <option value="minimal">Minimal</option>
            </select>
          </label>
        </div>
      </section>
    </div>
  );
}

function SubscriptionsSection() {
  const snapshot = usePrismStore((s) => s.snapshot);
  const updateSettings = usePrismStore((s) => s.updateSettings);
  const pushToast = usePrismStore((s) => s.pushToast);
  const [customMinutes, setCustomMinutes] = useState("");
  if (!snapshot) return null;
  const { settings } = snapshot;

  const applyCustom = () => {
    const val = Number.parseInt(customMinutes, 10);
    if (Number.isNaN(val) || val < 15 || val > 1440) {
      pushToast("warn", "Enter 15 to 1440 minutes (or Off).");
      return;
    }
    updateSettings({ auto_update_interval_minutes: val });
    setCustomMinutes("");
  };

  return (
    <div className="content-card flex flex-col gap-4 p-5">
      <SwitchRow
        label="Disallow duplicate servers"
        hint="Skip servers matching an existing protocol, host, port and credential key"
        checked={settings.disallow_duplicate_servers}
        onChange={(v) => updateSettings({ disallow_duplicate_servers: v })}
      />
      <div className="border-t border-white/[0.06] pt-3">
        <div className="mb-2 flex items-center justify-between">
          <span className="text-[13px] font-medium text-ink">Auto-update Interval</span>
          <span className="rounded-full bg-white/[0.08] px-3 py-0.5 font-mono text-[11px] text-ink">
            {formatInterval(settings.auto_update_interval_minutes)}
          </span>
        </div>
        <div className="flex flex-wrap items-center gap-1.5">
          {INTERVAL_PRESETS.map((mins) => (
            <button
              key={mins}
              onClick={() => updateSettings({ auto_update_interval_minutes: mins })}
              className={`h-[40px] min-w-[52px] rounded-full border px-3 text-[12px] font-medium ${
                settings.auto_update_interval_minutes === mins
                  ? "border-[#0A84FF]/50 bg-[#0A84FF]/22 text-ink"
                  : "border-white/[0.08] bg-white/[0.04] text-ink-2 hover:bg-white/[0.09]"
              }`}
            >
              {formatInterval(mins)}
            </button>
          ))}
          <input
            type="number"
            min={15}
            max={1440}
            value={customMinutes}
            onChange={(e) => setCustomMinutes(e.target.value)}
            placeholder="Custom min"
            className="content-input ml-auto h-[40px] w-[112px] px-3 font-mono text-[12px]"
          />
          <button
            onClick={applyCustom}
            className="h-[40px] rounded-full border border-white/12 bg-white/[0.07] px-3.5 text-[11px] font-medium text-ink"
          >
            Set
          </button>
        </div>
      </div>
    </div>
  );
}

function PingSection() {
  const snapshot = usePrismStore((s) => s.snapshot);
  const updateSettings = usePrismStore((s) => s.updateSettings);
  if (!snapshot) return null;
  const p = snapshot.settings.ping;
  const patch = (partial: Partial<typeof p>) => updateSettings({ ping: { ...p, ...partial } });

  const types: { id: PingType; label: string }[] = [
    { id: "proxy_get", label: "via Proxy GET" },
    { id: "proxy_head", label: "via Proxy HEAD" },
    { id: "tcp", label: "TCP" },
    { id: "icmp", label: "ICMP" },
  ];

  return (
    <div className="content-card flex flex-col gap-4 p-5">
      <div>
        <span className="mb-2 block text-[12px] font-medium text-ink-2">Ping Type</span>
        <div className="flex flex-wrap gap-2">
          {types.map((t) => (
            <button
              key={t.id}
              onClick={() => patch({ ping_type: t.id })}
              className={`h-[40px] rounded-full border px-4 text-[12px] font-medium ${
                p.ping_type === t.id
                  ? "border-[#0A84FF]/50 bg-[#0A84FF]/22 text-ink"
                  : "border-white/[0.08] bg-white/[0.04] text-ink-2 hover:bg-white/[0.08]"
              }`}
            >
              {t.label}
            </button>
          ))}
        </div>
      </div>

      <div className="grid grid-cols-1 gap-3 sm:grid-cols-3">
        <label className="flex flex-col gap-1.5 text-[12px] text-ink-2">
          Proxy Ping Mode
          <select
            value={p.proxy_mode}
            onChange={(e) => patch({ proxy_mode: e.target.value as ProxyPingMode })}
            className="content-input h-[42px] px-3 text-[13px]"
          >
            <option value="default">default</option>
            <option value="double">double</option>
            <option value="keepalive">keepalive</option>
          </select>
        </label>
        <label className="flex flex-col gap-1.5 text-[12px] text-ink-2">
          Max Concurrent Servers
          <input
            type="number"
            min={1}
            max={64}
            value={p.max_concurrent}
            onChange={(e) => patch({ max_concurrent: Number(e.target.value) || 10 })}
            className="content-input h-[42px] px-3 font-mono text-[13px]"
          />
        </label>
        <label className="flex flex-col gap-1.5 text-[12px] text-ink-2">
          Display Mode
          <select
            value={p.display_mode}
            onChange={(e) => patch({ display_mode: e.target.value as PingDisplayMode })}
            className="content-input h-[42px] px-3 text-[13px]"
          >
            <option value="time">Time (ms)</option>
            <option value="icon">Icon</option>
          </select>
        </label>
      </div>

      <label className="flex flex-col gap-1.5 text-[12px] text-ink-2">
        Test URL
        <input
          value={p.test_url}
          onChange={(e) => patch({ test_url: e.target.value })}
          className="content-input h-[42px] px-3 font-mono text-[12px]"
        />
      </label>
    </div>
  );
}

function CoresSection() {
  const snapshot = usePrismStore((s) => s.snapshot);
  const progressMap = usePrismStore((s) => s.downloadProgress);
  const downloadCore = usePrismStore((s) => s.downloadCore);
  const grantTunPrivilege = usePrismStore((s) => s.grantTunPrivilege);
  const redetectCores = usePrismStore((s) => s.redetectCores);
  const updateSettings = usePrismStore((s) => s.updateSettings);
  const [pathDrafts, setPathDrafts] = useState<Partial<Record<CoreBackend, string>>>({});
  if (!snapshot) return null;

  return (
    <div className="content-card flex flex-col gap-3 p-5">
      <div className="flex items-center justify-between gap-2">
        <div>
          <h3 className="text-[14px] font-semibold text-ink">Pre-Bundled Cores & Updater</h3>
          <p className="text-[11px] text-ink-2">
            Prism ships with bundled sidecars in `src-tauri/binaries/`. Use Update to pull newer GitHub releases anytime.
          </p>
        </div>
        <button
          onClick={redetectCores}
          className="inline-flex h-[40px] items-center gap-1.5 rounded-full border border-white/12 bg-white/[0.06] px-4 text-[11px] font-medium text-ink hover:bg-white/[0.11]"
        >
          <RefreshCw className="h-3.5 w-3.5" />
          Re-scan
        </button>
      </div>

      <div className="flex flex-col gap-3">
        {snapshot.cores.map((core) => {
          const prog = progressMap[core.backend];
          const busy = prog && ["fetching_release", "downloading", "extracting"].includes(prog.stage);
          const draft = pathDrafts[core.backend] ?? snapshot.settings.custom_core_paths[core.backend] ?? "";

          return (
            <div key={core.backend} className="rounded-[12px] border border-white/[0.08] bg-black/25 p-4">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <div className="flex flex-wrap items-center gap-2">
                  {core.available ? (
                    <CheckCircle2 className="h-4 w-4 text-[#30D158]" />
                  ) : (
                    <ShieldAlert className="h-4 w-4 text-[#FF453A]" />
                  )}
                  <span className="font-mono text-[13px] font-semibold text-ink">{core.backend}</span>
                  <span
                    className={`rounded-[6px] px-2 py-0.5 text-[11px] font-medium ${
                      core.available ? "bg-[#30D158]/15 text-[#7DE89A]" : "bg-[#FF453A]/15 text-[#FF8A80]"
                    }`}
                  >
                    {core.available ? core.version ?? "Installed" : "Not Found"}
                  </span>
                  <span className="rounded-[6px] bg-white/[0.07] px-2 py-0.5 text-[11px] capitalize text-ink-2">
                    {core.source}
                  </span>
                </div>

                <div className="flex items-center gap-2">
                  {core.available && !core.has_tun_privilege && snapshot.platform === "linux" && (
                    <button
                      onClick={() => grantTunPrivilege(core.backend)}
                      className="inline-flex h-[36px] items-center gap-1.5 rounded-full border border-[#FF9F0A]/40 bg-[#FF9F0A]/15 px-3 text-[11px] font-medium text-[#FFD08A] hover:bg-[#FF9F0A]/25"
                    >
                      <Shield className="h-3.5 w-3.5" />
                      Grant TUN Access
                    </button>
                  )}
                  <motion.button
                    whileTap={{ scale: 0.95 }}
                    disabled={!!busy}
                    onClick={() => downloadCore(core.backend)}
                    className="inline-flex h-[36px] items-center gap-1.5 rounded-full border border-[#0A84FF]/45 bg-[#0A84FF]/20 px-3.5 text-[11px] font-semibold text-ink hover:bg-[#0A84FF]/32 disabled:opacity-50"
                  >
                    {busy ? <Loader2 className="h-3.5 w-3.5 animate-spin" /> : <Download className="h-3.5 w-3.5" />}
                    {core.available ? "Update Latest" : "Download / Install"}
                  </motion.button>
                </div>
              </div>

              {prog && prog.stage !== "done" && (
                <div className="mt-2.5 flex flex-col gap-1">
                  <div className="flex items-center justify-between text-[11px] text-ink-2">
                    <span>{prog.message}</span>
                    <span className="font-mono">
                      {prog.percent !== null
                        ? `${prog.percent}%`
                        : formatBytes(prog.downloaded_bytes)}
                    </span>
                  </div>
                  <div className="h-1.5 overflow-hidden rounded-full bg-white/[0.08]">
                    <div
                      className="h-full rounded-full bg-[#0A84FF] transition-all"
                      style={{ width: `${prog.percent ?? 35}%` }}
                    />
                  </div>
                </div>
              )}

              {core.path && <p className="selectable mt-1.5 font-mono text-[11px] text-ink-3">{core.path}</p>}
              <p className="selectable mt-1 text-[11px] text-ink-2">{core.privilege_hint}</p>

              <div className="mt-2.5 flex gap-2">
                <input
                  value={draft}
                  onChange={(e) => setPathDrafts((d) => ({ ...d, [core.backend]: e.target.value }))}
                  placeholder={`Custom path override for ${core.backend}`}
                  className="content-input h-[36px] flex-1 px-3 font-mono text-[11px] placeholder:text-ink-3"
                />
                <button
                  onClick={() => updateSettings({ custom_core_paths: { [core.backend]: draft } })}
                  className="h-[36px] rounded-full border border-white/12 bg-white/[0.06] px-4 text-[11px] font-medium text-ink hover:bg-white/[0.11]"
                >
                  Apply
                </button>
              </div>
            </div>
          );
        })}
      </div>
    </div>
  );
}

function LogsSection() {
  const snapshot = usePrismStore((s) => s.snapshot);
  const updateSettings = usePrismStore((s) => s.updateSettings);
  if (!snapshot) return null;

  return (
    <div className="content-card flex flex-col gap-3 p-5">
      <h3 className="text-[14px] font-semibold text-ink">Core Log Level</h3>
      <p className="text-[11px] text-ink-2">
        Applies to generated `sing-box` / `xray` configs on next connect.
      </p>
      <div className="flex flex-wrap gap-2">
        {LOG_LEVELS.map((lv) => (
          <button
            key={lv}
            onClick={() => updateSettings({ log_level: lv })}
            className={`h-[40px] min-w-[72px] rounded-full border px-4 text-[12px] font-medium capitalize ${
              snapshot.settings.log_level === lv
                ? "border-[#0A84FF]/50 bg-[#0A84FF]/22 text-ink"
                : "border-white/[0.08] bg-white/[0.04] text-ink-2 hover:bg-white/[0.08]"
            }`}
          >
            {lv}
          </button>
        ))}
      </div>
    </div>
  );
}

function ResetSection() {
  const pushToast = usePrismStore((s) => s.pushToast);
  const [confirmAction, setConfirmAction] = useState<{
    title: string;
    desc: string;
    run: () => Promise<void>;
    danger?: boolean;
  } | null>(null);

  useEffect(() => {
    if (!confirmAction) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") setConfirmAction(null);
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [confirmAction]);

  const actions = [
    {
      title: "Reset User Data",
      desc: "Deletes all servers, subscriptions, and custom routing profiles.",
      danger: true,
      run: () => api.resetUserData(),
    },
    {
      title: "Reset Settings",
      desc: "Restores all interface, tunnel, DNS, ping, and log settings to defaults.",
      danger: false,
      run: () => api.resetSettings(),
    },
    {
      title: "Reset TUN Configuration",
      desc: "Resets TUN stack, preset, DNS hijack, and excluded routes.",
      danger: false,
      run: () => api.resetTunConfig(),
    },
    {
      title: "Restart Background Service",
      desc: "Cleans orphan core processes, re-detects binaries, and reconnects if active.",
      danger: false,
      run: () => api.restartBackgroundService(),
    },
  ];

  return (
    <div className="content-card flex flex-col gap-2.5 p-5">
      {actions.map((a) => (
        <div
          key={a.title}
          className="content-row flex flex-wrap items-center justify-between gap-3 px-4 py-3"
        >
          <div>
            <p className="text-[13px] font-semibold text-ink">{a.title}</p>
            <p className="text-[11px] text-ink-2">{a.desc}</p>
          </div>
          <button
            onClick={() => setConfirmAction(a)}
            className={`inline-flex h-[40px] items-center gap-1.5 rounded-full border px-4 text-[12px] font-medium ${
              a.danger
                ? "border-[#FF453A]/40 bg-[#FF453A]/15 text-[#FF8A80] hover:bg-[#FF453A]/25"
                : "border-white/12 bg-white/[0.06] text-ink hover:bg-white/[0.12]"
            }`}
          >
            {a.danger ? <Trash2 className="h-3.5 w-3.5" /> : <RotateCcw className="h-3.5 w-3.5" />}
            Run
          </button>
        </div>
      ))}

      <AnimatePresence>
        {confirmAction && (
          <motion.div
            initial={{ opacity: 0 }}
            animate={{ opacity: 1 }}
            exit={{ opacity: 0 }}
            onClick={() => setConfirmAction(null)}
            className="fixed inset-0 z-50 flex items-center justify-center bg-black/65 p-6"
          >
            <motion.div
              initial={{ opacity: 0, scale: 0.96 }}
              animate={{ opacity: 1, scale: 1 }}
              exit={{ opacity: 0, scale: 0.96 }}
              onClick={(e) => e.stopPropagation()}
              className="glass-regular flex w-full max-w-[420px] flex-col gap-4 rounded-[18px] p-5"
            >
              <div className="flex items-start gap-3">
                <AlertTriangle className="mt-0.5 h-5 w-5 shrink-0 text-[#FF9F0A]" />
                <div>
                  <h3 className="text-[15px] font-semibold text-ink">{confirmAction.title}?</h3>
                  <p className="mt-1 text-[12px] text-ink-2">{confirmAction.desc}</p>
                </div>
              </div>
              <div className="flex justify-end gap-2">
                <button
                  onClick={() => setConfirmAction(null)}
                  className="h-[40px] rounded-full border border-white/12 bg-white/[0.06] px-4 text-[12px] font-medium text-ink"
                >
                  Cancel
                </button>
                <button
                  onClick={async () => {
                    try {
                      await confirmAction.run();
                    } catch (e) {
                      pushToast("error", String(e));
                    } finally {
                      setConfirmAction(null);
                    }
                  }}
                  className={`h-[40px] rounded-full px-5 text-[12px] font-semibold text-ink ${
                    confirmAction.danger ? "bg-[#FF453A]/35 border border-[#FF453A]/55" : "bg-[#0A84FF]/35 border border-[#0A84FF]/55"
                  }`}
                >
                  Confirm
                </button>
              </div>
            </motion.div>
          </motion.div>
        )}
      </AnimatePresence>
    </div>
  );
}
