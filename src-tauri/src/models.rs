//! Serde data model shared by the Rust core, persistence and the UI.

use serde::{Deserialize, Deserializer, Serialize};
use std::collections::{BTreeMap, HashMap};

pub fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}
pub fn now_s() -> i64 {
    chrono::Utc::now().timestamp()
}

// ───────────────────────────── enums ─────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ProtocolKind {
    #[serde(rename = "vless")]
    Vless,
    #[serde(rename = "hysteria2")]
    Hysteria2,
    #[serde(rename = "trojan")]
    Trojan,
    #[serde(rename = "wireguard")]
    WireGuard,
    #[serde(rename = "amneziawg")]
    AmneziaWG,
}

impl ProtocolKind {
    pub fn label(&self) -> &'static str {
        match self {
            ProtocolKind::Vless => "VLESS",
            ProtocolKind::Hysteria2 => "Hysteria2",
            ProtocolKind::Trojan => "Trojan",
            ProtocolKind::WireGuard => "WireGuard",
            ProtocolKind::AmneziaWG => "AmneziaWG",
        }
    }
    /// Whether latency can be measured by a TCP connect (UDP protocols are probed best-effort).
    pub fn is_tcp(&self) -> bool {
        matches!(self, ProtocolKind::Vless | ProtocolKind::Trojan)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TransportMode {
    #[serde(rename = "tun_proxy")]
    TunProxy,
    #[serde(rename = "proxy_only")]
    ProxyOnly,
    #[serde(rename = "tun_only")]
    TunOnly,
}

impl TransportMode {
    pub fn has_tun(&self) -> bool {
        !matches!(self, TransportMode::ProxyOnly)
    }
    pub fn has_proxy(&self) -> bool {
        !matches!(self, TransportMode::TunOnly)
    }
    pub fn label(&self) -> &'static str {
        match self {
            TransportMode::TunProxy => "Mixed (TUN + Proxy)",
            TransportMode::ProxyOnly => "Proxy",
            TransportMode::TunOnly => "TUN",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CoreBackend {
    #[serde(rename = "sing-box")]
    SingBox,
    #[serde(rename = "xray")]
    Xray,
    #[serde(rename = "tun2proxy")]
    Tun2Proxy,
}

impl CoreBackend {
    pub const ALL: [CoreBackend; 3] = [CoreBackend::SingBox, CoreBackend::Xray, CoreBackend::Tun2Proxy];
    pub fn label(&self) -> &'static str {
        match self {
            CoreBackend::SingBox => "sing-box",
            CoreBackend::Xray => "xray",
            CoreBackend::Tun2Proxy => "tun2proxy",
        }
    }
    /// Executable base names tried in order.
    pub fn binary_names(&self) -> &'static [&'static str] {
        match self {
            CoreBackend::SingBox => &["sing-box"],
            CoreBackend::Xray => &["xray"],
            CoreBackend::Tun2Proxy => &["tun2proxy", "tun2proxy-bin"],
        }
    }
    pub fn github_repo(&self) -> &'static str {
        match self {
            CoreBackend::SingBox => "SagerNet/sing-box",
            CoreBackend::Xray => "XTLS/Xray-core",
            CoreBackend::Tun2Proxy => "tun2proxy/tun2proxy",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PerAppMode {
    #[serde(rename = "system_default")]
    SystemDefault,
    #[serde(rename = "only_selected")]
    OnlySelectedApps,
    #[serde(rename = "bypass_selected")]
    BypassSelectedApps,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConnectionStatus {
    Disconnected,
    Connecting,
    Connected,
    Error,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ServerSortField {
    Name,
    Ping,
    Protocol,
    Added,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SortDirection {
    Asc,
    Desc,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InboundAuthMode {
    Auto,
    None,
    Custom,
}

impl Default for InboundAuthMode {
    fn default() -> Self {
        InboundAuthMode::None
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PingType {
    ProxyGet,
    ProxyHead,
    Tcp,
    Icmp,
}

impl Default for PingType {
    fn default() -> Self {
        PingType::Tcp
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProxyPingMode {
    Default,
    Double,
    Keepalive,
}

impl Default for ProxyPingMode {
    fn default() -> Self {
        ProxyPingMode::Default
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PingDisplayMode {
    Time,
    Icon,
}

impl Default for PingDisplayMode {
    fn default() -> Self {
        PingDisplayMode::Time
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KillSwitchMode {
    Off,
    Session,
    AlwaysOn,
}

impl Default for KillSwitchMode {
    fn default() -> Self {
        KillSwitchMode::Off
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct KillSwitchSettings {
    pub mode: KillSwitchMode,
    #[serde(default = "default_true")]
    pub allow_lan: bool,
    #[serde(default = "default_true")]
    pub allow_ipv6_link_local: bool,
    #[serde(default = "default_true")]
    pub persist_on_reboot: bool,
}

impl Default for KillSwitchSettings {
    fn default() -> Self {
        KillSwitchSettings {
            mode: KillSwitchMode::Off,
            allow_lan: true,
            allow_ipv6_link_local: true,
            persist_on_reboot: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct KillSwitchStatus {
    pub mode: KillSwitchMode,
    pub armed: bool,
    pub armed_mode: Option<KillSwitchMode>,
    pub blocking_traffic: bool,
    pub recovered_from_crash: bool,
    pub has_privilege: bool,
    pub backend_name: String,
    pub error: Option<String>,
}

impl Default for KillSwitchStatus {
    fn default() -> Self {
        KillSwitchStatus {
            mode: KillSwitchMode::Off,
            armed: false,
            armed_mode: None,
            blocking_traffic: false,
            recovered_from_crash: false,
            has_privilege: false,
            backend_name: if cfg!(target_os = "linux") {
                "nftables".into()
            } else if cfg!(target_os = "windows") {
                "wfp".into()
            } else {
                "unsupported".into()
            },
            error: None,
        }
    }
}

// ───────────────────────────── protocol configs ─────────────────────────────

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct TlsConfig {
    pub security: String,
    pub sni: Option<String>,
    pub fingerprint: Option<String>,
    pub alpn: Vec<String>,
    pub insecure: bool,
    pub reality_public_key: Option<String>,
    pub reality_short_id: Option<String>,
    pub reality_spider_x: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct TransportConfig {
    pub network: String,
    pub path: Option<String>,
    pub host: Option<String>,
    pub service_name: Option<String>,
    pub authority: Option<String>,
    pub mode: Option<String>,
    pub extra: Option<String>,
    pub early_data: Option<u32>,
    pub header_type: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct VlessConfig {
    pub uuid: String,
    pub flow: Option<String>,
    pub encryption: String,
    pub tls: TlsConfig,
    pub transport: TransportConfig,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct TrojanConfig {
    pub password: String,
    pub tls: TlsConfig,
    pub transport: TransportConfig,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Hysteria2Config {
    pub auth: String,
    pub sni: Option<String>,
    pub insecure: bool,
    pub obfs: Option<String>,
    pub obfs_password: Option<String>,
    pub pin_sha256: Option<String>,
    pub ports: Option<String>,
    pub up_mbps: Option<u32>,
    pub down_mbps: Option<u32>,
    pub alpn: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct AmneziaWgParams {
    pub jc: Option<u32>,
    pub jmin: Option<u32>,
    pub jmax: Option<u32>,
    pub s1: Option<u32>,
    pub s2: Option<u32>,
    pub s3: Option<u32>,
    pub s4: Option<u32>,
    pub h1: Option<String>,
    pub h2: Option<String>,
    pub h3: Option<String>,
    pub h4: Option<String>,
    pub extra: BTreeMap<String, String>,
}

impl AmneziaWgParams {
    pub fn is_empty(&self) -> bool {
        self.jc.is_none()
            && self.jmin.is_none()
            && self.jmax.is_none()
            && self.s1.is_none()
            && self.s2.is_none()
            && self.s3.is_none()
            && self.s4.is_none()
            && self.h1.is_none()
            && self.h2.is_none()
            && self.h3.is_none()
            && self.h4.is_none()
            && self.extra.is_empty()
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct WireGuardConfig {
    pub private_key: String,
    pub public_key: String,
    pub preshared_key: Option<String>,
    pub addresses: Vec<String>,
    pub mtu: Option<u32>,
    pub reserved: Option<Vec<u8>>,
    pub dns: Vec<String>,
    pub allowed_ips: Vec<String>,
    pub keepalive: Option<u32>,
    pub awg: Option<AmneziaWgParams>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind")]
pub enum ProtocolConfig {
    #[serde(rename = "vless")]
    Vless(VlessConfig),
    #[serde(rename = "hysteria2")]
    Hysteria2(Hysteria2Config),
    #[serde(rename = "trojan")]
    Trojan(TrojanConfig),
    #[serde(rename = "wireguard")]
    WireGuard(WireGuardConfig),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServerNode {
    pub id: String,
    pub subscription_id: Option<String>,
    pub name: String,
    pub protocol: ProtocolKind,
    pub address: String,
    pub port: u16,
    pub raw_uri: String,
    #[serde(default)]
    pub raw_json: Option<String>,
    pub config: ProtocolConfig,
    #[serde(default)]
    pub ping_ms: Option<u32>,
    #[serde(default)]
    pub ping_error: Option<String>,
    #[serde(default)]
    pub ping_method: Option<String>,
    #[serde(default)]
    pub last_pinged_at: Option<i64>,
    pub added_at: i64,
}

impl ServerNode {
    pub fn protocol_tag(&self) -> String {
        let mut s = match &self.config {
            ProtocolConfig::Vless(v) => {
                let mut s = String::from("VLESS");
                if !v.transport.network.is_empty() && v.transport.network != "tcp" {
                    s.push_str(&format!(" / {}", v.transport.network.to_uppercase()));
                }
                if v.tls.security == "reality" {
                    s.push_str(" / REALITY");
                } else if v.tls.security == "tls" {
                    s.push_str(" / TLS");
                }
                s
            }
            ProtocolConfig::Trojan(t) => {
                let mut s = String::from("TROJAN");
                if !t.transport.network.is_empty() && t.transport.network != "tcp" {
                    s.push_str(&format!(" / {}", t.transport.network.to_uppercase()));
                }
                if t.tls.security == "reality" {
                    s.push_str(" / REALITY");
                } else if t.tls.security == "tls" {
                    s.push_str(" / TLS");
                }
                s
            }
            ProtocolConfig::Hysteria2(_) => "HYSTERIA2 / TLS".into(),
            ProtocolConfig::WireGuard(w) => {
                if w.awg.as_ref().map(|a| !a.is_empty()).unwrap_or(false) {
                    "AMNEZIAWG".into()
                } else {
                    "WIREGUARD".into()
                }
            }
        };
        if self.raw_json.is_some() {
            s.push_str(" / JSON");
        }
        s
    }

    /// Signature used when `disallow_duplicate_servers` is enabled.
    pub fn duplicate_key(&self) -> String {
        let cred = match &self.config {
            ProtocolConfig::Vless(v) => &v.uuid,
            ProtocolConfig::Trojan(t) => &t.password,
            ProtocolConfig::Hysteria2(h) => &h.auth,
            ProtocolConfig::WireGuard(w) => &w.public_key,
        };
        format!("{:?}|{}|{}|{}", self.protocol, self.address.to_lowercase(), self.port, cred)
    }
}

// ───────────────────────────── subscriptions ─────────────────────────────

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct SubscriptionUserInfo {
    pub upload: Option<u64>,
    pub download: Option<u64>,
    pub total: Option<u64>,
    pub expire: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Subscription {
    pub id: String,
    pub name: String,
    pub url: String,
    pub enabled: bool,
    #[serde(default)]
    pub hide_settings: bool,
    #[serde(default)]
    pub encrypted: bool,
    #[serde(default)]
    pub allow_insecure: bool,
    /// `None` = inherit global `settings.send_hwid`, `Some(true)` = force on, `Some(false)` = force off.
    #[serde(default)]
    pub send_hwid_override: Option<bool>,
    #[serde(default)]
    pub sort_field: Option<ServerSortField>,
    #[serde(default)]
    pub sort_direction: Option<SortDirection>,
    #[serde(default)]
    pub announce: Option<String>,
    #[serde(default)]
    pub announce_url: Option<String>,
    #[serde(default)]
    pub last_updated_at: Option<i64>,
    #[serde(default)]
    pub last_error: Option<String>,
    #[serde(default)]
    pub userinfo: Option<SubscriptionUserInfo>,
    #[serde(default)]
    pub update_interval_hours: Option<u32>,
    #[serde(default)]
    pub web_page_url: Option<String>,
    #[serde(default)]
    pub support_url: Option<String>,
    #[serde(default)]
    pub embedded_routing_id: Option<String>,
    #[serde(default)]
    pub created_at: i64,
}

// ───────────────────────────── routing ─────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum RoutingSource {
    Default,
    User,
    Subscription { subscription_id: String },
}

impl Default for RoutingSource {
    fn default() -> Self {
        RoutingSource::User
    }
}

fn de_bool_flexible<'de, D: Deserializer<'de>>(d: D) -> Result<bool, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum B {
        Bool(bool),
        Str(String),
        Num(i64),
        Null,
    }
    Ok(match B::deserialize(d)? {
        B::Bool(b) => b,
        B::Num(n) => n != 0,
        B::Str(s) => matches!(s.trim().to_lowercase().as_str(), "true" | "1" | "yes" | "on"),
        B::Null => true,
    })
}

fn de_string_or_null<'de, D: Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    let opt = Option::<String>::deserialize(d)?;
    Ok(opt.unwrap_or_default())
}

fn de_route_order<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<String>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Order {
        List(Vec<String>),
        Str(String),
        Null,
    }
    let raw = match Order::deserialize(d)? {
        Order::List(v) => v,
        Order::Str(s) => s
            .split(|c: char| matches!(c, '-' | ',' | ';' | '>' | '|') || c.is_whitespace())
            .map(|x| x.to_string())
            .collect(),
        Order::Null => Vec::new(),
    };
    let cleaned: Vec<String> = raw
        .into_iter()
        .map(|x| x.trim().to_lowercase())
        .filter(|x| !x.is_empty())
        .collect();
    if cleaned.is_empty() {
        Ok(default_route_order())
    } else {
        Ok(cleaned)
    }
}

fn de_string_list_flexible<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<String>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum L {
        List(Vec<Option<String>>),
        Str(String),
        Null,
    }
    Ok(match L::deserialize(d)? {
        L::List(v) => v
            .into_iter()
            .flatten()
            .map(|x| x.trim().to_string())
            .filter(|x| !x.is_empty())
            .collect(),
        L::Str(s) => s
            .split(|c: char| matches!(c, ',' | ';' | '\n' | '\r'))
            .map(|x| x.trim().to_string())
            .filter(|x| !x.is_empty())
            .collect(),
        L::Null => Vec::new(),
    })
}

fn de_dns_hosts_flexible<'de, D: Deserializer<'de>>(
    d: D,
) -> Result<BTreeMap<String, String>, D::Error> {
    let opt = Option::<BTreeMap<String, serde_json::Value>>::deserialize(d)?;
    let mut out = BTreeMap::new();
    if let Some(map) = opt {
        for (k, v) in map {
            match v {
                serde_json::Value::String(s) if !s.trim().is_empty() => {
                    out.insert(k, s.trim().to_string());
                }
                serde_json::Value::Array(arr) => {
                    if let Some(first) = arr.iter().find_map(|x| x.as_str()) {
                        out.insert(k, first.trim().to_string());
                    }
                }
                _ => {}
            }
        }
    }
    Ok(out)
}

fn ser_bool_string<S: serde::Serializer>(b: &bool, s: S) -> Result<S::Ok, S::Error> {
    s.serialize_str(if *b { "true" } else { "false" })
}

fn default_route_order() -> Vec<String> {
    vec!["block".into(), "proxy".into(), "direct".into()]
}
fn default_domain_strategy() -> String {
    "IPIfNonMatch".into()
}
fn default_true() -> bool {
    true
}

pub const DEFAULT_GEOIP_URL: &str =
    "https://github.com/Loyalsoldier/v2ray-rules-dat/releases/latest/download/geoip.dat";
pub const DEFAULT_GEOSITE_URL: &str =
    "https://github.com/Loyalsoldier/v2ray-rules-dat/releases/latest/download/geosite.dat";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RoutingProfile {
    #[serde(default, rename = "id", deserialize_with = "de_string_or_null")]
    pub id: String,
    #[serde(default, rename = "source")]
    pub source: RoutingSource,
    #[serde(default, rename = "Name", deserialize_with = "de_string_or_null")]
    pub name: String,
    #[serde(
        default = "default_true",
        rename = "GlobalProxy",
        deserialize_with = "de_bool_flexible",
        serialize_with = "ser_bool_string"
    )]
    pub global_proxy: bool,
    #[serde(default = "default_route_order", rename = "RouteOrder", deserialize_with = "de_route_order")]
    pub route_order: Vec<String>,
    #[serde(default = "default_domain_strategy", rename = "DomainStrategy", deserialize_with = "de_string_or_null")]
    pub domain_strategy: String,
    #[serde(default, rename = "RemoteDNSType", deserialize_with = "de_string_or_null")]
    pub remote_dns_type: String,
    #[serde(default, rename = "RemoteDNSDomain", deserialize_with = "de_string_or_null")]
    pub remote_dns_domain: String,
    #[serde(default, rename = "RemoteDNSIP", deserialize_with = "de_string_or_null")]
    pub remote_dns_ip: String,
    #[serde(default, rename = "DomesticDNSType", deserialize_with = "de_string_or_null")]
    pub domestic_dns_type: String,
    #[serde(default, rename = "DomesticDNSDomain", deserialize_with = "de_string_or_null")]
    pub domestic_dns_domain: String,
    #[serde(default, rename = "DomesticDNSIP", deserialize_with = "de_string_or_null")]
    pub domestic_dns_ip: String,
    #[serde(
        default,
        rename = "EnableFakeDNS",
        alias = "FakeDNS",
        deserialize_with = "de_bool_flexible",
        serialize_with = "ser_bool_string"
    )]
    pub enable_fake_dns: bool,
    #[serde(default)]
    pub geoip_updated_at: Option<i64>,
    #[serde(default)]
    pub geosite_updated_at: Option<i64>,
    #[serde(default, rename = "Geoipurl", deserialize_with = "de_string_or_null")]
    pub geoip_url: String,
    #[serde(default, rename = "Geositeurl", deserialize_with = "de_string_or_null")]
    pub geosite_url: String,
    #[serde(default, rename = "DnsHosts", deserialize_with = "de_dns_hosts_flexible")]
    pub dns_hosts: BTreeMap<String, String>,
    #[serde(default, rename = "DirectSites", deserialize_with = "de_string_list_flexible")]
    pub direct_sites: Vec<String>,
    #[serde(default, rename = "DirectIp", deserialize_with = "de_string_list_flexible")]
    pub direct_ip: Vec<String>,
    #[serde(default, rename = "ProxySites", deserialize_with = "de_string_list_flexible")]
    pub proxy_sites: Vec<String>,
    #[serde(default, rename = "ProxyIp", deserialize_with = "de_string_list_flexible")]
    pub proxy_ip: Vec<String>,
    #[serde(default, rename = "BlockSites", deserialize_with = "de_string_list_flexible")]
    pub block_sites: Vec<String>,
    #[serde(default, rename = "BlockIp", deserialize_with = "de_string_list_flexible")]
    pub block_ip: Vec<String>,
}

impl RoutingProfile {
    pub fn default_profile() -> Self {
        RoutingProfile {
            id: "default".into(),
            source: RoutingSource::Default,
            name: "Default".into(),
            global_proxy: true,
            route_order: default_route_order(),
            domain_strategy: default_domain_strategy(),
            remote_dns_type: "DoH".into(),
            remote_dns_domain: String::new(),
            remote_dns_ip: "1.1.1.1".into(),
            domestic_dns_type: "Local".into(),
            domestic_dns_domain: String::new(),
            domestic_dns_ip: String::new(),
            enable_fake_dns: false,
            geoip_updated_at: None,
            geosite_updated_at: None,
            geoip_url: String::new(),
            geosite_url: String::new(),
            dns_hosts: BTreeMap::new(),
            direct_sites: vec![],
            direct_ip: vec!["geoip:private".into()],
            proxy_sites: vec![],
            proxy_ip: vec![],
            block_sites: vec![],
            block_ip: vec![],
        }
    }
}

// ───────────────────────────── settings hierarchy ─────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct PerAppConfig {
    pub mode: PerAppMode,
    pub selected_apps: Vec<String>,
    pub blocked_apps: Vec<String>,
}

impl Default for PerAppConfig {
    fn default() -> Self {
        PerAppConfig {
            mode: PerAppMode::SystemDefault,
            selected_apps: vec![],
            blocked_apps: vec![],
        }
    }
}

fn default_fluid_accent() -> String {
    "#0ea5e9".into()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct InterfaceSettings {
    /// `en` | `ru`
    pub language: String,
    /// `material3` | `liquid-fluid`
    pub theme: String,
    /// `dark` | `light`
    pub theme_mode: String,
    /// Hex seed color for Material 3 dynamic tonal palette (e.g. `#7c6cf7`)
    pub accent_color: String,
    /// Hex seed color for Liquid Fluid accent & aurora tint (e.g. `#0ea5e9`)
    #[serde(default = "default_fluid_accent")]
    pub fluid_accent_color: String,
    /// 85..=150
    pub ui_scale: u16,
    pub graphics_backend: String,
}

impl Default for InterfaceSettings {
    fn default() -> Self {
        InterfaceSettings {
            language: "en".into(),
            theme: "material3".into(),
            theme_mode: "dark".into(),
            accent_color: "#7c6cf7".into(),
            fluid_accent_color: default_fluid_accent(),
            ui_scale: 100,
            graphics_backend: "auto".into(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct SocksInboundSettings {
    pub port: u16,
    pub auth_mode: InboundAuthMode,
    pub username: String,
    pub password: String,
}

impl Default for SocksInboundSettings {
    fn default() -> Self {
        SocksInboundSettings {
            port: 10808,
            auth_mode: InboundAuthMode::None,
            username: "prism".into(),
            password: String::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct HttpInboundSettings {
    pub enabled: bool,
    pub port: u16,
    pub auth_mode: InboundAuthMode,
    pub username: String,
    pub password: String,
}

impl Default for HttpInboundSettings {
    fn default() -> Self {
        HttpInboundSettings {
            enabled: true,
            port: 10809,
            auth_mode: InboundAuthMode::None,
            username: "prism".into(),
            password: String::new(),
        }
    }
}

fn default_frag_packets() -> String {
    "tlshello".into()
}
fn default_frag_length() -> String {
    "50-100".into()
}
fn default_frag_delay() -> String {
    "10-20".into()
}
fn default_frag_max_split() -> String {
    "100-200".into()
}
fn default_noise_type() -> String {
    "rand".into()
}
fn default_noise_packet() -> String {
    "10-20".into()
}
fn default_noise_delay() -> String {
    "10-16".into()
}
fn default_noise_reset() -> String {
    "30-60".into()
}
fn default_mux_concurrency() -> i32 {
    8
}
fn default_quic_handling() -> String {
    "reject".into()
}

pub fn is_valid_xray_range(raw: &str, allow_zero: bool) -> bool {
    let s = raw.trim();
    if s.is_empty() {
        return false;
    }
    let min_allowed: u32 = if allow_zero { 0 } else { 1 };
    if let Some((a, b)) = s.split_once('-') {
        if b.contains('-') {
            return false;
        }
        let Ok(lo) = a.trim().parse::<u32>() else {
            return false;
        };
        let Ok(hi) = b.trim().parse::<u32>() else {
            return false;
        };
        lo >= min_allowed && lo <= hi
    } else if let Ok(v) = s.parse::<u32>() {
        v >= min_allowed
    } else {
        false
    }
}

pub fn is_valid_fragment_packets(raw: &str) -> bool {
    raw.trim().eq_ignore_ascii_case("tlshello") || is_valid_xray_range(raw, false)
}

pub fn is_valid_hex(raw: &str) -> bool {
    let s = raw.trim();
    !s.is_empty() && s.len() % 2 == 0 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

pub fn is_valid_base64(raw: &str) -> bool {
    use base64::Engine;
    let s = raw.trim();
    !s.is_empty() && base64::engine::general_purpose::STANDARD.decode(s).is_ok()
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct FragmentationSettings {
    #[serde(default = "default_frag_packets")]
    pub packets: String,
    #[serde(default = "default_frag_length")]
    pub length: String,
    #[serde(default = "default_frag_delay")]
    pub delay: String,
    #[serde(default = "default_frag_max_split")]
    pub max_split: String,
}

impl Default for FragmentationSettings {
    fn default() -> Self {
        FragmentationSettings {
            packets: default_frag_packets(),
            length: default_frag_length(),
            delay: default_frag_delay(),
            max_split: default_frag_max_split(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct NoiseSettings {
    /// `rand` | `str` | `base64` | `hex`
    #[serde(default = "default_noise_type")]
    pub noise_type: String,
    #[serde(default = "default_noise_packet")]
    pub packet: String,
    #[serde(default = "default_noise_delay")]
    pub delay: String,
    #[serde(default = "default_noise_reset")]
    pub reset: String,
}

impl Default for NoiseSettings {
    fn default() -> Self {
        NoiseSettings {
            noise_type: default_noise_type(),
            packet: default_noise_packet(),
            delay: default_noise_delay(),
            reset: default_noise_reset(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct MultiplexerSettings {
    #[serde(default = "default_mux_concurrency")]
    pub concurrency: i32,
    #[serde(default = "default_mux_concurrency")]
    pub xudp_concurrency: i32,
    /// `reject` | `allow` | `skip`
    #[serde(default = "default_quic_handling")]
    pub xudp_proxy_udp443: String,
}

impl Default for MultiplexerSettings {
    fn default() -> Self {
        MultiplexerSettings {
            concurrency: default_mux_concurrency(),
            xudp_concurrency: default_mux_concurrency(),
            xudp_proxy_udp443: default_quic_handling(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct TunnelSettings {
    /// `default` | `happ` | `incy` | `custom`
    pub user_agent_preset: String,
    pub custom_user_agent: String,
    pub enable_fragmentation: bool,
    pub fragmentation: FragmentationSettings,
    pub enable_noises: bool,
    pub noises: NoiseSettings,
    pub enable_multiplexer: bool,
    pub mux: MultiplexerSettings,
    /// `auto` | `ipv4` | `ipv6`
    pub preferred_ip_type: String,
    pub allow_lan: bool,
    pub socks: SocksInboundSettings,
    pub http: HttpInboundSettings,
    #[serde(default)]
    pub kill_switch: KillSwitchSettings,
}

pub fn generate_inbound_password() -> String {
    uuid::Uuid::new_v4().simple().to_string()
}

impl TunnelSettings {
    /// Ensures LAN-exposed SOCKS/HTTP inbounds always require non-empty credentials.
    /// Returns `true` if any field was updated.
    pub fn enforce_lan_auth(&mut self) -> bool {
        if !self.allow_lan {
            return false;
        }
        let mut changed = false;
        for (mode, user, pass) in [
            (
                &mut self.socks.auth_mode,
                &mut self.socks.username,
                &mut self.socks.password,
            ),
            (
                &mut self.http.auth_mode,
                &mut self.http.username,
                &mut self.http.password,
            ),
        ] {
            if *mode == InboundAuthMode::None
                || (*mode == InboundAuthMode::Custom
                    && (user.trim().is_empty() || pass.trim().is_empty()))
            {
                *mode = InboundAuthMode::Auto;
                changed = true;
            }
            if *mode == InboundAuthMode::Auto {
                if user.trim().is_empty() {
                    *user = "prism".into();
                    changed = true;
                }
                if pass.trim().is_empty() {
                    *pass = generate_inbound_password();
                    changed = true;
                }
            }
        }
        changed
    }

    pub fn sanitize(&mut self) {
        let ua_preset = self.user_agent_preset.trim().to_ascii_lowercase();
        self.user_agent_preset = match ua_preset.as_str() {
            "default" | "happ" | "incy" | "custom" => ua_preset,
            _ => "default".into(),
        };

        let pkts = self.fragmentation.packets.trim().to_string();
        if !is_valid_fragment_packets(&pkts) {
            self.fragmentation.packets = default_frag_packets();
        } else if pkts.eq_ignore_ascii_case("tlshello") {
            self.fragmentation.packets = "tlshello".into();
        } else {
            self.fragmentation.packets = pkts;
        }

        let len = self.fragmentation.length.trim().to_string();
        self.fragmentation.length = if is_valid_xray_range(&len, false) {
            len
        } else {
            default_frag_length()
        };

        let delay = self.fragmentation.delay.trim().to_string();
        self.fragmentation.delay = if is_valid_xray_range(&delay, true) {
            delay
        } else {
            default_frag_delay()
        };

        let max_split = self.fragmentation.max_split.trim().to_string();
        self.fragmentation.max_split = if max_split.is_empty() || is_valid_xray_range(&max_split, true) {
            max_split
        } else {
            default_frag_max_split()
        };

        let ntype = self.noises.noise_type.trim().to_lowercase();
        self.noises.noise_type = match ntype.as_str() {
            "rand" | "str" | "base64" | "hex" => ntype,
            _ => default_noise_type(),
        };

        let npacket = self.noises.packet.trim().to_string();
        if self.noises.noise_type == "rand" && !is_valid_xray_range(&npacket, false) {
            self.noises.packet = default_noise_packet();
        } else {
            self.noises.packet = npacket;
        }

        let ndelay = self.noises.delay.trim().to_string();
        self.noises.delay = if is_valid_xray_range(&ndelay, true) {
            ndelay
        } else {
            default_noise_delay()
        };

        let nreset = self.noises.reset.trim().to_string();
        self.noises.reset = if is_valid_xray_range(&nreset, true) {
            nreset
        } else {
            default_noise_reset()
        };

        self.mux.concurrency = self.mux.concurrency.clamp(-1, 1024);
        self.mux.xudp_concurrency = self.mux.xudp_concurrency.clamp(-1, 1024);

        let quic = self.mux.xudp_proxy_udp443.trim().to_lowercase();
        self.mux.xudp_proxy_udp443 = match quic.as_str() {
            "reject" | "allow" | "skip" => quic,
            _ => default_quic_handling(),
        };
    }
}

impl Default for TunnelSettings {
    fn default() -> Self {
        TunnelSettings {
            user_agent_preset: "default".into(),
            custom_user_agent: String::new(),
            enable_fragmentation: false,
            fragmentation: FragmentationSettings::default(),
            enable_noises: false,
            noises: NoiseSettings::default(),
            enable_multiplexer: false,
            mux: MultiplexerSettings::default(),
            preferred_ip_type: "auto".into(),
            allow_lan: false,
            socks: SocksInboundSettings::default(),
            http: HttpInboundSettings::default(),
            kill_switch: KillSwitchSettings::default(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AdvancedSettings {
    pub use_local_dns: bool,
    pub use_dns_from_json: bool,
    pub enable_server_resolving: bool,
    pub server_resolving_dns_ip: String,
    pub server_resolving_dns_domain: String,
    pub packet_sniffing: bool,
    pub launch_at_startup: bool,
    pub system_proxy: bool,
    pub bypass_local_addresses: bool,
    pub system_proxy_exclusions: Vec<String>,
    pub excluded_routes: Vec<String>,
    pub tun_enabled: bool,
    /// `mixed` | `system` | `gvisor`
    pub tun_stack: String,
    /// `default` | `strict` | `minimal`
    pub tun_config_preset: String,
    pub enable_dns_for_tun: bool,
}

impl Default for AdvancedSettings {
    fn default() -> Self {
        AdvancedSettings {
            use_local_dns: false,
            use_dns_from_json: false,
            enable_server_resolving: true,
            server_resolving_dns_ip: String::new(),
            server_resolving_dns_domain: String::new(),
            packet_sniffing: true,
            launch_at_startup: false,
            system_proxy: false,
            bypass_local_addresses: true,
            system_proxy_exclusions: vec!["localhost".into(), "127.*".into(), "10.*".into(), "192.168.*".into()],
            excluded_routes: vec![],
            tun_enabled: true,
            tun_stack: "mixed".into(),
            tun_config_preset: "default".into(),
            enable_dns_for_tun: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct PingSettings {
    pub ping_type: PingType,
    pub proxy_mode: ProxyPingMode,
    pub test_url: String,
    pub max_concurrent: usize,
    pub display_mode: PingDisplayMode,
}

impl Default for PingSettings {
    fn default() -> Self {
        PingSettings {
            ping_type: PingType::Tcp,
            proxy_mode: ProxyPingMode::Default,
            test_url: "https://www.gstatic.com/generate_204".into(),
            max_concurrent: 10,
            display_mode: PingDisplayMode::Time,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    pub transport_mode: TransportMode,
    pub core_backend: CoreBackend,
    pub routing_enabled: bool,
    pub active_routing_id: Option<String>,
    /// 0 = Off, otherwise 15..=1440.
    pub auto_update_interval_minutes: u32,
    pub disallow_duplicate_servers: bool,
    /// Send `x-hwid`, `x-device-os`, `x-ver-os`, `x-device-model` headers on subscription requests.
    #[serde(default = "default_true")]
    pub send_hwid: bool,
    /// Optional custom device name sent as `x-device-model` (empty = sanitized hostname / fallback).
    #[serde(default)]
    pub device_name: String,
    /// Optional regenerated seed overriding the OS machine ID when computing `x-hwid`.
    #[serde(default)]
    pub hwid_override: Option<String>,
    pub smart_select: bool,
    pub active_server_id: Option<String>,
    pub privacy_mode: bool,
    pub solid_glass_fallback: bool,
    pub sort_field: ServerSortField,
    pub sort_direction: SortDirection,
    /// `none` | `error` | `warn` | `info` | `debug`
    pub log_level: String,
    pub mixed_port: u16,
    pub http_port: u16,
    pub clash_api_port: u16,
    pub custom_core_paths: HashMap<CoreBackend, String>,
    pub per_app: PerAppConfig,
    pub interface: InterfaceSettings,
    pub tunnel: TunnelSettings,
    pub advanced: AdvancedSettings,
    pub ping: PingSettings,
}

impl AppSettings {
    pub fn effective_socks_port(&self) -> u16 {
        if self.tunnel.socks.port >= 1024 {
            self.tunnel.socks.port
        } else {
            self.mixed_port
        }
    }

    pub fn effective_http_port(&self) -> u16 {
        if self.tunnel.http.port >= 1024 {
            self.tunnel.http.port
        } else {
            self.http_port
        }
    }

    pub fn effective_listen_addr(&self) -> &'static str {
        if self.tunnel.allow_lan {
            "0.0.0.0"
        } else {
            "127.0.0.1"
        }
    }
}

impl Default for AppSettings {
    fn default() -> Self {
        AppSettings {
            transport_mode: TransportMode::TunProxy,
            core_backend: CoreBackend::SingBox,
            routing_enabled: true,
            active_routing_id: Some("default".into()),
            auto_update_interval_minutes: 360,
            disallow_duplicate_servers: false,
            send_hwid: true,
            device_name: String::new(),
            hwid_override: None,
            smart_select: false,
            active_server_id: None,
            privacy_mode: false,
            solid_glass_fallback: false,
            sort_field: ServerSortField::Added,
            sort_direction: SortDirection::Asc,
            log_level: "info".into(),
            mixed_port: 10808,
            http_port: 10809,
            clash_api_port: 19090,
            custom_core_paths: HashMap::new(),
            per_app: PerAppConfig::default(),
            interface: InterfaceSettings::default(),
            tunnel: TunnelSettings::default(),
            advanced: AdvancedSettings::default(),
            ping: PingSettings::default(),
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct SettingsPatch {
    pub transport_mode: Option<TransportMode>,
    pub core_backend: Option<CoreBackend>,
    pub routing_enabled: Option<bool>,
    pub auto_update_interval_minutes: Option<u32>,
    pub disallow_duplicate_servers: Option<bool>,
    pub send_hwid: Option<bool>,
    pub device_name: Option<String>,
    pub smart_select: Option<bool>,
    pub privacy_mode: Option<bool>,
    pub solid_glass_fallback: Option<bool>,
    pub sort_field: Option<ServerSortField>,
    pub sort_direction: Option<SortDirection>,
    pub log_level: Option<String>,
    pub mixed_port: Option<u16>,
    pub http_port: Option<u16>,
    pub clash_api_port: Option<u16>,
    pub custom_core_paths: Option<HashMap<CoreBackend, String>>,
    pub per_app: Option<PerAppConfig>,
    pub interface: Option<InterfaceSettings>,
    pub tunnel: Option<TunnelSettings>,
    pub advanced: Option<AdvancedSettings>,
    pub ping: Option<PingSettings>,
}

// ───────────────────────────── persistence ─────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct PersistedState {
    pub servers: Vec<ServerNode>,
    pub subscriptions: Vec<Subscription>,
    pub routing_profiles: Vec<RoutingProfile>,
    pub settings: AppSettings,
}

impl Default for PersistedState {
    fn default() -> Self {
        PersistedState {
            servers: vec![],
            subscriptions: vec![],
            routing_profiles: vec![RoutingProfile::default_profile()],
            settings: AppSettings::default(),
        }
    }
}

// ───────────────────────────── runtime telemetry ─────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConnectionInfo {
    pub status: ConnectionStatus,
    pub server_id: Option<String>,
    pub server_name: Option<String>,
    pub server_tag: Option<String>,
    pub smart_select: bool,
    pub mode: TransportMode,
    pub backend: CoreBackend,
    pub effective_backend: CoreBackend,
    pub auto_fallback_reason: Option<String>,
    pub needs_tun_privilege: bool,
    pub error: Option<String>,
    pub connected_at: Option<i64>,
}

impl Default for ConnectionInfo {
    fn default() -> Self {
        ConnectionInfo {
            status: ConnectionStatus::Disconnected,
            server_id: None,
            server_name: None,
            server_tag: None,
            smart_select: false,
            mode: TransportMode::TunProxy,
            backend: CoreBackend::SingBox,
            effective_backend: CoreBackend::SingBox,
            auto_fallback_reason: None,
            needs_tun_privilege: false,
            error: None,
            connected_at: None,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TrafficTick {
    pub up_bps: u64,
    pub down_bps: u64,
    pub total_up: u64,
    pub total_down: u64,
    pub timestamp_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LogEntry {
    pub timestamp_ms: i64,
    pub level: String,
    pub source: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CoreBinaryInfo {
    pub backend: CoreBackend,
    pub available: bool,
    pub path: Option<String>,
    pub version: Option<String>,
    /// `custom` | `downloaded` | `bundled` | `system` | `missing`
    pub source: String,
    pub has_tun_privilege: bool,
    pub privilege_hint: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CoreDownloadProgress {
    pub backend: CoreBackend,
    /// `fetching_release` | `downloading` | `extracting` | `done` | `error`
    pub stage: String,
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
    pub percent: Option<u8>,
    pub version: Option<String>,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeviceIdentityInfo {
    pub hwid: String,
    pub device_os: String,
    pub ver_os: String,
    pub device_model: String,
    pub default_device_model: String,
    pub is_overridden: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SystemAboutInfo {
    pub app_version: String,
    pub hwid: String,
    pub os: String,
    pub arch: String,
    pub os_pretty: String,
    pub cores: Vec<CoreBinaryInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GeneratedConfigPreview {
    pub backend: CoreBackend,
    pub effective_backend: CoreBackend,
    pub auto_fallback_reason: Option<String>,
    pub mode: TransportMode,
    pub primary_name: String,
    pub primary_config: String,
    pub secondary_name: Option<String>,
    pub secondary_config: Option<String>,
    pub cli_args: Vec<String>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstalledApp {
    pub name: String,
    pub process: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct LinuxPrivilegeStatus {
    pub is_linux: bool,
    pub is_root: bool,
    pub polkit_rule_installed: bool,
    pub polkit_rule_path: String,
    pub killswitch_helper_installed: bool,
    pub nft_available: bool,
    pub all_cores_have_caps: bool,
    pub cores_missing_caps: Vec<CoreBackend>,
    pub summary: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct AppStateSnapshot {
    pub servers: Vec<ServerNode>,
    pub subscriptions: Vec<Subscription>,
    pub routing_profiles: Vec<RoutingProfile>,
    pub settings: AppSettings,
    pub connection: ConnectionInfo,
    pub kill_switch: KillSwitchStatus,
    pub cores: Vec<CoreBinaryInfo>,
    pub linux_privileges: LinuxPrivilegeStatus,
    pub device_identity: DeviceIdentityInfo,
    pub app_version: String,
    pub platform: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct PingResult {
    pub id: String,
    pub ping_ms: Option<u32>,
    pub ping_error: Option<String>,
    pub ping_method: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ImportReport {
    pub servers_added: usize,
    pub servers_total_parsed: usize,
    pub subscription_id: Option<String>,
    pub routing_imported: bool,
    pub errors: Vec<String>,
    pub summary: String,
}
