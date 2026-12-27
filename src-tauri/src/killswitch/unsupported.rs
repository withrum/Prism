//! Fallback Kill Switch stub for unsupported platforms (e.g. macOS).

use super::policy::KillSwitchPolicy;
use super::KillSwitchBackend;
use std::path::PathBuf;

#[derive(Default)]
pub struct UnsupportedKillSwitch;

impl KillSwitchBackend for UnsupportedKillSwitch {
    fn backend_name(&self) -> &'static str {
        "unsupported"
    }

    fn has_privilege(&self) -> bool {
        false
    }

    fn apply(
        &mut self,
        _policy: &KillSwitchPolicy,
        _core_exe_paths: &[PathBuf],
    ) -> Result<(), String> {
        Err("System Kill Switch is implemented for Linux (nftables) and Windows (WFP).".into())
    }

    fn disable(&mut self) -> Result<(), String> {
        Ok(())
    }

    fn probe_active(&self) -> Option<bool> {
        Some(false)
    }
}
