pub mod commands;
pub mod config_gen;
pub mod core_manager;
pub mod cores;
pub mod diagnostics;
pub mod hwid;
pub mod killswitch;
pub mod models;
pub mod parser;
pub mod pinger;
pub mod routing;
pub mod scheduler;
pub mod storage;
pub mod subscription;
pub mod tray;

use commands::AppState;
use tauri::{Manager, WindowEvent};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_clipboard_manager::init())
        .setup(|app| {
            let data_dir = app
                .path()
                .app_data_dir()
                .unwrap_or_else(|_| storage::resolve_default_data_dir());
            storage::ensure_private_dir(&data_dir)?;

            core_manager::cleanup_orphaned_processes(&data_dir);

            let state = AppState::new(data_dir);
            let notify = state.scheduler_notify.clone();
            app.manage(state);

            if let Some(window) = app.get_webview_window("main") {
                let _ = window.set_background_color(Some(tauri::webview::Color(0, 0, 0, 0)));
            }

            let handle = app.handle().clone();
            let snapshot = tauri::async_runtime::block_on(commands::build_snapshot(&handle));
            tray::init_tray(&handle, &snapshot)?;
            scheduler::spawn_scheduler(handle, notify);

            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                let app = window.app_handle().clone();
                let st = app.state::<AppState>();
                let should_hide = st
                    .should_hide_on_close
                    .load(std::sync::atomic::Ordering::Relaxed);
                api.prevent_close();
                if should_hide {
                    let _ = window.hide();
                } else if !st.quitting.swap(true, std::sync::atomic::Ordering::SeqCst) {
                    tauri::async_runtime::spawn(async move {
                        commands::quit_internal(&app).await;
                    });
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_state_snapshot,
            commands::import_from_text,
            commands::import_from_clipboard,
            commands::add_subscription,
            commands::update_subscription,
            commands::set_subscription_hwid_override,
            commands::set_subscription_sort,
            commands::delete_subscription,
            commands::refresh_subscription,
            commands::refresh_all_subscriptions,
            commands::delete_server,
            commands::select_server,
            commands::ping_server,
            commands::ping_all_servers,
            commands::connect_vpn,
            commands::disconnect_vpn,
            commands::update_settings,
            commands::save_routing_profile,
            commands::import_routing_profile,
            commands::download_geo_asset,
            commands::delete_routing_profile,
            commands::select_routing_profile,
            commands::validate_routing_json,
            commands::discover_installed_apps,
            commands::preview_core_config,
            commands::get_server_raw_config,
            commands::detect_cores,
            commands::download_core,
            commands::grant_tun_privilege,
            commands::setup_linux_privileges,
            commands::remove_linux_polkit_rule,
            commands::get_about_info,
            commands::regenerate_hwid,
            commands::reset_hwid,
            commands::reset_user_data,
            commands::reset_settings,
            commands::reset_tun_config,
            commands::restart_background_service,
            commands::regenerate_inbound_credentials,
            commands::get_core_logs,
            commands::clear_core_logs,
            commands::run_network_diagnostics,
            commands::check_service_availability,
            commands::set_kill_switch_settings,
            commands::disable_kill_switch,
            commands::relaunch_as_admin,
            commands::quit_app,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Prism");
}
