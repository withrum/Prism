import { useEffect, useId, useMemo, useRef, useState } from "react";
import { AnimatePresence, motion } from "framer-motion";
import {
  AlertCircle,
  ArrowLeft,
  Check,
  CheckCircle2,
  ChevronRight,
  ClipboardPaste,
  Code2,
  Copy,
  Download,
  Link2,
  MoreHorizontal,
  Plus,
  RefreshCw,
  Save,
  Search,
  Trash2,
  Wand2,
  X,
} from "lucide-react";
import { useI18n } from "../i18n";
import { copyTextSafe, readTextSafe } from "../lib/clipboard";
import { formatRelativeTime, maskSensitive, sanitizeDisplayText } from "../lib/format";
import { useAppTheme, useMotionTokens } from "../lib/motion";
import { api } from "../lib/tauri";
import { getUserAgentPresetOptions, normalizeUserAgentPreset } from "../lib/userAgent";
import {
  isValidHostDomain,
  isValidHttpUrl,
  isValidIp,
  isValidIpOrCidrOrGeoip,
  isValidRegex,
  sanitizeSingleLineHeader,
} from "../lib/validation";
import { usePrismStore } from "../store/usePrismStore";
import type {
  InstalledApp,
  PerAppMode,
  RoutingProfile,
  Subscription,
  UserAgentPreset,
} from "../types/prism";
import { ConfirmDialog } from "./ui/ConfirmDialog";
import { ExpressiveLoader } from "./ui/ExpressiveShape";
import { FloatingMenu } from "./ui/FloatingMenu";
import { ModalDialog } from "./ui/ModalDialog";
import { PrismSelect } from "./ui/PrismSelect";
import { PrismSwitchRow } from "./ui/PrismSwitch";

const DEFAULT_GEOIP_URL =
  "https://github.com/Loyalsoldier/v2ray-rules-dat/releases/latest/download/geoip.dat";
const DEFAULT_GEOSITE_URL =
  "https://github.com/Loyalsoldier/v2ray-rules-dat/releases/latest/download/geosite.dat";

const DNS_TYPES = ["DoH", "DoT", "DoU", "DoQ", "Local"] as const;
const DOMAIN_STRATEGIES = ["IPIfNonMatch", "IPOnDemand", "AsIs"] as const;
const ROUTE_ORDER_PRESETS = [
  "block-direct-proxy",
  "block-proxy-direct",
  "proxy-direct-block",
  "proxy-block-direct",
  "direct-proxy-block",
  "direct-block-proxy",
] as const;

type BucketKey = "proxy" | "direct" | "block";
type SubTab = "rules" | "per_app";
type ViewLevel =
  | { kind: "list" }
  | { kind: "profile"; id: string }
  | { kind: "rules"; id: string }
  | { kind: "bucket"; id: string; bucket: BucketKey };

function isTruthyFlag(v: string | boolean | undefined): boolean {
  if (typeof v === "boolean") return v;
  if (typeof v === "string") return v.trim().toLowerCase() === "true";
  return false;
}

function stripMetaForExport(p: RoutingProfile): Record<string, unknown> {
  const {
    id: _id,
    source: _src,
    geoip_updated_at: _gip,
    geosite_updated_at: _gs,
    ...rest
  } = p;
  return {
    ...rest,
    GlobalProxy: isTruthyFlag(p.GlobalProxy) ? "true" : "false",
    EnableFakeDNS: isTruthyFlag(p.EnableFakeDNS) ? "true" : "false",
  };
}

function encodeHappLink(p: RoutingProfile): string {
  const json = JSON.stringify(stripMetaForExport(p));
  const bytes = new TextEncoder().encode(json);
  let binary = "";
  for (let i = 0; i < bytes.length; i++) binary += String.fromCharCode(bytes[i]);
  return `happ://routing/add/${btoa(binary)}`;
}

function orderKeyFromArray(arr: string[]): string {
  const clean = arr.map((s) => s.trim().toLowerCase()).filter((s) => ["block", "proxy", "direct"].includes(s));
  for (const needed of ["block", "proxy", "direct"]) {
    if (!clean.includes(needed)) clean.push(needed);
  }
  return clean.slice(0, 3).join("-");
}

function formatOrderLabel(
  key: string,
  labels: { block: string; proxy: string; direct: string },
): string {
  const map: Record<string, string> = {
    block: labels.block,
    proxy: labels.proxy,
    direct: labels.direct,
  };
  return key
    .split("-")
    .map((p) => map[p] ?? p)
    .join(" → ");
}

function countProfileRules(p: RoutingProfile): number {
  return (
    p.DirectSites.length +
    p.DirectIp.length +
    p.ProxySites.length +
    p.ProxyIp.length +
    p.BlockSites.length +
    p.BlockIp.length
  );
}

const DOMAIN_PRESETS: Record<BucketKey, string[]> = {
  proxy: ["geosite:geolocation-!cn", "geosite:google", "geosite:youtube", "geosite:telegram"],
  direct: ["geosite:private", "geosite:category-ru", "geosite:tld-ru", "domain:ru"],
  block: ["geosite:category-ads-all", "geosite:category-telemetry"],
};

const IP_PRESETS: Record<BucketKey, string[]> = {
  proxy: ["geoip:telegram"],
  direct: ["geoip:private", "geoip:ru", "192.168.0.0/16", "10.0.0.0/8"],
  block: [],
};

