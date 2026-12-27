import { create } from "zustand";
import type { UnlistenFn } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { api, subscribeBackendEvents } from "../lib/tauri";
import { runWebRtcLeakCheck } from "../lib/webrtcCheck";
import type {
  AppSettings,
  AppStateSnapshot,
  AppTab,
  CoreBackend,
  CoreDownloadProgress,
  IndexedLogEntry,
  KillSwitchSettings,
  LogEntry,
  NetworkDiagnosticsReport,
  PingResult,
  ServerSortField,
  ServiceCheckItem,
  SettingsDelta,
  SettingsPatch,
  SettingsSection,
  SortDirection,
  StatisticsSection,
  ToastAction,
  ToastMessage,
  TrafficTick,
  TunnelSettings,
  TunnelSettingsDelta,
  WebRtcLeakResult,
} from "../types/prism";

const TRAFFIC_HISTORY_LEN = 60;
const MAX_LOGS = 500;

// Module-level listener guard so React StrictMode double-mount never duplicates events/logs.
let activeUnlisteners: UnlistenFn[] = [];
let initGeneration = 0;
let nextLogSeq = 1;

// Coalesced ping event buffer flushed once per animation frame.
let pendingPingResults = new Map<string, PingResult>();
let pingRaf: number | null = null;

// Coalesced debounced settings persistence using granular deltas so unrelated fields
// (especially `tunnel.kill_switch` and inbound credentials) can never be clobbered.
let lastServerSettings: AppSettings | null = null;
let pendingSettingsDelta: SettingsDelta = {};
let settingsDebounceTimer: ReturnType<typeof setTimeout> | null = null;
let flushInFlight = false;
let flushPromise: Promise<void> | null = null;

// Serialized server selection queue.
let selectInFlight = false;
let queuedSelect: {
  id: string | null;
  smartSelect: boolean;
  resolvers: Array<() => void>;
} | null = null;

// Per-batch ping tracking.
let activePingBatches = 0;

// Stale-response guards for diagnostics / service availability probes.
let diagnosticsReqSeq = 0;
let servicesReqSeq = 0;
let customServiceReqSeq = 0;

function connectionFingerprint(snap: AppStateSnapshot | null): string {
  if (!snap) return "none";
  const c = snap.connection;
  return `${c.status}|${c.server_id ?? ""}|${c.mode}|${c.effective_backend}`;
}

const toastTimers = new Map<string, ReturnType<typeof setTimeout>>();
const toastRemainingMs = new Map<string, number>();
const toastStartedAt = new Map<string, number>();
const pendingDeleteTimers = new Map<string, ReturnType<typeof setTimeout>>();
const TOAST_DEFAULT_MS = 4500;
const TOAST_ACTION_MS = 5000;

function isEmptyDelta(d: SettingsDelta): boolean {
  return Object.keys(d).length === 0;
}

function mergeTunnelDelta(
  base: TunnelSettingsDelta | undefined,
  incoming: TunnelSettingsDelta | undefined,
): TunnelSettingsDelta | undefined {
  if (!incoming) return base;
  if (!base) return { ...incoming };
  return {
    ...base,
    ...incoming,
    socks: incoming.socks ? { ...(base.socks ?? {}), ...incoming.socks } : base.socks,
    http: incoming.http ? { ...(base.http ?? {}), ...incoming.http } : base.http,
    fragmentation: incoming.fragmentation
      ? { ...(base.fragmentation ?? {}), ...incoming.fragmentation }
      : base.fragmentation,
    noises: incoming.noises ? { ...(base.noises ?? {}), ...incoming.noises } : base.noises,
    mux: incoming.mux ? { ...(base.mux ?? {}), ...incoming.mux } : base.mux,
  };
}

