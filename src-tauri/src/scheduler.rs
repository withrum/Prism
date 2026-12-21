//! Background subscription auto-update scheduler (Off, or 15 min .. 24 h).

use crate::commands;
use std::sync::Arc;
use std::time::Duration;
use tauri::AppHandle;
use tokio::sync::Notify;

pub fn spawn_scheduler(app: AppHandle, notify: Arc<Notify>) {
    tauri::async_runtime::spawn(async move {
        loop {
            let interval_min = commands::get_auto_update_interval(&app).await;
            if interval_min == 0 {
                notify.notified().await;
                continue;
            }
            let wait = Duration::from_secs((interval_min.clamp(15, 1440) as u64) * 60);
            tokio::select! {
                _ = tokio::time::sleep(wait) => {
                    let count = commands::refresh_enabled_subscriptions_internal(&app).await;
                    if count > 0 {
                        commands::emit_toast(&app, "info", &format!("Auto-updated {} subscription(s)", count));
                    }
                }
                _ = notify.notified() => {
                    // Settings changed; re-read interval immediately.
                }
            }
        }
    });
}
