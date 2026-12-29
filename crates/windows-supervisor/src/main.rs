//! Per-user availability checks for an existing Windows M.O.T.H.E.R installation.
#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(any(windows, test))]
mod policy;
#[cfg(windows)]
mod runtime;
#[cfg(windows)]
mod supervisor;
#[cfg(windows)]
mod windows;

#[cfg(windows)]
fn main() -> std::process::ExitCode {
    supervisor::run()
}

#[cfg(not(windows))]
fn main() -> std::process::ExitCode {
    eprintln!("mother-supervisor requires Windows");
    std::process::ExitCode::FAILURE
}
