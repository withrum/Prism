import { useEffect, useState } from "react";
import { writeText } from "@tauri-apps/plugin-clipboard-manager";
import { AnimatePresence, motion } from "framer-motion";
import {
  Activity,
  AlertTriangle,
  Check,
  CheckCircle2,
  ChevronRight,
  Copy,
  Cpu,
  Download,
  Info,
  Moon,
  Palette,
  RefreshCw,
  RotateCcw,
  Rss,
  Shield,
  ShieldAlert,
  Sliders,
  Sun,
  Terminal,
  Trash2,
  Waypoints,
} from "lucide-react";
import { useI18n } from "../i18n";
import { formatBytes, formatInterval } from "../lib/format";
import { api } from "../lib/tauri";
import { usePrismStore } from "../store/usePrismStore";
import {
  DEFAULT_FLUID_ACCENT,
  FLUID_PRESETS,
  getFluidPreviewGradient,
} from "../theme/liquidFluid";
import { DEFAULT_M3_ACCENT, isValidHex, M3_PRESETS } from "../theme/material3";
import { useAppTheme, useMotionTokens } from "../lib/motion";
import type {
  CoreBackend,
  FragmentationSettings,
  InboundAuthMode,
  MultiplexerSettings,
  NoiseSettings,
  PingDisplayMode,
  PingType,
  ProxyPingMode,
  SettingsSection,
} from "../types/prism";
import { AboutView } from "./AboutView";
import { RoutingPanel } from "./RoutingPanel";
import { ExpressiveLoader, ExpressiveShapeBadge, WavyProgress } from "./ui/ExpressiveShape";

const INTERVAL_PRESETS = [0, 15, 30, 60, 120, 360, 720, 1440];
const LOG_LEVELS = ["none", "error", "warn", "info", "debug"];

const DEFAULT_FRAG: FragmentationSettings = {
  packets: "tlshello",
  length: "50-100",
  delay: "10-20",
  max_split: "100-200",
};

const DEFAULT_NOISES: NoiseSettings = {
  noise_type: "rand",
  packet: "10-20",
  delay: "10-16",
  reset: "30-60",
};

const DEFAULT_MUX: MultiplexerSettings = {
  concurrency: 8,
  xudp_concurrency: 8,
  xudp_proxy_udp443: "reject",
};

function isValidRange(raw: string, allowZero: boolean): boolean {
  const s = raw.trim();
  if (!s) return false;
  const minAllowed = allowZero ? 0 : 1;
  const parts = s.split("-");
  if (parts.length === 1) {
    if (!/^\d+$/.test(parts[0])) return false;
    return Number(parts[0]) >= minAllowed;
  }
  if (parts.length === 2) {
    const a = parts[0].trim();
    const b = parts[1].trim();
    if (!/^\d+$/.test(a) || !/^\d+$/.test(b)) return false;
    const lo = Number(a);
    const hi = Number(b);
    return lo >= minAllowed && lo <= hi;
  }
  return false;
}

export function SettingsView() {
  const section = usePrismStore((s) => s.settingsSection);
  const setSection = usePrismStore((s) => s.setSettingsSection);
  const { t } = useI18n();
  const tokens = useMotionTokens();

  const hubItems: { id: SettingsSection; label: string; desc: string; icon: typeof Palette }[] = [
    { id: "interface", ...t.settings.sections.interface, icon: Palette },
    { id: "tunnel", ...t.settings.sections.tunnel, icon: Waypoints },
    { id: "advanced", ...t.settings.sections.advanced, icon: Sliders },
    { id: "subscriptions", ...t.settings.sections.subscriptions, icon: Rss },
    { id: "ping", ...t.settings.sections.ping, icon: Activity },
    { id: "cores", ...t.settings.sections.cores, icon: Cpu },
    { id: "logs", ...t.settings.sections.logs, icon: Terminal },
    { id: "reset", ...t.settings.sections.reset, icon: RotateCcw },
    { id: "about", ...t.settings.sections.about, icon: Info },
  ];

  const sectionLabel = hubItems.find((i) => i.id === section)?.label;

  return (
    <div className="flex h-full min-h-0 flex-1 flex-col gap-3">
      <div className="flex shrink-0 items-center gap-2 text-[0.875rem]">
        <button
          onClick={() => setSection(null)}
          className={`font-semibold transition-colors ${
            section ? "text-ink-2 hover:text-ink" : "text-ink"
          }`}
        >
          {t.settings.title}
        </button>
        {section && (
          <>
            <ChevronRight className="h-4 w-4 text-ink-3" />
            <span className="font-semibold text-ink">{sectionLabel}</span>
          </>
        )}
      </div>

      <AnimatePresence mode="wait">
        {!section ? (
          <motion.div
            key="hub"
            initial={{ opacity: 0, x: -8 }}
            animate={{ opacity: 1, x: 0 }}
            exit={{ opacity: 0, x: 8 }}
            transition={tokens.effectsFast}
            className="m3-group-list min-h-0 flex-1 overflow-y-auto pr-1 pb-2"
          >
            {hubItems.map(({ id, label, desc, icon: Icon }) => (
              <motion.button
                key={id}
                whileTap={{ scale: 0.985, transition: tokens.spatialFast }}
                onClick={() => setSection(id)}
                className="m3-group-item flex shrink-0 items-center justify-between gap-4 px-4 py-3.5 text-left"
              >
                <div className="flex min-w-0 items-center gap-3.5">
                  <ExpressiveShapeBadge shape="squircle" size={40}>
                    <Icon className="h-4 w-4" strokeWidth={1.85} />
                  </ExpressiveShapeBadge>
                  <div className="flex min-w-0 flex-col">
                    <span className="truncate text-[0.8125rem] font-semibold text-ink">{label}</span>
                    <span className="truncate text-[0.6875rem] text-ink-2">{desc}</span>
                  </div>
                </div>
                <ChevronRight className="h-4 w-4 shrink-0 text-ink-3" />
              </motion.button>
            ))}
          </motion.div>
        ) : (
          <motion.div
            key={section}
            initial={{ opacity: 0, x: 10 }}
            animate={{ opacity: 1, x: 0 }}
            exit={{ opacity: 0, x: -8 }}
            transition={tokens.effectsFast}
            className="flex min-h-0 flex-1 flex-col overflow-y-auto pr-1 pb-2"
          >
            {section === "interface" && <InterfaceSection />}
            {section === "tunnel" && <TunnelSection />}
            {section === "advanced" && <AdvancedSection />}
            {section === "subscriptions" && <SubscriptionsSection />}
            {section === "ping" && <PingSection />}
            {section === "cores" && <CoresSection />}
            {section === "logs" && <LogsSection />}
            {section === "reset" && <ResetSection />}
            {section === "about" && <AboutView />}
          </motion.div>
        )}
      </AnimatePresence>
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
      className="flex min-h-11 w-full items-center justify-between gap-3 rounded-field px-2 py-1.5 text-left hover:bg-surface-hover"
    >
      <div className="flex min-w-0 flex-col">
        <span className="text-[0.8125rem] font-medium text-ink">{label}</span>
        {hint && <span className="text-[0.6875rem] text-ink-3">{hint}</span>}
      </div>
      <span
        className={`flex h-6 w-11 shrink-0 items-center rounded-full border p-0.5 transition-colors ${
          checked
            ? "border-transparent bg-accent"
            : "border-[var(--switch-thumb-off)] bg-[var(--switch-track-off)]"
        }`}
      >
        <span
          className={`h-4 w-4 rounded-full shadow transition-transform ${
            checked
              ? "translate-x-5 bg-[var(--on-accent)]"
              : "translate-x-0.5 bg-[var(--switch-thumb-off)]"
          }`}
        />
      </span>
    </button>
  );
}

function SelectSettingRow({
  label,
  value,
  options,
  onChange,
}: {
  label: string;
  value: string;
  options: { value: string; label: string }[];
  onChange: (v: string) => void;
}) {
  return (
    <div className="flex min-h-11 w-full items-center justify-between gap-3 rounded-field px-2 py-1.5 hover:bg-surface-hover">
      <span className="text-[0.8125rem] font-medium text-ink">{label}</span>
      <select
        value={value}
        onChange={(e) => onChange(e.target.value)}
        className="content-input h-9 w-44 shrink-0 px-3 text-[0.8125rem]"
      >
        {options.map((opt) => (
          <option key={opt.value} value={opt.value}>
            {opt.label}
          </option>
        ))}
      </select>
    </div>
  );
}

