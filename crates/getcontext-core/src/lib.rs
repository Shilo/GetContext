//! Local Git and filesystem operations shared by the desktop client and its tests.

pub mod ai;
#[cfg(windows)]
#[path = "cleanup/remove.rs"]
pub mod artifact_removal;
pub mod cleanup;
pub mod discovery;
pub mod git;
#[cfg(unix)]
mod process_group;
pub mod repositories;
pub mod store;
pub mod watch;
