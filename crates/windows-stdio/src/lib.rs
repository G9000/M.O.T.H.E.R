#![cfg(windows)]
#![deny(unsafe_op_in_unsafe_fn)]

use std::io;
use windows_sys::Win32::{
    Foundation::{HANDLE_FLAG_INHERIT, INVALID_HANDLE_VALUE, SetHandleInformation},
    System::Console::{GetStdHandle, STD_ERROR_HANDLE, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE},
};

/// Keep this process's standard handles out of child processes unless they are
/// explicitly passed as stdio. Use before spawning detached children.
pub fn prevent_stdio_inheritance() -> io::Result<()> {
    for selector in [STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE] {
        // SAFETY: The selectors are the three documented GetStdHandle constants.
        // Windows owns these handles and this function never closes them.
        let handle = unsafe { GetStdHandle(selector) };
        if handle == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        if handle.is_null() {
            continue;
        }
        // SAFETY: Only the inheritance flag of this process's standard handle is
        // changed. The handle remains open and usable by this process.
        if unsafe { SetHandleInformation(handle, HANDLE_FLAG_INHERIT, 0) } == 0 {
            return Err(io::Error::last_os_error());
        }
    }
    Ok(())
}