function mergeSettingsDelta(base: SettingsDelta, incoming: SettingsDelta): SettingsDelta {
  const next: SettingsDelta = {
    ...base,
    ...incoming,
  };
  if (incoming.interface) {
    next.interface = { ...(base.interface ?? {}), ...incoming.interface };
  }
  const mergedTunnel = mergeTunnelDelta(base.tunnel, incoming.tunnel);
  if (mergedTunnel) {
    next.tunnel = mergedTunnel;
  }
  if (incoming.advanced) {
    next.advanced = { ...(base.advanced ?? {}), ...incoming.advanced };
  }
  if (incoming.ping) {
    next.ping = { ...(base.ping ?? {}), ...incoming.ping };
  }
  if (incoming.per_app) {
    next.per_app = { ...(base.per_app ?? {}), ...incoming.per_app };
  }
  if (incoming.custom_core_paths) {
    next.custom_core_paths = {
      ...(base.custom_core_paths ?? {}),
      ...incoming.custom_core_paths,
    };
  }
  return next;
}

function applyTunnelDelta(cur: TunnelSettings, delta: TunnelSettingsDelta): TunnelSettings {
  return {
    ...cur,
    ...delta,
    // Never let a settings delta overwrite Kill Switch state.
    kill_switch: cur.kill_switch,
    socks: delta.socks ? { ...cur.socks, ...delta.socks } : cur.socks,
    http: delta.http ? { ...cur.http, ...delta.http } : cur.http,
    fragmentation: delta.fragmentation
      ? { ...cur.fragmentation, ...delta.fragmentation }
      : cur.fragmentation,
    noises: delta.noises ? { ...cur.noises, ...delta.noises } : cur.noises,
    mux: delta.mux ? { ...cur.mux, ...delta.mux } : cur.mux,
  };
}

function applySettingsDelta(cur: AppSettings, delta: SettingsDelta): AppSettings {
  return {
    ...cur,
    ...delta,
    interface: delta.interface ? { ...cur.interface, ...delta.interface } : cur.interface,
    tunnel: delta.tunnel ? applyTunnelDelta(cur.tunnel, delta.tunnel) : cur.tunnel,
    advanced: delta.advanced ? { ...cur.advanced, ...delta.advanced } : cur.advanced,
    ping: delta.ping ? { ...cur.ping, ...delta.ping } : cur.ping,
    per_app: delta.per_app ? { ...cur.per_app, ...delta.per_app } : cur.per_app,
    custom_core_paths: delta.custom_core_paths
      ? { ...cur.custom_core_paths, ...delta.custom_core_paths }
      : cur.custom_core_paths,
  };
}

function buildWireSettingsPatch(base: AppSettings, delta: SettingsDelta): SettingsPatch {
  const wire: SettingsPatch = {};
  if (delta.transport_mode !== undefined) wire.transport_mode = delta.transport_mode;
  if (delta.core_backend !== undefined) wire.core_backend = delta.core_backend;
  if (delta.routing_enabled !== undefined) wire.routing_enabled = delta.routing_enabled;
  if (delta.auto_update_interval_minutes !== undefined) {
    wire.auto_update_interval_minutes = delta.auto_update_interval_minutes;
  }
  if (delta.disallow_duplicate_servers !== undefined) {
    wire.disallow_duplicate_servers = delta.disallow_duplicate_servers;
  }
  if (delta.send_hwid !== undefined) wire.send_hwid = delta.send_hwid;
  if (delta.device_name !== undefined) wire.device_name = delta.device_name;
  if (delta.hwid_override !== undefined) wire.hwid_override = delta.hwid_override;
  if (delta.smart_select !== undefined) wire.smart_select = delta.smart_select;
  if (delta.privacy_mode !== undefined) wire.privacy_mode = delta.privacy_mode;
  if (delta.solid_glass_fallback !== undefined) {
    wire.solid_glass_fallback = delta.solid_glass_fallback;
  }
  if (delta.sort_field !== undefined) wire.sort_field = delta.sort_field;
  if (delta.sort_direction !== undefined) wire.sort_direction = delta.sort_direction;
  if (delta.log_level !== undefined) wire.log_level = delta.log_level;
  if (delta.mixed_port !== undefined) wire.mixed_port = delta.mixed_port;
  if (delta.http_port !== undefined) wire.http_port = delta.http_port;
  if (delta.clash_api_port !== undefined) wire.clash_api_port = delta.clash_api_port;
  if (delta.custom_core_paths !== undefined) wire.custom_core_paths = delta.custom_core_paths;
  if (delta.interface) wire.interface = { ...base.interface, ...delta.interface };
  if (delta.tunnel) wire.tunnel = applyTunnelDelta(base.tunnel, delta.tunnel);
  if (delta.advanced) wire.advanced = { ...base.advanced, ...delta.advanced };
  if (delta.ping) wire.ping = { ...base.ping, ...delta.ping };
  if (delta.per_app) wire.per_app = { ...base.per_app, ...delta.per_app };
  return wire;
}

