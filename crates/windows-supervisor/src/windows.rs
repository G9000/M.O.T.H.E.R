use crate::policy::Pulse;
use std::ffi::{OsStr, OsString};
use std::fs::{File, OpenOptions};
use std::io::{self, Read};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::Path;
use std::{mem, ptr, slice};
use windows_sys::Win32::Foundation::{
    ERROR_FILE_NOT_FOUND, ERROR_INVALID_PARAMETER, HANDLE_FLAG_INHERIT, INVALID_HANDLE_VALUE,
    LocalFree, SetHandleInformation, WAIT_OBJECT_0, WAIT_TIMEOUT,
};
use windows_sys::Win32::Security::Cryptography::{
    CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptUnprotectData,
};
use windows_sys::Win32::Storage::FileSystem::SECURITY_IDENTIFICATION;
use windows_sys::Win32::System::Console::{
    GetStdHandle, STD_ERROR_HANDLE, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE,
};
use windows_sys::Win32::System::JobObjects::{
    IsProcessInJob, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
    JobObjectExtendedLimitInformation, QueryInformationJobObject,
};
use windows_sys::Win32::System::Pipes::{
    GetNamedPipeServerProcessId, NMPWAIT_NOWAIT, PeekNamedPipe, WaitNamedPipeW,
};
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE,
    PROCESS_TERMINATE, QueryFullProcessImageNameW, TerminateProcess, WaitForSingleObject,
};
use zeroize::{Zeroize, Zeroizing};

pub fn isolate_stdio() {
    for slot in [STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE] {
        // SAFETY: These are borrowed process handles. Only our own inheritance flag changes.
        unsafe {
            let h = GetStdHandle(slot);
            if !h.is_null() && h != INVALID_HANDLE_VALUE {
                SetHandleInformation(h, HANDLE_FLAG_INHERIT, 0);
            }
        }
    }
}

pub fn session_bound() -> io::Result<bool> {
    let mut member = 0;
    // SAFETY: Current-process pseudo handle and a live BOOL output. A null job selects any job.
    if unsafe { IsProcessInJob(GetCurrentProcess(), ptr::null_mut(), &mut member) } == 0 {
        return Err(io::Error::last_os_error());
    }
    if member == 0 {
        return Ok(false);
    }
    let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
    // SAFETY: A null handle queries our job. Output type and byte size match the requested class.
    let ok = unsafe {
        QueryInformationJobObject(
            ptr::null_mut(),
            JobObjectExtendedLimitInformation,
            ptr::from_mut(&mut info).cast(),
            mem::size_of_val(&info) as u32,
            ptr::null_mut(),
        )
    };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(info.BasicLimitInformation.LimitFlags & JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE != 0)
}

pub fn running(pid: u32, image: &Path) -> io::Result<bool> {
    Ok(process_handle(pid, image, 0)?.is_some())
}

pub(crate) fn observe(pid: u32, image: &Path) -> io::Result<OwnedHandle> {
    process_handle(pid, image, 0)?.ok_or(io::ErrorKind::NotFound.into())
}

fn process_handle(pid: u32, image: &Path, extra: u32) -> io::Result<Option<OwnedHandle>> {
    if pid == 0 {
        return Ok(None);
    }
    // SAFETY: Windows validates the process ID and requested rights. The handle is not inheritable.
    let raw = unsafe {
        OpenProcess(
            PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE | extra,
            0,
            pid,
        )
    };
    if raw.is_null() {
        let e = io::Error::last_os_error();
        return if e.raw_os_error() == Some(ERROR_INVALID_PARAMETER as i32) {
            Ok(None)
        } else {
            Err(e)
        };
    }
    // SAFETY: Successful OpenProcess transfers one non-null kernel handle to this scope.
    let handle = unsafe { OwnedHandle::from_raw_handle(raw) };
    let mut buf = [0_u16; 32768];
    let mut len = buf.len() as u32;
    // SAFETY: The owned handle remains live and len describes the writable UTF-16 buffer in characters.
    if unsafe { QueryFullProcessImageNameW(handle.as_raw_handle(), 0, buf.as_mut_ptr(), &mut len) }
        == 0
    {
        return Err(io::Error::last_os_error());
    }
    let actual = OsString::from_wide(&buf[..len as usize]);
    if !actual.eq_ignore_ascii_case(image.as_os_str()) {
        return Ok(None);
    }
    Ok(alive(&handle)?.then_some(handle))
}

