export type LooseString<T extends string> = T | (string & {});

export type ProtocolKind = "vless" | "hysteria2" | "trojan" | "wireguard" | "amneziawg";
export type TransportMode = "tun_proxy" | "proxy_only" | "tun_only";
export type CoreBackend = "sing-box" | "xray" | "tun2proxy";
export type PerAppMode = "system_default" | "only_selected" | "bypass_selected";
export type ConnectionStatus = "disconnected" | "connecting" | "connected" | "error";
export type ServerSortField = "name" | "ping" | "protocol" | "added";
export type SortDirection = "asc" | "desc";
export type InboundAuthMode = "auto" | "none" | "custom";
export type PingType = "proxy_get" | "proxy_head" | "tcp" | "icmp";
export type ProxyPingMode = "default" | "double" | "keepalive";
export type PingDisplayMode = "time" | "icon";
export type KillSwitchMode = "off" | "session" | "always_on";

export interface KillSwitchSettings {
  mode: KillSwitchMode;
  allow_lan: boolean;
  allow_ipv6_link_local: boolean;
  persist_on_reboot: boolean;
}

export interface KillSwitchStatus {
  mode: KillSwitchMode;
  armed: boolean;
  armed_mode: KillSwitchMode | null;
  blocking_traffic: boolean;
  recovered_from_crash: boolean;
  has_privilege: boolean;
  backend_name: string;
  error: string | null;
}

export interface TlsConfig {
  security: string;
  sni: string | null;
  fingerprint: string | null;
  alpn: string[];
  insecure: boolean;
  reality_public_key: string | null;
  reality_short_id: string | null;
  reality_spider_x: string | null;
}

export interface TransportConfig {
  network: string;
  path: string | null;
  host: string | null;
  service_name: string | null;
  authority: string | null;
  mode: string | null;
  extra: string | null;
  early_data: number | null;
  header_type: string | null;
}

export interface AmneziaWgParams {
  jc: number | null;
  jmin: number | null;
  jmax: number | null;
  s1: number | null;
  s2: number | null;
  s3: number | null;
  s4: number | null;
  h1: string | null;
  h2: string | null;
  h3: string | null;
  h4: string | null;
  extra: Record<string, string>;
}

export type ProtocolConfig =
  | { kind: "vless"; uuid: string; flow: string | null; encryption: string; tls: TlsConfig; transport: TransportConfig }
  | { kind: "trojan"; password: string; tls: TlsConfig; transport: TransportConfig }
  | {
      kind: "hysteria2";
      auth: string;
      sni: string | null;
      insecure: boolean;
      obfs: string | null;
      obfs_password: string | null;
      pin_sha256: string | null;
      ports: string | null;
      up_mbps: number | null;
      down_mbps: number | null;
      alpn: string[];
    }
  | {
      kind: "wireguard";
      private_key: string;
      public_key: string;
      preshared_key: string | null;
      addresses: string[];
      mtu: number | null;
      reserved: number[] | null;
      dns: string[];
      allowed_ips: string[];
      keepalive: number | null;
      awg: AmneziaWgParams | null;
    };

export interface ServerNode {
  id: string;
  subscription_id: string | null;
  name: string;
  protocol: ProtocolKind;
  address: string;
  port: number;
  raw_uri: string;
  raw_json?: string | null;
  config: ProtocolConfig;
  ping_ms: number | null;
  ping_error: string | null;
  ping_method: string | null;
  last_pinged_at: number | null;
  added_at: number;
}

export interface SubscriptionUserInfo {
  upload: number | null;
  download: number | null;
  total: number | null;
  expire: number | null;
}

export interface Subscription {
  id: string;
  name: string;
  url: string;
  enabled: boolean;
  hide_settings: boolean;
  encrypted: boolean;
  allow_insecure: boolean;
  send_hwid_override?: boolean | null;
  sort_field?: ServerSortField | null;
  sort_direction?: SortDirection | null;
  announce: string | null;
  announce_url: string | null;
  last_updated_at: number | null;
  last_error: string | null;
  userinfo: SubscriptionUserInfo | null;
  update_interval_hours: number | null;
  web_page_url: string | null;
  support_url: string | null;
  embedded_routing_id: string | null;
  created_at: number;
}

export type RoutingSource =
  | { type: "default" }
  | { type: "user" }
  | { type: "subscription"; subscription_id: string };

export interface RoutingProfile {
  id: string;
  source: RoutingSource;
  Name: string;
  GlobalProxy: "true" | "false" | boolean;
  RouteOrder: string[];
  DomainStrategy: string;
  RemoteDNSType: string;
  RemoteDNSDomain: string;
  RemoteDNSIP: string;
  DomesticDNSType: string;
  DomesticDNSDomain: string;
  DomesticDNSIP: string;
  Geoipurl: string;
  Geositeurl: string;
  EnableFakeDNS?: "true" | "false" | boolean;
  geoip_updated_at?: number | null;
  geosite_updated_at?: number | null;
  DnsHosts: Record<string, string>;
  DirectSites: string[];
  DirectIp: string[];
  ProxySites: string[];
  ProxyIp: string[];
  BlockSites: string[];
  BlockIp: string[];
}

