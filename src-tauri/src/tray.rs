//! Happ-style system tray menu with live RU / EN localization.

use crate::commands;
use crate::models::*;
use tauri::menu::{CheckMenuItemBuilder, Menu, MenuBuilder, MenuItemBuilder, PredefinedMenuItem, SubmenuBuilder};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager};

pub const TRAY_ID: &str = "main-tray";
const MAX_TRAY_SERVERS: usize = 25;

fn mask_name(name: &str, idx: usize, privacy: bool, ru: bool) -> String {
    if privacy {
        if ru {
            format!("Сервер #{}", idx + 1)
        } else {
            format!("Server #{}", idx + 1)
        }
    } else {
        name.to_string()
    }
}

fn status_line(snapshot: &AppStateSnapshot) -> String {
    let ru = snapshot.settings.interface.language == "ru";
    let privacy = snapshot.settings.privacy_mode;
    let c = &snapshot.connection;
    match c.status {
        ConnectionStatus::Connected => {
            if c.smart_select || snapshot.settings.smart_select {
                if ru { "Подключено ✨ Автовыбор".into() } else { "Connected ✨ Smart Select".into() }
            } else if let Some(n) = &c.server_name {
                if privacy {
                    if ru { "Подключено • ••••••".into() } else { "Connected • ••••••".into() }
                } else if ru {
                    format!("Подключено • {}", n)
                } else {
                    format!("Connected • {}", n)
                }
            } else if ru {
                "Подключено".into()
            } else {
                "Connected".into()
            }
        }
        ConnectionStatus::Connecting => {
            if privacy {
                if ru { "Подключение…".into() } else { "Connecting…".into() }
            } else if let Some(n) = &c.server_name {
                if ru { format!("Подключение… • {}", n) } else { format!("Connecting… • {}", n) }
            } else if ru {
                "Подключение…".into()
            } else {
                "Connecting…".into()
            }
        }
        ConnectionStatus::Error => {
            if let Some(e) = &c.error {
                let short: String = e.chars().take(48).collect();
                if ru { format!("Ошибка • {}", short) } else { format!("Error • {}", short) }
            } else if ru {
                "Ошибка • Отключено".into()
            } else {
                "Error • Disconnected".into()
            }
        }
        ConnectionStatus::Disconnected => {
            if snapshot.settings.smart_select {
                if ru { "Отключено • ✨ Автовыбор".into() } else { "Disconnected • ✨ Smart Select".into() }
            } else if ru {
                "Отключено • Готов".into()
            } else {
                "Disconnected • Ready".into()
            }
        }
    }
}

