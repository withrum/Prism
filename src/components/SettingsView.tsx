import { useEffect, useId, useMemo, useState } from "react";
import { AnimatePresence, motion } from "framer-motion";
import {
  Activity,
  ArrowLeft,
  Check,
  CheckCircle2,
  ChevronRight,
  Copy,
  Cpu,
  Download,
  Eye,
  EyeOff,
  Moon,
  Palette,
  RefreshCw,
  RotateCcw,
  Rss,
  Search,
  Shield,
  ShieldAlert,
  ShieldCheck,
  Sliders,
  Sun,
  Trash2,
  Waypoints,
} from "lucide-react";
import { useI18n } from "../i18n";
import { copyTextSafe } from "../lib/clipboard";
import { formatBackendMessage, formatCoreSource } from "../lib/errors";
import { formatBytes, formatInterval, maskSensitive } from "../lib/format";
import { getUserAgentPresetOptions, normalizeUserAgentPreset } from "../lib/userAgent";
import {
  isValidBase64,
  isValidCidr,
  isValidDnsDomain,
  isValidHex as isValidHexBytes,
  isValidHttpUrl,
  isValidIp,
  isValidRange,
  sanitizeSingleLineHeader,
} from "../lib/validation";
import { usePrismStore } from "../store/usePrismStore";
import {
  DEFAULT_FLUID_ACCENT,
  FLUID_PRESETS,
  getFluidPreviewGradient,
  getFluidSwatchTokens,
} from "../theme/liquidFluid";
import {
  DEFAULT_M3_ACCENT,
  getM3SwatchTones,
  isValidHex,
  M3_PRESETS,
} from "../theme/material3";
import { useAppTheme, useMotionTokens } from "../lib/motion";
import type {
  CoreBackend,
  FragmentationSettings,
  InboundAuthMode,
  KillSwitchMode,
  KillSwitchSettings,
  MultiplexerSettings,
  NoiseSettings,
  PingDisplayMode,
  PingType,
  ProxyPingMode,
  SettingsSection,
  UserAgentPreset,
} from "../types/prism";
import { ConfirmDialog } from "./ui/ConfirmDialog";
import {
  ExpressiveLoader,
  ExpressiveShape,
  ExpressiveShapeBadge,
  WavyProgress,
} from "./ui/ExpressiveShape";
import { M3Slider } from "./ui/M3Slider";
import { PrismSelect } from "./ui/PrismSelect";
import { PrismSwitch, PrismSwitchRow, PrismSwitchThumb } from "./ui/PrismSwitch";

const INTERVAL_PRESETS = [0, 15, 30, 60, 120, 360, 720, 1440];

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

const SERVER_DNS_PRESETS = [
  { id: "auto", label: "System", ip: "", domain: "" },
  { id: "cloudflare", label: "Cloudflare", ip: "1.1.1.1", domain: "cloudflare-dns.com" },
  { id: "google", label: "Google", ip: "8.8.8.8", domain: "dns.google" },
  { id: "quad9", label: "Quad9", ip: "9.9.9.9", domain: "dns.quad9.net" },
  { id: "adguard", label: "AdGuard", ip: "94.140.14.14", domain: "dns.adguard-dns.com" },
] as const;

export function SettingsView() {
  const section = usePrismStore((s) => s.settingsSection);
  const setSection = usePrismStore((s) => s.setSettingsSection);
  const themeMode = usePrismStore((s) => s.snapshot?.settings.interface.theme_mode);
  const updateSettings = usePrismStore((s) => s.updateSettings);
  const { t } = useI18n();
  const theme = useAppTheme();
  const tokens = useMotionTokens();
  const isM3 = theme === "material3";
  const isDark = themeMode !== "light";
  const [searchQuery, setSearchQuery] = useState("");

  const hubItems = useMemo(
    (): { id: SettingsSection; label: string; desc: string; keywords: string; icon: typeof Palette }[] => [
      {
        id: "interface",
        ...t.settings.sections.interface,
        keywords: "theme dark light color palette accent oklch language scale privacy solid fallback",
        icon: Palette,
      },
      {
        id: "tunnel",
        ...t.settings.sections.tunnel,
        keywords: "routing json per-app blocklist socks http inbound port lan fragmentation noise mux user-agent killswitch kill switch firewall nftables wfp strict always-on leak",
        icon: Waypoints,
      },
      {
        id: "advanced",
        ...t.settings.sections.advanced,
        keywords: "dns ip domain doh dot server resolving sniffing startup autostart system proxy exclusions cidr tun stack gvisor preset",
        icon: Sliders,
      },
      {
        id: "subscriptions",
        ...t.settings.sections.subscriptions,
        keywords: "duplicate interval auto-update hwid device model headers override",
        icon: Rss,
      },
      {
        id: "ping",
        ...t.settings.sections.ping,
        keywords: "latency tcp icmp proxy get head test url concurrent icon",
        icon: Activity,
      },
      {
        id: "cores",
        ...t.settings.sections.cores,
        keywords: "sing-box xray tun2proxy binary update download polkit cap_net_admin linux privilege",
        icon: Cpu,
      },
      {
        id: "reset",
        ...t.settings.sections.reset,
        keywords: "reset clear delete restart service defaults tun user data",
        icon: RotateCcw,
      },
    ],
    [t],
  );

  const filteredItems = useMemo(() => {
    const q = searchQuery.trim().toLowerCase();
    if (!q) return hubItems;
    return hubItems.filter(
      (i) =>
        i.label.toLowerCase().includes(q) ||
        i.desc.toLowerCase().includes(q) ||
        i.keywords.includes(q),
    );
  }, [hubItems, searchQuery]);

  // On desktop two-pane layout default to "interface" when no section is explicitly selected.
  const effectiveDesktopSection: SettingsSection = section ?? "interface";
  const activeMeta = hubItems.find((i) => i.id === effectiveDesktopSection);

  const renderSection = (sec: SettingsSection) => {
    switch (sec) {
      case "interface":
        return <InterfaceSection />;
      case "tunnel":
        return <TunnelSection />;
      case "advanced":
        return <AdvancedSection />;
      case "subscriptions":
        return <SubscriptionsSection />;
      case "ping":
        return <PingSection />;
      case "cores":
        return <CoresSection />;
      case "reset":
        return <ResetSection />;
    }
  };

  return (
    <div className="flex h-full min-h-0 flex-1 flex-col gap-3">
      {/* Narrow-viewport header with explicit Back button */}
      <div className="flex shrink-0 items-center gap-2 text-[0.875rem] md:hidden">
        {section && (
          <button
            type="button"
            onClick={() => setSection(null)}
            aria-label={t.common.back}
            className="hit-target flex h-9 w-9 items-center justify-center rounded-full text-ink-2 hover:bg-surface-hover hover:text-ink"
          >
            <ArrowLeft className="h-4 w-4" />
          </button>
        )}
        <button
          type="button"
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
            <span className="truncate font-semibold text-ink">{activeMeta?.label}</span>
          </>
        )}
      </div>

      {/* Desktop two-pane layout */}
      <div className="grid min-h-0 flex-1 grid-cols-1 gap-5 md:grid-cols-[min(14.5rem,26vw)_minmax(0,1fr)] md:grid-rows-[minmax(0,1fr)]">
        {/* Left navigation rail (hidden on narrow mobile when a section is open) */}
        <aside
          className={`flex min-h-0 flex-col gap-3 ${
            isM3 ? "overflow-hidden" : "overflow-visible"
          } ${
            section ? "hidden md:flex" : "flex"
          }`}
        >
          <div className="relative shrink-0">
            <Search className="pointer-events-none absolute left-3.5 top-1/2 h-4 w-4 -translate-y-1/2 text-ink-3" />
            <input
              value={searchQuery}
              onChange={(e) => setSearchQuery(e.target.value)}
              placeholder={t.settings.searchPlaceholder}
              aria-label={t.settings.searchPlaceholder}
              className="m3-search-bar h-10 w-full pl-10 pr-3.5 text-[0.8125rem] placeholder:text-ink-3"
            />
          </div>

          <nav
            aria-label={t.settings.title}
            className={`m3-group-list min-h-0 flex-1 overflow-y-auto ${
              isM3 ? "pr-1 pb-2" : "-mx-2.5 px-2.5 pb-4"
            }`}
          >
            {filteredItems.length === 0 ? (
              <p className="px-3 py-6 text-center text-[0.75rem] text-ink-3">
                {t.settings.noResults}
              </p>
            ) : (
              filteredItems.map(({ id, label, desc, icon: Icon }) => {
                const isSelected = effectiveDesktopSection === id;
                return (
                  <motion.button
                    type="button"
                    key={id}
                    whileTap={{ scale: 0.985, transition: tokens.spatialFast }}
                    onClick={() => setSection(id)}
                    aria-current={isSelected ? "page" : undefined}
                    className={`m3-group-item flex shrink-0 items-center justify-between gap-3 px-3 py-2.5 text-left ${
                      isSelected ? "md:m3-group-item-selected" : ""
                    }`}
                  >
                    <div className="flex min-w-0 items-center gap-3">
                      {isSelected && isM3 ? (
                        <ExpressiveShapeBadge
                          shape="squircle"
                          size={32}
                          fill="var(--primary)"
                          color="var(--on-primary)"
                        >
                          <Icon className="h-4 w-4" strokeWidth={2.1} />
                        </ExpressiveShapeBadge>
                      ) : (
                        <span
                          className={`flex h-8 w-8 shrink-0 items-center justify-center rounded-full ${
                            isSelected
                              ? "bg-accent-soft text-[var(--accent-on-soft)] md:bg-transparent"
                              : "text-ink-2"
                          }`}
                        >
                          <Icon className="h-[1.0625rem] w-[1.0625rem]" strokeWidth={1.85} />
                        </span>
                      )}
                      <div className="flex min-w-0 flex-col">
                        <span
                          className={`truncate text-[0.875rem] text-ink ${
                            isSelected ? "font-semibold" : "font-medium"
                          }`}
                        >
                          {label}
                        </span>
                        <span className="truncate text-[0.75rem] text-ink-2 md:hidden">
                          {desc}
                        </span>
                      </div>
                    </div>
                    <ChevronRight className="h-4 w-4 shrink-0 text-ink-3 md:hidden" />
                  </motion.button>
                );
              })
            )}
          </nav>
        </aside>

        {/* Right content pane — constrained to comfortable M3 reading column (max-w-46rem) */}
        <div
          className={`flex min-h-0 min-w-0 flex-col overflow-y-auto ${
            isM3 ? "pr-1 pb-4" : "-mx-3 -mt-1.5 px-3 pt-1.5 pb-5"
          } ${
            section ? "flex" : "hidden md:flex"
          }`}
        >
          <motion.div
            key={effectiveDesktopSection}
            initial={{ opacity: 0, x: 8 }}
            animate={{ opacity: 1, x: 0 }}
            transition={tokens.effectsFast}
            className="flex w-full max-w-[46rem] shrink-0 flex-col gap-5"
          >
            {/* Desktop Section Header (+ Dark/Light polarity toggle for Interface) */}
            <header className="hidden items-start justify-between gap-4 md:flex">
              <div className="min-w-0 flex-1">
                <h1 className="m3-headline-small text-ink">{activeMeta?.label}</h1>
                {activeMeta?.desc && (
                  <p className="mt-0.5 text-[0.8125rem] text-ink-2">{activeMeta.desc}</p>
                )}
              </div>
              {effectiveDesktopSection === "interface" && (
                <ModePolarityToggle
                  isDark={isDark}
                  darkLabel={t.settings.iface.dark}
                  lightLabel={t.settings.iface.light}
                  layoutId="mode-polarity-desktop"
                  onChange={(mode) => updateSettings({ interface: { theme_mode: mode } }, true)}
                />
              )}
            </header>

            {renderSection(effectiveDesktopSection)}
          </motion.div>
        </div>
      </div>
    </div>
  );
}

