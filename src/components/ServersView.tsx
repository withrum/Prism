import { useEffect, useMemo, useState } from "react";
import { writeText } from "@tauri-apps/plugin-clipboard-manager";
import { AnimatePresence, motion } from "framer-motion";
import {
  Activity,
  AlertCircle,
  ArrowDown,
  ArrowUp,
  Check,
  ChevronDown,
  ChevronRight,
  ClipboardPaste,
  Copy,
  Download,
  FileCode2,
  Globe,
  Info,
  Lock,
  MoreHorizontal,
  Plus,
  RefreshCw,
  Search,
  Shield,
  Sparkles,
  Trash2,
  Wifi,
} from "lucide-react";
import { useI18n } from "../i18n";
import { formatBackendMessage } from "../lib/errors";
import {
  extractFlag,
  formatBytes,
  formatExpire,
  formatInterval,
  formatRelativeTime,
  formatSpeed,
  formatUptime,
  maskSensitive,
  pingTone,
  protocolTag,
} from "../lib/format";
import { usePrismStore } from "../store/usePrismStore";
import { useAppTheme, useMotionTokens } from "../lib/motion";
import type {
  CoreBackend,
  ServerNode,
  ServerSortField,
  SortDirection,
  Subscription,
  TransportMode,
} from "../types/prism";
import { ConnectHeroButton } from "./ui/ConnectHeroButton";
import { ExpressiveLoader, ExpressiveShapeBadge, WavyProgress } from "./ui/ExpressiveShape";

const CORES: { id: CoreBackend; label: string }[] = [
  { id: "sing-box", label: "Sing-box" },
  { id: "xray", label: "Xray TUN" },
  { id: "tun2proxy", label: "tun2proxy" },
];

