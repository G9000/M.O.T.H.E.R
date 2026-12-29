use std::ffi::{OsStr, OsString};
use std::io;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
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
use windows_sys::Win32::System::Console::{
    GetStdHandle, STD_ERROR_HANDLE, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE,
};
use windows_sys::Win32::System::JobObjects::{
    IsProcessInJob, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
    JobObjectExtendedLimitInformation, QueryInformationJobObject,
};
use windows_sys::Win32::System::Pipes::{NMPWAIT_NOWAIT, WaitNamedPipeW};
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE,
    QueryFullProcessImageNameW, WaitForSingleObject,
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
    if pid == 0 {
        return Ok(false);
    }
    // SAFETY: A numeric process ID is validated by Windows. No write or termination access is requested.
    let raw = unsafe {
        OpenProcess(
            PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE,
            0,
            pid,
        )
    };
    if raw.is_null() {
        let e = io::Error::last_os_error();
        return if e.raw_os_error() == Some(ERROR_INVALID_PARAMETER as i32) {
            Ok(false)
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
        return Ok(false);
    }
    // SAFETY: The handle grants SYNCHRONIZE and is owned until the wait returns.
    match unsafe { WaitForSingleObject(handle.as_raw_handle(), 0) } {
        WAIT_TIMEOUT => Ok(true),
        WAIT_OBJECT_0 => Ok(false),
        _ => Err(io::Error::last_os_error()),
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