// ───────────────────────────── shared controls ─────────────────────────────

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
  const id = useId();
  return (
    <div className="flex min-h-11 w-full flex-wrap items-center justify-between gap-2 rounded-field px-2 py-1.5 hover:bg-surface-hover sm:flex-nowrap sm:gap-3">
      <label htmlFor={id} className="min-w-0 text-[0.8125rem] font-medium text-ink">
        {label}
      </label>
      <PrismSelect
        id={id}
        compact
        value={value}
        options={options}
        onChange={onChange}
        ariaLabel={label}
        className="w-44 max-w-full shrink-0"
      />
    </div>
  );
}

function TextSettingRow({
  label,
  value,
  placeholder,
  validate,
  invalidHint,
  inputClassName = "w-44",
  onCommit,
}: {
  label: string;
  value: string;
  placeholder?: string;
  validate?: (v: string) => boolean;
  invalidHint?: string;
  inputClassName?: string;
  onCommit: (v: string) => void;
}) {
  const id = useId();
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
      <div className="flex min-h-9 w-full flex-wrap items-center justify-between gap-2 sm:flex-nowrap sm:gap-3">
        <label htmlFor={id} className="text-[0.8125rem] font-medium text-ink">
          {label}
        </label>
        <input
          id={id}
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
          className={`content-input h-9 shrink-0 px-3 font-mono text-[0.8125rem] tabular-nums placeholder:text-ink-3 ${inputClassName} ${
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
  const id = useId();
  const [draft, setDraft] = useState(String(value));
  useEffect(() => {
    setDraft(String(value));
  }, [value]);

  const parsed = Number(draft.trim());
  const isWhole = draft.trim() !== "" && draft.trim() !== "-" && Number.isInteger(parsed);
  const isOutOfRange = isWhole && (parsed < min || parsed > max);
  const isInvalid = draft.trim() !== "" && draft.trim() !== "-" && (!isWhole || isOutOfRange);

  const commit = (raw: string) => {
    const trimmed = raw.trim();
    const n = Number(trimmed);
    if (trimmed === "" || trimmed === "-" || !Number.isFinite(n)) {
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
      <div className="flex min-h-9 w-full flex-wrap items-center justify-between gap-2 sm:flex-nowrap sm:gap-3">
        <label htmlFor={id} className="min-w-0 text-[0.8125rem] font-medium text-ink">
          {label}
        </label>
        <input
          id={id}
          type="number"
          min={min}
          max={max}
          step={1}
          value={draft}
          onChange={(e) => setDraft(e.target.value)}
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
          className={`content-input h-9 w-36 max-w-full shrink-0 px-3 font-mono text-[0.8125rem] tabular-nums ${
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
  removeAriaPrefix,
  validate,
  invalidHint,
  onChange,
}: {
  title: string;
  items: string[];
  placeholder: string;
  addLabel: string;
  emptyLabel: string;
  removeAriaPrefix: string;
  validate?: (v: string) => boolean;
  invalidHint?: string;
  onChange: (next: string[]) => void;
}) {
  const [draft, setDraft] = useState("");
  const [error, setError] = useState<string | null>(null);
  const add = () => {
    const clean = draft.trim();
    if (!clean) return;
    if (validate && !validate(clean)) {
      setError(invalidHint ?? "");
      return;
    }
    setError(null);
    if (!items.includes(clean)) onChange([...items, clean]);
    setDraft("");
  };
  return (
    <div className="flex flex-col gap-2">
      <span className="text-[0.75rem] font-medium text-ink-2">{title}</span>
      <div className="flex gap-2">
        <input
          value={draft}
          onChange={(e) => {
            setDraft(e.target.value);
            if (error) setError(null);
          }}
          onKeyDown={(e) => e.key === "Enter" && (e.preventDefault(), add())}
          placeholder={placeholder}
          aria-label={title}
          aria-invalid={Boolean(error)}
          className={`content-input h-10 flex-1 px-3 font-mono text-[0.75rem] placeholder:text-ink-3 ${
            error ? "!border-[var(--sem-red-fg)]" : ""
          }`}
        />
        <button
          type="button"
          onClick={add}
          className="btn-secondary h-10 shrink-0 rounded-full px-4 text-[0.6875rem] font-medium"
        >
          {addLabel}
        </button>
      </div>
      {error && <span className="text-[0.6875rem] text-[var(--sem-red-fg)]">{error}</span>}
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
                aria-label={`${removeAriaPrefix} ${item}`}
                title={`${removeAriaPrefix} ${item}`}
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

function InboundCard({
  title,
  enabledToggle,
  port,
  reservedPorts,
  authMode,
  username,
  password,
  onPortCommit,
  onAuthModeChange,
  onUsernameCommit,
  onPasswordCommit,
  onCopy,
  onRegenerate,
}: {
  title: string;
  enabledToggle?: { checked: boolean; onToggle: () => void; onLabel: string; offLabel: string };
  port: number;
  reservedPorts: number[];
  authMode: InboundAuthMode;
  username: string;
  password: string;
  onPortCommit: (port: number) => void;
  onAuthModeChange: (mode: InboundAuthMode) => void;
  onUsernameCommit: (val: string) => void;
  onPasswordCommit: (val: string) => void;
  onCopy: (val: string, label: string) => void;
  onRegenerate: () => void;
}) {
  const { t } = useI18n();
  const [showPass, setShowPass] = useState(false);
  const authId = useId();
  const portId = useId();
  const [portDraft, setPortDraft] = useState(String(port));
  const [userDraft, setUserDraft] = useState(username);
  const [passDraft, setPassDraft] = useState(password);

  useEffect(() => {
    setPortDraft(String(port));
  }, [port]);

  useEffect(() => {
    setUserDraft(username);
  }, [username]);

  useEffect(() => {
    setPassDraft(password);
  }, [password]);

  const parsedPort = Number(portDraft.trim());
  const portInRange =
    portDraft.trim() !== "" &&
    Number.isInteger(parsedPort) &&
    parsedPort >= 1024 &&
    parsedPort <= 65535;
  const portConflict = portInRange && parsedPort !== port && reservedPorts.includes(parsedPort);
  const portValid = portInRange && !portConflict;

  const commitPort = (raw: string) => {
    const n = Number(raw.trim());
    if (raw.trim() === "" || !Number.isInteger(n)) {
      setPortDraft(String(port));
      return;
    }
    const clamped = Math.min(65535, Math.max(1024, n));
    if (clamped !== port && reservedPorts.includes(clamped)) {
      setPortDraft(String(port));
      return;
    }
    setPortDraft(String(clamped));
    if (clamped !== port) onPortCommit(clamped);
  };

  const commitUsername = () => {
    if (authMode === "auto") return;
    if (userDraft !== username) onUsernameCommit(userDraft);
  };

  const commitPassword = () => {
    if (authMode === "auto") return;
    if (passDraft !== password) onPasswordCommit(passDraft);
  };

  return (
    <div className="content-pane flex flex-col gap-2.5 p-3.5">
      <div className="flex items-center justify-between gap-2">
        <span className="text-[0.8125rem] font-semibold text-ink">{title}</span>
        {enabledToggle && (
          <PrismSwitch
            checked={enabledToggle.checked}
            onChange={enabledToggle.onToggle}
            ariaLabel={`${title}: ${enabledToggle.checked ? enabledToggle.onLabel : enabledToggle.offLabel}`}
          />
        )}
      </div>

      <div className="grid grid-cols-2 gap-2">
        <div className="flex flex-col gap-1">
          <label htmlFor={portId} className="text-[0.6875rem] text-ink-2">
            {t.settings.tunnel.port}
          </label>
          <input
            id={portId}
            type="number"
            min={1024}
            max={65535}
            value={portDraft}
            onChange={(e) => setPortDraft(e.target.value)}
            onBlur={(e) => commitPort(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter") {
                e.preventDefault();
                commitPort(e.currentTarget.value);
                e.currentTarget.blur();
              } else if (e.key === "Escape") {
                setPortDraft(String(port));
                e.currentTarget.blur();
              }
            }}
            className={`content-input h-9 px-2.5 font-mono text-[0.75rem] tabular-nums ${
              !portValid && portDraft.trim() !== "" ? "!border-[var(--sem-red-fg)]" : ""
            }`}
          />
        </div>

        <div className="flex flex-col gap-1">
          <label htmlFor={authId} className="text-[0.6875rem] text-ink-2">
            {t.settings.tunnel.authMode}
          </label>
          <PrismSelect<InboundAuthMode>
            id={authId}
            compact
            value={authMode}
            onChange={onAuthModeChange}
            ariaLabel={t.settings.tunnel.authMode}
            options={[
              { value: "none", label: t.settings.tunnel.authNone },
              { value: "auto", label: t.settings.tunnel.authAuto },
              { value: "custom", label: t.settings.tunnel.authCustom },
            ]}
          />
        </div>
      </div>

      {!portValid && portDraft.trim() !== "" && (
        <span className="text-[0.6875rem] text-[var(--sem-red-fg)]">
          {portConflict ? t.settings.tunnel.portConflict : t.settings.tunnel.invalidPort}
        </span>
      )}

      {authMode !== "none" && (
        <div className="flex flex-col gap-2">
          <div className="flex gap-1.5">
            <input
              value={authMode === "auto" ? username : userDraft}
              readOnly={authMode === "auto"}
              onChange={(e) => setUserDraft(e.target.value)}
              onBlur={commitUsername}
              onKeyDown={(e) => {
                if (e.key === "Enter") {
                  e.preventDefault();
                  commitUsername();
                  e.currentTarget.blur();
                } else if (e.key === "Escape") {
                  setUserDraft(username);
                  e.currentTarget.blur();
                }
              }}
              placeholder={t.settings.tunnel.username}
              aria-label={t.settings.tunnel.username}
              className="content-input h-9 min-w-0 flex-1 px-2.5 font-mono text-[0.6875rem]"
            />
            <button
              type="button"
              onClick={() => onCopy(username, t.settings.tunnel.username)}
              title={t.settings.tunnel.copyUsername}
              aria-label={t.settings.tunnel.copyUsername}
              className="btn-secondary flex h-9 w-9 shrink-0 items-center justify-center rounded-field text-ink-2 hover:text-ink"
            >
              <Copy className="h-3.5 w-3.5" />
            </button>
          </div>
          <div className="flex gap-1.5">
            <input
              type={showPass ? "text" : "password"}
              value={authMode === "auto" ? password : passDraft}
              readOnly={authMode === "auto"}
              onChange={(e) => setPassDraft(e.target.value)}
              onBlur={commitPassword}
              onKeyDown={(e) => {
                if (e.key === "Enter") {
                  e.preventDefault();
                  commitPassword();
                  e.currentTarget.blur();
                } else if (e.key === "Escape") {
                  setPassDraft(password);
                  e.currentTarget.blur();
                }
              }}
              placeholder={t.settings.tunnel.password}
              aria-label={t.settings.tunnel.password}
              className="content-input h-9 min-w-0 flex-1 px-2.5 font-mono text-[0.6875rem]"
            />
            <button
              type="button"
              onClick={() => setShowPass((v) => !v)}
              title={showPass ? t.common.hidePassword : t.common.showPassword}
              aria-label={showPass ? t.common.hidePassword : t.common.showPassword}
              className="btn-secondary flex h-9 w-9 shrink-0 items-center justify-center rounded-field text-ink-2 hover:text-ink"
            >
              {showPass ? <EyeOff className="h-3.5 w-3.5" /> : <Eye className="h-3.5 w-3.5" />}
            </button>
            <button
              type="button"
              onClick={() => onCopy(password, t.settings.tunnel.password)}
              title={t.settings.tunnel.copyPassword}
              aria-label={t.settings.tunnel.copyPassword}
              className="btn-secondary flex h-9 w-9 shrink-0 items-center justify-center rounded-field text-ink-2 hover:text-ink"
            >
              <Copy className="h-3.5 w-3.5" />
            </button>
            {authMode === "auto" && (
              <button
                type="button"
                onClick={onRegenerate}
                title={t.settings.tunnel.regenerateCreds}
                aria-label={t.settings.tunnel.regenerateCreds}
                className="btn-secondary flex h-9 w-9 shrink-0 items-center justify-center rounded-field text-ink-2 hover:text-ink"
              >
                <RefreshCw className="h-3.5 w-3.5" />
              </button>
            )}
          </div>
        </div>
      )}
    </div>
  );
}

// ───────────────────────────── subsections ─────────────────────────────

function ModePolarityToggle({
  isDark,
  darkLabel,
  lightLabel,
  layoutId,
  onChange,
}: {
  isDark: boolean;
  darkLabel: string;
  lightLabel: string;
  layoutId: string;
  onChange: (mode: "dark" | "light") => void;
}) {
  const tokens = useMotionTokens();
  return (
    <div className="m3-connected-group shrink-0" role="radiogroup">
      <button
        type="button"
        role="radio"
        aria-checked={isDark}
        onClick={() => onChange("dark")}
        className={`m3-connected-btn m3-connected-btn-pill inline-flex h-10 items-center gap-1.5 px-3.5 text-[0.8125rem] font-medium ${
          isDark ? "m3-connected-btn-pill-active" : ""
        }`}
      >
        {isDark && (
          <motion.span
            layoutId={layoutId}
            transition={tokens.spatialFast}
            className="m3-connected-btn-thumb"
          />
        )}
        <Moon className="relative z-10 h-3.5 w-3.5" />
        <span className="relative z-10">{darkLabel}</span>
      </button>
      <button
        type="button"
        role="radio"
        aria-checked={!isDark}
        onClick={() => onChange("light")}
        className={`m3-connected-btn m3-connected-btn-pill inline-flex h-10 items-center gap-1.5 px-3.5 text-[0.8125rem] font-medium ${
          !isDark ? "m3-connected-btn-pill-active" : ""
        }`}
      >
        {!isDark && (
          <motion.span
            layoutId={layoutId}
            transition={tokens.spatialFast}
            className="m3-connected-btn-thumb"
          />
        )}
        <Sun className="relative z-10 h-3.5 w-3.5" />
        <span className="relative z-10">{lightLabel}</span>
      </button>
    </div>
  );
}

/** Miniature Prism UI mockup inside the Appearance theme picker cards. */
function ThemeMiniPreview({
  kind,
  accent,
  isDark,
  solidFallback = false,
}: {
  kind: "material3" | "liquid-fluid";
  accent: string;
  isDark: boolean;
  solidFallback?: boolean;
}) {
  if (kind === "material3") {
    const tones = getM3SwatchTones(accent, isDark);
    return (
      <div
        aria-hidden="true"
        className="flex h-[6.5rem] w-full overflow-hidden rounded-2xl p-1.5"
        style={{ backgroundColor: tones.chrome }}
      >
        {/* Mini ChromeOS/M3 Sidebar */}
        <div className="flex w-9 shrink-0 flex-col items-center gap-1.5 py-1 pr-1.5">
          <span
            className="h-4 w-5 rounded-[5px]"
            style={{ backgroundColor: tones.container }}
          />
          <span
            className="h-2.5 w-5 rounded-full"
            style={{ backgroundColor: tones.primary, opacity: 0.32 }}
          />
          <span
            className="h-1.5 w-4 rounded-full"
            style={{ backgroundColor: tones.ink, opacity: 0.22 }}
          />
          <span
            className="h-1.5 w-4 rounded-full"
            style={{ backgroundColor: tones.ink, opacity: 0.16 }}
          />
        </div>

        {/* Mini Main Sheet */}
        <div
          className="grid min-w-0 flex-1 grid-cols-[1.15fr_0.85fr] gap-1.5 rounded-xl p-1.5"
          style={{ backgroundColor: tones.surface }}
        >
          {/* Mini Server List Card */}
          <div
            className="flex flex-col gap-1 rounded-lg p-1.5"
            style={{ backgroundColor: tones.card }}
          >
            <div
              className="flex items-center gap-1 rounded-md px-1.5 py-1"
              style={{ backgroundColor: tones.row }}
            >
              <span
                className="h-2 w-2 shrink-0 rounded-full"
                style={{ backgroundColor: tones.primary }}
              />
              <span
                className="h-1.5 w-9 rounded-full"
                style={{ backgroundColor: tones.ink, opacity: 0.55 }}
              />
            </div>
            <div
              className="flex items-center gap-1 rounded-md px-1.5 py-1"
              style={{ backgroundColor: tones.row }}
            >
              <span
                className="h-2 w-2 shrink-0 rounded-full"
                style={{ backgroundColor: tones.tertiary }}
              />
              <span
                className="h-1.5 w-7 rounded-full"
                style={{ backgroundColor: tones.ink, opacity: 0.35 }}
              />
            </div>
            <div
              className="mt-auto h-1.5 w-10 rounded-full"
              style={{ backgroundColor: tones.container }}
            />
          </div>

          {/* Mini Connect Hero Panel */}
          <div
            className="flex flex-col items-center justify-center gap-1.5 rounded-lg p-1.5"
            style={{ backgroundColor: tones.card }}
          >
            <ExpressiveShape
              shape="cookie9"
              fill={tones.primary}
              className="h-10 w-10"
            />
            <span
              className="h-1.5 w-8 rounded-full"
              style={{ backgroundColor: tones.ink, opacity: 0.38 }}
            />
          </div>
        </div>
      </div>
    );
  }

  // Liquid Fluid ambient glass mockup (OKLCH-calibrated with aurora silk ribbon, floating sidebar & 3D glass lens)
  const bg = getFluidPreviewGradient(accent, isDark);
  const f = getFluidSwatchTokens(accent, isDark);
  return (
    <div
      aria-hidden="true"
      className="relative flex h-[6.5rem] w-full overflow-hidden rounded-2xl p-2"
      style={{ background: bg }}
    >
      {/* Soft blurred ambient mesh aurora clouds (zero sharp SVG lines; hidden in Solid Fallback) */}
      {!solidFallback && (
        <>
          <span
            className="pointer-events-none absolute -left-5 top-2 h-20 w-24 rounded-full opacity-55 blur-2xl"
            style={{ backgroundColor: f.vivid }}
          />
          <span
            className="pointer-events-none absolute -right-4 bottom-0 h-20 w-24 rounded-full opacity-50 blur-2xl"
            style={{ backgroundColor: f.accent2 }}
          />
        </>
      )}
      {/* Mini Floating Frosted Sidebar */}
      <div
        className="relative z-10 mr-1.5 flex w-8 shrink-0 flex-col items-center gap-1.5 rounded-xl p-1.5"
        style={{
          backgroundColor: f.glassCard,
          border: `1px solid ${f.glassBorder}`,
          boxShadow: "inset 1px 1px 0 rgba(255,255,255,0.28)",
        }}
      >
        <span
          className="h-2.5 w-4 rounded-full"
          style={{
            background: `linear-gradient(135deg, ${f.vivid}55, ${f.glassRow})`,
            border: `1px solid ${f.glassBorder}`,
          }}
        />
        <span className="h-2 w-4 rounded-full" style={{ backgroundColor: f.glassRow }} />
        <span className="h-1.5 w-3 rounded-full" style={{ backgroundColor: f.ink, opacity: 0.24 }} />
      </div>

      {/* Mini Frosted Main Area */}
      <div className="relative z-10 grid min-w-0 flex-1 grid-cols-[1.15fr_0.85fr] gap-1.5">
        <div
          className="flex flex-col gap-1.5 rounded-xl p-1.5"
          style={{
            backgroundColor: f.glassCard,
            border: `1px solid ${f.glassBorder}`,
            boxShadow: "inset 1px 1px 0 rgba(255,255,255,0.26)",
          }}
        >
          <div
            className="flex items-center gap-1 rounded-full px-1.5 py-1"
            style={{
              background: `linear-gradient(110deg, ${f.vivid}40, ${f.glassRow})`,
              border: `1px solid ${f.glassBorder}`,
            }}
          >
            <span className="h-2 w-2 rounded-full" style={{ backgroundColor: f.vivid }} />
            <span className="h-1.5 w-8 rounded-full" style={{ backgroundColor: f.ink, opacity: 0.56 }} />
          </div>
          <div
            className="flex items-center gap-1 rounded-full px-1.5 py-1"
            style={{
              backgroundColor: f.glassRow,
              border: `1px solid ${f.glassBorder}`,
            }}
          >
            <span className="h-2 w-2 rounded-full" style={{ backgroundColor: f.accent2, opacity: 0.7 }} />
            <span className="h-1.5 w-6 rounded-full" style={{ backgroundColor: f.ink, opacity: 0.36 }} />
          </div>
        </div>
        <div
          className="flex flex-col items-center justify-center gap-1.5 rounded-xl p-1.5"
          style={{
            backgroundColor: f.glassCard,
            border: `1px solid ${f.glassBorder}`,
            boxShadow: "inset 1px 1px 0 rgba(255,255,255,0.26)",
          }}
        >
          <span
            className="relative flex h-9 w-9 items-center justify-center rounded-full"
            style={{
              background: `radial-gradient(circle closest-side, transparent 72%, ${f.glassRow} 76%, rgba(255,255,255,${isDark ? 0.24 : 0.65}) 100%)`,
              border: `1px solid rgba(255,255,255,${isDark ? 0.36 : 0.86})`,
              boxShadow: solidFallback
                ? undefined
                : `0 0 12px color-mix(in srgb, ${f.vivid} 46%, transparent)`,
            }}
          >
            <span
              className="h-[1.625rem] w-[1.625rem] rounded-full"
              style={{
                background: `radial-gradient(circle closest-side at 54% 54%, ${f.vivid}66, ${f.orbFill})`,
                border: `1.5px solid rgba(255,255,255,${isDark ? 0.62 : 0.94})`,
                boxShadow: "inset 0 2px 4px rgba(255,255,255,0.58)",
              }}
            />
          </span>
          <span className="h-1.5 w-7 rounded-full" style={{ backgroundColor: f.ink, opacity: 0.42 }} />
        </div>
      </div>
    </div>
  );
}

/** Material 3 3-tone split color swatch (Primary top, Container bottom-left, Tertiary bottom-right). */
function M3ThreeToneSwatch({
  hex,
  name,
  isDark,
  active,
  onClick,
}: {
  hex: string;
  name: string;
  isDark: boolean;
  active: boolean;
  onClick: () => void;
}) {
  const tones = getM3SwatchTones(hex, isDark);
  const clipId = useId();
  return (
    <motion.button
      type="button"
      whileTap={{ scale: 0.92 }}
      title={name}
      aria-label={name}
      aria-pressed={active}
      onClick={onClick}
      className={`relative flex h-11 w-11 shrink-0 items-center justify-center rounded-full transition-transform hover:scale-105 ${
        active
          ? "ring-2 ring-[var(--primary)] ring-offset-2 ring-offset-[var(--surface-card)]"
          : ""
      }`}
    >
      <svg viewBox="0 0 40 40" className="h-10 w-10" aria-hidden="true">
        <defs>
          <clipPath id={clipId}>
            <circle cx="20" cy="20" r="19" />
          </clipPath>
        </defs>
        <g clipPath={`url(#${clipId})`}>
          {/* Top semicircle: Primary */}
          <rect x="0" y="0" width="40" height="20" fill={tones.primary} />
          {/* Bottom-left quadrant: Primary Container */}
          <rect x="0" y="20" width="20" height="20" fill={tones.container} />
          {/* Bottom-right quadrant: Tertiary */}
          <rect x="20" y="20" width="20" height="20" fill={tones.tertiary} />
        </g>
        <circle
          cx="20"
          cy="20"
          r="18.75"
          fill="none"
          stroke="currentColor"
          strokeOpacity="0.12"
          strokeWidth="0.75"
        />
      </svg>
      {active && (
        <span
          aria-hidden="true"
          className="absolute flex h-5 w-5 items-center justify-center rounded-full shadow-sm"
          style={{ backgroundColor: tones.primary, color: tones.onPrimary }}
        >
          <Check className="h-3 w-3" strokeWidth={3} />
        </span>
      )}
    </motion.button>
  );
}

function InterfaceSection() {
  const snapshot = usePrismStore((s) => s.snapshot);
  const updateSettings = usePrismStore((s) => s.updateSettings);
  const { t } = useI18n();
  const tokens = useMotionTokens();
  const langId = useId();
  const [hexDraft, setHexDraft] = useState("");
  const [scaleDraft, setScaleDraft] = useState<number | null>(null);

  const iface = snapshot?.settings.interface;
  const isFluid = iface?.theme === "liquid-fluid";
  const m3Accent = iface?.accent_color || DEFAULT_M3_ACCENT;
  const fluidAccent = iface?.fluid_accent_color || DEFAULT_FLUID_ACCENT;
  const activeAccent = isFluid ? fluidAccent : m3Accent;
  const committedScale = iface?.ui_scale ?? 100;
  const displayedScale = scaleDraft ?? committedScale;

  useEffect(() => {
    setHexDraft(activeAccent);
  }, [activeAccent, isFluid]);

  useEffect(() => {
    setScaleDraft(null);
  }, [committedScale]);

  if (!snapshot || !iface) return null;
  const { settings } = snapshot;
  const isDark = iface.theme_mode !== "light";

  const themes = [
    {
      id: "material3" as const,
      title: t.settings.iface.themeMaterial3,
      desc: t.settings.iface.themeMaterial3Desc,
      accent: m3Accent,
    },
    {
      id: "liquid-fluid" as const,
      title: t.settings.iface.themeLiquidFluid,
      desc: t.settings.iface.themeLiquidFluidDesc,
      accent: fluidAccent,
    },
  ];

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
      void updateSettings({ interface: { fluid_accent_color: hex } }, immediate);
    } else {
      try {
        localStorage.setItem("prism.theme.m3Accent", hex);
      } catch {
        // ignore storage errors
      }
      void updateSettings({ interface: { accent_color: hex } }, immediate);
    }
  };

  const validSwatchHex = isValidHex(hexDraft) ? hexDraft : activeAccent;

  return (
    <div className="flex shrink-0 flex-col gap-5">
      {/* 1. Appearance: Theme Mockup Cards + Mobile Polarity Toggle */}
      <section className="flex shrink-0 flex-col gap-2.5">
        <div className="flex items-center justify-between gap-2 px-1">
          <h2 className="m3-label-large text-ink-2">{t.settings.iface.appearanceSection}</h2>
          <div className="md:hidden">
            <ModePolarityToggle
              isDark={isDark}
              darkLabel={t.settings.iface.dark}
              lightLabel={t.settings.iface.light}
              layoutId="mode-polarity-mobile"
              onChange={(mode) => updateSettings({ interface: { theme_mode: mode } }, true)}
            />
          </div>
        </div>

        <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
          {themes.map((th) => {
            const active = iface.theme === th.id;
            return (
              <motion.button
                type="button"
                key={th.id}
                whileTap={{ scale: 0.98, transition: tokens.spatialFast }}
                aria-pressed={active}
                onClick={() => updateSettings({ interface: { theme: th.id } }, true)}
                className={`content-card flex flex-col gap-3 p-3 text-left transition-all ${
                  active
                    ? "ring-2 ring-[var(--primary)]"
                    : "hover:bg-surface-row-hover"
                }`}
              >
                <ThemeMiniPreview
                  kind={th.id}
                  accent={th.accent}
                  isDark={isDark}
                  solidFallback={settings.solid_glass_fallback}
                />
                <div className="flex items-start justify-between gap-2 px-1 pb-0.5">
                  <div className="min-w-0 flex-1">
                    <p className="text-[0.875rem] font-semibold text-ink">{th.title}</p>
                    <p className="mt-0.5 text-[0.75rem] leading-snug text-ink-2">{th.desc}</p>
                  </div>
                  <span
                    aria-hidden="true"
                    className={`mt-0.5 flex h-6 w-6 shrink-0 items-center justify-center rounded-full transition-colors ${
                      active
                        ? "bg-[var(--primary)] text-[var(--on-primary)]"
                        : "border border-[var(--outline)] bg-transparent text-transparent"
                    }`}
                  >
                    <Check className="h-3.5 w-3.5" strokeWidth={2.75} />
                  </span>
                </div>
              </motion.button>
            );
          })}
        </div>
      </section>

      {/* 2. Dynamic Color Palette (3-Tone M3 Swatches + adjacent Circular Custom Color Picker) */}
      <section className="content-card overflow-hidden p-4">
        <motion.div
          key={isFluid ? "liquid-fluid" : "material3"}
          initial={{ opacity: 0, x: 20 * slideDir }}
          animate={{ opacity: 1, x: 0 }}
          transition={tokens.spatialDefault}
          className="flex flex-col gap-3"
        >
          <div>
            <h2 className="text-[0.875rem] font-semibold text-ink">
              {isFluid ? t.settings.iface.fluidAccentTitle : t.settings.iface.accentTitle}
            </h2>
            <p className="mt-0.5 text-[0.75rem] text-ink-2">
              {isFluid ? t.settings.iface.fluidAccentHint : t.settings.iface.accentHint}
            </p>
          </div>

          <div className="flex flex-wrap items-center gap-2">
            {isFluid
              ? FLUID_PRESETS.map((p) => {
                  const active = activeAccent.toLowerCase() === p.hex.toLowerCase();
                  const sw = getFluidSwatchTokens(p.hex, isDark);
                  return (
                    <motion.button
                      key={p.hex}
                      type="button"
                      whileTap={{ scale: 0.92 }}
                      title={p.name}
                      aria-label={p.name}
                      aria-pressed={active}
                      onClick={() => setAccent(p.hex, true)}
                      className="relative flex h-10 w-10 items-center justify-center rounded-full transition-transform hover:scale-105"
                      style={{
                        background: sw.orbGradient,
                        border: active
                          ? `2px solid ${sw.vivid}`
                          : "1px solid rgba(255, 255, 255, 0.28)",
                        boxShadow: active
                          ? `0 0 0 3px color-mix(in srgb, ${sw.vivid} 28%, transparent), 0 4px 12px -2px color-mix(in srgb, ${sw.vivid} 45%, transparent)`
                          : "inset 0 1px 0 rgba(255, 255, 255, 0.35), 0 2px 6px rgba(0, 0, 0, 0.16)",
                      }}
                    >
                      {active && (
                        <span
                          aria-hidden="true"
                          className="flex h-5 w-5 items-center justify-center rounded-full shadow-sm"
                          style={{ backgroundColor: sw.vivid, color: sw.onVivid }}
                        >
                          <Check className="h-3 w-3" strokeWidth={3} />
                        </span>
                      )}
                    </motion.button>
                  );
                })
              : M3_PRESETS.map((p) => (
                  <M3ThreeToneSwatch
                    key={p.hex}
                    hex={p.hex}
                    name={p.name}
                    isDark={isDark}
                    active={activeAccent.toLowerCase() === p.hex.toLowerCase()}
                    onClick={() => setAccent(p.hex, true)}
                  />
                ))}

            <span className="mx-1 hidden h-7 w-px bg-line-subtle sm:inline-block" aria-hidden="true" />

            <div className="content-input inline-flex h-10 items-center gap-2 rounded-full pl-1.5 pr-3">
              <label
                className={`relative flex h-7 w-7 shrink-0 cursor-pointer items-center justify-center overflow-hidden rounded-full ring-1 transition-transform hover:scale-105 ${
                  isFluid ? "ring-[var(--border-strong)]" : "ring-black/15"
                }`}
                style={{ backgroundColor: validSwatchHex }}
                title={t.settings.iface.customColor}
              >
                <input
                  type="color"
                  aria-label={t.settings.iface.customColor}
                  value={validSwatchHex}
                  onChange={(e) => setAccent(e.target.value, false)}
                  className="absolute inset-0 h-full w-full cursor-pointer opacity-0"
                />
              </label>
              <input
                value={hexDraft}
                onChange={(e) => setAccent(e.target.value, false)}
                aria-label="HEX"
                className="w-[4.75rem] bg-transparent font-mono text-[0.8125rem] text-ink outline-none"
                placeholder={isFluid ? DEFAULT_FLUID_ACCENT : DEFAULT_M3_ACCENT}
              />
            </div>
          </div>
        </motion.div>
      </section>

      {/* 3. Display & Language — M3 Expressive Segmented List */}
      <section className="flex shrink-0 flex-col gap-2">
        <h2 className="m3-label-large px-1 text-ink-2">{t.settings.iface.displaySection}</h2>
        <div className="m3-group-list">
          {/* Row 1: Language */}
          <div className="m3-group-item flex flex-wrap items-center justify-between gap-3 px-4 py-3">
            <div className="flex min-w-0 flex-1 flex-col">
              <label htmlFor={langId} className="text-[0.875rem] font-medium text-ink">
                {t.settings.iface.language}
              </label>
              <span className="text-[0.75rem] text-ink-3">{t.settings.iface.languageHint}</span>
            </div>
            <PrismSelect
              id={langId}
              compact
              value={iface.language}
              onChange={(language) => updateSettings({ interface: { language } }, true)}
              ariaLabel={t.settings.iface.language}
              className="w-44 shrink-0"
              options={[
                { value: "en", label: "English" },
                { value: "ru", label: "Русский" },
              ]}
            />
          </div>

          {/* Row 2: UI Scale (Custom M3 Expressive Slider) */}
          <div className="m3-group-item flex flex-col gap-2.5 px-4 py-3.5">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div className="flex min-w-0 flex-1 flex-col">
                <div className="flex items-center gap-2">
                  <span className="text-[0.875rem] font-medium text-ink">
                    {t.settings.iface.uiScale}
                  </span>
                  <span className="badge-info rounded-full px-2.5 py-0.5 font-mono text-[0.75rem] font-semibold tabular-nums">
                    {displayedScale}%
                  </span>
                </div>
                <span className="mt-0.5 text-[0.75rem] text-ink-3">
                  {t.settings.iface.uiScaleHint}
                </span>
              </div>
              <button
                type="button"
                disabled={displayedScale === 100}
                onClick={() => {
                  setScaleDraft(null);
                  void updateSettings({ interface: { ui_scale: 100 } }, true);
                }}
                className="btn-text h-9 shrink-0 rounded-full px-3 text-[0.75rem] font-semibold"
              >
                {t.settings.iface.resetScale}
              </button>
            </div>

            <M3Slider
              min={85}
              max={150}
              step={5}
              value={displayedScale}
              ariaLabel={t.settings.iface.uiScale}
              formatValue={(v) => `${v}%`}
              marks={[85, 100, 115, 130, 150]}
              onChange={(v) => setScaleDraft(v)}
              onCommit={(ui_scale) => {
                setScaleDraft(null);
                void updateSettings({ interface: { ui_scale } }, true);
              }}
            />
          </div>

          {/* Row 3: Solid Fallback — only shown for Liquid Fluid where blur/aurora exists */}
          {isFluid && (
            <button
              type="button"
              role="switch"
              aria-checked={settings.solid_glass_fallback}
              onClick={() =>
                updateSettings({ solid_glass_fallback: !settings.solid_glass_fallback }, true)
              }
              className="m3-group-item flex w-full items-center justify-between gap-4 px-4 py-3 text-left"
            >
              <div className="flex min-w-0 flex-1 flex-col">
                <span className="text-[0.875rem] font-medium text-ink">
                  {t.settings.iface.solidFallback}
                </span>
                <span className="text-[0.75rem] text-ink-3">
                  {t.settings.iface.solidFallbackHint}
                </span>
              </div>
              <PrismSwitchThumb checked={settings.solid_glass_fallback} />
            </button>
          )}
        </div>
      </section>

      {/* 4. Privacy — dedicated M3 Expressive Segmented Group */}
      <section className="flex shrink-0 flex-col gap-2">
        <h2 className="m3-label-large px-1 text-ink-2">{t.settings.iface.privacySection}</h2>
        <div className="m3-group-list">
          <button
            type="button"
            role="switch"
            aria-checked={settings.privacy_mode}
            onClick={() => updateSettings({ privacy_mode: !settings.privacy_mode }, true)}
            className="m3-group-item flex w-full items-center justify-between gap-4 px-4 py-3.5 text-left"
          >
            <div className="flex min-w-0 flex-1 flex-col">
              <span className="text-[0.875rem] font-medium text-ink">
                {t.settings.iface.privacyMode}
              </span>
              <span className="text-[0.75rem] text-ink-3">
                {t.settings.iface.privacyModeHint}
              </span>
            </div>
            <PrismSwitchThumb checked={settings.privacy_mode} />
          </button>
        </div>
      </section>
    </div>
  );
}

