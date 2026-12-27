//! Windows Kill Switch backend built on Windows Filtering Platform (WFP).
//!
//! - `Session` mode uses `FWPM_SESSION_FLAG_DYNAMIC` (auto-cleared by BFE on crash/reboot).
//! - `AlwaysOn` mode uses `FWPM_PROVIDER_FLAG_PERSISTENT` / `FWPM_SUBLAYER_FLAG_PERSISTENT` /
//!   `FWPM_FILTER_FLAG_PERSISTENT` (survives client exit and Windows reboot).
//! - Never whitelists `prism.exe` itself (only the 3 core sidecars: `sing-box.exe`, `xray.exe`,
//!   `tun2proxy.exe`), so diagnostics/subscriptions cannot bypass the tunnel.
//! - DNS leak shield (TCP/UDP ports 53 & 853, weight 10) sits strictly above LAN/link-local
//!   permit rules (weight 8) and strictly below core AppId (13), TUN interface LUID (14),
//!   and loopback (15).

#![cfg(target_os = "windows")]

use super::policy::KillSwitchPolicy;
use super::KillSwitchBackend;
use crate::models::KillSwitchMode;
use std::ffi::OsStr;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use windows_sys::core::GUID;
use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_SUCCESS, FWP_E_ALREADY_EXISTS, FWP_E_FILTER_NOT_FOUND,
    FWP_E_PROVIDER_NOT_FOUND, FWP_E_SUBLAYER_NOT_FOUND, HANDLE,
};
use windows_sys::Win32::NetworkManagement::IpHelper::{
    ConvertInterfaceAliasToLuid, GetAdaptersAddresses, GAA_FLAG_SKIP_ANYCAST,
    GAA_FLAG_SKIP_MULTICAST, GAA_FLAG_SKIP_UNICAST, IP_ADAPTER_ADDRESSES_LH,
};
use windows_sys::Win32::NetworkManagement::Ndis::{IfOperStatusUp, NET_LUID_LH};
use windows_sys::Win32::NetworkManagement::WindowsFilteringPlatform::{
    FwpmEngineClose0, FwpmEngineOpen0, FwpmFilterAdd0, FwpmFilterCreateEnumHandle0,
    FwpmFilterDeleteById0, FwpmFilterDestroyEnumHandle0, FwpmFilterEnum0, FwpmFreeMemory0,
    FwpmGetAppIdFromFileName0, FwpmProviderAdd0, FwpmProviderDeleteByKey0, FwpmProviderGetByKey0,
    FwpmSubLayerAdd0, FwpmSubLayerDeleteByKey0, FwpmTransactionAbort0, FwpmTransactionBegin0,
    FwpmTransactionCommit0, FWPM_ACTION0, FWPM_CONDITION_ALE_APP_ID, FWPM_CONDITION_FLAGS,
    FWPM_CONDITION_IP_LOCAL_INTERFACE, FWPM_CONDITION_IP_LOCAL_PORT, FWPM_CONDITION_IP_PROTOCOL,
    FWPM_CONDITION_IP_REMOTE_ADDRESS, FWPM_CONDITION_IP_REMOTE_PORT, FWPM_DISPLAY_DATA0,
    FWPM_FILTER0, FWPM_FILTER_CONDITION0, FWPM_FILTER_ENUM_TEMPLATE0, FWPM_FILTER_FLAG_PERSISTENT,
    FWPM_LAYER_ALE_AUTH_CONNECT_V4, FWPM_LAYER_ALE_AUTH_CONNECT_V6,
    FWPM_LAYER_ALE_AUTH_RECV_ACCEPT_V4, FWPM_LAYER_ALE_AUTH_RECV_ACCEPT_V6, FWPM_PROVIDER0,
    FWPM_PROVIDER_FLAG_PERSISTENT, FWPM_SESSION0, FWPM_SESSION_FLAG_DYNAMIC, FWPM_SUBLAYER0,
    FWPM_SUBLAYER_FLAG_PERSISTENT, FWP_ACTION_BLOCK, FWP_ACTION_PERMIT, FWP_BYTE_BLOB,
    FWP_BYTE_BLOB_TYPE, FWP_CONDITION_FLAG_IS_LOOPBACK, FWP_CONDITION_VALUE0,
    FWP_FILTER_ENUM_OVERLAPPING, FWP_MATCH_EQUAL, FWP_MATCH_FLAGS_ALL_SET, FWP_UINT16, FWP_UINT32,
    FWP_UINT64, FWP_UINT8, FWP_V4_ADDR_AND_MASK, FWP_V4_ADDR_MASK, FWP_V6_ADDR_AND_MASK,
    FWP_V6_ADDR_MASK, FWP_VALUE0,
};
use windows_sys::Win32::Networking::WinSock::{AF_INET, AF_INET6, AF_UNSPEC, SOCKADDR_IN, SOCKADDR_IN6};
use windows_sys::Win32::Security::{GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY};
use windows_sys::Win32::System::Rpc::RPC_C_AUTHN_WINNT;
use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

/// Deterministic, isolated GUID pairs for Prism's WFP providers & sublayers.
/// Separating Persistent (`AlwaysOn`) and Dynamic (`Session`) objects guarantees
/// that deleting persistent objects can never wipe active dynamic session filters.
const PRISM_WFP_PERSISTENT_PROVIDER_GUID: GUID =
    GUID::from_u128(0x7c8f4a21_3b6e_4d90_a512_9e1c4b7f8001);
const PRISM_WFP_PERSISTENT_SUBLAYER_GUID: GUID =
    GUID::from_u128(0x7c8f4a21_3b6e_4d90_a512_9e1c4b7f8002);
