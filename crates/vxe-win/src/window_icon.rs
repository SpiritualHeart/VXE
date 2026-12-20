//! Embedded icons for the main native window, independent of the notification tray.

use windows::Win32::Foundation::{E_FAIL, ERROR_INVALID_WINDOW_HANDLE, HWND, LPARAM, WPARAM};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::HiDpi::GetSystemMetricsForDpi;
use windows::Win32::UI::WindowsAndMessaging::{
    DestroyIcon, GetWindowThreadProcessId, HICON, ICON_BIG, ICON_SMALL, SM_CXICON, SM_CXSMICON,
    SendMessageW, WM_SETICON,
};
use windows::core::{Error, Result};

struct OwnedIcon(HICON);

impl Drop for OwnedIcon {
    fn drop(&mut self) {
        // SAFETY: CreateIconIndirect returns a caller-owned icon.
        let _ = unsafe { DestroyIcon(self.0) };
    }
}

pub struct WindowIcons {
    large: OwnedIcon,
    small: OwnedIcon,
}

impl WindowIcons {
    fn load(dpi: u32, raster: impl Fn(u32) -> Option<Vec<u8>>) -> Result<Self> {
        let load = |metric| {
            // SAFETY: dpi belongs to the window and metric is a system icon dimension.
            let side = unsafe { GetSystemMetricsForDpi(metric, dpi) }.clamp(1, 512) as u32;
            raster(side)
                .and_then(|rgba| crate::tray::make_square_alpha_icon(&rgba, side))
                .map(OwnedIcon)
                .ok_or_else(|| Error::from_hresult(E_FAIL))
        };
        Ok(Self {
            large: load(SM_CXICON)?,
            small: load(SM_CXSMICON)?,
        })
    }
}

/// Load one icon pair without applying it to a window.
pub fn load_window_icons(
    dpi: u32,
    raster: impl Fn(u32) -> Option<Vec<u8>>,
) -> Result<WindowIcons> {
    WindowIcons::load(dpi, raster)
}

/// Apply an already-created icon pair to `hwnd` (must run on its owning thread).
pub fn apply_window_icons(hwnd: isize, icons: &WindowIcons) -> Result<()> {
    let hwnd = HWND(hwnd as _);
    // SAFETY: The thread query accepts an opaque handle and writes no out value.
    if unsafe { GetWindowThreadProcessId(hwnd, None) != GetCurrentThreadId() } {
        return Err(Error::from_hresult(
            ERROR_INVALID_WINDOW_HANDLE.to_hresult(),
        ));
    }
    // SAFETY: The HWND belongs to this thread and the caller retains the handles.
    unsafe {
        SendMessageW(
            hwnd,
            WM_SETICON,
            Some(WPARAM(ICON_BIG as usize)),
            Some(LPARAM(icons.large.0.0 as isize)),
        );
        SendMessageW(
            hwnd,
            WM_SETICON,
            Some(WPARAM(ICON_SMALL as usize)),
            Some(LPARAM(icons.small.0.0 as isize)),
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::WindowIcons;
    use std::cell::RefCell;

    #[test]
    fn native_icon_pair_requests_each_size_for_the_window_dpi() {
        for (dpi, expected) in [(96, [32, 16]), (120, [40, 20]), (144, [48, 24])] {
            let requested = RefCell::new(Vec::new());
            let _icons = WindowIcons::load(dpi, |side| {
                requested.borrow_mut().push(side);
                Some(vec![255; (side * side * 4) as usize])
            })
            .unwrap();
            assert_eq!(requested.into_inner(), expected, "{dpi} DPI");
        }
    }
}
