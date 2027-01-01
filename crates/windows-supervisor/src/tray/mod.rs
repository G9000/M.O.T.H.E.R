//! The tray is a client of the installed launcher. It owns neither the store nor the tunnel.
mod github;
mod icon;
mod menu;
mod ui;
mod update;

use crate::runtime::{Installation, launch, query_status};
use crate::supervisor;
use std::{
    env, fs, io,
    path::{Path, PathBuf},
    process::Command,
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const TRAY: &str = "mother-tray.exe";
const STANDALONE: &str = "mother-supervisor.exe";
const PAUSED: &str = "supervisor.paused";
const STOP: &str = "supervisor.stop";

/// The existing launcher controls which files and startup behavior an update must preserve.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Launcher {
    Standalone,
    Garden,
}

impl Launcher {
    fn argument(self) -> &'static str {
        match self {
            Self::Standalone => "--standalone",
            Self::Garden => "--garden",
        }
    }
}

pub(crate) fn attach(app: &Installation) {
    let path = app.dir.join(TRAY);
    if !path.is_file() {
        return;
    }
    let mode = if let Some(garden) = &app.garden {
        if !garden
            .executable
            .as_os_str()
            .eq_ignore_ascii_case(app.mother().as_os_str())
        {
            return;
        }
        Launcher::Garden
    } else {
        Launcher::Standalone
    };
    // A missing tray or an unavailable desktop must never prevent recovery.
    let _ = app.command(&path).arg(mode.argument()).spawn();
}

