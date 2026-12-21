import { create } from "zustand";
import { api, subscribeBackendEvents } from "../lib/tauri";
import type {
  AppStateSnapshot,
  AppTab,
  CoreBackend,
  CoreDownloadProgress,
  LogEntry,
  SettingsPatch,
  SettingsSection,
  ToastMessage,
  TrafficTick,
} from "../types/prism";

const TRAFFIC_HISTORY_LEN = 60;
const MAX_LOGS = 500;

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
  updateSettings: (patch: SettingsPatch) => Promise<void>;
  addSubscription: (
    url: string,
    opts?: { name?: string; hideSettings?: boolean; encrypted?: boolean; allowInsecure?: boolean },
  ) => Promise<boolean>;
  updateSubscription: (
    id: string,
    name: string,
    url: string,
    enabled: boolean,
    opts?: { hideSettings?: boolean; encrypted?: boolean; allowInsecure?: boolean },
  ) => Promise<void>;
  deleteSubscription: (id: string) => Promise<void>;
  refreshSubscription: (id: string) => Promise<void>;
  refreshAllSubscriptions: () => Promise<void>;
  downloadCore: (backend: CoreBackend) => Promise<void>;
  grantTunPrivilege: (backend: CoreBackend) => Promise<void>;
  clearLogs: () => Promise<void>;
  redetectCores: () => Promise<void>;
}

const emptyTick: TrafficTick = { up_bps: 0, down_bps: 0, total_up: 0, total_down: 0, timestamp_ms: 0 };

export const usePrismStore = create<PrismStore>((set, get) => ({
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
  addModalOpen: false,
  previewServerId: null,
  previewOpen: false,
  downloadProgress: {},
  toasts: [],
  initialized: false,

  init: async () => {
    const [snapshot, logs] = await Promise.all([api.getStateSnapshot(), api.getCoreLogs()]);
    set({ snapshot, logs, initialized: true });

    const unlisteners = await subscribeBackendEvents({
      onState: (s) => set({ snapshot: s }),
      onPing: (p) =>
        set((state) => {
          const nextPingSet = new Set(state.pingingIds);
          nextPingSet.delete(p.id);
          if (!state.snapshot) return { pingingIds: nextPingSet };
          const servers = state.snapshot.servers.map((srv) =>
            srv.id === p.id
              ? { ...srv, ping_ms: p.ping_ms, ping_error: p.ping_error, last_pinged_at: Date.now() }
              : srv,
          );
          return { pingingIds: nextPingSet, snapshot: { ...state.snapshot, servers } };
        }),
      onTraffic: (t) =>
        set((state) => ({
          currentTraffic: t,
          trafficHistory: [...state.trafficHistory.slice(-(TRAFFIC_HISTORY_LEN - 1)), t],
        })),
      onLog: (l) =>
        set((state) => ({
          logs: [...state.logs.slice(-(MAX_LOGS - 1)), l],
        })),
      onCoreDownload: (p) =>
        set((state) => ({
          downloadProgress: { ...state.downloadProgress, [p.backend]: p },
        })),
      onToast: (t) => {
        const lvl = (["info", "success", "warn", "error"].includes(t.level) ? t.level : "info") as ToastMessage["level"];
        get().pushToast(lvl, t.message);
      },
    });

    return () => {
      for (const u of unlisteners) u();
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
    const id = `${Date.now()}-${Math.random().toString(36).slice(2, 7)}`;
    set((s) => ({ toasts: [...s.toasts.slice(-3), { id, level, message }] }));
    setTimeout(() => get().dismissToast(id), 4500);
  },
  dismissToast: (id) => set((s) => ({ toasts: s.toasts.filter((t) => t.id !== id) })),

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

  updateSettings: async (patch) => {
    try {
      await api.updateSettings(patch);
    } catch (e) {
      get().pushToast("error", String(e));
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
      get().pushToast("success", "Subscription updated");
    } catch (e) {
      get().pushToast("error", String(e));
    }
  },

  deleteSubscription: async (id) => {
    try {
      await api.deleteSubscription(id);
      get().pushToast("info", "Subscription removed");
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
      get().pushToast("info", "Core binaries re-scanned");
    } catch (e) {
      get().pushToast("error", String(e));
    }
  },
}));
