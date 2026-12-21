//! Atomic persistence for app state (`state.json`) and core PID tracking (`core.pid`).

use crate::models::{PersistedState, RoutingProfile};
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};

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
                // Keep a backup of the corrupt file instead of silently erasing user data.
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
}

pub fn save_state(data_dir: &Path, state: &PersistedState) -> Result<(), String> {
    fs::create_dir_all(data_dir).map_err(|e| format!("create data dir: {}", e))?;
    let path = state_path(data_dir);
    let tmp = data_dir.join("state.json.tmp");
    let json = serde_json::to_vec_pretty(state).map_err(|e| format!("serialize state: {}", e))?;
    {
        let mut f = File::create(&tmp).map_err(|e| format!("create temp state: {}", e))?;
        f.write_all(&json).map_err(|e| format!("write temp state: {}", e))?;
        f.sync_all().map_err(|e| format!("fsync temp state: {}", e))?;
    }
    // On Windows rename fails if destination exists; remove it first only when needed.
    #[cfg(target_os = "windows")]
    if path.exists() {
        let _ = fs::remove_file(&path);
    }
    fs::rename(&tmp, &path).map_err(|e| format!("commit state.json: {}", e))?;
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
        save_state(&dir, &s).unwrap();
        let loaded = load_state(&dir);
        assert_eq!(loaded.settings.mixed_port, 12345);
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
}
