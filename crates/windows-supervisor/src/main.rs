//! Per-user availability checks for an existing Windows M.O.T.H.E.R installation.
#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(windows)]
fn main() -> std::process::ExitCode {
    if mother_supervisor::identify_component("mother-supervisor.exe", None) {
        return std::process::ExitCode::SUCCESS;
    }
    mother_supervisor::standalone()
}

#[cfg(not(windows))]
fn main() -> std::process::ExitCode {
    eprintln!("mother-supervisor requires Windows");
    std::process::ExitCode::FAILURE
}
