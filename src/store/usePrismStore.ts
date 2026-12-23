import { create } from "zustand";
import type { UnlistenFn } from "@tauri-apps/api/event";
import { api, subscribeBackendEvents } from "../lib/tauri";
import { runWebRtcLeakCheck } from "../lib/webrtcCheck";
import type {
  AppSettings,
  AppStateSnapshot,
  AppTab,
  CoreBackend,
  CoreDownloadProgress,
  LogEntry,
  NetworkDiagnosticsReport,
  ServerSortField,
  ServiceCheckItem,
  SettingsPatch,
  SettingsSection,
  SortDirection,
  StatisticsSection,
  ToastAction,
  ToastMessage,
  TrafficTick,
  WebRtcLeakResult,
} from "../types/prism";

const TRAFFIC_HISTORY_LEN = 60;
const MAX_LOGS = 500;

// Module-level listener guard so React StrictMode double-mount never duplicates events/logs.
let activeUnlisteners: UnlistenFn[] = [];
let initGeneration = 0;

// Coalesced debounced settings persistence so slider/color drags never race `state.json`.
let pendingSettingsPatch: SettingsPatch = {};
let settingsDebounceTimer: ReturnType<typeof setTimeout> | null = null;
let flushInFlight = false;
const toastTimers = new Map<string, ReturnType<typeof setTimeout>>();
const toastRemainingMs = new Map<string, number>();
const toastStartedAt = new Map<string, number>();
const pendingDeleteTimers = new Map<string, ReturnType<typeof setTimeout>>();
const TOAST_DEFAULT_MS = 4500;
const TOAST_ACTION_MS = 5000;

function mergeSettingsPatch(base: SettingsPatch, incoming: SettingsPatch): SettingsPatch {
  return {
    ...base,
    ...incoming,
    custom_core_paths: incoming.custom_core_paths
      ? { ...(base.custom_core_paths ?? {}), ...incoming.custom_core_paths }
      : base.custom_core_paths,
  };
}

if (typeof window !== "undefined") {
  window.addEventListener("beforeunload", () => {
    for (const [id, timer] of pendingDeleteTimers.entries()) {
      clearTimeout(timer);
      pendingDeleteTimers.delete(id);
      void api.deleteServer(id);
    }
  });
}

function mergeSettingsLocal(cur: AppSettings, patch: SettingsPatch): AppSettings {
  return {
    ...cur,
    ...patch,
    interface: patch.interface ? { ...cur.interface, ...patch.interface } : cur.interface,
    tunnel: patch.tunnel ? { ...cur.tunnel, ...patch.tunnel } : cur.tunnel,
    advanced: patch.advanced ? { ...cur.advanced, ...patch.advanced } : cur.advanced,
    ping: patch.ping ? { ...cur.ping, ...patch.ping } : cur.ping,
    per_app: patch.per_app ? { ...cur.per_app, ...patch.per_app } : cur.per_app,
    custom_core_paths: patch.custom_core_paths
      ? { ...cur.custom_core_paths, ...patch.custom_core_paths }
      : cur.custom_core_paths,
  };
}

function zeroHistory(): TrafficTick[] {
  const now = Date.now();
  return Array.from({ length: TRAFFIC_HISTORY_LEN }, (_, i) => ({
    up_bps: 0,
    down_bps: 0,
    total_up: 0,
    total_down: 0,
    timestamp_ms: now - (TRAFFIC_HISTORY_LEN - i) * 1000,
  }));
}