export function RoutingView() {
  const snapshot = usePrismStore((s) => s.snapshot);
  const updateSettings = usePrismStore((s) => s.updateSettings);
  const selectRoutingProfile = usePrismStore((s) => s.selectRoutingProfile);
  const pushToast = usePrismStore((s) => s.pushToast);
  const { t, lang } = useI18n();
  const theme = useAppTheme();
  const tokens = useMotionTokens();

  const [subTab, setSubTab] = useState<SubTab>("rules");
  const [view, setView] = useState<ViewLevel>({ kind: "list" });
  const [rawMode, setRawMode] = useState(false);

  const [draft, setDraft] = useState<RoutingProfile | null>(null);
  const [dirty, setDirty] = useState(false);
  const [jsonText, setJsonText] = useState("");
  const [jsonError, setJsonError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  const [downloadingGeo, setDownloadingGeo] = useState<"geoip" | "geosite" | null>(null);
  const [uaDraft, setUaDraft] = useState("");

  const [menuOpen, setMenuOpen] = useState(false);
  const menuBtnRef = useRef<HTMLButtonElement | null>(null);

  // Add Profile 2-step modal
  const [addStep, setAddStep] = useState<"pick" | "title" | null>(null);
  const [addSubId, setAddSubId] = useState<string | null>(null);
  const [addTitle, setAddTitle] = useState("");
  const [addBusy, setAddBusy] = useState(false);

  // Import Link/JSON modal
  const [importOpen, setImportOpen] = useState(false);
  const [importText, setImportText] = useState("");
  const [importSubId, setImportSubId] = useState<string>("__server_list__");
  const [importBusy, setImportBusy] = useState(false);

  // Delete confirmation
  const [deleteTarget, setDeleteTarget] = useState<RoutingProfile | null>(null);

  const profiles = snapshot?.routing_profiles ?? [];
  const subscriptions = snapshot?.subscriptions ?? [];
  const settings = snapshot?.settings;
  const privacy = settings?.privacy_mode ?? false;

  const viewedProfileId = view.kind === "list" ? null : view.id;
  const sourceProfile = useMemo(
    () => (viewedProfileId ? profiles.find((p) => p.id === viewedProfileId) ?? null : null),
    [profiles, viewedProfileId],
  );

  // Sync draft when navigating to a different profile
  useEffect(() => {
    if (!viewedProfileId) {
      setDraft(null);
      setDirty(false);
      setRawMode(false);
      return;
    }
    const found = profiles.find((p) => p.id === viewedProfileId);
    if (!found) {
      setView({ kind: "list" });
      return;
    }
    setDraft(structuredClone(found));
    setJsonText(JSON.stringify(stripMetaForExport(found), null, 2));
    setJsonError(null);
    setDirty(false);
  }, [viewedProfileId]);

  // Keep geo timestamps up to date after download without clobbering unsaved edits
  useEffect(() => {
    if (!sourceProfile || !draft || sourceProfile.id !== draft.id) return;
    if (
      sourceProfile.geoip_updated_at !== draft.geoip_updated_at ||
      sourceProfile.geosite_updated_at !== draft.geosite_updated_at
    ) {
      setDraft((d) =>
        d
          ? {
              ...d,
              geoip_updated_at: sourceProfile.geoip_updated_at,
              geosite_updated_at: sourceProfile.geosite_updated_at,
            }
          : d,
      );
    }
  }, [sourceProfile?.geoip_updated_at, sourceProfile?.geosite_updated_at]);

  const currentCustomUa = settings?.tunnel.custom_user_agent ?? "";
  useEffect(() => {
    setUaDraft(currentCustomUa);
  }, [currentCustomUa]);

  // Validate raw JSON live via Rust backend
  useEffect(() => {
    if (!rawMode) return;
    if (!jsonText.trim()) {
      setJsonError(t.routingTab.emptyJsonError);
      return;
    }
    let cancelled = false;
    const timer = setTimeout(async () => {
      try {
        await api.validateRoutingJson(jsonText);
        if (!cancelled) setJsonError(null);
      } catch (e) {
        if (!cancelled) setJsonError(String(e));
      }
    }, 300);
    return () => {
      cancelled = true;
      clearTimeout(timer);
    };
  }, [rawMode, jsonText, t.routingTab.emptyJsonError]);

  const groupedProfiles = useMemo(() => {
    const subGroups: { sub: Subscription; items: RoutingProfile[] }[] = [];
    for (const sub of subscriptions) {
      const items = profiles.filter(
        (p) => p.source.type === "subscription" && p.source.subscription_id === sub.id,
      );
      if (items.length > 0) subGroups.push({ sub, items });
    }
    const serverList = profiles.filter((p) => p.source.type !== "subscription");
    return { subGroups, serverList };
  }, [profiles, subscriptions]);

  if (!snapshot || !settings) return null;
  const tun = settings.tunnel;
  const uaPreset = normalizeUserAgentPreset(tun.user_agent_preset);

  const profileLabel = (p: RoutingProfile) =>
    p.source.type === "subscription"
      ? maskSensitive(p.Name, privacy, t.servers.hiddenSubscription)
      : sanitizeDisplayText(p.Name);

  const subLabel = (s: Subscription) =>
    maskSensitive(s.name, privacy, t.servers.hiddenSubscription);

  const handleToggleRawMode = async () => {
    if (!draft) return;
    if (!rawMode) {
      setJsonText(JSON.stringify(stripMetaForExport(draft), null, 2));
      setJsonError(null);
      setRawMode(true);
      return;
    }
    if (!jsonText.trim()) {
      setJsonError(t.routingTab.emptyJsonError);
      pushToast("warn", t.routingTab.fixJsonBeforeVisual);
      return;
    }
    try {
      const validated = await api.validateRoutingJson(jsonText);
      const merged: RoutingProfile = {
        ...validated,
        id: draft.id,
        source: draft.source,
        geoip_updated_at: draft.geoip_updated_at,
        geosite_updated_at: draft.geosite_updated_at,
      };
      setDraft(merged);
      setJsonText(JSON.stringify(stripMetaForExport(merged), null, 2));
      setJsonError(null);
      setRawMode(false);
    } catch (e) {
      setJsonError(String(e));
      pushToast("warn", t.routingTab.fixJsonBeforeVisual);
    }
  };

  const commitCustomUa = () => {
    const clean = sanitizeSingleLineHeader(uaDraft);
    setUaDraft(clean);
    if (clean !== tun.custom_user_agent) {
      void updateSettings({ tunnel: { custom_user_agent: clean } }, true);
    }
  };

  const updateDraft = (updater: (prev: RoutingProfile) => RoutingProfile) => {
    setDraft((prev) => {
      if (!prev) return prev;
      const next = updater(prev);
      setJsonText(JSON.stringify(stripMetaForExport(next), null, 2));
      setDirty(true);
      return next;
    });
  };

  const handleSaveDraft = async () => {
    if (!draft) return;
    setSaving(true);
    try {
      const payload = rawMode ? jsonText : JSON.stringify(stripMetaForExport(draft), null, 2);
      const saved = await api.saveRoutingProfile(payload, draft.id);
      setDraft(structuredClone(saved));
      setJsonText(JSON.stringify(stripMetaForExport(saved), null, 2));
      setJsonError(null);
      setDirty(false);
    } catch (e) {
      pushToast("error", String(e));
    } finally {
      setSaving(false);
    }
  };

  const handleDiscard = () => {
    if (!sourceProfile) return;
    setDraft(structuredClone(sourceProfile));
    setJsonText(JSON.stringify(stripMetaForExport(sourceProfile), null, 2));
    setJsonError(null);
    setDirty(false);
  };

  const handleBack = () => {
    if (view.kind === "bucket") setView({ kind: "rules", id: view.id });
    else if (view.kind === "rules") setView({ kind: "profile", id: view.id });
    else if (view.kind === "profile") setView({ kind: "list" });
  };

  const handleCreateProfile = async () => {
    const cleanTitle = addTitle.trim().slice(0, 127);
    if (!cleanTitle) return;
    setAddBusy(true);
    try {
      const newObj = {
        Name: cleanTitle,
        GlobalProxy: "true",
        RouteOrder: ["block", "direct", "proxy"],
        DomainStrategy: "IPIfNonMatch",
        EnableFakeDNS: "false",
        RemoteDNSType: "DoH",
        RemoteDNSDomain: "https://cloudflare-dns.com/dns-query",
        RemoteDNSIP: "1.1.1.1",
        DomesticDNSType: "Local",
        DomesticDNSDomain: "",
        DomesticDNSIP: "",
        Geoipurl: DEFAULT_GEOIP_URL,
        Geositeurl: DEFAULT_GEOSITE_URL,
        DnsHosts: {},
        DirectSites: [],
        DirectIp: ["geoip:private"],
        ProxySites: [],
        ProxyIp: [],
        BlockSites: [],
        BlockIp: [],
      };
      const created = await api.saveRoutingProfile(JSON.stringify(newObj), null, addSubId);
      setAddStep(null);
      setAddTitle("");
      setAddSubId(null);
      setView({ kind: "profile", id: created.id });
    } catch (e) {
      pushToast("error", String(e));
    } finally {
      setAddBusy(false);
    }
  };

  const handleImportClipboard = async () => {
    setMenuOpen(false);
    const clipRes = await readTextSafe();
    if (!clipRes.ok) {
      pushToast("error", clipRes.error);
      return;
    }
    const clip = clipRes.text.trim();
    if (!clip) {
      pushToast("warn", t.routingTab.clipboardEmpty);
      return;
    }
    try {
      const created = await api.importRoutingProfile(clip, null);
      setView({ kind: "profile", id: created.id });
    } catch (e) {
      pushToast("error", String(e));
    }
  };

  const handleImportSubmit = async () => {
    if (!importText.trim()) return;
    setImportBusy(true);
    try {
      const subId = importSubId === "__server_list__" ? null : importSubId;
      const created = await api.importRoutingProfile(importText.trim(), subId);
      setImportOpen(false);
      setImportText("");
      setView({ kind: "profile", id: created.id });
    } catch (e) {
      pushToast("error", String(e));
    } finally {
      setImportBusy(false);
    }
  };

  const handleDownloadGeo = async (kind: "geoip" | "geosite") => {
    if (!draft) return;
    const rawUrl = (kind === "geoip" ? draft.Geoipurl : draft.Geositeurl).trim();
    const targetUrl = rawUrl || (kind === "geoip" ? DEFAULT_GEOIP_URL : DEFAULT_GEOSITE_URL);
    if (!isValidHttpUrl(targetUrl, { httpsOnly: true })) {
      pushToast("error", t.routingTab.invalidGeoUrl);
      return;
    }
    setDownloadingGeo(kind);
    pushToast("info", t.routingTab.downloadingGeo);
    try {
      const ts = await api.downloadGeoAsset(kind, targetUrl, draft.id);
      setDraft((d) =>
        d
          ? kind === "geoip"
            ? { ...d, Geoipurl: targetUrl, geoip_updated_at: ts }
            : { ...d, Geositeurl: targetUrl, geosite_updated_at: ts }
          : d,
      );
    } catch (e) {
      pushToast("error", String(e));
    } finally {
      setDownloadingGeo(null);
    }
  };

  const activeBucketLabel = (b: BucketKey) =>
    b === "proxy"
      ? t.routingTab.bucketProxy
      : b === "direct"
        ? t.routingTab.bucketDirect
        : t.routingTab.bucketBlock;

  return (
    <div className="flex h-full min-h-0 flex-1 flex-col gap-3">
      {/* Top Breadcrumb + Controls Header */}
      <div className="flex shrink-0 flex-wrap items-center justify-between gap-2">
        <div className="flex min-w-0 items-center gap-1.5 text-[0.875rem]">
          {view.kind !== "list" && subTab === "rules" && (
            <button
              type="button"
              onClick={handleBack}
              aria-label={t.common.back}
              className="hit-target flex h-9 w-9 shrink-0 items-center justify-center rounded-full text-ink-2 hover:bg-surface-hover hover:text-ink"
            >
              <ArrowLeft className="h-4 w-4" />
            </button>
          )}
          <button
            type="button"
            onClick={() => {
              setSubTab("rules");
              setView({ kind: "list" });
            }}
            className={`m3-title-large transition-colors ${
              view.kind === "list" && subTab === "rules"
                ? "text-ink"
                : "text-ink-2 hover:text-ink"
            }`}
          >
            {t.routingTab.title}
          </button>
          {subTab === "rules" && draft && view.kind !== "list" && (
            <>
              <ChevronRight className="h-4 w-4 shrink-0 text-ink-3" />
              <button
                type="button"
                onClick={() => setView({ kind: "profile", id: draft.id })}
                className={`max-w-[12rem] truncate font-semibold transition-colors ${
                  view.kind === "profile" ? "text-ink" : "text-ink-2 hover:text-ink"
                }`}
              >
                {profileLabel(draft)}
              </button>
            </>
          )}
          {subTab === "rules" && draft && (view.kind === "rules" || view.kind === "bucket") && (
            <>
              <ChevronRight className="h-4 w-4 shrink-0 text-ink-3" />
              <button
                type="button"
                onClick={() => setView({ kind: "rules", id: draft.id })}
                className={`shrink-0 font-semibold transition-colors ${
                  view.kind === "rules" ? "text-ink" : "text-ink-2 hover:text-ink"
                }`}
              >
                {t.routingTab.editRules}
              </button>
            </>
          )}
          {subTab === "rules" && view.kind === "bucket" && (
            <>
              <ChevronRight className="h-4 w-4 shrink-0 text-ink-3" />
              <span className="shrink-0 font-semibold text-accent">
                {activeBucketLabel(view.bucket)}
              </span>
            </>
          )}
        </div>

        <div className="flex shrink-0 flex-wrap items-center gap-2">
          {view.kind === "list" && (
            <div className="m3-connected-group">
              <button
                type="button"
                onClick={() => setSubTab("rules")}
                className={`m3-connected-btn m3-connected-btn-pill h-9 px-3.5 text-[0.6875rem] font-medium ${
                  subTab === "rules" ? "m3-connected-btn-pill-active" : ""
                }`}
              >
                {subTab === "rules" && (
                  <motion.span
                    layoutId="routing-subtab-pill"
                    transition={tokens.spatialFast}
                    className="m3-connected-btn-thumb"
                  />
                )}
                <span className="relative z-10">{t.routingTab.tabRules}</span>
              </button>
              <button
                type="button"
                onClick={() => setSubTab("per_app")}
                className={`m3-connected-btn m3-connected-btn-pill h-9 px-3.5 text-[0.6875rem] font-medium ${
                  subTab === "per_app" ? "m3-connected-btn-pill-active" : ""
                }`}
              >
                {subTab === "per_app" && (
                  <motion.span
                    layoutId="routing-subtab-pill"
                    transition={tokens.spatialFast}
                    className="m3-connected-btn-thumb"
                  />
                )}
                <span className="relative z-10">{t.routingTab.tabPerApp}</span>
              </button>
            </div>
          )}

          {subTab === "rules" && view.kind === "list" && (
            <motion.button
              type="button"
              whileTap={{ scale: 0.95 }}
              aria-pressed={settings.routing_enabled}
              onClick={() => updateSettings({ routing_enabled: !settings.routing_enabled }, true)}
              className={`inline-flex h-9 items-center gap-2 rounded-full px-3.5 text-[0.6875rem] font-semibold transition-colors ${
                settings.routing_enabled
                  ? "badge-ok border"
                  : theme === "liquid-fluid"
                    ? "fluid-glass-pill fluid-glass-pill-hover text-ink-2 hover:text-ink"
                    : "border border-line bg-surface-subtle text-ink-2"
              }`}
            >
              <span
                className="h-2 w-2 rounded-full"
                style={{
                  backgroundColor: settings.routing_enabled
                    ? "var(--sem-green)"
                    : "var(--text-tertiary)",
                }}
              />
              {settings.routing_enabled
                ? t.settings.routing.enabled
                : t.settings.routing.bypassed}
            </motion.button>
          )}

          {subTab === "rules" && (
            <>
              <button
                ref={menuBtnRef}
                type="button"
                onClick={() => setMenuOpen((v) => !v)}
                title={t.routingTab.menuLabel}
                aria-label={t.routingTab.menuLabel}
                aria-haspopup="menu"
                aria-expanded={menuOpen}
                className="m3-icon-btn-tonal hit-target flex h-10 w-10 items-center justify-center rounded-full"
              >
                <MoreHorizontal className="h-4 w-4" />
              </button>
              <FloatingMenu
                open={menuOpen}
                anchorRef={menuBtnRef}
                onClose={() => setMenuOpen(false)}
                ariaLabel={t.routingTab.menuLabel}
                className="w-60"
              >
                {view.kind === "list" ? (
                  <>
                    <button
                      type="button"
                      role="menuitem"
                      onClick={() => {
                        setMenuOpen(false);
                        setAddSubId(null);
                        setAddTitle("");
                        setAddStep("pick");
                      }}
                      className="flex h-9 items-center gap-2.5 rounded-[0.625rem] px-2.5 text-[0.75rem] text-ink hover:bg-surface-hover"
                    >
                      <Plus className="h-4 w-4 text-ink-2" />
                      {t.routingTab.addProfile}
                    </button>
                    <button
                      type="button"
                      role="menuitem"
                      onClick={() => void handleImportClipboard()}
                      className="flex h-9 items-center gap-2.5 rounded-[0.625rem] px-2.5 text-[0.75rem] text-ink hover:bg-surface-hover"
                    >
                      <ClipboardPaste className="h-4 w-4 text-ink-2" />
                      {t.routingTab.importClipboard}
                    </button>
                    <button
                      type="button"
                      role="menuitem"
                      onClick={() => {
                        setMenuOpen(false);
                        setImportText("");
                        setImportSubId("__server_list__");
                        setImportOpen(true);
                      }}
                      className="flex h-9 items-center gap-2.5 rounded-[0.625rem] px-2.5 text-[0.75rem] text-ink hover:bg-surface-hover"
                    >
                      <Link2 className="h-4 w-4 text-ink-2" />
                      {t.routingTab.importLink}
                    </button>
                  </>
                ) : draft ? (
                  <>
                    {settings.active_routing_id !== draft.id && (
                      <button
                        type="button"
                        role="menuitem"
                        onClick={() => {
                          setMenuOpen(false);
                          void selectRoutingProfile(draft.id);
                        }}
                        className="flex h-9 items-center gap-2.5 rounded-[0.625rem] px-2.5 text-[0.75rem] text-ink hover:bg-surface-hover"
                      >
                        <Check className="h-4 w-4 text-[var(--sem-green)]" />
                        {t.routingTab.setActive}
                      </button>
                    )}
                    <button
                      type="button"
                      role="menuitem"
                      onClick={() => {
                        setMenuOpen(false);
                        void handleToggleRawMode();
                      }}
                      className="flex h-9 items-center gap-2.5 rounded-[0.625rem] px-2.5 text-[0.75rem] text-ink hover:bg-surface-hover"
                    >
                      <Code2 className="h-4 w-4 text-ink-2" />
                      {rawMode ? t.routingTab.visualMode : t.routingTab.rawJsonMode}
                    </button>
                    <button
                      type="button"
                      role="menuitem"
                      onClick={async () => {
                        setMenuOpen(false);
                        const res = await copyTextSafe(encodeHappLink(draft));
                        if (res.ok) pushToast("success", t.routingTab.happLinkCopied);
                        else pushToast("error", t.errors.clipboardWriteFailed);
                      }}
                      className="flex h-9 items-center gap-2.5 rounded-[0.625rem] px-2.5 text-[0.75rem] text-ink hover:bg-surface-hover"
                    >
                      <Link2 className="h-4 w-4 text-ink-2" />
                      {t.routingTab.copyHappLink}
                    </button>
                    <button
                      type="button"
                      role="menuitem"
                      onClick={async () => {
                        setMenuOpen(false);
                        const res = await copyTextSafe(JSON.stringify(stripMetaForExport(draft), null, 2));
                        if (res.ok) pushToast("success", t.routingTab.jsonCopied);
                        else pushToast("error", t.errors.clipboardWriteFailed);
                      }}
                      className="flex h-9 items-center gap-2.5 rounded-[0.625rem] px-2.5 text-[0.75rem] text-ink hover:bg-surface-hover"
                    >
                      <Copy className="h-4 w-4 text-ink-2" />
                      {t.routingTab.copyJson}
                    </button>
                    {draft.id !== "default" && (
                      <>
                        <div className="my-1 h-px bg-line-subtle" />
                        <button
                          type="button"
                          role="menuitem"
                          onClick={() => {
                            setMenuOpen(false);
                            setDeleteTarget(draft);
                          }}
                          className="flex h-9 items-center gap-2.5 rounded-[0.625rem] px-2.5 text-[0.75rem] text-[var(--sem-red-fg)] hover:bg-[var(--sem-red-soft)]"
                        >
                          <Trash2 className="h-4 w-4" />
                          {t.routingTab.deleteConfig}
                        </button>
                      </>
                    )}
                  </>
                ) : null}
              </FloatingMenu>
            </>
          )}
        </div>
      </div>

      {/* Main Scrollable Content */}
      <div className="flex min-h-0 flex-1 flex-col gap-4 overflow-y-auto pr-1 pb-2">
        {subTab === "per_app" ? (
          <motion.div
            key="per-app"
            initial={{ opacity: 0, y: 6 }}
            animate={{ opacity: 1, y: 0 }}
            transition={tokens.effectsFast}
            className="flex shrink-0 flex-col gap-4"
          >
            <PerAppSection />
          </motion.div>
        ) : view.kind === "list" ? (
          <motion.div
            key="list"
            initial={{ opacity: 0, x: -6 }}
            animate={{ opacity: 1, x: 0 }}
            transition={tokens.effectsFast}
            className="flex shrink-0 flex-col gap-4"
          >
              {/* Routing settings (User Agent) */}
              <section className="content-card flex shrink-0 flex-col gap-2.5 p-5">
                <span className="text-[0.75rem] font-semibold text-ink-2">
                  {t.routingTab.routingSettings}
                </span>
                <div className="flex flex-wrap items-center justify-between gap-3">
                  <span className="text-[0.8125rem] font-medium text-ink">
                    {t.routingTab.userAgent}
                  </span>
                  <PrismSelect<UserAgentPreset>
                    compact
                    value={uaPreset}
                    ariaLabel={t.routingTab.userAgent}
                    className="w-52 max-w-full"
                    onChange={(user_agent_preset) =>
                      updateSettings({ tunnel: { user_agent_preset } }, true)
                    }
                    options={getUserAgentPresetOptions(t.settings.tunnel)}
                  />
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
                    className="content-input h-9 px-3 font-mono text-[0.75rem]"
                  />
                )}
                <p className="text-[0.6875rem] text-ink-3">{t.routingTab.routingIntro}</p>
              </section>

              {/* Subscription-bound routing groups */}
              {groupedProfiles.subGroups.map(({ sub, items }) => (
                <section key={sub.id} className="flex shrink-0 flex-col gap-1.5">
                  <h3 className="m3-label-large px-1 text-ink-2">
                    {subLabel(sub)}
                  </h3>
                  <div className="m3-group-list">
                    {items.map((p) => (
                      <ProfileRow
                        key={p.id}
                        profile={p}
                        displayName={profileLabel(p)}
                        isActive={settings.active_routing_id === p.id}
                        onActivate={() => void selectRoutingProfile(p.id)}
                        onOpen={() => setView({ kind: "profile", id: p.id })}
                      />
                    ))}
                  </div>
                </section>
              ))}

              {/* Server List (Default + User profiles) */}
              <section className="flex shrink-0 flex-col gap-1.5">
                <h3 className="m3-label-large px-1 text-ink-2">
                  {t.routingTab.serverList}
                </h3>
                <div className="m3-group-list">
                  {groupedProfiles.serverList.map((p) => (
                    <ProfileRow
                      key={p.id}
                      profile={p}
                      displayName={profileLabel(p)}
                      isActive={settings.active_routing_id === p.id}
                      onActivate={() => void selectRoutingProfile(p.id)}
                      onOpen={() => setView({ kind: "profile", id: p.id })}
                    />
                  ))}
                </div>
              </section>
            </motion.div>
          ) : view.kind === "profile" && draft ? (
            <motion.div
              key={`profile-${draft.id}-${rawMode ? "raw" : "visual"}`}
              initial={{ opacity: 0, x: 8 }}
              animate={{ opacity: 1, x: 0 }}
              transition={tokens.effectsFast}
              className="flex shrink-0 flex-col gap-4"
            >
              {rawMode ? (
                <section className="content-card flex shrink-0 flex-col gap-3 p-5">
                  <div className="flex items-center justify-between gap-2">
                    <h3 className="text-[0.875rem] font-semibold text-ink">
                      {t.routingTab.rawJsonMode}
                    </h3>
                    <div className="flex items-center gap-2">
                      <button
                        type="button"
                        onClick={() => {
                          try {
                            setJsonText(JSON.stringify(JSON.parse(jsonText), null, 2));
                            setJsonError(null);
                          } catch (e) {
                            setJsonError(String(e));
                          }
                        }}
                        className="btn-secondary inline-flex h-9 items-center gap-1.5 rounded-full px-3.5 text-[0.6875rem] font-medium"
                      >
                        <Wand2 className="h-3.5 w-3.5" />
                        {t.settings.routing.format}
                      </button>
                      <button
                        type="button"
                        onClick={() => void handleToggleRawMode()}
                        className="btn-secondary h-9 rounded-full px-3.5 text-[0.6875rem] font-medium"
                      >
                        {t.routingTab.visualMode}
                      </button>
                    </div>
                  </div>
                  <textarea
                    value={jsonText}
                    onChange={(e) => {
                      setJsonText(e.target.value);
                      setDirty(true);
                    }}
                    spellCheck={false}
                    className="content-input selectable h-[24rem] w-full resize-y p-3.5 font-mono text-[0.71875rem] leading-relaxed"
                  />
                  <div className="flex items-center gap-1.5 text-[0.6875rem]">
                    {jsonError ? (
                      <>
                        <AlertCircle className="h-4 w-4 shrink-0 text-[var(--sem-red)]" />
                        <span className="selectable break-words text-[var(--sem-red-fg)]">
                          {jsonError}
                        </span>
                      </>
                    ) : (
                      <>
                        <CheckCircle2 className="h-4 w-4 shrink-0 text-[var(--sem-green)]" />
                        <span className="text-[var(--sem-green-fg)]">
                          {t.settings.routing.validJson}
                        </span>
                      </>
                    )}
                  </div>
                </section>
              ) : (
                <>
                  {/* Title */}
                  <section className="content-card flex shrink-0 flex-wrap items-center justify-between gap-3 px-5 py-3.5">
                    <span className="text-[0.8125rem] font-medium text-ink">
                      {t.routingTab.titleField}
                    </span>
                    <div className="flex min-w-[14rem] flex-1 items-center justify-end gap-2 sm:max-w-[24rem]">
                      <input
                        value={
                          privacy && draft.source.type === "subscription"
                            ? t.servers.hiddenSubscription
                            : draft.Name
                        }
                        readOnly={privacy && draft.source.type === "subscription"}
                        maxLength={127}
                        onChange={(e) => updateDraft((d) => ({ ...d, Name: e.target.value }))}
                        className="content-input h-9 flex-1 px-3 text-right text-[0.8125rem] font-medium"
                      />
                      <span className="shrink-0 font-mono text-[0.6875rem] tabular-nums text-ink-3">
                        {draft.Name.length}/127
                      </span>
                    </div>
                  </section>

                  {/* Geo files: geoip & geosite */}
                  <div className="m3-group-list">
                    <GeoAssetRow
                      label={t.routingTab.geoipLabel}
                      url={draft.Geoipurl}
                      placeholder={DEFAULT_GEOIP_URL}
                      updatedAt={draft.geoip_updated_at ?? null}
                      busy={downloadingGeo === "geoip"}
                      privacy={privacy}
                      invalidHint={t.routingTab.invalidGeoUrl}
                      neverLabel={t.servers.never}
                      lastUpdatedLabel={t.routingTab.lastUpdated}
                      downloadLabel={t.routingTab.downloadGeo}
                      lang={lang}
                      onChange={(Geoipurl) => updateDraft((d) => ({ ...d, Geoipurl }))}
                      onDownload={() => void handleDownloadGeo("geoip")}
                    />
                    <GeoAssetRow
                      label={t.routingTab.geositeLabel}
                      url={draft.Geositeurl}
                      placeholder={DEFAULT_GEOSITE_URL}
                      updatedAt={draft.geosite_updated_at ?? null}
                      busy={downloadingGeo === "geosite"}
                      privacy={privacy}
                      invalidHint={t.routingTab.invalidGeoUrl}
                      neverLabel={t.servers.never}
                      lastUpdatedLabel={t.routingTab.lastUpdated}
                      downloadLabel={t.routingTab.downloadGeo}
                      lang={lang}
                      onChange={(Geositeurl) => updateDraft((d) => ({ ...d, Geositeurl }))}
                      onDownload={() => void handleDownloadGeo("geosite")}
                    />
                  </div>

                  {/* Custom -> Edit rules */}
                  <section className="flex shrink-0 flex-col gap-1.5">
                    <h3 className="px-1 text-[0.75rem] font-semibold text-ink-2">
                      {t.routingTab.customSection}
                    </h3>
                    <button
                      type="button"
                      onClick={() => setView({ kind: "rules", id: draft.id })}
                      className="content-card flex w-full items-center justify-between gap-3 px-5 py-3.5 text-left transition-colors hover:bg-surface-row-hover"
                    >
                      <div className="flex flex-wrap items-center gap-2">
                        <span className="text-[0.8125rem] font-semibold text-ink">
                          {t.routingTab.editRules}
                        </span>
                        <span className="badge-info rounded-full px-2 py-0.5 text-[0.6875rem] font-semibold">
                          {t.routingTab.bucketProxy}: {draft.ProxySites.length + draft.ProxyIp.length}
                        </span>
                        <span className="badge-ok rounded-full px-2 py-0.5 text-[0.6875rem] font-semibold">
                          {t.routingTab.bucketDirect}: {draft.DirectSites.length + draft.DirectIp.length}
                        </span>
                        <span className="badge-error rounded-full px-2 py-0.5 text-[0.6875rem] font-semibold">
                          {t.routingTab.bucketBlock}: {draft.BlockSites.length + draft.BlockIp.length}
                        </span>
                      </div>
                      <ChevronRight className="h-4 w-4 shrink-0 text-ink-3" />
                    </button>
                  </section>

                  {/* Domain settings */}
                  <section className="content-card flex shrink-0 flex-col gap-2 p-5">
                    <h3 className="text-[0.8125rem] font-semibold text-ink-2">
                      {t.routingTab.domainSettings}
                    </h3>
                    <PrismSwitchRow
                      className="px-1"
                      label={t.routingTab.enableFakeDns}
                      hint={t.routingTab.enableFakeDnsHint}
                      checked={isTruthyFlag(draft.EnableFakeDNS)}
                      onChange={(checked) =>
                        updateDraft((d) => ({ ...d, EnableFakeDNS: checked ? "true" : "false" }))
                      }
                    />
                    <div className="flex flex-wrap items-center justify-between gap-3 border-t border-line-subtle pt-3">
                      <span className="text-[0.8125rem] font-medium text-ink">
                        {t.routingTab.domainStrategy}
                      </span>
                      <PrismSelect
                        compact
                        value={draft.DomainStrategy || "IPIfNonMatch"}
                        ariaLabel={t.routingTab.domainStrategy}
                        className="w-48"
                        onChange={(DomainStrategy) => updateDraft((d) => ({ ...d, DomainStrategy }))}
                        options={DOMAIN_STRATEGIES.map((s) => ({ value: s, label: s }))}
                      />
                    </div>
                  </section>

                  {/* Remote DNS */}
                  <section className="content-card flex shrink-0 flex-col gap-3 p-5">
                    <h3 className="text-[0.8125rem] font-semibold text-ink-2">
                      {t.routingTab.remoteDns}
                    </h3>
                    <DnsConfigRows
                      typeLabel={t.routingTab.remoteDnsType}
                      urlLabel={t.routingTab.dnsUrl}
                      ipLabel={t.routingTab.dnsIp}
                      typeValue={draft.RemoteDNSType || "DoH"}
                      domainValue={draft.RemoteDNSDomain}
                      ipValue={draft.RemoteDNSIP}
                      urlPlaceholder="https://cloudflare-dns.com/dns-query"
                      ipPlaceholder="1.1.1.1"
                      onTypeChange={(RemoteDNSType) => updateDraft((d) => ({ ...d, RemoteDNSType }))}
                      onDomainChange={(RemoteDNSDomain) =>
                        updateDraft((d) => ({ ...d, RemoteDNSDomain }))
                      }
                      onIpChange={(RemoteDNSIP) => updateDraft((d) => ({ ...d, RemoteDNSIP }))}
                    />
                  </section>

                  {/* Domestic DNS */}
                  <section className="content-card flex shrink-0 flex-col gap-3 p-5">
                    <h3 className="text-[0.8125rem] font-semibold text-ink-2">
                      {t.routingTab.domesticDns}
                    </h3>
                    <DnsConfigRows
                      typeLabel={t.routingTab.domesticDnsType}
                      urlLabel={t.routingTab.dnsUrl}
                      ipLabel={t.routingTab.dnsIp}
                      typeValue={draft.DomesticDNSType || "Local"}
                      domainValue={draft.DomesticDNSDomain}
                      ipValue={draft.DomesticDNSIP}
                      urlPlaceholder="https://dns.google/dns-query"
                      ipPlaceholder="8.8.8.8"
                      onTypeChange={(DomesticDNSType) =>
                        updateDraft((d) => ({ ...d, DomesticDNSType }))
                      }
                      onDomainChange={(DomesticDNSDomain) =>
                        updateDraft((d) => ({ ...d, DomesticDNSDomain }))
                      }
                      onIpChange={(DomesticDNSIP) => updateDraft((d) => ({ ...d, DomesticDNSIP }))}
                    />
                  </section>

                  {/* DNS Hosts */}
                  <DnsHostsCard
                    hosts={draft.DnsHosts}
                    onChange={(DnsHosts) => updateDraft((d) => ({ ...d, DnsHosts }))}
                  />

                  {/* Delete configuration */}
                  {draft.id !== "default" && (
                    <button
                      type="button"
                      onClick={() => setDeleteTarget(draft)}
                      className="content-card flex w-full items-center justify-between px-5 py-3.5 text-left text-[0.8125rem] font-semibold text-[var(--sem-red-fg)] transition-colors hover:bg-[var(--sem-red-soft)]"
                    >
                      <span>{t.routingTab.deleteConfig}</span>
                      <ChevronRight className="h-4 w-4 opacity-70" />
                    </button>
                  )}
                </>
              )}
            </motion.div>
          ) : view.kind === "rules" && draft ? (
            <motion.div
              key={`rules-${draft.id}`}
              initial={{ opacity: 0, x: 8 }}
              animate={{ opacity: 1, x: 0 }}
              transition={tokens.effectsFast}
              className="flex shrink-0 flex-col gap-4"
            >
              {/* Proxy settings -> Global proxy */}
              <section className="content-card flex shrink-0 flex-col gap-2 p-5">
                <h3 className="text-[0.8125rem] font-semibold text-ink-2">
                  {t.routingTab.proxySettings}
                </h3>
                <PrismSwitchRow
                  className="px-1"
                  label={t.routingTab.globalProxyLabel}
                  hint={t.routingTab.globalProxyHint}
                  checked={isTruthyFlag(draft.GlobalProxy)}
                  onChange={(checked) =>
                    updateDraft((d) => ({ ...d, GlobalProxy: checked ? "true" : "false" }))
                  }
                />
              </section>

              {/* Routing Order */}
              <section className="content-card flex shrink-0 flex-wrap items-center justify-between gap-3 p-5">
                <div>
                  <h3 className="text-[0.8125rem] font-semibold text-ink-2">
                    {t.routingTab.routingOrder}
                  </h3>
                  <p className="mt-0.5 text-[0.75rem] text-ink">{t.routingTab.ruleOrder}</p>
                </div>
                <PrismSelect
                  compact
                  value={orderKeyFromArray(draft.RouteOrder)}
                  ariaLabel={t.routingTab.ruleOrder}
                  className="w-56"
                  onChange={(key) => updateDraft((d) => ({ ...d, RouteOrder: key.split("-") }))}
                  options={ROUTE_ORDER_PRESETS.map((k) => ({
                    value: k,
                    label: formatOrderLabel(k, {
                      block: t.routingTab.bucketBlock,
                      proxy: t.routingTab.bucketProxy,
                      direct: t.routingTab.bucketDirect,
                    }),
                  }))}
                />
              </section>

              {/* Routing settings: Proxy / Direct / Block */}
              <section className="flex shrink-0 flex-col gap-1.5">
                <h3 className="px-1 text-[0.8125rem] font-semibold text-ink-2">
                  {t.routingTab.routingSettings}
                </h3>
                <div className="m3-group-list">
                  {(["proxy", "direct", "block"] as BucketKey[]).map((bucket) => {
                    const domCount =
                      bucket === "proxy"
                        ? draft.ProxySites.length
                        : bucket === "direct"
                          ? draft.DirectSites.length
                          : draft.BlockSites.length;
                    const ipCount =
                      bucket === "proxy"
                        ? draft.ProxyIp.length
                        : bucket === "direct"
                          ? draft.DirectIp.length
                          : draft.BlockIp.length;
                    const badgeCls =
                      bucket === "proxy"
                        ? "badge-info"
                        : bucket === "direct"
                          ? "badge-ok"
                          : "badge-error";
                    return (
                      <button
                        type="button"
                        key={bucket}
                        onClick={() => setView({ kind: "bucket", id: draft.id, bucket })}
                        className="m3-group-item flex w-full items-center justify-between gap-3 px-4 py-3.5 text-left"
                      >
                        <div className="flex min-w-0 flex-col gap-0.5">
                          <div className="flex items-center gap-2">
                            <span className="text-[0.875rem] font-semibold text-ink">
                              {activeBucketLabel(bucket)}
                            </span>
                            <span className={`${badgeCls} rounded-full px-2 py-0.5 text-[0.6875rem] font-semibold tabular-nums`}>
                              {domCount + ipCount}
                            </span>
                          </div>
                          <span className="text-[0.6875rem] text-ink-3">
                            {bucket === "proxy"
                              ? t.routingTab.bucketProxyDesc
                              : bucket === "direct"
                                ? t.routingTab.bucketDirectDesc
                                : t.routingTab.bucketBlockDesc}
                          </span>
                        </div>
                        <ChevronRight className="h-4 w-4 shrink-0 text-ink-3" />
                      </button>
                    );
                  })}
                </div>
              </section>
            </motion.div>
          ) : view.kind === "bucket" && draft ? (
            <motion.div
              key={`bucket-${draft.id}-${view.bucket}`}
              initial={{ opacity: 0, x: 8 }}
              animate={{ opacity: 1, x: 0 }}
              transition={tokens.effectsFast}
              className="flex shrink-0 flex-col gap-4"
            >
              <BucketRuleEditor
                bucket={view.bucket}
                domains={
                  view.bucket === "proxy"
                    ? draft.ProxySites
                    : view.bucket === "direct"
                      ? draft.DirectSites
                      : draft.BlockSites
                }
                ips={
                  view.bucket === "proxy"
                    ? draft.ProxyIp
                    : view.bucket === "direct"
                      ? draft.DirectIp
                      : draft.BlockIp
                }
                onDomainsChange={(next) =>
                  updateDraft((d) =>
                    view.bucket === "proxy"
                      ? { ...d, ProxySites: next }
                      : view.bucket === "direct"
                        ? { ...d, DirectSites: next }
                        : { ...d, BlockSites: next },
                  )
                }
                onIpsChange={(next) =>
                  updateDraft((d) =>
                    view.bucket === "proxy"
                      ? { ...d, ProxyIp: next }
                      : view.bucket === "direct"
                        ? { ...d, DirectIp: next }
                        : { ...d, BlockIp: next },
                  )
                }
              />
            </motion.div>
          ) : null}
      </div>

      {/* Dirty Save Bar */}
      <AnimatePresence>
        {subTab === "rules" && dirty && draft && view.kind !== "list" && (
          <motion.div
            initial={{ opacity: 0, y: 12 }}
            animate={{ opacity: 1, y: 0 }}
            exit={{ opacity: 0, y: 12 }}
            transition={tokens.spatialFast}
            className="prism-surface-floating flex shrink-0 flex-wrap items-center justify-between gap-2 rounded-card px-4 py-2.5"
          >
            <span className="text-[0.75rem] font-medium text-ink-2">
              {t.routingTab.unsavedHint}
            </span>
            <div className="flex items-center gap-2">
              <button
                type="button"
                onClick={handleDiscard}
                className="btn-text h-10 rounded-full px-4 text-[0.8125rem] font-semibold"
              >
                {t.routingTab.discard}
              </button>
              <button
                type="button"
                disabled={saving || (rawMode && (!jsonText.trim() || Boolean(jsonError)))}
                onClick={() => void handleSaveDraft()}
                className="btn-filled-primary inline-flex h-10 items-center gap-2 rounded-full px-5 text-[0.8125rem] font-semibold"
              >
                {saving ? <ExpressiveLoader size={14} /> : <Save className="h-3.5 w-3.5" />}
                {t.routingTab.saveChanges}
              </button>
            </div>
          </motion.div>
        )}
      </AnimatePresence>

      {/* 2-Step Add Routing Profile Modal (Happ Screenshots 4 & 5) */}
      <AddProfileModal
        step={addStep}
        subscriptions={subscriptions}
        selectedSubId={addSubId}
        title={addTitle}
        busy={addBusy}
        subLabel={subLabel}
        onClose={() => setAddStep(null)}
        onPickSub={(subId) => {
          setAddSubId(subId);
          setAddStep("title");
        }}
        onTitleChange={setAddTitle}
        onBack={() => setAddStep("pick")}
        onCreate={() => void handleCreateProfile()}
      />

      {/* Import from Link / JSON Modal */}
      <ImportProfileModal
        open={importOpen}
        text={importText}
        targetSubId={importSubId}
        subscriptions={subscriptions}
        busy={importBusy}
        subLabel={subLabel}
        onClose={() => setImportOpen(false)}
        onTextChange={setImportText}
        onTargetChange={setImportSubId}
        onSubmit={() => void handleImportSubmit()}
      />

      {/* Delete Confirmation */}
      <ConfirmDialog
        open={Boolean(deleteTarget)}
        danger
        title={t.settings.routing.deleteProfileConfirmTitle}
        description={t.settings.routing.deleteProfileConfirmDesc.replace(
          "{name}",
          deleteTarget ? profileLabel(deleteTarget) : "",
        )}
        confirmLabel={t.settings.routing.delete}
        cancelLabel={t.addModal.cancel}
        onCancel={() => setDeleteTarget(null)}
        onConfirm={async () => {
          const target = deleteTarget;
          setDeleteTarget(null);
          if (!target) return;
          try {
            await api.deleteRoutingProfile(target.id);
            setView({ kind: "list" });
          } catch (e) {
            pushToast("error", String(e));
          }
        }}
      />
    </div>
  );
}