const PRISM_WFP_SESSION_PROVIDER_GUID: GUID =
    GUID::from_u128(0x7c8f4a21_3b6e_4d90_a512_9e1c4b7f8003);
const PRISM_WFP_SESSION_SUBLAYER_GUID: GUID =
    GUID::from_u128(0x7c8f4a21_3b6e_4d90_a512_9e1c4b7f8004);

fn wfp_guids(persistent: bool) -> (GUID, GUID) {
    if persistent {
        (
            PRISM_WFP_PERSISTENT_PROVIDER_GUID,
            PRISM_WFP_PERSISTENT_SUBLAYER_GUID,
        )
    } else {
        (
            PRISM_WFP_SESSION_PROVIDER_GUID,
            PRISM_WFP_SESSION_SUBLAYER_GUID,
        )
    }
}

fn guid_eq(a: &GUID, b: &GUID) -> bool {
    a.data1 == b.data1 && a.data2 == b.data2 && a.data3 == b.data3 && a.data4 == b.data4
}

const TUN_FILTER_NAME: &str = "Prism Kill Switch - TUN Interface";

const W_LOOPBACK: u8 = 15;
const W_TUN_IFACE: u8 = 14;
const W_CORE_APP: u8 = 13;
const W_DHCP_NDP: u8 = 12;
const W_DNS_BLOCK: u8 = 10;
const W_LAN: u8 = 8;
const W_BLOCK_ALL: u8 = 1;

const PROTO_TCP: u8 = 6;
const PROTO_UDP: u8 = 17;
const PROTO_ICMPV6: u8 = 58;

struct SendHandle(HANDLE);
unsafe impl Send for SendHandle {}

impl Drop for SendHandle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                let _ = FwpmEngineClose0(self.0);
            }
            self.0 = null_mut();
        }
    }
}

struct AppIdGuard(*mut FWP_BYTE_BLOB);
impl Drop for AppIdGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                FwpmFreeMemory0(&mut (self.0 as *mut core::ffi::c_void));
            }
            self.0 = null_mut();
        }
    }
}

fn to_wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
}

fn strip_verbatim_prefix(path: &Path) -> String {
    let raw = path.to_string_lossy();
    if let Some(stripped) = raw.strip_prefix(r"\\?\") {
        stripped.to_string()
    } else {
        raw.to_string()
    }
}

pub fn is_process_elevated() -> bool {
    unsafe {
        let mut token: HANDLE = null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return false;
        }
        let mut elevation = TOKEN_ELEVATION { TokenIsElevated: 0 };
        let mut ret_len = 0u32;
        let ok = GetTokenInformation(
            token,
            TokenElevation,
            &mut elevation as *mut _ as *mut core::ffi::c_void,
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut ret_len,
        );
        let _ = CloseHandle(token);
        ok != 0 && elevation.TokenIsElevated != 0
    }
}

pub fn relaunch_elevated(args: &str) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| format!("current_exe: {}", e))?;
    let verb_w = to_wide("runas");
    let exe_w = to_wide(&strip_verbatim_prefix(&exe));
    let args_w = to_wide(args);
    let rc = unsafe {
        ShellExecuteW(
            null_mut(),
            verb_w.as_ptr(),
            exe_w.as_ptr(),
            if args.is_empty() { null() } else { args_w.as_ptr() },
            null(),
            SW_SHOWNORMAL,
        )
    };
    if (rc as isize) <= 32 {
        Err(format!(
            "UAC elevation failed or was canceled (ShellExecuteW code {}).",
            rc as isize
        ))
    } else {
        Ok(())
    }
}

fn resolve_interface_luid(alias: &str) -> Option<u64> {
    let alias_w = to_wide(alias);
    let mut luid: NET_LUID_LH = unsafe { std::mem::zeroed() };
    let err = unsafe { ConvertInterfaceAliasToLuid(alias_w.as_ptr(), &mut luid) };
    if err == ERROR_SUCCESS {
        Some(unsafe { luid.Value })
    } else {
        None
    }
}

pub fn is_tun_interface_present(iface: &str) -> bool {
    resolve_interface_luid(iface).is_some()
}

fn get_app_id_blob(path: &Path) -> Result<AppIdGuard, String> {
    let clean = strip_verbatim_prefix(path);
    let wide = to_wide(&clean);
    let mut blob: *mut FWP_BYTE_BLOB = null_mut();
    let err = unsafe { FwpmGetAppIdFromFileName0(wide.as_ptr(), &mut blob) };
    if err != ERROR_SUCCESS || blob.is_null() {
        return Err(format!(
            "FwpmGetAppIdFromFileName0({}) failed: 0x{:08x}",
            clean, err
        ));
    }
    Ok(AppIdGuard(blob))
}

fn open_engine(dynamic: bool) -> Result<SendHandle, String> {
    let name_w = to_wide("Prism VPN Kill Switch");
    let mut session: FWPM_SESSION0 = unsafe { std::mem::zeroed() };
    session.displayData.name = name_w.as_ptr() as *mut u16;
    if dynamic {
        session.flags = FWPM_SESSION_FLAG_DYNAMIC;
    }
    let mut handle: HANDLE = null_mut();
    let err = unsafe {
        FwpmEngineOpen0(null(), RPC_C_AUTHN_WINNT, null(), &session, &mut handle)
    };
    if err != ERROR_SUCCESS || handle.is_null() {
        return Err(format!("FwpmEngineOpen0 failed: 0x{:08x}", err));
    }
    Ok(SendHandle(handle))
}

