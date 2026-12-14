//! Confirmation evidence for a single registered linked checkout.
//! Only the native caller retains the proof. A renderer gets display fields.
use super::Git;
use crate::cleanup::Registration;
use serde::Serialize;
use std::path::Path;

#[cfg(windows)]
mod windows;

#[derive(Debug, Clone, Serialize)]
pub struct TreeItem {
    pub eligible: bool,
    pub reason: String,
    pub base: Option<String>,
    #[cfg(windows)]
    #[serde(skip)]
    proof: Option<Box<windows::Proof>>,
}

pub fn inspect(git: &Git, root: &Path, registration: &Registration) -> Result<TreeItem, String> {
    #[cfg(windows)]
    return Ok(windows::inspect_at(
        git,
        root,
        registration,
        std::time::SystemTime::now(),
    ));
    #[cfg(not(windows))]
    {
        let _ = (git, root, registration);
        Ok(TreeItem {
            eligible: false,
            reason: "Removing worktrees is available on Windows for now.".into(),
            base: None,
        })
    }
}

/// Call with the repository write guard held and the exact native item whose
/// path and branch the user confirmed. The application owns selection checks.
pub fn remove(git: &Git, item: &TreeItem) -> Result<(), String> {
    #[cfg(windows)]
    return windows::remove_at(git, item, std::time::SystemTime::now(), |_| {});
    #[cfg(not(windows))]
    {
        let _ = (git, item);
        Err("Removing worktrees is available on Windows for now.".into())
    }
}
