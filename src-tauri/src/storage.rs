//! Atomic, mutex-serialized persistence for `state.json` and core PID tracking (`core.pid`).

use crate::models::{PersistedState, RoutingProfile};
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

static STATE_WRITE_LOCK: OnceLock<Mutex<()>> = OnceLock::new();
static TMP_SEQ: AtomicU64 = AtomicU64::new(1);

fn write_lock() -> &'static Mutex<()> {
    STATE_WRITE_LOCK.get_or_init(|| Mutex::new(()))
}

pub fn state_path(data_dir: &Path) -> PathBuf {
    data_dir.join("state.json")
}

pub fn pid_path(data_dir: &Path) -> PathBuf {
    data_dir.join("core.pid")
}

pub fn load_state(data_dir: &Path) -> PersistedState {
    let _ = fs::create_dir_all(data_dir);
    let path = state_path(data_dir);
    let mut state = match fs::read_to_string(&path) {
        Ok(raw) => match serde_json::from_str::<PersistedState>(&raw) {
            Ok(s) => s,
            Err(_) => {
                let backup = data_dir.join(format!(
                    "state.corrupt.{}.json",
                    chrono::Utc::now().timestamp()
                ));
                let _ = fs::rename(&path, backup);
                PersistedState::default()
            }
        },
        Err(_) => PersistedState::default(),
    };
    ensure_defaults(&mut state);
    state
}

fn ensure_defaults(state: &mut PersistedState) {
    if !state.routing_profiles.iter().any(|p| p.id == "default") {
        state.routing_profiles.insert(0, RoutingProfile::default_profile());
    }
    if state.settings.active_routing_id.is_none()
        || !state
            .routing_profiles
            .iter()
            .any(|p| Some(&p.id) == state.settings.active_routing_id.as_ref())
    {
        state.settings.active_routing_id = Some("default".into());
    }
    if state.settings.auto_update_interval_minutes != 0 {
        state.settings.auto_update_interval_minutes =
            state.settings.auto_update_interval_minutes.clamp(15, 1440);
    }
    // Migrate legacy theme names ("dark", "liquid-glass") to "material3" cleanly.
    match state.settings.interface.theme.as_str() {
        "material3" | "liquid-fluid" => {}
        _ => state.settings.interface.theme = "material3".into(),
    }
    match state.settings.interface.theme_mode.as_str() {
        "dark" | "light" => {}
        _ => state.settings.interface.theme_mode = "dark".into(),
    }
    if state.settings.interface.accent_color.trim().is_empty() {
        state.settings.interface.accent_color = "#7c6cf7".into();
    }
    state.settings.interface.ui_scale = state.settings.interface.ui_scale.clamp(85, 150);
    if !matches!(state.settings.interface.language.as_str(), "en" | "ru") {
        state.settings.interface.language = "en".into();
    }
}

pub fn save_state(data_dir: &Path, state: &PersistedState) -> Result<(), String> {
    let _guard = write_lock().lock().unwrap_or_else(|e| e.into_inner());
    let path = state_path(data_dir);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("create data dir: {}", e))?;
    } else {
        fs::create_dir_all(data_dir).map_err(|e| format!("create data dir: {}", e))?;
    }

    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp = data_dir.join(format!("state.json.{}.{}.tmp", std::process::id(), seq));
    let json = serde_json::to_vec_pretty(state).map_err(|e| format!("serialize state: {}", e))?;

    let write_res = (|| -> Result<(), std::io::Error> {
        let mut f = File::create(&tmp)?;
        f.write_all(&json)?;
        f.flush()?;
        f.sync_all()?;
        Ok(())
    })();
    if let Err(e) = write_res {
        let _ = fs::remove_file(&tmp);
        return Err(format!("write temp state: {}", e));
    }

    #[cfg(target_os = "windows")]
    if path.exists() {
        let _ = fs::remove_file(&path);
    }

    if let Err(e) = fs::rename(&tmp, &path) {
        let _ = fs::remove_file(&tmp);
        return Err(format!("commit state.json: {}", e));
    }
    Ok(())
}