pub(crate) fn alive(handle: &OwnedHandle) -> io::Result<bool> {
    // SAFETY: The handle grants SYNCHRONIZE and is owned until the wait returns.
    match unsafe { WaitForSingleObject(handle.as_raw_handle(), 0) } {
        WAIT_TIMEOUT => Ok(true),
        WAIT_OBJECT_0 => Ok(false),
        _ => Err(io::Error::last_os_error()),
    }
}

pub(crate) struct OwnerPipe {
    pid: u32,
    process: OwnedHandle,
    pipe: File,
}

impl OwnerPipe {
    pub fn connect(pid: u32, image: &Path, name: &str) -> io::Result<Self> {
        let process = observe(pid, image)?;
        let pipe = OpenOptions::new()
            .read(true)
            .security_qos_flags(SECURITY_IDENTIFICATION)
            .open(name)?;
        let owner = Self { pid, process, pipe };
        owner.verify()?;
        Ok(owner)
    }

    fn verify(&self) -> io::Result<()> {
        let mut server = 0;
        // SAFETY: The live read handle is the client end. The output is one writable DWORD.
        if unsafe { GetNamedPipeServerProcessId(self.pipe.as_raw_handle(), &mut server) } == 0 {
            return Err(io::Error::last_os_error());
        }
        if server != self.pid || !alive(&self.process)? {
            return Err(io::ErrorKind::InvalidData.into());
        }
        Ok(())
    }

    pub fn pulse(&mut self) -> io::Result<Pulse> {
        self.verify()?;
        let mut available = 0;
        // SAFETY: Only the available count is requested. The pipe has one reader, owned here.
        if unsafe {
            PeekNamedPipe(
                self.pipe.as_raw_handle(),
                ptr::null_mut(),
                0,
                ptr::null_mut(),
                &mut available,
                ptr::null_mut(),
            )
        } == 0
        {
            return Err(io::Error::last_os_error());
        }
        let mut bytes = [0_u8; 1024];
        let n = available as usize;
        if n > bytes.len() {
            return Err(io::ErrorKind::InvalidData.into());
        }
        if n > 0 {
            self.pipe.read_exact(&mut bytes[..n])?;
        }
        crate::heartbeat::decode(&bytes[..n])
    }

    pub fn stop_if_stalled(
        &mut self,
        image: &Path,
        reason: Pulse,
        interrupted: impl FnOnce() -> bool,
    ) -> io::Result<bool> {
        let target =
            process_handle(self.pid, image, PROCESS_TERMINATE)?.ok_or(io::ErrorKind::NotFound)?;
        // The original process must still be alive after opening the final handle, even if its PID was reused.
        let last = self.pulse()?;
        if last == Pulse::Progress
            || (last == Pulse::Busy && reason != Pulse::Busy)
            || interrupted()
        {
            return Ok(false);
        }
        // SAFETY: Both handles identify the same live process. Only the verified target grants termination.
        if unsafe { TerminateProcess(target.as_raw_handle(), 1) } == 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: The target remains open with SYNCHRONIZE through this bounded wait.
        match unsafe { WaitForSingleObject(target.as_raw_handle(), 5000) } {
            WAIT_OBJECT_0 => Ok(true),
            WAIT_TIMEOUT => Err(io::ErrorKind::TimedOut.into()),
            _ => Err(io::Error::last_os_error()),
        }
    }
}

