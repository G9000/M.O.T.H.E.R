//! The notification menu and its two confirmations. All dialogs are owned by the tray window.
use super::{
    Action, Health, Launcher, Status,
    github::{Relation, Release},
};
use std::{ffi::OsString, io, os::windows::ffi::OsStringExt, path::PathBuf, ptr};
use windows_sys::{
    Win32::{
        Foundation::{HWND, POINT},
        UI::{Controls::Dialogs as dialog, WindowsAndMessaging as win},
    },
    core::w,
};

const OPEN: usize = 1;
const PAUSE: usize = 2;
const RESUME: usize = 3;
const UPDATE: usize = 4;
const QUIT: usize = 5;
const CHECK: usize = 6;
const REVIEW: usize = 7;

pub(super) enum Choice {
    Exit,
    Run(Action),
    Dismiss,
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

fn message(hwnd: HWND, body: &str, style: win::MESSAGEBOX_STYLE) -> i32 {
    let body = wide(body);
    // SAFETY: both strings are NUL terminated for the duration of the modal dialog.
    unsafe { win::MessageBoxW(hwnd, body.as_ptr(), w!("M.O.T.H.E.R"), style) }
}

pub(super) fn info(hwnd: HWND, body: &str) {
    message(hwnd, body, win::MB_OK | win::MB_ICONINFORMATION);
}

pub(super) fn error(hwnd: HWND, body: &str) {
    message(hwnd, body, win::MB_OK | win::MB_ICONERROR);
}

fn confirm(hwnd: HWND, body: &str) -> bool {
    message(
        hwnd,
        body,
        win::MB_YESNO | win::MB_ICONWARNING | win::MB_DEFBUTTON2,
    ) == win::IDYES
}

/// Ask before downloading or running anything from a published release.
pub(super) fn accept(hwnd: HWND, release: &Release, relation: Relation) -> bool {
    let summary = match relation {
        Relation::Newer(1) => "It is 1 change ahead of your installed build.".to_owned(),
        Relation::Newer(commits) => {
            format!("It is {commits} changes ahead of your installed build.")
        }
        _ => "Your installed build could not be matched to GitHub. Any local changes in it will be replaced.".to_owned(),
    };
    confirm(
        hwnd,
        &format!(
            "Install {} from GitHub?\n\n{summary}\nCommit {}\n\nM.O.T.H.E.R will download it from G9000/M.O.T.H.E.R and check each file against GitHub's SHA-256. The programs are not signed by a Windows publisher. The Garden will briefly go offline. The previous build will be kept for rollback.",
            release.tag,
            &release.revision[..7]
        ),
    )
}

fn select_build(hwnd: HWND, mode: Launcher) -> io::Result<Choice> {
    let mut path = vec![0u16; 32768];
    let mut picker = dialog::OPENFILENAMEW {
        lStructSize: size_of::<dialog::OPENFILENAMEW>() as u32,
        hwndOwner: hwnd,
        lpstrFilter: w!("M.O.T.H.E.R release (mother.exe)\0mother.exe\0"),
        lpstrTitle: w!("Choose mother.exe from a trusted local Windows release build"),
        lpstrFile: path.as_mut_ptr(),
        nMaxFile: path.len() as u32,
        Flags: dialog::OFN_FILEMUSTEXIST
            | dialog::OFN_PATHMUSTEXIST
            | dialog::OFN_NOCHANGEDIR
            | dialog::OFN_DONTADDTORECENT,
        ..Default::default()
    };
    // SAFETY: the fixed-size buffer and double-NUL filter outlive the synchronous dialog.
    if unsafe { dialog::GetOpenFileNameW(&mut picker) } == 0 {
        // SAFETY: no inputs, returns the last common dialog error on this thread.
        return if unsafe { dialog::CommDlgExtendedError() } == 0 {
            Ok(Choice::Dismiss)
        } else {
            Err(io::Error::other("Windows could not open the build picker."))
        };
    }
    let len = path
        .iter()
        .position(|ch| *ch == 0)
        .ok_or(io::ErrorKind::InvalidData)?;
    let file = PathBuf::from(OsString::from_wide(&path[..len]));
    let folder = super::update::validate_source(&file)?;
    let names = super::update::components(mode).join(", ");
    let prompt = format!(
        "Install this local build?\n\n{}\n\nWindows will run these programs from that build:\n{names}\n\nOnly continue if you trust the entire folder. M.O.T.H.E.R does not verify the publisher. The Garden will briefly go offline. The previous build will be kept for rollback.",
        folder.display()
    );
    Ok(if confirm(hwnd, &prompt) {
        Choice::Run(Action::Update(file))
    } else {
        Choice::Dismiss
    })
}

struct Menu(win::HMENU);

impl Menu {
    fn add(&self, text: &str, id: usize, enabled: bool) -> io::Result<()> {
        let flags = if text.is_empty() {
            win::MF_SEPARATOR
        } else if enabled {
            win::MF_STRING
        } else {
            win::MF_GRAYED
        };
        let label = wide(text);
        // SAFETY: this menu remains live and Windows copies the terminated text.
        if unsafe { win::AppendMenuW(self.0, flags, id, label.as_ptr()) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    fn select(&self, hwnd: HWND) -> usize {
        let mut point = POINT::default();
        // SAFETY: the live menu belongs to this thread and uses no submenus or owner-drawn data.
        unsafe {
            win::GetCursorPos(&mut point);
            win::SetForegroundWindow(hwnd);
            let choice = win::TrackPopupMenu(
                self.0,
                win::TPM_RETURNCMD
                    | win::TPM_NONOTIFY
                    | win::TPM_RIGHTBUTTON
                    | win::TPM_BOTTOMALIGN
                    | win::TPM_CENTERALIGN,
                point.x,
                point.y,
                0,
                hwnd,
                ptr::null(),
            );
            win::PostMessageW(hwnd, win::WM_NULL, 0, 0);
            choice as usize
        }
    }
}

impl Drop for Menu {
    fn drop(&mut self) {
        // SAFETY: the popup is owned by this value, never attached to a window.
        unsafe { win::DestroyMenu(self.0) };
    }
}

fn build(status: Status, busy: Option<&str>) -> io::Result<Menu> {
    // SAFETY: creates a new thread-owned menu with no parameters.
    let raw = unsafe { win::CreatePopupMenu() };
    if raw.is_null() {
        return Err(io::Error::last_os_error());
    }
    let menu = Menu(raw);
    let health = status.health;
    let idle = busy.is_none();
    let label = busy.unwrap_or(health.label());
    menu.add(&format!("M.O.T.H.E.R    ·    {label}"), 0, false)?;
    if let Some(tunnel) = status.tunnel {
        menu.add(tunnel, 0, false)?;
    }
    menu.add("", 0, false)?;
    let running = matches!(
        health,
        Health::Online | Health::Maintenance | Health::RecoveryOff
    );
    menu.add("Open &Garden", OPEN, idle && running)?;
    menu.add("Review &memories", REVIEW, idle && running)?;
    if running {
        // SAFETY: OPEN was added above to this live menu.
        unsafe { win::SetMenuDefaultItem(raw, OPEN as u32, 0) };
    }
    match health {
        Health::Online => menu.add("&Pause M.O.T.H.E.R…", PAUSE, idle)?,
        Health::Stopped => menu.add("&Start M.O.T.H.E.R", RESUME, idle)?,
        Health::Paused => menu.add("&Resume M.O.T.H.E.R", RESUME, idle)?,
        Health::Maintenance | Health::RecoveryOff => menu.add("&Resume recovery", RESUME, idle)?,
        Health::Starting | Health::Stalled => menu.add("&Pause M.O.T.H.E.R…", PAUSE, false)?,
    }
    let ready = idle && health == Health::Online;
    menu.add("Check for &updates…", CHECK, ready)?;
    menu.add("Install local &build…", UPDATE, ready)?;
    menu.add("", 0, false)?;
    menu.add("E&xit tray", QUIT, idle)?;
    Ok(menu)
}

pub(super) fn show(
    hwnd: HWND,
    mode: Launcher,
    status: Status,
    busy: Option<&str>,
) -> io::Result<Choice> {
    let menu = build(status, busy)?;
    Ok(match menu.select(hwnd) {
        OPEN => Choice::Run(Action::Open),
        REVIEW => Choice::Run(Action::Review),
        PAUSE
            if confirm(
                hwnd,
                "Pause M.O.T.H.E.R?\n\nThe Garden will finish active requests and stop. All apps will lose access until you resume, even after sign-in. The tray will stay available.",
            ) =>
        {
            Choice::Run(Action::Pause)
        }
        RESUME => Choice::Run(Action::Resume),
        CHECK => Choice::Run(Action::Check),
        UPDATE => return select_build(hwnd, mode),
        QUIT => Choice::Exit,
        _ => Choice::Dismiss,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn enabled(menu: &Menu, command: usize) -> bool {
        // SAFETY: the menu remains owned by this thread and the query never invokes the command.
        let flags = unsafe { win::GetMenuState(menu.0, command as u32, win::MF_BYCOMMAND) };
        flags != u32::MAX && flags & (win::MF_GRAYED | win::MF_DISABLED) == 0
    }

    #[test]
    fn native_menu_offers_only_actions_valid_for_the_current_owner() -> io::Result<()> {
        let commands = [OPEN, REVIEW, PAUSE, RESUME, CHECK, UPDATE, QUIT];
        for (health, expected) in [
            (Health::Online, [true, true, true, false, true, true, true]),
            (
                Health::Maintenance,
                [true, true, false, true, false, false, true],
            ),
            (
                Health::RecoveryOff,
                [true, true, false, true, false, false, true],
            ),
            (
                Health::Paused,
                [false, false, false, true, false, false, true],
            ),
            (
                Health::Stopped,
                [false, false, false, true, false, false, true],
            ),
            (
                Health::Starting,
                [false, false, false, false, false, false, true],
            ),
            (
                Health::Stalled,
                [false, false, false, false, false, false, true],
            ),
        ] {
            let status = Status {
                health,
                tunnel: Some("ChatGPT · connected"),
                rearm: false,
            };
            let menu = build(status, None)?;
            assert_eq!(
                commands.map(|id| enabled(&menu, id)),
                expected,
                "{health:?}"
            );
            let busy = build(status, Some("Installing update…"))?;
            assert!(!commands.iter().any(|&id| enabled(&busy, id)));
        }
        Ok(())
    }
}