pub fn build_tray_menu(app: &AppHandle, snapshot: &AppStateSnapshot) -> tauri::Result<Menu<tauri::Wry>> {
    let ru = snapshot.settings.interface.language == "ru";
    let privacy = snapshot.settings.privacy_mode;

    let privacy_item = CheckMenuItemBuilder::with_id(
        "tray_privacy_toggle",
        if ru { "Prism  •  Скрыть данные" } else { "Prism  •  Hide Sensitive Info" },
    )
    .checked(privacy)
    .build(app)?;

    let status_item = MenuItemBuilder::with_id("tray_status", status_line(snapshot))
        .enabled(false)
        .build(app)?;

    let is_active = matches!(
        snapshot.connection.status,
        ConnectionStatus::Connected | ConnectionStatus::Connecting
    );
    let toggle_label = match (is_active, ru) {
        (true, true) => "Отключить",
        (true, false) => "Disconnect",
        (false, true) => "Подключить",
        (false, false) => "Connect",
    };
    let toggle_item = MenuItemBuilder::with_id("tray_toggle_connect", toggle_label).build(app)?;

    let mut server_sub = SubmenuBuilder::new(app, if ru { "Сменить сервер" } else { "Change Server" });
    let smart_item = CheckMenuItemBuilder::with_id(
        "tray_server_smart",
        if ru { "✨ Автовыбор (мин. пинг)" } else { "✨ Smart Select (Lowest Ping)" },
    )
    .checked(snapshot.settings.smart_select)
    .build(app)?;
    server_sub = server_sub
        .item(&smart_item)
        .item(&PredefinedMenuItem::separator(app)?);

    if snapshot.servers.is_empty() {
        let empty = MenuItemBuilder::with_id(
            "tray_no_servers",
            if ru { "Нет импортированных серверов" } else { "No servers imported" },
        )
        .enabled(false)
        .build(app)?;
        server_sub = server_sub.item(&empty);
    } else {
        for (idx, srv) in snapshot.servers.iter().take(MAX_TRAY_SERVERS).enumerate() {
            let ping = match (srv.ping_ms, &srv.ping_error) {
                (Some(ms), _) => format!("({} ms)", ms),
                (None, Some(_)) => if ru { "(таймаут)".into() } else { "(timeout)".into() },
                (None, None) => "(—)".into(),
            };
            let label = format!("{}  {}", mask_name(&srv.name, idx, privacy, ru), ping);
            let checked = !snapshot.settings.smart_select
                && snapshot.settings.active_server_id.as_deref() == Some(srv.id.as_str());
            let item = CheckMenuItemBuilder::with_id(format!("tray_server:{}", srv.id), label)
                .checked(checked)
                .build(app)?;
            server_sub = server_sub.item(&item);
        }
    }
    let server_submenu = server_sub.build()?;

    let m = snapshot.settings.transport_mode;
    let b = snapshot.settings.core_backend;
    let mode_submenu = SubmenuBuilder::new(app, if ru { "Режим транспорта" } else { "Transport Mode" })
        .item(
            &CheckMenuItemBuilder::with_id(
                "tray_mode:tun_proxy",
                if ru { "Смешанный (TUN + Proxy)" } else { "TUN + Proxy" },
            )
            .checked(m == TransportMode::TunProxy)
            .build(app)?,
        )
        .item(
            &CheckMenuItemBuilder::with_id(
                "tray_mode:proxy_only",
                if ru { "Только Proxy" } else { "Proxy Only" },
            )
            .checked(m == TransportMode::ProxyOnly)
            .build(app)?,
        )
        .item(
            &CheckMenuItemBuilder::with_id(
                "tray_mode:tun_only",
                if ru { "Только TUN" } else { "TUN Only" },
            )
            .checked(m == TransportMode::TunOnly)
            .build(app)?,
        )
        .item(&PredefinedMenuItem::separator(app)?)
        .item(
            &CheckMenuItemBuilder::with_id(
                "tray_core:sing-box",
                if ru { "Ядро: sing-box" } else { "Core: sing-box" },
            )
            .checked(b == CoreBackend::SingBox)
            .build(app)?,
        )
        .item(
            &CheckMenuItemBuilder::with_id(
                "tray_core:xray",
                if ru { "Ядро: xray" } else { "Core: xray" },
            )
            .checked(b == CoreBackend::Xray)
            .build(app)?,
        )
        .item(
            &CheckMenuItemBuilder::with_id(
                "tray_core:tun2proxy",
                if ru { "Ядро: tun2proxy" } else { "Core: tun2proxy" },
            )
            .checked(b == CoreBackend::Tun2Proxy)
            .build(app)?,
        )
        .build()?;

    let import_item = MenuItemBuilder::with_id(
        "tray_import_clipboard",
        if ru { "Импорт из буфера" } else { "Import from Clipboard" },
    )
    .build(app)?;
    let routing_item = CheckMenuItemBuilder::with_id(
        "tray_toggle_routing",
        if ru { "Маршрутизация" } else { "Routing" },
    )
    .checked(snapshot.settings.routing_enabled)
    .build(app)?;
    let ks = &snapshot.kill_switch;
    let ks_status_item = if ks.mode != KillSwitchMode::Off || ks.armed {
        let label = if ks.blocking_traffic {
            if ru {
                "Kill Switch • Трафик заблокирован"
            } else {
                "Kill Switch • Blocking Traffic"
            }
        } else if ks.armed {
            if ru {
                "Kill Switch • Активен"
            } else {
                "Kill Switch • Active"
            }
        } else if ru {
            "Kill Switch • Режим сессии"
        } else {
            "Kill Switch • Session Ready"
        };
        Some(
            MenuItemBuilder::with_id("tray_ks_status", label)
                .enabled(false)
                .build(app)?,
        )
    } else {
        None
    };
    let ks_disable_item = if ks.armed {
        Some(
            MenuItemBuilder::with_id(
                "tray_disable_killswitch",
                if ru {
                    "Отключить Kill Switch"
                } else {
                    "Disable Kill Switch"
                },
            )
            .build(app)?,
        )
    } else {
        None
    };
    let show_item = MenuItemBuilder::with_id(
        "tray_show_window",
        if ru { "Показать окно" } else { "Show Window" },
    )
    .build(app)?;
    let quit_item = MenuItemBuilder::with_id(
        "tray_quit",
        if ru { "Выход" } else { "Quit" },
    )
    .build(app)?;

    let mut builder = MenuBuilder::new(app)
        .item(&privacy_item)
        .item(&status_item);
    if let Some(ref item) = ks_status_item {
        builder = builder.item(item);
    }
    builder = builder
        .item(&PredefinedMenuItem::separator(app)?)
        .item(&toggle_item)
        .item(&server_submenu)
        .item(&mode_submenu)
        .item(&import_item)
        .item(&routing_item);
    if let Some(ref item) = ks_disable_item {
        builder = builder.item(item);
    }
    builder
        .item(&PredefinedMenuItem::separator(app)?)
        .item(&show_item)
        .item(&quit_item)
        .build()
}