export function ServersView() {
  const snapshot = usePrismStore((s) => s.snapshot);
  const currentTraffic = usePrismStore((s) => s.currentTraffic);
  const pingingIds = usePrismStore((s) => s.pingingIds);
  const isPingingAll = usePrismStore((s) => s.isPingingAll);
  const isConnecting = usePrismStore((s) => s.isConnecting);
  const collapsedSubs = usePrismStore((s) => s.collapsedSubs);
  const toggleSubCollapsed = usePrismStore((s) => s.toggleSubCollapsed);
  const setAllSubsCollapsed = usePrismStore((s) => s.setAllSubsCollapsed);
  const selectServer = usePrismStore((s) => s.selectServer);
  const deleteServer = usePrismStore((s) => s.deleteServer);
  const pingServer = usePrismStore((s) => s.pingServer);
  const pingAll = usePrismStore((s) => s.pingAll);
  const toggleConnect = usePrismStore((s) => s.toggleConnect);
  const updateSettings = usePrismStore((s) => s.updateSettings);
  const refreshSubscription = usePrismStore((s) => s.refreshSubscription);
  const deleteSubscription = usePrismStore((s) => s.deleteSubscription);
  const setSubscriptionSort = usePrismStore((s) => s.setSubscriptionSort);
  const setAddModalOpen = usePrismStore((s) => s.setAddModalOpen);
  const importFromClipboard = usePrismStore((s) => s.importFromClipboard);
  const openConfigPreview = usePrismStore((s) => s.openConfigPreview);
  const setActiveTab = usePrismStore((s) => s.setActiveTab);
  const downloadCore = usePrismStore((s) => s.downloadCore);
  const setupLinuxPrivileges = usePrismStore((s) => s.setupLinuxPrivileges);
  const isSettingUpPrivileges = usePrismStore((s) => s.isSettingUpPrivileges);
  const pushToast = usePrismStore((s) => s.pushToast);
  const { t } = useI18n();
  const theme = useAppTheme();
  const tokens = useMotionTokens();

  const [query, setQuery] = useState("");
  const [listMenuOpen, setListMenuOpen] = useState(false);
  const [subMenuId, setSubMenuId] = useState<string | null>(null);
  const [refreshingSubId, setRefreshingSubId] = useState<string | null>(null);
  const [modeMenuOpen, setModeMenuOpen] = useState(false);
  const [now, setNow] = useState(Date.now());

  const connectedAt = snapshot?.connection.connected_at ?? null;
  const isConnected = snapshot?.connection.status === "connected";

  useEffect(() => {
    if (!isConnected) return;
    const timer = setInterval(() => setNow(Date.now()), 1000);
    return () => clearInterval(timer);
  }, [isConnected]);

  if (!snapshot) return null;
  const { servers, subscriptions, settings, connection, cores, platform } = snapshot;
  const privacy = settings.privacy_mode;
  const sortField = settings.sort_field;
  const sortDir = settings.sort_direction;
  const pingDisplay = settings.ping.display_mode;

  const modes: { id: TransportMode; label: string; desc: string }[] = [
    { id: "tun_proxy", label: t.servers.modeMixed, desc: t.servers.modeMixedDesc },
    { id: "proxy_only", label: t.servers.modeProxy, desc: t.servers.modeProxyDesc },
    { id: "tun_only", label: t.servers.modeTun, desc: t.servers.modeTunDesc },
  ];

  const modeLabel = (m: TransportMode) =>
    m === "tun_proxy" ? t.servers.modeMixed : m === "proxy_only" ? t.servers.modeProxy : t.servers.modeTun;

  const sortLabel = (f: ServerSortField) =>
    f === "added"
      ? t.servers.sortAdded
      : f === "name"
        ? t.servers.sortName
        : f === "ping"
          ? t.servers.sortPing
          : t.servers.sortProtocol;

  const sortServers = (list: ServerNode[], field: ServerSortField, direction: SortDirection) => {
    const dir = direction === "asc" ? 1 : -1;
    return [...list].sort((a, b) => {
      switch (field) {
        case "name":
          return a.name.toLowerCase().localeCompare(b.name.toLowerCase()) * dir;
        case "ping": {
          const ap = a.ping_ms ?? Number.MAX_SAFE_INTEGER;
          const bp = b.ping_ms ?? Number.MAX_SAFE_INTEGER;
          return (ap - bp) * dir;
        }
        case "protocol":
          return protocolTag(a).localeCompare(protocolTag(b)) * dir;
        case "added":
        default:
          return (a.added_at - b.added_at) * dir;
      }
    });
  };

  const q = query.trim().toLowerCase();
  const matchSearch = (srv: ServerNode) =>
    !q ||
    srv.name.toLowerCase().includes(q) ||
    srv.address.toLowerCase().includes(q) ||
    protocolTag(srv).toLowerCase().includes(q);

  const grouped = useMemo(() => {
    const groups: { key: string; sub: Subscription | null; items: ServerNode[] }[] = subscriptions.map(
      (sub) => ({
        key: sub.id,
        sub,
        items: sortServers(
          servers.filter((s) => s.subscription_id === sub.id && matchSearch(s)),
          sub.sort_field ?? sortField,
          sub.sort_direction ?? sortDir,
        ),
      }),
    );
    const manual = sortServers(
      servers.filter((s) => s.subscription_id === null && matchSearch(s)),
      sortField,
      sortDir,
    );
    if (manual.length > 0) groups.push({ key: "manual", sub: null, items: manual });
    return groups;
  }, [servers, subscriptions, q, sortField, sortDir]);

  const activeServer = settings.smart_select
    ? [...servers].filter((s) => s.ping_ms !== null).sort((a, b) => (a.ping_ms ?? 9e9) - (b.ping_ms ?? 9e9))[0] ?? servers[0]
    : servers.find((s) => s.id === settings.active_server_id) ?? servers[0];

  const activeUsesXhttp =
    activeServer?.config.kind === "vless" || activeServer?.config.kind === "trojan"
      ? activeServer.config.transport.network === "xhttp"
      : false;
  const effectiveCorePreview: CoreBackend =
    settings.core_backend === "sing-box" &&
    (activeUsesXhttp || (Boolean(activeServer?.raw_json) && activeServer?.protocol !== "hysteria2"))
      ? "xray"
      : settings.core_backend;

  const selectedCoreInfo = cores.find((c) => c.backend === effectiveCorePreview);
  const connecting = connection.status === "connecting" || isConnecting;

  const connectedServer =
    isConnected && connection.server_id
      ? servers.find((s) => s.id === connection.server_id) ?? null
      : null;
  const targetPingServer = connectedServer ?? activeServer ?? null;
  const isTargetPinging = targetPingServer ? pingingIds.has(targetPingServer.id) : false;
  const pingTypeLabel =
    settings.ping.ping_type === "proxy_get"
      ? t.settings.ping.viaProxyGet
      : settings.ping.ping_type === "proxy_head"
        ? t.settings.ping.viaProxyHead
        : settings.ping.ping_type === "icmp"
          ? t.settings.ping.icmp
          : t.settings.ping.tcp;
  const pingResultSuffix = targetPingServer
    ? targetPingServer.ping_ms !== null
      ? ` · ${targetPingServer.ping_ms}ms`
      : targetPingServer.ping_error
        ? " · n/a"
        : ""
    : "";

  const handleSort = (field: ServerSortField) => {
    if (sortField === field) {
      updateSettings({ sort_direction: sortDir === "asc" ? "desc" : "asc" }, true);
    } else {
      updateSettings({ sort_field: field, sort_direction: "asc" }, true);
    }
    setListMenuOpen(false);
  };

  const handleSubSort = (sub: Subscription, field: ServerSortField) => {
    if (sub.sort_field === field) {
      const nextDir: SortDirection = (sub.sort_direction ?? sortDir) === "asc" ? "desc" : "asc";
      void setSubscriptionSort(sub.id, field, nextDir);
    } else {
      void setSubscriptionSort(sub.id, field, "asc");
    }
    setSubMenuId(null);
  };

  const handleRefreshSub = async (id: string) => {
    setRefreshingSubId(id);
    await refreshSubscription(id);
    setRefreshingSubId(null);
  };

  const allGroupIds = grouped.map((g) => g.key);

  return (
    <div className="grid h-full min-h-0 flex-1 grid-cols-1 gap-4 lg:grid-cols-[minmax(0,1fr)_19.5rem] lg:grid-rows-[minmax(0,1fr)]">
      {/* ── LEFT COLUMN: Search + Scrollable Subscription Cards & Server Rows ── */}
      <div className="flex h-full min-h-0 min-w-0 flex-col gap-3">
        <div className="flex shrink-0 items-center gap-2">
          <div className="relative min-w-0 flex-1">
            <Search className="pointer-events-none absolute left-3.5 top-1/2 h-4 w-4 -translate-y-1/2 text-ink-3" />
            <input
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              placeholder={t.servers.searchPlaceholder}
              className="content-input h-11 w-full pl-10 pr-3 text-[0.8125rem] placeholder:text-ink-3"
            />
          </div>

          <motion.button
            whileTap={{ scale: 0.94, transition: tokens.spatialFast }}
            disabled={isPingingAll || servers.length === 0}
            onClick={() => pingAll(null)}
            title={t.servers.pingAll}
            aria-label={t.servers.pingAll}
            className="hit-target flex h-11 w-11 shrink-0 items-center justify-center rounded-row border border-line bg-surface-row text-ink-2 transition-colors hover:bg-surface-row-hover hover:text-[var(--sem-green)] disabled:opacity-40"
          >
            {isPingingAll ? (
              <ExpressiveLoader size={18} color="var(--accent)" />
            ) : (
              <Activity className="h-4 w-4" strokeWidth={1.85} />
            )}
          </motion.button>

          <div className="relative shrink-0">
            <motion.button
              whileTap={{ scale: 0.94 }}
              onClick={() => setListMenuOpen((v) => !v)}
              title={t.servers.listOptions}
              aria-label={t.servers.listOptions}
              className="hit-target flex h-11 w-11 items-center justify-center rounded-row border border-line bg-surface-row text-ink-2 transition-colors hover:bg-surface-row-hover hover:text-ink"
            >
              <MoreHorizontal className="h-4 w-4" strokeWidth={1.85} />
            </motion.button>

            <AnimatePresence>
              {listMenuOpen && (
                <>
                  <div className="fixed inset-0 z-30" onClick={() => setListMenuOpen(false)} />
                  <motion.div
                    initial={{ opacity: 0, y: 4, scale: 0.96 }}
                    animate={{ opacity: 1, y: 0, scale: 1 }}
                    exit={{ opacity: 0, y: 4, scale: 0.96 }}
                    transition={tokens.effectsFast}
                    className="prism-surface-floating absolute right-0 top-12 z-40 flex w-52 flex-col rounded-card p-1.5"
                  >
                    <span className="px-2.5 py-1 text-[0.6875rem] font-medium text-ink-3">
                      {t.servers.sortBy}
                    </span>
                    {(["added", "name", "ping", "protocol"] as ServerSortField[]).map((f) => {
                      const active = sortField === f;
                      return (
                        <button
                          key={f}
                          onClick={() => handleSort(f)}
                          className={`relative flex h-9 items-center justify-between overflow-hidden rounded-lg px-2.5 text-[0.75rem] transition-colors ${
                            active
                              ? "text-[var(--accent-on-soft)]"
                              : "text-ink hover:bg-surface-hover"
                          }`}
                        >
                          {active && (
                            <motion.span
                              layoutId="sort-active-pill"
                              transition={tokens.spatialFast}
                              className="absolute inset-0 rounded-lg bg-accent-soft"
                            />
                          )}
                          <span className="relative z-10">{sortLabel(f)}</span>
                          {active && (
                            <span className="relative z-10 text-[0.6875rem] font-semibold">
                              {sortDir === "asc" ? "↑" : "↓"}
                            </span>
                          )}
                        </button>
                      );
                    })}
                    <div className="my-1 h-px bg-line-subtle" />
                    <button
                      onClick={() => {
                        setAllSubsCollapsed(allGroupIds, true);
                        setListMenuOpen(false);
                      }}
                      className="flex h-9 items-center rounded-lg px-2.5 text-[0.75rem] text-ink hover:bg-surface-hover"
                    >
                      {t.servers.collapseAll}
                    </button>
                    <button
                      onClick={() => {
                        setAllSubsCollapsed(allGroupIds, false);
                        setListMenuOpen(false);
                      }}
                      className="flex h-9 items-center rounded-lg px-2.5 text-[0.75rem] text-ink hover:bg-surface-hover"
                    >
                      {t.servers.expandAll}
                    </button>
                    <button
                      onClick={() => {
                        selectServer(null, !settings.smart_select);
                        setListMenuOpen(false);
                      }}
                      className="flex h-9 items-center justify-between rounded-lg px-2.5 text-[0.75rem] text-ink hover:bg-surface-hover"
                    >
                      <span className="flex items-center gap-1.5">
                        <Sparkles className="h-3.5 w-3.5 text-accent-2" />
                        {t.servers.smartSelect}
                      </span>
                      {settings.smart_select && <Check className="h-3.5 w-3.5 text-accent-2" />}
                    </button>
                  </motion.div>
                </>
              )}
            </AnimatePresence>
          </div>
        </div>

        {/* CRITICAL FIX: shrink-0 on every card inside flex-col overflow-y-auto prevents clipping past #8! */}
        <div className="flex min-h-0 flex-1 flex-col gap-3 overflow-y-auto pr-1 pb-2">
          {servers.length === 0 && subscriptions.length === 0 ? (
            <div className="content-card flex flex-1 shrink-0 flex-col items-center justify-center gap-3 p-8 text-center">
              <ExpressiveShapeBadge shape="cookie9" size={64}>
                <Globe className="h-7 w-7" strokeWidth={1.85} />
              </ExpressiveShapeBadge>
              <p className="text-[0.9375rem] font-semibold text-ink">{t.servers.emptyTitle}</p>
              <p className="max-w-[22.5rem] text-[0.75rem] text-ink-2">{t.servers.emptyHint}</p>
              <div className="mt-1 flex flex-wrap items-center justify-center gap-2">
                <motion.button
                  whileTap={{ scale: 0.95 }}
                  onClick={() => setAddModalOpen(true)}
                  className="inline-flex h-11 items-center gap-2 rounded-full border border-accent-border bg-accent-soft px-5 text-[0.75rem] font-semibold text-ink hover:opacity-90"
                >
                  <Plus className="h-4 w-4" />
                  {t.servers.addConfig}
                </motion.button>
                <motion.button
                  whileTap={{ scale: 0.95 }}
                  onClick={importFromClipboard}
                  className="inline-flex h-11 items-center gap-2 rounded-full border border-line bg-surface-subtle px-5 text-[0.75rem] font-medium text-ink hover:bg-surface-hover"
                >
                  <ClipboardPaste className="h-4 w-4" />
                  {t.servers.pasteClipboard}
                </motion.button>
              </div>
            </div>
          ) : (
            grouped.map(({ key, sub, items }) => {
              const isCollapsed = collapsedSubs.has(key);
              const ui = sub?.userinfo;
              const used = (ui?.upload ?? 0) + (ui?.download ?? 0);
              const total = ui?.total ?? 0;
              const pct = total > 0 ? Math.min(100, Math.round((used / total) * 100)) : 0;

              return (
                <div
                  key={key}
                  className={`content-card relative flex shrink-0 flex-col ${
                    sub && subMenuId === sub.id ? "z-30" : ""
                  }`}
                >
                  {/* Subscription header */}
                  <div className="flex items-start justify-between gap-2 px-4 py-3">
                    <button
                      onClick={() => toggleSubCollapsed(key)}
                      className="flex min-w-0 flex-1 items-start gap-2 text-left"
                    >
                      <motion.span
                        animate={{ rotate: isCollapsed ? -90 : 0 }}
                        transition={{ duration: 0.18 }}
                        className="mt-1 shrink-0 text-ink-3"
                      >
                        <ChevronDown className="h-4 w-4" />
                      </motion.span>
                      <div className="min-w-0 flex-1">
                        <div className="flex flex-wrap items-center gap-2">
                          <span className="truncate text-[0.875rem] font-semibold text-ink">
                            {sub ? maskSensitive(sub.name, privacy, t.servers.hiddenSubscription) : t.servers.manualGroup}
                          </span>
                          <span className="rounded-tag bg-surface-subtle px-1.5 py-0.5 text-[0.6875rem] font-medium text-ink-2">
                            {items.length}
                          </span>
                          {sub?.hide_settings && (
                            <span title={t.servers.lockedHint} className="text-ink-3">
                              <Lock className="h-3.5 w-3.5" />
                            </span>
                          )}
                        </div>
                        {sub && (
                          <div className="mt-0.5 flex flex-wrap items-center gap-x-2 gap-y-0.5 text-[0.6875rem] text-ink-3">
                            <span>
                              {t.servers.updated} {formatRelativeTime(sub.last_updated_at, t.servers.never)}
                            </span>
                            <span>·</span>
                            <span>
                              {t.servers.autoUpdate}: {formatInterval(settings.auto_update_interval_minutes, t.servers.off)}
                            </span>
                            {sub.sort_field && (
                              <>
                                <span>·</span>
                                <span className="text-ink-2">
                                  {sortLabel(sub.sort_field)}{" "}
                                  {(sub.sort_direction ?? sortDir) === "asc" ? "↑" : "↓"}
                                </span>
                              </>
                            )}
                          </div>
                        )}
                      </div>
                    </button>

                    {sub && (
                      <div className="relative flex shrink-0 items-center">
                        <button
                          onClick={() => handleRefreshSub(sub.id)}
                          title={t.servers.refreshSub}
                          aria-label={t.servers.refreshSub}
                          className="hit-target flex items-center justify-center rounded-full text-ink-2 hover:bg-surface-hover hover:text-ink"
                        >
                          {refreshingSubId === sub.id ? (
                            <ExpressiveLoader size={16} color="var(--accent)" />
                          ) : (
                            <RefreshCw className="h-4 w-4" />
                          )}
                        </button>
                        <button
                          onClick={() => pingAll(sub.id)}
                          title={t.servers.pingSub}
                          aria-label={t.servers.pingSub}
                          className="hit-target flex items-center justify-center rounded-full text-ink-2 hover:bg-surface-hover hover:text-[var(--sem-green)]"
                        >
                          <Activity className="h-4 w-4" />
                        </button>
                        <button
                          onClick={() => setSubMenuId(subMenuId === sub.id ? null : sub.id)}
                          aria-label={t.servers.subMenu}
                          className="hit-target flex items-center justify-center rounded-full text-ink-2 hover:bg-surface-hover hover:text-ink"
                        >
                          <MoreHorizontal className="h-4 w-4" />
                        </button>

                        <AnimatePresence>
                          {subMenuId === sub.id && (
                            <>
                              <div className="fixed inset-0 z-30" onClick={() => setSubMenuId(null)} />
                              <motion.div
                                initial={{ opacity: 0, y: 4, scale: 0.96 }}
                                animate={{ opacity: 1, y: 0, scale: 1 }}
                                exit={{ opacity: 0, y: 4, scale: 0.96 }}
                                transition={tokens.effectsFast}
                                className="prism-surface-floating absolute right-0 top-11 z-40 flex w-52 flex-col rounded-card p-1.5"
                              >
                                <div className="flex items-center justify-between px-2.5 py-1">
                                  <span className="text-[0.6875rem] font-medium text-ink-3">
                                    {t.servers.sortBy}
                                  </span>
                                  {sub.sort_field && (
                                    <button
                                      onClick={() => {
                                        void setSubscriptionSort(sub.id, null, null);
                                        setSubMenuId(null);
                                      }}
                                      className="text-[0.625rem] font-medium text-accent hover:underline"
                                    >
                                      {t.servers.sortResetGlobal}
                                    </button>
                                  )}
                                </div>
                                {(["added", "name", "ping", "protocol"] as ServerSortField[]).map((f) => {
                                  const effectiveField = sub.sort_field ?? sortField;
                                  const effectiveDir = sub.sort_direction ?? sortDir;
                                  const active = effectiveField === f;
                                  return (
                                    <button
                                      key={f}
                                      onClick={() => handleSubSort(sub, f)}
                                      className={`relative flex h-9 items-center justify-between overflow-hidden rounded-lg px-2.5 text-[0.75rem] transition-colors ${
                                        active
                                          ? "text-[var(--accent-on-soft)]"
                                          : "text-ink hover:bg-surface-hover"
                                      }`}
                                    >
                                      {active && (
                                        <span className="absolute inset-0 rounded-lg bg-accent-soft" />
                                      )}
                                      <span className="relative z-10">{sortLabel(f)}</span>
                                      {active && (
                                        <span className="relative z-10 text-[0.6875rem] font-semibold">
                                          {effectiveDir === "asc" ? "↑" : "↓"}
                                        </span>
                                      )}
                                    </button>
                                  );
                                })}
                                <div className="my-1 h-px bg-line-subtle" />
                                <button
                                  onClick={() => {
                                    setSubMenuId(null);
                                    setActiveTab("settings", "subscriptions");
                                  }}
                                  className="flex h-9 items-center rounded-lg px-2.5 text-[0.75rem] text-ink hover:bg-surface-hover"
                                >
                                  {t.servers.subSettings}
                                </button>
                                <button
                                  onClick={() => {
                                    setSubMenuId(null);
                                    deleteSubscription(sub.id);
                                  }}
                                  className="flex h-9 items-center rounded-lg px-2.5 text-[0.75rem] text-[var(--sem-red-fg)] hover:bg-[var(--sem-red-soft)]"
                                >
                                  {t.servers.delete}
                                </button>
                              </motion.div>
                            </>
                          )}
                        </AnimatePresence>
                      </div>
                    )}
                  </div>

                  {sub && (ui || sub.announce || sub.last_error) && (
                    <div className="flex flex-col gap-2 border-t border-line-subtle px-4 py-2.5">
                      {ui && (
                        <div className="flex flex-col gap-1">
                          <div className="flex items-center justify-between text-[0.6875rem] text-ink-2">
                            <span className="font-mono tabular-nums">
                              {formatBytes(used)} / {total > 0 ? formatBytes(total) : "∞"}
                            </span>
                            <span className="tabular-nums">
                              {t.servers.expires}: {formatExpire(ui.expire)}
                            </span>
                          </div>
                          {total > 0 && (
                            <WavyProgress
                              percent={pct}
                              theme={theme}
                              color={
                                pct > 90 ? "var(--sem-red)" : pct > 70 ? "var(--sem-orange)" : "var(--accent)"
                              }
                            />
                          )}
                        </div>
                      )}
                      {sub.announce && (
                        <div className="badge-info break-words rounded-lg px-2.5 py-1.5 text-[0.6875rem] [overflow-wrap:anywhere]">
                          {sub.announce}
                        </div>
                      )}
                      {sub.last_error && (
                        <div className="badge-error selectable break-words rounded-lg px-2.5 py-1.5 text-[0.6875rem] [overflow-wrap:anywhere]">
                          {formatBackendMessage(sub.last_error, t)}
                        </div>
                      )}
                    </div>
                  )}

                  <AnimatePresence initial={false}>
                    {!isCollapsed && (
                      <motion.div
                        key="body"
                        initial={{ height: 0, opacity: 0 }}
                        animate={{ height: "auto", opacity: 1 }}
                        exit={{ height: 0, opacity: 0 }}
                        transition={{ height: tokens.spatialDefault, opacity: tokens.effectsFast }}
                        className="overflow-hidden border-t border-line-subtle"
                      >
                        <div className="m3-group-list p-2.5">
                          {items.length === 0 ? (
                            <p className="py-3 text-center text-[0.6875rem] text-ink-3">
                              {t.servers.noMatching}
                            </p>
                          ) : (
                            items.map((srv, idx) => {
                              const isSelected = !settings.smart_select && settings.active_server_id === srv.id;
                              const isPinging = pingingIds.has(srv.id);
                              const { flag, label } = extractFlag(srv.name);
                              const locked = sub?.hide_settings ?? false;
                              const tone = pingTone(srv.ping_ms, srv.ping_error);
                              const pingColor =
                                tone === "green"
                                  ? "var(--sem-green-fg)"
                                  : tone === "orange"
                                    ? "var(--sem-orange-fg)"
                                    : tone === "red"
                                      ? "var(--sem-red-fg)"
                                      : "var(--text-tertiary)";
                              const methodBadge =
                                srv.ping_method === "proxy_get"
                                  ? "GET"
                                  : srv.ping_method === "proxy_head"
                                    ? "HEAD"
                                    : srv.ping_method === "icmp"
                                      ? "ICMP"
                                      : srv.ping_method === "tcp"
                                        ? "TCP"
                                        : null;

                              return (
                                <div
                                  key={srv.id}
                                  onClick={() => selectServer(srv.id, false)}
                                  className={`m3-group-item group flex cursor-pointer items-center justify-between gap-2.5 px-3 py-2 active:scale-[0.99] ${
                                    isSelected ? "m3-group-item-selected" : ""
                                  }`}
                                >
                                  <div className="flex min-w-0 flex-1 items-center gap-3">
                                    <span className="flex h-8 w-8 shrink-0 items-center justify-center rounded-full bg-surface-subtle text-[0.9375rem]">
                                      {privacy ? (
                                        <Globe className="h-4 w-4 text-ink-2" />
                                      ) : flag ? (
                                        flag
                                      ) : (
                                        <Globe className="h-4 w-4 text-accent-2" strokeWidth={1.85} />
                                      )}
                                    </span>
                                    <div className="min-w-0 flex-1">
                                      <div className="truncate text-[0.8125rem] font-medium text-ink">
                                        {maskSensitive(label, privacy, `${t.servers.serverMask} #${idx + 1}`)}
                                      </div>
                                      <div className="truncate font-mono text-[0.6875rem] text-ink-3">
                                        {protocolTag(srv)}
                                      </div>
                                    </div>
                                  </div>

                                  <div className="flex shrink-0 items-center gap-1">
                                    <div
                                      className="hidden items-center opacity-0 transition-opacity duration-150 group-hover:opacity-100 sm:flex"
                                      onClick={(e) => e.stopPropagation()}
                                    >
                                      <button
                                        onClick={() => pingServer(srv.id)}
                                        title={t.servers.ping}
                                        className="hit-target flex items-center justify-center rounded-full text-ink-2 hover:bg-surface-hover hover:text-[var(--sem-green)]"
                                      >
                                        <Activity className="h-3.5 w-3.5" />
                                      </button>
                                      {!locked && (
                                        <>
                                          <button
                                            onClick={() => openConfigPreview(srv.id)}
                                            title={t.servers.inspectConfig}
                                            className="hit-target flex items-center justify-center rounded-full text-ink-2 hover:bg-surface-hover hover:text-ink"
                                          >
                                            <FileCode2 className="h-3.5 w-3.5" />
                                          </button>
                                          <button
                                            onClick={async () => {
                                              await writeText(srv.raw_uri);
                                              pushToast("success", t.servers.uriCopied);
                                            }}
                                            title={t.servers.copyUri}
                                            className="hit-target flex items-center justify-center rounded-full text-ink-2 hover:bg-surface-hover hover:text-ink"
                                          >
                                            <Copy className="h-3.5 w-3.5" />
                                          </button>
                                          <button
                                            onClick={() => deleteServer(srv.id)}
                                            title={t.servers.delete}
                                            className="hit-target flex items-center justify-center rounded-full text-ink-2 hover:bg-[var(--sem-red-soft)] hover:text-[var(--sem-red-fg)]"
                                          >
                                            <Trash2 className="h-3.5 w-3.5" />
                                          </button>
                                        </>
                                      )}
                                    </div>

                                    <span
                                      title={
                                        srv.ping_error ??
                                        (methodBadge ? `${srv.ping_ms ?? "—"} ms (${methodBadge})` : undefined)
                                      }
                                      className="inline-flex min-w-[3.5rem] flex-col items-end justify-center font-mono text-[0.6875rem] font-medium leading-tight tabular-nums"
                                      style={{ color: pingColor }}
                                    >
                                      {isPinging ? (
                                        <ExpressiveLoader size={14} color="var(--accent)" />
                                      ) : pingDisplay === "icon" ? (
                                        <Wifi className="h-4 w-4" />
                                      ) : srv.ping_ms !== null ? (
                                        <>
                                          <span>{srv.ping_ms}ms</span>
                                          {methodBadge && methodBadge !== "TCP" && (
                                            <span className="text-[0.625rem] opacity-75">{methodBadge}</span>
                                          )}
                                        </>
                                      ) : (
                                        "n/a"
                                      )}
                                    </span>
                                    <ChevronRight className="h-4 w-4 text-ink-3" />
                                  </div>
                                </div>
                              );
                            })
                          )}
                        </div>
                      </motion.div>
                    )}
                  </AnimatePresence>
                </div>
              );
            })
          )}
        </div>
      </div>

      {/* ── RIGHT COLUMN: Mode Dropdown + Single-Geometry Connect Hero + Effective Core + Ping Test ── */}
      <aside className="flex h-full min-h-0 min-w-0 flex-col items-center justify-between gap-4 overflow-y-auto rounded-panel border border-line-subtle bg-surface-card p-5">
        <div className="relative w-full shrink-0">
          <button
            onClick={() => setModeMenuOpen((v) => !v)}
            className="prism-surface-floating flex h-12 w-full items-center justify-between rounded-row px-4 text-left"
          >
            <div className="min-w-0 flex-1 pr-2">
              <div className="truncate text-[0.75rem] font-semibold text-ink">
                {modeLabel(settings.transport_mode)} · {settings.core_backend}
              </div>
              <div className="truncate text-[0.6875rem] text-ink-3">{t.servers.transportAndCore}</div>
            </div>
            <motion.span animate={{ rotate: modeMenuOpen ? 180 : 0 }} transition={tokens.effectsFast}>
              <ChevronDown className="h-4 w-4 text-ink-2" />
            </motion.span>
          </button>

          <AnimatePresence>
            {modeMenuOpen && (
              <>
                <div className="fixed inset-0 z-30" onClick={() => setModeMenuOpen(false)} />
                <motion.div
                  initial={{ opacity: 0, y: 6, scale: 0.96 }}
                  animate={{ opacity: 1, y: 0, scale: 1 }}
                  exit={{ opacity: 0, y: 6, scale: 0.96 }}
                  transition={tokens.spatialDefault}
                  className="prism-surface-floating absolute left-0 right-0 top-14 z-40 flex flex-col gap-1 rounded-card p-2"
                >
                  <span className="px-2.5 pt-1 text-[0.6875rem] font-medium text-ink-3">
                    {t.servers.mode}
                  </span>
                  {modes.map((m) => (
                    <button
                      key={m.id}
                      onClick={() => {
                        updateSettings({ transport_mode: m.id }, true);
                        setModeMenuOpen(false);
                      }}
                      className="flex h-10 items-center justify-between rounded-field px-2.5 text-left hover:bg-surface-hover"
                    >
                      <div className="flex flex-col">
                        <span className="text-[0.75rem] font-medium text-ink">{m.label}</span>
                        <span className="text-[0.6875rem] text-ink-3">{m.desc}</span>
                      </div>
                      {settings.transport_mode === m.id && <Check className="h-4 w-4 text-accent" />}
                    </button>
                  ))}
                  <div className="my-1 h-px bg-line-subtle" />
                  <span className="px-2.5 text-[0.6875rem] font-medium text-ink-3">
                    {t.servers.coreBackend}
                  </span>
                  {CORES.map((c) => {
                    const info = cores.find((x) => x.backend === c.id);
                    return (
                      <button
                        key={c.id}
                        onClick={() => {
                          updateSettings({ core_backend: c.id }, true);
                          setModeMenuOpen(false);
                        }}
                        className="flex h-9 items-center justify-between rounded-field px-2.5 hover:bg-surface-hover"
                      >
                        <span className="flex items-center gap-2 text-[0.75rem] font-medium text-ink">
                          <span
                            className="h-2 w-2 rounded-full"
                            style={{ backgroundColor: info?.available ? "var(--sem-green)" : "var(--sem-red)" }}
                          />
                          {c.label}
                        </span>
                        {settings.core_backend === c.id && <Check className="h-4 w-4 text-accent-2" />}
                      </button>
                    );
                  })}
                  <button
                    onClick={() => {
                      setModeMenuOpen(false);
                      setActiveTab("settings", "cores");
                    }}
                    className="mt-1 flex h-9 items-center justify-center rounded-field bg-surface-subtle text-[0.6875rem] font-medium text-ink-2 hover:bg-surface-hover hover:text-ink"
                  >
                    {t.servers.manageCores}
                  </button>
                </motion.div>
              </>
            )}
          </AnimatePresence>
        </div>

        {/* Center: Single-Source-of-Truth Parametric Connect Hero */}
        <div className="flex w-full shrink-0 flex-col items-center gap-3 py-2">
          <ConnectHeroButton
            status={connection.status}
            isBusy={isConnecting}
            label={isConnected ? t.servers.connected : connecting ? t.servers.connecting : t.servers.connect}
            onClick={toggleConnect}
          />

          <div className="flex w-full max-w-[10.5rem] flex-col items-center gap-1">
            <span className="font-mono text-[1.25rem] font-semibold tracking-wider tabular-nums text-ink">
              {isConnected ? formatUptime(connectedAt, now) : "00:00:00"}
            </span>
            {connecting && <WavyProgress indeterminate color="var(--sem-orange)" theme={theme} />}
          </div>

          <div className="flex w-full flex-col items-center gap-1.5 text-center">
            <div className="flex max-w-full items-center gap-1.5 rounded-full border border-line bg-surface-subtle px-3 py-1">
              {settings.smart_select ? (
                <Sparkles className="h-3.5 w-3.5 shrink-0 text-accent-2" />
              ) : (
                <Globe className="h-3.5 w-3.5 shrink-0 text-accent-2" />
              )}
              <span className="truncate text-[0.75rem] font-medium text-ink">
                {settings.smart_select
                  ? t.servers.smartSelect
                  : activeServer
                    ? maskSensitive(activeServer.name, privacy)
                    : t.servers.noServerSelected}
              </span>
            </div>
            {activeServer && (
              <span className="font-mono text-[0.6875rem] text-ink-3">{protocolTag(activeServer)}</span>
            )}
            {effectiveCorePreview !== settings.core_backend && (
              <span className="badge-info inline-flex items-center gap-1 rounded-full px-2.5 py-0.5 text-[0.6875rem] font-medium">
                <Info className="h-3 w-3 shrink-0" />
                {t.servers.effectiveCore}: {effectiveCorePreview}
              </span>
            )}
          </div>
        </div>

        {/* Bottom: Ping Test + Live Speed + Actionable Errors */}
        <div className="flex w-full min-w-0 shrink-0 flex-col gap-2.5">
          <motion.button
            whileTap={{ scale: 0.95, transition: tokens.spatialFast }}
            disabled={isTargetPinging || !targetPingServer}
            title={targetPingServer?.ping_error ?? undefined}
            onClick={() => targetPingServer && pingServer(targetPingServer.id)}
            className={`flex min-h-[3rem] w-full items-center justify-center gap-2 rounded-full px-4 py-1.5 transition-opacity hover:opacity-90 disabled:opacity-40 ${
              theme === "material3"
                ? "bg-[var(--primary-container)] text-[var(--on-primary-container)]"
                : "border border-accent-border bg-accent-soft text-ink"
            }`}
          >
            {isTargetPinging ? (
              <ExpressiveLoader size={16} />
            ) : (
              <Activity className="h-4 w-4 shrink-0" strokeWidth={2} />
            )}
            <span className="flex flex-col items-center leading-tight">
              <span className="text-[0.8125rem] font-semibold">{t.servers.pingTest}</span>
              <span className="text-[0.625rem] font-medium opacity-75">
                {pingTypeLabel}
                {pingResultSuffix}
              </span>
            </span>
          </motion.button>

          <div className="flex items-center justify-between rounded-row border border-line-subtle bg-surface-pane px-3 py-2 font-mono text-[0.6875rem] tabular-nums">
            <span className="flex items-center gap-1 text-accent">
              <ArrowDown className="h-3.5 w-3.5" />
              {formatSpeed(currentTraffic.down_bps)}
            </span>
            <span className="flex items-center gap-1 text-accent-2">
              <ArrowUp className="h-3.5 w-3.5" />
              {formatSpeed(currentTraffic.up_bps)}
            </span>
          </div>

          {selectedCoreInfo && !selectedCoreInfo.available && (
            <div className="badge-warn flex min-w-0 flex-col gap-2 rounded-row p-3 text-[0.6875rem]">
              <div className="flex items-start gap-2">
                <AlertCircle className="mt-0.5 h-4 w-4 shrink-0" />
                <span className="break-words [overflow-wrap:anywhere]">
                  {effectiveCorePreview} {t.servers.missingBinary}
                </span>
              </div>
              <button
                onClick={() => downloadCore(effectiveCorePreview)}
                className="inline-flex h-9 items-center justify-center gap-1.5 rounded-full border border-current/30 bg-surface-subtle font-semibold text-ink hover:bg-surface-hover"
              >
                <Download className="h-3.5 w-3.5" />
                {t.servers.download} {effectiveCorePreview}
              </button>
            </div>
          )}

          {connection.error && (
            <div className="badge-error flex max-h-32 min-w-0 w-full flex-col gap-2 overflow-y-auto rounded-row p-2.5 text-[0.6875rem]">
              <p className="selectable break-words leading-relaxed [overflow-wrap:anywhere]">
                {connection.error}
              </p>
              {connection.needs_tun_privilege && platform === "linux" && (
                <button
                  disabled={isSettingUpPrivileges}
                  onClick={() => setupLinuxPrivileges()}
                  className="inline-flex h-8 shrink-0 items-center justify-center gap-1.5 rounded-full border border-current/40 bg-surface-subtle px-3 font-semibold text-ink hover:bg-surface-hover disabled:opacity-50"
                >
                  {isSettingUpPrivileges ? (
                    <ExpressiveLoader size={14} />
                  ) : (
                    <Shield className="h-3.5 w-3.5" />
                  )}
                  {t.servers.setupLinuxPrivileges}
                </button>
              )}
            </div>
          )}

          {!connection.error &&
            platform === "linux" &&
            settings.transport_mode !== "proxy_only" &&
            effectiveCorePreview === "xray" &&
            !snapshot.linux_privileges.is_root &&
            !snapshot.linux_privileges.polkit_rule_installed && (
              <div className="badge-info flex min-w-0 w-full flex-col gap-2 rounded-row p-2.5 text-[0.6875rem]">
                <p className="break-words leading-relaxed [overflow-wrap:anywhere]">
                  {t.servers.xrayDnsHint}
                </p>
                <button
                  disabled={isSettingUpPrivileges}
                  onClick={() => setupLinuxPrivileges()}
                  className="inline-flex h-8 shrink-0 items-center justify-center gap-1.5 rounded-full border border-current/30 bg-surface-subtle px-3 font-semibold text-ink hover:bg-surface-hover disabled:opacity-50"
                >
                  {isSettingUpPrivileges ? (
                    <ExpressiveLoader size={14} />
                  ) : (
                    <Shield className="h-3.5 w-3.5" />
                  )}
                  {t.servers.setupLinuxPrivileges}
                </button>
              </div>
            )}
        </div>
      </aside>
    </div>
  );
}