fn begin_txn(engine: HANDLE) -> Result<(), String> {
    let err = unsafe { FwpmTransactionBegin0(engine, 0) };
    if err != ERROR_SUCCESS {
        return Err(format!("FwpmTransactionBegin0 failed: 0x{:08x}", err));
    }
    Ok(())
}

fn commit_txn(engine: HANDLE) -> Result<(), String> {
    let err = unsafe { FwpmTransactionCommit0(engine) };
    if err != ERROR_SUCCESS {
        unsafe {
            let _ = FwpmTransactionAbort0(engine);
        }
        return Err(format!("FwpmTransactionCommit0 failed: 0x{:08x}", err));
    }
    Ok(())
}

fn abort_txn(engine: HANDLE) {
    unsafe {
        let _ = FwpmTransactionAbort0(engine);
    }
}

fn ensure_provider_and_sublayer(engine: HANDLE, persistent: bool) -> Result<(), String> {
    let (provider_guid, sublayer_guid) = wfp_guids(persistent);
    let name_w = to_wide(if persistent {
        "Prism VPN Kill Switch (Persistent)"
    } else {
        "Prism VPN Kill Switch (Session)"
    });
    let desc_w = to_wide("Isolated WFP filters managed by Prism VPN");
    let mut provider: FWPM_PROVIDER0 = unsafe { std::mem::zeroed() };
    provider.providerKey = provider_guid;
    provider.displayData = FWPM_DISPLAY_DATA0 {
        name: name_w.as_ptr() as *mut u16,
        description: desc_w.as_ptr() as *mut u16,
    };
    provider.flags = if persistent { FWPM_PROVIDER_FLAG_PERSISTENT } else { 0 };
    let err = unsafe { FwpmProviderAdd0(engine, &provider, null_mut()) };
    if err != ERROR_SUCCESS && err != (FWP_E_ALREADY_EXISTS as u32) {
        return Err(format!("FwpmProviderAdd0 failed: 0x{:08x}", err));
    }

    let sub_name_w = to_wide(if persistent {
        "Prism Kill Switch Persistent SubLayer"
    } else {
        "Prism Kill Switch Session SubLayer"
    });
    let mut provider_key = provider_guid;
    let mut sublayer: FWPM_SUBLAYER0 = unsafe { std::mem::zeroed() };
    sublayer.subLayerKey = sublayer_guid;
    sublayer.displayData = FWPM_DISPLAY_DATA0 {
        name: sub_name_w.as_ptr() as *mut u16,
        description: desc_w.as_ptr() as *mut u16,
    };
    sublayer.providerKey = &mut provider_key;
    sublayer.flags = if persistent { FWPM_SUBLAYER_FLAG_PERSISTENT } else { 0 };
    sublayer.weight = u16::MAX;
    let err = unsafe { FwpmSubLayerAdd0(engine, &sublayer, null_mut()) };
    if err != ERROR_SUCCESS && err != (FWP_E_ALREADY_EXISTS as u32) {
        return Err(format!("FwpmSubLayerAdd0 failed: 0x{:08x}", err));
    }
    Ok(())
}

fn delete_provider_filters(
    engine: HANDLE,
    provider_guid: GUID,
    only_name: Option<&str>,
    only_persistent: bool,
) -> Result<(), String> {
    let mut provider_key = provider_guid;
    let mut tmpl: FWPM_FILTER_ENUM_TEMPLATE0 = unsafe { std::mem::zeroed() };
    tmpl.providerKey = &mut provider_key;
    tmpl.enumType = FWP_FILTER_ENUM_OVERLAPPING;
    tmpl.actionMask = u32::MAX;

    let layers = [
        FWPM_LAYER_ALE_AUTH_CONNECT_V4,
        FWPM_LAYER_ALE_AUTH_CONNECT_V6,
        FWPM_LAYER_ALE_AUTH_RECV_ACCEPT_V4,
        FWPM_LAYER_ALE_AUTH_RECV_ACCEPT_V6,
    ];
    let wanted_w = only_name.map(to_wide);

    let mut delete_err: Option<String> = None;
    for layer in layers {
        if delete_err.is_some() {
            break;
        }
        tmpl.layerKey = layer;
        let mut enum_handle: HANDLE = null_mut();
        let err = unsafe { FwpmFilterCreateEnumHandle0(engine, &tmpl, &mut enum_handle) };
        if err != ERROR_SUCCESS {
            continue;
        }
        loop {
            let mut entries: *mut *mut FWPM_FILTER0 = null_mut();
            let mut count = 0u32;
            let e = unsafe { FwpmFilterEnum0(engine, enum_handle, 64, &mut entries, &mut count) };
            if e != ERROR_SUCCESS || count == 0 || entries.is_null() {
                break;
            }
            for i in 0..count as usize {
                let f = unsafe { *entries.add(i) };
                if f.is_null() {
                    continue;
                }
                let matches_provider = unsafe {
                    !(*f).providerKey.is_null() && guid_eq(&*(*f).providerKey, &provider_guid)
                };
                if !matches_provider {
                    continue;
                }
                if only_persistent && unsafe { ((*f).flags & FWPM_FILTER_FLAG_PERSISTENT) == 0 } {
                    continue;
                }
                let matches_name = match &wanted_w {
                    None => true,
                    Some(target) => unsafe {
                        let ptr = (*f).displayData.name;
                        if ptr.is_null() {
                            false
                        } else {
                            let mut len = 0usize;
                            while *ptr.add(len) != 0 {
                                len += 1;
                            }
                            let slice = std::slice::from_raw_parts(ptr, len + 1);
                            slice == target.as_slice()
                        }
                    },
                };
                if matches_name {
                    let filter_id = unsafe { (*f).filterId };
                    let del_rc = unsafe { FwpmFilterDeleteById0(engine, filter_id) };
                    if del_rc != ERROR_SUCCESS && del_rc != (FWP_E_FILTER_NOT_FOUND as u32) {
                        delete_err = Some(format!(
                            "FwpmFilterDeleteById0({}) failed: 0x{:08x}",
                            filter_id, del_rc
                        ));
                        break;
                    }
                }
            }
            unsafe {
                FwpmFreeMemory0(&mut (entries as *mut core::ffi::c_void));
            }
            if delete_err.is_some() {
                break;
            }
        }
        unsafe {
            let _ = FwpmFilterDestroyEnumHandle0(engine, enum_handle);
        }
    }
    if let Some(err) = delete_err {
        return Err(err);
    }
    Ok(())
}

