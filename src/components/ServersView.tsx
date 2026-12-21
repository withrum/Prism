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
  Loader2,
  Lock,
  MoreHorizontal,
  Plus,
  Power,
  RefreshCw,
  Search,
  Sparkles,
  Trash2,
  Wifi,
} from "lucide-react";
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
  transportLabel,
} from "../lib/format";
import { usePrismStore } from "../store/usePrismStore";
import type { CoreBackend, ServerNode, ServerSortField, Subscription, TransportMode } from "../types/prism";

const MODES: { id: TransportMode; label: string; desc: string }[] = [
  { id: "tun_proxy", label: "Mixed", desc: "TUN + Proxy" },
  { id: "proxy_only", label: "Proxy", desc: "SOCKS5 / HTTP only" },
  { id: "tun_only", label: "TUN", desc: "System tunnel only" },
];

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
  const setAddModalOpen = usePrismStore((s) => s.setAddModalOpen);
  const importFromClipboard = usePrismStore((s) => s.importFromClipboard);
  const openConfigPreview = usePrismStore((s) => s.openConfigPreview);
  const setActiveTab = usePrismStore((s) => s.setActiveTab);
  const downloadCore = usePrismStore((s) => s.downloadCore);
  const pushToast = usePrismStore((s) => s.pushToast);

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
    const t = setInterval(() => setNow(Date.now()), 1000);
    return () => clearInterval(t);
  }, [isConnected]);

  if (!snapshot) return null;
  const { servers, subscriptions, settings, connection, cores } = snapshot;
  const privacy = settings.privacy_mode;
  const sortField = settings.sort_field;
  const sortDir = settings.sort_direction;
  const pingDisplay = settings.ping.display_mode;

  const sortServers = (list: ServerNode[]) => {
    const dir = sortDir === "asc" ? 1 : -1;
    return [...list].sort((a, b) => {
      switch (sortField) {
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
        items: sortServers(servers.filter((s) => s.subscription_id === sub.id && matchSearch(s))),
      }),
    );
    const manual = sortServers(servers.filter((s) => s.subscription_id === null && matchSearch(s)));
    if (manual.length > 0 || (subscriptions.length === 0 && servers.length === 0)) {
      if (manual.length > 0) groups.push({ key: "manual", sub: null, items: manual });
    }
    return groups;
  }, [servers, subscriptions, q, sortField, sortDir]);

  const activeServer = settings.smart_select
    ? [...servers].filter((s) => s.ping_ms !== null).sort((a, b) => (a.ping_ms ?? 9e9) - (b.ping_ms ?? 9e9))[0] ?? servers[0]
    : servers.find((s) => s.id === settings.active_server_id) ?? servers[0];

  const selectedCoreInfo = cores.find((c) => c.backend === settings.core_backend);
  const connecting = connection.status === "connecting" || isConnecting;
  const accentColor = isConnected
    ? "#30D158"
    : connecting
      ? "#FF9F0A"
      : connection.status === "error"
        ? "#FF453A"
        : "#0A84FF";

  const handleSort = (field: ServerSortField) => {
    if (sortField === field) {
      updateSettings({ sort_direction: sortDir === "asc" ? "desc" : "asc" });
    } else {
      updateSettings({ sort_field: field, sort_direction: "asc" });
    }
    setListMenuOpen(false);
  };

  const handleRefreshSub = async (id: string) => {
    setRefreshingSubId(id);
    await refreshSubscription(id);
    setRefreshingSubId(null);
  };

  const allGroupIds = grouped.map((g) => g.key);

  return (
    <div className="grid min-h-0 flex-1 grid-cols-1 gap-4 lg:grid-cols-[minmax(0,1fr)_310px]">
      {/* ── LEFT COLUMN: Search + Collapsible Subscription Cards & Server Rows ── */}
      <div className="flex min-h-0 flex-col gap-3">
        {/* Search & actions bar */}
        <div className="flex items-center gap-2">
          <div className="relative flex-1">
            <Search className="pointer-events-none absolute left-3.5 top-1/2 h-4 w-4 -translate-y-1/2 text-ink-3" />
            <input
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              placeholder="Search servers..."
              className="content-input h-[44px] w-full pl-10 pr-3 text-[13px] placeholder:text-ink-3"
            />
          </div>

          <motion.button
            whileTap={{ scale: 0.95 }}
            disabled={isPingingAll || servers.length === 0}
            onClick={() => pingAll(null)}
            title="Ping all servers"
            aria-label="Ping all servers"
            className="hit-target flex items-center justify-center rounded-[12px] border border-white/10 bg-[#1C1E27]/95 text-ink-2 hover:bg-[#242732] hover:text-[#30D158] disabled:opacity-40"
          >
            {isPingingAll ? (
              <Loader2 className="h-4 w-4 animate-spin text-[#0A84FF]" />
            ) : (
              <Activity className="h-4 w-4" strokeWidth={1.85} />
            )}
          </motion.button>

          <div className="relative">
            <motion.button
              whileTap={{ scale: 0.95 }}
              onClick={() => setListMenuOpen((v) => !v)}
              title="List options"
              aria-label="List options"
              className="hit-target flex items-center justify-center rounded-[12px] border border-white/10 bg-[#1C1E27]/95 text-ink-2 hover:bg-[#242732] hover:text-ink"
            >
              <MoreHorizontal className="h-4 w-4" strokeWidth={1.85} />
            </motion.button>

            <AnimatePresence>
              {listMenuOpen && (
                <>
                  <div className="fixed inset-0 z-30" onClick={() => setListMenuOpen(false)} />
                  <motion.div
                    initial={{ opacity: 0, y: 4, scale: 0.97 }}
                    animate={{ opacity: 1, y: 0, scale: 1 }}
                    exit={{ opacity: 0, y: 4, scale: 0.97 }}
                    transition={{ duration: 0.14 }}
                    className="glass-regular absolute right-0 top-[50px] z-40 flex w-[200px] flex-col rounded-[14px] p-1.5"
                  >
                    <span className="px-2.5 py-1 text-[11px] font-medium text-ink-3">Sort by</span>
                    {(["added", "name", "ping", "protocol"] as ServerSortField[]).map((f) => (
                      <button
                        key={f}
                        onClick={() => handleSort(f)}
                        className="flex h-[36px] items-center justify-between rounded-[8px] px-2.5 text-[12px] capitalize text-ink hover:bg-white/[0.08]"
                      >
                        <span>{f}</span>
                        {sortField === f && (
                          <span className="text-[11px] text-[#64D2FF]">{sortDir === "asc" ? "↑" : "↓"}</span>
                        )}
                      </button>
                    ))}
                    <div className="my-1 h-px bg-white/10" />
                    <button
                      onClick={() => {
                        setAllSubsCollapsed(allGroupIds, true);
                        setListMenuOpen(false);
                      }}
                      className="flex h-[36px] items-center rounded-[8px] px-2.5 text-[12px] text-ink hover:bg-white/[0.08]"
                    >
                      Collapse all
                    </button>
                    <button
                      onClick={() => {
                        setAllSubsCollapsed(allGroupIds, false);
                        setListMenuOpen(false);
                      }}
                      className="flex h-[36px] items-center rounded-[8px] px-2.5 text-[12px] text-ink hover:bg-white/[0.08]"
                    >
                      Expand all
                    </button>
                    <button
                      onClick={() => {
                        selectServer(null, !settings.smart_select);
                        setListMenuOpen(false);
                      }}
                      className="flex h-[36px] items-center justify-between rounded-[8px] px-2.5 text-[12px] text-ink hover:bg-white/[0.08]"
                    >
                      <span className="flex items-center gap-1.5">
                        <Sparkles className="h-3.5 w-3.5 text-[#64D2FF]" />
                        Smart Select
                      </span>
                      {settings.smart_select && <Check className="h-3.5 w-3.5 text-[#64D2FF]" />}
                    </button>
                  </motion.div>
                </>
              )}
            </AnimatePresence>
          </div>
        </div>

        {/* Scrollable Subscription & Server Cards */}
        <div className="flex min-h-0 flex-1 flex-col gap-3 overflow-y-auto pr-1">
          {servers.length === 0 && subscriptions.length === 0 ? (
            <div className="content-card flex flex-1 flex-col items-center justify-center gap-3 p-8 text-center">
              <div className="flex h-12 w-12 items-center justify-center rounded-full bg-[#0A84FF]/15 text-[#0A84FF]">
                <Globe className="h-6 w-6" strokeWidth={1.75} />
              </div>
              <p className="text-[15px] font-semibold text-ink">No configurations yet</p>
              <p className="max-w-[360px] text-[12px] text-ink-2">
                Add a real subscription URL, VLESS / Hysteria2 / Trojan / WireGuard link, or AmneziaWG config to get started.
              </p>
              <div className="mt-1 flex flex-wrap items-center justify-center gap-2">
                <motion.button
                  whileTap={{ scale: 0.95 }}
                  onClick={() => setAddModalOpen(true)}
                  className="inline-flex h-[44px] items-center gap-2 rounded-full border border-[#0A84FF]/50 bg-[#0A84FF]/25 px-5 text-[12px] font-semibold text-ink hover:bg-[#0A84FF]/35"
                >
                  <Plus className="h-4 w-4" />
                  Add Configuration
                </motion.button>
                <motion.button
                  whileTap={{ scale: 0.95 }}
                  onClick={importFromClipboard}
                  className="inline-flex h-[44px] items-center gap-2 rounded-full border border-white/12 bg-white/[0.06] px-5 text-[12px] font-medium text-ink hover:bg-white/[0.11]"
                >
                  <ClipboardPaste className="h-4 w-4" />
                  Paste from Clipboard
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
                <div key={key} className="content-card flex flex-col overflow-hidden">
                  {/* Subscription / Group Header */}
                  <div className="flex items-start justify-between gap-2 px-4 py-3">
                    <button
                      onClick={() => toggleSubCollapsed(key)}
                      className="flex min-w-0 flex-1 items-start gap-2 text-left"
                    >
                      {isCollapsed ? (
                        <ChevronRight className="mt-1 h-4 w-4 shrink-0 text-ink-3" />
                      ) : (
                        <ChevronDown className="mt-1 h-4 w-4 shrink-0 text-ink-3" />
                      )}
                      <div className="min-w-0 flex-1">
                        <div className="flex flex-wrap items-center gap-2">
                          <span className="truncate text-[14px] font-semibold text-ink">
                            {sub ? maskSensitive(sub.name, privacy, "Hidden Subscription") : "Manual Servers"}
                          </span>
                          <span className="rounded-[6px] bg-white/[0.07] px-1.5 py-0.5 text-[11px] font-medium text-ink-2">
                            {items.length}
                          </span>
                          {sub?.hide_settings && (
                            <span title="Server settings locked" className="text-ink-3">
                              <Lock className="h-3.5 w-3.5" />
                            </span>
                          )}
                        </div>
                        {sub && (
                          <div className="mt-0.5 flex flex-wrap items-center gap-x-2 gap-y-0.5 text-[11px] text-ink-3">
                            <span>Updated {formatRelativeTime(sub.last_updated_at)}</span>
                            <span>·</span>
                            <span>Auto-update: {formatInterval(settings.auto_update_interval_minutes)}</span>
                          </div>
                        )}
                      </div>
                    </button>

                    {sub && (
                      <div className="relative flex shrink-0 items-center">
                        <button
                          onClick={() => handleRefreshSub(sub.id)}
                          title="Refresh subscription"
                          aria-label="Refresh subscription"
                          className="hit-target flex items-center justify-center rounded-full text-ink-2 hover:bg-white/[0.08] hover:text-ink"
                        >
                          <RefreshCw
                            className={`h-4 w-4 ${refreshingSubId === sub.id ? "animate-spin text-[#0A84FF]" : ""}`}
                          />
                        </button>
                        <button
                          onClick={() => pingAll(sub.id)}
                          title="Ping subscription servers"
                          aria-label="Ping subscription servers"
                          className="hit-target flex items-center justify-center rounded-full text-ink-2 hover:bg-white/[0.08] hover:text-[#30D158]"
                        >
                          <Activity className="h-4 w-4" />
                        </button>
                        <button
                          onClick={() => setSubMenuId(subMenuId === sub.id ? null : sub.id)}
                          aria-label="Subscription menu"
                          className="hit-target flex items-center justify-center rounded-full text-ink-2 hover:bg-white/[0.08] hover:text-ink"
                        >
                          <MoreHorizontal className="h-4 w-4" />
                        </button>

                        <AnimatePresence>
                          {subMenuId === sub.id && (
                            <>
                              <div className="fixed inset-0 z-30" onClick={() => setSubMenuId(null)} />
                              <motion.div
                                initial={{ opacity: 0, y: 4, scale: 0.97 }}
                                animate={{ opacity: 1, y: 0, scale: 1 }}
                                exit={{ opacity: 0, y: 4, scale: 0.97 }}
                                transition={{ duration: 0.14 }}
                                className="glass-regular absolute right-0 top-[46px] z-40 flex w-[170px] flex-col rounded-[12px] p-1.5"
                              >
                                <button
                                  onClick={() => {
                                    setSubMenuId(null);
                                    setActiveTab("settings", "subscriptions");
                                  }}
                                  className="flex h-[36px] items-center rounded-[8px] px-2.5 text-[12px] text-ink hover:bg-white/[0.08]"
                                >
                                  Settings
                                </button>
                                <button
                                  onClick={() => {
                                    setSubMenuId(null);
                                    deleteSubscription(sub.id);
                                  }}
                                  className="flex h-[36px] items-center rounded-[8px] px-2.5 text-[12px] text-[#FF8A80] hover:bg-[#FF453A]/15"
                                >
                                  Delete
                                </button>
                              </motion.div>
                            </>
                          )}
                        </AnimatePresence>
                      </div>
                    )}
                  </div>

                  {/* Traffic bar + expiry + announce banner */}
                  {sub && (ui || sub.announce || sub.last_error) && (
                    <div className="flex flex-col gap-2 border-t border-white/[0.05] px-4 py-2.5">
                      {ui && (
                        <div className="flex flex-col gap-1">
                          <div className="flex items-center justify-between text-[11px] text-ink-2">
                            <span className="font-mono">
                              {formatBytes(used)} / {total > 0 ? formatBytes(total) : "∞"}
                            </span>
                            <span>Expires: {formatExpire(ui.expire)}</span>
                          </div>
                          {total > 0 && (
                            <div className="h-1.5 overflow-hidden rounded-full bg-white/[0.09]">
                              <div
                                className="h-full rounded-full transition-all"
                                style={{
                                  width: `${pct}%`,
                                  backgroundColor: pct > 90 ? "#FF453A" : pct > 70 ? "#FF9F0A" : "#0A84FF",
                                }}
                              />
                            </div>
                          )}
                        </div>
                      )}
                      {sub.announce && (
                        <div className="rounded-[8px] border border-[#64D2FF]/20 bg-[#64D2FF]/10 px-2.5 py-1.5 text-[11px] text-[#A8E5FF]">
                          {sub.announce}
                        </div>
                      )}
                      {sub.last_error && (
                        <div className="selectable rounded-[8px] border border-[#FF453A]/30 bg-[#FF453A]/10 px-2.5 py-1.5 text-[11px] text-[#FF8A80]">
                          {sub.last_error}
                        </div>
                      )}
                    </div>
                  )}

                  {/* Server rows */}
                  {!isCollapsed && (
                    <div className="flex flex-col gap-1.5 border-t border-white/[0.05] p-2.5">
                      {items.length === 0 ? (
                        <p className="py-3 text-center text-[11px] text-ink-3">No matching servers.</p>
                      ) : (
                        items.map((srv, idx) => {
                          const isSelected = !settings.smart_select && settings.active_server_id === srv.id;
                          const isPinging = pingingIds.has(srv.id);
                          const { flag, label } = extractFlag(srv.name);
                          const locked = sub?.hide_settings ?? false;
                          const tone = pingTone(srv.ping_ms, srv.ping_error);
                          const pingColor =
                            tone === "green"
                              ? "#30D158"
                              : tone === "orange"
                                ? "#FF9F0A"
                                : tone === "red"
                                  ? "#FF453A"
                                  : "rgba(235,235,245,0.45)";

                          return (
                            <div
                              key={srv.id}
                              onClick={() => selectServer(srv.id, false)}
                              className={`content-row group flex cursor-pointer items-center justify-between gap-2.5 px-3 py-2 ${
                                isSelected ? "content-row-selected" : ""
                              }`}
                            >
                              <div className="flex min-w-0 flex-1 items-center gap-3">
                                <span className="flex h-8 w-8 shrink-0 items-center justify-center rounded-full bg-white/[0.07] text-[15px]">
                                  {privacy ? (
                                    <Globe className="h-4 w-4 text-ink-2" />
                                  ) : flag ? (
                                    flag
                                  ) : (
                                    <Globe className="h-4 w-4 text-[#64D2FF]" strokeWidth={1.85} />
                                  )}
                                </span>
                                <div className="min-w-0 flex-1">
                                  <div className="truncate text-[13px] font-medium text-ink">
                                    {maskSensitive(label, privacy, `Server #${idx + 1}`)}
                                  </div>
                                  <div className="truncate font-mono text-[11px] text-ink-3">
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
                                    title="Ping"
                                    className="hit-target flex items-center justify-center rounded-full text-ink-2 hover:bg-white/[0.08] hover:text-[#30D158]"
                                  >
                                    <Activity className="h-3.5 w-3.5" />
                                  </button>
                                  {!locked && (
                                    <>
                                      <button
                                        onClick={() => openConfigPreview(srv.id)}
                                        title="Inspect config"
                                        className="hit-target flex items-center justify-center rounded-full text-ink-2 hover:bg-white/[0.08] hover:text-ink"
                                      >
                                        <FileCode2 className="h-3.5 w-3.5" />
                                      </button>
                                      <button
                                        onClick={async () => {
                                          await writeText(srv.raw_uri);
                                          pushToast("success", "URI copied");
                                        }}
                                        title="Copy URI"
                                        className="hit-target flex items-center justify-center rounded-full text-ink-2 hover:bg-white/[0.08] hover:text-ink"
                                      >
                                        <Copy className="h-3.5 w-3.5" />
                                      </button>
                                      <button
                                        onClick={() => deleteServer(srv.id)}
                                        title="Delete"
                                        className="hit-target flex items-center justify-center rounded-full text-ink-2 hover:bg-[#FF453A]/15 hover:text-[#FF453A]"
                                      >
                                        <Trash2 className="h-3.5 w-3.5" />
                                      </button>
                                    </>
                                  )}
                                </div>

                                <span
                                  title={srv.ping_error ?? undefined}
                                  className="inline-flex min-w-[54px] items-center justify-end font-mono text-[11px] font-medium"
                                  style={{ color: pingColor }}
                                >
                                  {isPinging ? (
                                    <Loader2 className="h-3.5 w-3.5 animate-spin text-[#0A84FF]" />
                                  ) : pingDisplay === "icon" ? (
                                    <Wifi className="h-4 w-4" />
                                  ) : srv.ping_ms !== null ? (
                                    `${srv.ping_ms}ms`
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
                  )}
                </div>
              );
            })
          )}
        </div>
      </div>

      {/* ── RIGHT COLUMN: Mode Dropdown + Hero Liquid Glass Connect Orb + Active Node + Ping Test ── */}
      <aside className="content-card flex flex-col items-center justify-between gap-5 p-5">
        {/* Top: Glass Mode Selector Dropdown */}
        <div className="relative w-full">
          <button
            onClick={() => setModeMenuOpen((v) => !v)}
            className="glass-regular flex h-[48px] w-full items-center justify-between rounded-[14px] px-4 text-left"
          >
            <div className="flex flex-col">
              <span className="text-[12px] font-semibold text-ink">
                {transportLabel(settings.transport_mode)} · {settings.core_backend}
              </span>
              <span className="text-[11px] text-ink-3">Transport & Core Backend</span>
            </div>
            <ChevronDown className="h-4 w-4 text-ink-2" />
          </button>

          <AnimatePresence>
            {modeMenuOpen && (
              <>
                <div className="fixed inset-0 z-30" onClick={() => setModeMenuOpen(false)} />
                <motion.div
                  initial={{ opacity: 0, y: 6, scale: 0.97 }}
                  animate={{ opacity: 1, y: 0, scale: 1 }}
                  exit={{ opacity: 0, y: 6, scale: 0.97 }}
                  transition={{ type: "spring", stiffness: 380, damping: 30 }}
                  className="glass-regular absolute left-0 right-0 top-[54px] z-40 flex flex-col gap-1 rounded-[16px] p-2"
                >
                  <span className="px-2.5 pt-1 text-[11px] font-medium text-ink-3">Mode</span>
                  {MODES.map((m) => (
                    <button
                      key={m.id}
                      onClick={() => {
                        updateSettings({ transport_mode: m.id });
                        setModeMenuOpen(false);
                      }}
                      className="flex h-[40px] items-center justify-between rounded-[10px] px-2.5 text-left hover:bg-white/[0.08]"
                    >
                      <div className="flex flex-col">
                        <span className="text-[12px] font-medium text-ink">{m.label}</span>
                        <span className="text-[11px] text-ink-3">{m.desc}</span>
                      </div>
                      {settings.transport_mode === m.id && <Check className="h-4 w-4 text-[#0A84FF]" />}
                    </button>
                  ))}
                  <div className="my-1 h-px bg-white/10" />
                  <span className="px-2.5 text-[11px] font-medium text-ink-3">Core Backend</span>
                  {CORES.map((c) => {
                    const info = cores.find((x) => x.backend === c.id);
                    return (
                      <button
                        key={c.id}
                        onClick={() => {
                          updateSettings({ core_backend: c.id });
                          setModeMenuOpen(false);
                        }}
                        className="flex h-[38px] items-center justify-between rounded-[10px] px-2.5 hover:bg-white/[0.08]"
                      >
                        <span className="flex items-center gap-2 text-[12px] font-medium text-ink">
                          <span
                            className="h-2 w-2 rounded-full"
                            style={{ backgroundColor: info?.available ? "#30D158" : "#FF453A" }}
                          />
                          {c.label}
                        </span>
                        {settings.core_backend === c.id && <Check className="h-4 w-4 text-[#64D2FF]" />}
                      </button>
                    );
                  })}
                  <button
                    onClick={() => {
                      setModeMenuOpen(false);
                      setActiveTab("settings", "cores");
                    }}
                    className="mt-1 flex h-[34px] items-center justify-center rounded-[10px] bg-white/[0.06] text-[11px] font-medium text-ink-2 hover:bg-white/[0.12] hover:text-ink"
                  >
                    Local / Manage Cores…
                  </button>
                </motion.div>
              </>
            )}
          </AnimatePresence>
        </div>

        {/* Center: Hero Liquid Glass Connect Orb */}
        <div className="flex flex-col items-center gap-4">
          <div className="relative flex items-center justify-center">
            {(isConnected || connecting) && (
              <motion.span
                aria-hidden="true"
                initial={{ opacity: 0.25, scale: 0.96 }}
                animate={{ opacity: 0.72, scale: 1.09 }}
                transition={{ duration: 1.0, repeat: Infinity, repeatType: "reverse", ease: "easeInOut" }}
                className="pointer-events-none absolute h-[148px] w-[148px] rounded-full border-2"
                style={{ borderColor: `${accentColor}55` }}
              />
            )}
            <motion.button
              onClick={toggleConnect}
              disabled={connecting}
              whileTap={{ scale: 0.95 }}
              transition={{ type: "spring", stiffness: 420, damping: 24 }}
              aria-label={isConnected ? "Disconnect VPN" : "Connect VPN"}
              className="glass-clear glass-refraction-rim flex h-[132px] w-[132px] flex-col items-center justify-center gap-2 rounded-full disabled:opacity-75"
              style={{
                backgroundColor: isConnected
                  ? "rgba(48,209,88,0.18)"
                  : connecting
                    ? "rgba(255,159,10,0.18)"
                    : connection.status === "error"
                      ? "rgba(255,69,58,0.16)"
                      : "rgba(10,132,255,0.20)",
                borderColor: `${accentColor}66`,
              }}
            >
              {connecting ? (
                <Loader2 className="h-10 w-10 animate-spin" style={{ color: accentColor }} strokeWidth={1.75} />
              ) : (
                <Power className="h-10 w-10" style={{ color: accentColor }} strokeWidth={1.75} />
              )}
              <span className="text-[12px] font-semibold text-ink">
                {isConnected ? "Connected" : connecting ? "Connecting" : "Connect"}
              </span>
            </motion.button>
          </div>

          <span className="font-mono text-[20px] font-semibold tracking-wider text-ink">
            {isConnected ? formatUptime(connectedAt, now) : "00:00:00"}
          </span>

          {/* Active server badge */}
          <div className="flex max-w-full flex-col items-center gap-1 text-center">
            <div className="flex max-w-full items-center gap-1.5 rounded-full border border-white/10 bg-white/[0.06] px-3 py-1">
              {settings.smart_select ? (
                <Sparkles className="h-3.5 w-3.5 shrink-0 text-[#64D2FF]" />
              ) : (
                <Globe className="h-3.5 w-3.5 shrink-0 text-[#64D2FF]" />
              )}
              <span className="truncate text-[12px] font-medium text-ink">
                {settings.smart_select
                  ? "Smart Select"
                  : activeServer
                    ? maskSensitive(activeServer.name, privacy)
                    : "No server selected"}
              </span>
            </div>
            {activeServer && (
              <span className="font-mono text-[11px] text-ink-3">{protocolTag(activeServer)}</span>
            )}
          </div>
        </div>

        {/* Bottom: Primary Ping Test + Live Speed + Missing Core Banner */}
        <div className="flex w-full flex-col gap-3">
          <motion.button
            whileTap={{ scale: 0.95 }}
            disabled={isPingingAll || servers.length === 0}
            onClick={() => pingAll(null)}
            className="flex h-[44px] w-full items-center justify-center gap-2 rounded-full border border-[#0A84FF]/45 bg-[#0A84FF]/20 text-[13px] font-semibold text-ink transition-colors hover:bg-[#0A84FF]/30 disabled:opacity-40"
          >
            {isPingingAll ? (
              <Loader2 className="h-4 w-4 animate-spin" />
            ) : (
              <Activity className="h-4 w-4" strokeWidth={2} />
            )}
            <span>Ping Test</span>
          </motion.button>

          <div className="flex items-center justify-between rounded-[12px] border border-white/[0.06] bg-black/25 px-3 py-2 font-mono text-[11px]">
            <span className="flex items-center gap-1 text-[#0A84FF]">
              <ArrowDown className="h-3.5 w-3.5" />
              {formatSpeed(currentTraffic.down_bps)}
            </span>
            <span className="flex items-center gap-1 text-[#64D2FF]">
              <ArrowUp className="h-3.5 w-3.5" />
              {formatSpeed(currentTraffic.up_bps)}
            </span>
          </div>

          {selectedCoreInfo && !selectedCoreInfo.available && (
            <div className="flex flex-col gap-2 rounded-[12px] border border-[#FF9F0A]/35 bg-[#FF9F0A]/12 p-3 text-[11px] text-[#FFD08A]">
              <div className="flex items-start gap-2">
                <AlertCircle className="mt-0.5 h-4 w-4 shrink-0" />
                <span>`{settings.core_backend}` binary is missing. Download it now.</span>
              </div>
              <button
                onClick={() => downloadCore(settings.core_backend)}
                className="inline-flex h-[36px] items-center justify-center gap-1.5 rounded-full bg-[#FF9F0A]/25 font-semibold text-ink hover:bg-[#FF9F0A]/35"
              >
                <Download className="h-3.5 w-3.5" />
                Download {settings.core_backend}
              </button>
            </div>
          )}

          {connection.error && (
            <div className="selectable rounded-[12px] border border-[#FF453A]/35 bg-[#FF453A]/12 p-2.5 text-[11px] text-[#FF8A80]">
              {connection.error}
            </div>
          )}
        </div>
      </aside>
    </div>
  );
}
