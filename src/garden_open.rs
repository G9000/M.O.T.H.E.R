//! Open the live reader for an existing native workspace.
use crate::explorer::{LiveAddress, live_address, live_database_matches};
use clap::Args;
use fs2::FileExt;
use mother::{
    config::{check_private_output, create_private_directory, data_directory},
    error::{Error, Result},
    garden::migrate::check_destination,
    service::{LocalService, ServiceInfo},
};
use std::{
    fs::{self, File, OpenOptions},
    io::{self, BufRead, BufReader, Read, Seek},
    path::{Path, PathBuf},
    process::Command,
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

#[cfg(windows)]
pub(crate) mod recovery;
#[cfg(windows)]
pub(crate) mod startup;
#[cfg(windows)]
use mother_windows_stdio::Child;
#[cfg(unix)]
use std::process::{Child, Stdio};

const POLL_INTERVAL: Duration = Duration::from_millis(50);
const START_TIMEOUT: Duration = Duration::from_secs(15);

#[derive(Args, Debug)]
pub(crate) struct OpenGarden {
    /// Existing native database. Supply with --endpoint for a custom layout.
    #[arg(long, requires = "endpoint")]
    db: Option<PathBuf>,
    /// Existing owner-private runtime directory's endpoint path.
    #[arg(long, requires = "db")]
    endpoint: Option<PathBuf>,
    /// Owner-private recall policy to use when starting the service.
    #[arg(long)]
    recall_profiles: Option<PathBuf>,
    /// Print the private local URL without opening a browser.
    #[arg(long)]
    no_open: bool,
    /// Skip starting recovery for this launch. Use garden recovery pause for maintenance.
    #[cfg(windows)]
    #[arg(long)]
    no_recovery: bool,
    /// Disable automatic Windows sign-in for this installation. Recovery stays active.
    #[cfg(windows)]
    #[arg(long)]
    no_startup: bool,
}

/// Resolve an existing database and its owner endpoint, by default under MOTHER_HOME.
pub(crate) fn layout(db: Option<PathBuf>, endpoint: Option<PathBuf>) -> Result<(PathBuf, PathBuf)> {
    let (database, endpoint) = if let (Some(db), Some(endpoint)) = (db, endpoint) {
        (std::path::absolute(db)?, std::path::absolute(endpoint)?)
    } else {
        let home = data_directory()?;
        (
            home.join("garden.redb"),
            home.join("native-runtime/service.json"),
        )
    };
    check_destination(&database)?;
    if !database.try_exists()? {
        return Err(Error::domain(
            "WORKSPACE_NOT_FOUND",
            "The native Garden database was not found. Set MOTHER_HOME to your existing data directory, pass --db and --endpoint, or see docs/setup.md to initialize a workspace explicitly.",
        ));
    }
    Ok((database, endpoint))
}

pub(crate) fn run(args: OpenGarden) -> Result<()> {
    let default_layout = args.db.is_none();
    let (database, endpoint) = layout(args.db, args.endpoint)?;
    let endpoint_dir = endpoint.parent().ok_or_else(|| {
        Error::domain(
            "CONFIGURATION",
            "The Garden endpoint needs a private directory.",
        )
    })?;
    if !default_layout && !endpoint_dir.try_exists()? {
        return Err(Error::domain(
            "CONFIGURATION",
            "The Garden endpoint directory is missing. Create the owner-private runtime directory or pass --db and --endpoint for your existing layout. See docs/garden-service.md.",
        ));
    }
    let launch_lock = database.with_added_extension("garden-launch.lock");
    let _lock = lock_launch(&launch_lock)?;
    #[cfg(windows)]
    if endpoint_dir.join("supervisor.paused").try_exists()?
        && endpoint_dir.join("owner.pause").try_exists()?
    {
        return Err(Error::domain(
            "STORE_UNAVAILABLE",
            "M.O.T.H.E.R is paused. Resume from the tray or run mother garden recovery resume.",
        ));
    }
    if default_layout && !endpoint_dir.try_exists()? {
        create_private_directory(endpoint_dir)?;
    }
    if let Some(address) = running_garden(&database, &endpoint, default_layout)? {
        #[cfg(windows)]
        if default_layout && !args.no_recovery {
            recovery::attach(endpoint_dir, None, None, args.no_startup);
        }
        return address.announce(!args.no_open, None);
    }
    let mut recall_profiles = args.recall_profiles;
    if recall_profiles.is_none() && default_layout {
        let path = database.with_file_name("recall-profiles.json");
        match fs::symlink_metadata(&path) {
            Ok(_) => recall_profiles = Some(path),
            Err(error) if error.kind() == io::ErrorKind::NotFound => (),
            Err(error) => return Err(error.into()),
        }
    }
    #[cfg(windows)]
    let supervised = default_layout && !args.no_recovery;
    let (address, pid) = start_owner(
        &database,
        &endpoint,
        recall_profiles.as_deref(),
        default_layout,
        #[cfg(windows)]
        supervised,
    )?;
    #[cfg(windows)]
    if default_layout && !args.no_recovery {
        recovery::attach(
            endpoint_dir,
            pid,
            recall_profiles.as_deref(),
            args.no_startup,
        );
    }
    address.announce(!args.no_open, pid)
}

fn lock_launch(path: &Path) -> Result<File> {
    check_private_output(path)?;
    let mut options = OpenOptions::new();
    options.read(true).write(true).create(true).truncate(false);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let file = options.open(path)?;
    let deadline = Instant::now() + START_TIMEOUT;
    loop {
        match FileExt::try_lock_exclusive(&file) {
            Ok(()) => return Ok(file),
            Err(error) if error.raw_os_error() == fs2::lock_contended_error().raw_os_error() => {
                if Instant::now() >= deadline {
                    return Err(Error::domain(
                        "STORE_UNAVAILABLE",
                        "Another Garden launcher is still starting the owner. Try again shortly.",
                    ));
                }
                thread::sleep(POLL_INTERVAL);
            }
            Err(error) => return Err(error.into()),
        }
    }
}

pub(crate) fn running_garden(
    database: &Path,
    endpoint: &Path,
    allow_legacy_binding: bool,
) -> Result<Option<LiveAddress>> {
    let deadline = Instant::now() + Duration::from_secs(1);
    loop {
        let Some(info) = LocalService::running_info(endpoint)? else {
            return Ok(None);
        };
        if !info.v1_available {
            return Err(Error::domain(
                "COMPAT_NOT_INITIALIZED",
                "The live Garden requires the native v1 view. See garden compat-init in docs/setup.md.",
            ));
        }
        if let Some(address) = live_address(endpoint, &info)? {
            if !live_database_matches(endpoint, &info, database, allow_legacy_binding)? {
                return Err(Error::domain(
                    "WORKSPACE_MISMATCH",
                    "The running endpoint does not own the configured database. Check your --db and --endpoint paths.",
                ));
            }
            return Ok(Some(address));
        }
        if Instant::now() >= deadline {
            return Err(Error::domain(
                "EXPLORER_DISABLED",
                "The Garden owner is running without the live reader. Stop it through its existing launcher, then restart it with garden service --explore and the same database, endpoint and owner options.",
            ));
        }
        thread::sleep(POLL_INTERVAL);
    }
}

fn start_owner(
    database: &Path,
    endpoint: &Path,
    recall_profiles: Option<&Path>,
    allow_legacy_binding: bool,
    #[cfg(windows)] supervised: bool,
) -> Result<(LiveAddress, Option<u32>)> {
    let mut log = tempfile::tempfile()?;
    let mut command = Command::new(std::env::current_exe()?);
    command
        .args(["garden", "service", "--explore", "--db"])
        .arg(database)
        .arg("--endpoint")
        .arg(endpoint);
    if let Some(path) = recall_profiles {
        command.arg("--recall-profiles").arg(path);
    }
    #[cfg(windows)]
    if supervised {
        command.arg("--supervised");
    }
    #[cfg(unix)]
    let (mut child, stdout) = {
        use std::os::unix::process::CommandExt;
        let mut child = command
            .process_group(0)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(log.try_clone()?)
            .spawn()?;
        let Some(stdout) = child.stdout.take() else {
            let _ = child.kill();
            let _ = child.wait();
            return Err(Error::domain(
                "STORE_UNAVAILABLE",
                "The Garden owner startup pipe was unavailable.",
            ));
        };
        (child, stdout)
    };
    #[cfg(windows)]
    let (mut child, stdout) = {
        use std::os::windows::io::AsHandle;
        let input = File::open("NUL")?;
        let (reader, writer) = io::pipe()?;
        let child = mother_windows_stdio::spawn_detached(
            command.get_program(),
            command.get_args(),
            [input.as_handle(), writer.as_handle(), log.as_handle()],
        )?;
        (child, reader)
    };
    let (send, ready) = mpsc::sync_channel(1);
    thread::spawn(move || {
        let mut stdout = BufReader::new(stdout.take(8192));
        let mut descriptor = String::new();
        let mut announcement = String::new();
        // Existing service startup writes the descriptor followed by the live URL.
        // Drain both lines so neither is reported to the terminal by the child.
        if stdout.read_line(&mut descriptor).is_ok()
            && stdout
                .read_line(&mut announcement)
                .is_ok_and(|count| count > 0)
            && let Ok(info) = serde_json::from_str::<ServiceInfo>(&descriptor)
        {
            let _ = send.send(info);
        }
    });
    let result = await_start(&mut child, endpoint, ready);
    if result.is_err() {
        let _ = child.kill();
        let _ = child.wait();
    }
    match result? {
        Some(address) => Ok((address, Some(child.id()))),
        None => {
            if let Some(address) = running_garden(database, endpoint, allow_legacy_binding)? {
                return Ok((address, None));
            }
            let mut detail = Vec::new();
            log.rewind()?;
            log.take(4096).read_to_end(&mut detail)?;
            let detail = String::from_utf8_lossy(&detail);
            Err(Error::domain(
                "STORE_UNAVAILABLE",
                format!(
                    "The native Garden owner could not start. Verify the database and owner settings, and check for an owner using a different endpoint. {}",
                    detail.trim()
                ),
            ))
        }
    }
}

fn await_start(
    child: &mut Child,
    endpoint: &Path,
    ready: mpsc::Receiver<ServiceInfo>,
) -> Result<Option<LiveAddress>> {
    let deadline = Instant::now() + START_TIMEOUT;
    let mut started = None;
    loop {
        if child.try_wait()?.is_some() {
            return Ok(None);
        }
        if started.is_none() {
            started = ready.try_recv().ok();
        }
        if let Some(info) = &started
            && LocalService::running_info(endpoint)?.as_ref() == Some(info)
            && let Some(address) = live_address(endpoint, info)?
        {
            return Ok(Some(address));
        }
        if Instant::now() >= deadline {
            return Err(Error::domain(
                "STORE_UNAVAILABLE",
                "The Garden owner did not finish starting. Verify the native database and retry.",
            ));
        }
        thread::sleep(POLL_INTERVAL);
    }
}