interface PrismStore {
  snapshot: AppStateSnapshot | null;
  logs: LogEntry[];
  trafficHistory: TrafficTick[];
  currentTraffic: TrafficTick;
  activeTab: AppTab;
  settingsSection: SettingsSection | null;
  statisticsSection: StatisticsSection;
  diagnosticsReport: NetworkDiagnosticsReport | null;
  webrtcResult: WebRtcLeakResult | null;
  customServiceResult: ServiceCheckItem | null;
  isRunningDiagnostics: boolean;
  isRefreshingServices: boolean;
  isCheckingCustomService: boolean;
  sidebarCollapsed: boolean;
  collapsedSubs: Set<string>;
  pingingIds: Set<string>;
  isPingingAll: boolean;
  isConnecting: boolean;
  isSettingUpPrivileges: boolean;
  addModalOpen: boolean;
  editingSubscriptionId: string | null;
  pendingDeletedServerIds: Set<string>;
  previewServerId: string | null;
  previewOpen: boolean;
  downloadProgress: Partial<Record<CoreBackend, CoreDownloadProgress>>;
  toasts: ToastMessage[];
  initialized: boolean;

  init: () => Promise<() => void>;
  setActiveTab: (tab: AppTab, section?: SettingsSection | null) => void;
  setSettingsSection: (section: SettingsSection | null) => void;
  setStatisticsSection: (section: StatisticsSection) => void;
  runNetworkDiagnostics: () => Promise<void>;
  refreshServiceChecks: () => Promise<void>;
  checkCustomService: (target: string) => Promise<void>;
  toggleSidebar: () => void;
  setSidebarCollapsed: (collapsed: boolean) => void;
  toggleSubCollapsed: (id: string) => void;
  setAllSubsCollapsed: (ids: string[], collapsed: boolean) => void;
  setAddModalOpen: (open: boolean) => void;
  setEditingSubscriptionId: (id: string | null) => void;
  openConfigPreview: (serverId?: string | null) => void;
  closeConfigPreview: () => void;
  pushToast: (level: ToastMessage["level"], message: string, action?: ToastAction) => void;
  dismissToast: (id: string) => void;
  pauseToast: (id: string) => void;
  resumeToast: (id: string) => void;

  toggleConnect: () => Promise<void>;
  selectServer: (id: string | null, smartSelect: boolean) => Promise<void>;
  deleteServer: (id: string, undoMessage?: string, undoLabel?: string) => Promise<void>;
  undoDeleteServer: (id: string) => void;
  pingServer: (id: string) => Promise<void>;
  pingAll: (subscriptionId?: string | null) => Promise<void>;
  importFromText: (input: string) => Promise<boolean>;
  importFromClipboard: () => Promise<void>;
  updateSettings: (patch: SettingsPatch, immediate?: boolean) => Promise<void>;
  addSubscription: (
    url: string,
    opts?: {
      name?: string;
      hideSettings?: boolean;
      encrypted?: boolean;
      allowInsecure?: boolean;
      sendHwidOverride?: boolean | null;
    },
  ) => Promise<boolean>;
  updateSubscription: (
    id: string,
    name: string,
    url: string,
    enabled: boolean,
    opts?: { hideSettings?: boolean; encrypted?: boolean; allowInsecure?: boolean },
  ) => Promise<void>;
  setSubscriptionHwidOverride: (id: string, sendHwidOverride: boolean | null) => Promise<void>;
  setSubscriptionSort: (
    id: string,
    sortField: ServerSortField | null,
    sortDirection: SortDirection | null,
  ) => Promise<void>;
  regenerateHwid: () => Promise<boolean>;
  resetHwid: () => Promise<boolean>;
  deleteSubscription: (id: string) => Promise<void>;
  refreshSubscription: (id: string) => Promise<void>;
  refreshAllSubscriptions: () => Promise<void>;
  downloadCore: (backend: CoreBackend) => Promise<void>;
  grantTunPrivilege: (backend: CoreBackend) => Promise<void>;
  setupLinuxPrivileges: () => Promise<void>;
  removeLinuxPolkitRule: () => Promise<void>;
  clearLogs: () => Promise<void>;
  redetectCores: () => Promise<void>;
}

const emptyTick: TrafficTick = { up_bps: 0, down_bps: 0, total_up: 0, total_down: 0, timestamp_ms: 0 };

function cleanupListeners() {
  for (const u of activeUnlisteners) {
    try {
      u();
    } catch {
      // ignore
    }
  }
  activeUnlisteners = [];
}

