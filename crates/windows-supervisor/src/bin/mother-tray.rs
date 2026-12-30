//! Native Windows notification-area controls for an installed M.O.T.H.E.R Garden.
#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(windows)]
fn main() -> std::io::Result<()> {
    if mother_supervisor::identify_component("mother-tray.exe", None) {
        return Ok(());
    }
    mother_supervisor::run_tray()
}

#[cfg(not(windows))]
fn main() -> std::process::ExitCode {
    eprintln!("mother-tray requires Windows");
    std::process::ExitCode::FAILURE
}