function TextSettingRow({
  label,
  value,
  placeholder,
  validate,
  invalidHint,
  onCommit,
}: {
  label: string;
  value: string;
  placeholder?: string;
  validate?: (v: string) => boolean;
  invalidHint?: string;
  onCommit: (v: string) => void;
}) {
  const [draft, setDraft] = useState(value);
  useEffect(() => {
    setDraft(value);
  }, [value]);

  const trimmed = draft.trim();
  const isInvalid = validate ? !validate(trimmed) : false;

  const commit = () => {
    if (isInvalid) {
      setDraft(value);
      return;
    }
    if (trimmed !== value) {
      onCommit(trimmed);
    }
  };

  return (
    <div className="flex flex-col gap-1 rounded-field px-2 py-1.5 hover:bg-surface-hover">
      <div className="flex min-h-9 w-full items-center justify-between gap-3">
        <span className="text-[0.8125rem] font-medium text-ink">{label}</span>
        <input
          value={draft}
          placeholder={placeholder}
          onChange={(e) => setDraft(e.target.value)}
          onBlur={commit}
          onKeyDown={(e) => {
            if (e.key === "Enter") {
              e.preventDefault();
              e.currentTarget.blur();
            } else if (e.key === "Escape") {
              setDraft(value);
              e.currentTarget.blur();
            }
          }}
          className={`content-input h-9 w-44 shrink-0 px-3 font-mono text-[0.8125rem] tabular-nums placeholder:text-ink-3 ${
            isInvalid ? "!border-[var(--sem-red-fg)]" : ""
          }`}
        />
      </div>
      {isInvalid && invalidHint && (
        <span className="self-end text-[0.6875rem] text-[var(--sem-red-fg)]">{invalidHint}</span>
      )}
    </div>
  );
}

function NumberSettingRow({
  label,
  value,
  min,
  max,
  invalidHint,
  onCommit,
}: {
  label: string;
  value: number;
  min: number;
  max: number;
  invalidHint?: string;
  onCommit: (v: number) => void;
}) {
  const [draft, setDraft] = useState(String(value));
  useEffect(() => {
    setDraft(String(value));
  }, [value]);

  const parsed = Number(draft.trim());
  const isWhole = draft.trim() !== "" && draft.trim() !== "-" && Number.isInteger(parsed);
  const isOutOfRange = isWhole && (parsed < min || parsed > max);
  const isInvalid = draft.trim() !== "" && draft.trim() !== "-" && (!isWhole || isOutOfRange);

  const commit = (raw: string) => {
    const t = raw.trim();
    const n = Number(t);
    if (t === "" || t === "-" || !Number.isFinite(n)) {
      setDraft(String(value));
      return;
    }
    const clamped = Math.min(max, Math.max(min, Math.trunc(n)));
    setDraft(String(clamped));
    if (clamped !== value) {
      onCommit(clamped);
    }
  };

  return (
    <div className="flex flex-col gap-1 rounded-field px-2 py-1.5 hover:bg-surface-hover">
      <div className="flex min-h-9 w-full items-center justify-between gap-3">
        <span className="text-[0.8125rem] font-medium text-ink">{label}</span>
        <input
          type="number"
          min={min}
          max={max}
          step={1}
          value={draft}
          onChange={(e) => {
            const next = e.target.value;
            setDraft(next);
          }}
          onBlur={(e) => commit(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter") {
              e.preventDefault();
              commit(e.currentTarget.value);
              e.currentTarget.blur();
            } else if (e.key === "Escape") {
              setDraft(String(value));
              e.currentTarget.blur();
            }
          }}
          className={`content-input h-9 w-36 shrink-0 px-3 font-mono text-[0.8125rem] tabular-nums ${
            isInvalid ? "!border-[var(--sem-red-fg)]" : ""
          }`}
        />
      </div>
      {isInvalid && invalidHint && (
        <span className="self-end text-[0.6875rem] text-[var(--sem-red-fg)]">{invalidHint}</span>
      )}
    </div>
  );
}