export interface PerAppConfig {
  mode: PerAppMode;
  selected_apps: string[];
  blocked_apps: string[];
}

export interface InterfaceSettings {
  language: LooseString<"en" | "ru">;
  theme: LooseString<"material3" | "liquid-fluid">;
  theme_mode: LooseString<"dark" | "light">;
  accent_color: string;
  fluid_accent_color: string;
  ui_scale: number;
  graphics_backend: string;
}

export interface SocksInboundSettings {
  port: number;
  auth_mode: InboundAuthMode;
  username: string;
  password: string;
}

export interface HttpInboundSettings {
  enabled: boolean;
  port: number;
  auth_mode: InboundAuthMode;
  username: string;
  password: string;
}

export type NoiseType = "rand" | "str" | "base64" | "hex";
export type QuicMuxHandling = "reject" | "allow" | "skip";
export type UserAgentPreset = "default" | "happ" | "incy" | "custom";

export interface FragmentationSettings {
  packets: string;
  length: string;
  delay: string;
  max_split: string;
}

export interface NoiseSettings {
  noise_type: LooseString<NoiseType>;
  packet: string;
  delay: string;
  reset: string;
}

export interface MultiplexerSettings {
  concurrency: number;
  xudp_concurrency: number;
  xudp_proxy_udp443: LooseString<QuicMuxHandling>;
}

export interface TunnelSettings {
  user_agent_preset: LooseString<UserAgentPreset>;
  custom_user_agent: string;
  enable_fragmentation: boolean;
  fragmentation: FragmentationSettings;
  enable_noises: boolean;
  noises: NoiseSettings;
  enable_multiplexer: boolean;
  mux: MultiplexerSettings;
  preferred_ip_type: string;
  allow_lan: boolean;
  socks: SocksInboundSettings;
  http: HttpInboundSettings;
  kill_switch: KillSwitchSettings;
}

export interface AdvancedSettings {
  use_local_dns: boolean;
  use_dns_from_json: boolean;
  enable_server_resolving: boolean;
  server_resolving_dns_ip: string;
  server_resolving_dns_domain: string;
  packet_sniffing: boolean;
  launch_at_startup: boolean;
  system_proxy: boolean;
  bypass_local_addresses: boolean;
  system_proxy_exclusions: string[];
  excluded_routes: string[];
  tun_enabled: boolean;
  tun_stack: string;
  tun_config_preset: string;
  enable_dns_for_tun: boolean;
}

export interface PingSettings {
  ping_type: PingType;
  proxy_mode: ProxyPingMode;
  test_url: string;
  max_concurrent: number;
  display_mode: PingDisplayMode;
}

export interface AppSettings {
  transport_mode: TransportMode;
  core_backend: CoreBackend;
  routing_enabled: boolean;
  active_routing_id: string | null;
  auto_update_interval_minutes: number;
  disallow_duplicate_servers: boolean;
  send_hwid: boolean;
  device_name: string;
  hwid_override: string | null;
  smart_select: boolean;
  active_server_id: string | null;
  privacy_mode: boolean;
  solid_glass_fallback: boolean;
  sort_field: ServerSortField;
  sort_direction: SortDirection;
  log_level: string;
  mixed_port: number;
  http_port: number;
  clash_api_port: number;
  custom_core_paths: Partial<Record<CoreBackend, string>>;
  per_app: PerAppConfig;
  interface: InterfaceSettings;
  tunnel: TunnelSettings;
  advanced: AdvancedSettings;
  ping: PingSettings;
}

export type TunnelSettingsDelta = Partial<
  Omit<TunnelSettings, "kill_switch" | "socks" | "http" | "fragmentation" | "noises" | "mux">
> & {
  socks?: Partial<SocksInboundSettings>;
  http?: Partial<HttpInboundSettings>;
  fragmentation?: Partial<FragmentationSettings>;
  noises?: Partial<NoiseSettings>;
  mux?: Partial<MultiplexerSettings>;
};

export type SettingsDelta = Partial<
  Omit<
    AppSettings,
    | "active_routing_id"
    | "active_server_id"
    | "interface"
    | "tunnel"
    | "advanced"
    | "ping"
    | "per_app"
  >
> & {
  interface?: Partial<InterfaceSettings>;
  tunnel?: TunnelSettingsDelta;
  advanced?: Partial<AdvancedSettings>;
  ping?: Partial<PingSettings>;
  per_app?: Partial<PerAppConfig>;
};

export type SettingsPatch = Partial<Omit<AppSettings, "active_routing_id" | "active_server_id">>;

export interface ConnectionInfo {
  status: ConnectionStatus;
  server_id: string | null;
  server_name: string | null;
  server_tag: string | null;
  smart_select: boolean;
  mode: TransportMode;
  backend: CoreBackend;
  effective_backend: CoreBackend;
  auto_fallback_reason: string | null;
  needs_tun_privilege: boolean;
  error: string | null;
  connected_at: number | null;
}

