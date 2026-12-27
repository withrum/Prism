import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  AppStateSnapshot,
  CoreBackend,
  CoreBinaryInfo,
  CoreDownloadProgress,
  DeviceIdentityInfo,
  GeneratedConfigPreview,
  ImportReport,
  InstalledApp,
  KillSwitchSettings,
  LogEntry,
  NetworkDiagnosticsReport,
  PingResult,
  RoutingProfile,
  ServerSortField,
  ServiceCheckItem,
  SettingsPatch,
  SortDirection,
  SystemAboutInfo,
  TrafficTick,
} from "../types/prism";

export const api = {
  getStateSnapshot: () => invoke<AppStateSnapshot>("get_state_snapshot"),
  importFromText: (input: string) => invoke<ImportReport>("import_from_text", { input }),
  importFromClipboard: () => invoke<ImportReport>("import_from_clipboard"),
  addSubscription: (
    url: string,
    opts?: {
      name?: string;
      hideSettings?: boolean;
      encrypted?: boolean;
      allowInsecure?: boolean;
      sendHwidOverride?: boolean | null;
    },
  ) =>
    invoke<ImportReport>("add_subscription", {
      url,
      name: opts?.name?.trim() ? opts.name.trim() : null,
      hideSettings: opts?.hideSettings ?? false,
      encrypted: opts?.encrypted ?? false,
      allowInsecure: opts?.allowInsecure ?? false,
      sendHwidOverride: opts?.sendHwidOverride ?? null,
    }),
  updateSubscription: (
    id: string,
    name: string,
    url: string,
    enabled: boolean,
    opts?: { hideSettings?: boolean; encrypted?: boolean; allowInsecure?: boolean },
  ) =>
    invoke<void>("update_subscription", {
      id,
      name,
      url,
      enabled,
      hideSettings: opts?.hideSettings ?? null,
      encrypted: opts?.encrypted ?? null,
      allowInsecure: opts?.allowInsecure ?? null,
    }),
  setSubscriptionHwidOverride: (id: string, sendHwidOverride: boolean | null) =>
    invoke<void>("set_subscription_hwid_override", { id, sendHwidOverride }),
  setSubscriptionSort: (
    id: string,
    sortField: ServerSortField | null,
    sortDirection: SortDirection | null,
  ) => invoke<void>("set_subscription_sort", { id, sortField, sortDirection }),
  deleteSubscription: (id: string) => invoke<void>("delete_subscription", { id }),
  refreshSubscription: (id: string) => invoke<ImportReport>("refresh_subscription", { id }),
  refreshAllSubscriptions: () => invoke<number>("refresh_all_subscriptions"),
  deleteServer: (id: string) => invoke<void>("delete_server", { id }),
  selectServer: (id: string | null, smartSelect: boolean) =>
    invoke<void>("select_server", { id, smartSelect }),
  pingServer: (id: string) => invoke<PingResult>("ping_server", { id }),
  pingAllServers: (subscriptionId: string | null = null) =>
    invoke<number>("ping_all_servers", { subscriptionId }),
  connectVpn: () => invoke<void>("connect_vpn"),
  disconnectVpn: () => invoke<void>("disconnect_vpn"),
  updateSettings: (patch: SettingsPatch) => invoke<void>("update_settings", { patch }),
  saveRoutingProfile: (
    jsonStr: string,
    profileId?: string | null,
    subscriptionId?: string | null,
  ) =>
    invoke<RoutingProfile>("save_routing_profile", {
      jsonStr,
      profileId: profileId ?? null,
      subscriptionId: subscriptionId ?? null,
    }),
  importRoutingProfile: (raw: string, subscriptionId?: string | null) =>
    invoke<RoutingProfile>("import_routing_profile", {
      raw,
      subscriptionId: subscriptionId ?? null,
    }),
  downloadGeoAsset: (kind: "geoip" | "geosite", url: string, profileId?: string | null) =>
    invoke<number>("download_geo_asset", {
      kind,
      url,
      profileId: profileId ?? null,
    }),
  deleteRoutingProfile: (profileId: string) =>
    invoke<void>("delete_routing_profile", { profileId }),
  selectRoutingProfile: (profileId: string) =>
    invoke<void>("select_routing_profile", { profileId }),
  validateRoutingJson: (jsonStr: string) =>
    invoke<RoutingProfile>("validate_routing_json", { jsonStr }),
  discoverInstalledApps: () => invoke<InstalledApp[]>("discover_installed_apps"),
  previewCoreConfig: (serverId?: string | null) =>
    invoke<GeneratedConfigPreview>("preview_core_config", { serverId: serverId ?? null }),
  getServerRawConfig: (id: string) => invoke<string>("get_server_raw_config", { id }),
  detectCores: () => invoke<CoreBinaryInfo[]>("detect_cores"),
  downloadCore: (backend: CoreBackend) => invoke<CoreBinaryInfo>("download_core", { backend }),
  grantTunPrivilege: (backend: CoreBackend) => invoke<string>("grant_tun_privilege", { backend }),
  setupLinuxPrivileges: () => invoke<string>("setup_linux_privileges"),
  removeLinuxPolkitRule: () => invoke<string>("remove_linux_polkit_rule"),
  getAboutInfo: () => invoke<SystemAboutInfo>("get_about_info"),
  regenerateHwid: () => invoke<DeviceIdentityInfo>("regenerate_hwid"),
  resetHwid: () => invoke<DeviceIdentityInfo>("reset_hwid"),
  resetUserData: () => invoke<void>("reset_user_data"),
  resetSettings: () => invoke<void>("reset_settings"),
  resetTunConfig: () => invoke<void>("reset_tun_config"),
  restartBackgroundService: () => invoke<void>("restart_background_service"),
  regenerateInboundCredentials: (kind: "socks" | "http") =>
    invoke<void>("regenerate_inbound_credentials", { kind }),
  getCoreLogs: () => invoke<LogEntry[]>("get_core_logs"),
  clearCoreLogs: () => invoke<void>("clear_core_logs"),
  runNetworkDiagnostics: () => invoke<NetworkDiagnosticsReport>("run_network_diagnostics"),
  checkServiceAvailability: (target?: string | null) =>
    invoke<ServiceCheckItem[]>("check_service_availability", { target: target ?? null }),
  setKillSwitchSettings: (settings: KillSwitchSettings) =>
    invoke<void>("set_kill_switch_settings", { settings }),
  disableKillSwitch: () => invoke<void>("disable_kill_switch"),
  relaunchAsAdmin: () => invoke<void>("relaunch_as_admin"),
  quitApp: () => invoke<void>("quit_app"),
};

export async function subscribeBackendEvents(handlers: {
  onState: (s: AppStateSnapshot) => void;
  onPing: (p: PingResult) => void;
  onTraffic: (t: TrafficTick) => void;
  onLog: (l: LogEntry) => void;
  onCoreDownload: (p: CoreDownloadProgress) => void;
  onToast: (t: { level: string; message: string }) => void;
}): Promise<UnlistenFn[]> {
  return Promise.all([
    listen<AppStateSnapshot>("state-changed", (e) => handlers.onState(e.payload)),
    listen<PingResult>("ping-result", (e) => handlers.onPing(e.payload)),
    listen<TrafficTick>("traffic-tick", (e) => handlers.onTraffic(e.payload)),
    listen<LogEntry>("core-log", (e) => handlers.onLog(e.payload)),
    listen<CoreDownloadProgress>("core-download-progress", (e) => handlers.onCoreDownload(e.payload)),
    listen<{ level: string; message: string }>("toast", (e) => handlers.onToast(e.payload)),
  ]);
}
