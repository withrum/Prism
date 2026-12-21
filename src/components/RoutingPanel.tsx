import { useEffect, useState } from "react";
import { motion } from "framer-motion";
import { AlertCircle, CheckCircle2, Plus, Save, Search, Trash2, Wand2, X } from "lucide-react";
import { api } from "../lib/tauri";
import { usePrismStore } from "../store/usePrismStore";
import type { InstalledApp, PerAppMode, RoutingProfile } from "../types/prism";

const PER_APP_MODES: { id: PerAppMode; label: string }[] = [
  { id: "system_default", label: "System Default" },
  { id: "only_selected", label: "Only Selected Apps" },
  { id: "bypass_selected", label: "Bypass Selected Apps" },
];

function stripMeta(p: RoutingProfile): string {
  const { id: _id, source: _src, ...rest } = p;
  return JSON.stringify(rest, null, 2);
}

export function RoutingPanel() {
  const snapshot = usePrismStore((s) => s.snapshot);
  const updateSettings = usePrismStore((s) => s.updateSettings);
  const pushToast = usePrismStore((s) => s.pushToast);

  const [jsonText, setJsonText] = useState("");
  const [validError, setValidError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);

  const [installedApps, setInstalledApps] = useState<InstalledApp[]>([]);
  const [appQuery, setAppQuery] = useState("");
  const [manualApp, setManualApp] = useState("");
  const [appsLoaded, setAppsLoaded] = useState(false);

  const profiles = snapshot?.routing_profiles ?? [];
  const settings = snapshot?.settings;
  const activeProfile =
    profiles.find((p) => p.id === settings?.active_routing_id) ?? profiles[0] ?? null;

  useEffect(() => {
    if (activeProfile) {
      setJsonText(stripMeta(activeProfile));
      setValidError(null);
    }
  }, [activeProfile?.id]);

  // Live backend validation of the Happ JSON editor.
  useEffect(() => {
    if (!jsonText.trim()) return;
    const t = setTimeout(async () => {
      try {
        await api.validateRoutingJson(jsonText);
        setValidError(null);
      } catch (e) {
        setValidError(String(e));
      }
    }, 300);
    return () => clearTimeout(t);
  }, [jsonText]);

  const loadApps = async () => {
    if (appsLoaded) return;
    try {
      const list = await api.discoverInstalledApps();
      setInstalledApps(list);
      setAppsLoaded(true);
    } catch (e) {
      pushToast("error", String(e));
    }
  };

  if (!snapshot || !settings) return null;

  const perApp = settings.per_app;
  const toggleApp = (proc: string) => {
    const exists = perApp.selected_apps.includes(proc);
    const next = exists
      ? perApp.selected_apps.filter((a) => a !== proc)
      : [...perApp.selected_apps, proc];
    updateSettings({ per_app: { ...perApp, selected_apps: next } });
  };

  const addManualApp = () => {
    const clean = manualApp.trim();
    if (!clean) return;
    if (!perApp.selected_apps.includes(clean)) {
      updateSettings({ per_app: { ...perApp, selected_apps: [...perApp.selected_apps, clean] } });
    }
    setManualApp("");
  };

  const handleSave = async (asNew: boolean) => {
    setSaving(true);
    try {
      await api.saveRoutingProfile(jsonText, asNew ? null : activeProfile?.id ?? null);
    } catch (e) {
      pushToast("error", String(e));
    } finally {
      setSaving(false);
    }
  };

  const handleFormat = () => {
    try {
      setJsonText(JSON.stringify(JSON.parse(jsonText), null, 2));
      setValidError(null);
    } catch (e) {
      setValidError(String(e));
    }
  };

  const filteredApps = installedApps.filter(
    (a) =>
      a.name.toLowerCase().includes(appQuery.toLowerCase()) ||
      a.process.toLowerCase().includes(appQuery.toLowerCase()),
  );

  return (
    <div className="flex min-h-0 flex-1 flex-col gap-4 overflow-y-auto pr-1">
      {/* Happ JSON routing editor */}
      <section className="content-card flex flex-col gap-3 p-5">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div>
            <h2 className="text-[14px] font-semibold text-ink">Routing Rules (Happ JSON)</h2>
            <p className="text-[11px] text-ink-2">
              Compiled into `sing-box` / `xray` rules. Subscription-embedded routing profiles appear here automatically.
            </p>
          </div>
          <motion.button
            whileTap={{ scale: 0.95 }}
            onClick={() => updateSettings({ routing_enabled: !settings.routing_enabled })}
            className={`inline-flex h-[44px] items-center gap-2 rounded-full border px-4 text-[12px] font-semibold transition-colors ${
              settings.routing_enabled
                ? "border-[#64D2FF]/50 bg-[#64D2FF]/15 text-[#64D2FF]"
                : "border-white/12 bg-white/[0.05] text-ink-2"
            }`}
          >
            <span
              className="h-2 w-2 rounded-full"
              style={{ backgroundColor: settings.routing_enabled ? "#64D2FF" : "rgba(235,235,245,0.36)" }}
            />
            {settings.routing_enabled ? "Routing Enabled" : "Routing Bypassed"}
          </motion.button>
        </div>

        {/* Profile pills */}
        <div className="flex flex-wrap items-center gap-1.5">
          {profiles.map((p) => {
            const active = activeProfile?.id === p.id;
            const tag =
              p.source.type === "subscription"
                ? " · Sub"
                : p.source.type === "default"
                  ? " · Default"
                  : "";
            return (
              <button
                key={p.id}
                onClick={() => api.selectRoutingProfile(p.id)}
                className={`h-[34px] rounded-full border px-3 text-[11px] font-medium transition-colors ${
                  active
                    ? "border-[#0A84FF]/45 bg-[#0A84FF]/20 text-ink"
                    : "border-white/[0.08] bg-white/[0.03] text-ink-2 hover:bg-white/[0.07]"
                }`}
              >
                {p.Name}
                <span className="text-ink-3">{tag}</span>
              </button>
            );
          })}
        </div>

        <textarea
          value={jsonText}
          onChange={(e) => setJsonText(e.target.value)}
          spellCheck={false}
          className="content-input selectable h-[210px] w-full resize-y p-3.5 font-mono text-[11.5px] leading-relaxed"
        />

        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex items-center gap-1.5 text-[11px]">
            {validError ? (
              <>
                <AlertCircle className="h-4 w-4 text-[#FF453A]" />
                <span className="selectable text-[#FF8A80]">{validError}</span>
              </>
            ) : (
              <>
                <CheckCircle2 className="h-4 w-4 text-[#30D158]" />
                <span className="text-[#7DE89A]">Valid Happ routing JSON</span>
              </>
            )}
          </div>
          <div className="flex items-center gap-2">
            <button
              onClick={handleFormat}
              className="inline-flex h-[40px] items-center gap-1.5 rounded-full border border-white/10 bg-white/[0.05] px-3.5 text-[11px] font-medium text-ink-2 hover:bg-white/[0.1] hover:text-ink"
            >
              <Wand2 className="h-3.5 w-3.5" />
              Format
            </button>
            {activeProfile && activeProfile.id !== "default" && (
              <button
                onClick={() => api.deleteRoutingProfile(activeProfile.id).catch((e) => pushToast("error", String(e)))}
                className="inline-flex h-[40px] items-center gap-1.5 rounded-full border border-[#FF453A]/30 bg-[#FF453A]/10 px-3.5 text-[11px] font-medium text-[#FF8A80] hover:bg-[#FF453A]/20"
              >
                <Trash2 className="h-3.5 w-3.5" />
                Delete
              </button>
            )}
            <button
              disabled={saving || !!validError}
              onClick={() => handleSave(true)}
              className="inline-flex h-[40px] items-center gap-1.5 rounded-full border border-white/12 bg-white/[0.06] px-4 text-[11px] font-medium text-ink hover:bg-white/[0.11] disabled:opacity-40"
            >
              <Plus className="h-3.5 w-3.5" />
              Save as New
            </button>
            <button
              disabled={saving || !!validError}
              onClick={() => handleSave(false)}
              className="inline-flex h-[40px] items-center gap-1.5 rounded-full border border-[#0A84FF]/50 bg-[#0A84FF]/22 px-4 text-[11px] font-semibold text-ink hover:bg-[#0A84FF]/32 disabled:opacity-40"
            >
              <Save className="h-3.5 w-3.5" />
              Save
            </button>
          </div>
        </div>
      </section>

      {/* Per-App Split Tunneling */}
      <section className="content-card flex flex-col gap-3 p-5">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div>
            <h2 className="text-[14px] font-semibold text-ink">Per-App Split Tunneling</h2>
            <p className="text-[11px] text-ink-2">
              Choose which apps travel through the VPN tunnel (`sing-box` TUN mode).
            </p>
          </div>

          <div className="inline-flex items-center gap-1 rounded-full border border-white/10 bg-black/25 p-1">
            {PER_APP_MODES.map((m) => {
              const active = perApp.mode === m.id;
              return (
                <button
                  key={m.id}
                  onClick={() => updateSettings({ per_app: { ...perApp, mode: m.id } })}
                  className={`relative h-[36px] rounded-full px-3 text-[11px] font-medium transition-colors ${
                    active ? "text-ink" : "text-ink-2 hover:text-ink"
                  }`}
                >
                  {active && (
                    <motion.span
                      layoutId="per-app-pill"
                      transition={{ type: "spring", stiffness: 380, damping: 30 }}
                      className="absolute inset-0 rounded-full border border-[#64D2FF]/45 bg-[#64D2FF]/20"
                    />
                  )}
                  <span className="relative z-10">{m.label}</span>
                </button>
              );
            })}
          </div>
        </div>

        {settings.core_backend !== "sing-box" && perApp.mode !== "system_default" && (
          <div className="rounded-[10px] border border-[#FF9F0A]/30 bg-[#FF9F0A]/10 px-3 py-2 text-[11px] text-[#FFD08A]">
            Per-app process matching is supported by `sing-box` TUN mode only. Current backend (`{settings.core_backend}`) will ignore app rules.
          </div>
        )}

        {perApp.mode !== "system_default" && (
          <>
            {/* Selected chips */}
            <div className="flex flex-wrap gap-1.5">
              {perApp.selected_apps.length === 0 ? (
                <span className="text-[11px] text-ink-3">No apps selected yet.</span>
              ) : (
                perApp.selected_apps.map((app) => (
                  <span
                    key={app}
                    className="inline-flex items-center gap-1.5 rounded-full border border-white/12 bg-white/[0.07] px-3 py-1 font-mono text-[11px] text-ink"
                  >
                    {app}
                    <button
                      onClick={() => toggleApp(app)}
                      aria-label={`Remove ${app}`}
                      className="text-ink-2 hover:text-[#FF453A]"
                    >
                      <X className="h-3 w-3" />
                    </button>
                  </span>
                ))
              )}
            </div>

            {/* Manual entry + app discovery */}
            <div className="flex flex-wrap gap-2">
              <input
                value={manualApp}
                onChange={(e) => setManualApp(e.target.value)}
                onKeyDown={(e) => e.key === "Enter" && addManualApp()}
                placeholder="Process name or path (e.g. firefox, steam, /usr/bin/curl)"
                className="content-input h-[40px] min-w-[240px] flex-1 px-3 font-mono text-[12px] placeholder:text-ink-3"
              />
              <button
                onClick={addManualApp}
                className="inline-flex h-[40px] items-center gap-1.5 rounded-full border border-white/12 bg-white/[0.06] px-4 text-[11px] font-medium text-ink hover:bg-white/[0.11]"
              >
                <Plus className="h-3.5 w-3.5" />
                Add App
              </button>
              <button
                onClick={loadApps}
                className="inline-flex h-[40px] items-center gap-1.5 rounded-full border border-[#0A84FF]/40 bg-[#0A84FF]/15 px-4 text-[11px] font-medium text-ink hover:bg-[#0A84FF]/25"
              >
                <Search className="h-3.5 w-3.5" />
                {appsLoaded ? `Refresh (${installedApps.length})` : "Browse Installed Apps"}
              </button>
            </div>

            {appsLoaded && (
              <div className="flex flex-col gap-2">
                <input
                  value={appQuery}
                  onChange={(e) => setAppQuery(e.target.value)}
                  placeholder="Filter discovered apps…"
                  className="content-input h-[36px] w-full max-w-[280px] px-3 text-[12px] placeholder:text-ink-3"
                />
                <div className="grid max-h-[160px] grid-cols-2 gap-1.5 overflow-y-auto pr-1 sm:grid-cols-3">
                  {filteredApps.slice(0, 90).map((app) => {
                    const selected = perApp.selected_apps.includes(app.process);
                    return (
                      <button
                        key={app.process}
                        onClick={() => toggleApp(app.process)}
                        className={`flex flex-col items-start rounded-[10px] border px-3 py-2 text-left transition-colors ${
                          selected
                            ? "border-[#64D2FF]/45 bg-[#64D2FF]/15"
                            : "border-white/[0.06] bg-white/[0.03] hover:bg-white/[0.07]"
                        }`}
                      >
                        <span className="w-full truncate text-[12px] font-medium text-ink">{app.name}</span>
                        <span className="w-full truncate font-mono text-[11px] text-ink-3">{app.process}</span>
                      </button>
                    );
                  })}
                </div>
              </div>
            )}
          </>
        )}
      </section>
    </div>
  );
}
