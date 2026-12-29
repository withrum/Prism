import { useEffect, useMemo, useRef, useState } from "react";
import { AnimatePresence, motion } from "framer-motion";
import {
  Activity,
  AlertCircle,
  ArrowDown,
  ArrowUp,
  Check,
  ChevronDown,
  ClipboardPaste,
  Copy,
  Download,
  FileCode2,
  Globe,
  Info,
  KeyRound,
  Lock,
  MoreHorizontal,
  Pencil,
  Plus,
  RefreshCw,
  Search,
  Shield,
  ShieldAlert,
  ShieldCheck,
  Sparkles,
  Trash2,
  Wifi,
} from "lucide-react";
import { useI18n } from "../i18n";
import { copyTextSafe } from "../lib/clipboard";
import { formatBackendMessage } from "../lib/errors";
import { isValidHttpUrl } from "../lib/validation";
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
  sanitizeDisplayText,
} from "../lib/format";
import { usePrismStore } from "../store/usePrismStore";
import { api } from "../lib/tauri";
import { useAppTheme, useMotionTokens } from "../lib/motion";
import type {
  CoreBackend,
  ServerNode,
  ServerSortField,
  SortDirection,
  Subscription,
  TransportMode,
} from "../types/prism";
import { ConfirmDialog } from "./ui/ConfirmDialog";
import { ConnectHeroButton } from "./ui/ConnectHeroButton";
import { ExpressiveLoader, ExpressiveShapeBadge, WavyProgress } from "./ui/ExpressiveShape";
import { FlagIcon } from "./ui/FlagIcon";
import { FloatingMenu } from "./ui/FloatingMenu";

const CORES: { id: CoreBackend; label: string }[] = [
  { id: "sing-box", label: "Sing-box" },
  { id: "xray", label: "Xray" },
  { id: "tun2proxy", label: "tun2proxy" },
];

const ConnectionUptime = function ConnectionUptime({
  connectedAt,
  isConnected,
}: {
  connectedAt: number | null;
  isConnected: boolean;
}) {
  const [now, setNow] = useState(Date.now());
  useEffect(() => {
    if (!isConnected) return;
    setNow(Date.now());
    const timer = setInterval(() => setNow(Date.now()), 1000);
    return () => clearInterval(timer);
  }, [isConnected]);
  return (
    <span className="font-mono text-[1.25rem] font-semibold tracking-wider tabular-nums text-ink">
      {isConnected ? formatUptime(connectedAt, now) : "00:00:00"}
    </span>
  );
};

const LiveTrafficPill = function LiveTrafficPill() {
  const currentTraffic = usePrismStore((s) => s.currentTraffic);
  const isConnected = usePrismStore((s) => s.snapshot?.connection.status === "connected");
  const theme = useAppTheme();
  const isFluid = theme === "liquid-fluid";
  const muted = isFluid && !isConnected;

  return (
    <div
      className={`flex items-center justify-between rounded-full px-3.5 py-2 font-mono text-[0.75rem] tabular-nums ${
        isFluid ? "fluid-glass-pill" : "content-pane"
      }`}
    >
      <span className={`flex items-center gap-1 ${muted ? "text-ink-3" : "text-accent"}`}>
        <ArrowDown className="h-3.5 w-3.5" />
        <span className={isFluid && isConnected ? "text-ink" : undefined}>
          {formatSpeed(currentTraffic.down_bps)}
        </span>
      </span>
      <span className={`flex items-center gap-1 ${muted ? "text-ink-3" : "text-accent-2"}`}>
        <ArrowUp className="h-3.5 w-3.5" />
        <span className={isFluid && isConnected ? "text-ink" : undefined}>
          {formatSpeed(currentTraffic.up_bps)}
        </span>
      </span>
    </div>
  );
};