pub fn init_tray(app: &AppHandle, snapshot: &AppStateSnapshot) -> tauri::Result<()> {
    let menu = build_tray_menu(app, snapshot)?;
    let mut builder = TrayIconBuilder::with_id(TRAY_ID)
        .tooltip("Prism")
        .menu(&menu)
        .show_menu_on_left_click(true)
        .on_menu_event(|app_handle, event| {
            handle_menu_event(app_handle.clone(), event.id().as_ref().to_string());
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                let _ = tray;
            }
        });
    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    let _tray = builder.build(app)?;
    Ok(())
}

pub fn rebuild_tray_menu(app: &AppHandle, snapshot: &AppStateSnapshot) {
    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        if let Ok(menu) = build_tray_menu(app, snapshot) {
            let _ = tray.set_menu(Some(menu));
        }
        let tip = format!("Prism — {}", status_line(snapshot));
        let _ = tray.set_tooltip(Some(tip));
    }
}

fn show_main_window(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

fn handle_menu_event(app: AppHandle, id: String) {
    if id == "tray_show_window" {
        show_main_window(&app);
        return;
    }
    tauri::async_runtime::spawn(async move {
        match id.as_str() {
            "tray_privacy_toggle" => commands::toggle_privacy_internal(&app).await,
            "tray_toggle_connect" => commands::toggle_connect_internal(&app).await,
            "tray_toggle_routing" => commands::toggle_routing_internal(&app).await,
            "tray_server_smart" => {
                let _ = commands::select_server_internal(&app, None, true).await;
            }
            "tray_import_clipboard" => {
                if let Err(e) = commands::import_clipboard_internal(&app).await {
                    commands::emit_toast(&app, "error", &e);
                }
            }
            "tray_disable_killswitch" => {
                if let Err(e) = commands::disable_kill_switch_internal(&app).await {
                    commands::emit_toast(&app, "error", &e);
                }
            }
            "tray_quit" => commands::quit_internal(&app).await,
            other => {
                if let Some(srv_id) = other.strip_prefix("tray_server:") {
                    let _ = commands::select_server_internal(&app, Some(srv_id.to_string()), false).await;
                } else if let Some(mode_str) = other.strip_prefix("tray_mode:") {
                    let mode = match mode_str {
                        "tun_proxy" => Some(TransportMode::TunProxy),
                        "proxy_only" => Some(TransportMode::ProxyOnly),
                        "tun_only" => Some(TransportMode::TunOnly),
                        _ => None,
                    };
                    if let Some(m) = mode {
                        let _ = commands::apply_settings_patch(
                            &app,
                            SettingsPatch { transport_mode: Some(m), ..Default::default() },
                        )
                        .await;
                    }
                } else if let Some(core_str) = other.strip_prefix("tray_core:") {
                    let core = match core_str {
                        "sing-box" => Some(CoreBackend::SingBox),
                        "xray" => Some(CoreBackend::Xray),
                        "tun2proxy" => Some(CoreBackend::Tun2Proxy),
                        _ => None,
                    };
                    if let Some(c) = core {
                        let _ = commands::apply_settings_patch(
                            &app,
                            SettingsPatch { core_backend: Some(c), ..Default::default() },
                        )
                        .await;
                    }
                }
            }
        }
    });
}