export const usePrismStore = create<PrismStore>((set, get) => {
  const flushSettings = async () => {
    if (flushInFlight) return;
    if (Object.keys(pendingSettingsPatch).length === 0) return;
    const toSend = pendingSettingsPatch;
    pendingSettingsPatch = {};
    flushInFlight = true;
    try {
      await api.updateSettings(toSend);
    } catch (e) {
      get().pushToast("error", String(e));
    } finally {
      flushInFlight = false;
      if (Object.keys(pendingSettingsPatch).length > 0) {
        void flushSettings();
      }
    }
  };

  return {
    snapshot: null,
    logs: [],
    trafficHistory: zeroHistory(),
    currentTraffic: emptyTick,
    activeTab: "servers",
    settingsSection: null,
    statisticsSection: "traffic",
    diagnosticsReport: null,
    webrtcResult: null,
    customServiceResult: null,
    isRunningDiagnostics: false,
    isRefreshingServices: false,
    isCheckingCustomService: false,
    sidebarCollapsed: false,
    collapsedSubs: new Set<string>(),
    pingingIds: new Set<string>(),
    isPingingAll: false,
    isConnecting: false,
    isSettingUpPrivileges: false,
    addModalOpen: false,
    editingSubscriptionId: null,
    pendingDeletedServerIds: new Set<string>(),
    previewServerId: null,
    previewOpen: false,
    downloadProgress: {},
    toasts: [],
    initialized: false,

    init: async () => {
      const gen = ++initGeneration;
      cleanupListeners();

      const [snapshot, logs] = await Promise.all([api.getStateSnapshot(), api.getCoreLogs()]);
      if (gen !== initGeneration) return () => {};
      set({ snapshot, logs, initialized: true });

      const unlisteners = await subscribeBackendEvents({
        onState: (s) => {
          if (gen !== initGeneration) return;
          set({ snapshot: s });
        },
        onPing: (p) => {
          if (gen !== initGeneration) return;
          set((state) => {
            const nextPingSet = new Set(state.pingingIds);
            nextPingSet.delete(p.id);
            if (!state.snapshot) return { pingingIds: nextPingSet };
            const servers = state.snapshot.servers.map((srv) =>
              srv.id === p.id
                ? {
                    ...srv,
                    ping_ms: p.ping_ms,
                    ping_error: p.ping_error,
                    ping_method: p.ping_method,
                    last_pinged_at: Date.now(),
                  }
                : srv,
            );
            return { pingingIds: nextPingSet, snapshot: { ...state.snapshot, servers } };
          });
        },
        onTraffic: (t) => {
          if (gen !== initGeneration) return;
          set((state) => ({
            currentTraffic: t,
            trafficHistory: [...state.trafficHistory.slice(-(TRAFFIC_HISTORY_LEN - 1)), t],
          }));
        },
        onLog: (l) => {
          if (gen !== initGeneration) return;
          set((state) => {
            const last = state.logs[state.logs.length - 1];
            if (
              last &&
              last.timestamp_ms === l.timestamp_ms &&
              last.source === l.source &&
              last.message === l.message
            ) {
              return state;
            }
            return { logs: [...state.logs.slice(-(MAX_LOGS - 1)), l] };
          });
        },
        onCoreDownload: (p) => {
          if (gen !== initGeneration) return;
          set((state) => ({
            downloadProgress: { ...state.downloadProgress, [p.backend]: p },
          }));
        },
        onToast: (t) => {
          if (gen !== initGeneration) return;
          const lvl = (["info", "success", "warn", "error"].includes(t.level)
            ? t.level
            : "info") as ToastMessage["level"];
          get().pushToast(lvl, t.message);
        },
      });

      if (gen !== initGeneration) {
        for (const u of unlisteners) u();
        return () => {};
      }
      activeUnlisteners = unlisteners;
      return () => {
        if (gen === initGeneration) {
          cleanupListeners();
        }
      };
    },

    setActiveTab: (tab, section = null) =>
      set({ activeTab: tab, settingsSection: tab === "settings" ? section : null }),
    setSettingsSection: (section) => set({ settingsSection: section }),
    setStatisticsSection: (section) =>
      set({ activeTab: "statistics", statisticsSection: section }),
    runNetworkDiagnostics: async () => {
      if (get().isRunningDiagnostics) return;
      set({ isRunningDiagnostics: true });
      try {
        const report = await api.runNetworkDiagnostics();
        const exitIps = [report.ip_geo.ipv4, report.ip_geo.ipv6].filter(
          (x): x is string => Boolean(x),
        );
        const webrtc = await runWebRtcLeakCheck(exitIps, report.vpn_connected);
        set({ diagnosticsReport: report, webrtcResult: webrtc });
      } catch (e) {
        get().pushToast("error", String(e));
      } finally {
        set({ isRunningDiagnostics: false });
      }
    },
    refreshServiceChecks: async () => {
      if (get().isRefreshingServices || get().isRunningDiagnostics) return;
      set({ isRefreshingServices: true });
      try {
        const services = await api.checkServiceAvailability(null);
        set((s) =>
          s.diagnosticsReport
            ? { diagnosticsReport: { ...s.diagnosticsReport, services } }
            : s,
        );
      } catch (e) {
        get().pushToast("error", String(e));
      } finally {
        set({ isRefreshingServices: false });
      }
    },
    checkCustomService: async (target) => {
      const trimmed = target.trim();
      if (!trimmed || get().isCheckingCustomService) return;
      set({ isCheckingCustomService: true });
      try {
        const [item] = await api.checkServiceAvailability(trimmed);
        if (item) {
          set({ customServiceResult: item });
        }
      } catch (e) {
        get().pushToast("error", String(e));
      } finally {
        set({ isCheckingCustomService: false });
      }
    },
    toggleSidebar: () => set((s) => ({ sidebarCollapsed: !s.sidebarCollapsed })),
    setSidebarCollapsed: (collapsed) => set({ sidebarCollapsed: collapsed }),
    toggleSubCollapsed: (id) =>
      set((s) => {
        const next = new Set(s.collapsedSubs);
        if (next.has(id)) next.delete(id);
        else next.add(id);
        return { collapsedSubs: next };
      }),
    setAllSubsCollapsed: (ids, collapsed) =>
      set({ collapsedSubs: collapsed ? new Set(ids) : new Set() }),
    setAddModalOpen: (open) => set({ addModalOpen: open }),
    setEditingSubscriptionId: (id) => set({ editingSubscriptionId: id }),
    openConfigPreview: (serverId = null) => set({ previewServerId: serverId, previewOpen: true }),
    closeConfigPreview: () => set({ previewOpen: false, previewServerId: null }),

    pushToast: (level, message, action) => {
      const duration = action ? TOAST_ACTION_MS : TOAST_DEFAULT_MS;
      const existing = !action
        ? get().toasts.find((t) => t.level === level && t.message === message && !t.action)
        : undefined;
      if (existing) {
        const oldTimer = toastTimers.get(existing.id);
        if (oldTimer) clearTimeout(oldTimer);
        set((s) => ({
          toasts: s.toasts.map((t) => (t.id === existing.id ? { ...t, count: t.count + 1 } : t)),
        }));
        toastRemainingMs.set(existing.id, duration);
        toastStartedAt.set(existing.id, Date.now());
        toastTimers.set(
          existing.id,
          setTimeout(() => get().dismissToast(existing.id), duration),
        );
        return;
      }
      const id = `${Date.now()}-${Math.random().toString(36).slice(2, 7)}`;
      set((s) => ({ toasts: [...s.toasts.slice(-3), { id, level, message, count: 1, action }] }));
      toastRemainingMs.set(id, duration);
      toastStartedAt.set(id, Date.now());
      toastTimers.set(
        id,
        setTimeout(() => get().dismissToast(id), duration),
      );
    },
    dismissToast: (id) => {
      const tm = toastTimers.get(id);
      if (tm) {
        clearTimeout(tm);
        toastTimers.delete(id);
      }
      toastRemainingMs.delete(id);
      toastStartedAt.delete(id);
      set((s) => ({ toasts: s.toasts.filter((t) => t.id !== id) }));
    },
    pauseToast: (id) => {
      const tm = toastTimers.get(id);
      if (!tm) return;
      clearTimeout(tm);
      toastTimers.delete(id);
      const started = toastStartedAt.get(id) ?? Date.now();
      const prev = toastRemainingMs.get(id) ?? TOAST_DEFAULT_MS;
      toastRemainingMs.set(id, Math.max(800, prev - (Date.now() - started)));
    },
    resumeToast: (id) => {
      if (toastTimers.has(id)) return;
      if (!get().toasts.some((t) => t.id === id)) return;
      const remaining = toastRemainingMs.get(id) ?? TOAST_DEFAULT_MS;
      toastStartedAt.set(id, Date.now());
      toastTimers.set(
        id,
        setTimeout(() => get().dismissToast(id), remaining),
      );
    },

    toggleConnect: async () => {
      const st = get().snapshot?.connection.status;
      set({ isConnecting: true });
      try {
        if (st === "connected" || st === "connecting") await api.disconnectVpn();
        else await api.connectVpn();
      } catch (e) {
        get().pushToast("error", String(e));
      } finally {
        set({ isConnecting: false });
      }
    },

    selectServer: async (id, smartSelect) => {
      try {
        await api.selectServer(id, smartSelect);
      } catch (e) {
        get().pushToast("error", String(e));
      }
    },

    deleteServer: async (id, undoMessage, undoLabel) => {
      if (!undoMessage || !undoLabel) {
        try {
          await api.deleteServer(id);
        } catch (e) {
          get().pushToast("error", String(e));
        }
        return;
      }
      if (pendingDeleteTimers.has(id)) return;
      set((s) => {
        const next = new Set(s.pendingDeletedServerIds);
        next.add(id);
        return { pendingDeletedServerIds: next };
      });
      const timer = setTimeout(async () => {
        pendingDeleteTimers.delete(id);
        try {
          await api.deleteServer(id);
        } catch (e) {
          get().pushToast("error", String(e));
        } finally {
          set((s) => {
            const next = new Set(s.pendingDeletedServerIds);
            next.delete(id);
            return { pendingDeletedServerIds: next };
          });
        }
      }, TOAST_ACTION_MS);
      pendingDeleteTimers.set(id, timer);
      get().pushToast("info", undoMessage, {
        label: undoLabel,
        onClick: () => get().undoDeleteServer(id),
      });
    },

    undoDeleteServer: (id) => {
      const timer = pendingDeleteTimers.get(id);
      if (timer) {
        clearTimeout(timer);
        pendingDeleteTimers.delete(id);
      }
      set((s) => {
        const next = new Set(s.pendingDeletedServerIds);
        next.delete(id);
        return { pendingDeletedServerIds: next };
      });
    },

    pingServer: async (id) => {
      set((s) => {
        const next = new Set(s.pingingIds);
        next.add(id);
        return { pingingIds: next };
      });
      try {
        await api.pingServer(id);
      } catch (e) {
        get().pushToast("error", String(e));
      } finally {
        set((s) => {
          const next = new Set(s.pingingIds);
          next.delete(id);
          return { pingingIds: next };
        });
      }
    },

    pingAll: async (subscriptionId = null) => {
      const snap = get().snapshot;
      if (!snap || snap.servers.length === 0) return;
      const ids = snap.servers
        .filter((srv) => !subscriptionId || srv.subscription_id === subscriptionId)
        .map((srv) => srv.id);
      set({ isPingingAll: true, pingingIds: new Set(ids) });
      try {
        await api.pingAllServers(subscriptionId);
      } catch (e) {
        get().pushToast("error", String(e));
      } finally {
        set({ isPingingAll: false, pingingIds: new Set() });
      }
    },

    importFromText: async (input) => {
      try {
        await api.importFromText(input);
        return true;
      } catch (e) {
        get().pushToast("error", String(e));
        return false;
      }
    },

    importFromClipboard: async () => {
      try {
        await api.importFromClipboard();
      } catch (e) {
        get().pushToast("error", String(e));
      }
    },

    updateSettings: async (patch, immediate = false) => {
      // Optimistically apply locally so sliders, theme, language & scale feel instantaneous.
      set((s) => {
        if (!s.snapshot) return s;
        return {
          snapshot: {
            ...s.snapshot,
            settings: mergeSettingsLocal(s.snapshot.settings, patch),
          },
        };
      });

      pendingSettingsPatch = mergeSettingsPatch(pendingSettingsPatch, patch);
      if (settingsDebounceTimer) {
        clearTimeout(settingsDebounceTimer);
        settingsDebounceTimer = null;
      }
      if (immediate) {
        await flushSettings();
      } else {
        settingsDebounceTimer = setTimeout(() => {
          settingsDebounceTimer = null;
          void flushSettings();
        }, 250);
      }
    },

    addSubscription: async (url, opts) => {
      try {
        await api.addSubscription(url, opts);
        return true;
      } catch (e) {
        get().pushToast("error", String(e));
        return false;
      }
    },

    updateSubscription: async (id, name, url, enabled, opts) => {
      try {
        await api.updateSubscription(id, name, url, enabled, opts);
      } catch (e) {
        get().pushToast("error", String(e));
      }
    },

    setSubscriptionHwidOverride: async (id, sendHwidOverride) => {
      try {
        await api.setSubscriptionHwidOverride(id, sendHwidOverride);
      } catch (e) {
        get().pushToast("error", String(e));
      }
    },

    setSubscriptionSort: async (id, sortField, sortDirection) => {
      try {
        await api.setSubscriptionSort(id, sortField, sortDirection);
      } catch (e) {
        get().pushToast("error", String(e));
      }
    },

    regenerateHwid: async () => {
      try {
        await api.regenerateHwid();
        return true;
      } catch (e) {
        get().pushToast("error", String(e));
        return false;
      }
    },

    resetHwid: async () => {
      try {
        await api.resetHwid();
        return true;
      } catch (e) {
        get().pushToast("error", String(e));
        return false;
      }
    },

    deleteSubscription: async (id) => {
      try {
        await api.deleteSubscription(id);
      } catch (e) {
        get().pushToast("error", String(e));
      }
    },

    refreshSubscription: async (id) => {
      try {
        await api.refreshSubscription(id);
      } catch (e) {
        get().pushToast("error", String(e));
      }
    },

    refreshAllSubscriptions: async () => {
      try {
        await api.refreshAllSubscriptions();
      } catch (e) {
        get().pushToast("error", String(e));
      }
    },

    downloadCore: async (backend) => {
      try {
        await api.downloadCore(backend);
      } catch (e) {
        get().pushToast("error", String(e));
      }
    },

    grantTunPrivilege: async (backend) => {
      try {
        await api.grantTunPrivilege(backend);
      } catch (e) {
        get().pushToast("error", String(e));
      }
    },

    setupLinuxPrivileges: async () => {
      if (get().isSettingUpPrivileges) return;
      set({ isSettingUpPrivileges: true });
      try {
        await api.setupLinuxPrivileges();
      } catch (e) {
        get().pushToast("error", String(e));
      } finally {
        set({ isSettingUpPrivileges: false });
      }
    },

    removeLinuxPolkitRule: async () => {
      if (get().isSettingUpPrivileges) return;
      set({ isSettingUpPrivileges: true });
      try {
        await api.removeLinuxPolkitRule();
      } catch (e) {
        get().pushToast("error", String(e));
      } finally {
        set({ isSettingUpPrivileges: false });
      }
    },

    clearLogs: async () => {
      try {
        await api.clearCoreLogs();
        set({ logs: [] });
      } catch (e) {
        get().pushToast("error", String(e));
      }
    },

    redetectCores: async () => {
      try {
        await api.detectCores();
      } catch (e) {
        get().pushToast("error", String(e));
      }
    },
  };
});
