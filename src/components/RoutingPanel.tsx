import { useEffect, useState } from "react";
import { motion } from "framer-motion";
import { AlertCircle, CheckCircle2, Plus, Save, Search, Trash2, Wand2, X } from "lucide-react";
import { useI18n } from "../i18n";
import { useMotionTokens } from "../lib/motion";
import { api } from "../lib/tauri";
import { usePrismStore } from "../store/usePrismStore";
import type { InstalledApp, PerAppMode, RoutingProfile } from "../types/prism";

function stripMeta(p: RoutingProfile): string {
  const { id: _id, source: _src, ...rest } = p;
  return JSON.stringify(rest, null, 2);
}

export function RoutingPanel() {
  const snapshot = usePrismStore((s) => s.snapshot);
  const updateSettings = usePrismStore((s) => s.updateSettings);
  const pushToast = usePrismStore((s) => s.pushToast);
  const { t } = useI18n();
  const tokens = useMotionTokens();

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

  useEffect(() => {
    if (!jsonText.trim()) return;
    const timer = setTimeout(async () => {
      try {
        await api.validateRoutingJson(jsonText);
        setValidError(null);
      } catch (e) {
        setValidError(String(e));
      }
    }, 300);
    return () => clearTimeout(timer);
  }, [jsonText]);

  const loadApps = async () => {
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
  const perAppModes: { id: PerAppMode; label: string }[] = [
    { id: "system_default", label: t.settings.routing.modeSystem },
    { id: "only_selected", label: t.settings.routing.modeOnly },
    { id: "bypass_selected", label: t.settings.routing.modeBypass },
  ];

  const toggleApp = (proc: string) => {
    const exists = perApp.selected_apps.includes(proc);
    const next = exists
      ? perApp.selected_apps.filter((a) => a !== proc)
      : [...perApp.selected_apps, proc];
    updateSettings({ per_app: { ...perApp, selected_apps: next } }, true);
  };

  const addManualApp = () => {
    const clean = manualApp.trim();
    if (!clean) return;
    if (!perApp.selected_apps.includes(clean)) {
      updateSettings({ per_app: { ...perApp, selected_apps: [...perApp.selected_apps, clean] } }, true);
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
    <div className="flex shrink-0 flex-col gap-4">
      <section className="content-card flex shrink-0 flex-col gap-3 p-5">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div>
            <h2 className="text-[0.875rem] font-semibold text-ink">{t.settings.routing.title}</h2>
            <p className="text-[0.6875rem] text-ink-2">{t.settings.routing.subtitle}</p>
          </div>
          <motion.button
            whileTap={{ scale: 0.95 }}
            onClick={() => updateSettings({ routing_enabled: !settings.routing_enabled }, true)}
            className={`inline-flex h-11 items-center gap-2 rounded-full border px-4 text-[0.75rem] font-semibold transition-colors ${
              settings.routing_enabled
                ? "badge-info"
                : "border-line bg-surface-subtle text-ink-2"
            }`}
          >
            <span
              className="h-2 w-2 rounded-full"
              style={{ backgroundColor: settings.routing_enabled ? "var(--accent-2)" : "var(--text-tertiary)" }}
            />
            {settings.routing_enabled ? t.settings.routing.enabled : t.settings.routing.bypassed}
          </motion.button>
        </div>

        <div className="flex flex-wrap items-center gap-1.5">
          {profiles.map((p) => {
            const active = activeProfile?.id === p.id;
            const tag =
              p.source.type === "subscription"
                ? ` · ${t.settings.routing.subTag}`
                : p.source.type === "default"
                  ? ` · ${t.settings.routing.defaultTag}`
                  : "";
            return (
              <button
                key={p.id}
                onClick={() => api.selectRoutingProfile(p.id)}
                className={`h-8 rounded-full border px-3 text-[0.6875rem] font-medium transition-colors ${
                  active
                    ? "border-accent-border bg-accent-soft text-ink"
                    : "border-line bg-surface-subtle text-ink-2 hover:bg-surface-hover"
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
          className="content-input selectable h-56 w-full resize-y p-3.5 font-mono text-[0.71875rem] leading-relaxed"
        />

        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex min-w-0 items-center gap-1.5 text-[0.6875rem]">
            {validError ? (
              <>
                <AlertCircle className="h-4 w-4 shrink-0 text-[var(--sem-red)]" />
                <span className="selectable break-words text-[var(--sem-red-fg)] [overflow-wrap:anywhere]">
                  {validError}
                </span>
              </>
            ) : (
              <>
                <CheckCircle2 className="h-4 w-4 shrink-0 text-[var(--sem-green)]" />
                <span className="text-[var(--sem-green-fg)]">{t.settings.routing.validJson}</span>
              </>
            )}
          </div>
          <div className="flex flex-wrap items-center gap-2">
            <button
              onClick={handleFormat}
              className="inline-flex h-10 items-center gap-1.5 rounded-full border border-line bg-surface-subtle px-3.5 text-[0.6875rem] font-medium text-ink-2 hover:bg-surface-hover hover:text-ink"
            >
              <Wand2 className="h-3.5 w-3.5" />
              {t.settings.routing.format}
            </button>
            {activeProfile && activeProfile.id !== "default" && (
              <button
                onClick={() => api.deleteRoutingProfile(activeProfile.id).catch((e) => pushToast("error", String(e)))}
                className="badge-error inline-flex h-10 items-center gap-1.5 rounded-full px-3.5 text-[0.6875rem] font-medium hover:opacity-90"
              >
                <Trash2 className="h-3.5 w-3.5" />
                {t.settings.routing.delete}
              </button>
            )}
            <button
              disabled={saving || !!validError}
              onClick={() => handleSave(true)}
              className="inline-flex h-10 items-center gap-1.5 rounded-full border border-line bg-surface-subtle px-4 text-[0.6875rem] font-medium text-ink hover:bg-surface-hover disabled:opacity-40"
            >
              <Plus className="h-3.5 w-3.5" />
              {t.settings.routing.saveNew}
            </button>
            <button
              disabled={saving || !!validError}
              onClick={() => handleSave(false)}
              className="inline-flex h-10 items-center gap-1.5 rounded-full border border-accent-border bg-accent-soft px-4 text-[0.6875rem] font-semibold text-ink hover:opacity-90 disabled:opacity-40"
            >
              <Save className="h-3.5 w-3.5" />
              {t.settings.routing.save}
            </button>
          </div>
        </div>
      </section>

      <section className="content-card flex shrink-0 flex-col gap-3 p-5">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div>
            <h2 className="text-[0.875rem] font-semibold text-ink">{t.settings.routing.perAppTitle}</h2>
            <p className="text-[0.6875rem] text-ink-2">{t.settings.routing.perAppHint}</p>
          </div>

          <div className="m3-connected-group">
            {perAppModes.map((m) => {
              const active = perApp.mode === m.id;
              return (
                <button
                  key={m.id}
                  onClick={() => updateSettings({ per_app: { ...perApp, mode: m.id } }, true)}
                  className={`m3-connected-btn m3-connected-btn-pill h-9 px-3.5 text-[0.6875rem] font-medium ${
                    active ? "m3-connected-btn-pill-active" : ""
                  }`}
                >
                  {active && (
                    <motion.span
                      layoutId="per-app-pill"
                      transition={tokens.spatialFast}
                      className="m3-connected-btn-thumb"
                    />
                  )}
                  <span className="relative z-10">{m.label}</span>
                </button>
              );
            })}
          </div>
        </div>

        {settings.core_backend !== "sing-box" && perApp.mode !== "system_default" && (
          <div className="badge-warn rounded-field px-3 py-2 text-[0.6875rem]">
            {t.settings.routing.warnBackend}
          </div>
        )}

        {perApp.mode !== "system_default" && (
          <>
            <div className="flex flex-wrap gap-1.5">
              {perApp.selected_apps.length === 0 ? (
                <span className="text-[0.6875rem] text-ink-3">{t.settings.routing.noApps}</span>
              ) : (
                perApp.selected_apps.map((app) => (
                  <span
                    key={app}
                    className="inline-flex items-center gap-1.5 rounded-full border border-line bg-surface-subtle px-3 py-1 font-mono text-[0.6875rem] text-ink"
                  >
                    {app}
                    <button
                      onClick={() => toggleApp(app)}
                      aria-label={`Remove ${app}`}
                      className="text-ink-2 hover:text-[var(--sem-red-fg)]"
                    >
                      <X className="h-3 w-3" />
                    </button>
                  </span>
                ))
              )}
            </div>

            <div className="flex flex-wrap gap-2">
              <input
                value={manualApp}
                onChange={(e) => setManualApp(e.target.value)}
                onKeyDown={(e) => e.key === "Enter" && addManualApp()}
                placeholder={t.settings.routing.appPlaceholder}
                className="content-input h-10 min-w-[15rem] flex-1 px-3 font-mono text-[0.75rem] placeholder:text-ink-3"
              />
              <button
                onClick={addManualApp}
                className="inline-flex h-10 items-center gap-1.5 rounded-full border border-line bg-surface-subtle px-4 text-[0.6875rem] font-medium text-ink hover:bg-surface-hover"
              >
                <Plus className="h-3.5 w-3.5" />
                {t.settings.routing.addApp}
              </button>
              <button
                onClick={loadApps}
                className="inline-flex h-10 items-center gap-1.5 rounded-full border border-accent-border bg-accent-soft px-4 text-[0.6875rem] font-medium text-ink hover:opacity-90"
              >
                <Search className="h-3.5 w-3.5" />
                {appsLoaded
                  ? `${t.settings.routing.refreshApps} (${installedApps.length})`
                  : t.settings.routing.browseApps}
              </button>
            </div>

            {appsLoaded && (
              <div className="flex flex-col gap-2">
                <input
                  value={appQuery}
                  onChange={(e) => setAppQuery(e.target.value)}
                  placeholder={t.settings.routing.filterApps}
                  className="content-input h-9 w-full max-w-[18rem] px-3 text-[0.75rem] placeholder:text-ink-3"
                />
                <div className="grid max-h-44 grid-cols-2 gap-1.5 overflow-y-auto pr-1 sm:grid-cols-3">
                  {filteredApps.slice(0, 90).map((app) => {
                    const selected = perApp.selected_apps.includes(app.process);
                    return (
                      <button
                        key={app.process}
                        onClick={() => toggleApp(app.process)}
                        className={`flex flex-col items-start rounded-field border px-3 py-2 text-left transition-colors ${
                          selected
                            ? "border-accent-border bg-accent-2-soft"
                            : "border-line-subtle bg-surface-row hover:bg-surface-row-hover"
                        }`}
                      >
                        <span className="w-full truncate text-[0.75rem] font-medium text-ink">{app.name}</span>
                        <span className="w-full truncate font-mono text-[0.6875rem] text-ink-3">{app.process}</span>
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