function TunnelSection() {
  const snapshot = usePrismStore((s) => s.snapshot);
  const updateSettings = usePrismStore((s) => s.updateSettings);
  const setKillSwitchSettings = usePrismStore((s) => s.setKillSwitchSettings);
  const regenerateInboundCredentials = usePrismStore((s) => s.regenerateInboundCredentials);
  const setupLinuxPrivileges = usePrismStore((s) => s.setupLinuxPrivileges);
  const relaunchAsAdmin = usePrismStore((s) => s.relaunchAsAdmin);
  const isSettingUpPrivileges = usePrismStore((s) => s.isSettingUpPrivileges);
  const isUpdatingKillSwitch = usePrismStore((s) => s.isUpdatingKillSwitch);
  const setActiveTab = usePrismStore((s) => s.setActiveTab);
  const pushToast = usePrismStore((s) => s.pushToast);
  const { t } = useI18n();
  const tokens = useMotionTokens();
  const uaId = useId();
  const ipId = useId();
  const [confirmAlwaysOnOpen, setConfirmAlwaysOnOpen] = useState(false);
  const [uaDraft, setUaDraft] = useState("");

  const currentCustomUa = snapshot?.settings.tunnel.custom_user_agent ?? "";
  useEffect(() => {
    setUaDraft(currentCustomUa);
  }, [currentCustomUa]);

  if (!snapshot) return null;
  const { settings, kill_switch: ksStatus, connection, platform, linux_privileges } = snapshot;
  const tun = settings.tunnel;
  const ks: KillSwitchSettings = tun.kill_switch ?? {
    mode: "off",
    allow_lan: true,
    allow_ipv6_link_local: true,
    persist_on_reboot: true,
  };
  const uaPreset = normalizeUserAgentPreset(tun.user_agent_preset);
  const frag = tun.fragmentation ?? DEFAULT_FRAG;
  const noises = tun.noises ?? DEFAULT_NOISES;
  const mux = tun.mux ?? DEFAULT_MUX;

  const isConnected = connection.status === "connected";
  const ksModes: { id: KillSwitchMode; label: string }[] = [
    { id: "off", label: t.killSwitch.modeOff },
    { id: "session", label: t.killSwitch.modeSession },
    { id: "always_on", label: t.killSwitch.modeAlwaysOn },
  ];
  const ksBadge = ksStatus.blocking_traffic
    ? { cls: "badge-error", label: t.killSwitch.badgeBlocking, icon: ShieldAlert }
    : ksStatus.armed
      ? { cls: "badge-ok", label: t.killSwitch.badgeProtected, icon: ShieldCheck }
      : ks.mode === "session"
        ? { cls: "badge-info", label: t.killSwitch.badgeStandby, icon: Shield }
        : { cls: "bg-surface-subtle text-ink-3", label: t.killSwitch.badgeOff, icon: Shield };
  const KsBadgeIcon = ksBadge.icon;

  const commitKs = (next: KillSwitchSettings) => {
    void setKillSwitchSettings(next);
  };
  const handleKsModeClick = (nextMode: KillSwitchMode) => {
    if (nextMode === ks.mode) return;
    if (nextMode === "always_on" && !isConnected) {
      setConfirmAlwaysOnOpen(true);
      return;
    }
    commitKs({ ...ks, mode: nextMode });
  };

  const copyText = async (txt: string, label: string) => {
    const res = await copyTextSafe(txt);
    if (res.ok) pushToast("success", `${label} ${t.common.copied}`);
    else pushToast("error", t.errors.clipboardWriteFailed);
  };

  const commitCustomUa = () => {
    const clean = sanitizeSingleLineHeader(uaDraft);
    setUaDraft(clean);
    if (clean !== tun.custom_user_agent) {
      void updateSettings({ tunnel: { custom_user_agent: clean } }, true);
    }
  };

  return (
    <div className="flex shrink-0 flex-col gap-4">
      <section className="content-card flex shrink-0 flex-col gap-3.5 p-5">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="min-w-0 flex-1">
            <h3 className="flex items-center gap-2 text-[0.875rem] font-semibold text-ink">
              <Shield className="h-4 w-4 text-accent" />
              {t.killSwitch.title}
            </h3>
            <p className="mt-0.5 text-[0.6875rem] text-ink-2">{t.killSwitch.subtitle}</p>
          </div>
          <span
            className={`inline-flex shrink-0 items-center gap-1.5 rounded-full px-2.5 py-1 text-[0.6875rem] font-semibold ${ksBadge.cls}`}
          >
            {isUpdatingKillSwitch ? (
              <ExpressiveLoader size={12} />
            ) : (
              <KsBadgeIcon className="h-3.5 w-3.5" />
            )}
            {ksBadge.label}
          </span>
        </div>

        <div className="m3-connected-group">
          {ksModes.map((m) => {
            const active = ks.mode === m.id;
            return (
              <button
                key={m.id}
                type="button"
                disabled={isUpdatingKillSwitch}
                onClick={() => handleKsModeClick(m.id)}
                className={`m3-connected-btn m3-connected-btn-pill h-10 flex-1 px-3 text-[0.75rem] font-medium ${
                  active ? "m3-connected-btn-pill-active" : ""
                }`}
              >
                {active && (
                  <motion.span
                    layoutId="killswitch-mode-pill"
                    transition={tokens.spatialFast}
                    className="m3-connected-btn-thumb"
                  />
                )}
                <span className="relative z-10">{m.label}</span>
              </button>
            );
          })}
        </div>

        <p className="text-[0.6875rem] leading-relaxed text-ink-2">
          {ks.mode === "off"
            ? t.killSwitch.descOff
            : ks.mode === "session"
              ? t.killSwitch.descSession
              : t.killSwitch.descAlwaysOn}
        </p>

        <AnimatePresence initial={false}>
          {ks.mode !== "off" && (
            <motion.div
              key="ks-options"
              initial={{ opacity: 0, height: 0 }}
              animate={{ opacity: 1, height: "auto" }}
              exit={{ opacity: 0, height: 0 }}
              transition={tokens.effectsFast}
              className="overflow-hidden"
            >
              <div className="content-pane flex flex-col divide-y divide-line-subtle p-1.5">
                <PrismSwitchRow
                  label={t.killSwitch.allowLan}
                  hint={t.killSwitch.allowLanHint}
                  checked={ks.allow_lan}
                  onChange={(allow_lan) => commitKs({ ...ks, allow_lan })}
                />
                <PrismSwitchRow
                  label={t.killSwitch.allowIpv6LinkLocal}
                  hint={t.killSwitch.allowIpv6LinkLocalHint}
                  checked={ks.allow_ipv6_link_local}
                  onChange={(allow_ipv6_link_local) =>
                    commitKs({ ...ks, allow_ipv6_link_local })
                  }
                />
                {platform === "linux" && ks.mode === "always_on" && (
                  <PrismSwitchRow
                    label={t.killSwitch.persistOnReboot}
                    hint={t.killSwitch.persistOnRebootHint}
                    checked={ks.persist_on_reboot}
                    onChange={(persist_on_reboot) =>
                      commitKs({ ...ks, persist_on_reboot })
                    }
                  />
                )}
              </div>
            </motion.div>
          )}
        </AnimatePresence>

        {platform === "linux" && !linux_privileges.nft_available && (
          <div className="badge-error rounded-field px-3 py-2 text-[0.6875rem]">
            {t.killSwitch.nftMissingWarning}
          </div>
        )}

        {!ksStatus.has_privilege && (platform === "linux" || platform === "windows") && (
          <div className="badge-warn flex flex-wrap items-center justify-between gap-2.5 rounded-field px-3 py-2.5 text-[0.6875rem]">
            <span className="min-w-0 flex-1 leading-relaxed">
              {platform === "linux"
                ? t.killSwitch.privLinuxHint
                : t.killSwitch.privWindowsHint}
            </span>
            {platform === "linux" ? (
              <button
                type="button"
                disabled={isSettingUpPrivileges || !linux_privileges.nft_available}
                onClick={() => void setupLinuxPrivileges()}
                className="btn-secondary inline-flex h-8 shrink-0 items-center gap-1.5 rounded-full px-3 text-[0.6875rem] font-semibold"
              >
                {isSettingUpPrivileges ? (
                  <ExpressiveLoader size={13} />
                ) : (
                  <Shield className="h-3.5 w-3.5" />
                )}
                {t.servers.setupLinuxPrivileges}
              </button>
            ) : (
              <button
                type="button"
                onClick={() => void relaunchAsAdmin()}
                className="btn-secondary inline-flex h-8 shrink-0 items-center gap-1.5 rounded-full px-3 text-[0.6875rem] font-semibold"
              >
                <Shield className="h-3.5 w-3.5" />
                {t.killSwitch.relaunchAdmin}
              </button>
            )}
          </div>
        )}

        {ks.mode !== "off" && settings.transport_mode === "proxy_only" && (
          <p className="badge-info rounded-field px-3 py-2 text-[0.6875rem]">
            {t.killSwitch.proxyOnlyWarning}
          </p>
        )}

        {ksStatus.error && (
          <p className="badge-error selectable rounded-field px-3 py-2 text-[0.6875rem]">
            {formatBackendMessage(ksStatus.error, t)}
          </p>
        )}

        <p className="font-mono text-[0.6875rem] text-ink-3">
          {t.killSwitch.cliRecoveryHint.replace("{backend}", ksStatus.backend_name)}
        </p>

        <ConfirmDialog
          open={confirmAlwaysOnOpen}
          danger
          title={t.killSwitch.confirmAlwaysOnTitle}
          description={t.killSwitch.confirmAlwaysOnDesc}
          confirmLabel={t.killSwitch.confirmAlwaysOnAction}
          cancelLabel={t.settings.reset.cancel}
          onCancel={() => setConfirmAlwaysOnOpen(false)}
          onConfirm={() => {
            setConfirmAlwaysOnOpen(false);
            commitKs({ ...ks, mode: "always_on" });
          }}
        />
      </section>

      <section className="content-card flex shrink-0 flex-col gap-3 p-5">
        <h3 className="text-[0.875rem] font-semibold text-ink">{t.settings.tunnel.title}</h3>
        <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
          <div className="flex flex-col gap-1.5">
            <label htmlFor={uaId} className="text-[0.75rem] font-medium text-ink-2">
              {t.settings.tunnel.userAgent}
            </label>
            <PrismSelect<UserAgentPreset>
              id={uaId}
              value={uaPreset}
              onChange={(user_agent_preset) =>
                updateSettings({ tunnel: { user_agent_preset } }, true)
              }
              ariaLabel={t.settings.tunnel.userAgent}
              options={getUserAgentPresetOptions(t.settings.tunnel, snapshot.app_version)}
            />
          </div>
          <div className="flex flex-col gap-1.5">
            <label htmlFor={ipId} className="text-[0.75rem] font-medium text-ink-2">
              {t.settings.tunnel.preferredIp}
            </label>
            <PrismSelect
              id={ipId}
              value={tun.preferred_ip_type}
              onChange={(preferred_ip_type) =>
                updateSettings({ tunnel: { preferred_ip_type } }, true)
              }
              ariaLabel={t.settings.tunnel.preferredIp}
              options={[
                { value: "auto", label: t.settings.tunnel.ipAuto },
                { value: "ipv4", label: "IPv4" },
                { value: "ipv6", label: "IPv6" },
              ]}
            />
          </div>
        </div>
        {uaPreset === "custom" && (
          <input
            value={uaDraft}
            onChange={(e) => setUaDraft(e.target.value)}
            onBlur={commitCustomUa}
            onKeyDown={(e) => {
              if (e.key === "Enter") {
                e.preventDefault();
                commitCustomUa();
                e.currentTarget.blur();
              } else if (e.key === "Escape") {
                setUaDraft(tun.custom_user_agent);
                e.currentTarget.blur();
              }
            }}
            placeholder={t.settings.tunnel.uaPlaceholder}
            aria-label={t.settings.tunnel.uaPlaceholder}
            className="content-input h-10 px-3 font-mono text-[0.75rem]"
          />
        )}
        <div className="border-t border-line-subtle pt-2">
          <PrismSwitchRow
            label={t.settings.tunnel.allowLan}
            hint={t.settings.tunnel.allowLanHint}
            checked={tun.allow_lan}
            onChange={(v) => updateSettings({ tunnel: { allow_lan: v } }, true)}
          />
        </div>
      </section>

      <section className="content-card flex shrink-0 flex-col gap-2 p-5">
        <h3 className="mb-1 text-[0.875rem] font-semibold text-ink">{t.settings.tunnel.fragMuxTitle}</h3>

        {/* Fragmentation */}
        <PrismSwitchRow
          label={t.settings.tunnel.fragmentation}
          hint={t.settings.tunnel.fragmentationHint}
          checked={tun.enable_fragmentation}
          onChange={(v) => updateSettings({ tunnel: { enable_fragmentation: v } }, true)}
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
                    updateSettings({ tunnel: { fragmentation: { packets } } }, true)
                  }
                />
                <TextSettingRow
                  label={t.settings.tunnel.fragLength}
                  value={frag.length}
                  placeholder="50-100"
                  validate={(v) => isValidRange(v, false)}
                  invalidHint={t.settings.tunnel.invalidRange}
                  onCommit={(length) =>
                    updateSettings({ tunnel: { fragmentation: { length } } }, true)
                  }
                />
                <TextSettingRow
                  label={t.settings.tunnel.fragDelay}
                  value={frag.delay}
                  placeholder="10-20"
                  validate={(v) => isValidRange(v, true)}
                  invalidHint={t.settings.tunnel.invalidRange}
                  onCommit={(delay) =>
                    updateSettings({ tunnel: { fragmentation: { delay } } }, true)
                  }
                />
                <TextSettingRow
                  label={t.settings.tunnel.fragMaxSplit}
                  value={frag.max_split}
                  placeholder="100-200"
                  validate={(v) => v === "" || isValidRange(v, true)}
                  invalidHint={t.settings.tunnel.invalidRange}
                  onCommit={(max_split) =>
                    updateSettings({ tunnel: { fragmentation: { max_split } } }, true)
                  }
                />
              </div>
            </motion.div>
          )}
        </AnimatePresence>

        {/* Noises */}
        <div className="border-t border-line-subtle pt-1">
          <PrismSwitchRow
            label={t.settings.tunnel.noises}
            hint={t.settings.tunnel.noisesHint}
            checked={tun.enable_noises}
            onChange={(v) => updateSettings({ tunnel: { enable_noises: v } }, true)}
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
                    let packet = noises.packet;
                    if (noise_type === "rand" && !isValidRange(packet, false)) packet = "10-20";
                    else if (noise_type === "hex" && !isValidHexBytes(packet)) packet = "";
                    else if (noise_type === "base64" && !isValidBase64(packet)) packet = "";
                    updateSettings(
                      { tunnel: { noises: { noise_type, packet } } },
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
                    noises.noise_type === "rand"
                      ? isValidRange(v, false)
                      : noises.noise_type === "hex"
                        ? isValidHexBytes(v)
                        : noises.noise_type === "base64"
                          ? isValidBase64(v)
                          : v.length > 0
                  }
                  invalidHint={
                    noises.noise_type === "rand"
                      ? t.settings.tunnel.invalidRange
                      : noises.noise_type === "hex"
                        ? t.settings.tunnel.invalidHex
                        : noises.noise_type === "base64"
                          ? t.settings.tunnel.invalidBase64
                          : undefined
                  }
                  onCommit={(packet) =>
                    updateSettings({ tunnel: { noises: { packet } } }, true)
                  }
                />
                <TextSettingRow
                  label={t.settings.tunnel.noiseDelay}
                  value={noises.delay}
                  placeholder="10-16"
                  validate={(v) => isValidRange(v, true)}
                  invalidHint={t.settings.tunnel.invalidRange}
                  onCommit={(delay) =>
                    updateSettings({ tunnel: { noises: { delay } } }, true)
                  }
                />
                <TextSettingRow
                  label={t.settings.tunnel.noiseReset}
                  value={noises.reset}
                  placeholder="30-60"
                  validate={(v) => isValidRange(v, true)}
                  invalidHint={t.settings.tunnel.invalidRange}
                  onCommit={(reset) =>
                    updateSettings({ tunnel: { noises: { reset } } }, true)
                  }
                />
              </div>
            </motion.div>
          )}
        </AnimatePresence>

        {/* Multiplexer */}
        <div className="border-t border-line-subtle pt-1">
          <PrismSwitchRow
            label={t.settings.tunnel.multiplexer}
            hint={t.settings.tunnel.multiplexerHint}
            checked={tun.enable_multiplexer}
            onChange={(v) => updateSettings({ tunnel: { enable_multiplexer: v } }, true)}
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
                    updateSettings({ tunnel: { mux: { concurrency } } }, true)
                  }
                />
                <NumberSettingRow
                  label={t.settings.tunnel.muxXudpConcurrency}
                  value={mux.xudp_concurrency}
                  min={-1}
                  max={1024}
                  invalidHint={t.settings.tunnel.invalidRangeRange}
                  onCommit={(xudp_concurrency) =>
                    updateSettings({ tunnel: { mux: { xudp_concurrency } } }, true)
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
                    updateSettings({ tunnel: { mux: { xudp_proxy_udp443 } } }, true)
                  }
                />
              </div>
            </motion.div>
          )}
        </AnimatePresence>
      </section>

      <section className="content-card flex shrink-0 flex-col gap-4 p-5">
        <h3 className="text-[0.875rem] font-semibold text-ink">{t.settings.tunnel.inboundsTitle}</h3>
        <div className="grid grid-cols-1 gap-4 lg:grid-cols-2">
          <InboundCard
            title={t.settings.tunnel.socksInbound}
            port={tun.socks.port}
            reservedPorts={[
              ...(tun.http.enabled ? [tun.http.port] : []),
              settings.clash_api_port,
            ]}
            authMode={tun.socks.auth_mode}
            username={tun.socks.username}
            password={tun.socks.password}
            onPortCommit={(port) =>
              updateSettings({ tunnel: { socks: { port } } }, true)
            }
            onAuthModeChange={(auth_mode) =>
              updateSettings({ tunnel: { socks: { auth_mode } } }, true)
            }
            onUsernameCommit={(username) =>
              updateSettings({ tunnel: { socks: { username } } }, true)
            }
            onPasswordCommit={(password) =>
              updateSettings({ tunnel: { socks: { password } } }, true)
            }
            onCopy={copyText}
            onRegenerate={() => void regenerateInboundCredentials("socks")}
          />

          <InboundCard
            title={t.settings.tunnel.httpInbound}
            enabledToggle={{
              checked: tun.http.enabled,
              onToggle: () =>
                updateSettings(
                  { tunnel: { http: { enabled: !tun.http.enabled } } },
                  true,
                ),
              onLabel: t.settings.tunnel.enabled,
              offLabel: t.settings.tunnel.disabled,
            }}
            port={tun.http.port}
            reservedPorts={[tun.socks.port, settings.clash_api_port]}
            authMode={tun.http.auth_mode}
            username={tun.http.username}
            password={tun.http.password}
            onPortCommit={(port) =>
              updateSettings({ tunnel: { http: { port } } }, true)
            }
            onAuthModeChange={(auth_mode) =>
              updateSettings({ tunnel: { http: { auth_mode } } }, true)
            }
            onUsernameCommit={(username) =>
              updateSettings({ tunnel: { http: { username } } }, true)
            }
            onPasswordCommit={(password) =>
              updateSettings({ tunnel: { http: { password } } }, true)
            }
            onCopy={copyText}
            onRegenerate={() => void regenerateInboundCredentials("http")}
          />
        </div>
      </section>

      <section className="content-card flex shrink-0 flex-wrap items-center justify-between gap-3 p-5">
        <div className="min-w-0 flex-1">
          <h3 className="text-[0.875rem] font-semibold text-ink">{t.routingTab.shortcutTitle}</h3>
          <p className="mt-0.5 text-[0.6875rem] text-ink-2">{t.routingTab.shortcutDesc}</p>
        </div>
        <button
          type="button"
          onClick={() => setActiveTab("routing")}
          className="btn-tonal-primary inline-flex h-10 shrink-0 items-center gap-2 rounded-full px-4 text-[0.75rem] font-semibold"
        >
          <Waypoints className="h-4 w-4" />
          {t.routingTab.openTab}
        </button>
      </section>
    </div>
  );
}

