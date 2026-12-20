//! Hidden top-level `WS_POPUP` message window shared by the tray, hotkey and
//! single-instance threads. `HWND_MESSAGE` is intentionally avoided so
//! broadcast messages such as `TaskbarCreated` still arrive.

use std::sync::atomic::{AtomicU32, Ordering};

use windows::Win32::Foundation::{HINSTANCE, HWND};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, DispatchMessageW, GetMessageW, MSG, RegisterClassW,
    TranslateMessage, UnregisterClassW, WNDCLASSW, WNDPROC, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_POPUP,
};
use windows::core::PCWSTR;

static CLASS_SEQ: AtomicU32 = AtomicU32::new(0);

/// A unique class name per window thread (`prefix` + process-wide counter).
pub(crate) fn unique_class(prefix: &str) -> String {
    format!("{prefix}{}", CLASS_SEQ.fetch_add(1, Ordering::Relaxed))
}

pub(crate) struct HiddenWindow {
    hinstance: HINSTANCE,
    class_name: Vec<u16>,
    class_registered: bool,
    pub(crate) hwnd: HWND,
    window_created: bool,
}

impl HiddenWindow {
    pub(crate) fn create(class: &str, title: &str, proc: WNDPROC) -> Result<Self, String> {
        // SAFETY: a null module name requests the current process module.
        let module = unsafe { GetModuleHandleW(PCWSTR::null()) }
            .map_err(|error| format!("GetModuleHandleW: {error}"))?;
        let hinstance = HINSTANCE(module.0);

        let class_name = wide(class);
        // SAFETY: WNDCLASSW is plain data; zeroed is the documented "not set" state.
        let wndclass = WNDCLASSW {
            lpfnWndProc: proc,
            hInstance: hinstance,
            lpszClassName: PCWSTR(class_name.as_ptr()),
            ..unsafe { std::mem::zeroed() }
        };
        // SAFETY: `class_name` is NUL-terminated and outlives the registration
        // (kept in `Self` until UnregisterClassW in Drop).
        let atom = unsafe { RegisterClassW(&wndclass) };
        if atom == 0 {
            return Err(format!(
                "RegisterClassW: {}",
                windows::core::Error::from_thread()
            ));
        }
        let mut window = Self {
            hinstance,
            class_name,
            class_registered: true,
            hwnd: HWND::default(),
            window_created: false,
        };

        let title = wide(title);
        // SAFETY: class/title are NUL-terminated; the parent is None, so this is
        // a hidden top-level WS_POPUP window.
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                PCWSTR(window.class_name.as_ptr()),
                PCWSTR(title.as_ptr()),
                WS_POPUP,
                0,
                0,
                0,
                0,
                None,
                None,
                Some(hinstance),
                None,
            )
        }
        .map_err(|error| format!("CreateWindowExW: {error}"))?;
        window.hwnd = hwnd;
        window.window_created = true;
        Ok(window)
    }

    /// `WM_DESTROY` already destroyed the window; skip `DestroyWindow` in Drop.
    pub(crate) fn mark_destroyed(&mut self) {
        self.window_created = false;
    }
}

impl Drop for HiddenWindow {
    fn drop(&mut self) {
        if self.window_created {
            self.window_created = false;
            // SAFETY: the window belongs to this thread and is not used after Drop.
            unsafe {
                let _ = DestroyWindow(self.hwnd);
            }
        }
        if self.class_registered {
            self.class_registered = false;
            // SAFETY: no windows of this class remain on this thread.
            unsafe {
                let _ = UnregisterClassW(PCWSTR(self.class_name.as_ptr()), Some(self.hinstance));
            }
        }
    }
}

pub(crate) fn message_loop() {
    let mut message = MSG::default();
    loop {
        // SAFETY: `message` is a valid MSG; (None, 0, 0) retrieves all thread messages.
        let result = unsafe { GetMessageW(&mut message, None, 0, 0) };
        if result.0 == 0 || result.0 == -1 {
            break;
        }
        // SAFETY: standard translation/dispatch for the message just retrieved.
        unsafe {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
}

pub(crate) fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}