function indexLog(entry: LogEntry): IndexedLogEntry {
  return { ...entry, seq: nextLogSeq++ };
}

function isSameLog(a: LogEntry | undefined, b: LogEntry): boolean {
  return Boolean(
    a &&
      a.timestamp_ms === b.timestamp_ms &&
      a.source === b.source &&
      a.level === b.level &&
      a.message === b.message,
  );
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
  logs: IndexedLogEntry[];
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
  pingingSubIds: Set<string>;
  isPingingAll: boolean;
  isConnecting: boolean;
  isSettingUpPrivileges: boolean;
  grantingTunBackends: Set<CoreBackend>;
  isUpdatingKillSwitch: boolean;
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

  clearPendingSettings: () => void;
  flushPendingMutations: () => Promise<void>;
  toggleConnect: () => Promise<void>;
  connectToServer: (id: string) => Promise<void>;
  selectServer: (id: string | null, smartSelect: boolean) => Promise<void>;
  deleteServer: (id: string, undoMessage?: string, undoLabel?: string) => Promise<void>;
  undoDeleteServer: (id: string) => void;
  pingServer: (id: string) => Promise<void>;
  pingAll: (subscriptionId?: string | null) => Promise<void>;
  importFromText: (input: string) => Promise<boolean>;
  importFromClipboard: () => Promise<boolean>;
  updateSettings: (delta: SettingsDelta, immediate?: boolean) => Promise<void>;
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
  ) => Promise<boolean>;
  setSubscriptionHwidOverride: (id: string, sendHwidOverride: boolean | null) => Promise<boolean>;
  setSubscriptionSort: (
    id: string,
    sortField: ServerSortField | null,
    sortDirection: SortDirection | null,
  ) => Promise<void>;
  selectRoutingProfile: (profileId: string) => Promise<boolean>;
  regenerateInboundCredentials: (kind: "socks" | "http") => Promise<boolean>;
  regenerateHwid: () => Promise<boolean>;
  resetHwid: () => Promise<boolean>;
  deleteSubscription: (id: string) => Promise<void>;
  refreshSubscription: (id: string) => Promise<boolean>;
  refreshAllSubscriptions: () => Promise<void>;
  downloadCore: (backend: CoreBackend) => Promise<void>;
  grantTunPrivilege: (backend: CoreBackend) => Promise<void>;
  setupLinuxPrivileges: () => Promise<void>;
  removeLinuxPolkitRule: () => Promise<void>;
  setKillSwitchSettings: (settings: KillSwitchSettings) => Promise<boolean>;
  disableKillSwitch: () => Promise<void>;
  relaunchAsAdmin: () => Promise<void>;
  resetUserData: () => Promise<void>;
  resetSettings: () => Promise<void>;
  resetTunConfig: () => Promise<void>;
  restartBackgroundService: () => Promise<void>;
  clearLogs: () => Promise<void>;
  redetectCores: () => Promise<void>;
}

const emptyTick: TrafficTick = { up_bps: 0, down_bps: 0, total_up: 0, total_down: 0, timestamp_ms: 0 };