function AdvancedSection() {
  const snapshot = usePrismStore((s) => s.snapshot);
  const updateSettings = usePrismStore((s) => s.updateSettings);
  const { t } = useI18n();
  const tokens = useMotionTokens();
  const providerId = useId();
  const stackId = useId();
  const presetId = useId();

  if (!snapshot) return null;
  const { settings } = snapshot;
  const adv = settings.advanced;
  const patch = (partial: Partial<typeof adv>) =>
    updateSettings({ advanced: partial }, true);

  const dnsIp = (adv.server_resolving_dns_ip ?? "").trim();
  const dnsDomain = (adv.server_resolving_dns_domain ?? "").trim();
  const resolverStatus =
    dnsIp && dnsDomain
      ? t.settings.advanced.serverResolvingActiveEncryptedPinned
          .replace("{domain}", dnsDomain)
          .replace("{ip}", dnsIp)
      : dnsDomain
        ? t.settings.advanced.serverResolvingActiveEncrypted.replace("{domain}", dnsDomain)
        : dnsIp
          ? t.settings.advanced.serverResolvingActiveUdp.replace("{ip}", dnsIp)
          : t.settings.advanced.serverResolvingActiveLocal;

  return (
    <div className="flex shrink-0 flex-col gap-4">
      <section className="content-card flex shrink-0 flex-col gap-1 p-5">
        <h3 className="mb-1 text-[0.875rem] font-semibold text-ink">{t.settings.advanced.dnsTitle}</h3>
        <PrismSwitchRow label={t.settings.advanced.localDns} checked={adv.use_local_dns} onChange={(v) => patch({ use_local_dns: v })} />
        <PrismSwitchRow label={t.settings.advanced.dnsFromJson} checked={adv.use_dns_from_json} onChange={(v) => patch({ use_dns_from_json: v })} />
        <PrismSwitchRow
          label={t.settings.advanced.serverResolving}
          hint={t.settings.advanced.serverResolvingHint}
          checked={adv.enable_server_resolving}
          onChange={(v) => patch({ enable_server_resolving: v })}
        />
        <AnimatePresence initial={false}>
          {adv.enable_server_resolving && (
            <motion.div
              key="server-resolving-panel"
              initial={{ opacity: 0, height: 0 }}
              animate={{ opacity: 1, height: "auto" }}
              exit={{ opacity: 0, height: 0 }}
              transition={tokens.effectsFast}
              className="overflow-hidden"
            >
              <div className="content-pane my-1.5 flex flex-col divide-y divide-line-subtle p-2">
                <div className="flex flex-wrap items-center justify-between gap-2 px-2 py-2">
                  <span className="text-[0.75rem] font-medium text-ink-2">
                    {t.settings.advanced.serverResolvingPresets}
                  </span>
                  <div className="flex flex-wrap gap-1.5">
                    {SERVER_DNS_PRESETS.map((pr) => {
                      const active =
                        dnsIp.toLowerCase() === pr.ip.toLowerCase() &&
                        dnsDomain.toLowerCase() === pr.domain.toLowerCase();
                      return (
                        <button
                          key={pr.id}
                          type="button"
                          onClick={() =>
                            patch({
                              server_resolving_dns_ip: pr.ip,
                              server_resolving_dns_domain: pr.domain,
                            })
                          }
                          className={`h-7 rounded-full px-3 text-[0.6875rem] font-medium transition-colors ${
                            active ? "btn-tonal-primary" : "btn-secondary text-ink-2 hover:text-ink"
                          }`}
                        >
                          {pr.id === "auto" ? t.settings.advanced.serverResolvingPresetAuto : pr.label}
                        </button>
                      );
                    })}
                  </div>
                </div>
                <TextSettingRow
                  label={t.settings.advanced.serverResolvingDnsIp}
                  value={adv.server_resolving_dns_ip ?? ""}
                  placeholder={t.settings.advanced.serverResolvingDnsIpPlaceholder}
                  validate={(v) => v === "" || isValidIp(v)}
                  invalidHint={t.settings.advanced.serverResolvingDnsIpInvalid}
                  inputClassName="w-full sm:w-64"
                  onCommit={(server_resolving_dns_ip) => patch({ server_resolving_dns_ip })}
                />
                <TextSettingRow
                  label={t.settings.advanced.serverResolvingDnsDomain}
                  value={adv.server_resolving_dns_domain ?? ""}
                  placeholder={t.settings.advanced.serverResolvingDnsDomainPlaceholder}
                  validate={(v) => v === "" || isValidDnsDomain(v)}
                  invalidHint={t.settings.advanced.serverResolvingDnsDomainInvalid}
                  inputClassName="w-full sm:w-64"
                  onCommit={(server_resolving_dns_domain) => patch({ server_resolving_dns_domain })}
                />
                <div className="px-2 pt-2 pb-1">
                  <span className="badge-info inline-flex max-w-full items-center break-words rounded-full px-2.5 py-0.5 font-mono text-[0.6875rem] [overflow-wrap:anywhere]">
                    {resolverStatus}
                  </span>
                </div>
              </div>
            </motion.div>
          )}
        </AnimatePresence>
        <PrismSwitchRow label={t.settings.advanced.packetSniffing} checked={adv.packet_sniffing} onChange={(v) => patch({ packet_sniffing: v })} />
        <PrismSwitchRow label={t.settings.advanced.launchStartup} checked={adv.launch_at_startup} onChange={(v) => patch({ launch_at_startup: v })} />
        <PrismSwitchRow label={t.settings.advanced.systemProxy} checked={adv.system_proxy} onChange={(v) => patch({ system_proxy: v })} />
        <PrismSwitchRow label={t.settings.advanced.bypassLocal} checked={adv.bypass_local_addresses} onChange={(v) => patch({ bypass_local_addresses: v })} />
      </section>

      <section className="content-card flex shrink-0 flex-col gap-4 p-5">
        <h3 className="text-[0.875rem] font-semibold text-ink">{t.settings.advanced.exclusionsTitle}</h3>
        <ListEditor
          title={t.settings.advanced.proxyExclusions}
          items={adv.system_proxy_exclusions}
          placeholder="localhost, 127.*, *.local"
          addLabel={t.settings.tunnel.addBtn}
          emptyLabel={t.settings.tunnel.empty}
          removeAriaPrefix={t.common.remove}
          onChange={(system_proxy_exclusions) => patch({ system_proxy_exclusions })}
        />
        <ListEditor
          title={t.settings.advanced.excludedRoutes}
          items={adv.excluded_routes}
          placeholder="10.0.0.0/8"
          addLabel={t.settings.tunnel.addBtn}
          emptyLabel={t.settings.tunnel.empty}
          removeAriaPrefix={t.common.remove}
          validate={isValidCidr}
          invalidHint={t.settings.advanced.invalidCidr}
          onChange={(excluded_routes) => patch({ excluded_routes })}
        />
      </section>

      <section className="content-card flex shrink-0 flex-col gap-3 p-5">
        <h3 className="text-[0.875rem] font-semibold text-ink">{t.settings.advanced.tunTitle}</h3>
        <PrismSwitchRow
          label={t.settings.advanced.tunEnabled}
          hint={t.settings.advanced.tunEnabledHint}
          checked={adv.tun_enabled}
          onChange={(v) => patch({ tun_enabled: v })}
        />
        <PrismSwitchRow label={t.settings.advanced.tunDns} checked={adv.enable_dns_for_tun} onChange={(v) => patch({ enable_dns_for_tun: v })} />
        <div className="grid grid-cols-1 gap-3 sm:grid-cols-3">
          <div className="flex flex-col gap-1.5">
            <label htmlFor={providerId} className="text-[0.6875rem] text-ink-2">
              {t.settings.advanced.tunProvider}
            </label>
            <PrismSelect<CoreBackend>
              id={providerId}
              compact
              value={settings.core_backend}
              onChange={(core_backend) => updateSettings({ core_backend }, true)}
              ariaLabel={t.settings.advanced.tunProvider}
              options={[
                { value: "sing-box", label: "Sing-box" },
                { value: "xray", label: "Xray" },
                { value: "tun2proxy", label: "tun2proxy" },
              ]}
            />
          </div>
          <div className="flex flex-col gap-1.5">
            <label htmlFor={stackId} className="text-[0.6875rem] text-ink-2">
              {t.settings.advanced.tunStack}
            </label>
            <PrismSelect
              id={stackId}
              compact
              value={adv.tun_stack}
              onChange={(tun_stack) => patch({ tun_stack })}
              ariaLabel={t.settings.advanced.tunStack}
              options={[
                { value: "mixed", label: t.settings.advanced.tunStackMixed },
                { value: "system", label: t.settings.advanced.tunStackSystem },
                { value: "gvisor", label: t.settings.advanced.tunStackGvisor },
              ]}
            />
          </div>
          <div className="flex flex-col gap-1.5">
            <label htmlFor={presetId} className="text-[0.6875rem] text-ink-2">
              {t.settings.advanced.tunPreset}
            </label>
            <PrismSelect
              id={presetId}
              compact
              value={adv.tun_config_preset}
              onChange={(tun_config_preset) => patch({ tun_config_preset })}
              ariaLabel={t.settings.advanced.tunPreset}
              options={[
                { value: "default", label: t.settings.advanced.presetDefault },
                { value: "strict", label: t.settings.advanced.presetStrict },
                { value: "minimal", label: t.settings.advanced.presetMinimal },
              ]}
            />
          </div>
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
  const { t, lang } = useI18n();
  const tokens = useMotionTokens();

  const currentDeviceName = snapshot?.settings.device_name ?? "";
  useEffect(() => {
    setDeviceNameDraft(currentDeviceName);
  }, [currentDeviceName]);

  if (!snapshot) return null;
  const { settings, device_identity: identity, subscriptions } = snapshot;
  const privacy = settings.privacy_mode;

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
    const res = await copyTextSafe(identity.hwid);
    if (res.ok) pushToast("success", t.settings.subs.hwidCopied);
    else pushToast("error", t.errors.clipboardWriteFailed);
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
        <PrismSwitchRow
          label={t.settings.subs.disallowDuplicates}
          hint={t.settings.subs.disallowDuplicatesHint}
          checked={settings.disallow_duplicate_servers}
          onChange={(v) => updateSettings({ disallow_duplicate_servers: v }, true)}
        />
        <div className="border-t border-line-subtle pt-3">
          <div className="mb-2 flex items-center justify-between">
            <span className="text-[0.8125rem] font-medium text-ink">{t.settings.subs.intervalTitle}</span>
            <span className="rounded-full bg-surface-subtle px-3 py-0.5 font-mono text-[0.6875rem] text-ink">
              {formatInterval(settings.auto_update_interval_minutes, t.servers.off, lang)}
            </span>
          </div>
          <div className="flex flex-wrap items-center gap-2">
            <div className="m3-connected-group">
              {INTERVAL_PRESETS.map((mins) => {
                const active = settings.auto_update_interval_minutes === mins;
                return (
                  <button
                    type="button"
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
                    <span className="relative z-10">{formatInterval(mins, t.servers.off, lang)}</span>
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
              aria-label={t.settings.subs.customMin}
              className="content-input ml-auto h-10 w-28 px-3 font-mono text-[0.75rem]"
            />
            <button
              type="button"
              onClick={applyCustom}
              className="btn-secondary h-10 rounded-full px-3.5 text-[0.6875rem] font-medium"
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

        <PrismSwitchRow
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
                {maskSensitive(identity.hwid, privacy, "••••••••••••")}
              </code>
              <button
                type="button"
                onClick={copyHwid}
                className="btn-secondary inline-flex h-9 shrink-0 items-center gap-1.5 rounded-full px-3 text-[0.6875rem] font-medium"
              >
                <Copy className="h-3.5 w-3.5" />
                {t.settings.subs.copyHwid}
              </button>
              <button
                type="button"
                disabled={hwidBusy}
                onClick={handleRegenerate}
                className="btn-tonal-primary inline-flex h-9 shrink-0 items-center gap-1.5 rounded-full px-3 text-[0.75rem] font-semibold"
              >
                {hwidBusy ? <ExpressiveLoader size={14} /> : <RefreshCw className="h-3.5 w-3.5" />}
                {t.settings.subs.regenerateHwid}
              </button>
              {identity.is_overridden && (
                <button
                  type="button"
                  disabled={hwidBusy}
                  onClick={handleReset}
                  className="btn-secondary inline-flex h-9 shrink-0 items-center gap-1.5 rounded-full px-3 text-[0.6875rem] font-medium text-ink-2 hover:text-ink"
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
            <span>x-device-model: {maskSensitive(identity.device_model, privacy, "••••••")}</span>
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
                const subLabel = maskSensitive(sub.name, privacy, t.servers.hiddenSubscription);
                return (
                  <div
                    key={sub.id}
                    className="m3-group-item flex flex-wrap items-center justify-between gap-3 px-3.5 py-2.5"
                  >
                    <span className="min-w-0 flex-1 truncate text-[0.8125rem] font-medium text-ink">
                      {subLabel}
                    </span>
                    <PrismSelect
                      compact
                      value={modeValue}
                      ariaLabel={`${t.settings.subs.perSubHwidTitle}: ${subLabel}`}
                      className="w-40 shrink-0"
                      onChange={(v) => {
                        void setSubscriptionHwidOverride(
                          sub.id,
                          v === "on" ? true : v === "off" ? false : null,
                        );
                      }}
                      options={[
                        { value: "inherit", label: t.settings.subs.hwidInherit },
                        { value: "on", label: t.settings.subs.hwidForceOn },
                        { value: "off", label: t.settings.subs.hwidForceOff },
                      ]}
                    />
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
  const modeId = useId();
  const displayId = useId();

  const [testUrlDraft, setTestUrlDraft] = useState("");
  const currentTestUrl = snapshot?.settings.ping.test_url ?? "";
  useEffect(() => {
    setTestUrlDraft(currentTestUrl);
  }, [currentTestUrl]);

  if (!snapshot) return null;
  const p = snapshot.settings.ping;
  const patch = (partial: Partial<typeof p>, immediate = true) =>
    updateSettings({ ping: partial }, immediate);

  const trimmedTestUrl = testUrlDraft.trim();
  const testUrlInvalid = trimmedTestUrl.length > 0 && !isValidHttpUrl(trimmedTestUrl);
  const commitTestUrl = () => {
    if (!trimmedTestUrl || !isValidHttpUrl(trimmedTestUrl)) {
      setTestUrlDraft(p.test_url);
      return;
    }
    if (trimmedTestUrl !== p.test_url) {
      void patch({ test_url: trimmedTestUrl }, true);
    }
  };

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
                type="button"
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

      <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
        <div className="flex flex-col gap-1.5">
          <label htmlFor={modeId} className="text-[0.75rem] text-ink-2">
            {t.settings.ping.proxyMode}
          </label>
          <PrismSelect<ProxyPingMode>
            id={modeId}
            value={p.proxy_mode}
            onChange={(proxy_mode) => patch({ proxy_mode })}
            ariaLabel={t.settings.ping.proxyMode}
            options={[
              { value: "default", label: t.settings.ping.proxyModeDefault },
              { value: "double", label: t.settings.ping.proxyModeDouble },
              { value: "keepalive", label: t.settings.ping.proxyModeKeepalive },
            ]}
          />
        </div>
        <div className="flex flex-col gap-1.5">
          <label htmlFor={displayId} className="text-[0.75rem] text-ink-2">
            {t.settings.ping.displayMode}
          </label>
          <PrismSelect<PingDisplayMode>
            id={displayId}
            value={p.display_mode}
            onChange={(display_mode) => patch({ display_mode })}
            ariaLabel={t.settings.ping.displayMode}
            options={[
              { value: "time", label: t.settings.ping.modeTime },
              { value: "icon", label: t.settings.ping.modeIcon },
            ]}
          />
        </div>
      </div>

      <div className="content-pane p-1.5">
        <NumberSettingRow
          label={t.settings.ping.maxConcurrent}
          value={p.max_concurrent}
          min={1}
          max={64}
          invalidHint={t.settings.ping.invalidConcurrent}
          onCommit={(max_concurrent) => patch({ max_concurrent }, true)}
        />
      </div>

      <label className="flex flex-col gap-1.5 text-[0.75rem] text-ink-2">
        {t.settings.ping.testUrl}
        <input
          value={testUrlDraft}
          onChange={(e) => setTestUrlDraft(e.target.value)}
          onBlur={commitTestUrl}
          onKeyDown={(e) => {
            if (e.key === "Enter") {
              e.preventDefault();
              commitTestUrl();
              e.currentTarget.blur();
            } else if (e.key === "Escape") {
              setTestUrlDraft(p.test_url);
              e.currentTarget.blur();
            }
          }}
          aria-invalid={testUrlInvalid}
          className={`content-input h-11 px-3 font-mono text-[0.75rem] ${
            testUrlInvalid ? "!border-[var(--sem-red-fg)]" : ""
          }`}
        />
        {testUrlInvalid && (
          <span className="text-[0.6875rem] text-[var(--sem-red-fg)]">
            {t.settings.ping.invalidTestUrl}
          </span>
        )}
      </label>
    </div>
  );
}

function CoresSection() {
  const snapshot = usePrismStore((s) => s.snapshot);
  const progressMap = usePrismStore((s) => s.downloadProgress);
  const downloadCore = usePrismStore((s) => s.downloadCore);
  const grantTunPrivilege = usePrismStore((s) => s.grantTunPrivilege);
  const grantingTunBackends = usePrismStore((s) => s.grantingTunBackends);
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

  return (
    <div className="content-card flex shrink-0 flex-col gap-3 p-5">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div>
          <h3 className="text-[0.875rem] font-semibold text-ink">{t.settings.cores.title}</h3>
          <p className="text-[0.6875rem] text-ink-2">{t.settings.cores.subtitle}</p>
        </div>
        <button
          type="button"
          onClick={redetectCores}
          className="btn-secondary inline-flex h-10 items-center gap-1.5 rounded-full px-4 text-[0.6875rem] font-medium"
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
                    type="button"
                    disabled={isSettingUpPrivileges}
                    onClick={removeLinuxPolkitRule}
                    className="btn-secondary inline-flex h-9 items-center gap-1.5 rounded-full px-3 text-[0.6875rem] font-medium text-ink-2 hover:text-ink"
                  >
                    <Trash2 className="h-3.5 w-3.5" />
                    {t.settings.cores.removeDnsRule}
                  </button>
                )}
                <motion.button
                  type="button"
                  whileTap={{ scale: 0.95 }}
                  disabled={
                    isSettingUpPrivileges ||
                    snapshot.linux_privileges.is_root ||
                    (snapshot.linux_privileges.all_cores_have_caps &&
                      snapshot.linux_privileges.polkit_rule_installed &&
                      snapshot.linux_privileges.killswitch_helper_installed)
                  }
                  onClick={setupLinuxPrivileges}
                  className="btn-tonal-primary inline-flex h-9 items-center gap-1.5 rounded-full px-3.5 text-[0.6875rem] font-semibold"
                >
                  {isSettingUpPrivileges ? (
                    <ExpressiveLoader size={14} />
                  ) : snapshot.linux_privileges.all_cores_have_caps &&
                    snapshot.linux_privileges.polkit_rule_installed &&
                    snapshot.linux_privileges.killswitch_helper_installed ? (
                    <CheckCircle2 className="h-3.5 w-3.5 text-[var(--sem-green)]" />
                  ) : (
                    <Shield className="h-3.5 w-3.5" />
                  )}
                  {isSettingUpPrivileges
                    ? t.settings.cores.settingUp
                    : snapshot.linux_privileges.all_cores_have_caps &&
                        snapshot.linux_privileges.polkit_rule_installed &&
                        snapshot.linux_privileges.killswitch_helper_installed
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
              <span
                className={`rounded-tag px-2 py-0.5 font-medium ${
                  snapshot.linux_privileges.killswitch_helper_installed ? "badge-ok" : "badge-warn"
                }`}
              >
                {snapshot.linux_privileges.killswitch_helper_installed
                  ? t.settings.cores.ksHelperReady
                  : t.settings.cores.ksHelperMissing}
              </span>
              <span className="text-ink-3">
                {formatBackendMessage(snapshot.linux_privileges.summary, t)}
              </span>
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
                  <span
                    className={`rounded-tag px-2 py-0.5 text-[0.6875rem] font-medium ${
                      core.available ? "badge-ok" : "badge-error"
                    }`}
                  >
                    {core.available ? core.version ?? t.settings.cores.installed : t.settings.cores.notFound}
                  </span>
                  <span className="rounded-tag bg-surface-subtle px-2 py-0.5 text-[0.6875rem] text-ink-2">
                    {formatCoreSource(core.source, t)}
                  </span>
                </div>

                <div className="flex flex-wrap items-center gap-2">
                  {core.available && !core.has_tun_privilege && snapshot.platform === "linux" && (
                    <button
                      type="button"
                      disabled={grantingTunBackends.has(core.backend)}
                      onClick={() => void grantTunPrivilege(core.backend)}
                      className="badge-warn inline-flex h-9 items-center gap-1.5 rounded-full px-3 text-[0.6875rem] font-medium hover:opacity-90 disabled:opacity-60"
                    >
                      {grantingTunBackends.has(core.backend) ? (
                        <ExpressiveLoader size={14} />
                      ) : (
                        <Shield className="h-3.5 w-3.5" />
                      )}
                      {t.settings.cores.grantTun}
                    </button>
                  )}
                  <motion.button
                    type="button"
                    whileTap={{ scale: 0.95, transition: tokens.spatialFast }}
                    disabled={!!busy}
                    onClick={() => downloadCore(core.backend)}
                    className="btn-tonal-primary inline-flex h-9 items-center gap-1.5 rounded-full px-3.5 text-[0.6875rem] font-semibold"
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
                {formatBackendMessage(core.privilege_hint, t)}
              </p>

              <div className="mt-2.5 flex gap-2">
                <input
                  value={draft}
                  onChange={(e) => setPathDrafts((d) => ({ ...d, [core.backend]: e.target.value }))}
                  placeholder={`${t.settings.cores.customPath} ${core.backend}`}
                  aria-label={`${t.settings.cores.customPath} ${core.backend}`}
                  className="content-input h-9 flex-1 px-3 font-mono text-[0.6875rem] placeholder:text-ink-3"
                />
                <button
                  type="button"
                  onClick={() => updateSettings({ custom_core_paths: { [core.backend]: draft } }, true)}
                  className="btn-secondary h-9 shrink-0 rounded-full px-4 text-[0.6875rem] font-medium"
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

function ResetSection() {
  const pushToast = usePrismStore((s) => s.pushToast);
  const resetUserData = usePrismStore((s) => s.resetUserData);
  const resetSettings = usePrismStore((s) => s.resetSettings);
  const resetTunConfig = usePrismStore((s) => s.resetTunConfig);
  const restartBackgroundService = usePrismStore((s) => s.restartBackgroundService);
  const { t } = useI18n();
  const [confirmAction, setConfirmAction] = useState<{
    title: string;
    desc: string;
    run: () => Promise<void>;
    danger?: boolean;
  } | null>(null);
  const [busy, setBusy] = useState(false);

  const actions = [
    {
      title: t.settings.reset.userData,
      desc: t.settings.reset.userDataDesc,
      danger: true,
      run: () => resetUserData(),
    },
    {
      title: t.settings.reset.settings,
      desc: t.settings.reset.settingsDesc,
      danger: false,
      run: () => resetSettings(),
    },
    {
      title: t.settings.reset.tun,
      desc: t.settings.reset.tunDesc,
      danger: false,
      run: () => resetTunConfig(),
    },
    {
      title: t.settings.reset.restart,
      desc: t.settings.reset.restartDesc,
      danger: false,
      run: () => restartBackgroundService(),
    },
  ];

  return (
    <div className="content-card flex shrink-0 flex-col gap-2.5 p-5">
      <div className="m3-group-list">
        {actions.map((a) => (
          <div
            key={a.title}
            className="m3-group-item flex flex-wrap items-center justify-between gap-3 px-4 py-3"
          >
            <div className="min-w-0 flex-1">
              <p className="text-[0.8125rem] font-semibold text-ink">{a.title}</p>
              <p className="text-[0.6875rem] text-ink-2">{a.desc}</p>
            </div>
            <button
              type="button"
              onClick={() => setConfirmAction(a)}
              className={`inline-flex h-10 shrink-0 items-center gap-1.5 rounded-full px-4 text-[0.8125rem] font-semibold ${
                a.danger ? "btn-filled-error" : "btn-secondary"
              }`}
            >
              {a.danger ? <Trash2 className="h-3.5 w-3.5" /> : <RotateCcw className="h-3.5 w-3.5" />}
              {t.settings.reset.run}
            </button>
          </div>
        ))}
      </div>

      <ConfirmDialog
        open={Boolean(confirmAction)}
        title={confirmAction?.title ?? ""}
        description={confirmAction?.desc ?? ""}
        confirmLabel={t.settings.reset.confirm}
        cancelLabel={t.settings.reset.cancel}
        danger={confirmAction?.danger}
        busy={busy}
        onCancel={() => !busy && setConfirmAction(null)}
        onConfirm={async () => {
          if (!confirmAction) return;
          setBusy(true);
          try {
            await confirmAction.run();
          } catch (e) {
            pushToast("error", String(e));
          } finally {
            setBusy(false);
            setConfirmAction(null);
          }
        }}
      />
    </div>
  );
}
