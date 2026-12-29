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
mod windows;

#[cfg(windows)]
pub use heartbeat::OwnerHeartbeat;
#[cfg(windows)]
pub use supervisor::{garden, run as standalone};
