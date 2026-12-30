//! Render the Garden logo with a small status indicator for the Windows shell.
use super::Health;
use std::{io, mem::size_of_val};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateIconFromResourceEx, DestroyIcon, GetSystemMetrics, HICON, SM_CXSMICON,
};

const SIZE: usize = 64;
const LOGO: &[u8; SIZE * SIZE * 4] = include_bytes!("../../../../assets/mother-logo.rgba");

fn pixels(health: Health) -> Vec<u32> {
    // BITMAPINFOHEADER, bottom-up BGRA pixels, then the monochrome AND mask.
    let mut dib = vec![0u32; 10 + SIZE * SIZE + SIZE * SIZE / 32];
    dib[..5].copy_from_slice(&[40, SIZE as u32, 2 * SIZE as u32, 1 | (32 << 16), 0]);
    let dot = match health {
        Health::Online => 0xff4ade80,
        Health::Stopped => 0xfff87171,
        Health::Starting => 0xff60a5fa,
        _ => 0xfffbbf24,
    };
    let (pixels, _) = LOGO.as_chunks::<4>();
    for (i, &[red, green, blue, alpha]) in pixels.iter().enumerate() {
        let (x, y) = (i % SIZE, i / SIZE);
        let d = x.abs_diff(51).pow(2) + y.abs_diff(51).pow(2);
        let color = match d {
            0..=81 => dot,
            82..=144 => 0xff182028,
            _ => u32::from_le_bytes([blue, green, red, alpha]),
        };
        dib[10 + (SIZE - y - 1) * SIZE + x] = color;
    }
    dib
}

pub(super) struct Icon(pub(super) HICON);

impl Icon {
    pub(super) fn new(health: Health) -> io::Result<Self> {
        let dib = pixels(health);
        // SAFETY: the aligned, complete icon resource lives through this synchronous copy.
        let handle = unsafe {
            let size = GetSystemMetrics(SM_CXSMICON).clamp(16, SIZE as i32);
            CreateIconFromResourceEx(
                dib.as_ptr().cast(),
                size_of_val(&dib[..]) as u32,
                1,
                0x0003_0000,
                size,
                size,
                0,
            )
        };
        if handle.is_null() {
            return Err(io::Error::last_os_error());
        }
        Ok(Self(handle))
    }
}

impl Drop for Icon {
    fn drop(&mut self) {
        // SAFETY: the handle was created without LR_SHARED and is owned only by this value.
        unsafe { DestroyIcon(self.0) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shell_can_decode_each_indicator() -> io::Result<()> {
        for health in [
            Health::Online,
            Health::Paused,
            Health::Starting,
            Health::Stopped,
        ] {
            let _icon = Icon::new(health)?;
        }
        assert_ne!(pixels(Health::Online), pixels(Health::Stopped));
        Ok(())
    }
}