fn add_filter(
    engine: HANDLE,
    name: &str,
    layer: GUID,
    action_type: u32,
    weight: u8,
    persistent: bool,
    conditions: &mut [FWPM_FILTER_CONDITION0],
) -> Result<(), String> {
    let (provider_guid, sublayer_guid) = wfp_guids(persistent);
    let name_w = to_wide(name);
    let mut provider_key = provider_guid;
    let mut filter: FWPM_FILTER0 = unsafe { std::mem::zeroed() };
    filter.displayData.name = name_w.as_ptr() as *mut u16;
    filter.flags = if persistent { FWPM_FILTER_FLAG_PERSISTENT } else { 0 };
    filter.providerKey = &mut provider_key;
    filter.layerKey = layer;
    filter.subLayerKey = sublayer_guid;
    filter.weight = FWP_VALUE0 {
        r#type: FWP_UINT8,
        Anonymous: windows_sys::Win32::NetworkManagement::WindowsFilteringPlatform::FWP_VALUE0_0 {
            uint8: weight,
        },
    };
    filter.action = FWPM_ACTION0 {
        r#type: action_type,
        Anonymous: unsafe { std::mem::zeroed() },
    };
    filter.numFilterConditions = conditions.len() as u32;
    filter.filterCondition = if conditions.is_empty() {
        null_mut()
    } else {
        conditions.as_mut_ptr()
    };

    let mut id = 0u64;
    let err = unsafe { FwpmFilterAdd0(engine, &filter, null_mut(), &mut id) };
    if err != ERROR_SUCCESS {
        return Err(format!("FwpmFilterAdd0({}) failed: 0x{:08x}", name, err));
    }
    Ok(())
}

fn cond_uint8(field: GUID, val: u8) -> FWPM_FILTER_CONDITION0 {
    FWPM_FILTER_CONDITION0 {
        fieldKey: field,
        matchType: FWP_MATCH_EQUAL,
        conditionValue: FWP_CONDITION_VALUE0 {
            r#type: FWP_UINT8,
            Anonymous: windows_sys::Win32::NetworkManagement::WindowsFilteringPlatform::FWP_CONDITION_VALUE0_0 {
                uint8: val,
            },
        },
    }
}

fn cond_uint16(field: GUID, val: u16) -> FWPM_FILTER_CONDITION0 {
    FWPM_FILTER_CONDITION0 {
        fieldKey: field,
        matchType: FWP_MATCH_EQUAL,
        conditionValue: FWP_CONDITION_VALUE0 {
            r#type: FWP_UINT16,
            Anonymous: windows_sys::Win32::NetworkManagement::WindowsFilteringPlatform::FWP_CONDITION_VALUE0_0 {
                uint16: val,
            },
        },
    }
}

fn cond_flags(flag: u32) -> FWPM_FILTER_CONDITION0 {
    FWPM_FILTER_CONDITION0 {
        fieldKey: FWPM_CONDITION_FLAGS,
        matchType: FWP_MATCH_FLAGS_ALL_SET,
        conditionValue: FWP_CONDITION_VALUE0 {
            r#type: FWP_UINT32,
            Anonymous: windows_sys::Win32::NetworkManagement::WindowsFilteringPlatform::FWP_CONDITION_VALUE0_0 {
                uint32: flag,
            },
        },
    }
}

fn add_tun_luid_filters(engine: HANDLE, luid_val: u64, persistent: bool) -> Result<(), String> {
    let mut luid_copy = luid_val;
    let layers = [
        FWPM_LAYER_ALE_AUTH_CONNECT_V4,
        FWPM_LAYER_ALE_AUTH_CONNECT_V6,
        FWPM_LAYER_ALE_AUTH_RECV_ACCEPT_V4,
        FWPM_LAYER_ALE_AUTH_RECV_ACCEPT_V6,
    ];
    for layer in layers {
        let mut cond = [FWPM_FILTER_CONDITION0 {
            fieldKey: FWPM_CONDITION_IP_LOCAL_INTERFACE,
            matchType: FWP_MATCH_EQUAL,
            conditionValue: FWP_CONDITION_VALUE0 {
                r#type: FWP_UINT64,
                Anonymous: windows_sys::Win32::NetworkManagement::WindowsFilteringPlatform::FWP_CONDITION_VALUE0_0 {
                    uint64: &mut luid_copy,
                },
            },
        }];
        add_filter(
            engine,
            TUN_FILTER_NAME,
            layer,
            FWP_ACTION_PERMIT,
            W_TUN_IFACE,
            persistent,
            &mut cond,
        )?;
    }
    Ok(())
}

