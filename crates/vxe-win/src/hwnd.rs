//! Raw HWND shim for GPUI surfaces.
//!
//! gpui-pre has no public show/hide/move API and `WindowOptions` cannot express
//! no-activate/click-through, so the shell applies those Win32 styles here.
//! All calls must run on the GPUI foreground thread.

use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Gdi::{CreateRectRgn, InvalidateRect, SetWindowRgn};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::WindowsAndMessaging::{
    GWL_EXSTYLE, GWL_STYLE, GetWindowLongPtrW, HWND_NOTOPMOST, HWND_TOPMOST, IsWindowVisible,
    SW_HIDE, SW_SHOW, SW_SHOWNOACTIVATE, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    SWP_NOZORDER, SetForegroundWindow, SetWindowLongPtrW, SetWindowPos, ShowWindow, WS_CAPTION,
    WS_EX_CLIENTEDGE, WS_EX_NOACTIVATE, WS_EX_STATICEDGE, WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT,
    WS_THICKFRAME,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PixelRect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl PixelRect {
    pub fn width(self) -> i32 {
        (self.right - self.left).max(0)
    }

    pub fn height(self) -> i32 {
        (self.bottom - self.top).max(0)
    }
}

/// A borrowed top-level window handle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Surface {
    hwnd: HWND,
}

impl Surface {
    pub fn from_raw(hwnd: isize) -> Self {
        Self {
            hwnd: HWND(hwnd as *mut core::ffi::c_void),
        }
    }

    pub fn raw(self) -> isize {
        self.hwnd.0 as isize
    }

    pub fn is_valid(self) -> bool {
        !self.hwnd.0.is_null()
    }

    pub fn is_visible(self) -> bool {
        unsafe { IsWindowVisible(self.hwnd).as_bool() }
    }

    pub fn dpi(self) -> u32 {
        unsafe { GetDpiForWindow(self.hwnd) }
    }

    pub fn scale_factor(self) -> f32 {
        let dpi = self.dpi();
        if dpi == 0 { 1.0 } else { dpi as f32 / 96.0 }
    }

    pub fn ex_style(self) -> u32 {
        unsafe { GetWindowLongPtrW(self.hwnd, GWL_EXSTYLE) as u32 }
    }

    pub fn set_no_activate(self, on: bool) {
        self.update_ex_style(WS_EX_NOACTIVATE.0, on);
    }

    pub fn set_click_through(self, on: bool) {
        self.update_ex_style(WS_EX_TRANSPARENT.0, on);
    }

    pub fn set_tool_window(self, on: bool) {
        self.update_ex_style(WS_EX_TOOLWINDOW.0, on);
    }

