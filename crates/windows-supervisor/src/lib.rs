//! Shared Windows recovery policy and watcher for the Garden and standalone launcher.
#[cfg(windows)]
mod heartbeat;
#[cfg(any(windows, test))]
mod policy;
#[cfg(windows)]
mod runtime;
#[cfg(windows)]
mod supervisor;
#[cfg(windows)]
mod tray;
#[cfg(windows)]
mod windows;

#[cfg(windows)]
pub use heartbeat::OwnerHeartbeat;
#[cfg(windows)]
pub use supervisor::{garden, run as standalone};
#[cfg(windows)]
pub use tray::{Launcher, install_local_build, run as run_tray};

/// Identify a component of a selected build before maintenance starts.
#[cfg(windows)]
pub fn identify_component(name: &str, revision: Option<&str>) -> bool {
    if std::env::args_os().nth(1).as_deref() != Some("--tray-component".as_ref()) {
        return false;
    }
    println!(
        "{}",
        serde_json::json!({"component":name, "format":1, "revision":revision})
    );
    true
}