// ───────────────────────────── Sub-components ─────────────────────────────

function ProfileRow({
  profile,
  displayName,
  isActive,
  onActivate,
  onOpen,
}: {
  profile: RoutingProfile;
  displayName: string;
  isActive: boolean;
  onActivate: () => void;
  onOpen: () => void;
}) {
  const { t } = useI18n();
  const rules = countProfileRules(profile);
  const global = isTruthyFlag(profile.GlobalProxy);

  return (
    <div
      className={`m3-group-item flex items-center justify-between gap-3 px-4 py-3 ${
        isActive ? "m3-group-item-selected" : ""
      }`}
    >
      <button
        type="button"
        onClick={onActivate}
        aria-label={`${t.routingTab.setActive}: ${displayName}`}
        aria-pressed={isActive}
        className={`flex h-6 w-6 shrink-0 items-center justify-center rounded-full border transition-colors ${
          isActive
            ? "border-transparent bg-accent text-[var(--on-accent)]"
            : "border-[var(--outline)] bg-transparent text-transparent hover:border-accent"
        }`}
      >
        <Check className="h-3.5 w-3.5" strokeWidth={2.6} />
      </button>

      <button
        type="button"
        onClick={onOpen}
        className="flex min-w-0 flex-1 items-center justify-between gap-3 text-left"
      >
        <div className="min-w-0 flex-1">
          <div className="flex flex-wrap items-center gap-2">
            <span className="truncate text-[0.875rem] font-semibold text-ink">{displayName}</span>
            {isActive && (
              <span className="badge-ok shrink-0 rounded-full px-2 py-0.5 text-[0.6875rem] font-semibold">
                {t.routingTab.activeBadge}
              </span>
            )}
          </div>
          <div className="mt-0.5 flex flex-wrap items-center gap-2 text-[0.6875rem] text-ink-3">
            <span>
              {global ? t.routingTab.globalProxyLabel : t.routingTab.directOnlyLabel}
            </span>
            <span>·</span>
            <span className="tabular-nums">
              {t.routingTab.rulesCount.replace("{count}", String(rules))}
            </span>
            {isTruthyFlag(profile.EnableFakeDNS) && (
              <>
                <span>·</span>
                <span className="font-mono text-accent">FakeDNS</span>
              </>
            )}
          </div>
        </div>
        <ChevronRight className="h-4 w-4 shrink-0 text-ink-3" />
      </button>
    </div>
  );
}