    pub fn set_topmost(self, on: bool) {
        unsafe {
            let after = if on { HWND_TOPMOST } else { HWND_NOTOPMOST };
            let _ = SetWindowPos(
                self.hwnd,
                Some(after),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
    }

    pub fn move_by(self, dx: i32, dy: i32) {
        if (dx, dy) == (0, 0) {
            return;
        }
        if let Some(rect) = self.outer_rect() {
            // SAFETY: The call uses a borrowed HWND and does not change its size or activation.
            unsafe {
                let _ = SetWindowPos(
                    self.hwnd,
                    None,
                    rect.left + dx,
                    rect.top + dy,
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
        }
    }

    pub fn show(self, activate: bool) {
        unsafe {
            if activate {
                let _ = ShowWindow(self.hwnd, SW_SHOW);
                let _ = SetForegroundWindow(self.hwnd);
            } else {
                let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
            }
        }
    }

    pub fn hide(self) {
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_HIDE);
        }
    }

    pub fn move_resize(self, x: i32, y: i32, width: i32, height: i32) {
        unsafe {
            let _ = SetWindowPos(self.hwnd, None, x, y, width, height, SWP_NOACTIVATE);
        }
    }

    /// Move/resize with a guaranteed WM_SIZE round-trip.
    ///
    /// gpui-pre's Windows backend applies creation bounds through
    /// `SetWindowPlacement`; when the caller's raw `SetWindowPos` repeats the
    /// same size, Windows sends no `WM_SIZE` and GPUI can be left with the
    /// default 1536×1080 viewport (observed as right-anchored panel content
    /// clipped away). A 1 px jiggle forces both resize messages.
    pub fn sync_resize(self, x: i32, y: i32, width: i32, height: i32) {
        unsafe {
            let _ = SetWindowPos(self.hwnd, None, x, y, width, height + 1, SWP_NOACTIVATE);
            let _ = SetWindowPos(self.hwnd, None, x, y, width, height, SWP_NOACTIVATE);
        }
    }

    /// Clip the window to an empty region.
    ///
    /// The window stays `WS_VISIBLE` so it keeps receiving paints and presenting
    /// frames, but nothing reaches the screen until [`Surface::clear_shape`].
    /// Used by the cold-start handshake: bake and build the first frame while
    /// the window already sits at its final position, then reveal it instantly.
    pub fn hide_shape(self) {
        unsafe {
            let region = CreateRectRgn(0, 0, 0, 0);
            if !region.is_invalid() {
                let _ = SetWindowRgn(self.hwnd, Some(region), false);
            }
        }
    }

    /// Keep the transparent canvas margins out of native hit testing without resizing the swap chain.
    pub fn clip_to_panel(self, [x, y, w, h]: [i32; 4]) -> bool {
        use windows::Win32::Graphics::Gdi::{DeleteObject, HGDIOBJ};
        // SAFETY: Windows owns the region only after a successful SetWindowRgn.
        unsafe {
            let region = CreateRectRgn(x, y, x + w, y + h);
            if region.is_invalid() {
                return false;
            }
            if SetWindowRgn(self.hwnd, Some(region), false) == 0 {
                let _ = DeleteObject(HGDIOBJ(region.0));
                return false;
            }
            true
        }
    }

    /// Drop the clip region, revealing the already-presented frame.
    pub fn clear_shape(self) {
        unsafe {
            let _ = SetWindowRgn(self.hwnd, None, true);
        }
    }

    pub fn thumbnail_clip(self, [x, y, w, h]: [i32; 4]) {
        use windows::Win32::Foundation::RECT;
        use windows::Win32::System::Com::CLSCTX_INPROC_SERVER;
        use windows::Win32::System::Com::CoCreateInstance;
        use windows::Win32::UI::Shell::{ITaskbarList3, TaskbarList};
        // SAFETY: GPUI initializes the UI thread's STA before surface creation.
        unsafe {
            let Ok(taskbar) =
                CoCreateInstance::<_, ITaskbarList3>(&TaskbarList, None, CLSCTX_INPROC_SERVER)
            else {
                return;
            };
            if taskbar.HrInit().is_ok() {
                let rect = RECT {
                    left: x,
                    top: y,
                    right: x + w,
                    bottom: y + h,
                };
                let _ = taskbar.SetThumbnailClip(self.hwnd, &rect);
            }
        }
    }

    /// Queue a paint. A shape-clipped window never receives the desktop's
    /// WM_PAINT, so the shell asks for the first frame explicitly.
    pub fn invalidate(self) {
        unsafe {
            let _ = InvalidateRect(Some(self.hwnd), None, false);
        }
    }

    /// Remove standard and extended non-client edge styles before measuring the client inset.
    /// Does not change the window shape, activation, or taskbar styles.
    pub fn remove_standard_frame(self) {
        // SAFETY: The shell calls this with a live HWND on its owning thread;
        // SetWindowPos only recalculates the non-client frame.
        unsafe {
            let style = GetWindowLongPtrW(self.hwnd, GWL_STYLE) as u32;
            let ex_style = self.ex_style();
            let next_style = strip_caption_style(style);
            let next_ex_style = strip_frame_styles(ex_style);
            if (style, ex_style) == (next_style, next_ex_style) {
                return;
            }
            if next_style != style {
                SetWindowLongPtrW(self.hwnd, GWL_STYLE, next_style as isize);
            }
            if next_ex_style != ex_style {
                SetWindowLongPtrW(self.hwnd, GWL_EXSTYLE, next_ex_style as isize);
            }
            let _ = SetWindowPos(
                self.hwnd,
                None,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
            );
        }
    }

    pub fn outer_rect(self) -> Option<PixelRect> {
        let mut rect = RECT::default();
        unsafe {
            windows::Win32::UI::WindowsAndMessaging::GetWindowRect(self.hwnd, &mut rect).ok()?
        };
        Some(PixelRect {
            left: rect.left,
            top: rect.top,
            right: rect.right,
            bottom: rect.bottom,
        })
    }

    /// Outer-frame minus client-area size (the invisible non-client inset).
    pub fn frame_inset(self) -> Option<(i32, i32)> {
        let outer = self.outer_rect()?;
        let mut client = RECT::default();
        unsafe {
            windows::Win32::UI::WindowsAndMessaging::GetClientRect(self.hwnd, &mut client).ok()?
        };
        Some((
            outer.width() - (client.right - client.left),
            outer.height() - (client.bottom - client.top),
        ))
    }

    fn update_ex_style(self, bits: u32, on: bool) {
        let current = self.ex_style();
        let next = if on { current | bits } else { current & !bits };
        if next != current {
            unsafe {
                SetWindowLongPtrW(self.hwnd, GWL_EXSTYLE, next as isize);
            }
        }
    }
}

#[cfg(test)]
fn thumbnail_rect([x, y, w, h]: [i32; 4]) -> RECT {
    RECT {
        left: x,
        top: y,
        right: x + w,
        bottom: y + h,
    }
}

/// Pure bit operations, kept testable without touching a real HWND.
pub fn ex_style_update(current: u32, bits: u32, on: bool) -> u32 {
    if on { current | bits } else { current & !bits }
}

/// Caption + resize frame bits (DWM draws a square border for these).
pub fn strip_caption_style(current: u32) -> u32 {
    current & !(WS_CAPTION.0 | WS_THICKFRAME.0)
}

/// Frame styles that must never survive on VXE surfaces.
pub const UNWANTED_FRAME_STYLES: u32 = WS_EX_CLIENTEDGE.0 | WS_EX_STATICEDGE.0;

pub fn strip_frame_styles(current: u32) -> u32 {
    current & !UNWANTED_FRAME_STYLES
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::UI::WindowsAndMessaging::WS_EX_TOPMOST;

    #[test]
    fn thumbnail_excludes_canvas_margins_in_client_pixels() {
        for (clip, expected) in [
            ([147, 0, 400, 630], [147, 0, 547, 630]),
            ([443, 0, 400, 630], [443, 0, 843, 630]),
            ([0, 115, 459, 587], [0, 115, 459, 702]),
        ] {
            let rect = thumbnail_rect(clip);
            assert_eq!([rect.left, rect.top, rect.right, rect.bottom], expected);
        }
    }

    #[test]
    fn caption_and_thick_frame_are_stripped() {
        // WS_CAPTION (border + dlgframe) and WS_THICKFRAME produce the square DWM
        // border; every other bit (visible / system menu / min box) survives.
        let style = 0x14CA_0000u32;
        let stripped = strip_caption_style(style);
        assert_eq!(stripped & WS_CAPTION.0, 0);
        assert_eq!(stripped & WS_THICKFRAME.0, 0);
        assert_ne!(stripped & 0x1000_0000, 0, "WS_VISIBLE kept");
        assert_ne!(stripped & 0x0008_0000, 0, "WS_SYSMENU kept");
        assert_eq!(strip_caption_style(stripped), stripped, "idempotent");
    }

    #[test]
    fn ex_style_bits_round_trip() {
        let base = 0x200188u32;
        let all = ex_style_update(
            base,
            WS_EX_NOACTIVATE.0 | WS_EX_TRANSPARENT.0 | WS_EX_TOOLWINDOW.0,
            true,
        );
        assert_eq!(
            all,
            base | WS_EX_NOACTIVATE.0 | WS_EX_TRANSPARENT.0 | WS_EX_TOOLWINDOW.0
        );
        let cleared = ex_style_update(all, WS_EX_TRANSPARENT.0, false);
        assert_eq!(cleared & WS_EX_TRANSPARENT.0, 0);
        assert_eq!(cleared & WS_EX_NOACTIVATE.0, WS_EX_NOACTIVATE.0);
    }

    #[test]
    fn topmost_bit_is_tracked_by_style() {
        let style = WS_EX_TOPMOST.0;
        assert_eq!(ex_style_update(0, style, true), style);
        assert_eq!(ex_style_update(style, style, false), 0);
    }

    #[test]
    fn frame_styles_are_stripped() {
        let style = WS_EX_CLIENTEDGE.0 | WS_EX_STATICEDGE.0 | WS_EX_TOOLWINDOW.0;
        let stripped = strip_frame_styles(style);
        assert_eq!(stripped, WS_EX_TOOLWINDOW.0);
    }

    #[test]
    fn hidden_window_loses_extended_edges_even_without_a_caption() {
        use windows::Win32::UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, WS_POPUP};
        use windows::core::w;

        // SAFETY: STATIC is a system class. The test owns the HWND on this thread;
        // no WS_VISIBLE is requested and no focus or presentation is needed.
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_CLIENTEDGE | WS_EX_STATICEDGE | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                w!("STATIC"),
                w!(""),
                WS_POPUP,
                -10000,
                -10000,
                160,
                120,
                None,
                None,
                None,
                None,
            )
        }
        .expect("create a hidden Win32 test window");
        let surface = Surface { hwnd };
        let before = surface.frame_inset();
        surface.remove_standard_frame();
        let after_style = surface.ex_style();
        let after_inset = surface.frame_inset();
        let visible = surface.is_visible();
        // SAFETY: The same thread owns the HWND created above.
        unsafe { DestroyWindow(hwnd) }.expect("destroy the hidden test window");

        assert!(before.is_some_and(|(w, h)| w > 0 && h > 0));
        assert_eq!(after_style & UNWANTED_FRAME_STYLES, 0);
        assert_ne!(after_style & WS_EX_TOOLWINDOW.0, 0);
        assert_ne!(after_style & WS_EX_NOACTIVATE.0, 0);
        assert_eq!(after_inset, Some((0, 0)));
        assert!(!visible);
    }

    #[test]
    fn rect_dimensions_are_clamped() {
        let rect = PixelRect {
            left: 10,
            top: 20,
            right: 5,
            bottom: 30,
        };
        assert_eq!(rect.width(), 0);
        assert_eq!(rect.height(), 10);
    }
}