fn install_all_filters(
    engine: HANDLE,
    policy: &KillSwitchPolicy,
    core_exe_paths: &[PathBuf],
    persistent: bool,
) -> Result<(), String> {
    let all_layers = [
        FWPM_LAYER_ALE_AUTH_CONNECT_V4,
        FWPM_LAYER_ALE_AUTH_CONNECT_V6,
        FWPM_LAYER_ALE_AUTH_RECV_ACCEPT_V4,
        FWPM_LAYER_ALE_AUTH_RECV_ACCEPT_V6,
    ];
    let connect_layers = [
        FWPM_LAYER_ALE_AUTH_CONNECT_V4,
        FWPM_LAYER_ALE_AUTH_CONNECT_V6,
    ];

    // 1. Weight 15: Loopback (IPv4 + IPv6)
    for layer in all_layers {
        let mut cond = [cond_flags(FWP_CONDITION_FLAG_IS_LOOPBACK)];
        add_filter(
            engine,
            "Prism Kill Switch - Loopback",
            layer,
            FWP_ACTION_PERMIT,
            W_LOOPBACK,
            persistent,
            &mut cond,
        )?;
    }

    // 2. Weight 14: TUN interface (`prism0`) if already created
    if let Some(luid) = resolve_interface_luid(&policy.iface) {
        add_tun_luid_filters(engine, luid, persistent)?;
    }

    // 3. Weight 13: Core executables (`sing-box.exe`, `xray.exe`, `tun2proxy.exe` — never `prism.exe`)
    for core_path in core_exe_paths {
        if !core_path.is_file() {
            continue;
        }
        let Ok(app_id) = get_app_id_blob(core_path) else {
            continue;
        };
        for layer in all_layers {
            let mut cond = [FWPM_FILTER_CONDITION0 {
                fieldKey: FWPM_CONDITION_ALE_APP_ID,
                matchType: FWP_MATCH_EQUAL,
                conditionValue: FWP_CONDITION_VALUE0 {
                    r#type: FWP_BYTE_BLOB_TYPE,
                    Anonymous: windows_sys::Win32::NetworkManagement::WindowsFilteringPlatform::FWP_CONDITION_VALUE0_0 {
                        byteBlob: app_id.0,
                    },
                },
            }];
            add_filter(
                engine,
                "Prism Kill Switch - Core Binary",
                layer,
                FWP_ACTION_PERMIT,
                W_CORE_APP,
                persistent,
                &mut cond,
            )?;
        }
    }

    // 4. Weight 12: DHCP (IPv4 68<->67, IPv6 546<->547) & ICMPv6 NDP
    for layer in [FWPM_LAYER_ALE_AUTH_CONNECT_V4, FWPM_LAYER_ALE_AUTH_RECV_ACCEPT_V4] {
        let mut cond = [
            cond_uint8(FWPM_CONDITION_IP_PROTOCOL, PROTO_UDP),
            cond_uint16(FWPM_CONDITION_IP_LOCAL_PORT, 68),
            cond_uint16(FWPM_CONDITION_IP_REMOTE_PORT, 67),
        ];
        add_filter(
            engine,
            "Prism Kill Switch - DHCPv4",
            layer,
            FWP_ACTION_PERMIT,
            W_DHCP_NDP,
            persistent,
            &mut cond,
        )?;
    }
    for layer in [FWPM_LAYER_ALE_AUTH_CONNECT_V6, FWPM_LAYER_ALE_AUTH_RECV_ACCEPT_V6] {
        let mut cond = [
            cond_uint8(FWPM_CONDITION_IP_PROTOCOL, PROTO_UDP),
            cond_uint16(FWPM_CONDITION_IP_LOCAL_PORT, 546),
            cond_uint16(FWPM_CONDITION_IP_REMOTE_PORT, 547),
        ];
        add_filter(
            engine,
            "Prism Kill Switch - DHCPv6",
            layer,
            FWP_ACTION_PERMIT,
            W_DHCP_NDP,
            persistent,
            &mut cond,
        )?;
    }
    if policy.allow_ipv6_link_local {
        for (addr_bytes, prefix) in [
            ([0xfe, 0x80, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0], 10u8),
            ([0xff, 0x02, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0], 16u8),
        ] {
            let mut v6 = FWP_V6_ADDR_AND_MASK {
                addr: addr_bytes,
                prefixLength: prefix,
            };
            // Restrict ICMPv6 permits strictly to NDP types (RS=133, RA=134, NS=135, NA=136).
            // In WFP ALE layers, FWPM_CONDITION_IP_LOCAL_PORT matches the ICMPv6 type field.
            for icmp_type in 133u16..=136u16 {
                for layer in [FWPM_LAYER_ALE_AUTH_CONNECT_V6, FWPM_LAYER_ALE_AUTH_RECV_ACCEPT_V6] {
                    let mut cond = [
                        cond_uint8(FWPM_CONDITION_IP_PROTOCOL, PROTO_ICMPV6),
                        cond_uint16(FWPM_CONDITION_IP_LOCAL_PORT, icmp_type),
                        FWPM_FILTER_CONDITION0 {
                            fieldKey: FWPM_CONDITION_IP_REMOTE_ADDRESS,
                            matchType: FWP_MATCH_EQUAL,
                            conditionValue: FWP_CONDITION_VALUE0 {
                                r#type: FWP_V6_ADDR_MASK,
                                Anonymous: windows_sys::Win32::NetworkManagement::WindowsFilteringPlatform::FWP_CONDITION_VALUE0_0 {
                                    v6AddrMask: &mut v6,
                                },
                            },
                        },
                    ];
                    add_filter(
                        engine,
                        "Prism Kill Switch - ICMPv6 NDP",
                        layer,
                        FWP_ACTION_PERMIT,
                        W_DHCP_NDP,
                        persistent,
                        &mut cond,
                    )?;
                }
            }
        }
    }

    // 5. Weight 10: Hard-block DNS & local name resolution (53, 853, 137, 138, 5353, 5355) above LAN allow rules!
    for layer in connect_layers {
        for port in [53u16, 853, 137, 138, 5353, 5355] {
            for proto in [PROTO_UDP, PROTO_TCP] {
                let mut cond = [
                    cond_uint8(FWPM_CONDITION_IP_PROTOCOL, proto),
                    cond_uint16(FWPM_CONDITION_IP_REMOTE_PORT, port),
                ];
                add_filter(
                    engine,
                    "Prism Kill Switch - Block DNS Leak",
                    layer,
                    FWP_ACTION_BLOCK,
                    W_DNS_BLOCK,
                    persistent,
                    &mut cond,
                )?;
            }
        }
    }

    // 6. Weight 8: LAN subnets (RFC1918 + 169.254.0.0/16) & IPv6 link-local (fe80::/10)
    // WFP IPv4 addr/mask are in HOST byte order (`u32::from_be_bytes`).
    if policy.allow_lan {
        let v4_subnets: [([u8; 4], [u8; 4]); 4] = [
            ([10, 0, 0, 0], [255, 0, 0, 0]),
            ([172, 16, 0, 0], [255, 240, 0, 0]),
            ([192, 168, 0, 0], [255, 255, 0, 0]),
            ([169, 254, 0, 0], [255, 255, 0, 0]),
        ];
        for (addr, mask) in v4_subnets {
            let mut v4 = FWP_V4_ADDR_AND_MASK {
                addr: u32::from_be_bytes(addr),
                mask: u32::from_be_bytes(mask),
            };
            for layer in [FWPM_LAYER_ALE_AUTH_CONNECT_V4, FWPM_LAYER_ALE_AUTH_RECV_ACCEPT_V4] {
                let mut cond = [FWPM_FILTER_CONDITION0 {
                    fieldKey: FWPM_CONDITION_IP_REMOTE_ADDRESS,
                    matchType: FWP_MATCH_EQUAL,
                    conditionValue: FWP_CONDITION_VALUE0 {
                        r#type: FWP_V4_ADDR_MASK,
                        Anonymous: windows_sys::Win32::NetworkManagement::WindowsFilteringPlatform::FWP_CONDITION_VALUE0_0 {
                            v4AddrMask: &mut v4,
                        },
                    },
                }];
                add_filter(
                    engine,
                    "Prism Kill Switch - Allow LAN",
                    layer,
                    FWP_ACTION_PERMIT,
                    W_LAN,
                    persistent,
                    &mut cond,
                )?;
            }
        }
    }
    if policy.allow_ipv6_link_local {
        let mut v6 = FWP_V6_ADDR_AND_MASK {
            addr: [0xfe, 0x80, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
            prefixLength: 10,
        };
        for layer in [FWPM_LAYER_ALE_AUTH_CONNECT_V6, FWPM_LAYER_ALE_AUTH_RECV_ACCEPT_V6] {
            let mut cond = [FWPM_FILTER_CONDITION0 {
                fieldKey: FWPM_CONDITION_IP_REMOTE_ADDRESS,
                matchType: FWP_MATCH_EQUAL,
                conditionValue: FWP_CONDITION_VALUE0 {
                    r#type: FWP_V6_ADDR_MASK,
                    Anonymous: windows_sys::Win32::NetworkManagement::WindowsFilteringPlatform::FWP_CONDITION_VALUE0_0 {
                        v6AddrMask: &mut v6,
                    },
                },
            }];
            add_filter(
                engine,
                "Prism Kill Switch - Allow IPv6 Link-Local",
                layer,
                FWP_ACTION_PERMIT,
                W_LAN,
                persistent,
                &mut cond,
            )?;
        }
    }

    // 7. Weight 1: Catch-all BLOCK for all remaining IPv4 & IPv6 traffic
    for layer in all_layers {
        add_filter(
            engine,
            "Prism Kill Switch - Block All",
            layer,
            FWP_ACTION_BLOCK,
            W_BLOCK_ALL,
            persistent,
            &mut [],
        )?;
    }

    Ok(())
}

fn delete_persistent_objects() -> Result<(), String> {
    let engine = open_engine(false)?;
    begin_txn(engine.0)?;
    let res = (|| -> Result<(), String> {
        delete_provider_filters(engine.0, PRISM_WFP_PERSISTENT_PROVIDER_GUID, None, true)?;
        let e_sub = unsafe {
            FwpmSubLayerDeleteByKey0(engine.0, &PRISM_WFP_PERSISTENT_SUBLAYER_GUID)
        };
        if e_sub != ERROR_SUCCESS && e_sub != (FWP_E_SUBLAYER_NOT_FOUND as u32) {
            return Err(format!("FwpmSubLayerDeleteByKey0 failed: 0x{:08x}", e_sub));
        }
        let e_prov = unsafe {
            FwpmProviderDeleteByKey0(engine.0, &PRISM_WFP_PERSISTENT_PROVIDER_GUID)
        };
        if e_prov != ERROR_SUCCESS && e_prov != (FWP_E_PROVIDER_NOT_FOUND as u32) {
            return Err(format!("FwpmProviderDeleteByKey0 failed: 0x{:08x}", e_prov));
        }
        Ok(())
    })();
    if let Err(e) = res {
        abort_txn(engine.0);
        return Err(e);
    }
    commit_txn(engine.0)
}

fn probe_provider_exists(engine: HANDLE, guid: &GUID) -> Option<bool> {
    let mut provider: *mut FWPM_PROVIDER0 = null_mut();
    let err = unsafe { FwpmProviderGetByKey0(engine, guid, &mut provider) };
    if !provider.is_null() {
        unsafe {
            FwpmFreeMemory0(&mut (provider as *mut core::ffi::c_void));
        }
    }
    if err == ERROR_SUCCESS {
        Some(true)
    } else if err == (FWP_E_PROVIDER_NOT_FOUND as u32) {
        Some(false)
    } else {
        None
    }
}

#[derive(Default)]
pub struct WindowsKillSwitch {
    dynamic_session: Option<SendHandle>,
}

impl KillSwitchBackend for WindowsKillSwitch {
    fn backend_name(&self) -> &'static str {
        "wfp"
    }

    fn has_privilege(&self) -> bool {
        is_process_elevated()
    }

    fn apply(
        &mut self,
        policy: &KillSwitchPolicy,
        core_exe_paths: &[PathBuf],
    ) -> Result<(), String> {
        if !is_process_elevated() {
            return Err(
                "[ks:priv_windows] Administrator privileges are required for the Windows WFP Kill Switch."
                    .into(),
            );
        }
        match policy.mode {
            KillSwitchMode::Off => self.disable(),
            KillSwitchMode::Session => {
                // Use isolated SESSION GUIDs so persistent cleanup can never remove dynamic filters.
                // When a dynamic session is already open, update its filters in-place atomically
                // inside a single transaction to avoid FWP_E_ALREADY_EXISTS or leak windows.
                if let Some(ref existing) = self.dynamic_session {
                    begin_txn(existing.0)?;
                    let res = (|| -> Result<(), String> {
                        ensure_provider_and_sublayer(existing.0, false)?;
                        delete_provider_filters(
                            existing.0,
                            PRISM_WFP_SESSION_PROVIDER_GUID,
                            None,
                            false,
                        )?;
                        install_all_filters(existing.0, policy, core_exe_paths, false)
                    })();
                    if let Err(e) = res {
                        abort_txn(existing.0);
                        return Err(e);
                    }
                    commit_txn(existing.0)?;
                } else {
                    let next_session = open_engine(true)?;
                    begin_txn(next_session.0)?;
                    let res = (|| -> Result<(), String> {
                        ensure_provider_and_sublayer(next_session.0, false)?;
                        install_all_filters(next_session.0, policy, core_exe_paths, false)
                    })();
                    if let Err(e) = res {
                        abort_txn(next_session.0);
                        return Err(e);
                    }
                    commit_txn(next_session.0)?;
                    self.dynamic_session = Some(next_session);
                }
                let _ = delete_persistent_objects();
                Ok(())
            }
            KillSwitchMode::AlwaysOn => {
                let engine = open_engine(false)?;
                begin_txn(engine.0)?;
                let res = (|| -> Result<(), String> {
                    ensure_provider_and_sublayer(engine.0, true)?;
                    delete_provider_filters(
                        engine.0,
                        PRISM_WFP_PERSISTENT_PROVIDER_GUID,
                        None,
                        true,
                    )?;
                    install_all_filters(engine.0, policy, core_exe_paths, true)
                })();
                if let Err(e) = res {
                    abort_txn(engine.0);
                    return Err(e);
                }
                commit_txn(engine.0)?;
                // Drop any prior dynamic session only after persistent filters are committed.
                self.dynamic_session.take();
                Ok(())
            }
        }
    }

    fn disable(&mut self) -> Result<(), String> {
        if !is_process_elevated() {
            return Err(
                "[ks:priv_windows] Administrator privileges are required to remove WFP Kill Switch filters."
                    .into(),
            );
        }
        self.dynamic_session.take();
        delete_persistent_objects()
    }

    fn probe_active(&self) -> Option<bool> {
        if !is_process_elevated() {
            return None;
        }
        let engine = open_engine(false).ok()?;
        let pers_state = probe_provider_exists(engine.0, &PRISM_WFP_PERSISTENT_PROVIDER_GUID);
        if pers_state == Some(true) {
            return Some(true);
        }
        if let Some(ref dyn_sess) = self.dynamic_session {
            let sess_state = probe_provider_exists(dyn_sess.0, &PRISM_WFP_SESSION_PROVIDER_GUID);
            if sess_state == Some(true) {
                return Some(true);
            }
            return match (pers_state, sess_state) {
                (Some(false), Some(false)) => Some(false),
                _ => None,
            };
        }
        pers_state
    }

    fn sync_tun_interface(&mut self, iface: &str, mode: KillSwitchMode) -> Result<(), String> {
        if !is_process_elevated() {
            return Ok(());
        }
        // Single non-blocking lookup; async polling happens outside st.kill_switch lock.
        let Some(luid_val) = resolve_interface_luid(iface) else {
            return Ok(());
        };
        let persistent = mode == KillSwitchMode::AlwaysOn;
        if persistent {
            let engine = open_engine(false)?;
            begin_txn(engine.0)?;
            let res = (|| -> Result<(), String> {
                delete_provider_filters(
                    engine.0,
                    PRISM_WFP_PERSISTENT_PROVIDER_GUID,
                    Some(TUN_FILTER_NAME),
                    true,
                )?;
                add_tun_luid_filters(engine.0, luid_val, true)
            })();
            if let Err(e) = res {
                abort_txn(engine.0);
                return Err(e);
            }
            commit_txn(engine.0)
        } else if let Some(ref dyn_sess) = self.dynamic_session {
            begin_txn(dyn_sess.0)?;
            let res = (|| -> Result<(), String> {
                delete_provider_filters(
                    dyn_sess.0,
                    PRISM_WFP_SESSION_PROVIDER_GUID,
                    Some(TUN_FILTER_NAME),
                    false,
                )?;
                add_tun_luid_filters(dyn_sess.0, luid_val, false)
            })();
            if let Err(e) = res {
                abort_txn(dyn_sess.0);
                return Err(e);
            }
            commit_txn(dyn_sess.0)
        } else {
            Ok(())
        }
    }

    fn clear_tun_interface(&mut self, mode: KillSwitchMode) -> Result<(), String> {
        if !is_process_elevated() {
            return Ok(());
        }
        if mode == KillSwitchMode::AlwaysOn {
            let engine = open_engine(false)?;
            begin_txn(engine.0)?;
            let res = delete_provider_filters(
                engine.0,
                PRISM_WFP_PERSISTENT_PROVIDER_GUID,
                Some(TUN_FILTER_NAME),
                true,
            );
            if let Err(e) = res {
                abort_txn(engine.0);
                return Err(e);
            }
            commit_txn(engine.0)
        } else if let Some(ref dyn_sess) = self.dynamic_session {
            begin_txn(dyn_sess.0)?;
            let res = delete_provider_filters(
                dyn_sess.0,
                PRISM_WFP_SESSION_PROVIDER_GUID,
                Some(TUN_FILTER_NAME),
                false,
            );
            if let Err(e) = res {
                abort_txn(dyn_sess.0);
                return Err(e);
            }
            commit_txn(dyn_sess.0)
        } else {
            Ok(())
        }
    }
}