function cleanupListeners() {
  if (pingRaf !== null) {
    cancelAnimationFrame(pingRaf);
    pingRaf = null;
  }
  pendingPingResults.clear();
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
  const clearPendingSettings = () => {
    if (settingsDebounceTimer) {
      clearTimeout(settingsDebounceTimer);
      settingsDebounceTimer = null;
    }
    pendingSettingsDelta = {};
  };

  const flushSettings = async (): Promise<void> => {
    if (flushInFlight) {
      if (flushPromise) await flushPromise;
      return;
    }
    if (get().isUpdatingKillSwitch) return;
    if (isEmptyDelta(pendingSettingsDelta)) return;

    const base = lastServerSettings ?? get().snapshot?.settings;
    if (!base) return;

    const deltaToSend = pendingSettingsDelta;
    pendingSettingsDelta = {};
    const wirePatch = buildWireSettingsPatch(base, deltaToSend);
    if (Object.keys(wirePatch).length === 0) return;

    flushInFlight = true;
    flushPromise = (async () => {
      try {
        await api.updateSettings(wirePatch);
      } catch (e) {
        get().pushToast("error", String(e));
        const revertBase = lastServerSettings;
        if (revertBase) {
          set((s) =>
            s.snapshot
              ? {
                  snapshot: {
                    ...s.snapshot,
                    settings: isEmptyDelta(pendingSettingsDelta)
                      ? revertBase
                      : applySettingsDelta(revertBase, pendingSettingsDelta),
                  },
                }
              : s,
          );
        }
      } finally {
        flushInFlight = false;
        flushPromise = null;
        if (!get().isUpdatingKillSwitch && !isEmptyDelta(pendingSettingsDelta)) {
          void flushSettings();
        }
      }
    })();

    await flushPromise;
  };

  const drainPendingBeforeCriticalMutation = async () => {
    if (settingsDebounceTimer) {
      clearTimeout(settingsDebounceTimer);
      settingsDebounceTimer = null;
    }
    if (!isEmptyDelta(pendingSettingsDelta)) {
      await flushSettings();
    } else if (flushPromise) {
      await flushPromise;
    }
  };

  const flushPingBatch = () => {
    pingRaf = null;
    if (pendingPingResults.size === 0) return;
    const batch = pendingPingResults;
    pendingPingResults = new Map();
    const now = Date.now();
    set((state) => {
      const nextPingSet = new Set(state.pingingIds);
      for (const id of batch.keys()) nextPingSet.delete(id);
      if (!state.snapshot) return { pingingIds: nextPingSet };
      let changed = false;
      const servers = state.snapshot.servers.map((srv) => {
        const res = batch.get(srv.id);
        if (!res) return srv;
        changed = true;
        return {
          ...srv,
          ping_ms: res.ping_ms,
          ping_error: res.ping_error,
          ping_method: res.ping_method,
          last_pinged_at: now,
        };
      });
      return changed
        ? { pingingIds: nextPingSet, snapshot: { ...state.snapshot, servers } }
        : { pingingIds: nextPingSet };
    });
  };

  const schedulePing = (p: PingResult) => {
    pendingPingResults.set(p.id, p);
    if (pingRaf === null) {
      pingRaf = requestAnimationFrame(flushPingBatch);
    }
  };

  const applySnapshotFromBackend = (s: AppStateSnapshot) => {
    lastServerSettings = s.settings;
    if (!isEmptyDelta(pendingSettingsDelta)) {
      set({
        snapshot: {
          ...s,
          settings: applySettingsDelta(s.settings, pendingSettingsDelta),
        },
      });
    } else {
      set({ snapshot: s });
    }
  };

  const appendLog = (l: LogEntry) => {
    set((state) => {
      const last = state.logs[state.logs.length - 1];
      if (isSameLog(last, l)) {
        return state;
      }
      return { logs: [...state.logs.slice(-(MAX_LOGS - 1)), indexLog(l)] };
    });
  };

  const drainSelectQueue = async () => {
    if (selectInFlight) return;
    while (queuedSelect) {
      const job = queuedSelect;
      queuedSelect = null;
      selectInFlight = true;
      try {
        await api.selectServer(job.id, job.smartSelect);
      } catch (e) {
        get().pushToast("error", String(e));
      } finally {
        selectInFlight = false;
        for (const r of job.resolvers) r();
      }
    }
  };

  const flushPendingMutations = async () => {
    if (settingsDebounceTimer) {
      clearTimeout(settingsDebounceTimer);
      settingsDebounceTimer = null;
    }
    const jobs: Promise<unknown>[] = [];
    if (!isEmptyDelta(pendingSettingsDelta)) {
      jobs.push(flushSettings());
    } else if (flushPromise) {
      jobs.push(flushPromise);
    }
    const deleteIds = Array.from(pendingDeleteTimers.keys());
    if (deleteIds.length > 0) {
      for (const id of deleteIds) {
        const timer = pendingDeleteTimers.get(id);
        if (timer) clearTimeout(timer);
        pendingDeleteTimers.delete(id);
      }
      jobs.push(
        Promise.allSettled(deleteIds.map((id) => api.deleteServer(id))).finally(() => {
          set((s) => {
            const next = new Set(s.pendingDeletedServerIds);
            for (const id of deleteIds) next.delete(id);
            return { pendingDeletedServerIds: next };
          });
        }),
      );
    }
    if (jobs.length > 0) {
      await Promise.allSettled(jobs);
    }
  };

  if (typeof window !== "undefined") {
    const win = window as unknown as { __prismBeforeUnloadBound?: boolean };
    if (!win.__prismBeforeUnloadBound) {
      win.__prismBeforeUnloadBound = true;
      const triggerFlush = () => {
        void flushPendingMutations();
      };
      window.addEventListener("beforeunload", triggerFlush);
      window.addEventListener("pagehide", triggerFlush);
      if (typeof document !== "undefined") {
        document.addEventListener("visibilitychange", () => {
          if (document.visibilityState === "hidden") {
            triggerFlush();
          }
        });
      }
    }
  }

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
    pingingSubIds: new Set<string>(),
    isPingingAll: false,
    isConnecting: false,
    isSettingUpPrivileges: false,
    grantingTunBackends: new Set<CoreBackend>(),
    isUpdatingKillSwitch: false,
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

      // Buffer events that arrive while the initial snapshot & logs are being fetched.
      let ready = false;
      let bufferedState: AppStateSnapshot | null = null;
      const bufferedLogs: LogEntry[] = [];
      const bufferedPings: PingResult[] = [];
      const bufferedTraffic: TrafficTick[] = [];
      const bufferedDownloads: CoreDownloadProgress[] = [];
      const bufferedToasts: Array<{ level: string; message: string }> = [];

      const unlisteners = await subscribeBackendEvents({
        onState: (s) => {
          if (gen !== initGeneration) return;
          if (!ready) {
            bufferedState = s;
            return;
          }
          applySnapshotFromBackend(s);
        },
        onPing: (p) => {
          if (gen !== initGeneration) return;
          if (!ready) {
            bufferedPings.push(p);
            return;
          }
          schedulePing(p);
        },
        onTraffic: (t) => {
          if (gen !== initGeneration) return;
          if (!ready) {
            bufferedTraffic.push(t);
            return;
          }
          set((state) => ({
            currentTraffic: t,
            trafficHistory: [...state.trafficHistory.slice(-(TRAFFIC_HISTORY_LEN - 1)), t],
          }));
        },
        onLog: (l) => {
          if (gen !== initGeneration) return;
          if (!ready) {
            bufferedLogs.push(l);
            return;
          }
          appendLog(l);
        },
        onCoreDownload: (p) => {
          if (gen !== initGeneration) return;
          if (!ready) {
            bufferedDownloads.push(p);
            return;
          }
          set((state) => ({
            downloadProgress: { ...state.downloadProgress, [p.backend]: p },
          }));
        },
        onToast: (t) => {
          if (gen !== initGeneration) return;
          if (!ready) {
            bufferedToasts.push(t);
            return;
          }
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

      try {
        const unlistenClose = await getCurrentWindow().onCloseRequested(() => {
          void flushPendingMutations();
        });
        if (gen !== initGeneration) {
          unlistenClose();
          cleanupListeners();
          return () => {};
        }
        activeUnlisteners.push(unlistenClose);
      } catch {
        // ignore in non-Tauri preview
      }

      const [snapshot, logs] = await Promise.all([api.getStateSnapshot(), api.getCoreLogs()]);
      if (gen !== initGeneration) {
        cleanupListeners();
        return () => {};
      }

      const initialSnap = bufferedState ?? snapshot;
      lastServerSettings = initialSnap.settings;

      const mergedLogs: IndexedLogEntry[] = logs.map(indexLog);
      for (const bl of bufferedLogs) {
        const last = mergedLogs[mergedLogs.length - 1];
        if (!isSameLog(last, bl)) {
          mergedLogs.push(indexLog(bl));
        }
      }
      const trimmedLogs = mergedLogs.slice(-MAX_LOGS);

      const initialDownloads: Partial<Record<CoreBackend, CoreDownloadProgress>> = {
        ...get().downloadProgress,
      };
      for (const dl of bufferedDownloads) {
        initialDownloads[dl.backend] = dl;
      }

      set((state) => {
        let nextTrafficHistory = state.trafficHistory;
        let nextCurrentTraffic = state.currentTraffic;
        for (const tk of bufferedTraffic) {
          nextCurrentTraffic = tk;
          nextTrafficHistory = [...nextTrafficHistory.slice(-(TRAFFIC_HISTORY_LEN - 1)), tk];
        }
        return {
          snapshot: isEmptyDelta(pendingSettingsDelta)
            ? initialSnap
            : {
                ...initialSnap,
                settings: applySettingsDelta(initialSnap.settings, pendingSettingsDelta),
              },
          logs: trimmedLogs,
          trafficHistory: nextTrafficHistory,
          currentTraffic: nextCurrentTraffic,
          downloadProgress: initialDownloads,
          initialized: true,
        };
      });

      ready = true;

      for (const p of bufferedPings) schedulePing(p);
      for (const t of bufferedToasts) {
        const lvl = (["info", "success", "warn", "error"].includes(t.level)
          ? t.level
          : "info") as ToastMessage["level"];
        get().pushToast(lvl, t.message);
      }

      return () => {
        if (gen === initGeneration) {
          cleanupListeners();
        }
      };
    },

    clearPendingSettings,
    flushPendingMutations,

    setActiveTab: (tab, section = null) =>
      set({ activeTab: tab, settingsSection: tab === "settings" ? section : null }),
    setSettingsSection: (section) => set({ settingsSection: section }),
    setStatisticsSection: (section) =>
      set({ activeTab: "statistics", statisticsSection: section }),
    runNetworkDiagnostics: async () => {
      if (get().isRunningDiagnostics) return;
      const reqSeq = ++diagnosticsReqSeq;
      const startFp = connectionFingerprint(get().snapshot);
      set({ isRunningDiagnostics: true });
      try {
        const report = await api.runNetworkDiagnostics();
        if (
          reqSeq !== diagnosticsReqSeq ||
          connectionFingerprint(get().snapshot) !== startFp
        ) {
          return;
        }
        const exitIps = [report.ip_geo.ipv4, report.ip_geo.ipv6].filter(
          (x): x is string => Boolean(x),
        );
        const webrtc = await runWebRtcLeakCheck(exitIps, report.vpn_connected);
        if (
          reqSeq !== diagnosticsReqSeq ||
          connectionFingerprint(get().snapshot) !== startFp
        ) {
          return;
        }
        set({ diagnosticsReport: report, webrtcResult: webrtc });
      } catch (e) {
        if (reqSeq === diagnosticsReqSeq) {
          get().pushToast("error", String(e));
        }
      } finally {
        if (reqSeq === diagnosticsReqSeq) {
          set({ isRunningDiagnostics: false });
        }
      }
    },
    refreshServiceChecks: async () => {
      if (get().isRefreshingServices || get().isRunningDiagnostics) return;
      const reqSeq = ++servicesReqSeq;
      const startFp = connectionFingerprint(get().snapshot);
      const prevCheckedAt = get().diagnosticsReport?.checked_at;
      set({ isRefreshingServices: true });
      try {
        const services = await api.checkServiceAvailability(null);
        if (
          reqSeq !== servicesReqSeq ||
          connectionFingerprint(get().snapshot) !== startFp
        ) {
          return;
        }
        set((s) =>
          s.diagnosticsReport && s.diagnosticsReport.checked_at === prevCheckedAt
            ? { diagnosticsReport: { ...s.diagnosticsReport, services } }
            : s,
        );
      } catch (e) {
        if (reqSeq === servicesReqSeq) {
          get().pushToast("error", String(e));
        }
      } finally {
        if (reqSeq === servicesReqSeq) {
          set({ isRefreshingServices: false });
        }
      }
    },
    checkCustomService: async (target) => {
      const trimmed = target.trim();
      if (!trimmed || get().isCheckingCustomService) return;
      const reqSeq = ++customServiceReqSeq;
      const startFp = connectionFingerprint(get().snapshot);
      set({ isCheckingCustomService: true });
      try {
        const [item] = await api.checkServiceAvailability(trimmed);
        if (
          reqSeq !== customServiceReqSeq ||
          connectionFingerprint(get().snapshot) !== startFp
        ) {
          return;
        }
        if (item) {
          set({ customServiceResult: item });
        }
      } catch (e) {
        if (reqSeq === customServiceReqSeq) {
          get().pushToast("error", String(e));
        }
      } finally {
        if (reqSeq === customServiceReqSeq) {
          set({ isCheckingCustomService: false });
        }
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
      if (get().isConnecting) return;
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

    connectToServer: async (id) => {
      const snap = get().snapshot;
      if (!snap) return;
      if (snap.connection.status === "connected" && snap.connection.server_id === id) {
        return;
      }
      if (snap.settings.smart_select || snap.settings.active_server_id !== id) {
        await get().selectServer(id, false);
      }
      const fresh = get();
      const freshStatus = fresh.snapshot?.connection.status;
      if (!fresh.isConnecting && freshStatus !== "connected" && freshStatus !== "connecting") {
        await fresh.toggleConnect();
      }
    },

    selectServer: (id, smartSelect) => {
      return new Promise<void>((resolve) => {
        if (queuedSelect) {
          queuedSelect.id = id;
          queuedSelect.smartSelect = smartSelect;
          queuedSelect.resolvers.push(resolve);
        } else {
          queuedSelect = { id, smartSelect, resolvers: [resolve] };
        }
        void drainSelectQueue();
      });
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
      const batchKey = subscriptionId ?? "__all__";
      if (get().pingingSubIds.has(batchKey)) return;
      if (subscriptionId === null && activePingBatches > 0) return;
      if (subscriptionId !== null && get().pingingSubIds.has("__all__")) return;

      const ids = snap.servers
        .filter((srv) => !subscriptionId || srv.subscription_id === subscriptionId)
        .map((srv) => srv.id);
      if (ids.length === 0) return;

      activePingBatches += 1;
      set((s) => {
        const nextIds = new Set(s.pingingIds);
        for (const id of ids) nextIds.add(id);
        const nextSubs = new Set(s.pingingSubIds);
        nextSubs.add(batchKey);
        return { isPingingAll: true, pingingIds: nextIds, pingingSubIds: nextSubs };
      });
      try {
        await api.pingAllServers(subscriptionId);
      } catch (e) {
        get().pushToast("error", String(e));
      } finally {
        activePingBatches = Math.max(0, activePingBatches - 1);
        set((s) => {
          const nextIds = new Set(s.pingingIds);
          for (const id of ids) nextIds.delete(id);
          const nextSubs = new Set(s.pingingSubIds);
          nextSubs.delete(batchKey);
          return {
            isPingingAll: activePingBatches > 0,
            pingingIds: nextIds,
            pingingSubIds: nextSubs,
          };
        });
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
        return true;
      } catch (e) {
        get().pushToast("error", String(e));
        return false;
      }
    },

    updateSettings: async (delta, immediate = false) => {
      // Optimistically apply locally so sliders, theme, language & scale feel instantaneous.
      set((s) => {
        if (!s.snapshot) return s;
        return {
          snapshot: {
            ...s.snapshot,
            settings: applySettingsDelta(s.snapshot.settings, delta),
          },
        };
      });

      pendingSettingsDelta = mergeSettingsDelta(pendingSettingsDelta, delta);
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
        return true;
      } catch (e) {
        get().pushToast("error", String(e));
        return false;
      }
    },

    setSubscriptionHwidOverride: async (id, sendHwidOverride) => {
      try {
        await api.setSubscriptionHwidOverride(id, sendHwidOverride);
        return true;
      } catch (e) {
        get().pushToast("error", String(e));
        return false;
      }
    },

    setSubscriptionSort: async (id, sortField, sortDirection) => {
      try {
        await api.setSubscriptionSort(id, sortField, sortDirection);
      } catch (e) {
        get().pushToast("error", String(e));
      }
    },

    selectRoutingProfile: async (profileId) => {
      try {
        await api.selectRoutingProfile(profileId);
        return true;
      } catch (e) {
        get().pushToast("error", String(e));
        return false;
      }
    },

    regenerateInboundCredentials: async (kind) => {
      await drainPendingBeforeCriticalMutation();
      try {
        await api.regenerateInboundCredentials(kind);
        return true;
      } catch (e) {
        get().pushToast("error", String(e));
        return false;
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
        return true;
      } catch (e) {
        get().pushToast("error", String(e));
        return false;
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
      const cur = get().downloadProgress[backend];
      if (cur && ["fetching_release", "downloading", "extracting"].includes(cur.stage)) {
        return;
      }
      try {
        await api.downloadCore(backend);
      } catch (e) {
        const msg = String(e);
        set((s) => ({
          downloadProgress: {
            ...s.downloadProgress,
            [backend]: {
              backend,
              stage: "error",
              downloaded_bytes: 0,
              total_bytes: null,
              percent: null,
              version: null,
              message: msg,
            },
          },
        }));
        get().pushToast("error", msg);
      }
    },

    grantTunPrivilege: async (backend) => {
      if (get().grantingTunBackends.has(backend)) return;
      set((s) => {
        const next = new Set(s.grantingTunBackends);
        next.add(backend);
        return { grantingTunBackends: next };
      });
      try {
        await api.grantTunPrivilege(backend);
      } catch (e) {
        get().pushToast("error", String(e));
      } finally {
        set((s) => {
          const next = new Set(s.grantingTunBackends);
          next.delete(backend);
          return { grantingTunBackends: next };
        });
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

    setKillSwitchSettings: async (settings) => {
      if (get().isUpdatingKillSwitch) return false;
      await drainPendingBeforeCriticalMutation();
      set({ isUpdatingKillSwitch: true });
      try {
        await api.setKillSwitchSettings(settings);
        return true;
      } catch (e) {
        get().pushToast("error", String(e));
        return false;
      } finally {
        set({ isUpdatingKillSwitch: false });
        if (!isEmptyDelta(pendingSettingsDelta)) {
          void flushSettings();
        }
      }
    },

    disableKillSwitch: async () => {
      if (get().isUpdatingKillSwitch) return;
      await drainPendingBeforeCriticalMutation();
      set({ isUpdatingKillSwitch: true });
      try {
        await api.disableKillSwitch();
      } catch (e) {
        get().pushToast("error", String(e));
      } finally {
        set({ isUpdatingKillSwitch: false });
        if (!isEmptyDelta(pendingSettingsDelta)) {
          void flushSettings();
        }
      }
    },

    relaunchAsAdmin: async () => {
      try {
        await api.relaunchAsAdmin();
      } catch (e) {
        get().pushToast("error", String(e));
      }
    },

    resetUserData: async () => {
      clearPendingSettings();
      await api.resetUserData();
    },

    resetSettings: async () => {
      clearPendingSettings();
      await api.resetSettings();
    },

    resetTunConfig: async () => {
      clearPendingSettings();
      await api.resetTunConfig();
    },

    restartBackgroundService: async () => {
      await drainPendingBeforeCriticalMutation();
      await api.restartBackgroundService();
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
