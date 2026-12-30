//! Open a web page through the Windows shell and report whether the shell accepted it.
use std::{ffi::OsStr, io, os::windows::ffi::OsStrExt, ptr, sync::mpsc, thread, time::Duration};
use windows_sys::{
    Win32::{
        System::Com::{
            COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx, CoUninitialize,
        },
        UI::{
            Shell::{SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC, SHELLEXECUTEINFOW, ShellExecuteExW},
            WindowsAndMessaging::SW_SHOWNORMAL,
        },
    },
    core::w,
};

const TIMEOUT: Duration = Duration::from_secs(15);

fn is_web_page(url: &str) -> bool {
    (url.starts_with("http://127.0.0.1:") || url.starts_with("https://"))
        && url.bytes().all(|b| b.is_ascii_graphic() && b != b'"')
}

fn shell_open(target: &OsStr) -> io::Result<()> {
    let target: Vec<u16> = target.encode_wide().chain([0]).collect();
    let mut request = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
        lpVerb: w!("open"),
        lpFile: target.as_ptr(),
        nShow: SW_SHOWNORMAL,
        ..Default::default()
    };
    // SAFETY: COM is balanced on this thread, and the terminated target outlives the request.
    unsafe {
        let com = CoInitializeEx(
            ptr::null(),
            (COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) as u32,
        );
        let result = if ShellExecuteExW(&mut request) == 0 {
            Err(io::Error::last_os_error())
        } else {
            Ok(())
        };
        if com >= 0 {
            CoUninitialize();
        }
        result
    }
}

/// Open a loopback or HTTPS page in the default browser.
///
/// # Errors
/// Refuses anything else, and reports a shell that rejects or does not answer the request.
pub fn open_url(url: &str) -> io::Result<()> {
    if !is_web_page(url) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let url = url.to_owned();
    let (sender, receiver) = mpsc::channel();
    thread::Builder::new().spawn(move || sender.send(shell_open(OsStr::new(&url))))?;
    receiver
        .recv_timeout(TIMEOUT)
        .map_err(|_| io::Error::from(io::ErrorKind::TimedOut))?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_web_pages_reach_the_shell() {
        for page in ["http://127.0.0.1:62900/#abc", "https://github.com/a/b?c=d"] {
            assert!(is_web_page(page), "{page}");
        }
        for other in [
            "",
            "calc.exe",
            "C:\\tools\\run.exe",
            "file:///C:/x",
            "http://example.com/",
            "https://example.com/a b",
            "https://example.com/\"x",
            "https://example.com/\0",
        ] {
            assert_eq!(
                open_url(other).unwrap_err().kind(),
                io::ErrorKind::InvalidInput,
                "{other:?}"
            );
        }
    }

    #[test]
    fn a_failed_shell_request_is_reported() {
        let missing = std::env::temp_dir()
            .join("mother-missing-directory")
            .join("missing.txt");
        assert!(shell_open(missing.as_os_str()).is_err());
    }
}