function GeoAssetRow({
  label,
  url,
  placeholder,
  updatedAt,
  busy,
  privacy,
  invalidHint,
  neverLabel,
  lastUpdatedLabel,
  downloadLabel,
  lang,
  onChange,
  onDownload,
}: {
  label: string;
  url: string;
  placeholder: string;
  updatedAt: number | null;
  busy: boolean;
  privacy: boolean;
  invalidHint: string;
  neverLabel: string;
  lastUpdatedLabel: string;
  downloadLabel: string;
  lang: "en" | "ru";
  onChange: (v: string) => void;
  onDownload: () => void;
}) {
  const trimmed = url.trim();
  const isInvalid = !privacy && trimmed.length > 0 && !isValidHttpUrl(trimmed, { httpsOnly: true });
  return (
    <div className="m3-group-item flex flex-wrap items-center justify-between gap-3 px-4 py-3">
      <div className="flex min-w-[14rem] flex-1 flex-col gap-1">
        <span className="text-[0.8125rem] font-semibold text-ink">{label}</span>
        <input
          value={privacy && trimmed ? "••••••" : url}
          readOnly={privacy}
          onChange={(e) => onChange(e.target.value)}
          placeholder={placeholder}
          aria-label={label}
          aria-invalid={isInvalid}
          className={`content-input h-8 w-full px-2.5 font-mono text-[0.6875rem] placeholder:text-ink-3 ${
            isInvalid ? "!border-[var(--sem-red-fg)]" : ""
          }`}
        />
        {isInvalid && (
          <span className="text-[0.6875rem] text-[var(--sem-red-fg)]">{invalidHint}</span>
        )}
        <span className="text-[0.6875rem] tabular-nums text-ink-3">
          {lastUpdatedLabel}: {formatRelativeTime(updatedAt, neverLabel, lang)}
        </span>
      </div>
      <button
        type="button"
        disabled={busy || isInvalid}
        onClick={onDownload}
        title={downloadLabel}
        aria-label={`${downloadLabel}: ${label}`}
        className="btn-secondary hit-target flex h-10 w-10 shrink-0 items-center justify-center rounded-full disabled:opacity-50"
      >
        {busy ? <ExpressiveLoader size={16} /> : <RefreshCw className="h-4 w-4" />}
      </button>
    </div>
  );
}

