//! Current-user sign-in for the installed Windows Garden.
use mother::{
    config::{check_private_output, create_private_file},
    error::{Error, Result},
};
use std::{env, io, path::Path};
use winreg::{
    RegKey,
    enums::{HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_SZ},
    types::FromRegValue,
};

#[cfg(test)]
mod tests;

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const NAME: &str = "MotherNativeGarden";
const CONFIGURED: &str = "startup.configured";

#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum Action {
    Status,
    Enable,
    Disable,
}

trait Run {
    fn entries(&self) -> io::Result<Vec<(String, String)>>;
    fn change(&mut self, name: &str, value: Option<&str>) -> io::Result<()>;
}

struct CurrentUser;

impl Run for CurrentUser {
    fn entries(&self) -> io::Result<Vec<(String, String)>> {
        let key =
            match RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags(RUN, KEY_QUERY_VALUE) {
                Ok(key) => key,
                Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
                Err(e) => return Err(e),
            };
        let mut matches = Vec::new();
        for entry in key.enum_values() {
            let (name, data) = entry?;
            if name.eq_ignore_ascii_case(NAME) || name.starts_with("MotherNativeGarden-") {
                let value = if data.vtype == REG_SZ {
                    String::from_reg_value(&data)?
                } else {
                    String::new()
                };
                matches.push((name, value));
            }
        }
        Ok(matches)
    }

    fn change(&mut self, name: &str, value: Option<&str>) -> io::Result<()> {
        let root = RegKey::predef(HKEY_CURRENT_USER);
        if let Some(value) = value {
            let (key, _) = root.create_subkey_with_flags(RUN, KEY_SET_VALUE)?;
            key.set_value(name, &value)
        } else {
            root.open_subkey_with_flags(RUN, KEY_SET_VALUE)?
                .delete_value(name)
        }
    }
}

struct Install {
    command: String,
    legacy: String,
}

impl Install {
    fn from_paths(dir: &Path, exe: &Path, local: &Path) -> Result<Option<Self>> {
        let home = local.join("MOTHER");
        let installed = home.join("bin").join("mother.exe");
        if !dir
            .as_os_str()
            .eq_ignore_ascii_case(home.join("native-runtime").as_os_str())
            || !exe.as_os_str().eq_ignore_ascii_case(installed.as_os_str())
        {
            return Ok(None);
        }
        let command = format!(r#""{}" garden recovery sign-in"#, installed.display());
        if installed.to_str().is_none() || command.encode_utf16().count() > 260 {
            return Err(Error::domain(
                "CONFIGURATION",
                "The installation path cannot be registered for Windows sign-in.",
            ));
        }
        let legacy = format!(r#""{}" start"#, dir.join("mother-supervisor.exe").display());
        Ok(Some(Self { command, legacy }))
    }

    fn here(dir: &Path) -> Result<Option<Self>> {
        let Some(local) = env::var_os("LOCALAPPDATA") else {
            return Ok(None);
        };
        let exe = env::current_exe()?;
        let installed = Self::from_paths(dir, &exe, Path::new(&local))?;
        if installed.is_some() {
            check_private_output(&exe)?;
            check_private_output(&dir.join(CONFIGURED))?;
        }
        Ok(installed)
    }

    fn owned(&self, run: &impl Run) -> Result<Vec<String>> {
        let mut owned = Vec::new();
        for (name, value) in run.entries()? {
            if name.eq_ignore_ascii_case(NAME) {
                if !value.eq_ignore_ascii_case(&self.command) {
                    return Err(Error::domain(
                        "CONFIGURATION",
                        "The Windows startup name is in use by a different command. It was left unchanged.",
                    ));
                }
                owned.push(name);
            } else if name.starts_with("MotherNativeGarden-")
                && value.eq_ignore_ascii_case(&self.legacy)
            {
                owned.push(name);
            }
        }
        Ok(owned)
    }

    fn apply(&self, action: Action, run: &mut impl Run) -> Result<bool> {
        let owned = self.owned(run)?;
        match action {
            Action::Enable if owned.is_empty() => run.change(NAME, Some(&self.command))?,
            Action::Disable if !owned.is_empty() => {
                for name in owned {
                    run.change(&name, None)?;
                }
            }
            _ => return Ok(!owned.is_empty()),
        }
        let enabled = !self.owned(run)?.is_empty();
        if enabled != (action == Action::Enable) {
            return Err(Error::domain(
                "CONFIGURATION",
                "Windows did not confirm the requested sign-in setting.",
            ));
        }
        Ok(enabled)
    }

    fn first_open(&self, dir: &Path, opt_out: bool, run: &mut impl Run) -> Result<()> {
        if !opt_out && dir.join(CONFIGURED).try_exists()? {
            return Ok(());
        }
        let action = if opt_out {
            Action::Disable
        } else {
            Action::Enable
        };
        self.configure(dir, action, run)?;
        Ok(())
    }

    fn configure(&self, dir: &Path, action: Action, run: &mut impl Run) -> Result<bool> {
        // Persist a refusal even if Windows currently blocks registry access.
        if action == Action::Disable {
            mark_configured(dir)?;
        }
        let enabled = self.apply(action, run)?;
        if action == Action::Enable {
            mark_configured(dir)?;
        }
        Ok(enabled)
    }
}

fn mark_configured(dir: &Path) -> Result<()> {
    let path = dir.join(CONFIGURED);
    if !path.try_exists()? {
        create_private_file(&path)?;
    }
    Ok(())
}

pub(super) fn first_open(dir: &Path, opt_out: bool) -> Result<()> {
    if let Some(install) = Install::here(dir)? {
        install.first_open(dir, opt_out, &mut CurrentUser)?;
    }
    Ok(())
}

pub(super) fn control(dir: &Path, action: Action) -> Result<()> {
    let app = Install::here(dir)?.ok_or_else(|| {
        Error::domain(
            "CONFIGURATION",
            "Use the installed %LOCALAPPDATA%\\MOTHER\\bin\\mother.exe to manage sign-in.",
        )
    })?;
    let enabled = app.configure(dir, action, &mut CurrentUser)?;
    println!("{}", serde_json::json!({"registered":enabled}));
    Ok(())
}
