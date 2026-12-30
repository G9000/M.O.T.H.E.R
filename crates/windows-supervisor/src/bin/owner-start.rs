//! Launch the existing Garden owner in the private installation beside this helper.
#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(windows)]
fn launch() -> std::io::Result<()> {
    use std::{
        env, fs,
        io::Error,
        os::windows::process::CommandExt,
        process::{Command, Stdio},
    };
    use windows_sys::Win32::System::Threading::{CREATE_NEW_PROCESS_GROUP, CREATE_NO_WINDOW};

    let exe = env::current_exe()?;
    let runtime = exe
        .parent()
        .filter(|p| p.file_name() == Some("native-runtime".as_ref()))
        .ok_or_else(|| Error::other("invalid runtime directory"))?;
    let home = runtime
        .parent()
        .ok_or_else(|| Error::other("missing home"))?;
    let database = home.join("garden.redb");
    let endpoint = runtime.join("service.json");
    let mut args = env::args_os().skip(1);
    if args.next().as_deref() != Some(database.as_os_str())
        || args.next().as_deref() != Some(endpoint.as_os_str())
        || args.next().is_some()
        || !database.is_file()
    {
        return Err(Error::other(
            "expected the existing store and its fixed endpoint",
        ));
    }
    let log = |name| {
        fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(runtime.join(name))
    };
    let child = Command::new(home.join("bin").join("mother.exe"))
        .args(["garden", "service", "--db"])
        .arg(database)
        .arg("--endpoint")
        .arg(endpoint)
        .args(["--explore", "--viewer", "--supervised"])
        .current_dir(runtime)
        .env("MOTHER_HOME", home)
        .env_remove("MOTHER_TUNNEL_RUNTIME_KEY")
        .stdin(Stdio::null())
        .stdout(log("owner.stdout.log")?)
        .stderr(log("owner.stderr.log")?)
        .creation_flags(CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP)
        .spawn()?;
    fs::write(runtime.join("owner.pid"), child.id().to_string())
}

#[cfg(windows)]
fn main() -> std::io::Result<()> {
    if mother_supervisor::identify_component("owner-start.exe", None) {
        return Ok(());
    }
    launch()
}

#[cfg(not(windows))]
fn main() -> std::process::ExitCode {
    eprintln!("owner-start requires Windows");
    std::process::ExitCode::FAILURE
}
