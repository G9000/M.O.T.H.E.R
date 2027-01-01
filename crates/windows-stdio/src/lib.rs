#![cfg(windows)]
#![deny(unsafe_op_in_unsafe_fn)]

mod browser;
pub use browser::open_url;

use std::{
    ffi::OsStr,
    io,
    os::windows::{
        ffi::OsStrExt,
        io::{AsRawHandle, BorrowedHandle, FromRawHandle, OwnedHandle},
    },
    path::Path,
    ptr,
};
use windows_sys::Win32::{
    Foundation::{DUPLICATE_SAME_ACCESS, DuplicateHandle, HANDLE, WAIT_OBJECT_0, WAIT_TIMEOUT},
    System::Threading::{
        CREATE_BREAKAWAY_FROM_JOB, CREATE_NEW_CONSOLE, CREATE_NEW_PROCESS_GROUP, CreateProcessW,
        DETACHED_PROCESS, DeleteProcThreadAttributeList, EXTENDED_STARTUPINFO_PRESENT,
        GetCurrentProcess, INFINITE, InitializeProcThreadAttributeList,
        LPPROC_THREAD_ATTRIBUTE_LIST, PROC_THREAD_ATTRIBUTE_HANDLE_LIST, PROCESS_INFORMATION,
        STARTF_USESTDHANDLES, STARTUPINFOEXW, STARTUPINFOW, TerminateProcess,
        UpdateProcThreadAttribute, WaitForSingleObject,
    },
};

pub struct Child {
    process: OwnedHandle,
    id: u32,
}

impl Child {
    pub fn id(&self) -> u32 {
        self.id
    }

    pub fn try_wait(&self) -> io::Result<Option<()>> {
        self.wait_for_exit(0).map(|exited| exited.then_some(()))
    }