pub fn write_core_pids(data_dir: &Path, entries: &[(u32, String)]) -> Result<(), String> {
    fs::create_dir_all(data_dir).map_err(|e| format!("create data dir: {}", e))?;
    let content = entries
        .iter()
        .map(|(pid, name)| format!("{}:{}", pid, name))
        .collect::<Vec<_>>()
        .join("\n");
    fs::write(pid_path(data_dir), content).map_err(|e| format!("write core.pid: {}", e))
}

pub fn read_core_pids(data_dir: &Path) -> Vec<(u32, String)> {
    let Ok(raw) = fs::read_to_string(pid_path(data_dir)) else {
        return Vec::new();
    };
    raw.lines()
        .filter_map(|line| {
            let (pid_s, name) = line.trim().split_once(':')?;
            let pid = pid_s.parse::<u32>().ok()?;
            Some((pid, name.to_string()))
        })
        .collect()
}

pub fn clear_core_pids(data_dir: &Path) {
    let _ = fs::remove_file(pid_path(data_dir));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_and_pid_helpers() {
        let dir = std::env::temp_dir().join(format!("prism-storage-test-{}", uuid::Uuid::new_v4()));
        let mut s = PersistedState::default();
        s.settings.mixed_port = 12345;
        s.settings.interface.theme = "dark".into(); // legacy value should migrate
        save_state(&dir, &s).unwrap();
        let loaded = load_state(&dir);
        assert_eq!(loaded.settings.mixed_port, 12345);
        assert_eq!(loaded.settings.interface.theme, "material3");
        s.settings.interface.theme = "liquid-glass".into();
        save_state(&dir, &s).unwrap();
        let migrated = load_state(&dir);
        assert_eq!(migrated.settings.interface.theme, "material3");
        assert!(loaded.routing_profiles.iter().any(|p| p.id == "default"));

        write_core_pids(&dir, &[(42, "sing-box".into()), (99, "tun2proxy".into())]).unwrap();
        assert_eq!(
            read_core_pids(&dir),
            vec![(42, "sing-box".into()), (99, "tun2proxy".into())]
        );
        clear_core_pids(&dir);
        assert!(read_core_pids(&dir).is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn legacy_liquid_glass_migrates_to_material3() {
        let dir = std::env::temp_dir().join(format!("prism-storage-mig-{}", uuid::Uuid::new_v4()));
        let mut s = PersistedState::default();
        s.settings.interface.theme = "liquid-glass".into();
        save_state(&dir, &s).unwrap();
        let loaded = load_state(&dir);
        assert_eq!(loaded.settings.interface.theme, "material3");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn concurrent_save_state_stress() {
        let dir = std::env::temp_dir().join(format!("prism-storage-stress-{}", uuid::Uuid::new_v4()));
        let mut handles = Vec::new();
        for i in 0..24 {
            let d = dir.clone();
            handles.push(std::thread::spawn(move || {
                for j in 0..10 {
                    let mut st = PersistedState::default();
                    st.settings.interface.ui_scale = 85 + ((i + j) % 66) as u16;
                    save_state(&d, &st).expect("concurrent save_state must never fail");
                }
            }));
        }
        for h in handles {
            h.join().unwrap();
        }
        let raw = fs::read_to_string(state_path(&dir)).unwrap();
        let parsed: PersistedState = serde_json::from_str(&raw).unwrap();
        assert!((85..=150).contains(&parsed.settings.interface.ui_scale));
        // No lingering tmp files should remain.
        let leftovers: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().ends_with(".tmp"))
            .collect();
        assert!(leftovers.is_empty(), "leftover tmp files: {:?}", leftovers);
        let _ = fs::remove_dir_all(&dir);
    }
}