function DnsConfigRows({
  typeLabel,
  urlLabel,
  ipLabel,
  typeValue,
  domainValue,
  ipValue,
  urlPlaceholder,
  ipPlaceholder,
  onTypeChange,
  onDomainChange,
  onIpChange,
}: {
  typeLabel: string;
  urlLabel: string;
  ipLabel: string;
  typeValue: string;
  domainValue: string;
  ipValue: string;
  urlPlaceholder: string;
  ipPlaceholder: string;
  onTypeChange: (v: string) => void;
  onDomainChange: (v: string) => void;
  onIpChange: (v: string) => void;
}) {
  const showFields = typeValue.toLowerCase() !== "local";
  return (
    <div className="flex flex-col gap-2.5">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <span className="text-[0.8125rem] font-medium text-ink">{typeLabel}</span>
        <PrismSelect
          compact
          value={typeValue}
          ariaLabel={typeLabel}
          className="w-36"
          onChange={onTypeChange}
          options={DNS_TYPES.map((tp) => ({ value: tp, label: tp }))}
        />
      </div>
      {showFields && (
        <>
          <div className="flex flex-wrap items-center justify-between gap-3 border-t border-line-subtle pt-2.5">
            <span className="text-[0.8125rem] font-medium text-ink">{urlLabel}</span>
            <input
              value={domainValue}
              onChange={(e) => onDomainChange(e.target.value)}
              placeholder={urlPlaceholder}
              aria-label={urlLabel}
              className="content-input h-9 w-full px-3 font-mono text-[0.75rem] placeholder:text-ink-3 sm:w-72"
            />
          </div>
          <div className="flex flex-wrap items-center justify-between gap-3 border-t border-line-subtle pt-2.5">
            <span className="text-[0.8125rem] font-medium text-ink">{ipLabel}</span>
            <input
              value={ipValue}
              onChange={(e) => onIpChange(e.target.value)}
              placeholder={ipPlaceholder}
              aria-label={ipLabel}
              className="content-input h-9 w-full px-3 font-mono text-[0.75rem] tabular-nums placeholder:text-ink-3 sm:w-52"
            />
          </div>
        </>
      )}
    </div>
  );
}