    pub fn kill(&self) -> io::Result<()> {
        // SAFETY: The process handle is valid and owned by this child.
        if unsafe { TerminateProcess(self.process.as_raw_handle(), 1) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    pub fn wait(&self) -> io::Result<()> {
        self.wait_for_exit(INFINITE).map(|_| ())
    }

    fn wait_for_exit(&self, timeout: u32) -> io::Result<bool> {
        // SAFETY: The process handle stays valid for the duration of the wait.
        match unsafe { WaitForSingleObject(self.process.as_raw_handle(), timeout) } {
            WAIT_OBJECT_0 => Ok(true),
            WAIT_TIMEOUT => Ok(false),
            _ => Err(io::Error::last_os_error()),
        }
    }
}

struct AttributeList(Vec<usize>);

impl AttributeList {
    fn new() -> io::Result<Self> {
        let mut size = 0;
        // SAFETY: A null list asks Windows how much storage it needs.
        unsafe { InitializeProcThreadAttributeList(ptr::null_mut(), 1, 0, &mut size) };
        if size == 0 {
            return Err(io::Error::last_os_error());
        }
        let mut storage = vec![0; size.div_ceil(size_of::<usize>())];
        // SAFETY: The allocated, aligned storage has at least the requested size.
        if unsafe {
            InitializeProcThreadAttributeList(storage.as_mut_ptr().cast(), 1, 0, &mut size)
        } == 0
        {
            return Err(io::Error::last_os_error());
        }
        Ok(Self(storage))
    }

    fn as_ptr(&mut self) -> LPPROC_THREAD_ATTRIBUTE_LIST {
        self.0.as_mut_ptr().cast()
    }
}

impl Drop for AttributeList {
    fn drop(&mut self) {
        // SAFETY: Self is constructed only after successful initialization.
        unsafe { DeleteProcThreadAttributeList(self.as_ptr()) };
    }
}

/// Start a detached process with only the three supplied standard handles.
/// The process inherits the current environment and working directory.
pub fn spawn_detached(
    program: &OsStr,
    arguments: impl IntoIterator<Item = impl AsRef<OsStr>>,
    stdio: [BorrowedHandle<'_>; 3],
) -> io::Result<Child> {
    spawn(program, arguments, stdio, None, false)
}

/// Launch a background watcher with only NUL handles, even under a piped parent.
pub fn spawn_watcher(
    program: &OsStr,
    arguments: &[&str],
    directory: &Path,
    independent: bool,
) -> io::Result<Child> {
    use std::{fs::File, os::windows::io::AsHandle};
    let input = File::open("NUL")?;
    let output = File::options().write(true).open("NUL")?;
    spawn(
        program,
        arguments,
        [input.as_handle(), output.as_handle(), output.as_handle()],
        Some(directory),
        independent,
    )
}

/// Open a console program in its own terminal window. It gets that window's input and
/// output even when this process has none.
pub fn spawn_terminal(
    program: &OsStr,
    arguments: impl IntoIterator<Item = impl AsRef<OsStr>>,
) -> io::Result<Child> {
    let (application, mut command_line) = command_line(program, arguments)?;
    let startup = STARTUPINFOW {
        cb: size_of::<STARTUPINFOW>() as u32,
        ..Default::default()
    };
    let mut process = PROCESS_INFORMATION::default();
    // SAFETY: Both strings are NUL-terminated and the command line is writable. No handles
    // are inherited, and both structures outlive the call.
    if unsafe {
        CreateProcessW(
            application.as_ptr(),
            command_line.as_mut_ptr(),
            ptr::null(),
            ptr::null(),
            0,
            CREATE_NEW_CONSOLE,
            ptr::null(),
            ptr::null(),
            &startup,
            &mut process,
        )
    } == 0
    {
        return Err(io::Error::last_os_error());
    }
    Ok(own(process))
}

fn own(process: PROCESS_INFORMATION) -> Child {
    // SAFETY: Called once after a successful CreateProcessW, which transfers both handles.
    let (process_handle, thread_handle) = unsafe {
        (
            OwnedHandle::from_raw_handle(process.hProcess),
            OwnedHandle::from_raw_handle(process.hThread),
        )
    };
    drop(thread_handle);
    Child {
        process: process_handle,
        id: process.dwProcessId,
    }
}

fn command_line(
    program: &OsStr,
    arguments: impl IntoIterator<Item = impl AsRef<OsStr>>,
) -> io::Result<(Vec<u16>, Vec<u16>)> {
    let mut line = Vec::new();
    append_arg(&mut line, program)?;
    for argument in arguments {
        line.push(b' ' as u16);
        append_arg(&mut line, argument.as_ref())?;
    }
    line.push(0);
    Ok((program.encode_wide().chain([0]).collect(), line))
}

fn spawn(
    program: &OsStr,
    arguments: impl IntoIterator<Item = impl AsRef<OsStr>>,
    stdio: [BorrowedHandle<'_>; 3],
    directory: Option<&Path>,
    independent: bool,
) -> io::Result<Child> {
    let directory = directory.map(|p| p.as_os_str().encode_wide().chain([0]).collect::<Vec<_>>());
    let mut flags = DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP | EXTENDED_STARTUPINFO_PRESENT;
    if independent {
        flags |= CREATE_BREAKAWAY_FROM_JOB;
    }
    let (application, mut command_line) = command_line(program, arguments)?;

    let stdio = [
        inheritable_copy(stdio[0])?,
        inheritable_copy(stdio[1])?,
        inheritable_copy(stdio[2])?,
    ];
    let handles = stdio.each_ref().map(AsRawHandle::as_raw_handle);
    let mut attributes = AttributeList::new()?;
    // SAFETY: The list is initialized, and the handle array remains live until after the list.
    if unsafe {
        UpdateProcThreadAttribute(
            attributes.as_ptr(),
            0,
            PROC_THREAD_ATTRIBUTE_HANDLE_LIST as usize,
            handles.as_ptr().cast(),
            size_of_val(&handles),
            ptr::null_mut(),
            ptr::null(),
        )
    } == 0
    {
        return Err(io::Error::last_os_error());
    }

    let mut startup = STARTUPINFOEXW::default();
    startup.StartupInfo.cb = size_of::<STARTUPINFOEXW>() as u32;
    startup.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
    [
        startup.StartupInfo.hStdInput,
        startup.StartupInfo.hStdOutput,
        startup.StartupInfo.hStdError,
    ] = handles;
    startup.lpAttributeList = attributes.as_ptr();
    let mut process = PROCESS_INFORMATION::default();
    // SAFETY: The command line is writable and NUL-terminated. Startup carries an
    // initialized list and open inheritable handles. PROCESS_INFORMATION is writable.
    if unsafe {
        CreateProcessW(
            application.as_ptr(),
            command_line.as_mut_ptr(),
            ptr::null(),
            ptr::null(),
            1,
            flags,
            ptr::null(),
            directory.as_ref().map_or(ptr::null(), |dir| dir.as_ptr()),
            &startup.StartupInfo,
            &mut process,
        )
    } == 0
    {
        return Err(io::Error::last_os_error());
    }
    Ok(own(process))
}

fn inheritable_copy(handle: BorrowedHandle<'_>) -> io::Result<OwnedHandle> {
    let mut copy: HANDLE = ptr::null_mut();
    // SAFETY: The pseudo handle refers to this process. The input is borrowed
    // and the output pointer is valid. Successful duplication transfers ownership.
    unsafe {
        let process = GetCurrentProcess();
        if DuplicateHandle(
            process,
            handle.as_raw_handle(),
            process,
            &mut copy,
            0,
            1,
            DUPLICATE_SAME_ACCESS,
        ) == 0
        {
            return Err(io::Error::last_os_error());
        }
        Ok(OwnedHandle::from_raw_handle(copy))
    }
}

fn append_arg(line: &mut Vec<u16>, argument: &OsStr) -> io::Result<()> {
    const QUOTE: u16 = b'"' as u16;
    const SLASH: u16 = b'\\' as u16;
    line.push(QUOTE);
    let mut slashes = 0;
    for unit in argument.encode_wide() {
        match unit {
            0 => {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "NUL in argument",
                ));
            }
            SLASH => slashes += 1,
            _ => {
                let count = if unit == QUOTE {
                    2 * slashes + 1
                } else {
                    slashes
                };
                line.extend(std::iter::repeat_n(SLASH, count));
                line.push(unit);
                slashes = 0;
            }
        }
    }
    line.extend(std::iter::repeat_n(SLASH, 2 * slashes));
    line.push(QUOTE);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "Briefly opens a terminal window"]
    fn a_new_terminal_has_its_own_input_and_output() {
        let report = std::env::temp_dir().join(format!("mother-console-{}", std::process::id()));
        let system = std::env::var_os("SystemRoot").unwrap();
        let shell = Path::new(&system).join("System32/WindowsPowerShell/v1.0/powershell.exe");
        let script = format!(
            "\"$([Console]::IsInputRedirected) $([Console]::IsOutputRedirected)\" | Out-File -Encoding ascii '{}'",
            report.display()
        );
        let child = spawn_terminal(shell.as_os_str(), ["-NoProfile", "-Command", &script]).unwrap();
        child.wait().unwrap();
        let seen = std::fs::read_to_string(&report).unwrap();
        std::fs::remove_file(&report).unwrap();
        assert_eq!(seen.trim(), "False False");
    }
}