export interface TrafficTick {
  up_bps: number;
  down_bps: number;
  total_up: number;
  total_down: number;
  timestamp_ms: number;
}

export interface LogEntry {
  timestamp_ms: number;
  level: string;
  source: string;
  message: string;
}

export interface IndexedLogEntry extends LogEntry {
  seq: number;
}

export interface CoreBinaryInfo {
  backend: CoreBackend;
  available: boolean;
  path: string | null;
  version: string | null;
  source: LooseString<"custom" | "downloaded" | "bundled" | "system" | "missing">;
  has_tun_privilege: boolean;
  privilege_hint: string;
}

export interface CoreDownloadProgress {
  backend: CoreBackend;
  stage: LooseString<"fetching_release" | "downloading" | "extracting" | "done" | "error">;
  downloaded_bytes: number;
  total_bytes: number | null;
  percent: number | null;
  version: string | null;
  message: string;
}

export interface DeviceIdentityInfo {
  hwid: string;
  device_os: string;
  ver_os: string;
  device_model: string;
  default_device_model: string;
  is_overridden: boolean;
}

export interface SystemAboutInfo {
  app_version: string;
  hwid: string;
  os: string;
  arch: string;
  os_pretty: string;
  cores: CoreBinaryInfo[];
}

export interface GeneratedConfigPreview {
  backend: CoreBackend;
  effective_backend: CoreBackend;
  auto_fallback_reason: string | null;
  mode: TransportMode;
  primary_name: string;
  primary_config: string;
  secondary_name: string | null;
  secondary_config: string | null;
  cli_args: string[];
  warnings: string[];
}

export interface InstalledApp {
  name: string;
  process: string;
}

export interface PingResult {
  id: string;
  ping_ms: number | null;
  ping_error: string | null;
  ping_method: string | null;
}

export interface ImportReport {
  servers_added: number;
  servers_total_parsed: number;
  subscription_id: string | null;
  routing_imported: boolean;
  errors: string[];
  summary: string;
}

export interface LinuxPrivilegeStatus {
  is_linux: boolean;
  is_root: boolean;
  polkit_rule_installed: boolean;
  polkit_rule_path: string;
  killswitch_helper_installed: boolean;
  nft_available: boolean;
  all_cores_have_caps: boolean;
  cores_missing_caps: CoreBackend[];
  summary: string;
}

export interface AppStateSnapshot {
  servers: ServerNode[];
  subscriptions: Subscription[];
  routing_profiles: RoutingProfile[];
  settings: AppSettings;
  connection: ConnectionInfo;
  kill_switch: KillSwitchStatus;
  cores: CoreBinaryInfo[];
  linux_privileges: LinuxPrivilegeStatus;
  device_identity: DeviceIdentityInfo;
  app_version: string;
  platform: string;
}

export interface ToastAction {
  label: string;
  onClick: () => void;
}

export interface ToastMessage {
  id: string;
  level: "info" | "success" | "warn" | "error";
  message: string;
  count: number;
  action?: ToastAction;
}

export type AppTab = "servers" | "routing" | "settings" | "statistics" | "logs" | "about";

export type StatisticsSection = "traffic" | "diagnostics";

export interface IpGeoInfo {
  ipv4: string | null;
  ipv6: string | null;
  country: string | null;
  country_code: string | null;
  city: string | null;
  isp: string | null;
  asn: string | null;
  error: string | null;
}

export interface DnsResolverEntry {
  ip: string;
  country: string | null;
  country_code: string | null;
  isp: string | null;
}

export interface DnsLeakReport {
  status: LooseString<"safe" | "warning" | "leak" | "direct" | "unavailable">;
  resolvers: DnsResolverEntry[];
  summary: string;
}

export interface ServiceCheckItem {
  id: string;
  name: string;
  url: string;
  status: LooseString<"available" | "restricted" | "blocked">;
  latency_ms: number | null;
  http_status: number | null;
  detail: string | null;
}

export interface NetworkDiagnosticsReport {
  checked_at: number;
  route_kind: LooseString<"http_proxy" | "socks5_proxy" | "tun" | "direct">;
  route_detail: string;
  vpn_connected: boolean;
  ip_geo: IpGeoInfo;
  dns_leak: DnsLeakReport;
  services: ServiceCheckItem[];
}

export type WebRtcDetailCode = "unsupported" | "vpn_disconnected" | "no_exit_ip";

export interface WebRtcLeakResult {
  status: "protected" | "local_only" | "leak" | "unavailable";
  publicIps: string[];
  localIps: string[];
  detail?: string;
  detailCode?: WebRtcDetailCode;
}

export type SettingsSection =
  | "interface"
  | "tunnel"
  | "advanced"
  | "subscriptions"
  | "ping"
  | "cores"
  | "reset";
