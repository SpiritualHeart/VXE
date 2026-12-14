//! Win32 platform layer: battery reads, device discovery, autostart and sounds.
//!
//! No gpui dependency. Everything here is plain Win32 (via the `windows` crate and
//! `winreg`); the old Tauri app re-exports these modules through thin shells so
//! `crate::battery::hid::*`, `crate::discover::*` … keep working.
//!
//! Layout:
//! * [`hid`] / [`bt`] / [`xinput`] / [`passive`] — the hardware readers. Protocols,
//!   models and pure battery types live in `vxe_core::battery`.
//! * [`discover`] — scan / probe / detect over the readers.
//! * [`winutil`] — monitor + work-area maths for popup anchoring.
//! * [`autostart`] — HKCU `Run` value (with the legacy value cleanup).
//! * [`sound`] — embedded / external notification sounds.

pub mod autostart;
pub mod bleadv;
pub mod bt;
pub mod discover;
pub mod gatt;
pub mod hid;
pub mod hidbatt;
pub mod hidpp;
pub mod hotkey;
pub mod hwnd;
pub mod passive;
pub mod rfcomm;
pub mod rfcomm_brands;
pub mod rfcomm_sdp;
pub mod rfcomm_socket;
pub mod serial;
pub mod single_instance;
pub mod sound;
pub mod tray;
pub mod wgi;
pub mod window_icon;
pub mod winutil;
pub mod xinput;

pub fn platform_name() -> &'static str {
    "windows"
}

#[cfg(test)]
mod tests {
    #[test]
    fn platform_is_windows() {
        assert_eq!(super::platform_name(), "windows");
    }
}