pub fn pipe_available(address: &str) -> io::Result<bool> {
    let path = format!(r"\\.\pipe\{address}");
    let name: Vec<_> = OsStr::new(&path).encode_wide().chain([0]).collect();
    // SAFETY: The local named pipe path is NUL-terminated and retained for this non-consuming check.
    if unsafe { WaitNamedPipeW(name.as_ptr(), NMPWAIT_NOWAIT) } != 0 {
        return Ok(true);
    }
    let e = io::Error::last_os_error();
    if e.raw_os_error() == Some(ERROR_FILE_NOT_FOUND as i32) {
        Ok(false)
    } else {
        Err(e)
    }
}

struct Plaintext(CRYPT_INTEGER_BLOB);
impl Drop for Plaintext {
    fn drop(&mut self) {
        if !self.0.pbData.is_null() {
            // SAFETY: The DPAPI output allocation belongs to us. Clear its entire contents and release it once.
            unsafe {
                slice::from_raw_parts_mut(self.0.pbData, self.0.cbData as usize).zeroize();
                LocalFree(self.0.pbData.cast());
            }
        }
    }
}

pub fn saved_key(encoded: &str) -> Option<Zeroizing<String>> {
    let mut bytes = hex::decode(encoded.trim()).ok()?;
    let input = CRYPT_INTEGER_BLOB {
        cbData: bytes.len().try_into().ok()?,
        pbData: bytes.as_mut_ptr(),
    };
    let mut output = CRYPT_INTEGER_BLOB::default();
    // SAFETY: Input borrows the encrypted bytes. On success DPAPI supplies a LocalFree-owned output.
    if unsafe {
        CryptUnprotectData(
            &input,
            ptr::null_mut(),
            ptr::null(),
            ptr::null(),
            ptr::null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        )
    } == 0
    {
        return None;
    }
    let plain = Plaintext(output);
    if plain.0.pbData.is_null()
        || !(2..=8192).contains(&plain.0.cbData)
        || !plain.0.cbData.is_multiple_of(2)
    {
        return None;
    }
    // SAFETY: The length is checked above, DPAPI owns an aligned allocation and plain outlives this read.
    let words =
        unsafe { slice::from_raw_parts(plain.0.pbData.cast::<u16>(), plain.0.cbData as usize / 2) };
    let key = Zeroizing::new(String::from_utf16(words).ok()?);
    key.bytes().all(|b| b.is_ascii_graphic()).then_some(key)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{env, process};
    use windows_sys::Win32::Security::Cryptography::CryptProtectData;

    #[test]
    fn pid_reuse_requires_the_expected_binary() {
        assert!(
            running(process::id(), &env::current_exe().expect("test binary")).expect("query self")
        );
        assert!(!running(process::id(), Path::new(r"C:\synthetic\wrong.exe")).expect("query self"));
        assert!(!running(0, Path::new("unused")).expect("zero pid"));
    }

    #[test]
    fn only_an_intact_windows_protected_value_is_accepted() {
        let mut data: Vec<_> = "synthetic-only"
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect();
        let input = CRYPT_INTEGER_BLOB {
            cbData: data.len() as u32,
            pbData: data.as_mut_ptr(),
        };
        let mut out = CRYPT_INTEGER_BLOB::default();
        assert_ne!(
            // SAFETY: The synthetic bytes are valid throughout the call. A successful allocation is freed below.
            unsafe {
                CryptProtectData(
                    &input,
                    ptr::null(),
                    ptr::null(),
                    ptr::null(),
                    ptr::null(),
                    CRYPTPROTECT_UI_FORBIDDEN,
                    &mut out,
                )
            },
            0,
            "protect fixture"
        );
        let protected = Plaintext(out);
        // SAFETY: The test owns the returned protected byte buffer through the end of this scope.
        let raw = unsafe { slice::from_raw_parts(protected.0.pbData, protected.0.cbData as usize) };
        assert_eq!(
            saved_key(&hex::encode(raw))
                .expect("unprotect fixture")
                .as_str(),
            "synthetic-only"
        );
        assert!(saved_key("not-hex").is_none());
        assert!(saved_key("0001").is_none());
    }
}
