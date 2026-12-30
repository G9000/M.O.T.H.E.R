//! Install a Windows build that the owner selected and confirmed, with automatic rollback.
use super::{Controller, Health, Launcher, PAUSED, STANDALONE, TRAY};
use crate::{runtime, supervisor};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::{self, Error},
    os::windows::fs::OpenOptionsExt,
    path::{Component, Path, PathBuf, Prefix},
};
use windows_sys::Win32::Storage::FileSystem::FILE_SHARE_READ;

pub(super) const CORE: &str = "mother.exe";
const STARTER: &str = "owner-start.exe";

fn hash(file: &Path) -> io::Result<[u8; 32]> {
    let mut digest = Sha256::new();
    io::copy(&mut File::open(file)?, &mut digest)?;
    Ok(digest.finalize().into())
}

pub(super) fn validate_source(file: &Path) -> io::Result<&Path> {
    let drive = matches!(file.components().next(), Some(Component::Prefix(p)) if matches!(p.kind(), Prefix::Disk(_)));
    if !drive || !file.is_absolute() || file.file_name() != Some(CORE.as_ref()) {
        return Err(Error::other(
            "Choose mother.exe from a local Windows release build.",
        ));
    }
    file.parent()
        .ok_or_else(|| Error::other("Missing release directory."))
}

pub(super) fn components(mode: Launcher) -> &'static [&'static str] {
    match mode {
        Launcher::Standalone => &[CORE, STARTER, STANDALONE, TRAY],
        Launcher::Garden => &[CORE, TRAY],
    }
}

/// The commit recorded in the installed owner, if that build reports one.
pub(super) fn revision(c: &Controller) -> Option<String> {
    let mut command = c.app.command(&c.app.mother());
    let (exit, reply) = runtime::query_status(command.arg("--tray-component"), None).ok()?;
    let revision = reply["revision"].as_str()?;
    exit.success().then(|| revision.to_owned())
}

struct Replacement {
    installed: PathBuf,
    incoming: PathBuf,
    backup: PathBuf,
    expected: [u8; 32],
}

impl Replacement {
    fn stage(c: &Controller, source: &Path, slot: &Path, name: &str) -> io::Result<Option<Self>> {
        let src = source.join(name);
        if !fs::symlink_metadata(&src).is_ok_and(|m| m.is_file()) {
            return Err(Error::other(format!(
                "The release folder needs a regular {name} file."
            )));
        }
        let installed = if name == CORE {
            c.app.mother()
        } else {
            c.app.dir.join(name)
        };
        if !fs::symlink_metadata(&installed)?.is_file() {
            return Err(Error::other(
                "The installed executable is not a regular file.",
            ));
        }
        let mut file = File::options()
            .read(true)
            .share_mode(FILE_SHARE_READ)
            .open(&src)?;
        let size = file.metadata()?.len();
        if size == 0 || size > 512 * 1024 * 1024 {
            return Err(Error::other("Unexpected Windows executable size."));
        }
        let expected = hash(&src)?;
        if hash(&installed)? == expected {
            return Ok(None);
        }
        let incoming = slot.join("incoming").join(name);
        let mut copy = File::create_new(&incoming)?;
        if io::copy(&mut file, &mut copy)? != size {
            return Err(Error::other("Could not stage the full executable."));
        }
        copy.sync_all()?;
        drop(copy);
        let (exit, reply) =
            runtime::query_status(c.app.command(&incoming).arg("--tray-component"), None).map_err(
                |_| {
                    Error::other(format!(
                        "Could not identify {name}. Select a tray-compatible build."
                    ))
                },
            )?;
        if !exit.success()
            || reply["component"] != name
            || reply["format"] != 1
            || hash(&incoming)? != expected
        {
            return Err(Error::other(format!(
                "The selected {name} did not pass verification."
            )));
        }
        Ok(Some(Self {
            installed,
            incoming,
            backup: slot.join(name),
            expected,
        }))
    }

    fn replace(&self) -> io::Result<()> {
        fs::rename(&self.installed, &self.backup)?;
        fs::rename(&self.incoming, &self.installed)?;
        if hash(&self.installed)? != self.expected {
            return Err(Error::other(
                "Executable verification failed after replacement.",
            ));
        }
        Ok(())
    }

    fn restore(&self) -> io::Result<()> {
        if self.backup.try_exists()? {
            if self.installed.try_exists()? {
                fs::rename(&self.installed, &self.incoming)?;
            }
            fs::rename(&self.backup, &self.installed)?;
        }
        Ok(())
    }
}

#[derive(PartialEq, Eq, serde::Deserialize)]
struct Workspace {
    #[serde(rename = "workspaceId")]
    id: String,
    generation: String,
}