/// Best-effort detection of non-loopback upstream DNS servers via `GetAdaptersAddresses`.
pub fn detect_host_upstream_dns() -> Vec<IpAddr> {
    let flags = GAA_FLAG_SKIP_UNICAST | GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST;
    let mut buf_len = 16 * 1024u32;
    let mut buf: Vec<u64> = vec![0u64; (buf_len as usize).div_ceil(8)];
    buf_len = (buf.len() * 8) as u32;
    let err = unsafe {
        GetAdaptersAddresses(
            AF_UNSPEC as u32,
            flags,
            null(),
            buf.as_mut_ptr() as *mut IP_ADAPTER_ADDRESSES_LH,
            &mut buf_len,
        )
    };
    if err != ERROR_SUCCESS {
        let needed_u64 = (buf_len as usize).div_ceil(8).max(1);
        buf.resize(needed_u64, 0u64);
        buf_len = (buf.len() * 8) as u32;
        let err2 = unsafe {
            GetAdaptersAddresses(
                AF_UNSPEC as u32,
                flags,
                null(),
                buf.as_mut_ptr() as *mut IP_ADAPTER_ADDRESSES_LH,
                &mut buf_len,
            )
        };
        if err2 != ERROR_SUCCESS {
            return Vec::new();
        }
    }
    let is_usable_dns = |ip: IpAddr| -> bool {
        if ip.is_loopback() || ip.is_unspecified() {
            return false;
        }
        match ip {
            IpAddr::V4(v4) => {
                let o = v4.octets();
                !(o[0] == 198 && (o[1] == 18 || o[1] == 19))
                    && !(o[0] == 172 && o[1] == 19 && o[2] == 0 && o[3] <= 3)
            }
            IpAddr::V6(v6) => {
                let seg0 = v6.segments()[0];
                // Skip link-local (fe80::/10) and deprecated site-local DNS placeholders (fec0::/10).
                (seg0 & 0xffc0) != 0xfe80 && (seg0 & 0xffc0) != 0xfec0
            }
        }
    };
    let mut v4 = Vec::new();
    let mut v6 = Vec::new();
    unsafe {
        let mut adapter = buf.as_ptr() as *const IP_ADAPTER_ADDRESSES_LH;
        while !adapter.is_null() {
            if (*adapter).OperStatus != IfOperStatusUp {
                adapter = (*adapter).Next;
                continue;
            }
            let name_ptr = (*adapter).FriendlyName;
            if !name_ptr.is_null() {
                let mut len = 0usize;
                while *name_ptr.add(len) != 0 {
                    len += 1;
                }
                let friendly = String::from_utf16_lossy(std::slice::from_raw_parts(name_ptr, len))
                    .to_ascii_lowercase();
                if friendly.contains("prism0") || friendly.contains("wintun") {
                    adapter = (*adapter).Next;
                    continue;
                }
            }
            let mut dns = (*adapter).FirstDnsServerAddress;
            while !dns.is_null() {
                let sa = (*dns).Address.lpSockaddr;
                if !sa.is_null() {
                    let family = (*sa).sa_family;
                    if family == AF_INET {
                        let sin = &*(sa as *const SOCKADDR_IN);
                        let ip = IpAddr::V4(Ipv4Addr::from(sin.sin_addr.S_un.S_addr.to_ne_bytes()));
                        if is_usable_dns(ip) && !v4.contains(&ip) {
                            v4.push(ip);
                        }
                    } else if family == AF_INET6 {
                        let sin6 = &*(sa as *const SOCKADDR_IN6);
                        let ip = IpAddr::V6(Ipv6Addr::from(sin6.sin6_addr.u.Byte));
                        if is_usable_dns(ip) && !v6.contains(&ip) {
                            v6.push(ip);
                        }
                    }
                }
                dns = (*dns).Next;
            }
            adapter = (*adapter).Next;
        }
    }
    v4.extend(v6);
    v4.truncate(4);
    v4
}