export function ServersView() {
  const snapshot = usePrismStore((s) => s.snapshot);
  const pingingIds = usePrismStore((s) => s.pingingIds);
  const pingingSubIds = usePrismStore((s) => s.pingingSubIds);
  const pendingDeletedIds = usePrismStore((s) => s.pendingDeletedServerIds);
  const isPingingAll = usePrismStore((s) => s.isPingingAll);
  const isConnecting = usePrismStore((s) => s.isConnecting);
  const collapsedSubs = usePrismStore((s) => s.collapsedSubs);
  const toggleSubCollapsed = usePrismStore((s) => s.toggleSubCollapsed);
  const setAllSubsCollapsed = usePrismStore((s) => s.setAllSubsCollapsed);
  const selectServer = usePrismStore((s) => s.selectServer);
  const connectToServer = usePrismStore((s) => s.connectToServer);
  const deleteServer = usePrismStore((s) => s.deleteServer);
  const pingServer = usePrismStore((s) => s.pingServer);
  const pingAll = usePrismStore((s) => s.pingAll);
  const toggleConnect = usePrismStore((s) => s.toggleConnect);
  const updateSettings = usePrismStore((s) => s.updateSettings);
  const refreshSubscription = usePrismStore((s) => s.refreshSubscription);
  const deleteSubscription = usePrismStore((s) => s.deleteSubscription);
  const setSubscriptionSort = usePrismStore((s) => s.setSubscriptionSort);
  const setAddModalOpen = usePrismStore((s) => s.setAddModalOpen);
  const setEditingSubscriptionId = usePrismStore((s) => s.setEditingSubscriptionId);
  const importFromClipboard = usePrismStore((s) => s.importFromClipboard);
  const openConfigPreview = usePrismStore((s) => s.openConfigPreview);
  const setActiveTab = usePrismStore((s) => s.setActiveTab);
  const downloadCore = usePrismStore((s) => s.downloadCore);
  const setupLinuxPrivileges = usePrismStore((s) => s.setupLinuxPrivileges);
  const isSettingUpPrivileges = usePrismStore((s) => s.isSettingUpPrivileges);
  const pushToast = usePrismStore((s) => s.pushToast);
  const { t, lang } = useI18n();
  const theme = useAppTheme();
  const tokens = useMotionTokens();

  const [query, setQuery] = useState("");
  const [listMenuOpen, setListMenuOpen] = useState(false);
  const [subMenuId, setSubMenuId] = useState<string | null>(null);
  const [refreshingSubIds, setRefreshingSubIds] = useState<Set<string>>(() => new Set());
  const [modeMenuOpen, setModeMenuOpen] = useState(false);
  const [deleteSubTarget, setDeleteSubTarget] = useState<Subscription | null>(null);

  const listBtnRef = useRef<HTMLButtonElement | null>(null);
  const modeBtnRef = useRef<HTMLButtonElement | null>(null);
  const activeSubAnchorRef = useRef<HTMLElement | null>(null);

  const connectedAt = snapshot?.connection.connected_at ?? null;
  const isConnected = snapshot?.connection.status === "connected";

  const rawServers = snapshot?.servers ?? [];
  const subscriptions = snapshot?.subscriptions ?? [];
  const sortField = snapshot?.settings.sort_field ?? "added";
  const sortDir = snapshot?.settings.sort_direction ?? "asc";
  const q = query.trim().toLowerCase();

  const visibleServers = useMemo(
    () => rawServers.filter((s) => !pendingDeletedIds.has(s.id)),
    [rawServers, pendingDeletedIds],
  );

  const grouped = useMemo(() => {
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

    const matchSearch = (srv: ServerNode) =>
      !q ||
      srv.name.toLowerCase().includes(q) ||
      srv.address.toLowerCase().includes(q) ||
      protocolTag(srv).toLowerCase().includes(q);

    const groups: { key: string; sub: Subscription | null; items: ServerNode[] }[] = subscriptions.map(
      (sub) => ({
        key: sub.id,
        sub,
        items: sortServers(
          visibleServers.filter((s) => s.subscription_id === sub.id && matchSearch(s)),
          sub.sort_field ?? sortField,
          sub.sort_direction ?? sortDir,
        ),
      }),
    );
    const manual = sortServers(
      visibleServers.filter((s) => s.subscription_id === null && matchSearch(s)),
      sortField,
      sortDir,
    );
    if (manual.length > 0) groups.push({ key: "manual", sub: null, items: manual });
    return groups;
  }, [visibleServers, subscriptions, q, sortField, sortDir]);

  if (!snapshot) return null;
  const { settings, connection, cores, platform } = snapshot;
  const privacy = settings.privacy_mode;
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

  const activeServer = settings.smart_select
    ? [...visibleServers]
        .filter((s) => s.ping_ms !== null)
        .sort((a, b) => (a.ping_ms ?? 9e9) - (b.ping_ms ?? 9e9))[0] ?? visibleServers[0]
    : visibleServers.find((s) => s.id === settings.active_server_id) ?? visibleServers[0];

  const activeUsesXrayTransport =
    activeServer?.config.kind === "vless" || activeServer?.config.kind === "trojan"
      ? activeServer.config.transport.network === "xhttp" ||
        (activeServer.config.transport.network === "grpc" &&
          (activeServer.config.transport.service_name ?? "").trimStart().startsWith("/"))
      : false;
  const effectiveCorePreview: CoreBackend =
    settings.core_backend === "sing-box" &&
    (activeUsesXrayTransport ||
      (Boolean(activeServer?.raw_json) && activeServer?.protocol !== "hysteria2"))
      ? "xray"
      : settings.core_backend;

  const selectedCoreInfo = cores.find((c) => c.backend === effectiveCorePreview);
  const connecting = connection.status === "connecting" || isConnecting;
  const tunConflict = settings.transport_mode !== "proxy_only" && !settings.advanced.tun_enabled;

  const connectedServer =
    isConnected && connection.server_id
      ? visibleServers.find((s) => s.id === connection.server_id) ?? null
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
        ? ` · ${t.servers.pingUnavailable}`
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
    if (refreshingSubIds.has(id)) return;
    setRefreshingSubIds((prev) => {
      const next = new Set(prev);
      next.add(id);
      return next;
    });
    try {
      await refreshSubscription(id);
    } finally {
      setRefreshingSubIds((prev) => {
        const next = new Set(prev);
        next.delete(id);
        return next;
      });
    }
  };

  const allGroupIds = grouped.map((g) => g.key);
  const activeMenuSub = subMenuId ? subscriptions.find((s) => s.id === subMenuId) ?? null : null;

  return (
    <div className="grid h-full min-h-0 flex-1 grid-cols-1 grid-rows-[minmax(0,1fr)_auto] gap-4 md:grid-cols-[minmax(0,1fr)_clamp(220px,30vw,min(19.5rem,38vw))] md:grid-rows-[minmax(0,1fr)]">
      {/* ── LEFT COLUMN: Search + Scrollable Subscription Cards & Server Rows ── */}
      <div className="flex h-full min-h-0 min-w-0 flex-col gap-3">
        <div className="flex shrink-0 items-center gap-2">
          <div className="relative min-w-0 flex-1">
            <Search className="pointer-events-none absolute left-4 top-1/2 h-4 w-4 -translate-y-1/2 text-ink-3" />
            <input
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              placeholder={t.servers.searchPlaceholder}
              aria-label={t.servers.searchPlaceholder}
              className="m3-search-bar h-11 w-full pl-11 pr-4 text-[0.875rem] placeholder:text-ink-3"
            />
          </div>

          <motion.button
            type="button"
            whileTap={
              isPingingAll || visibleServers.length === 0
                ? undefined
                : { scale: 0.94, transition: tokens.spatialFast }
            }
            disabled={isPingingAll || visibleServers.length === 0}
            onClick={() => pingAll(null)}
            title={t.servers.pingAll}
            aria-label={t.servers.pingAll}
            className="m3-icon-btn-tonal hit-target flex h-11 w-11 shrink-0 items-center justify-center rounded-full hover:text-[var(--sem-green)]"
          >
            {isPingingAll ? (
              <ExpressiveLoader size={18} color="var(--accent)" />
            ) : (
              <Activity className="h-4 w-4" strokeWidth={1.85} />
            )}
          </motion.button>

          <motion.button
            ref={listBtnRef}
            type="button"
            whileTap={{ scale: 0.94 }}
            onClick={() => setListMenuOpen((v) => !v)}
            title={t.servers.listOptions}
            aria-label={t.servers.listOptions}
            aria-haspopup="menu"
            aria-expanded={listMenuOpen}
            className="m3-icon-btn-tonal hit-target flex h-11 w-11 shrink-0 items-center justify-center rounded-full"
          >
            <MoreHorizontal className="h-4 w-4" strokeWidth={1.85} />
          </motion.button>

          <FloatingMenu
            open={listMenuOpen}
            anchorRef={listBtnRef}
            onClose={() => setListMenuOpen(false)}
            ariaLabel={t.servers.listOptions}
            className="w-52"
          >
            <span className="px-2.5 py-1 text-[0.75rem] font-medium text-ink-3">
              {t.servers.sortBy}
            </span>
            {(["added", "name", "ping", "protocol"] as ServerSortField[]).map((f) => {
              const active = sortField === f;
              return (
                <button
                  key={f}
                  type="button"
                  role="menuitem"
                  onClick={() => handleSort(f)}
                  className={`relative flex h-9 items-center justify-between overflow-hidden rounded-[0.625rem] px-2.5 text-[0.75rem] transition-colors ${
                    active
                      ? "prism-option-selected"
                      : "text-ink hover:bg-surface-hover"
                  }`}
                >
                  <span>{sortLabel(f)}</span>
                  {active && (
                    <span className="text-[0.6875rem] font-semibold">
                      {sortDir === "asc" ? "↑" : "↓"}
                    </span>
                  )}
                </button>
              );
            })}
            <div className="my-1 h-px bg-line-subtle" />
            <button
              type="button"
              role="menuitem"
              onClick={() => {
                setAllSubsCollapsed(allGroupIds, true);
                setListMenuOpen(false);
              }}
              className="flex h-9 items-center rounded-[0.625rem] px-2.5 text-[0.75rem] text-ink hover:bg-surface-hover"
            >
              {t.servers.collapseAll}
            </button>
            <button
              type="button"
              role="menuitem"
              onClick={() => {
                setAllSubsCollapsed(allGroupIds, false);
                setListMenuOpen(false);
              }}
              className="flex h-9 items-center rounded-[0.625rem] px-2.5 text-[0.75rem] text-ink hover:bg-surface-hover"
            >
              {t.servers.expandAll}
            </button>
            <button
              type="button"
              role="menuitem"
              onClick={() => {
                selectServer(null, !settings.smart_select);
                setListMenuOpen(false);
              }}
              className="flex h-9 items-center justify-between rounded-[0.625rem] px-2.5 text-[0.75rem] text-ink hover:bg-surface-hover"
            >
              <span className="flex items-center gap-1.5">
                <Sparkles className="h-3.5 w-3.5 text-accent-2" />
                {t.servers.smartSelect}
              </span>
              {settings.smart_select && <Check className="h-3.5 w-3.5 text-accent-2" />}
            </button>
          </FloatingMenu>
        </div>

        <div
          className={`flex min-h-0 flex-1 flex-col gap-3 overflow-y-auto ${
            theme === "liquid-fluid" ? "-mx-2.5 px-2.5 pb-4" : "pr-1 pb-2"
          }`}
        >
          {visibleServers.length === 0 && subscriptions.length === 0 ? (
            <div className="content-card flex flex-1 shrink-0 flex-col items-center justify-center gap-3.5 p-8 text-center">
              <ExpressiveShapeBadge shape="cookie9" size={64}>
                <Globe className="h-7 w-7" strokeWidth={1.85} />
              </ExpressiveShapeBadge>
              <p className="m3-title-medium text-ink">{t.servers.emptyTitle}</p>
              <p className="max-w-[24rem] text-[0.8125rem] leading-relaxed text-ink-2">{t.servers.emptyHint}</p>
              <div className="mt-1 flex flex-wrap items-center justify-center gap-2.5">
                <motion.button
                  type="button"
                  whileTap={{ scale: 0.95 }}
                  onClick={() => setAddModalOpen(true)}
                  className="btn-filled-primary inline-flex h-11 items-center gap-2 rounded-full px-5 text-[0.8125rem] font-semibold"
                >
                  <Plus className="h-4 w-4" />
                  {t.servers.addConfig}
                </motion.button>
                <motion.button
                  type="button"
                  whileTap={{ scale: 0.95 }}
                  onClick={importFromClipboard}
                  className="btn-secondary inline-flex h-11 items-center gap-2 rounded-full px-5 text-[0.8125rem] font-medium"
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
                <div key={key} className="content-card relative flex shrink-0 flex-col">
                  {/* Subscription header */}
                  <div className="flex items-start justify-between gap-2 px-4 py-3">
                    <button
                      type="button"
                      onClick={() => toggleSubCollapsed(key)}
                      aria-expanded={!isCollapsed}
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
                          <span className="rounded-tag bg-surface-subtle px-1.5 py-0.5 text-[0.6875rem] font-medium tabular-nums text-ink-2">
                            {items.length}
                          </span>
                          {sub?.hide_settings && (
                            <span title={t.servers.lockedHint} className="text-ink-3">
                              <Lock className="h-3.5 w-3.5" />
                            </span>
                          )}
                          {sub?.encrypted && (
                            <span title={t.servers.encryptedHint} className="text-ink-3">
                              <KeyRound className="h-3.5 w-3.5" />
                            </span>
                          )}
                          {isCollapsed && sub?.announce && (
                            <span
                              title={privacy ? "••••••" : sanitizeDisplayText(sub.announce)}
                              className="text-accent-2"
                            >
                              <Info className="h-3.5 w-3.5" />
                            </span>
                          )}
                        </div>
                        {sub && (
                          <div className="mt-0.5 flex flex-wrap items-center gap-x-2 gap-y-0.5 text-[0.6875rem] text-ink-3">
                            <span>
                              {t.servers.updated} {formatRelativeTime(sub.last_updated_at, t.servers.never, lang)}
                            </span>
                            <span>·</span>
                            <span>
                              {t.servers.autoUpdate}:{" "}
                              {sub.enabled
                                ? formatInterval(settings.auto_update_interval_minutes, t.servers.off, lang)
                                : t.servers.off}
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
                          type="button"
                          disabled={refreshingSubIds.has(sub.id)}
                          onClick={() => void handleRefreshSub(sub.id)}
                          title={t.servers.refreshSub}
                          aria-label={t.servers.refreshSub}
                          className="hit-target flex items-center justify-center rounded-full text-ink-2 hover:bg-surface-hover hover:text-ink disabled:opacity-60"
                        >
                          {refreshingSubIds.has(sub.id) ? (
                            <ExpressiveLoader size={16} color="var(--accent)" />
                          ) : (
                            <RefreshCw className="h-4 w-4" />
                          )}
                        </button>
                        <button
                          type="button"
                          disabled={isPingingAll || pingingSubIds.has(sub.id) || items.length === 0}
                          onClick={() => void pingAll(sub.id)}
                          title={t.servers.pingSub}
                          aria-label={t.servers.pingSub}
                          className="hit-target flex items-center justify-center rounded-full text-ink-2 hover:bg-surface-hover hover:text-[var(--sem-green)] disabled:opacity-40"
                        >
                          <Activity className="h-4 w-4" />
                        </button>
                        <button
                          type="button"
                          onClick={(e) => {
                            activeSubAnchorRef.current = e.currentTarget;
                            setSubMenuId(subMenuId === sub.id ? null : sub.id);
                          }}
                          title={t.servers.subMenu}
                          aria-label={t.servers.subMenu}
                          aria-haspopup="menu"
                          aria-expanded={subMenuId === sub.id}
                          className="hit-target flex items-center justify-center rounded-full text-ink-2 hover:bg-surface-hover hover:text-ink"
                        >
                          <MoreHorizontal className="h-4 w-4" />
                        </button>
                      </div>
                    )}
                  </div>

                  {sub && (ui || (!isCollapsed && sub.announce) || sub.last_error) && (
                    <div className="flex flex-col gap-2 border-t border-line-subtle px-4 py-2.5">
                      {ui && (
                        <div className="flex flex-col gap-1">
                          <div className="flex items-center justify-between text-[0.6875rem] text-ink-2">
                            <span className="font-mono tabular-nums">
                              {formatBytes(used)} / {total > 0 ? formatBytes(total) : "∞"}
                            </span>
                            <span className="tabular-nums">
                              {t.servers.expires}: {formatExpire(ui.expire, lang)}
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
                      {!isCollapsed && sub.announce && (
                        <div className="callout-info flex items-start gap-2 break-words rounded-field px-3 py-2 text-[0.75rem] leading-relaxed [overflow-wrap:anywhere]">
                          <Info
                            className={`mt-0.5 h-3.5 w-3.5 shrink-0 ${
                              theme === "liquid-fluid" ? "text-ink-2" : "text-accent-2"
                            }`}
                          />
                          <span className="min-w-0 flex-1">
                            {privacy ? "••••••" : sanitizeDisplayText(sub.announce)}
                          </span>
                        </div>
                      )}
                      {sub.last_error && (
                        <div
                          className={`badge-error break-words rounded-field px-3 py-2 text-[0.75rem] [overflow-wrap:anywhere] ${
                            privacy ? "" : "selectable"
                          }`}
                        >
                          {privacy ? t.logs.privacyHiddenHint : formatBackendMessage(sub.last_error, t)}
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
                        <div
                          role="list"
                          aria-label={sub ? maskSensitive(sub.name, privacy, t.servers.hiddenSubscription) : t.servers.manualGroup}
                          className={`m3-group-list ${theme === "liquid-fluid" ? "p-3" : "p-2.5"}`}
                        >
                          {items.length === 0 ? (
                            <p className="py-3 text-center text-[0.6875rem] text-ink-3">
                              {t.servers.noMatching}
                            </p>
                          ) : (
                            items.map((srv, idx) => {
                              const isConnectedHere = isConnected && connection.server_id === srv.id;
                              const isSmartCandidate =
                                settings.smart_select && activeServer?.id === srv.id && !isConnectedHere;
                              const isSelected =
                                (!settings.smart_select && settings.active_server_id === srv.id) ||
                                isConnectedHere;
                              const isPinging = pingingIds.has(srv.id);
                              const { flag, label } = extractFlag(srv.name);
                              const displayName = maskSensitive(
                                label,
                                privacy,
                                `${t.servers.serverMask} #${idx + 1}`,
                              );
                              const locked = sub?.hide_settings ?? false;
                              const tone = pingTone(srv.ping_ms, srv.ping_error);
                              const pingColor =
                                tone === "green"
                                  ? "var(--sem-green)"
                                  : tone === "orange"
                                    ? "var(--sem-orange)"
                                    : tone === "red"
                                      ? "var(--sem-red)"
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
                                  role="listitem"
                                  className={`m3-group-item group flex items-center justify-between gap-2 ${
                                    theme === "liquid-fluid"
                                      ? "fluid-server-capsule px-3.5 py-2.5"
                                      : "px-3 py-2"
                                  } ${isSelected ? "m3-group-item-selected" : ""}`}
                                >
                                  <button
                                    type="button"
                                    data-server-row-btn
                                    aria-pressed={isSelected}
                                    title={t.servers.doubleClickConnect}
                                    onClick={(e) => {
                                      if (e.detail > 1) return;
                                      void selectServer(srv.id, false);
                                    }}
                                    onDoubleClick={() => void connectToServer(srv.id)}
                                    onKeyDown={(e) => {
                                      if (e.key === "Enter") {
                                        e.preventDefault();
                                        if (isSelected) void connectToServer(srv.id);
                                        else void selectServer(srv.id, false);
                                      } else if (
                                        e.key === "ArrowDown" ||
                                        e.key === "ArrowUp" ||
                                        e.key === "Home" ||
                                        e.key === "End"
                                      ) {
                                        const listEl = e.currentTarget.closest('[role="list"]');
                                        if (!listEl) return;
                                        const btns = Array.from(
                                          listEl.querySelectorAll<HTMLButtonElement>(
                                            "[data-server-row-btn]",
                                          ),
                                        );
                                        const curIdx = btns.indexOf(e.currentTarget);
                                        if (curIdx === -1 || btns.length === 0) return;
                                        e.preventDefault();
                                        const nextIdx =
                                          e.key === "ArrowDown"
                                            ? Math.min(btns.length - 1, curIdx + 1)
                                            : e.key === "ArrowUp"
                                              ? Math.max(0, curIdx - 1)
                                              : e.key === "Home"
                                                ? 0
                                                : btns.length - 1;
                                        btns[nextIdx]?.focus();
                                      }
                                    }}
                                    className="flex min-w-0 flex-1 cursor-pointer items-center gap-3 text-left focus:outline-none active:scale-[0.99]"
                                  >
                                    <span
                                      className={`relative flex h-8 w-8 shrink-0 items-center justify-center rounded-full text-[0.9375rem] ${
                                        isSelected
                                          ? "bg-[color-mix(in_srgb,currentColor_12%,transparent)]"
                                          : "bg-surface-subtle"
                                      }`}
                                    >
                                      {privacy ? (
                                        <Globe className="h-4 w-4 text-ink-2" />
                                      ) : flag ? (
                                        <FlagIcon flag={flag} className="h-5 w-5" />
                                      ) : (
                                        <Globe className="h-4 w-4 text-accent-2" strokeWidth={1.85} />
                                      )}
                                      {isConnectedHere && (
                                        <span
                                          className={`absolute -bottom-0.5 -right-0.5 h-2.5 w-2.5 rounded-full border-2 ${
                                            theme === "liquid-fluid"
                                              ? "border-[var(--canvas-solid)]"
                                              : "border-[var(--surface-row)]"
                                          }`}
                                          style={{
                                            backgroundColor: "var(--sem-green)",
                                            boxShadow:
                                              theme === "liquid-fluid"
                                                ? "0 0 6px color-mix(in srgb, var(--sem-green) 70%, transparent)"
                                                : undefined,
                                          }}
                                          aria-label={t.servers.connectedBadge}
                                        />
                                      )}
                                    </span>
                                    <div className="min-w-0 flex-1">
                                      <div className="flex min-w-0 items-center gap-1.5">
                                        <span className="truncate text-[0.875rem] font-medium text-ink">
                                          {displayName}
                                        </span>
                                        {isConnectedHere && (
                                          <span className="badge-ok shrink-0 rounded-full px-2 py-0.5 text-[0.6875rem] font-semibold leading-none">
                                            {t.servers.connectedBadge}
                                          </span>
                                        )}
                                        {isSmartCandidate && (
                                          <span className="badge-info shrink-0 rounded-full px-2 py-0.5 text-[0.6875rem] font-semibold leading-none">
                                            {t.servers.smartCandidate}
                                          </span>
                                        )}
                                      </div>
                                      <div className="flex min-w-0 items-center gap-1.5 font-mono text-[0.75rem] text-ink-3">
                                        <span className="truncate">{protocolTag(srv)}</span>
                                        {((srv.config.kind === "vless" || srv.config.kind === "trojan")
                                          ? srv.config.tls.insecure
                                          : srv.config.kind === "hysteria2"
                                            ? srv.config.insecure
                                            : false) && (
                                          <span
                                            title={t.servers.insecureTlsHint}
                                            className="badge-warn shrink-0 rounded-full px-1.5 py-0.5 font-sans text-[0.6875rem] font-semibold leading-none tracking-wide"
                                          >
                                            {t.servers.insecureBadge}
                                          </span>
                                        )}
                                      </div>
                                    </div>
                                  </button>

                                  {/* In-flow hover/focus actions so long server names truncate cleanly */}
                                  <div className="m3-hover-actions hidden shrink-0 items-center rounded-full p-0.5 shadow-sm group-focus-within:flex group-hover:flex">
                                    <button
                                      type="button"
                                      onClick={() => pingServer(srv.id)}
                                      title={t.servers.ping}
                                      aria-label={t.servers.ping}
                                      className="flex h-8 w-8 items-center justify-center rounded-full text-ink-2 hover:bg-surface-hover hover:text-[var(--sem-green)]"
                                    >
                                      <Activity className="h-3.5 w-3.5" />
                                    </button>
                                    {!locked && (
                                      <>
                                        <button
                                          type="button"
                                          onClick={() => openConfigPreview(srv.id)}
                                          title={t.servers.inspectConfig}
                                          aria-label={t.servers.inspectConfig}
                                          className="flex h-8 w-8 items-center justify-center rounded-full text-ink-2 hover:bg-surface-hover hover:text-ink"
                                        >
                                          <FileCode2 className="h-3.5 w-3.5" />
                                        </button>
                                        <button
                                          type="button"
                                          onClick={async () => {
                                            try {
                                              const raw =
                                                srv.raw_uri ||
                                                (await api.getServerRawConfig(srv.id));
                                              const res = await copyTextSafe(raw);
                                              if (res.ok) pushToast("success", t.servers.uriCopied);
                                              else pushToast("error", t.errors.clipboardWriteFailed);
                                            } catch (e) {
                                              pushToast("error", String(e));
                                            }
                                          }}
                                          title={t.servers.copyUri}
                                          aria-label={t.servers.copyUri}
                                          className="flex h-8 w-8 items-center justify-center rounded-full text-ink-2 hover:bg-surface-hover hover:text-ink"
                                        >
                                          <Copy className="h-3.5 w-3.5" />
                                        </button>
                                        <button
                                          type="button"
                                          onClick={() =>
                                            void deleteServer(
                                              srv.id,
                                              t.servers.serverDeleted.replace("{name}", displayName),
                                              t.common.undo,
                                            )
                                          }
                                          title={t.servers.delete}
                                          aria-label={t.servers.delete}
                                          className="flex h-8 w-8 items-center justify-center rounded-full text-ink-2 hover:bg-[var(--sem-red-soft)] hover:text-[var(--sem-red-fg)]"
                                        >
                                          <Trash2 className="h-3.5 w-3.5" />
                                        </button>
                                      </>
                                    )}
                                  </div>

                                  <div className="flex shrink-0 items-center gap-1.5">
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
                                            <span className="text-[0.6875rem] opacity-75">{methodBadge}</span>
                                          )}
                                        </>
                                      ) : (
                                        t.servers.pingUnavailable
                                      )}
                                    </span>
                                    <span className="flex h-4 w-4 shrink-0 items-center justify-center">
                                      {isConnectedHere ? (
                                        <span
                                          className="h-2 w-2 rounded-full"
                                          style={{ backgroundColor: "var(--sem-green)" }}
                                        />
                                      ) : isSelected ? (
                                        <Check className="h-3.5 w-3.5 text-current opacity-85" strokeWidth={2.5} />
                                      ) : null}
                                    </span>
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

      {/* Shared portal menu for subscription `...` actions */}
      <FloatingMenu
        open={Boolean(activeMenuSub)}
        anchorRef={activeSubAnchorRef}
        onClose={() => setSubMenuId(null)}
        ariaLabel={t.servers.subMenu}
        className="w-56"
      >
        {activeMenuSub && (
          <>
            <div className="flex items-center justify-between px-2.5 py-1">
              <span className="text-[0.6875rem] font-medium text-ink-3">{t.servers.sortBy}</span>
              {activeMenuSub.sort_field && (
                <button
                  type="button"
                  role="menuitem"
                  onClick={() => {
                    void setSubscriptionSort(activeMenuSub.id, null, null);
                    setSubMenuId(null);
                  }}
                  className="text-[0.6875rem] font-medium text-accent hover:underline"
                >
                  {t.servers.sortResetGlobal}
                </button>
              )}
            </div>
            {(["added", "name", "ping", "protocol"] as ServerSortField[]).map((f) => {
              const effectiveField = activeMenuSub.sort_field ?? sortField;
              const effectiveDir = activeMenuSub.sort_direction ?? sortDir;
              const active = effectiveField === f;
              return (
                <button
                  key={f}
                  type="button"
                  role="menuitem"
                  onClick={() => handleSubSort(activeMenuSub, f)}
                  className={`flex h-9 items-center justify-between rounded-[0.625rem] px-2.5 text-[0.75rem] transition-colors ${
                    active
                      ? "prism-option-selected"
                      : "text-ink hover:bg-surface-hover"
                  }`}
                >
                  <span>{sortLabel(f)}</span>
                  {active && (
                    <span className="text-[0.6875rem] font-semibold">
                      {effectiveDir === "asc" ? "↑" : "↓"}
                    </span>
                  )}
                </button>
              );
            })}
            <div className="my-1 h-px bg-line-subtle" />
            <button
              type="button"
              role="menuitem"
              onClick={() => {
                setSubMenuId(null);
                setEditingSubscriptionId(activeMenuSub.id);
              }}
              className="flex h-9 items-center gap-2 rounded-[0.625rem] px-2.5 text-[0.75rem] text-ink hover:bg-surface-hover"
            >
              <Pencil className="h-3.5 w-3.5 text-ink-2" />
              {t.servers.editSub}
            </button>
            <button
              type="button"
              role="menuitem"
              onClick={async () => {
                const urlToCopy = activeMenuSub.url;
                setSubMenuId(null);
                const res = await copyTextSafe(urlToCopy);
                if (res.ok) pushToast("success", t.servers.subUrlCopied);
                else pushToast("error", t.errors.clipboardWriteFailed);
              }}
              className="flex h-9 items-center gap-2 rounded-[0.625rem] px-2.5 text-[0.75rem] text-ink hover:bg-surface-hover"
            >
              <Copy className="h-3.5 w-3.5 text-ink-2" />
              {t.servers.copySubUrl}
            </button>
            {activeMenuSub.web_page_url && isValidHttpUrl(activeMenuSub.web_page_url) && (
              <button
                type="button"
                role="menuitem"
                onClick={async () => {
                  const urlToCopy = activeMenuSub.web_page_url!;
                  setSubMenuId(null);
                  const res = await copyTextSafe(urlToCopy);
                  if (res.ok) pushToast("success", t.servers.webPageCopied);
                  else pushToast("error", t.errors.clipboardWriteFailed);
                }}
                className="flex h-9 items-center gap-2 rounded-[0.625rem] px-2.5 text-[0.75rem] text-ink hover:bg-surface-hover"
              >
                <Globe className="h-3.5 w-3.5 text-ink-2" />
                {t.servers.copyWebPage}
              </button>
            )}
            {activeMenuSub.support_url && isValidHttpUrl(activeMenuSub.support_url) && (
              <button
                type="button"
                role="menuitem"
                onClick={async () => {
                  const urlToCopy = activeMenuSub.support_url!;
                  setSubMenuId(null);
                  const res = await copyTextSafe(urlToCopy);
                  if (res.ok) pushToast("success", t.servers.supportUrlCopied);
                  else pushToast("error", t.errors.clipboardWriteFailed);
                }}
                className="flex h-9 items-center gap-2 rounded-[0.625rem] px-2.5 text-[0.75rem] text-ink hover:bg-surface-hover"
              >
                <Info className="h-3.5 w-3.5 text-ink-2" />
                {t.servers.copySupportUrl}
              </button>
            )}
            {activeMenuSub.announce_url && isValidHttpUrl(activeMenuSub.announce_url) && (
              <button
                type="button"
                role="menuitem"
                onClick={async () => {
                  const urlToCopy = activeMenuSub.announce_url!;
                  setSubMenuId(null);
                  const res = await copyTextSafe(urlToCopy);
                  if (res.ok) pushToast("success", t.servers.announceUrlCopied);
                  else pushToast("error", t.errors.clipboardWriteFailed);
                }}
                className="flex h-9 items-center gap-2 rounded-[0.625rem] px-2.5 text-[0.75rem] text-ink hover:bg-surface-hover"
              >
                <Copy className="h-3.5 w-3.5 text-ink-2" />
                {t.servers.copyAnnounceUrl}
              </button>
            )}
            <button
              type="button"
              role="menuitem"
              onClick={() => {
                setSubMenuId(null);
                setActiveTab("settings", "subscriptions");
              }}
              className="flex h-9 items-center rounded-[0.625rem] px-2.5 text-[0.75rem] text-ink hover:bg-surface-hover"
            >
              {t.servers.subSettings}
            </button>
            <div className="my-1 h-px bg-line-subtle" />
            <button
              type="button"
              role="menuitem"
              onClick={() => {
                const target = activeMenuSub;
                setSubMenuId(null);
                setDeleteSubTarget(target);
              }}
              className="flex h-9 items-center gap-2 rounded-[0.625rem] px-2.5 text-[0.75rem] text-[var(--sem-red-fg)] hover:bg-[var(--sem-red-soft)]"
            >
              <Trash2 className="h-3.5 w-3.5" />
              {t.servers.delete}
            </button>
          </>
        )}
      </FloatingMenu>

      {/* ── RIGHT COLUMN: Mode Dropdown + Single-Geometry Connect Hero + Effective Core + Ping Test ── */}
      <aside
        className={`content-card flex h-full min-h-0 min-w-0 flex-col items-center justify-between gap-3 overflow-y-auto rounded-panel p-4 md:p-5 ${
          theme === "liquid-fluid" ? "overflow-x-hidden" : ""
        }`}
      >
        <div className="relative w-full shrink-0">
          <button
            ref={modeBtnRef}
            type="button"
            onClick={() => setModeMenuOpen((v) => !v)}
            aria-haspopup="menu"
            aria-expanded={modeMenuOpen}
            className={`m3-tonal-trigger flex h-12 w-full items-center justify-between text-left ${
              theme === "material3" ? "rounded-2xl px-4" : "rounded-full px-5"
            }`}
          >
            <div className="min-w-0 flex-1 pr-2">
              <div className="truncate text-[0.8125rem] font-semibold text-ink">
                {modeLabel(settings.transport_mode)} · {settings.core_backend}
              </div>
              <div className="truncate text-[0.6875rem] text-ink-3">{t.servers.transportAndCore}</div>
            </div>
            <motion.span animate={{ rotate: modeMenuOpen ? 180 : 0 }} transition={tokens.effectsFast}>
              <ChevronDown className="h-4 w-4 text-ink-2" />
            </motion.span>
          </button>

          <FloatingMenu
            open={modeMenuOpen}
            anchorRef={modeBtnRef}
            onClose={() => setModeMenuOpen(false)}
            matchWidth
            ariaLabel={t.servers.transportAndCore}
            className="gap-1 p-2"
          >
            <span className="px-2.5 pt-1 text-[0.75rem] font-medium text-ink-3">
              {t.servers.mode}
            </span>
            {modes.map((m) => (
              <button
                key={m.id}
                type="button"
                role="menuitem"
                onClick={() => {
                  updateSettings({ transport_mode: m.id }, true);
                  setModeMenuOpen(false);
                }}
                className="flex h-10 items-center justify-between rounded-[0.625rem] px-2.5 text-left hover:bg-surface-hover"
              >
                <div className="flex flex-col">
                  <span className="text-[0.75rem] font-medium text-ink">{m.label}</span>
                  <span className="text-[0.6875rem] text-ink-3">{m.desc}</span>
                </div>
                {settings.transport_mode === m.id && <Check className="h-4 w-4 text-accent" />}
              </button>
            ))}
            <div className="my-1 h-px bg-line-subtle" />
            <span className="px-2.5 text-[0.75rem] font-medium text-ink-3">
              {t.servers.coreBackend}
            </span>
            {CORES.map((c) => {
              const info = cores.find((x) => x.backend === c.id);
              return (
                <button
                  key={c.id}
                  type="button"
                  role="menuitem"
                  onClick={() => {
                    updateSettings({ core_backend: c.id }, true);
                    setModeMenuOpen(false);
                  }}
                  className="flex h-9 items-center justify-between rounded-[0.625rem] px-2.5 hover:bg-surface-hover"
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
              type="button"
              role="menuitem"
              onClick={() => {
                setModeMenuOpen(false);
                setActiveTab("settings", "cores");
              }}
              className="btn-secondary mt-1 flex h-9 items-center justify-center rounded-full text-[0.75rem] font-medium"
            >
              {t.servers.manageCores}
            </button>
          </FloatingMenu>
        </div>

        {/* Center: Single-Source-of-Truth Parametric Connect Hero */}
        <div className="flex w-full shrink-0 flex-col items-center gap-2.5 py-1">
          <ConnectHeroButton
            status={connection.status}
            isBusy={isConnecting}
            hasServer={Boolean(activeServer)}
            label={isConnected ? t.servers.connected : connecting ? t.servers.connecting : t.servers.connect}
            cancelLabel={t.servers.cancelConnecting}
            onClick={toggleConnect}
          />

          <div className="flex w-full max-w-[10.5rem] flex-col items-center gap-1">
            <ConnectionUptime connectedAt={connectedAt} isConnected={isConnected} />
            {connecting && <WavyProgress indeterminate color="var(--sem-orange)" theme={theme} />}
          </div>

          <div className="flex w-full flex-col items-center gap-1.5 text-center">
            {(() => {
              const activeFlagInfo =
                !settings.smart_select && !privacy && activeServer
                  ? extractFlag(activeServer.name)
                  : null;
              return (
                <div
                  className={`flex max-w-full items-center gap-1.5 rounded-full px-3 py-1 ${
                    theme === "material3"
                      ? "bg-[var(--surface-container-high)]"
                      : "fluid-glass-pill"
                  }`}
                >
                  {settings.smart_select ? (
                    <Sparkles className="h-3.5 w-3.5 shrink-0 text-accent-2" />
                  ) : activeFlagInfo?.flag ? (
                    <FlagIcon flag={activeFlagInfo.flag} className="h-4 w-4" />
                  ) : (
                    <Globe className="h-3.5 w-3.5 shrink-0 text-accent-2" />
                  )}
                  <span className="truncate text-[0.75rem] font-medium text-ink">
                    {settings.smart_select
                      ? t.servers.smartSelect
                      : activeServer
                        ? maskSensitive(activeFlagInfo?.label ?? activeServer.name, privacy)
                        : t.servers.noServerSelected}
                  </span>
                </div>
              );
            })()}
            {activeServer && (
              <span className="font-mono text-[0.6875rem] tracking-wide text-ink-3">
                {theme === "liquid-fluid"
                  ? protocolTag(activeServer).replace(/\s*\/\s*/g, " · ")
                  : protocolTag(activeServer)}
              </span>
            )}
            <div className="flex flex-wrap items-center justify-center gap-1.5">
              {effectiveCorePreview !== settings.core_backend && (
                <span className="badge-info inline-flex items-center gap-1 rounded-full px-2.5 py-0.5 text-[0.6875rem] font-medium">
                  <Info className="h-3 w-3 shrink-0" />
                  {t.servers.effectiveCore}: {effectiveCorePreview}
                </span>
              )}
              {(() => {
                const ks = snapshot.kill_switch;
                const pill = ks.blocking_traffic
                  ? {
                      cls: "badge-error",
                      icon: ShieldAlert,
                      text: t.killSwitch.pillBlocking,
                    }
                  : ks.armed
                    ? {
                        cls: "badge-ok",
                        icon: ShieldCheck,
                        text:
                          ks.armed_mode === "always_on"
                            ? t.killSwitch.pillStrict
                            : t.killSwitch.pillProtected,
                      }
                    : ks.mode === "session"
                      ? {
                          cls: "badge-info",
                          icon: Shield,
                          text: t.killSwitch.pillStandby,
                        }
                      : {
                          cls:
                            theme === "material3"
                              ? "bg-[var(--surface-container-high)] text-ink-3 hover:text-ink"
                              : "fluid-glass-pill fluid-glass-pill-hover text-ink-2 hover:text-ink",
                          icon: Shield,
                          text: t.killSwitch.pillOff,
                        };
                const KsIcon = pill.icon;
                return (
                  <button
                    type="button"
                    onClick={() => setActiveTab("settings", "tunnel")}
                    title={t.killSwitch.openSettingsHint}
                    className={`inline-flex items-center gap-1.5 rounded-full px-2.5 py-0.5 text-[0.6875rem] font-medium transition-opacity hover:opacity-90 ${pill.cls}`}
                  >
                    <KsIcon className="h-3 w-3 shrink-0" />
                    <span>{pill.text}</span>
                  </button>
                );
              })()}
            </div>
          </div>
        </div>

        {/* Bottom: Ping Test + Live Speed + Actionable Warnings/Errors */}
        <div className="flex w-full min-w-0 shrink-0 flex-col gap-2.5">
          {tunConflict && (
            <div className="badge-warn flex min-w-0 flex-col gap-2 rounded-row p-2.5 text-[0.75rem]">
              <div className="flex items-start gap-2">
                <AlertCircle className="mt-0.5 h-3.5 w-3.5 shrink-0" />
                <span className="break-words [overflow-wrap:anywhere]">{t.servers.tunDisabledWarning}</span>
              </div>
              <button
                type="button"
                onClick={() => updateSettings({ advanced: { tun_enabled: true } }, true)}
                className="btn-secondary inline-flex h-8 items-center justify-center rounded-full px-3 text-[0.75rem] font-semibold"
              >
                {t.servers.enableTun}
              </button>
            </div>
          )}

          <motion.button
            type="button"
            whileTap={{ scale: 0.96, transition: tokens.spatialFast }}
            disabled={isTargetPinging || !targetPingServer}
            title={
              targetPingServer?.ping_error ??
              (theme === "liquid-fluid" ? `${t.servers.pingTest} (${pingTypeLabel})` : undefined)
            }
            onClick={() => targetPingServer && pingServer(targetPingServer.id)}
            className={
              theme === "liquid-fluid"
                ? "btn-secondary flex h-11 w-full items-center justify-between gap-2 rounded-full px-4"
                : "btn-tonal-primary flex min-h-[2.75rem] w-full items-center justify-center gap-2 rounded-full px-4 py-1.5"
            }
          >
            {theme === "liquid-fluid" ? (
              <>
                <span className="flex min-w-0 items-center gap-2">
                  {isTargetPinging ? (
                    <ExpressiveLoader size={15} color="var(--accent)" />
                  ) : (
                    <Activity className="h-4 w-4 shrink-0 text-ink-2" strokeWidth={1.9} />
                  )}
                  <span className="truncate text-[0.8125rem] font-semibold text-ink">
                    {t.servers.pingTest}
                  </span>
                </span>
                {(() => {
                  const hasPing =
                    targetPingServer?.ping_ms !== null && targetPingServer?.ping_ms !== undefined;
                  const hasErr = Boolean(targetPingServer?.ping_error);
                  const tone =
                    hasPing || hasErr
                      ? pingTone(
                          targetPingServer?.ping_ms ?? null,
                          targetPingServer?.ping_error ?? null,
                        )
                      : null;
                  const readoutColor =
                    tone === "green"
                      ? "var(--sem-green)"
                      : tone === "orange"
                        ? "var(--sem-orange)"
                        : tone === "red"
                          ? "var(--sem-red)"
                          : undefined;
                  return (
                    <span
                      className="shrink-0 truncate font-mono text-[0.6875rem] font-medium tabular-nums text-ink-3"
                      style={readoutColor ? { color: readoutColor } : undefined}
                    >
                      {hasPing
                        ? `${targetPingServer.ping_ms}ms`
                        : hasErr
                          ? t.servers.pingUnavailable
                          : pingTypeLabel}
                    </span>
                  );
                })()}
              </>
            ) : (
              <>
                {isTargetPinging ? (
                  <ExpressiveLoader size={16} />
                ) : (
                  <Activity className="h-4 w-4 shrink-0" strokeWidth={2} />
                )}
                <span className="flex flex-col items-center leading-tight">
                  <span className="text-[0.8125rem] font-semibold">{t.servers.pingTest}</span>
                  <span className="text-[0.6875rem] font-medium opacity-80">
                    {pingTypeLabel}
                    {pingResultSuffix}
                  </span>
                </span>
              </>
            )}
          </motion.button>

          <LiveTrafficPill />

          {selectedCoreInfo && !selectedCoreInfo.available && (
            <div className="badge-warn flex min-w-0 flex-col gap-2 rounded-row p-3 text-[0.6875rem]">
              <div className="flex items-start gap-2">
                <AlertCircle className="mt-0.5 h-4 w-4 shrink-0" />
                <span className="break-words [overflow-wrap:anywhere]">
                  {effectiveCorePreview} {t.servers.missingBinary}
                </span>
              </div>
              <button
                type="button"
                onClick={() => downloadCore(effectiveCorePreview)}
                className="btn-secondary inline-flex h-9 items-center justify-center gap-1.5 rounded-full font-semibold"
              >
                <Download className="h-3.5 w-3.5" />
                {t.servers.download} {effectiveCorePreview}
              </button>
            </div>
          )}

          {connection.error && (
            <div className="badge-error flex max-h-32 min-w-0 w-full flex-col gap-2 overflow-y-auto rounded-row p-2.5 text-[0.6875rem]">
              <p
                className={`break-words leading-relaxed [overflow-wrap:anywhere] ${
                  privacy ? "" : "selectable"
                }`}
              >
                {privacy
                  ? t.logs.privacyHiddenHint
                  : sanitizeDisplayText(formatBackendMessage(connection.error, t))}
              </p>
              {connection.needs_tun_privilege && platform === "linux" && (
                <button
                  type="button"
                  disabled={isSettingUpPrivileges}
                  onClick={() => setupLinuxPrivileges()}
                  className="btn-secondary inline-flex h-8 shrink-0 items-center justify-center gap-1.5 rounded-full px-3 font-semibold"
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
                  type="button"
                  disabled={isSettingUpPrivileges}
                  onClick={() => setupLinuxPrivileges()}
                  className="btn-secondary inline-flex h-8 shrink-0 items-center justify-center gap-1.5 rounded-full px-3 font-semibold"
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

      <ConfirmDialog
        open={Boolean(deleteSubTarget)}
        danger
        title={t.servers.deleteSubConfirmTitle}
        description={t.servers.deleteSubConfirmDesc.replace(
          "{name}",
          deleteSubTarget
            ? maskSensitive(deleteSubTarget.name, privacy, t.servers.hiddenSubscription)
            : "",
        )}
        confirmLabel={t.servers.delete}
        cancelLabel={t.addModal.cancel}
        onCancel={() => setDeleteSubTarget(null)}
        onConfirm={async () => {
          const target = deleteSubTarget;
          setDeleteSubTarget(null);
          if (target) await deleteSubscription(target.id);
        }}
      />
    </div>
  );
}