fn workspace(c: &Controller) -> io::Result<Workspace> {
    let data = runtime::small(&c.app.dir.join("service.json"))?;
    let info: Workspace = serde_json::from_slice(&data)?;
    if info.id.is_empty() || info.generation.is_empty() {
        return Err(Error::other("Missing Garden identity."));
    }
    Ok(info)
}

fn online(c: &Controller, original: &Workspace) -> io::Result<()> {
    c.command("resume")?;
    c.wait_online()?;
    if &workspace(c)? != original {
        return Err(Error::other("Garden workspace or generation changed."));
    }
    Ok(())
}

fn stopped(c: &Controller) -> io::Result<File> {
    if !c.app.dir.join(PAUSED).is_file() || c.app.owner().detail == "ready" {
        return Err(Error::other(
            "The owner did not finish closing. No files will be replaced.",
        ));
    }
    supervisor::control(&c.app, "stop")?;
    let home = c.app.dir.parent().ok_or(io::ErrorKind::InvalidInput)?;
    let lease = File::options()
        .read(true)
        .write(true)
        .open(home.join("garden.redb.service-owner.lock"))?;
    lease
        .try_lock()
        .map_err(|_| Error::other("Another Garden owner is active."))?;
    Ok(lease)
}

fn recover(c: &Controller, files: &[Replacement], original: &Workspace) -> io::Result<()> {
    // Keep the old watcher code in this process available even if its replacement won't launch.
    supervisor::control(&c.app, "pause")?;
    // A crashed replacement can leave a stale descriptor. The owner lease below is authoritative.
    if c.app.owner().detail == "ready" {
        c.command("pause-owner")?;
    }
    let lease = stopped(c)?;
    for file in files.iter().rev() {
        file.restore()?;
    }
    drop(lease);
    online(c, original)
}

pub(super) fn install(c: &Controller, selected: &Path) -> io::Result<Option<PathBuf>> {
    let source = validate_source(selected)?;
    let home = c.app.dir.parent().ok_or(io::ErrorKind::InvalidInput)?;
    let slot = tempfile::Builder::new()
        .prefix("rollback-tray-")
        .tempdir_in(home)?;
    fs::create_dir(slot.path().join("incoming"))?;
    let mut files = Vec::new();
    for name in components(c.mode) {
        if let Some(file) = Replacement::stage(c, source, slot.path(), name)? {
            files.push(file);
        }
    }
    if files.is_empty() {
        return Ok(None);
    }
    if c.status()?.health != Health::Online {
        return Err(Error::other(
            "Resume M.O.T.H.E.R and wait for healthy progress before updating.",
        ));
    }
    let original = workspace(c)?;
    c.command("pause-owner")?;
    // Retain the private directory even on a failed swap. It never holds a copy of the store.
    let backup = slot.keep();
    let changed = (|| {
        let lease = stopped(c)?;
        for file in &files {
            file.replace()?;
        }
        drop(lease);
        online(c, &original)
    })();
    if let Err(error) = changed {
        return Err(match recover(c, &files, &original) {
            Ok(()) => Error::other(format!(
                "Update failed. The previous build is running again.\n\n{error}"
            )),
            Err(why) => Error::other(format!(
                "Update failed and full recovery could not be verified. Check the private backup at {}.\n\n{error}\n{why}",
                backup.display()
            )),
        });
    }
    Ok(Some(backup))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_select_a_local_core_executable() {
        for path in [
            r"\\server\build\mother.exe",
            "mother.exe",
            r"C:mother.exe",
            r"C:\build\other.exe",
        ] {
            assert!(validate_source(Path::new(path)).is_err());
        }
        assert_eq!(
            validate_source(Path::new(r"C:\some folder\mother.exe")).unwrap(),
            Path::new(r"C:\some folder")
        );
    }

    #[test]
    fn a_partial_swap_restores_both_complete_and_interrupted_replacements() -> io::Result<()> {
        let temp = tempfile::tempdir()?;
        let file = |name: &str| Replacement {
            installed: temp.path().join(name),
            backup: temp.path().join(format!("{name}.backup")),
            incoming: temp.path().join(format!("{name}.incoming")),
            expected: Sha256::digest(b"updated").into(),
        };
        let files = [file(CORE), file(TRAY)];
        for f in &files {
            fs::write(&f.installed, b"previous")?;
        }
        fs::write(&files[0].incoming, b"updated")?;
        files[0].replace()?;
        assert!(files[1].replace().is_err());
        for f in files.iter().rev() {
            f.restore()?;
            assert_eq!(fs::read(&f.installed)?, b"previous");
        }
        assert_eq!(fs::read(&files[0].incoming)?, b"updated");
        Ok(())
    }
}