function DnsHostsCard({
  hosts,
  onChange,
}: {
  hosts: Record<string, string>;
  onChange: (next: Record<string, string>) => void;
}) {
  const { t } = useI18n();
  const [dom, setDom] = useState("");
  const [ip, setIp] = useState("");
  const [err, setErr] = useState<string | null>(null);
  const entries = Object.entries(hosts);

  const add = () => {
    const d = dom.trim();
    const a = ip.trim();
    if (!d || !a) return;
    if (!isValidHostDomain(d) || !isValidIp(a)) {
      setErr(t.routingTab.invalidDnsHost);
      return;
    }
    setErr(null);
    onChange({ ...hosts, [d]: a });
    setDom("");
    setIp("");
  };

  return (
    <section className="content-card flex shrink-0 flex-col gap-3 p-5">
      <h3 className="text-[0.8125rem] font-semibold text-ink-2">{t.routingTab.dnsHosts}</h3>
      <div className="flex flex-wrap gap-2">
        <input
          value={dom}
          onChange={(e) => {
            setDom(e.target.value);
            if (err) setErr(null);
          }}
          placeholder={t.routingTab.dnsHostDomainPlaceholder}
          aria-label={t.routingTab.dnsHostDomainPlaceholder}
          className="content-input h-9 min-w-[10rem] flex-1 px-3 font-mono text-[0.75rem] placeholder:text-ink-3"
        />
        <input
          value={ip}
          onChange={(e) => {
            setIp(e.target.value);
            if (err) setErr(null);
          }}
          onKeyDown={(e) => e.key === "Enter" && add()}
          placeholder={t.routingTab.dnsHostIpPlaceholder}
          aria-label={t.routingTab.dnsHostIpPlaceholder}
          className="content-input h-9 w-40 px-3 font-mono text-[0.75rem] tabular-nums placeholder:text-ink-3"
        />
        <button
          type="button"
          onClick={add}
          disabled={!dom.trim() || !ip.trim()}
          className="btn-secondary inline-flex h-9 items-center gap-1.5 rounded-full px-4 text-[0.6875rem] font-medium"
        >
          <Plus className="h-3.5 w-3.5" />
          {t.addModal.add}
        </button>
      </div>
      {err && <span className="text-[0.6875rem] text-[var(--sem-red-fg)]">{err}</span>}
      {entries.length === 0 ? (
        <span className="text-[0.6875rem] text-ink-3">{t.routingTab.dnsHostsEmpty}</span>
      ) : (
        <div className="flex flex-wrap gap-1.5">
          {entries.map(([k, v]) => (
            <span
              key={k}
              className="inline-flex items-center gap-1.5 rounded-full border border-line bg-surface-subtle px-3 py-1 font-mono text-[0.6875rem] text-ink"
            >
              <span>{k}</span>
              <span className="text-ink-3">→</span>
              <span className="tabular-nums text-accent">{v}</span>
              <button
                type="button"
                aria-label={`${t.common.remove} ${k}`}
                onClick={() => {
                  const next = { ...hosts };
                  delete next[k];
                  onChange(next);
                }}
                className="text-ink-3 hover:text-[var(--sem-red-fg)]"
              >
                <X className="h-3 w-3" />
              </button>
            </span>
          ))}
        </div>
      )}
    </section>
  );
}