function ListEditor({
  title,
  items,
  placeholder,
  addLabel,
  emptyLabel,
  onChange,
}: {
  title: string;
  items: string[];
  placeholder: string;
  addLabel: string;
  emptyLabel: string;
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
      <span className="text-[0.75rem] font-medium text-ink-2">{title}</span>
      <div className="flex gap-2">
        <input
          value={draft}
          onChange={(e) => setDraft(e.target.value)}
          onKeyDown={(e) => e.key === "Enter" && (e.preventDefault(), add())}
          placeholder={placeholder}
          className="content-input h-10 flex-1 px-3 font-mono text-[0.75rem] placeholder:text-ink-3"
        />
        <button
          type="button"
          onClick={add}
          className="h-10 shrink-0 rounded-full border border-line bg-surface-subtle px-4 text-[0.6875rem] font-medium text-ink hover:bg-surface-hover"
        >
          {addLabel}
        </button>
      </div>
      <div className="flex flex-wrap gap-1.5">
        {items.length === 0 ? (
          <span className="text-[0.6875rem] text-ink-3">{emptyLabel}</span>
        ) : (
          items.map((item) => (
            <span
              key={item}
              className="inline-flex items-center gap-1.5 rounded-full border border-line bg-surface-subtle px-2.5 py-1 font-mono text-[0.6875rem] text-ink"
            >
              {item}
              <button
                type="button"
                onClick={() => onChange(items.filter((x) => x !== item))}
                className="text-ink-3 hover:text-[var(--sem-red-fg)]"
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
  const { t } = useI18n();
  const tokens = useMotionTokens();
  const [hexDraft, setHexDraft] = useState("");

  const iface = snapshot?.settings.interface;
  const isFluid = iface?.theme === "liquid-fluid";
  const m3Accent = iface?.accent_color || DEFAULT_M3_ACCENT;
  const fluidAccent = iface?.fluid_accent_color || DEFAULT_FLUID_ACCENT;
  const activeAccent = isFluid ? fluidAccent : m3Accent;

  useEffect(() => {
    setHexDraft(activeAccent);
  }, [activeAccent, isFluid]);

  if (!snapshot || !iface) return null;
  const { settings } = snapshot;
  const isDark = iface.theme_mode !== "light";

  const themes = [
    {
      id: "material3" as const,
      title: t.settings.iface.themeMaterial3,
      desc: t.settings.iface.themeMaterial3Desc,
      bg: isDark
        ? `linear-gradient(135deg, #121218, ${m3Accent}55)`
        : `linear-gradient(135deg, #e5e4ee, ${m3Accent}38)`,
      pill: m3Accent,
      shape: "cookie9" as const,
    },
    {
      id: "liquid-fluid" as const,
      title: t.settings.iface.themeLiquidFluid,
      desc: t.settings.iface.themeLiquidFluidDesc,
      bg: getFluidPreviewGradient(fluidAccent, isDark),
      pill: fluidAccent,
      shape: "circle" as const,
    },
  ];

  const activePresets = isFluid ? FLUID_PRESETS : M3_PRESETS;
  const slideDir = isFluid ? 1 : -1;

  const setAccent = (hex: string, immediate = false) => {
    setHexDraft(hex);
    if (!isValidHex(hex)) return;
    if (isFluid) {
      try {
        localStorage.setItem("prism.theme.fluidAccent", hex);
      } catch {
        // ignore storage errors
      }
      void updateSettings({ interface: { ...iface, fluid_accent_color: hex } }, immediate);
    } else {
      try {
        localStorage.setItem("prism.theme.m3Accent", hex);
      } catch {
        // ignore storage errors
      }
      void updateSettings({ interface: { ...iface, accent_color: hex } }, immediate);
    }
  };

  return (
    <div className="flex shrink-0 flex-col gap-4">
      {/* Visual 4-Theme Picker (2 families × Dark/Light) */}
      <section className="content-card flex shrink-0 flex-col gap-4 p-5">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div>
            <h3 className="text-[0.875rem] font-semibold text-ink">{t.settings.iface.themeTitle}</h3>
            <p className="text-[0.6875rem] text-ink-2">{t.settings.iface.themeHint}</p>
          </div>
          <div className="inline-flex items-center gap-1 rounded-full border border-line bg-surface-pane p-1">
            <button
              onClick={() => updateSettings({ interface: { ...iface, theme_mode: "dark" } }, true)}
              className={`relative inline-flex h-9 items-center gap-1.5 rounded-full px-3.5 text-[0.75rem] font-medium transition-colors ${
                isDark ? "text-[var(--accent-on-soft)]" : "text-ink-2 hover:text-ink"
              }`}
            >
              {isDark && (
                <motion.span
                  layoutId="mode-polarity"
                  transition={tokens.spatialFast}
                  className="absolute inset-0 rounded-full bg-accent-soft"
                />
              )}
              <Moon className="relative z-10 h-3.5 w-3.5" />
              <span className="relative z-10">{t.settings.iface.dark}</span>
            </button>
            <button
              onClick={() => updateSettings({ interface: { ...iface, theme_mode: "light" } }, true)}
              className={`relative inline-flex h-9 items-center gap-1.5 rounded-full px-3.5 text-[0.75rem] font-medium transition-colors ${
                !isDark ? "text-[var(--accent-on-soft)]" : "text-ink-2 hover:text-ink"
              }`}
            >
              {!isDark && (
                <motion.span
                  layoutId="mode-polarity"
                  transition={tokens.spatialFast}
                  className="absolute inset-0 rounded-full bg-accent-soft"
                />
              )}
              <Sun className="relative z-10 h-3.5 w-3.5" />
              <span className="relative z-10">{t.settings.iface.light}</span>
            </button>
          </div>
        </div>

        <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
          {themes.map((th) => {
            const active = iface.theme === th.id;
            return (
              <motion.button
                key={th.id}
                whileTap={{ scale: 0.97, transition: tokens.spatialFast }}
                onClick={() => updateSettings({ interface: { ...iface, theme: th.id } }, true)}
                className={`flex flex-col gap-2.5 rounded-card border p-3 text-left transition-colors ${
                  active
                    ? "border-accent bg-accent-soft text-[var(--accent-on-soft)]"
                    : "border-line bg-surface-row hover:bg-surface-row-hover"
                }`}
              >
                <div
                  className={`relative flex h-16 w-full items-center justify-between overflow-hidden rounded-field border p-2.5 ${
                    isDark ? "border-white/15" : "border-slate-900/10"
                  }`}
                  style={{ background: th.bg }}
                >
                  <div className="flex flex-col gap-1">
                    <span
                      className={`h-1.5 w-10 rounded-full ${isDark ? "bg-white/55" : "bg-slate-900/25"}`}
                    />
                    <span
                      className={`h-1.5 w-7 rounded-full ${isDark ? "bg-white/30" : "bg-slate-900/15"}`}
                    />
                  </div>
                  <ExpressiveShapeBadge shape={th.shape} size={36} fill={th.pill} color="#ffffff">
                    {active ? <Check className="h-4 w-4" strokeWidth={2.5} /> : null}
                  </ExpressiveShapeBadge>
                </div>
                <div>
                  <p className={`text-[0.8125rem] font-semibold ${active ? "text-[var(--accent-on-soft)]" : "text-ink"}`}>
                    {th.title}
                  </p>
                  <p className={`text-[0.6875rem] ${active ? "opacity-85" : "text-ink-2"}`}>{th.desc}</p>
                </div>
              </motion.button>
            );
          })}
        </div>

        {/* Sliding Per-Theme Accent Picker (Material 3 vs Liquid Fluid) */}
        <div className="overflow-hidden border-t border-line-subtle pt-3">
          <AnimatePresence mode="wait" initial={false}>
            <motion.div
              key={isFluid ? "liquid-fluid" : "material3"}
              initial={{ opacity: 0, x: 28 * slideDir }}
              animate={{ opacity: 1, x: 0 }}
              exit={{ opacity: 0, x: -28 * slideDir }}
              transition={tokens.spatialDefault}
              className="flex flex-col gap-2.5"
            >
              <div>
                <p className="text-[0.8125rem] font-semibold text-ink">
                  {isFluid ? t.settings.iface.fluidAccentTitle : t.settings.iface.accentTitle}
                </p>
                <p className="text-[0.6875rem] text-ink-3">
                  {isFluid ? t.settings.iface.fluidAccentHint : t.settings.iface.accentHint}
                </p>
              </div>
              <div className="flex flex-wrap items-center gap-2">
                {activePresets.map((p) => {
                  const active = activeAccent.toLowerCase() === p.hex.toLowerCase();
                  return (
                    <button
                      key={p.hex}
                      type="button"
                      title={p.name}
                      onClick={() => setAccent(p.hex, true)}
                      className={`flex h-9 w-9 items-center justify-center rounded-full border-2 transition-transform hover:scale-105 ${
                        active ? "border-ink scale-105" : "border-transparent"
                      }`}
                      style={{ backgroundColor: p.hex }}
                    >
                      {active && <Check className="h-4 w-4 text-white drop-shadow" strokeWidth={2.5} />}
                    </button>
                  );
                })}
                <label className="ml-auto flex items-center gap-2 rounded-full border border-line bg-surface-pane px-2.5 py-1">
                  <span className="text-[0.6875rem] text-ink-2">{t.settings.iface.customColor}</span>
                  <input
                    type="color"
                    value={isValidHex(hexDraft) ? hexDraft : activeAccent}
                    onChange={(e) => setAccent(e.target.value, false)}
                    className="h-6 w-6 cursor-pointer rounded border-0 bg-transparent p-0"
                  />
                  <input
                    value={hexDraft}
                    onChange={(e) => setAccent(e.target.value, false)}
                    className="w-[4.5rem] bg-transparent font-mono text-[0.75rem] text-ink outline-none"
                    placeholder={isFluid ? DEFAULT_FLUID_ACCENT : DEFAULT_M3_ACCENT}
                  />
                </label>
              </div>
            </motion.div>
          </AnimatePresence>
        </div>
      </section>

      {/* Language, UI Scale, Graphics, Privacy */}
      <section className="content-card flex shrink-0 flex-col gap-4 p-5">
        <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
          <label className="flex flex-col gap-1.5">
            <span className="text-[0.75rem] font-medium text-ink-2">{t.settings.iface.language}</span>
            <select
              value={iface.language}
              onChange={(e) =>
                updateSettings({ interface: { ...iface, language: e.target.value } }, true)
              }
              className="content-input h-11 px-3 text-[0.8125rem]"
            >
              <option value="en">English</option>
              <option value="ru">Русский</option>
            </select>
          </label>
          <label className="flex flex-col gap-1.5">
            <span className="text-[0.75rem] font-medium text-ink-2">{t.settings.iface.graphicsBackend}</span>
            <select
              value={iface.graphics_backend}
              onChange={(e) =>
                updateSettings({ interface: { ...iface, graphics_backend: e.target.value } }, true)
              }
              className="content-input h-11 px-3 text-[0.8125rem]"
            >
              <option value="auto">{t.settings.iface.graphicsAuto}</option>
              <option value="hardware">{t.settings.iface.graphicsHw}</option>
              <option value="software">{t.settings.iface.graphicsSw}</option>
            </select>
          </label>
        </div>

        <div className="flex flex-col gap-1.5">
          <div className="flex items-center justify-between gap-2">
            <div>
              <span className="text-[0.8125rem] font-medium text-ink">
                {t.settings.iface.uiScale} ({iface.ui_scale}%)
              </span>
              <p className="text-[0.6875rem] text-ink-3">{t.settings.iface.uiScaleHint}</p>
            </div>
            <button
              onClick={() => updateSettings({ interface: { ...iface, ui_scale: 100 } }, true)}
              className="h-8 rounded-full border border-line bg-surface-subtle px-3 text-[0.6875rem] font-medium text-ink-2 hover:bg-surface-hover hover:text-ink"
            >
              {t.settings.iface.resetScale}
            </button>
          </div>
          <input
            type="range"
            min={85}
            max={150}
            step={5}
            value={iface.ui_scale}
            onChange={(e) =>
              updateSettings({ interface: { ...iface, ui_scale: Number(e.target.value) } }, false)
            }
            className="mt-1 accent-[var(--accent)]"
          />
        </div>

        <div className="border-t border-line-subtle pt-2">
          <SwitchRow
            label={t.settings.iface.solidFallback}
            hint={t.settings.iface.solidFallbackHint}
            checked={settings.solid_glass_fallback}
            onChange={(v) => updateSettings({ solid_glass_fallback: v }, true)}
          />
          <SwitchRow
            label={t.settings.iface.privacyMode}
            hint={t.settings.iface.privacyModeHint}
            checked={settings.privacy_mode}
            onChange={(v) => updateSettings({ privacy_mode: v }, true)}
          />
        </div>
      </section>
    </div>
  );
}

function TunnelSection() {
  const snapshot = usePrismStore((s) => s.snapshot);
  const updateSettings = usePrismStore((s) => s.updateSettings);
  const pushToast = usePrismStore((s) => s.pushToast);
  const { t } = useI18n();
  const tokens = useMotionTokens();
  if (!snapshot) return null;
  const { settings } = snapshot;
  const tun = settings.tunnel;
  const frag = tun.fragmentation ?? DEFAULT_FRAG;
  const noises = tun.noises ?? DEFAULT_NOISES;
  const mux = tun.mux ?? DEFAULT_MUX;
  const perApp = settings.per_app;

  const copyText = async (txt: string, label: string) => {
    await writeText(txt);
    pushToast("success", `${label} ${t.common.copied}`);
  };

  return (
    <div className="flex shrink-0 flex-col gap-4">
      <section className="content-card flex shrink-0 flex-col gap-3 p-5">
        <h3 className="text-[0.875rem] font-semibold text-ink">{t.settings.tunnel.title}</h3>
        <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
          <label className="flex flex-col gap-1.5">
            <span className="text-[0.75rem] font-medium text-ink-2">{t.settings.tunnel.userAgent}</span>
            <select
              value={tun.user_agent_preset}
              onChange={(e) => updateSettings({ tunnel: { ...tun, user_agent_preset: e.target.value } }, true)}
              className="content-input h-11 px-3 text-[0.8125rem]"
            >
              <option value="default">{`${t.settings.tunnel.uaDefault} (Prism/${snapshot.app_version})`}</option>
              <option value="chrome">Chrome</option>
              <option value="happ">Happ</option>
              <option value="incy">INCY</option>
              <option value="custom">{t.settings.tunnel.uaCustom}</option>
            </select>
          </label>
          <label className="flex flex-col gap-1.5">
            <span className="text-[0.75rem] font-medium text-ink-2">{t.settings.tunnel.preferredIp}</span>
            <select
              value={tun.preferred_ip_type}
              onChange={(e) => updateSettings({ tunnel: { ...tun, preferred_ip_type: e.target.value } }, true)}
              className="content-input h-11 px-3 text-[0.8125rem]"
            >
              <option value="auto">{t.settings.tunnel.ipAuto}</option>
              <option value="ipv4">IPv4</option>
              <option value="ipv6">IPv6</option>
            </select>
          </label>
        </div>
        {tun.user_agent_preset === "custom" && (
          <input
            value={tun.custom_user_agent}
            onChange={(e) => updateSettings({ tunnel: { ...tun, custom_user_agent: e.target.value } }, false)}
            placeholder={t.settings.tunnel.uaPlaceholder}
            className="content-input h-10 px-3 font-mono text-[0.75rem]"
          />
        )}
        <div className="border-t border-line-subtle pt-2">
          <SwitchRow
            label={t.settings.tunnel.allowLan}
            hint={t.settings.tunnel.allowLanHint}
            checked={tun.allow_lan}
            onChange={(v) => updateSettings({ tunnel: { ...tun, allow_lan: v } }, true)}
          />
        </div>
      </section>

      <section className="content-card flex shrink-0 flex-col gap-2 p-5">
        <h3 className="mb-1 text-[0.875rem] font-semibold text-ink">{t.settings.tunnel.fragMuxTitle}</h3>

        {/* Fragmentation */}
        <SwitchRow
          label={t.settings.tunnel.fragmentation}
          hint={t.settings.tunnel.fragmentationHint}
          checked={tun.enable_fragmentation}
          onChange={(v) => updateSettings({ tunnel: { ...tun, enable_fragmentation: v } }, true)}
        />
        <AnimatePresence initial={false}>
          {tun.enable_fragmentation && (
            <motion.div
              key="frag-panel"
              initial={{ opacity: 0, height: 0 }}
              animate={{ opacity: 1, height: "auto" }}
              exit={{ opacity: 0, height: 0 }}
              transition={tokens.effectsFast}
              className="overflow-hidden"
            >
              <div className="content-pane mb-2 flex flex-col divide-y divide-line-subtle p-1.5">
                <SelectSettingRow
                  label={t.settings.tunnel.fragPackets}
                  value={frag.packets}
                  options={[
                    { value: "tlshello", label: "tlshello" },
                    { value: "1-1", label: "1-1" },
                    { value: "1-2", label: "1-2" },
                    { value: "1-3", label: "1-3" },
                    { value: "1-5", label: "1-5" },
                  ]}
                  onChange={(packets) =>
                    updateSettings({ tunnel: { ...tun, fragmentation: { ...frag, packets } } }, true)
                  }
                />
                <TextSettingRow
                  label={t.settings.tunnel.fragLength}
                  value={frag.length}
                  placeholder="50-100"
                  validate={(v) => isValidRange(v, false)}
                  invalidHint={t.settings.tunnel.invalidRange}
                  onCommit={(length) =>
                    updateSettings({ tunnel: { ...tun, fragmentation: { ...frag, length } } }, true)
                  }
                />
                <TextSettingRow
                  label={t.settings.tunnel.fragDelay}
                  value={frag.delay}
                  placeholder="10-20"
                  validate={(v) => isValidRange(v, true)}
                  invalidHint={t.settings.tunnel.invalidRange}
                  onCommit={(delay) =>
                    updateSettings({ tunnel: { ...tun, fragmentation: { ...frag, delay } } }, true)
                  }
                />
                <TextSettingRow
                  label={t.settings.tunnel.fragMaxSplit}
                  value={frag.max_split}
                  placeholder="100-200"
                  validate={(v) => v === "" || isValidRange(v, true)}
                  invalidHint={t.settings.tunnel.invalidRange}
                  onCommit={(max_split) =>
                    updateSettings({ tunnel: { ...tun, fragmentation: { ...frag, max_split } } }, true)
                  }
                />
              </div>
            </motion.div>
          )}
        </AnimatePresence>

        {/* Noises */}
        <div className="border-t border-line-subtle pt-1">
          <SwitchRow
            label={t.settings.tunnel.noises}
            hint={t.settings.tunnel.noisesHint}
            checked={tun.enable_noises}
            onChange={(v) => updateSettings({ tunnel: { ...tun, enable_noises: v } }, true)}
          />
        </div>
        <AnimatePresence initial={false}>
          {tun.enable_noises && (
            <motion.div
              key="noises-panel"
              initial={{ opacity: 0, height: 0 }}
              animate={{ opacity: 1, height: "auto" }}
              exit={{ opacity: 0, height: 0 }}
              transition={tokens.effectsFast}
              className="overflow-hidden"
            >
              <div className="content-pane mb-2 flex flex-col divide-y divide-line-subtle p-1.5">
                <SelectSettingRow
                  label={t.settings.tunnel.noiseType}
                  value={noises.noise_type}
                  options={[
                    { value: "rand", label: t.settings.tunnel.noiseTypeRand },
                    { value: "str", label: t.settings.tunnel.noiseTypeStr },
                    { value: "base64", label: t.settings.tunnel.noiseTypeBase64 },
                    { value: "hex", label: t.settings.tunnel.noiseTypeHex },
                  ]}
                  onChange={(noise_type) => {
                    const packet =
                      noise_type === "rand" && !isValidRange(noises.packet, false)
                        ? "10-20"
                        : noises.packet;
                    updateSettings(
                      { tunnel: { ...tun, noises: { ...noises, noise_type, packet } } },
                      true,
                    );
                  }}
                />
                <TextSettingRow
                  label={
                    noises.noise_type === "rand"
                      ? t.settings.tunnel.noisePacketRand
                      : t.settings.tunnel.noisePacketData
                  }
                  value={noises.packet}
                  placeholder={noises.noise_type === "rand" ? "10-20" : ""}
                  validate={(v) =>
                    noises.noise_type === "rand" ? isValidRange(v, false) : v.length > 0
                  }
                  invalidHint={
                    noises.noise_type === "rand" ? t.settings.tunnel.invalidRange : undefined
                  }
                  onCommit={(packet) =>
                    updateSettings({ tunnel: { ...tun, noises: { ...noises, packet } } }, true)
                  }
                />
                <TextSettingRow
                  label={t.settings.tunnel.noiseDelay}
                  value={noises.delay}
                  placeholder="10-16"
                  validate={(v) => isValidRange(v, true)}
                  invalidHint={t.settings.tunnel.invalidRange}
                  onCommit={(delay) =>
                    updateSettings({ tunnel: { ...tun, noises: { ...noises, delay } } }, true)
                  }
                />
                <TextSettingRow
                  label={t.settings.tunnel.noiseReset}
                  value={noises.reset}
                  placeholder="30-60"
                  validate={(v) => isValidRange(v, true)}
                  invalidHint={t.settings.tunnel.invalidRange}
                  onCommit={(reset) =>
                    updateSettings({ tunnel: { ...tun, noises: { ...noises, reset } } }, true)
                  }
                />
              </div>
            </motion.div>
          )}
        </AnimatePresence>

        {/* Multiplexer */}
        <div className="border-t border-line-subtle pt-1">
          <SwitchRow
            label={t.settings.tunnel.multiplexer}
            hint={t.settings.tunnel.multiplexerHint}
            checked={tun.enable_multiplexer}
            onChange={(v) => updateSettings({ tunnel: { ...tun, enable_multiplexer: v } }, true)}
          />
        </div>
        <AnimatePresence initial={false}>
          {tun.enable_multiplexer && (
            <motion.div
              key="mux-panel"
              initial={{ opacity: 0, height: 0 }}
              animate={{ opacity: 1, height: "auto" }}
              exit={{ opacity: 0, height: 0 }}
              transition={tokens.effectsFast}
              className="overflow-hidden"
            >
              <div className="content-pane flex flex-col divide-y divide-line-subtle p-1.5">
                <NumberSettingRow
                  label={t.settings.tunnel.muxTcpConcurrency}
                  value={mux.concurrency}
                  min={-1}
                  max={1024}
                  invalidHint={t.settings.tunnel.invalidRangeRange}
                  onCommit={(concurrency) =>
                    updateSettings({ tunnel: { ...tun, mux: { ...mux, concurrency } } }, true)
                  }
                />
                <NumberSettingRow
                  label={t.settings.tunnel.muxXudpConcurrency}
                  value={mux.xudp_concurrency}
                  min={-1}
                  max={1024}
                  invalidHint={t.settings.tunnel.invalidRangeRange}
                  onCommit={(xudp_concurrency) =>
                    updateSettings(
                      { tunnel: { ...tun, mux: { ...mux, xudp_concurrency } } },
                      true,
                    )
                  }
                />
                <SelectSettingRow
                  label={t.settings.tunnel.muxQuicHandling}
                  value={mux.xudp_proxy_udp443}
                  options={[
                    { value: "reject", label: t.settings.tunnel.quicReject },
                    { value: "allow", label: t.settings.tunnel.quicAllow },
                    { value: "skip", label: t.settings.tunnel.quicSkip },
                  ]}
                  onChange={(xudp_proxy_udp443) =>
                    updateSettings(
                      { tunnel: { ...tun, mux: { ...mux, xudp_proxy_udp443 } } },
                      true,
                    )
                  }
                />
              </div>
            </motion.div>
          )}
        </AnimatePresence>
      </section>

      <section className="content-card flex shrink-0 flex-col gap-4 p-5">
        <h3 className="text-[0.875rem] font-semibold text-ink">{t.settings.tunnel.inboundsTitle}</h3>
        <div className="grid grid-cols-1 gap-4 md:grid-cols-2">
          <div className="content-pane flex flex-col gap-2.5 p-3.5">
            <span className="text-[0.8125rem] font-semibold text-ink">{t.settings.tunnel.socksInbound}</span>
            <div className="grid grid-cols-2 gap-2">
              <label className="flex flex-col gap-1 text-[0.6875rem] text-ink-2">
                {t.settings.tunnel.port}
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
                  className="content-input h-9 px-2.5 font-mono text-[0.75rem]"
                />
              </label>
              <label className="flex flex-col gap-1 text-[0.6875rem] text-ink-2">
                {t.settings.tunnel.authMode}
                <select
                  value={tun.socks.auth_mode}
                  onChange={(e) =>
                    updateSettings(
                      {
                        tunnel: { ...tun, socks: { ...tun.socks, auth_mode: e.target.value as InboundAuthMode } },
                      },
                      true,
                    )
                  }
                  className="content-input h-9 px-2 text-[0.75rem]"
                >
                  <option value="none">{t.settings.tunnel.authNone}</option>
                  <option value="auto">{t.settings.tunnel.authAuto}</option>
                  <option value="custom">{t.settings.tunnel.authCustom}</option>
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
                    placeholder={t.settings.tunnel.username}
                    className="content-input h-9 flex-1 px-2.5 font-mono text-[0.6875rem]"
                  />
                  <button
                    onClick={() => copyText(tun.socks.username, t.settings.tunnel.username)}
                    className="hit-target flex items-center justify-center rounded-field bg-surface-subtle text-ink-2 hover:text-ink"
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
                    placeholder={t.settings.tunnel.password}
                    className="content-input h-9 flex-1 px-2.5 font-mono text-[0.6875rem]"
                  />
                  <button
                    onClick={() => copyText(tun.socks.password, t.settings.tunnel.password)}
                    className="hit-target flex items-center justify-center rounded-field bg-surface-subtle text-ink-2 hover:text-ink"
                  >
                    <Copy className="h-3.5 w-3.5" />
                  </button>
                  {tun.socks.auth_mode === "auto" && (
                    <button
                      onClick={() => api.regenerateInboundCredentials("socks")}
                      className="hit-target flex items-center justify-center rounded-field bg-surface-subtle text-ink-2 hover:text-ink"
                    >
                      <RefreshCw className="h-3.5 w-3.5" />
                    </button>
                  )}
                </div>
              </div>
            )}
          </div>

          <div className="content-pane flex flex-col gap-2.5 p-3.5">
            <div className="flex items-center justify-between">
              <span className="text-[0.8125rem] font-semibold text-ink">{t.settings.tunnel.httpInbound}</span>
              <button
                onClick={() =>
                  updateSettings(
                    { tunnel: { ...tun, http: { ...tun.http, enabled: !tun.http.enabled } } },
                    true,
                  )
                }
                className={`rounded-full px-2.5 py-0.5 text-[0.6875rem] font-medium ${
                  tun.http.enabled ? "badge-ok" : "bg-surface-subtle text-ink-3"
                }`}
              >
                {tun.http.enabled ? t.settings.tunnel.enabled : t.settings.tunnel.disabled}
              </button>
            </div>
            <div className="grid grid-cols-2 gap-2">
              <label className="flex flex-col gap-1 text-[0.6875rem] text-ink-2">
                {t.settings.tunnel.port}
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
                  className="content-input h-9 px-2.5 font-mono text-[0.75rem]"
                />
              </label>
              <label className="flex flex-col gap-1 text-[0.6875rem] text-ink-2">
                {t.settings.tunnel.authMode}
                <select
                  value={tun.http.auth_mode}
                  onChange={(e) =>
                    updateSettings(
                      {
                        tunnel: { ...tun, http: { ...tun.http, auth_mode: e.target.value as InboundAuthMode } },
                      },
                      true,
                    )
                  }
                  className="content-input h-9 px-2 text-[0.75rem]"
                >
                  <option value="none">{t.settings.tunnel.authNone}</option>
                  <option value="auto">{t.settings.tunnel.authAuto}</option>
                  <option value="custom">{t.settings.tunnel.authCustom}</option>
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
                  placeholder={t.settings.tunnel.password}
                  className="content-input h-9 flex-1 px-2.5 font-mono text-[0.6875rem]"
                />
                <button
                  onClick={() => copyText(tun.http.password, t.settings.tunnel.password)}
                  className="hit-target flex items-center justify-center rounded-field bg-surface-subtle text-ink-2 hover:text-ink"
                >
                  <Copy className="h-3.5 w-3.5" />
                </button>
                {tun.http.auth_mode === "auto" && (
                  <button
                    onClick={() => api.regenerateInboundCredentials("http")}
                    className="hit-target flex items-center justify-center rounded-field bg-surface-subtle text-ink-2 hover:text-ink"
                  >
                    <RefreshCw className="h-3.5 w-3.5" />
                  </button>
                )}
              </div>
            )}
          </div>
        </div>
      </section>

      <section className="content-card flex shrink-0 flex-col gap-3 p-5">
        <h3 className="text-[0.875rem] font-semibold text-ink">{t.settings.tunnel.blocklistTitle}</h3>
        <ListEditor
          title={t.settings.tunnel.blocklistHint}
          items={perApp.blocked_apps}
          placeholder={t.settings.tunnel.blocklistPlaceholder}
          addLabel={t.settings.tunnel.addBtn}
          emptyLabel={t.settings.tunnel.empty}
          onChange={(blocked_apps) => updateSettings({ per_app: { ...perApp, blocked_apps } }, true)}
        />
      </section>

      <RoutingPanel />
    </div>
  );
}

function AdvancedSection() {
  const snapshot = usePrismStore((s) => s.snapshot);
  const updateSettings = usePrismStore((s) => s.updateSettings);
  const { t } = useI18n();
  if (!snapshot) return null;
  const { settings } = snapshot;
  const adv = settings.advanced;
  const patch = (partial: Partial<typeof adv>) =>
    updateSettings({ advanced: { ...adv, ...partial } }, true);

  return (
    <div className="flex shrink-0 flex-col gap-4">
      <section className="content-card flex shrink-0 flex-col gap-1 p-5">
        <h3 className="mb-1 text-[0.875rem] font-semibold text-ink">{t.settings.advanced.dnsTitle}</h3>
        <SwitchRow label={t.settings.advanced.localDns} checked={adv.use_local_dns} onChange={(v) => patch({ use_local_dns: v })} />
        <SwitchRow label={t.settings.advanced.dnsFromJson} checked={adv.use_dns_from_json} onChange={(v) => patch({ use_dns_from_json: v })} />
        <SwitchRow label={t.settings.advanced.serverResolving} checked={adv.enable_server_resolving} onChange={(v) => patch({ enable_server_resolving: v })} />
        <SwitchRow label={t.settings.advanced.packetSniffing} checked={adv.packet_sniffing} onChange={(v) => patch({ packet_sniffing: v })} />
        <SwitchRow label={t.settings.advanced.launchStartup} checked={adv.launch_at_startup} onChange={(v) => patch({ launch_at_startup: v })} />
        <SwitchRow label={t.settings.advanced.systemProxy} checked={adv.system_proxy} onChange={(v) => patch({ system_proxy: v })} />
        <SwitchRow label={t.settings.advanced.bypassLocal} checked={adv.bypass_local_addresses} onChange={(v) => patch({ bypass_local_addresses: v })} />
      </section>

      <section className="content-card flex shrink-0 flex-col gap-4 p-5">
        <h3 className="text-[0.875rem] font-semibold text-ink">{t.settings.advanced.exclusionsTitle}</h3>
        <ListEditor
          title={t.settings.advanced.proxyExclusions}
          items={adv.system_proxy_exclusions}
          placeholder="localhost, 127.*, *.local"
          addLabel={t.settings.tunnel.addBtn}
          emptyLabel={t.settings.tunnel.empty}
          onChange={(system_proxy_exclusions) => patch({ system_proxy_exclusions })}
        />
        <ListEditor
          title={t.settings.advanced.excludedRoutes}
          items={adv.excluded_routes}
          placeholder="10.0.0.0/8"
          addLabel={t.settings.tunnel.addBtn}
          emptyLabel={t.settings.tunnel.empty}
          onChange={(excluded_routes) => patch({ excluded_routes })}
        />
      </section>

      <section className="content-card flex shrink-0 flex-col gap-3 p-5">
        <h3 className="text-[0.875rem] font-semibold text-ink">{t.settings.advanced.tunTitle}</h3>
        <SwitchRow label={t.settings.advanced.tunEnabled} checked={adv.tun_enabled} onChange={(v) => patch({ tun_enabled: v })} />
        <SwitchRow label={t.settings.advanced.tunDns} checked={adv.enable_dns_for_tun} onChange={(v) => patch({ enable_dns_for_tun: v })} />
        <div className="grid grid-cols-1 gap-3 sm:grid-cols-3">
          <label className="flex flex-col gap-1.5 text-[0.6875rem] text-ink-2">
            {t.settings.advanced.tunProvider}
            <select
              value={settings.core_backend}
              onChange={(e) => updateSettings({ core_backend: e.target.value as CoreBackend }, true)}
              className="content-input h-10 px-3 text-[0.75rem]"
            >
              <option value="sing-box">Sing-box</option>
              <option value="xray">Xray TUN</option>
              <option value="tun2proxy">tun2proxy</option>
            </select>
          </label>
          <label className="flex flex-col gap-1.5 text-[0.6875rem] text-ink-2">
            {t.settings.advanced.tunStack}
            <select
              value={adv.tun_stack}
              onChange={(e) => patch({ tun_stack: e.target.value })}
              className="content-input h-10 px-3 text-[0.75rem]"
            >
              <option value="mixed">Mixed</option>
              <option value="system">System</option>
              <option value="gvisor">gVisor</option>
            </select>
          </label>
          <label className="flex flex-col gap-1.5 text-[0.6875rem] text-ink-2">
            {t.settings.advanced.tunPreset}
            <select
              value={adv.tun_config_preset}
              onChange={(e) => patch({ tun_config_preset: e.target.value })}
              className="content-input h-10 px-3 text-[0.75rem]"
            >
              <option value="default">{t.settings.advanced.presetDefault}</option>
              <option value="strict">{t.settings.advanced.presetStrict}</option>
              <option value="minimal">{t.settings.advanced.presetMinimal}</option>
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
  const setSubscriptionHwidOverride = usePrismStore((s) => s.setSubscriptionHwidOverride);
  const regenerateHwid = usePrismStore((s) => s.regenerateHwid);
  const resetHwid = usePrismStore((s) => s.resetHwid);
  const pushToast = usePrismStore((s) => s.pushToast);
  const [customMinutes, setCustomMinutes] = useState("");
  const [deviceNameDraft, setDeviceNameDraft] = useState("");
  const [hwidBusy, setHwidBusy] = useState(false);
  const { t } = useI18n();
  const tokens = useMotionTokens();

  const currentDeviceName = snapshot?.settings.device_name ?? "";
  useEffect(() => {
    setDeviceNameDraft(currentDeviceName);
  }, [currentDeviceName]);

  if (!snapshot) return null;
  const { settings, device_identity: identity, subscriptions } = snapshot;

  const applyCustom = () => {
    const val = Number.parseInt(customMinutes, 10);
    if (Number.isNaN(val) || val < 15 || val > 1440) {
      pushToast("warn", t.settings.subs.invalidInterval);
      return;
    }
    updateSettings({ auto_update_interval_minutes: val }, true);
    setCustomMinutes("");
  };

  const copyHwid = async () => {
    await writeText(identity.hwid);
    pushToast("success", t.settings.subs.hwidCopied);
  };

  const handleRegenerate = async () => {
    setHwidBusy(true);
    const ok = await regenerateHwid();
    setHwidBusy(false);
    if (ok) pushToast("success", t.settings.subs.hwidRegenerated);
  };

  const handleReset = async () => {
    setHwidBusy(true);
    const ok = await resetHwid();
    setHwidBusy(false);
    if (ok) pushToast("info", t.settings.subs.hwidReset);
  };

  return (
    <div className="flex shrink-0 flex-col gap-4">
      <div className="content-card flex shrink-0 flex-col gap-4 p-5">
        <SwitchRow
          label={t.settings.subs.disallowDuplicates}
          hint={t.settings.subs.disallowDuplicatesHint}
          checked={settings.disallow_duplicate_servers}
          onChange={(v) => updateSettings({ disallow_duplicate_servers: v }, true)}
        />
        <div className="border-t border-line-subtle pt-3">
          <div className="mb-2 flex items-center justify-between">
            <span className="text-[0.8125rem] font-medium text-ink">{t.settings.subs.intervalTitle}</span>
            <span className="rounded-full bg-surface-subtle px-3 py-0.5 font-mono text-[0.6875rem] text-ink">
              {formatInterval(settings.auto_update_interval_minutes, t.servers.off)}
            </span>
          </div>
          <div className="flex flex-wrap items-center gap-2">
            <div className="m3-connected-group">
              {INTERVAL_PRESETS.map((mins) => {
                const active = settings.auto_update_interval_minutes === mins;
                return (
                  <button
                    key={mins}
                    onClick={() => updateSettings({ auto_update_interval_minutes: mins }, true)}
                    className={`m3-connected-btn m3-connected-btn-pill h-10 min-w-[3.25rem] px-3 text-[0.75rem] font-medium tabular-nums ${
                      active ? "m3-connected-btn-pill-active" : ""
                    }`}
                  >
                    {active && (
                      <motion.span
                        layoutId="sub-interval-pill"
                        transition={tokens.spatialFast}
                        className="m3-connected-btn-thumb"
                      />
                    )}
                    <span className="relative z-10">{formatInterval(mins, t.servers.off)}</span>
                  </button>
                );
              })}
            </div>
            <input
              type="number"
              min={15}
              max={1440}
              value={customMinutes}
              onChange={(e) => setCustomMinutes(e.target.value)}
              placeholder={t.settings.subs.customMin}
              className="content-input ml-auto h-10 w-28 px-3 font-mono text-[0.75rem]"
            />
            <button
              onClick={applyCustom}
              className="h-10 rounded-full border border-line bg-surface-subtle px-3.5 text-[0.6875rem] font-medium text-ink hover:bg-surface-hover"
            >
              {t.settings.subs.set}
            </button>
          </div>
        </div>
      </div>

      <section className="content-card flex shrink-0 flex-col gap-4 p-5">
        <div>
          <h3 className="text-[0.875rem] font-semibold text-ink">{t.settings.subs.hwidTitle}</h3>
          <p className="mt-0.5 text-[0.6875rem] text-ink-2">{t.settings.subs.hwidHint}</p>
        </div>

        <SwitchRow
          label={t.settings.subs.sendHwid}
          hint={t.settings.subs.sendHwidHint}
          checked={settings.send_hwid}
          onChange={(v) => updateSettings({ send_hwid: v }, true)}
        />

        <div className="content-pane flex flex-col gap-3 p-4">
          <label className="flex flex-col gap-1.5">
            <span className="text-[0.75rem] font-medium text-ink-2">{t.settings.subs.deviceName}</span>
            <input
              value={deviceNameDraft}
              onChange={(e) => {
                const next = e.target.value;
                setDeviceNameDraft(next);
                void updateSettings({ device_name: next }, false);
              }}
              placeholder={`${t.settings.subs.deviceNamePlaceholder}: ${identity.default_device_model}`}
              maxLength={64}
              className="content-input h-10 px-3 text-[0.8125rem] placeholder:text-ink-3"
            />
            <span className="text-[0.6875rem] text-ink-3">{t.settings.subs.deviceNameHint}</span>
          </label>

          <div className="flex flex-col gap-1.5 border-t border-line-subtle pt-3">
            <span className="text-[0.75rem] font-medium text-ink-2">{t.settings.subs.currentHwid}</span>
            <div className="flex flex-wrap items-center gap-2">
              <code className="selectable flex-1 break-all rounded-field border border-line bg-surface-subtle px-3 py-2 font-mono text-[0.8125rem] font-semibold tracking-wider text-ink">
                {identity.hwid}
              </code>
              <button
                type="button"
                onClick={copyHwid}
                className="inline-flex h-9 shrink-0 items-center gap-1.5 rounded-full border border-line bg-surface-subtle px-3 text-[0.6875rem] font-medium text-ink hover:bg-surface-hover"
              >
                <Copy className="h-3.5 w-3.5" />
                {t.settings.subs.copyHwid}
              </button>
              <button
                type="button"
                disabled={hwidBusy}
                onClick={handleRegenerate}
                className="inline-flex h-9 shrink-0 items-center gap-1.5 rounded-full border border-accent-border bg-accent-soft px-3 text-[0.6875rem] font-medium text-[var(--accent-on-soft)] hover:opacity-90 disabled:opacity-50"
              >
                <RefreshCw className={`h-3.5 w-3.5 ${hwidBusy ? "animate-spin" : ""}`} />
                {t.settings.subs.regenerateHwid}
              </button>
              {identity.is_overridden && (
                <button
                  type="button"
                  disabled={hwidBusy}
                  onClick={handleReset}
                  className="inline-flex h-9 shrink-0 items-center gap-1.5 rounded-full border border-line bg-surface-subtle px-3 text-[0.6875rem] font-medium text-ink-2 hover:bg-surface-hover hover:text-ink disabled:opacity-50"
                >
                  <RotateCcw className="h-3.5 w-3.5" />
                  {t.settings.subs.resetHwid}
                </button>
              )}
            </div>
          </div>

          <div className="flex flex-wrap gap-x-4 gap-y-1 border-t border-line-subtle pt-2.5 font-mono text-[0.6875rem] text-ink-3">
            <span>
              <span className="text-ink-2">{t.settings.subs.effectiveHeaders}:</span>
            </span>
            <span>x-device-os: {identity.device_os}</span>
            <span>x-ver-os: {identity.ver_os}</span>
            <span>x-device-model: {identity.device_model}</span>
          </div>
        </div>

        {subscriptions.length > 0 && (
          <div className="flex flex-col gap-2 border-t border-line-subtle pt-3">
            <span className="text-[0.75rem] font-medium text-ink-2">{t.settings.subs.perSubHwidTitle}</span>
            <div className="m3-group-list">
              {subscriptions.map((sub) => {
                const modeValue =
                  sub.send_hwid_override === true
                    ? "on"
                    : sub.send_hwid_override === false
                      ? "off"
                      : "inherit";
                return (
                  <div
                    key={sub.id}
                    className="m3-group-item flex flex-wrap items-center justify-between gap-3 px-3.5 py-2.5"
                  >
                    <span className="min-w-0 flex-1 truncate text-[0.8125rem] font-medium text-ink">
                      {sub.name}
                    </span>
                    <select
                      value={modeValue}
                      onChange={(e) => {
                        const v = e.target.value;
                        void setSubscriptionHwidOverride(
                          sub.id,
                          v === "on" ? true : v === "off" ? false : null,
                        );
                      }}
                      className="content-input h-9 px-2.5 text-[0.75rem]"
                    >
                      <option value="inherit">{t.settings.subs.hwidInherit}</option>
                      <option value="on">{t.settings.subs.hwidForceOn}</option>
                      <option value="off">{t.settings.subs.hwidForceOff}</option>
                    </select>
                  </div>
                );
              })}
            </div>
          </div>
        )}
      </section>
    </div>
  );
}

function PingSection() {
  const snapshot = usePrismStore((s) => s.snapshot);
  const updateSettings = usePrismStore((s) => s.updateSettings);
  const { t } = useI18n();
  const tokens = useMotionTokens();
  if (!snapshot) return null;
  const p = snapshot.settings.ping;
  const patch = (partial: Partial<typeof p>, immediate = true) =>
    updateSettings({ ping: { ...p, ...partial } }, immediate);

  const types: { id: PingType; label: string }[] = [
    { id: "proxy_get", label: t.settings.ping.viaProxyGet },
    { id: "proxy_head", label: t.settings.ping.viaProxyHead },
    { id: "tcp", label: t.settings.ping.tcp },
    { id: "icmp", label: t.settings.ping.icmp },
  ];

  return (
    <div className="content-card flex shrink-0 flex-col gap-4 p-5">
      <div>
        <span className="mb-2 block text-[0.75rem] font-medium text-ink-2">{t.settings.ping.pingType}</span>
        <div className="m3-connected-group">
          {types.map((tp) => {
            const active = p.ping_type === tp.id;
            return (
              <button
                key={tp.id}
                onClick={() => patch({ ping_type: tp.id })}
                className={`m3-connected-btn m3-connected-btn-pill h-10 px-4 text-[0.75rem] font-medium ${
                  active ? "m3-connected-btn-pill-active" : ""
                }`}
              >
                {active && (
                  <motion.span
                    layoutId="ping-type-pill"
                    transition={tokens.spatialFast}
                    className="m3-connected-btn-thumb"
                  />
                )}
                <span className="relative z-10">{tp.label}</span>
              </button>
            );
          })}
        </div>
      </div>

      <p className="badge-info rounded-field px-3 py-2 text-[0.6875rem]">{t.settings.ping.honestNote}</p>

      <div className="grid grid-cols-1 gap-3 sm:grid-cols-3">
        <label className="flex flex-col gap-1.5 text-[0.75rem] text-ink-2">
          {t.settings.ping.proxyMode}
          <select
            value={p.proxy_mode}
            onChange={(e) => patch({ proxy_mode: e.target.value as ProxyPingMode })}
            className="content-input h-11 px-3 text-[0.8125rem]"
          >
            <option value="default">default</option>
            <option value="double">double</option>
            <option value="keepalive">keepalive</option>
          </select>
        </label>
        <label className="flex flex-col gap-1.5 text-[0.75rem] text-ink-2">
          {t.settings.ping.maxConcurrent}
          <input
            type="number"
            min={1}
            max={64}
            value={p.max_concurrent}
            onChange={(e) => patch({ max_concurrent: Number(e.target.value) || 10 }, false)}
            className="content-input h-11 px-3 font-mono text-[0.8125rem]"
          />
        </label>
        <label className="flex flex-col gap-1.5 text-[0.75rem] text-ink-2">
          {t.settings.ping.displayMode}
          <select
            value={p.display_mode}
            onChange={(e) => patch({ display_mode: e.target.value as PingDisplayMode })}
            className="content-input h-11 px-3 text-[0.8125rem]"
          >
            <option value="time">{t.settings.ping.modeTime}</option>
            <option value="icon">{t.settings.ping.modeIcon}</option>
          </select>
        </label>
      </div>

      <label className="flex flex-col gap-1.5 text-[0.75rem] text-ink-2">
        {t.settings.ping.testUrl}
        <input
          value={p.test_url}
          onChange={(e) => patch({ test_url: e.target.value }, false)}
          className="content-input h-11 px-3 font-mono text-[0.75rem]"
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
  const setupLinuxPrivileges = usePrismStore((s) => s.setupLinuxPrivileges);
  const removeLinuxPolkitRule = usePrismStore((s) => s.removeLinuxPolkitRule);
  const isSettingUpPrivileges = usePrismStore((s) => s.isSettingUpPrivileges);
  const redetectCores = usePrismStore((s) => s.redetectCores);
  const updateSettings = usePrismStore((s) => s.updateSettings);
  const [pathDrafts, setPathDrafts] = useState<Partial<Record<CoreBackend, string>>>({});
  const { t } = useI18n();
  const theme = useAppTheme();
  const tokens = useMotionTokens();
  if (!snapshot) return null;

  const sourceLabel = (src: string) =>
    src === "bundled"
      ? t.settings.cores.sourceBundled
      : src === "downloaded"
        ? t.settings.cores.sourceDownloaded
        : src === "custom"
          ? t.settings.cores.sourceCustom
          : src === "system"
            ? t.settings.cores.sourceSystem
            : t.settings.cores.sourceMissing;

  return (
    <div className="content-card flex shrink-0 flex-col gap-3 p-5">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div>
          <h3 className="text-[0.875rem] font-semibold text-ink">{t.settings.cores.title}</h3>
          <p className="text-[0.6875rem] text-ink-2">{t.settings.cores.subtitle}</p>
        </div>
        <button
          onClick={redetectCores}
          className="inline-flex h-10 items-center gap-1.5 rounded-full border border-line bg-surface-subtle px-4 text-[0.6875rem] font-medium text-ink hover:bg-surface-hover"
        >
          <RefreshCw className="h-3.5 w-3.5" />
          {t.settings.cores.rescan}
        </button>
      </div>

      <div className="flex flex-col gap-3">
        {snapshot.platform === "linux" && (
          <div className="content-pane flex flex-col gap-3 p-4">
            <div className="flex flex-wrap items-start justify-between gap-3">
              <div className="min-w-0 flex-1">
                <div className="flex flex-wrap items-center gap-2">
                  <Shield className="h-4 w-4 text-accent" />
                  <h4 className="text-[0.8125rem] font-semibold text-ink">
                    {t.settings.cores.linuxSetupTitle}
                  </h4>
                </div>
                <p className="mt-1 break-words text-[0.6875rem] text-ink-2 [overflow-wrap:anywhere]">
                  {t.settings.cores.linuxSetupDesc}
                </p>
              </div>
              <div className="flex shrink-0 flex-wrap items-center gap-2">
                {snapshot.linux_privileges.polkit_rule_installed && !snapshot.linux_privileges.is_root && (
                  <button
                    disabled={isSettingUpPrivileges}
                    onClick={removeLinuxPolkitRule}
                    className="inline-flex h-9 items-center gap-1.5 rounded-full border border-line bg-surface-subtle px-3 text-[0.6875rem] font-medium text-ink-2 hover:bg-surface-hover hover:text-ink disabled:opacity-50"
                  >
                    <Trash2 className="h-3.5 w-3.5" />
                    {t.settings.cores.removeDnsRule}
                  </button>
                )}
                <motion.button
                  whileTap={{ scale: 0.95 }}
                  disabled={
                    isSettingUpPrivileges ||
                    snapshot.linux_privileges.is_root ||
                    (snapshot.linux_privileges.all_cores_have_caps &&
                      snapshot.linux_privileges.polkit_rule_installed)
                  }
                  onClick={setupLinuxPrivileges}
                  className="inline-flex h-9 items-center gap-1.5 rounded-full border border-accent-border bg-accent-soft px-3.5 text-[0.6875rem] font-semibold text-ink hover:opacity-90 disabled:opacity-55"
                >
                  {isSettingUpPrivileges ? (
                    <ExpressiveLoader size={14} />
                  ) : snapshot.linux_privileges.all_cores_have_caps &&
                    snapshot.linux_privileges.polkit_rule_installed ? (
                    <CheckCircle2 className="h-3.5 w-3.5 text-[var(--sem-green)]" />
                  ) : (
                    <Shield className="h-3.5 w-3.5" />
                  )}
                  {isSettingUpPrivileges
                    ? t.settings.cores.settingUp
                    : snapshot.linux_privileges.all_cores_have_caps &&
                        snapshot.linux_privileges.polkit_rule_installed
                      ? t.settings.cores.allSet
                      : t.settings.cores.runOneTimeSetup}
                </motion.button>
              </div>
            </div>
            <div className="flex flex-wrap items-center gap-2 text-[0.6875rem]">
              <span
                className={`rounded-tag px-2 py-0.5 font-medium ${
                  snapshot.linux_privileges.all_cores_have_caps ? "badge-ok" : "badge-warn"
                }`}
              >
                {snapshot.linux_privileges.all_cores_have_caps
                  ? t.settings.cores.capsReady
                  : `${snapshot.linux_privileges.cores_missing_caps.length} ${t.settings.cores.capsMissing}`}
              </span>
              <span
                className={`rounded-tag px-2 py-0.5 font-medium ${
                  snapshot.linux_privileges.polkit_rule_installed ? "badge-ok" : "badge-warn"
                }`}
              >
                {snapshot.linux_privileges.polkit_rule_installed
                  ? t.settings.cores.polkitReady
                  : t.settings.cores.polkitMissing}
              </span>
              <span className="text-ink-3">{snapshot.linux_privileges.summary}</span>
            </div>
          </div>
        )}
        {snapshot.cores.map((core) => {
          const prog = progressMap[core.backend];
          const busy = prog && ["fetching_release", "downloading", "extracting"].includes(prog.stage);
          const draft = pathDrafts[core.backend] ?? snapshot.settings.custom_core_paths[core.backend] ?? "";

          return (
            <div key={core.backend} className="content-pane p-4">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <div className="flex flex-wrap items-center gap-2">
                  {core.available ? (
                    <CheckCircle2 className="h-4 w-4 text-[var(--sem-green)]" />
                  ) : (
                    <ShieldAlert className="h-4 w-4 text-[var(--sem-red)]" />
                  )}
                  <span className="font-mono text-[0.8125rem] font-semibold text-ink">{core.backend}</span>
                  <span className={`rounded-tag px-2 py-0.5 text-[0.6875rem] font-medium ${core.available ? "badge-ok" : "badge-error"}`}>
                    {core.available ? core.version ?? t.settings.cores.installed : t.settings.cores.notFound}
                  </span>
                  <span className="rounded-tag bg-surface-subtle px-2 py-0.5 text-[0.6875rem] text-ink-2">
                    {sourceLabel(core.source)}
                  </span>
                </div>

                <div className="flex flex-wrap items-center gap-2">
                  {core.available && !core.has_tun_privilege && snapshot.platform === "linux" && (
                    <button
                      onClick={() => grantTunPrivilege(core.backend)}
                      className="badge-warn inline-flex h-9 items-center gap-1.5 rounded-full px-3 text-[0.6875rem] font-medium hover:opacity-90"
                    >
                      <Shield className="h-3.5 w-3.5" />
                      {t.settings.cores.grantTun}
                    </button>
                  )}
                  <motion.button
                    whileTap={{ scale: 0.95, transition: tokens.spatialFast }}
                    disabled={!!busy}
                    onClick={() => downloadCore(core.backend)}
                    className="inline-flex h-9 items-center gap-1.5 rounded-full border border-accent-border bg-accent-soft px-3.5 text-[0.6875rem] font-semibold text-[var(--accent-on-soft)] hover:opacity-90 disabled:opacity-50"
                  >
                    {busy ? <ExpressiveLoader size={14} /> : <Download className="h-3.5 w-3.5" />}
                    {core.available ? t.settings.cores.updateLatest : t.settings.cores.downloadInstall}
                  </motion.button>
                </div>
              </div>

              {prog && prog.stage !== "done" && (
                <div className="mt-2.5 flex flex-col gap-1">
                  <div className="flex items-center justify-between text-[0.6875rem] text-ink-2">
                    <span className="break-words">{prog.message}</span>
                    <span className="font-mono tabular-nums">
                      {prog.percent !== null ? `${prog.percent}%` : formatBytes(prog.downloaded_bytes)}
                    </span>
                  </div>
                  <WavyProgress
                    percent={prog.percent ?? 0}
                    indeterminate={prog.percent === null}
                    theme={theme}
                  />
                </div>
              )}

              {core.path && (
                <p className="selectable mt-1.5 break-all font-mono text-[0.6875rem] text-ink-3">
                  {core.path}
                </p>
              )}
              <p className="selectable mt-1 break-words text-[0.6875rem] text-ink-2 [overflow-wrap:anywhere]">
                {core.privilege_hint}
              </p>

              <div className="mt-2.5 flex gap-2">
                <input
                  value={draft}
                  onChange={(e) => setPathDrafts((d) => ({ ...d, [core.backend]: e.target.value }))}
                  placeholder={`${t.settings.cores.customPath} ${core.backend}`}
                  className="content-input h-9 flex-1 px-3 font-mono text-[0.6875rem] placeholder:text-ink-3"
                />
                <button
                  onClick={() => updateSettings({ custom_core_paths: { [core.backend]: draft } }, true)}
                  className="h-9 shrink-0 rounded-full border border-line bg-surface-subtle px-4 text-[0.6875rem] font-medium text-ink hover:bg-surface-hover"
                >
                  {t.settings.cores.apply}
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
  const { t } = useI18n();
  const tokens = useMotionTokens();
  if (!snapshot) return null;

  return (
    <div className="content-card flex shrink-0 flex-col gap-3 p-5">
      <h3 className="text-[0.875rem] font-semibold text-ink">{t.settings.logs.title}</h3>
      <p className="text-[0.6875rem] text-ink-2">{t.settings.logs.hint}</p>
      <div className="m3-connected-group">
        {LOG_LEVELS.map((lv) => {
          const active = snapshot.settings.log_level === lv;
          return (
            <button
              key={lv}
              onClick={() => updateSettings({ log_level: lv }, true)}
              className={`m3-connected-btn m3-connected-btn-pill h-10 min-w-[4.5rem] px-4 text-[0.75rem] font-medium capitalize ${
                active ? "m3-connected-btn-pill-active" : ""
              }`}
            >
              {active && (
                <motion.span
                  layoutId="settings-log-level-pill"
                  transition={tokens.spatialFast}
                  className="m3-connected-btn-thumb"
                />
              )}
              <span className="relative z-10">{lv}</span>
            </button>
          );
        })}
      </div>
    </div>
  );
}

function ResetSection() {
  const pushToast = usePrismStore((s) => s.pushToast);
  const { t } = useI18n();
  const tokens = useMotionTokens();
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
    { title: t.settings.reset.userData, desc: t.settings.reset.userDataDesc, danger: true, run: () => api.resetUserData() },
    { title: t.settings.reset.settings, desc: t.settings.reset.settingsDesc, danger: false, run: () => api.resetSettings() },
    { title: t.settings.reset.tun, desc: t.settings.reset.tunDesc, danger: false, run: () => api.resetTunConfig() },
    { title: t.settings.reset.restart, desc: t.settings.reset.restartDesc, danger: false, run: () => api.restartBackgroundService() },
  ];

  return (
    <div className="content-card flex shrink-0 flex-col gap-2.5 p-5">
      <div className="m3-group-list">
        {actions.map((a) => (
          <div key={a.title} className="m3-group-item flex flex-wrap items-center justify-between gap-3 px-4 py-3">
            <div className="min-w-0 flex-1">
              <p className="text-[0.8125rem] font-semibold text-ink">{a.title}</p>
              <p className="text-[0.6875rem] text-ink-2">{a.desc}</p>
            </div>
            <button
              onClick={() => setConfirmAction(a)}
              className={`inline-flex h-10 shrink-0 items-center gap-1.5 rounded-full border px-4 text-[0.75rem] font-medium ${
                a.danger ? "badge-error hover:opacity-90" : "border-line bg-surface-subtle text-ink hover:bg-surface-hover"
              }`}
            >
              {a.danger ? <Trash2 className="h-3.5 w-3.5" /> : <RotateCcw className="h-3.5 w-3.5" />}
              {t.settings.reset.run}
            </button>
          </div>
        ))}
      </div>

      <AnimatePresence>
        {confirmAction && (
          <motion.div
            initial={{ opacity: 0 }}
            animate={{ opacity: 1 }}
            exit={{ opacity: 0 }}
            transition={tokens.effectsFast}
            onClick={() => setConfirmAction(null)}
            className="modal-scrim fixed inset-0 z-50 flex items-center justify-center p-6"
          >
            <motion.div
              initial={{ opacity: 0, scale: 0.96, y: 8 }}
              animate={{ opacity: 1, scale: 1, y: 0 }}
              exit={{ opacity: 0, scale: 0.96, y: 8 }}
              transition={tokens.spatialSlow}
              onClick={(e) => e.stopPropagation()}
              className="prism-surface-floating flex w-full max-w-[26rem] flex-col gap-4 rounded-card p-5"
            >
              <div className="flex items-start gap-3">
                <AlertTriangle className="mt-0.5 h-5 w-5 shrink-0 text-[var(--sem-orange)]" />
                <div>
                  <h3 className="text-[0.9375rem] font-semibold text-ink">{confirmAction.title}?</h3>
                  <p className="mt-1 text-[0.75rem] text-ink-2">{confirmAction.desc}</p>
                </div>
              </div>
              <div className="flex justify-end gap-2">
                <button
                  onClick={() => setConfirmAction(null)}
                  className="h-10 rounded-full border border-line bg-surface-subtle px-4 text-[0.75rem] font-medium text-ink"
                >
                  {t.settings.reset.cancel}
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
                  className={`h-10 rounded-full px-5 text-[0.75rem] font-semibold text-ink ${
                    confirmAction.danger ? "badge-error" : "border border-accent-border bg-accent-soft"
                  }`}
                >
                  {t.settings.reset.confirm}
                </button>
              </div>
            </motion.div>
          </motion.div>
        )}
      </AnimatePresence>
    </div>
  );
}