struct Controller {
    app: Installation,
    mode: Launcher,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Health {
    Online,
    Starting,
    Stalled,
    Paused,
    Maintenance,
    RecoveryOff,
    Stopped,
}

impl Health {
    fn label(self) -> &'static str {
        match self {
            Self::Online => "Running",
            Self::Starting => "Starting up",
            Self::Stalled => "Checking owner progress",
            Self::Paused => "Paused",
            Self::Maintenance => "Running · recovery paused",
            Self::RecoveryOff => "Running · recovery stopped",
            Self::Stopped => "Stopped",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Status {
    health: Health,
    tunnel: Option<&'static str>,
    rearm: bool,
}

impl Controller {
    fn recovery(&self, action: &str) -> Command {
        let mut command = match self.mode {
            Launcher::Standalone => self.app.command(&self.app.dir.join(STANDALONE)),
            Launcher::Garden => {
                let mut cmd = self.app.command(&self.app.mother());
                cmd.args(["garden", "recovery"]);
                cmd
            }
        };
        command.arg(action);
        command
    }

    fn command(&self, action: &str) -> io::Result<()> {
        launch(&mut self.recovery(action), 120).map_err(|_| {
            io::Error::other(format!("The Windows launcher could not confirm {action}. Check recovery status before retrying."))
        })
    }

    fn open(&self) -> io::Result<()> {
        let mut cmd = self.app.command(&self.app.mother());
        cmd.args(["garden", "explore", "--endpoint"])
            .arg(self.app.dir.join("service.json"));
        let url = query_status(&mut cmd, None)
            .ok()
            .filter(|(exit, _)| exit.success())
            .and_then(|(_, reply)| reply["url"].as_str().map(str::to_owned))
            .ok_or_else(|| {
                io::Error::other(
                    "The live Garden could not be opened. Check that the owner is running.",
                )
            })?;
        // The tray holds the click, so Windows lets a browser it starts come to the front.
        mother_windows_stdio::open_url(&url).map_err(|error| {
            io::Error::other(format!(
                "Windows could not open your default browser.\n\n{error}"
            ))
        })
    }

    /// Give the owner's inbox its own terminal window. Approval happens there, never here.
    fn review(&self) -> io::Result<()> {
        let home = self.app.dir.parent().ok_or(io::ErrorKind::InvalidInput)?;
        mother_windows_stdio::spawn_terminal(
            self.app.mother().as_os_str(),
            [
                "inbox".as_ref(),
                "--hold".as_ref(),
                "--db".as_ref(),
                home.join("garden.redb").as_os_str(),
                "--endpoint".as_ref(),
                self.app.dir.join("service.json").as_os_str(),
            ],
        )?;
        Ok(())
    }

    fn check(&self) -> io::Result<Outcome> {
        let names = update::components(self.mode);
        let installed = update::revision(self);
        let (release, relation) = github::latest(installed.as_deref(), names)?;
        Ok(match relation {
            github::Relation::Same => Outcome::Current("M.O.T.H.E.R is up to date."),
            github::Relation::Older => {
                Outcome::Current("Your installed build is newer than the latest GitHub release.")
            }
            _ => Outcome::Available(release, relation),
        })
    }

    fn install(&self, source: &Path) -> io::Result<Outcome> {
        Ok(match update::install(self, source)? {
            Some(path) => Outcome::Updated(path),
            None => Outcome::Current("This build is already installed."),
        })
    }

    fn download(&self, release: &github::Release) -> io::Result<Outcome> {
        let home = self.app.dir.parent().ok_or(io::ErrorKind::InvalidInput)?;
        let folder = tempfile::Builder::new()
            .prefix("download-tray-")
            .tempdir_in(home)?;
        github::download(release, folder.path())?;
        self.install(&folder.path().join(update::CORE))
    }

    fn status(&self) -> io::Result<Status> {
        let dir = &self.app.dir;
        let watching = supervisor::singleton(dir)?.is_none();
        let paused = dir.join(PAUSED).try_exists()?;
        let report = supervisor::snapshot(dir);
        let owner = self.app.owner();
        let live = owner.detail == "ready";
        let last = &report["status"];
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let watcher_pid = fs::read_to_string(dir.join("supervisor.pid"))
            .ok()
            .and_then(|s| s.trim().parse::<u32>().ok());
        let fresh = watcher_pid.is_some()
            && report["supervisorPid"].as_u64() == watcher_pid.map(u64::from)
            && report["updatedAtUnix"]
                .as_u64()
                .is_some_and(|ts| now.abs_diff(ts) < 90)
            && last["mode"] == "watching"
            && last["owner"]["pid"].as_u64() == owner.pid.map(u64::from);
        let health = match (paused, watching, live) {
            (true, _, true) => Health::Maintenance,
            (true, _, false) if owner.pid.is_none() => Health::Paused,
            (true, _, false) => Health::Stalled,
            (false, false, true) => Health::RecoveryOff,
            (false, false, false) => Health::Stopped,
            _ if matches!(owner.detail, "owner-busy" | "owner-identity-unknown")
                || (fresh && last["watchdog"] == "waiting-for-progress") =>
            {
                Health::Stalled
            }
            _ if !live => Health::Starting,
            _ if !fresh
                || owner.pid.is_none()
                || last["owner"]["detail"] != "ready"
                || last["watchdog"] != "healthy" =>
            {
                Health::Stalled
            }
            _ => Health::Online,
        };
        let tunnel = if !dir.join("supervisor.json").is_file() {
            None
        } else if paused || !watching || !fresh {
            Some("ChatGPT · not monitored")
        } else {
            Some(match last["tunnel"]["detail"].as_str() {
                Some("ready") => "ChatGPT · connected",
                Some("reconnecting") => "ChatGPT · reconnecting",
                Some("stopped") => "ChatGPT · offline",
                Some("waiting-for-owner") => "ChatGPT · waiting for Garden",
                _ => "ChatGPT · check connection",
            })
        };
        Ok(Status {
            health,
            tunnel,
            rearm: !watching
                && !paused
                && last["mode"] == "watching"
                && !dir.join(STOP).try_exists()?,
        })
    }

    fn restart_missing_watcher(&self) -> io::Result<()> {
        if self.status()?.rearm {
            self.command("start")?;
        }
        Ok(())
    }

    fn wait_online(&self) -> io::Result<()> {
        let end = Instant::now() + Duration::from_secs(60);
        while Instant::now() < end {
            if self.status()?.health == Health::Online {
                return Ok(());
            }
            thread::sleep(Duration::from_millis(300));
        }
        Err(io::Error::other(
            "The owner did not report healthy progress within a minute.",
        ))
    }

    fn perform(&self, action: Action) -> io::Result<Outcome> {
        match action {
            Action::Open => self.open()?,
            Action::Review => self.review()?,
            Action::Resume => {
                self.command("resume")?;
                self.wait_online()?;
            }
            Action::Pause => self.command("pause-owner")?,
            Action::Check => return self.check(),
            Action::Download(release) => return self.download(&release),
            Action::Update(source) => return self.install(&source),
            Action::Recover => self.restart_missing_watcher()?,
        }
        Ok(Outcome::Done)
    }
}

enum Action {
    Open,
    Review,
    Resume,
    Pause,
    Check,
    Download(github::Release),
    Update(PathBuf),
    Recover,
}

enum Outcome {
    Done,
    Current(&'static str),
    Available(github::Release, github::Relation),
    Updated(PathBuf),
}

/// Install a trusted Windows build selected and confirmed by the owner. This runs the selected
/// executables. Returns the private rollback directory or None for identical binaries.
///
/// # Errors
/// Rejects incomplete builds and unavailable owners. Attempts rollback on a failed replacement.
pub fn install_local_build(
    runtime: &Path,
    mode: Launcher,
    selected: &Path,
) -> io::Result<Option<PathBuf>> {
    let app = Installation::at(runtime.to_path_buf()).map_err(io::Error::other)?;
    update::install(&Controller { app, mode }, selected)
}

fn choose_mode(dir: &Path, arg: Option<&str>) -> io::Result<Launcher> {
    match arg {
        Some("--garden") => Ok(Launcher::Garden),
        Some("--standalone") => Ok(Launcher::Standalone),
        None if dir.join("garden-owner.json").is_file() => Ok(Launcher::Garden),
        None if dir.join(STANDALONE).is_file() && dir.join("owner-start.exe").is_file() => {
            Ok(Launcher::Standalone)
        }
        _ => Err(io::Error::other("No installed Garden launcher was found.")),
    }
}

/// Run one notification icon per private Garden installation.
///
/// # Errors
/// Returns a launch error when the installation or Windows shell is unavailable.
pub fn run() -> io::Result<()> {
    let exe = env::current_exe()?;
    let dir = exe
        .parent()
        .ok_or_else(|| io::Error::other("missing runtime"))?;
    let app = Installation::at(dir.to_path_buf()).map_err(io::Error::other)?;
    let mut args = env::args().skip(1);
    let mode = choose_mode(dir, args.next().as_deref())?;
    let handoff = match args.next().as_deref() {
        None => false,
        Some("--handoff") => true,
        _ => return Err(io::ErrorKind::InvalidInput.into()),
    };
    if args.next().is_some() || !app.mother().is_file() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let lock = fs::File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(dir.join("tray.lock"))?;
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        match lock.try_lock() {
            Ok(()) => break,
            Err(fs::TryLockError::WouldBlock) if handoff && Instant::now() < deadline => {
                thread::sleep(Duration::from_millis(100))
            }
            Err(fs::TryLockError::WouldBlock) => return Ok(()),
            Err(fs::TryLockError::Error(e)) => return Err(e),
        }
    }
    ui::run(Controller { app, mode })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rearm_only_after_the_watcher_vanishes_without_a_pause_or_stop() -> io::Result<()> {
        let home = tempfile::tempdir()?;
        let dir = home.path().join("native-runtime");
        fs::create_dir(&dir)?;
        let c = Controller {
            app: Installation::at(dir.clone()).map_err(io::Error::other)?,
            mode: Launcher::Standalone,
        };
        let report = dir.join("supervisor-status.json");
        assert_eq!(c.status()?.health, Health::Stopped);
        assert!(!c.status()?.rearm);
        fs::write(
            &report,
            br#"{"status":{"mode":"watching","watchdog":"healthy"}}"#,
        )?;
        assert!(c.status()?.rearm);
        let watcher = supervisor::singleton(&dir)?.unwrap();
        assert!(!c.status()?.rearm);
        assert_ne!(c.status()?.health, Health::Online);
        drop(watcher);
        fs::write(dir.join(PAUSED), b"pause")?;
        assert_eq!(c.status()?.health, Health::Paused);
        assert!(!c.status()?.rearm);
        fs::remove_file(dir.join(PAUSED))?;
        fs::write(dir.join(STOP), b"stop")?;
        assert!(!c.status()?.rearm);
        fs::write(&report, br#"{"status":{"mode":"stopped"}}"#)?;
        fs::remove_file(dir.join(STOP))?;
        assert!(!c.status()?.rearm);
        Ok(())
    }

    #[test]
    fn a_reopened_tray_finds_the_installed_launcher() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path();
        assert!(choose_mode(path, None).is_err());
        fs::write(path.join(STANDALONE), b"fixture")?;
        assert!(choose_mode(path, None).is_err());
        fs::write(path.join("owner-start.exe"), b"fixture")?;
        assert_eq!(choose_mode(path, None)?, Launcher::Standalone);
        fs::write(path.join("garden-owner.json"), b"fixture")?;
        assert_eq!(choose_mode(path, None)?, Launcher::Garden);
        assert_eq!(
            choose_mode(path, Some("--standalone"))?,
            Launcher::Standalone
        );
        Ok(())
    }
}