function BucketRuleEditor({
  bucket,
  domains,
  ips,
  onDomainsChange,
  onIpsChange,
}: {
  bucket: BucketKey;
  domains: string[];
  ips: string[];
  onDomainsChange: (next: string[]) => void;
  onIpsChange: (next: string[]) => void;
}) {
  const { t } = useI18n();
  const [prefix, setPrefix] = useState("domain:");
  const [domInput, setDomInput] = useState("");
  const [domError, setDomError] = useState<string | null>(null);
  const [ipInput, setIpInput] = useState("");
  const [ipError, setIpError] = useState<string | null>(null);
  const [filter, setFilter] = useState("");

  const q = filter.trim().toLowerCase();
  const filteredDomains = useMemo(
    () => (q ? domains.filter((d) => d.toLowerCase().includes(q)) : domains),
    [domains, q],
  );
  const filteredIps = useMemo(
    () => (q ? ips.filter((x) => x.toLowerCase().includes(q)) : ips),
    [ips, q],
  );

  const addDomains = () => {
    const parts = domInput
      .split(/[\n,;]+/)
      .map((s) => s.trim())
      .filter(Boolean);
    if (parts.length === 0) return;
    const next = [...domains];
    const added: string[] = [];
    for (const part of parts) {
      const hasKnownPrefix = /^(domain:|full:|keyword:|regexp:|geosite:)/i.test(part);
      const entry = hasKnownPrefix || prefix === "plain" ? part : `${prefix}${part}`;
      if (entry.toLowerCase().startsWith("regexp:")) {
        const pattern = entry.slice("regexp:".length);
        if (!isValidRegex(pattern)) {
          setDomError(t.routingTab.invalidRegexRule.replace("{pattern}", pattern));
          return;
        }
      }
      if (!next.includes(entry)) {
        next.push(entry);
        added.push(entry);
      }
    }
    setDomError(null);
    if (added.length > 0) onDomainsChange(next);
    setDomInput("");
  };

  const addIps = () => {
    const parts = ipInput
      .split(/[\n,;]+/)
      .map((s) => s.trim())
      .filter(Boolean);
    if (parts.length === 0) return;
    const next = [...ips];
    let changed = false;
    for (const part of parts) {
      if (!isValidIpOrCidrOrGeoip(part)) {
        setIpError(t.routingTab.invalidIpRule.replace("{value}", part));
        return;
      }
      if (!next.includes(part)) {
        next.push(part);
        changed = true;
      }
    }
    setIpError(null);
    if (changed) onIpsChange(next);
    setIpInput("");
  };

  return (
    <>
      <div className="relative">
        <Search className="pointer-events-none absolute left-4 top-1/2 h-4 w-4 -translate-y-1/2 text-ink-3" />
        <input
          value={filter}
          onChange={(e) => setFilter(e.target.value)}
          placeholder={t.routingTab.filterRules}
          aria-label={t.routingTab.filterRules}
          className="m3-search-bar h-10 w-full pl-10 pr-4 text-[0.8125rem] placeholder:text-ink-3"
        />
      </div>

      {/* Domains */}
      <section className="content-card flex shrink-0 flex-col gap-3 p-5">
        <div className="flex items-center justify-between gap-2">
          <h3 className="text-[0.875rem] font-semibold text-ink">{t.routingTab.domainsTitle}</h3>
          <span className="rounded-tag bg-surface-subtle px-2 py-0.5 font-mono text-[0.6875rem] tabular-nums text-ink-2">
            {domains.length}
          </span>
        </div>

        <div className="flex flex-wrap gap-2">
          <PrismSelect
            compact
            value={prefix}
            ariaLabel={t.routingTab.prefixLabel}
            className="w-36 shrink-0"
            onChange={setPrefix}
            options={[
              { value: "domain:", label: "domain:" },
              { value: "full:", label: "full:" },
              { value: "keyword:", label: "keyword:" },
              { value: "regexp:", label: "regexp:" },
              { value: "geosite:", label: "geosite:" },
              { value: "plain", label: t.routingTab.prefixPlain },
            ]}
          />
          <input
            value={domInput}
            onChange={(e) => {
              setDomInput(e.target.value);
              if (domError) setDomError(null);
            }}
            onKeyDown={(e) => e.key === "Enter" && addDomains()}
            placeholder={t.routingTab.domainInputPlaceholder}
            aria-label={t.routingTab.domainsTitle}
            aria-invalid={Boolean(domError)}
            className={`content-input h-9 min-w-[12rem] flex-1 px-3 font-mono text-[0.75rem] placeholder:text-ink-3 ${
              domError ? "!border-[var(--sem-red-fg)]" : ""
            }`}
          />
          <button
            type="button"
            onClick={addDomains}
            className="btn-tonal-primary inline-flex h-9 items-center gap-1.5 rounded-full px-4 text-[0.6875rem] font-semibold"
          >
            <Plus className="h-3.5 w-3.5" />
            {t.addModal.add}
          </button>
        </div>
        {domError && (
          <span className="text-[0.6875rem] text-[var(--sem-red-fg)]">{domError}</span>
        )}

        {DOMAIN_PRESETS[bucket].length > 0 && (
          <div className="flex flex-wrap items-center gap-1.5">
            <span className="text-[0.6875rem] text-ink-3">{t.routingTab.quickPresets}:</span>
            {DOMAIN_PRESETS[bucket].map((preset) => {
              const exists = domains.includes(preset);
              return (
                <button
                  type="button"
                  key={preset}
                  disabled={exists}
                  onClick={() => onDomainsChange([...domains, preset])}
                  className="btn-secondary h-7 rounded-full px-2.5 font-mono text-[0.6875rem] disabled:opacity-40"
                >
                  + {preset}
                </button>
              );
            })}
          </div>
        )}

        <div className="flex max-h-60 flex-wrap gap-1.5 overflow-y-auto pr-1">
          {filteredDomains.length === 0 ? (
            <span className="text-[0.6875rem] text-ink-3">{t.routingTab.domainsEmpty}</span>
          ) : (
            filteredDomains.map((d) => (
              <span
                key={d}
                className="inline-flex items-center gap-1.5 rounded-full border border-line bg-surface-subtle px-2.5 py-1 font-mono text-[0.6875rem] text-ink"
              >
                {d}
                <button
                  type="button"
                  onClick={() => onDomainsChange(domains.filter((x) => x !== d))}
                  aria-label={`${t.common.remove} ${d}`}
                  className="text-ink-3 hover:text-[var(--sem-red-fg)]"
                >
                  <X className="h-3 w-3" />
                </button>
              </span>
            ))
          )}
        </div>
      </section>

      {/* IPs / CIDRs */}
      <section className="content-card flex shrink-0 flex-col gap-3 p-5">
        <div className="flex items-center justify-between gap-2">
          <h3 className="text-[0.875rem] font-semibold text-ink">{t.routingTab.ipsTitle}</h3>
          <span className="rounded-tag bg-surface-subtle px-2 py-0.5 font-mono text-[0.6875rem] tabular-nums text-ink-2">
            {ips.length}
          </span>
        </div>

        <div className="flex flex-wrap gap-2">
          <input
            value={ipInput}
            onChange={(e) => {
              setIpInput(e.target.value);
              if (ipError) setIpError(null);
            }}
            onKeyDown={(e) => e.key === "Enter" && addIps()}
            placeholder={t.routingTab.ipInputPlaceholder}
            aria-label={t.routingTab.ipsTitle}
            aria-invalid={Boolean(ipError)}
            className={`content-input h-9 min-w-[12rem] flex-1 px-3 font-mono text-[0.75rem] placeholder:text-ink-3 ${
              ipError ? "!border-[var(--sem-red-fg)]" : ""
            }`}
          />
          <button
            type="button"
            onClick={addIps}
            className="btn-tonal-primary inline-flex h-9 items-center gap-1.5 rounded-full px-4 text-[0.6875rem] font-semibold"
          >
            <Plus className="h-3.5 w-3.5" />
            {t.addModal.add}
          </button>
        </div>
        {ipError && (
          <span className="text-[0.6875rem] text-[var(--sem-red-fg)]">{ipError}</span>
        )}

        {IP_PRESETS[bucket].length > 0 && (
          <div className="flex flex-wrap items-center gap-1.5">
            <span className="text-[0.6875rem] text-ink-3">{t.routingTab.quickPresets}:</span>
            {IP_PRESETS[bucket].map((preset) => {
              const exists = ips.includes(preset);
              return (
                <button
                  type="button"
                  key={preset}
                  disabled={exists}
                  onClick={() => onIpsChange([...ips, preset])}
                  className="btn-secondary h-7 rounded-full px-2.5 font-mono text-[0.6875rem] disabled:opacity-40"
                >
                  + {preset}
                </button>
              );
            })}
          </div>
        )}

        <div className="flex max-h-60 flex-wrap gap-1.5 overflow-y-auto pr-1">
          {filteredIps.length === 0 ? (
            <span className="text-[0.6875rem] text-ink-3">{t.routingTab.ipsEmpty}</span>
          ) : (
            filteredIps.map((x) => (
              <span
                key={x}
                className="inline-flex items-center gap-1.5 rounded-full border border-line bg-surface-subtle px-2.5 py-1 font-mono text-[0.6875rem] tabular-nums text-ink"
              >
                {x}
                <button
                  type="button"
                  onClick={() => onIpsChange(ips.filter((v) => v !== x))}
                  aria-label={`${t.common.remove} ${x}`}
                  className="text-ink-3 hover:text-[var(--sem-red-fg)]"
                >
                  <X className="h-3 w-3" />
                </button>
              </span>
            ))
          )}
        </div>
      </section>
    </>
  );
}

