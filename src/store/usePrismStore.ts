import { create } from "zustand";
import type { UnlistenFn } from "@tauri-apps/api/event";
import { api, subscribeBackendEvents } from "../lib/tauri";
import type {
  AppSettings,
  AppStateSnapshot,
  AppTab,
  CoreBackend,
  CoreDownloadProgress,
  LogEntry,
  ServerSortField,
  SettingsPatch,
  SettingsSection,
  SortDirection,
  ToastMessage,
  TrafficTick,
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
let toastTimers = new Map<string, ReturnType<typeof setTimeout>>();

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
  sidebarCollapsed: boolean;
  collapsedSubs: Set<string>;
  pingingIds: Set<string>;
  isPingingAll: boolean;
  isConnecting: boolean;
  isSettingUpPrivileges: boolean;
  addModalOpen: boolean;
  previewServerId: string | null;
  previewOpen: boolean;
  downloadProgress: Partial<Record<CoreBackend, CoreDownloadProgress>>;
  toasts: ToastMessage[];
  initialized: boolean;

  init: () => Promise<() => void>;
  setActiveTab: (tab: AppTab, section?: SettingsSection | null) => void;
  setSettingsSection: (section: SettingsSection | null) => void;
  toggleSidebar: () => void;
  toggleSubCollapsed: (id: string) => void;
  setAllSubsCollapsed: (ids: string[], collapsed: boolean) => void;
  setAddModalOpen: (open: boolean) => void;
  openConfigPreview: (serverId?: string | null) => void;
  closeConfigPreview: () => void;
  pushToast: (level: ToastMessage["level"], message: string) => void;
  dismissToast: (id: string) => void;

  toggleConnect: () => Promise<void>;
  selectServer: (id: string | null, smartSelect: boolean) => Promise<void>;
  deleteServer: (id: string) => Promise<void>;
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
    sidebarCollapsed: false,
    collapsedSubs: new Set<string>(),
    pingingIds: new Set<string>(),
    isPingingAll: false,
    isConnecting: false,
    isSettingUpPrivileges: false,
    addModalOpen: false,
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
    toggleSidebar: () => set((s) => ({ sidebarCollapsed: !s.sidebarCollapsed })),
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
    openConfigPreview: (serverId = null) => set({ previewServerId: serverId, previewOpen: true }),
    closeConfigPreview: () => set({ previewOpen: false, previewServerId: null }),

    pushToast: (level, message) => {
      const existing = get().toasts.find((t) => t.level === level && t.message === message);
      if (existing) {
        const oldTimer = toastTimers.get(existing.id);
        if (oldTimer) clearTimeout(oldTimer);
        set((s) => ({
          toasts: s.toasts.map((t) => (t.id === existing.id ? { ...t, count: t.count + 1 } : t)),
        }));
        toastTimers.set(
          existing.id,
          setTimeout(() => get().dismissToast(existing.id), 4500),
        );
        return;
      }
      const id = `${Date.now()}-${Math.random().toString(36).slice(2, 7)}`;
      set((s) => ({ toasts: [...s.toasts.slice(-3), { id, level, message, count: 1 }] }));
      toastTimers.set(
        id,
        setTimeout(() => get().dismissToast(id), 4500),
      );
    },
    dismissToast: (id) => {
      const tm = toastTimers.get(id);
      if (tm) {
        clearTimeout(tm);
        toastTimers.delete(id);
      }
      set((s) => ({ toasts: s.toasts.filter((t) => t.id !== id) }));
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

    deleteServer: async (id) => {
      try {
        await api.deleteServer(id);
      } catch (e) {
        get().pushToast("error", String(e));
      }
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

      pendingSettingsPatch = {
        ...pendingSettingsPatch,
        ...patch,
      };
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
