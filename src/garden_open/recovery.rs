//! Recovery for owners started by the standard Windows Garden launcher.
use super::{lock_launch, start_owner, startup};
use mother::{
    config::{check_private_output, data_directory, read_json},
    error::{Error, Result},
    garden::migrate::check_destination,
    service::{LocalService, ServiceInfo},
};
use serde::{Deserialize, Serialize};
use std::{
    fs, io,
    path::{Path, PathBuf},
};

const LAUNCH: &str = "garden-owner.json";

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Launch {
    service_id: String,
    recall_profiles: Option<PathBuf>,
}

fn binding(dir: &Path) -> Result<Launch> {
    let path = dir.join(LAUNCH);
    check_private_output(&path)?;
    let launch: Launch = serde_json::from_value(read_json(&path, 16_384)?)?;
    if launch.service_id.is_empty()
        || launch
            .recall_profiles
            .as_ref()
            .is_some_and(|p| !p.is_absolute())
    {
        return Err(Error::domain(
            "CONFIGURATION",
            "Invalid Garden recovery settings.",
        ));
    }
    Ok(launch)
}

fn remember(dir: &Path, info: ServiceInfo, pid: u32, profiles: Option<&Path>) -> Result<()> {
    let state = Launch {
        service_id: info.service_id,
        recall_profiles: profiles.map(std::path::absolute).transpose()?,
    };
    let path = dir.join(LAUNCH);
    let owner = dir.join("owner.pid");
    check_private_output(&path)?;
    check_private_output(&owner)?;
    let file = tempfile::NamedTempFile::new_in(dir)?;
    serde_json::to_writer(file.as_file(), &state)?;
    file.as_file().sync_all()?;
    file.persist(path).map_err(|e| e.error)?;
    fs::write(owner, pid.to_string())?;
    Ok(())
}

fn active(dir: &Path) -> Result<ServiceInfo> {
    LocalService::running_info(&dir.join("service.json"))?.ok_or_else(|| {
        Error::domain(
            "STORE_UNAVAILABLE",
            "The new Garden owner is no longer responding.",
        )
    })
}

pub(super) fn attach(dir: &Path, pid: Option<u32>, profiles: Option<&Path>, opt_out: bool) {
    if let Err(error) = enable(dir, pid, profiles, opt_out) {
        eprintln!("Garden opened, but automatic recovery could not start. {error}");
    }
}

fn enable(dir: &Path, pid: Option<u32>, profiles: Option<&Path>, opt_out: bool) -> Result<()> {
    if let Some(pid) = pid {
        remember(dir, active(dir)?, pid, profiles)?;
    } else if !dir.join(LAUNCH).try_exists()? || binding(dir)?.service_id != active(dir)?.service_id
    {
        // A foreground owner or another service manager retains its own lifetime.
        return Ok(());
    }
    if let Err(error) = startup::first_open(dir, opt_out) {
        eprintln!("Could not configure Windows sign-in. {error}");
    }
    if !dir.join("supervisor.paused").try_exists()? {
        mother_supervisor::garden(dir, "start", restart)?;
    }
    Ok(())
}

fn restart(dir: &Path) -> io::Result<()> {
    recover(dir).map_err(io::Error::other)
}

fn recover(dir: &Path) -> Result<()> {
    let home = dir
        .parent()
        .ok_or_else(|| Error::domain("CONFIGURATION", "Missing Garden home."))?;
    let db = home.join("garden.redb");
    let endpoint = dir.join("service.json");
    let _lock = lock_launch(&db.with_added_extension("garden-launch.lock"))?;
    if !db.is_file()
        || dir.join("supervisor.paused").try_exists()?
        || dir.join("supervisor.stop").try_exists()?
    {
        return Ok(());
    }
    check_destination(&db)?;
    let launch = binding(dir)?;
    if LocalService::running_info(&endpoint)?.is_some() {
        return Ok(());
    }
    if endpoint.try_exists()? {
        let prior: ServiceInfo = serde_json::from_value(read_json(&endpoint, 16_384)?)?;
        if prior.service_id != launch.service_id {
            return Err(Error::domain(
                "WORKSPACE_MISMATCH",
                "The owner changed outside Garden recovery.",
            ));
        }
    }
    let profiles = launch.recall_profiles.as_deref();
    let (_, pid) = start_owner(&db, &endpoint, profiles, true, true)?;
    if let Some(pid) = pid {
        remember(dir, active(dir)?, pid, profiles)?;
    }
    Ok(())
}

pub(crate) fn startup(action: startup::Action) -> Result<()> {
    let home = data_directory()?;
    let dir = home.join("native-runtime");
    if action == startup::Action::Status {
        return startup::control(&dir, action);
    }
    let _lock = lock_launch(&home.join("garden.redb.garden-launch.lock"))?;
    if action == startup::Action::Enable {
        binding(&dir)?;
    }
    startup::control(&dir, action)
}

pub(crate) fn control(action: &str) -> Result<()> {
    let dir = data_directory()?.join("native-runtime");
    check_private_output(&dir.join("supervisor.lock"))?;
    if action == "sign-in" {
        if dir.join("supervisor.paused").try_exists()? {
            mother_supervisor::garden(&dir, "tray", restart)?;
        } else {
            binding(&dir)?;
            mother_supervisor::garden(&dir, "start", restart)?;
        }
        return Ok(());
    }
    if action == "run" {
        binding(&dir)?;
    }
    let result = mother_supervisor::garden(&dir, action, restart)?;
    if !result.is_null() {
        println!("{result}");
    }
    Ok(())
}