function PerAppSection() {
  const snapshot = usePrismStore((s) => s.snapshot);
  const updateSettings = usePrismStore((s) => s.updateSettings);
  const pushToast = usePrismStore((s) => s.pushToast);
  const { t } = useI18n();
  const theme = useAppTheme();
  const tokens = useMotionTokens();

  const [installedApps, setInstalledApps] = useState<InstalledApp[]>([]);
  const [appQuery, setAppQuery] = useState("");
  const [manualApp, setManualApp] = useState("");
  const [blockedDraft, setBlockedDraft] = useState("");
  const [appsLoaded, setAppsLoaded] = useState(false);

  if (!snapshot) return null;
  const { settings } = snapshot;
  const perApp = settings.per_app;

  const perAppModes: { id: PerAppMode; label: string }[] = [
    { id: "system_default", label: t.settings.routing.modeSystem },
    { id: "only_selected", label: t.settings.routing.modeOnly },
    { id: "bypass_selected", label: t.settings.routing.modeBypass },
  ];

  const loadApps = async () => {
    try {
      const list = await api.discoverInstalledApps();
      setInstalledApps(list);
      setAppsLoaded(true);
    } catch (e) {
      pushToast("error", String(e));
    }
  };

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

  const addBlockedApp = () => {
    const clean = blockedDraft.trim();
    if (!clean) return;
    if (!perApp.blocked_apps.includes(clean)) {
      updateSettings({ per_app: { ...perApp, blocked_apps: [...perApp.blocked_apps, clean] } }, true);
    }
    setBlockedDraft("");
  };

  const filteredApps = installedApps.filter(
    (a) =>
      a.name.toLowerCase().includes(appQuery.toLowerCase()) ||
      a.process.toLowerCase().includes(appQuery.toLowerCase()),
  );

  return (
    <>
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
                  type="button"
                  key={m.id}
                  onClick={() => updateSettings({ per_app: { ...perApp, mode: m.id } }, true)}
                  className={`m3-connected-btn m3-connected-btn-pill h-9 px-3.5 text-[0.6875rem] font-medium ${
                    active ? "m3-connected-btn-pill-active" : ""
                  }`}
                >
                  {active && (
                    <motion.span
                      layoutId="per-app-mode-pill"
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
                      type="button"
                      onClick={() => toggleApp(app)}
                      aria-label={t.settings.routing.removeAppAria.replace("{name}", app)}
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
                aria-label={t.settings.routing.appPlaceholder}
                className="content-input h-10 min-w-[15rem] flex-1 px-3 font-mono text-[0.75rem] placeholder:text-ink-3"
              />
              <button
                type="button"
                onClick={addManualApp}
                className="btn-secondary inline-flex h-10 items-center gap-1.5 rounded-full px-4 text-[0.6875rem] font-medium"
              >
                <Plus className="h-3.5 w-3.5" />
                {t.settings.routing.addApp}
              </button>
              <button
                type="button"
                onClick={loadApps}
                className="btn-tonal-primary inline-flex h-10 items-center gap-1.5 rounded-full px-4 text-[0.6875rem] font-semibold"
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
                  aria-label={t.settings.routing.filterApps}
                  className="content-input h-9 w-full max-w-[18rem] px-3 text-[0.75rem] placeholder:text-ink-3"
                />
                <div className="grid max-h-56 grid-cols-2 gap-1.5 overflow-y-auto pr-1 sm:grid-cols-3">
                  {filteredApps.slice(0, 90).map((app) => {
                    const selected = perApp.selected_apps.includes(app.process);
                    return (
                      <button
                        type="button"
                        key={app.process}
                        onClick={() => toggleApp(app.process)}
                        className={`flex flex-col items-start rounded-field border px-3 py-2 text-left transition-colors ${
                          selected
                            ? theme === "liquid-fluid"
                              ? "border-[var(--accent-2-border)] bg-accent-2-soft"
                              : "border-accent-border bg-accent-2-soft"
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

      <section className="content-card flex shrink-0 flex-col gap-3 p-5">
        <div>
          <h3 className="text-[0.875rem] font-semibold text-ink">{t.settings.tunnel.blocklistTitle}</h3>
          <p className="text-[0.6875rem] text-ink-2">{t.settings.tunnel.blocklistHint}</p>
        </div>
        <div className="flex gap-2">
          <input
            value={blockedDraft}
            onChange={(e) => setBlockedDraft(e.target.value)}
            onKeyDown={(e) => e.key === "Enter" && addBlockedApp()}
            placeholder={t.settings.tunnel.blocklistPlaceholder}
            aria-label={t.settings.tunnel.blocklistTitle}
            className="content-input h-10 flex-1 px-3 font-mono text-[0.75rem] placeholder:text-ink-3"
          />
          <button
            type="button"
            onClick={addBlockedApp}
            className="btn-secondary h-10 shrink-0 rounded-full px-4 text-[0.6875rem] font-medium"
          >
            {t.settings.tunnel.addBtn}
          </button>
        </div>
        <div className="flex flex-wrap gap-1.5">
          {perApp.blocked_apps.length === 0 ? (
            <span className="text-[0.6875rem] text-ink-3">{t.settings.tunnel.empty}</span>
          ) : (
            perApp.blocked_apps.map((item) => (
              <span
                key={item}
                className="inline-flex items-center gap-1.5 rounded-full border border-line bg-surface-subtle px-2.5 py-1 font-mono text-[0.6875rem] text-ink"
              >
                {item}
                <button
                  type="button"
                  onClick={() =>
                    updateSettings(
                      { per_app: { ...perApp, blocked_apps: perApp.blocked_apps.filter((x) => x !== item) } },
                      true,
                    )
                  }
                  aria-label={`${t.common.remove} ${item}`}
                  className="text-ink-3 hover:text-[var(--sem-red-fg)]"
                >
                  <X className="h-3 w-3" />
                </button>
              </span>
            ))
          )}
        </div>
      </section>
    </>
  );
}

function AddProfileModal({
  step,
  subscriptions,
  selectedSubId,
  title,
  busy,
  subLabel,
  onClose,
  onPickSub,
  onTitleChange,
  onBack,
  onCreate,
}: {
  step: "pick" | "title" | null;
  subscriptions: Subscription[];
  selectedSubId: string | null;
  title: string;
  busy: boolean;
  subLabel: (s: Subscription) => string;
  onClose: () => void;
  onPickSub: (subId: string | null) => void;
  onTitleChange: (val: string) => void;
  onBack: () => void;
  onCreate: () => void;
}) {
  const { t } = useI18n();
  const titleId = useId();
  const descId = useId();

  return (
    <ModalDialog
      open={Boolean(step)}
      onClose={onClose}
      ariaLabelledBy={titleId}
      ariaDescribedBy={descId}
      maxWidthClass="max-w-[26rem]"
      panelClassName="gap-4"
    >
      {step === "pick" ? (
        <>
          <div>
            <h2 id={titleId} className="text-[0.9375rem] font-semibold text-ink">
              {t.routingTab.chooseSubTitle}
            </h2>
            <p id={descId} className="mt-1 text-[0.6875rem] text-ink-2">
              {t.routingTab.chooseSubDesc}
            </p>
          </div>
          <div className="m3-group-list max-h-60 overflow-y-auto pr-1">
            <button
              type="button"
              onClick={() => onPickSub(null)}
              className="m3-group-item flex w-full items-center justify-between px-4 py-3 text-left text-[0.8125rem] font-medium text-ink"
            >
              <span>{t.routingTab.serverList}</span>
              <ChevronRight className="h-4 w-4 text-ink-3" />
            </button>
            {subscriptions.map((s) => (
              <button
                type="button"
                key={s.id}
                onClick={() => onPickSub(s.id)}
                className="m3-group-item flex w-full items-center justify-between px-4 py-3 text-left text-[0.8125rem] font-medium text-ink"
              >
                <span className="truncate">{subLabel(s)}</span>
                <ChevronRight className="h-4 w-4 shrink-0 text-ink-3" />
              </button>
            ))}
          </div>
          <div className="flex justify-end">
            <button
              type="button"
              onClick={onClose}
              className="btn-text h-10 rounded-full px-4 text-[0.8125rem] font-semibold"
            >
              {t.addModal.cancel}
            </button>
          </div>
        </>
      ) : (
        <form
          onSubmit={(e) => {
            e.preventDefault();
            onCreate();
          }}
          className="flex flex-col gap-4"
        >
          <div>
            <h2 id={titleId} className="m3-title-large text-ink">
              {t.routingTab.enterTitle}
            </h2>
            <p id={descId} className="mt-1 text-[0.75rem] text-ink-2">
              {selectedSubId
                ? subLabel(subscriptions.find((x) => x.id === selectedSubId) ?? subscriptions[0])
                : t.routingTab.serverList}
            </p>
          </div>
          <div className="flex flex-col gap-1">
            <input
              data-autofocus
              maxLength={127}
              value={title}
              onChange={(e) => onTitleChange(e.target.value)}
              placeholder={t.routingTab.titlePlaceholder}
              className="content-input h-11 px-3.5 text-[0.8125rem] placeholder:text-ink-3"
            />
            <span className="self-end font-mono text-[0.6875rem] tabular-nums text-ink-3">
              {title.length}/127
            </span>
          </div>
          <div className="flex items-center justify-between gap-2">
            <button
              type="button"
              onClick={onBack}
              className="btn-secondary h-10 rounded-full px-4 text-[0.8125rem] font-medium"
            >
              {t.common.back}
            </button>
            <div className="flex gap-2">
              <button
                type="button"
                onClick={onClose}
                className="btn-text h-10 rounded-full px-4 text-[0.8125rem] font-semibold"
              >
                {t.addModal.cancel}
              </button>
              <button
                type="submit"
                disabled={busy || !title.trim()}
                className="btn-filled-primary inline-flex h-10 items-center gap-2 rounded-full px-5 text-[0.8125rem] font-semibold"
              >
                {busy && <ExpressiveLoader size={14} />}
                {t.routingTab.create}
              </button>
            </div>
          </div>
        </form>
      )}
    </ModalDialog>
  );
}

function ImportProfileModal({
  open,
  text,
  targetSubId,
  subscriptions,
  busy,
  subLabel,
  onClose,
  onTextChange,
  onTargetChange,
  onSubmit,
}: {
  open: boolean;
  text: string;
  targetSubId: string;
  subscriptions: Subscription[];
  busy: boolean;
  subLabel: (s: Subscription) => string;
  onClose: () => void;
  onTextChange: (val: string) => void;
  onTargetChange: (val: string) => void;
  onSubmit: () => void;
}) {
  const { t } = useI18n();
  const titleId = useId();
  const descId = useId();
  const groupId = useId();

  return (
    <ModalDialog
      open={open}
      onClose={onClose}
      asForm
      onSubmit={(e) => {
        e.preventDefault();
        onSubmit();
      }}
      ariaLabelledBy={titleId}
      ariaDescribedBy={descId}
      maxWidthClass="max-w-[32rem]"
      panelClassName="gap-4"
    >
      <div>
        <h2 id={titleId} className="m3-title-large text-ink">
          {t.routingTab.importTitle}
        </h2>
        <p id={descId} className="mt-1 text-[0.75rem] text-ink-2">
          {t.routingTab.importDesc}
        </p>
      </div>

      <div className="flex flex-col gap-1.5">
        <label htmlFor={groupId} className="text-[0.6875rem] font-medium text-ink-2">
          {t.routingTab.targetGroup}
        </label>
        <PrismSelect
          id={groupId}
          value={targetSubId}
          onChange={onTargetChange}
          ariaLabel={t.routingTab.targetGroup}
          options={[
            { value: "__server_list__", label: t.routingTab.serverList },
            ...subscriptions.map((s) => ({ value: s.id, label: subLabel(s) })),
          ]}
        />
      </div>

      <textarea
        data-autofocus
        value={text}
        onChange={(e) => onTextChange(e.target.value)}
        spellCheck={false}
        placeholder={t.routingTab.importPlaceholder}
        className="content-input selectable h-36 w-full resize-none p-3 font-mono text-[0.75rem] placeholder:text-ink-3"
      />

      <div className="flex justify-end gap-2">
        <button
          type="button"
          onClick={onClose}
          className="btn-text h-10 rounded-full px-4 text-[0.8125rem] font-semibold"
        >
          {t.addModal.cancel}
        </button>
        <button
          type="submit"
          disabled={busy || !text.trim()}
          className="btn-filled-primary inline-flex h-10 items-center gap-2 rounded-full px-5 text-[0.8125rem] font-semibold"
        >
          {busy ? <ExpressiveLoader size={14} /> : <Download className="h-3.5 w-3.5" />}
          {t.routingTab.importBtn}
        </button>
      </div>
    </ModalDialog>
  );
}
