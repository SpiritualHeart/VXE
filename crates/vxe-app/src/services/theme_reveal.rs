//! Step 8B: circular theme reveal for the main window.
//!
//! The S4 spike proved the recipe: freeze the current main frame, cover the
//! window with a topmost, no-activate, click-through overlay that paints that
//! frame, switch the GPUI theme underneath, and clip the overlay with a Win32
//! window region for 750 ms at ~60 fps.
//!
//! Unlike the spike, the overlay is a raw Win32 popup (`WS_POPUP` + GDI
//! `StretchDIBits`) owned by a dedicated worker thread instead of a GPUI
//! `PopUp` window. That keeps the [`prepare`]/[`complete`] API free of
//! `App`/`Window` handles, keeps every `SetWindowRgn` call on the window's
//! owning thread, and lets the GPUI foreground thread return to its event loop
//! so it can paint the new theme under the frozen frame.
//!
//! Ordering: [`prepare`] captures the old frame and spawns the overlay worker
//! (no blocking) -> the caller awaits readiness off the foreground thread and
//! pre-bakes the new theme in the background -> [`complete`] runs the caller's
//! switch closure under the frozen frame -> wait until the main view reports
//! the new theme as baked (the caller signals [`begin_animation`] from its
//! paint gate, with a 3 s worker timeout) -> animate -> hide/destroy overlay.
//! If capture or overlay creation fails, [`prepare`] returns `None` so the
//! caller can switch instantly; [`abort`] dismisses a prepared overlay.

// Win32 calls below are grouped in small `unsafe fn`s whose safety contract is
// documented by their call sites; the module-wide allow keeps edition 2024 from
// demanding an `unsafe {}` block around every single FFI call.
#![allow(unsafe_op_in_unsafe_fn)]

use std::ffi::c_void;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BeginPaint, BitBlt, ClientToScreen, CombineRgn,
    CreateCompatibleDC, CreateDIBSection, CreateEllipticRgn, CreateRectRgn, CreateRoundRectRgn,
    DIB_RGB_COLORS, DeleteDC, DeleteObject, EndPaint, GetDC, GetMonitorInfoW, HGDIOBJ, HMONITOR,
    HRGN, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint, PAINTSTRUCT, RGN_AND, RGN_DIFF,
    ReleaseDC, SRCCOPY, SelectObject, SetWindowRgn, StretchDIBits, UpdateWindow,
};
use windows::Win32::Media::{timeBeginPeriod, timeEndPeriod};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CREATESTRUCTW, CS_HREDRAW, CS_VREDRAW, CreateWindowExW, DefWindowProcW, DestroyWindow,
    GWLP_USERDATA, GetClientRect, GetWindowLongPtrW, GetWindowRect, HTTRANSPARENT, HWND_TOPMOST,
    IsIconic, IsWindow, IsWindowVisible, MA_NOACTIVATE, MSG, PM_REMOVE, PeekMessageW,
    RegisterClassW, SW_HIDE, SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    SetWindowLongPtrW, SetWindowPos, ShowWindow, TranslateMessage, WINDOW_EX_STYLE, WM_ERASEBKGND,
    WM_MOUSEACTIVATE, WM_NCCREATE, WM_NCDESTROY, WM_NCHITTEST, WM_PAINT, WNDCLASSW,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};
use windows_capture::capture::{Context, GraphicsCaptureApiHandler};

#[link(name = "user32")]
unsafe extern "system" {
    fn PrintWindow(hwnd: *mut std::ffi::c_void, hdc: *mut std::ffi::c_void, flags: u32) -> i32;
}
use windows_capture::frame::Frame;
use windows_capture::graphics_capture_api::InternalCaptureControl;
use windows_capture::monitor::Monitor;
use windows_capture::settings::{
    ColorFormat, CursorCaptureSettings, DirtyRegionSettings, DrawBorderSettings,
    MinimumUpdateIntervalSettings, SecondaryWindowSettings, Settings,
};

use vxe_win::hwnd::Surface;

// ---------------------------------------------------------------------------
// Frozen motion tokens (S4 spike / `--dur-base` theme-circle-reveal).
// ---------------------------------------------------------------------------

/// Reveal / collapse duration from the motion spec.
pub const DURATION_MS: f64 = 750.0;
/// Target animation cadence.
pub const FPS: f64 = 60.0;
/// Extra radius beyond the farthest corner so the iris fully clears/covers.
pub const MAX_RADIUS_MARGIN: f32 = 2.0;
/// WGC first-frame budget; failure returns `false` so the caller toggles now.
const CAPTURE_TIMEOUT: Duration = Duration::from_millis(1_500);
/// Creation handshake budget.
pub const READY_TIMEOUT: Duration = Duration::from_millis(750);
/// How long the worker waits for the paint gate before giving up on the reveal.
/// Must outlast the main view's pre-bake wait (up to 160 × 25 ms) so a slow
/// cold bake doesn't close the overlay before `complete()` sends the gate.
const GO_TIMEOUT: Duration = Duration::from_millis(8_000);
/// One frame of slack after the paint gate before the region starts moving.
const PAINT_FLOOR_MS: u64 = 16;

/// Direction of the circular wipe.
///
/// [`Direction::Forward`] keeps the frozen old frame full-size while a circular
/// hole grows from the origin until the new theme has replaced it. [`Reverse`]
/// shows the old frame as a shrinking ellipse.
///
/// [`Reverse`]: Direction::Reverse
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Forward,
    Reverse,
}

impl Direction {
    /// Dark grows into view; light collapses the old dark frame instead.
    pub fn for_target(dark: bool) -> Self {
        if dark { Self::Forward } else { Self::Reverse }
    }

    fn radius(self, elapsed_ms: f64, max_radius: f32) -> f32 {
        match self {
            Self::Forward => reveal_radius(elapsed_ms, DURATION_MS, max_radius),
            Self::Reverse => collapse_radius(elapsed_ms, DURATION_MS, max_radius),
        }
    }

    fn plan(self, geom: &Geometry, radius: f32) -> Plan {
        match self {
            Self::Forward => forward_plan(geom, radius),
            Self::Reverse => reverse_plan(geom, radius),
        }
    }

    fn initial_plan(self, geom: &Geometry) -> Plan {
        match self {
            Self::Forward => Plan::WindowRect,
            Self::Reverse => reverse_plan(geom, geom.max_radius),
        }
    }
}

// ---------------------------------------------------------------------------
// Pure geometry (ported from `rust/spikes/s4-iris/src/region.rs`).
// ---------------------------------------------------------------------------

// The original reveal uses the CSS `ease-in-out` keyword, not the UI token.
const BEZIER_X1: f64 = 0.42;
const BEZIER_Y1: f64 = 0.0;
const BEZIER_X2: f64 = 0.58;
const BEZIER_Y2: f64 = 1.0;

fn bezier_coord(t: f64, p1: f64, p2: f64) -> f64 {
    let mt = 1.0 - t;
    3.0 * mt * mt * t * p1 + 3.0 * mt * t * t * p2 + t * t * t
}

/// Evaluate CSS `ease-in-out` at progress `t` in 0..=1.
pub fn ease_in_out(t: f64) -> f64 {
    let x = t.clamp(0.0, 1.0);
    if x <= 0.0 {
        return 0.0;
    }
    if x >= 1.0 {
        return 1.0;
    }
    let mut lo = 0.0;
    let mut hi = 1.0;
    for _ in 0..48 {
        let mid = 0.5 * (lo + hi);
        if bezier_coord(mid, BEZIER_X1, BEZIER_X2) < x {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    bezier_coord(0.5 * (lo + hi), BEZIER_Y1, BEZIER_Y2)
}

fn progress(elapsed_ms: f64, duration_ms: f64) -> f64 {
    if duration_ms <= 0.0 {
        1.0
    } else {
        (elapsed_ms / duration_ms).clamp(0.0, 1.0)
    }
}

/// Growing hole radius (forward): 0 at t=0, max at t=duration.
pub fn reveal_radius(elapsed_ms: f64, duration_ms: f64, max_radius: f32) -> f32 {
    (f64::from(max_radius) * ease_in_out(progress(elapsed_ms, duration_ms))) as f32
}

/// Shrinking overlay radius (reverse): max at t=0, 0 at t=duration.
pub fn collapse_radius(elapsed_ms: f64, duration_ms: f64, max_radius: f32) -> f32 {
    (f64::from(max_radius) * (1.0 - ease_in_out(progress(elapsed_ms, duration_ms)))) as f32
}

/// Distance from `origin` to the farthest window corner, plus the 2 px margin.
pub fn max_corner_radius(width: f32, height: f32, origin_x: f32, origin_y: f32) -> f32 {
    let corners = [
        (0.0f32, 0.0f32),
        (width, 0.0),
        (0.0, height),
        (width, height),
    ];
    let farthest = corners
        .iter()
        .map(|(x, y)| (x - origin_x).hypot(y - origin_y))
        .fold(0.0f32, f32::max);
    farthest + MAX_RADIUS_MARGIN
}

/// Physical-pixel overlay geometry. `origin_*` is the button centre in pixels
/// relative to the overlay client origin (what `SetWindowRgn` expects).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Geometry {
    pub width: i32,
    pub height: i32,
    pub origin_x: f32,
    pub origin_y: f32,
    pub max_radius: f32,
    corner_radius: i32,
    composited_corners: bool,
}

impl Geometry {
    pub fn new(width: i32, height: i32, origin_x: f32, origin_y: f32) -> Self {
        Self {
            width,
            height,
            origin_x,
            origin_y,
            corner_radius: 0,
            composited_corners: false,
            max_radius: max_corner_radius(
                width.max(0) as f32,
                height.max(0) as f32,
                origin_x,
                origin_y,
            ),
        }
    }
}

/// Convert the logical (GPUI px) theme-button centre through the main HWND DPI
/// scale and clamp it inside the client rect.
pub fn physical_origin(origin: (f32, f32), scale: f32, width: i32, height: i32) -> (f32, f32) {
    let max_x = width.max(0) as f32;
    let max_y = height.max(0) as f32;
    (
        (origin.0 * scale).clamp(0.0, max_x),
        (origin.1 * scale).clamp(0.0, max_y),
    )
}

/// One frame's window-region instruction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Plan {
    /// Nothing of the overlay remains visible (hide it).
    Empty,
    /// Whole window rectangle (overlay fully visible).
    WindowRect,
    /// Window rectangle minus a circular hole (forward).
    DiffEllipse { cx: i32, cy: i32, r: i32 },
    /// Circular visible region (reverse).
    Ellipse { cx: i32, cy: i32, r: i32 },
}

impl Plan {
    /// Point-membership helper used by the region/area tests.
    #[cfg(test)]
    fn contains(&self, geom: &Geometry, x: f32, y: f32) -> bool {
        let in_window = x >= 0.0 && y >= 0.0 && x < geom.width as f32 && y < geom.height as f32;
        match *self {
            Plan::Empty => false,
            Plan::WindowRect => in_window,
            Plan::DiffEllipse { cx, cy, r } => {
                in_window && (x - cx as f32).hypot(y - cy as f32) > r as f32
            }
            Plan::Ellipse { cx, cy, r } => (x - cx as f32).hypot(y - cy as f32) <= r as f32,
        }
    }
}

/// Forward frame plan: full rect minus a growing hole.
pub fn forward_plan(geom: &Geometry, radius: f32) -> Plan {
    if geom.width <= 0 || geom.height <= 0 {
        return Plan::Empty;
    }
    if radius <= 0.01 {
        return Plan::WindowRect;
    }
    if radius + 0.5 >= geom.max_radius {
        return Plan::Empty;
    }
    Plan::DiffEllipse {
        cx: geom.origin_x.round() as i32,
        cy: geom.origin_y.round() as i32,
        r: radius.round().max(1.0) as i32,
    }
}

/// Reverse frame plan: shrinking visible ellipse.
pub fn reverse_plan(geom: &Geometry, radius: f32) -> Plan {
    if geom.width <= 0 || geom.height <= 0 || radius <= 0.5 {
        return Plan::Empty;
    }
    Plan::Ellipse {
        cx: geom.origin_x.round() as i32,
        cy: geom.origin_y.round() as i32,
        r: radius.round().max(1.0) as i32,
    }
}

/// Number of region updates for a duration at a cadence, including t=0 and t=duration.
pub fn frame_count(duration_ms: f64, fps: f64) -> u32 {
    if duration_ms <= 0.0 || fps <= 0.0 {
        return 1;
    }
    (duration_ms / 1_000.0 * fps).round() as u32 + 1
}

/// Chosen execution path for a reveal request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StartPath {
    /// Overlay is live; switch under it and animate.
    Reveal,
    /// Capture / overlay unavailable; toggle immediately.
    InstantToggle,
}

/// Pure fallback decision: any missing prerequisite means an instant switch.
pub fn select_path(main_visible: bool, captured: bool, overlay_ready: bool) -> StartPath {
    if main_visible && captured && overlay_ready {
        StartPath::Reveal
    } else {
        StartPath::InstantToggle
    }
}

/// Fallback origin used by `--theme-toggle-after` (theme button centre at the
/// right edge of the 88 px header, in logical px).
pub fn header_origin(window_width_logical: f32, ui_scale: f32) -> (f32, f32) {
    let zoom = 0.8 * ui_scale;
    (window_width_logical - 190.0 * zoom, 44.0 * zoom)
}

// ---------------------------------------------------------------------------
// Screen rectangles / crop math (mirrors vxe-qa's proven WGC path).
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct RectI {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

impl RectI {
    fn width(&self) -> i32 {
        self.right - self.left
    }

    fn height(&self) -> i32 {
        self.bottom - self.top
    }

    fn is_empty(&self) -> bool {
        self.right <= self.left || self.bottom <= self.top
    }

    fn center(&self) -> (i32, i32) {
        (self.left + self.width() / 2, self.top + self.height() / 2)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct CropRect {
    left: u32,
    top: u32,
    right: u32,
    bottom: u32,
}

impl CropRect {
    fn width(&self) -> u32 {
        self.right - self.left
    }

    fn height(&self) -> u32 {
        self.bottom - self.top
    }
}

fn intersect(a: RectI, b: RectI) -> Option<RectI> {
    let left = a.left.max(b.left);
    let top = a.top.max(b.top);
    let right = a.right.min(b.right);
    let bottom = a.bottom.min(b.bottom);
    if left >= right || top >= bottom {
        None
    } else {
        Some(RectI {
            left,
            top,
            right,
            bottom,
        })
    }
}

fn scale_floor(value: u64, source: u64, target: u64) -> u64 {
    (u128::from(value) * u128::from(target) / u128::from(source)) as u64
}

fn scale_ceil(value: u64, source: u64, target: u64) -> u64 {
    let numerator = u128::from(value) * u128::from(target) + u128::from(source) - 1;
    (numerator / u128::from(source)) as u64
}

/// Maps the window rectangle into the monitor frame (scaling for rotated displays).
fn crop_for_frame(
    window: RectI,
    monitor: RectI,
    frame_width: u32,
    frame_height: u32,
) -> Result<CropRect, String> {
    if frame_width == 0 || frame_height == 0 {
        return Err("captured frame has zero width or height".into());
    }
    if monitor.is_empty() {
        return Err("monitor rectangle is empty".into());
    }
    let clipped = intersect(window, monitor)
        .ok_or_else(|| format!("window {window:?} does not overlap monitor {monitor:?}"))?;
    let local_left = (i64::from(clipped.left) - i64::from(monitor.left)) as u64;
    let local_top = (i64::from(clipped.top) - i64::from(monitor.top)) as u64;
    let local_right = (i64::from(clipped.right) - i64::from(monitor.left)) as u64;
    let local_bottom = (i64::from(clipped.bottom) - i64::from(monitor.top)) as u64;
    let source_width = monitor.width() as u64;
    let source_height = monitor.height() as u64;
    let target_width = u64::from(frame_width);
    let target_height = u64::from(frame_height);
    let left = scale_floor(local_left, source_width, target_width).min(target_width) as u32;
    let top = scale_floor(local_top, source_height, target_height).min(target_height) as u32;
    let right = scale_ceil(local_right, source_width, target_width).min(target_width) as u32;
    let bottom = scale_ceil(local_bottom, source_height, target_height).min(target_height) as u32;
    if right <= left || bottom <= top {
        return Err("crop collapsed to an empty rectangle".into());
    }
    Ok(CropRect {
        left,
        top,
        right,
        bottom,
    })
}

fn window_rect(hwnd_value: isize) -> Option<RectI> {
    let mut rect = RECT::default();
    let dwm = unsafe {
        DwmGetWindowAttribute(
            HWND(hwnd_value as *mut c_void),
            DWMWA_EXTENDED_FRAME_BOUNDS,
            &mut rect as *mut RECT as *mut c_void,
            std::mem::size_of::<RECT>() as u32,
        )
    };
    if dwm.is_err() || rect.right <= rect.left || rect.bottom <= rect.top {
        rect = RECT::default();
        unsafe { GetWindowRect(HWND(hwnd_value as *mut c_void), &mut rect) }.ok()?;
    }
    let bounds = RectI {
        left: rect.left,
        top: rect.top,
        right: rect.right,
        bottom: rect.bottom,
    };
    (!bounds.is_empty()).then_some(bounds)
}

/// Main client rect in screen pixels, the area the overlay must cover 1:1.
fn client_screen_rect(hwnd_value: isize) -> Option<RectI> {
    let hwnd = HWND(hwnd_value as *mut c_void);
    let mut rect = RECT::default();
    unsafe { GetClientRect(hwnd, &mut rect) }.ok()?;
    let mut origin = POINT { x: 0, y: 0 };
    let ok = unsafe { ClientToScreen(hwnd, &mut origin) };
    if !ok.as_bool() || rect.right <= rect.left || rect.bottom <= rect.top {
        return None;
    }
    Some(RectI {
        left: origin.x,
        top: origin.y,
        right: origin.x + (rect.right - rect.left),
        bottom: origin.y + (rect.bottom - rect.top),
    })
}

// ---------------------------------------------------------------------------
// WGC capture of the frozen frame
// ---------------------------------------------------------------------------

struct FrameData {
    width: u32,
    height: u32,
    /// Tightly packed BGRA (directly paintable by GDI `StretchDIBits`).
    bgra: Vec<u8>,
    composited_corners: bool,
}

struct CaptureFlags {
    window: RectI,
    monitor: RectI,
    sender: Sender<FrameData>,
}

struct FrameCapture {
    flags: CaptureFlags,
    sent: bool,
}

impl GraphicsCaptureApiHandler for FrameCapture {
    type Flags = CaptureFlags;
    type Error = Box<dyn std::error::Error + Send + Sync>;

    fn new(context: Context<Self::Flags>) -> Result<Self, Self::Error> {
        Ok(Self {
            flags: context.flags,
            sent: false,
        })
    }

    fn on_frame_arrived(
        &mut self,
        frame: &mut Frame,
        capture_control: InternalCaptureControl,
    ) -> Result<(), Self::Error> {
        if self.sent {
            capture_control.stop();
            return Ok(());
        }
        self.sent = true;
        let frame_width = frame.width();
        let frame_height = frame.height();
        let color_format = frame.color_format();
        let crop = crop_for_frame(
            self.flags.window,
            self.flags.monitor,
            frame_width,
            frame_height,
        )
        .map_err(std::io::Error::other)?;
        let mut buffer = frame.buffer_crop(crop.left, crop.top, crop.right, crop.bottom)?;
        let width = buffer.width();
        let height = buffer.height();
        if width != crop.width() || height != crop.height() {
            return Err(Box::new(std::io::Error::other(
                "cropped frame size differs from the requested window rect",
            )));
        }
        let raw = buffer.as_nopadding_buffer()?;
        let mut bgra = raw.to_vec();
        match color_format {
            ColorFormat::Bgra8 => {}
            ColorFormat::Rgba8 => {
                for pixel in bgra.as_chunks_mut::<4>().0 {
                    pixel.swap(0, 2);
                }
            }
            ColorFormat::Rgba16F => {
                return Err(Box::new(std::io::Error::other(
                    "Rgba16F frames are not supported",
                )));
            }
        }
        let _ = self.flags.sender.send(FrameData {
            width,
            height,
            bgra,
            composited_corners: true,
        });
        capture_control.stop();
        Ok(())
    }
}

fn select_monitor(window: RectI) -> Option<(Monitor, RectI)> {
    let (x, y) = window.center();
    let hmonitor: HMONITOR = unsafe { MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST) };
    if hmonitor.is_invalid() {
        return None;
    }
    let mut info = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    if !unsafe { GetMonitorInfoW(hmonitor, &mut info) }.as_bool() {
        return None;
    }
    let bounds = RectI {
        left: info.rcMonitor.left,
        top: info.rcMonitor.top,
        right: info.rcMonitor.right,
        bottom: info.rcMonitor.bottom,
    };
    if bounds.is_empty() {
        return None;
    }
    Some((Monitor::from_raw_hmonitor(hmonitor.0), bounds))
}

/// Border settings tried in order when capturing the monitor.
///
/// `WithoutBorder` suppresses the yellow capture border Windows draws around
/// the captured monitor, but it calls the Win11-only `SetIsBorderRequired` API
/// and fails on Win10. `Default` is the always-available fallback.
fn border_setting_candidates() -> [DrawBorderSettings; 2] {
    [
        DrawBorderSettings::WithoutBorder,
        DrawBorderSettings::Default,
    ]
}

pub(crate) fn landing_backdrop(
    hwnd: isize,
    source: [f32; 4],
) -> Option<std::sync::Arc<gpui::RenderImage>> {
    let origin = Surface::from_raw(hwnd).outer_rect()?;
    let [x, y, w, h] = source.map(|v| v.round() as i32);
    let frame = capture_main_window_gdi(hwnd)?;
    let patch = frame.opaque_patch(x - origin.left, y - origin.top, w, h)?;
    Some(std::sync::Arc::new(gpui::RenderImage::new(vec![
        image::Frame::new(patch),
    ])))
}

impl FrameData {
    fn opaque_patch(&self, x: i32, y: i32, w: i32, h: i32) -> Option<image::RgbaImage> {
        if x < 0
            || y < 0
            || w <= 0
            || h <= 0
            || x.checked_add(w)? > self.width as i32
            || y.checked_add(h)? > self.height as i32
        {
            return None;
        }
        let mut patch = image::RgbaImage::new(w as u32, h as u32);
        let stride = self.width as usize * 4;
        for (row, dst) in patch.as_mut().chunks_exact_mut(w as usize * 4).enumerate() {
            let start = (y as usize + row) * stride + x as usize * 4;
            dst.copy_from_slice(self.bgra.get(start..start + dst.len())?);
        }
        if !patch.pixels().any(|p| p[0] | p[1] | p[2] != 0) {
            return None;
        }
        for pixel in patch.pixels_mut() {
            pixel[3] = 255;
        }
        Some(patch)
    }
}

/// Freeze the main client area with GDI instead of Windows Graphics Capture.
/// WGC draws a yellow border around the captured monitor on Win10 19045 and
/// cannot disable it (`BorderConfigUnsupported`); `PrintWindow` has no border.
fn capture_main_window_gdi(hwnd_value: isize) -> Option<FrameData> {
    unsafe {
        let hwnd = HWND(hwnd_value as *mut std::ffi::c_void);
        let mut client = RECT::default();
        GetClientRect(hwnd, &mut client).ok()?;
        let width = (client.right - client.left).max(0) as u32;
        let height = (client.bottom - client.top).max(0) as u32;
        if width == 0 || height == 0 {
            return None;
        }
        let hdc = CreateCompatibleDC(None);
        if hdc.0.is_null() {
            return None;
        }
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width as i32,
                biHeight: -(height as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            bmiColors: [Default::default()],
        };
        let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
        let bitmap = CreateDIBSection(Some(hdc), &info, DIB_RGB_COLORS, &mut bits, None, 0).ok()?;
        if bits.is_null() {
            let _ = DeleteObject(HGDIOBJ(bitmap.0));
            let _ = DeleteDC(hdc);
            return None;
        }
        let previous = SelectObject(hdc, HGDIOBJ(bitmap.0));
        let painted = PrintWindow(hwnd.0, hdc.0, 2) != 0;
        let mut bgra = if painted {
            std::slice::from_raw_parts(bits.cast::<u8>(), (width * height * 4) as usize).to_vec()
        } else {
            Vec::new()
        };
        // PrintWindow can leave the last physical column/row unpainted (black) on
        // some DPI/backdrop combinations; clamp those edges to their neighbours
        // so the frozen frame never shows a black hairline during the reveal.
        if bgra.len() == (width * height * 4) as usize && width > 2 && height > 2 {
            let stride = (width as usize) * 4;
            for y in 0..height as usize {
                let row = y * stride;
                let last = row + (width as usize - 1) * 4;
                let prev = row + (width as usize - 2) * 4;
                for channel in 0..4 {
                    bgra[last + channel] = bgra[prev + channel];
                }
            }
            let last_row = (height as usize - 1) * stride;
            for x in 0..stride {
                bgra[last_row + x] = bgra[last_row - stride + x];
            }
        }
        SelectObject(hdc, previous);
        let _ = DeleteObject(HGDIOBJ(bitmap.0));
        let _ = DeleteDC(hdc);
        if bgra.is_empty() {
            None
        } else {
            Some(FrameData {
                width,
                height,
                bgra,
                composited_corners: false,
            })
        }
    }
}

/// Freeze the main client area straight from the screen. Unlike `PrintWindow`
/// this keeps the real desktop pixels outside the rounded corners and exact
/// edge colours at fractional DPI, so the clipped overlay never shows black
/// corner/rim remnants.
fn capture_main_window_screen(hwnd_value: isize) -> Option<FrameData> {
    unsafe {
        let rect = client_screen_rect(hwnd_value)?;
        let width = rect.width() as u32;
        let height = rect.height() as u32;
        if width == 0 || height == 0 {
            return None;
        }
        let screen = GetDC(None);
        if screen.0.is_null() {
            return None;
        }
        let dc = CreateCompatibleDC(Some(screen));
        if dc.0.is_null() {
            let _ = ReleaseDC(None, screen);
            return None;
        }
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width as i32,
                biHeight: -(height as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            bmiColors: [Default::default()],
        };
        let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
        let bitmap = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0).ok();
        let frame = bitmap.and_then(|bitmap| {
            if bits.is_null() {
                let _ = DeleteObject(HGDIOBJ(bitmap.0));
                return None;
            }
            let previous = SelectObject(dc, HGDIOBJ(bitmap.0));
            let copied = BitBlt(
                dc,
                0,
                0,
                width as i32,
                height as i32,
                Some(screen),
                rect.left,
                rect.top,
                SRCCOPY,
            )
            .is_ok();
            let bgra = if copied {
                std::slice::from_raw_parts(bits.cast::<u8>(), (width * height * 4) as usize)
                    .to_vec()
            } else {
                Vec::new()
            };
            SelectObject(dc, previous);
            let _ = DeleteObject(HGDIOBJ(bitmap.0));
            (!bgra.is_empty()).then_some(FrameData {
                width,
                height,
                bgra,
                composited_corners: true,
            })
        });
        let _ = DeleteDC(dc);
        let _ = ReleaseDC(None, screen);
        frame
    }
}

fn capture_main_window(hwnd_value: isize) -> Option<FrameData> {
    if let Some(frame) = capture_main_window_screen(hwnd_value) {
        println!("[theme] capture source=screen");
        return Some(frame);
    }
    if let Some(frame) = capture_main_window_gdi(hwnd_value) {
        println!("[theme] capture source=printwindow");
        return Some(frame);
    }
    let window = window_rect(hwnd_value)?;
    let (monitor, monitor_rect) = select_monitor(window)?;
    intersect(window, monitor_rect)?;

    // Try border-free capture first, then fall back only if session creation
    // fails (e.g. `WithoutBorder` is unsupported on Win10). Frame handling is
    // unchanged: same monitor, same timeout, stop after the first frame.
    for border in border_setting_candidates() {
        let (sender, receiver) = mpsc::channel::<FrameData>();
        let settings = Settings::new(
            monitor,
            CursorCaptureSettings::WithoutCursor,
            border,
            SecondaryWindowSettings::Default,
            MinimumUpdateIntervalSettings::Default,
            DirtyRegionSettings::Default,
            ColorFormat::Bgra8,
            CaptureFlags {
                window,
                monitor: monitor_rect,
                sender,
            },
        );
        let control = match FrameCapture::start_free_threaded(settings) {
            Ok(control) => control,
            Err(error) => {
                println!("[theme] capture border={border:?} unavailable: {error:?}");
                continue;
            }
        };
        println!("[theme] capture border={border:?}");
        return match receiver.recv_timeout(CAPTURE_TIMEOUT) {
            Ok(frame) => {
                let _ = control.wait();
                Some(frame)
            }
            Err(_) => {
                let _ = control.stop();
                None
            }
        };
    }
    None
}

// ---------------------------------------------------------------------------
// Raw Win32 overlay
// ---------------------------------------------------------------------------

struct OverlayState {
    width: u32,
    height: u32,
    bgra: Vec<u8>,
}

struct OverlaySpec {
    main_hwnd: isize,
    origin: (f32, f32),
    direction: Direction,
}

/// Only one reveal may run at a time (a second click toggles instantly).
static REVEAL_ACTIVE: AtomicBool = AtomicBool::new(false);

struct ActiveGuard;

impl ActiveGuard {
    fn acquire() -> Option<Self> {
        REVEAL_ACTIVE
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .ok()
            .map(|_| Self)
    }
}

impl Drop for ActiveGuard {
    fn drop(&mut self) {
        REVEAL_ACTIVE.store(false, Ordering::SeqCst);
    }
}

/// Sender used by [`begin_animation`]; owned by the single active reveal.
static GO_TX: Mutex<Option<Sender<bool>>> = Mutex::new(None);

/// Let the overlay worker start the 750 ms region animation. The caller invokes
/// this once the main view has painted the new theme under the frozen frame.
pub fn begin_animation() {
    let sender = GO_TX
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .take();
    if let Some(sender) = sender {
        let _ = sender.send(true);
    }
}

/// A reveal whose overlay thread is starting: the caller awaits [`Self::ready_rx`]
/// off the foreground thread, then [`complete`]s or [`abort`]s. Splitting the
/// handshake out of the capture keeps the UI message pump running while the
/// overlay window is created (a blocking wait here used to show the Windows
/// busy cursor over the frozen frame).
pub struct PreparedReveal {
    /// `true` once the overlay is on screen covering the frozen frame.
    pub ready_rx: Receiver<bool>,
    /// Pass to [`complete`] / [`abort`] once readiness is known.
    pub go_tx: Sender<bool>,
}

/// Capture the old frame and spawn the overlay worker without blocking. Returns
/// `None` when the reveal cannot start, so the caller can toggle instantly.
pub fn prepare(
    main_hwnd: isize,
    origin: (f32, f32),
    direction: Direction,
) -> Option<PreparedReveal> {
    let guard = ActiveGuard::acquire().or_else(|| {
        println!("[theme] reveal already running");
        None
    })?;
    let surface = Surface::from_raw(main_hwnd);
    let main_visible = surface.is_valid()
        && surface.is_visible()
        && !unsafe { IsIconic(HWND(main_hwnd as *mut c_void)) }.as_bool();
    if select_path(main_visible, true, true) == StartPath::InstantToggle {
        println!("[theme] main window not visible; instant toggle");
        return None;
    }
    // Capture + geometry + window creation all happen on the worker thread so
    // the foreground message pump never stalls (a synchronous screen capture
    // here was enough to surface the Windows busy cursor).
    let (ready_tx, ready_rx) = mpsc::channel::<bool>();
    let (go_tx, go_rx) = mpsc::channel::<bool>();
    let spec = OverlaySpec {
        main_hwnd,
        origin,
        direction,
    };
    let spawned = std::thread::Builder::new()
        .name("vxe-theme-reveal".into())
        .spawn(move || overlay_thread(spec, guard, ready_tx, go_rx));
    if spawned.is_err() {
        println!("[theme] overlay thread spawn failed; instant toggle");
        return None;
    }
    Some(PreparedReveal { ready_rx, go_tx })
}

/// The overlay is live and the new theme is baked: run `switch` under the frozen
/// frame, then animate once the caller calls [`begin_animation`].
pub fn complete(go_tx: Sender<bool>, switch: impl FnOnce()) {
    *GO_TX
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(go_tx);
    switch();
}

/// Dismiss the overlay without switching (readiness or pre-bake failed).
pub fn abort(go_tx: Sender<bool>) {
    let _ = go_tx.send(false);
}

fn overlay_thread(spec: OverlaySpec, guard: ActiveGuard, ready: Sender<bool>, go: Receiver<bool>) {
    let _guard = guard;
    let _timer = TimerResolutionGuard::new();
    unsafe { run_overlay(spec, ready, go) }
}

unsafe fn run_overlay(spec: OverlaySpec, ready: Sender<bool>, go: Receiver<bool>) {
    let OverlaySpec {
        main_hwnd,
        origin,
        direction,
    } = spec;
    let Some(rect) = client_screen_rect(main_hwnd) else {
        println!("[theme] main client rect unavailable; overlay aborted");
        let _ = ready.send(false);
        return;
    };
    let Some(frame) = capture_main_window(main_hwnd) else {
        println!("[theme] capture failed; overlay aborted");
        let _ = ready.send(false);
        return;
    };
    let scale = Surface::from_raw(main_hwnd).scale_factor().max(0.1);
    let origin_px = physical_origin(origin, scale, rect.width(), rect.height());
    let mut geom = Geometry::new(rect.width(), rect.height(), origin_px.0, origin_px.1);
    geom.composited_corners = frame.composited_corners;
    geom.corner_radius = (vxe_ui::metrics::MAIN_CORNER_RADIUS * rect.width() as f32
        / vxe_ui::metrics::MAIN_LOGICAL_WIDTH)
        .ceil() as i32;
    println!(
        "[theme] captured {}x{} scale={scale:.2} origin=({:.1},{:.1})->({:.1},{:.1}) max_radius={:.1}",
        frame.width,
        frame.height,
        origin.0,
        origin.1,
        geom.origin_x,
        geom.origin_y,
        geom.max_radius
    );
    let Some(hinst) = GetModuleHandleW(None)
        .ok()
        .map(|module| HINSTANCE(module.0))
    else {
        let _ = ready.send(false);
        return;
    };
    ensure_overlay_class(hinst);

    let state = Box::into_raw(Box::new(OverlayState {
        width: frame.width,
        height: frame.height,
        bgra: frame.bgra,
    }));
    let ex_style = WINDOW_EX_STYLE(
        WS_EX_TOPMOST.0 | WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0 | WS_EX_TRANSPARENT.0,
    );
    let class_name: Vec<u16> = OVERLAY_CLASS_NAME.encode_utf16().chain(Some(0)).collect();
    let title: Vec<u16> = "VXE theme reveal".encode_utf16().chain(Some(0)).collect();
    let created = CreateWindowExW(
        ex_style,
        windows::core::PCWSTR(class_name.as_ptr()),
        windows::core::PCWSTR(title.as_ptr()),
        WS_POPUP,
        rect.left,
        rect.top,
        rect.width(),
        rect.height(),
        None,
        None,
        Some(hinst),
        Some(state as *const c_void),
    );
    let overlay = match created {
        Ok(overlay) => overlay,
        Err(_) => {
            drop(Box::from_raw(state));
            let _ = ready.send(false);
            return;
        }
    };

    apply_region(overlay, &geom, &direction.initial_plan(&geom));
    if direction.initial_plan(&geom) != Plan::Empty {
        let _ = ShowWindow(overlay, SW_SHOWNOACTIVATE);
    }
    let _ = SetWindowPos(
        overlay,
        Some(HWND_TOPMOST),
        0,
        0,
        0,
        0,
        SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
    );
    let _ = UpdateWindow(overlay);
    if ready.send(true).is_err() {
        destroy_overlay(overlay, state);
        return;
    }

    // Wait for the paint gate while keeping the frozen frame composed.
    match go.recv_timeout(GO_TIMEOUT) {
        Ok(true) => {}
        Ok(false) => {
            println!("[theme] reveal cancelled; overlay closed");
            destroy_overlay(overlay, state);
            return;
        }
        Err(_) => {
            println!("[theme] paint gate timed out; overlay closed");
            destroy_overlay(overlay, state);
            return;
        }
    }
    wait_with_pump(PAINT_FLOOR_MS);

    let interval_ms = 1_000.0 / FPS;
    let frames = frame_count(DURATION_MS, FPS);
    let started = Instant::now();
    let mut previous_ms = 0.0f64;
    let mut max_dt_ms = 0.0f64;
    let mut applied = 0u32;
    let mut aborted = false;
    for index in 0..frames {
        wait_until(started, f64::from(index) * interval_ms);
        let elapsed_ms = started.elapsed().as_secs_f64() * 1_000.0;
        max_dt_ms = max_dt_ms.max(elapsed_ms - previous_ms);
        previous_ms = elapsed_ms;
        let main = HWND(main_hwnd as *mut c_void);
        if !IsWindow(Some(main)).as_bool()
            || !IsWindowVisible(main).as_bool()
            || IsIconic(main).as_bool()
            || client_screen_rect(main_hwnd) != Some(rect)
        {
            aborted = true;
            break;
        }
        let radius = direction.radius(elapsed_ms, geom.max_radius);
        let plan = direction.plan(&geom, radius);
        // `Empty` hides the overlay but the clock still runs to the full
        // 750 ms so a nominal 46-frame timeline is always delivered.
        apply_region(overlay, &geom, &plan);
        pump_messages();
        applied += 1;
    }
    let wall_ms = started.elapsed().as_secs_f64() * 1_000.0;
    destroy_overlay(overlay, state);
    // The wiped frame can leave a one-pixel stale rim at fractional DPI if the
    // compositor keeps the previous surface edges; force one full client repaint.
    Surface::from_raw(main_hwnd).invalidate();
    println!(
        "[theme] reveal done direction={direction:?} frames={applied}/{frames} wall_ms={wall_ms:.1} max_dt_ms={max_dt_ms:.2} aborted={aborted}"
    );
}

unsafe fn destroy_overlay(overlay: HWND, state: *mut OverlayState) {
    let _ = ShowWindow(overlay, SW_HIDE);
    let _ = DestroyWindow(overlay);
    drop(Box::from_raw(state));
}

const OVERLAY_CLASS_NAME: &str = "VxeThemeRevealOverlay";

unsafe fn ensure_overlay_class(hinst: HINSTANCE) {
    static REGISTERED: AtomicBool = AtomicBool::new(false);
    if REGISTERED.load(Ordering::Relaxed) {
        return;
    }
    let class_name: Vec<u16> = OVERLAY_CLASS_NAME.encode_utf16().chain(Some(0)).collect();
    let class = WNDCLASSW {
        style: CS_HREDRAW | CS_VREDRAW,
        lpfnWndProc: Some(overlay_wndproc),
        cbClsExtra: 0,
        cbWndExtra: 0,
        hInstance: hinst,
        hIcon: Default::default(),
        hCursor: Default::default(),
        hbrBackground: Default::default(),
        lpszMenuName: windows::core::PCWSTR::null(),
        lpszClassName: windows::core::PCWSTR(class_name.as_ptr()),
    };
    if RegisterClassW(&class) != 0 {
        REGISTERED.store(true, Ordering::Relaxed);
    }
}

unsafe extern "system" fn overlay_wndproc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_NCCREATE => {
            let create = &*(lparam.0 as *const CREATESTRUCTW);
            SetWindowLongPtrW(window, GWLP_USERDATA, create.lpCreateParams as isize);
            LRESULT(1)
        }
        WM_NCHITTEST => LRESULT(HTTRANSPARENT as isize),
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => {
            let state = &*(GetWindowLongPtrW(window, GWLP_USERDATA) as *const OverlayState);
            let mut paint = PAINTSTRUCT::default();
            let hdc = BeginPaint(window, &mut paint);
            if state.width > 0 && state.height > 0 && !state.bgra.is_empty() {
                let mut client = RECT::default();
                let _ = GetClientRect(window, &mut client);
                let info = BITMAPINFO {
                    bmiHeader: BITMAPINFOHEADER {
                        biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                        biWidth: state.width as i32,
                        biHeight: -(state.height as i32),
                        biPlanes: 1,
                        biBitCount: 32,
                        biCompression: BI_RGB.0,
                        ..Default::default()
                    },
                    ..Default::default()
                };
                let _ = StretchDIBits(
                    hdc,
                    0,
                    0,
                    client.right,
                    client.bottom,
                    0,
                    0,
                    state.width as i32,
                    state.height as i32,
                    Some(state.bgra.as_ptr().cast()),
                    &info,
                    DIB_RGB_COLORS,
                    SRCCOPY,
                );
            }
            let _ = EndPaint(window, &paint);
            LRESULT(0)
        }
        WM_NCDESTROY => {
            SetWindowLongPtrW(window, GWLP_USERDATA, 0);
            DefWindowProcW(window, message, wparam, lparam)
        }
        _ => DefWindowProcW(window, message, wparam, lparam),
    }
}

unsafe fn apply_region(overlay: HWND, geom: &Geometry, plan: &Plan) {
    if let Some(region) = overlay_region(geom, geom.corner_radius, geom.composited_corners, plan) {
        apply(overlay, region);
    } else {
        let _ = ShowWindow(overlay, SW_HIDE);
    }
}

unsafe fn overlay_region(
    geom: &Geometry,
    corner_radius: i32,
    composited_corners: bool,
    plan: &Plan,
) -> Option<HRGN> {
    if *plan == Plan::Empty {
        return None;
    }
    let diameter = (2 * corner_radius).clamp(1, geom.width.min(geom.height).max(1));
    // GDI drops the last row and column for these bounds; keep the overlay client-sized.
    let full = if composited_corners {
        CreateRectRgn(0, 0, geom.width, geom.height)
    } else {
        CreateRoundRectRgn(
            0,
            0,
            geom.width.max(1).saturating_add(1),
            geom.height.max(1).saturating_add(1),
            diameter,
            diameter,
        )
    };
    if full.is_invalid() {
        return None;
    }
    let (cx, cy, r, mode) = match *plan {
        Plan::DiffEllipse { cx, cy, r } => (cx, cy, r, RGN_DIFF),
        Plan::Ellipse { cx, cy, r } => (cx, cy, r, RGN_AND),
        _ => return Some(full),
    };
    let circle = CreateEllipticRgn(cx - r, cy - r, cx + r, cy + r);
    let success =
        !circle.is_invalid() && CombineRgn(Some(full), Some(full), Some(circle), mode).0 != 0;
    delete_region(circle);
    if success {
        Some(full)
    } else {
        delete_region(full);
        None
    }
}

unsafe fn apply(overlay: HWND, region: windows::Win32::Graphics::Gdi::HRGN) {
    if region.is_invalid() {
        return;
    }
    if SetWindowRgn(overlay, Some(region), false) == 0 {
        delete_region(region);
    }
}

unsafe fn delete_region(region: windows::Win32::Graphics::Gdi::HRGN) {
    if !region.is_invalid() {
        let _ = DeleteObject(HGDIOBJ(region.0));
    }
}

unsafe fn pump_messages() {
    let mut message = MSG::default();
    while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
        let _ = TranslateMessage(&message);
        windows::Win32::UI::WindowsAndMessaging::DispatchMessageW(&message);
    }
}

/// Pump messages while waiting so the overlay keeps painting.
fn wait_with_pump(millis: u64) {
    let deadline = Instant::now() + Duration::from_millis(millis);
    while Instant::now() < deadline {
        unsafe { pump_messages() };
        std::thread::sleep(Duration::from_millis(2));
    }
    unsafe { pump_messages() };
}

/// Absolute-deadline pacing (sleep the bulk, spin the last 1.5 ms) so Windows'
/// timer quantum cannot stretch a 16.7 ms frame into 30 ms.
fn wait_until(started: Instant, target_ms: f64) {
    loop {
        let now_ms = started.elapsed().as_secs_f64() * 1_000.0;
        if now_ms >= target_ms {
            return;
        }
        let remaining = target_ms - now_ms;
        if remaining > 1.5 {
            std::thread::sleep(Duration::from_secs_f64((remaining - 1.5) / 1_000.0));
        } else {
            std::hint::spin_loop();
        }
    }
}

/// Raise the system timer resolution to 1 ms while a 60 fps animation runs.
struct TimerResolutionGuard;

impl TimerResolutionGuard {
    fn new() -> Self {
        unsafe {
            timeBeginPeriod(1);
        }
        Self
    }
}

impl Drop for TimerResolutionGuard {
    fn drop(&mut self) {
        unsafe {
            timeEndPeriod(1);
        }
    }
}

/// Logical width of the main client area through the HWND DPI scale.
fn logical_client_width(hwnd_value: isize) -> Option<f32> {
    let rect = client_screen_rect(hwnd_value)?;
    Some(rect.width() as f32 / Surface::from_raw(hwnd_value).scale_factor().max(0.1))
}

/// Theme-button centre used by `--theme-toggle-after` (logical window px).
pub fn debug_header_origin(main_hwnd: isize, ui_scale: f32) -> Option<(f32, f32)> {
    Some(header_origin(logical_client_width(main_hwnd)?, ui_scale))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn landing_patch_preserves_bgra_and_blocks_the_second_button() {
        let frame = FrameData {
            width: 2,
            height: 2,
            bgra: vec![0, 0, 0, 0, 20, 30, 40, 0, 1, 2, 3, 4, 50, 60, 70, 120],
            composited_corners: false,
        };
        assert_eq!(
            frame.opaque_patch(1, 0, 1, 2).unwrap().as_raw(),
            &[20, 30, 40, 255, 50, 60, 70, 255]
        );
        assert!(frame.opaque_patch(0, 0, 1, 1).is_none());
        assert!(frame.opaque_patch(-1, 0, 2, 1).is_none());
        assert!(frame.opaque_patch(1, 0, 2, 2).is_none());
    }

    fn close(a: f32, b: f32, tolerance: f32) -> bool {
        (a - b).abs() <= tolerance
    }

    fn sampled_visible_area(geom: &Geometry, plan: &Plan) -> u32 {
        let mut visible = 0u32;
        for y in 0..geom.height {
            for x in 0..geom.width {
                if plan.contains(geom, x as f32 + 0.5, y as f32 + 0.5) {
                    visible += 1;
                }
            }
        }
        visible
    }

    #[test]
    fn desktop_capture_keeps_the_already_composited_corner_pixels() {
        let mut geom = Geometry::new(832, 576, 680.0, 35.0);
        geom.corner_radius = 20;
        unsafe {
            use windows::Win32::Graphics::Gdi::PtInRegion;
            let region =
                overlay_region(&geom, 20, true, &Plan::WindowRect).expect("visible region");
            let actual =
                [(0, 0), (831, 575), (832, 575)].map(|(x, y)| PtInRegion(region, x, y).as_bool());
            delete_region(region);
            assert_eq!(actual, [true, true, false]);
        }
    }

    #[test]
    fn frozen_frame_region_excludes_window_corners_in_every_visible_phase() {
        let geom = Geometry::new(832, 576, 680.0, 35.0);
        for plan in [
            Plan::WindowRect,
            Plan::DiffEllipse {
                cx: 680,
                cy: 35,
                r: 10,
            },
            Plan::Ellipse {
                cx: 680,
                cy: 35,
                r: 1000,
            },
        ] {
            unsafe {
                let region = overlay_region(&geom, 19, false, &plan).expect("visible region");
                use windows::Win32::Graphics::Gdi::PtInRegion;
                assert!(!PtInRegion(region, 0, 0).as_bool(), "{plan:?}");
                assert!(!PtInRegion(region, 831, 575).as_bool(), "{plan:?}");
                let points = [
                    ((400, 300), true),
                    ((831, 288), true),
                    ((416, 575), true),
                    ((832, 288), false),
                    ((416, 576), false),
                ];
                let actual = points.map(|((x, y), _)| PtInRegion(region, x, y).as_bool());
                delete_region(region);
                assert_eq!(actual, points.map(|(_, inside)| inside), "{plan:?}");
            }
        }
    }

    #[test]
    fn radius_helpers_span_the_750_ms_timeline() {
        let max = 507.96f32;
        assert!(close(reveal_radius(0.0, DURATION_MS, max), 0.0, 1e-4));
        assert!(close(
            reveal_radius(DURATION_MS, DURATION_MS, max),
            max,
            1e-3
        ));
        assert!(close(
            reveal_radius(DURATION_MS / 2.0, DURATION_MS, max),
            max * 0.5,
            0.05
        ));
        assert!(close(collapse_radius(0.0, DURATION_MS, max), max, 1e-3));
        assert!(close(
            collapse_radius(DURATION_MS, DURATION_MS, max),
            0.0,
            1e-3
        ));
        assert!(close(
            collapse_radius(DURATION_MS / 2.0, DURATION_MS, max),
            max * 0.5,
            0.05
        ));
    }

    #[test]
    fn region_area_shrinks_as_the_forward_hole_grows() {
        let geom = Geometry::new(120, 90, 60.0, 45.0);
        let full = sampled_visible_area(&geom, &Plan::WindowRect);
        let early = sampled_visible_area(&geom, &forward_plan(&geom, geom.max_radius * 0.25));
        let mid = sampled_visible_area(&geom, &forward_plan(&geom, geom.max_radius * 0.55));
        let late = sampled_visible_area(&geom, &forward_plan(&geom, geom.max_radius * 0.85));
        assert!(early < full && mid < early && late < mid);
        assert_eq!(forward_plan(&geom, geom.max_radius), Plan::Empty);
        assert_eq!(forward_plan(&geom, 0.0), Plan::WindowRect);
        // Reverse starts with the whole window covered by the ellipse.
        let start = reverse_plan(&geom, geom.max_radius);
        assert_eq!(sampled_visible_area(&geom, &start), full);
        assert_eq!(reverse_plan(&geom, 0.0), Plan::Empty);
    }

    #[test]
    fn max_radius_hits_the_farthest_corner_plus_margin() {
        let expected = (832.0f32 - 100.0).hypot(576.0 - 100.0) + MAX_RADIUS_MARGIN;
        assert!(close(
            max_corner_radius(832.0, 576.0, 100.0, 100.0),
            expected,
            1e-3
        ));
        // Every corner lies inside a circle of the reported radius.
        let geom = Geometry::new(832, 576, 100.0, 100.0);
        for (x, y) in [(0.0, 0.0), (832.0, 0.0), (0.0, 576.0), (832.0, 576.0)] {
            assert!((x - geom.origin_x).hypot(y - geom.origin_y) <= geom.max_radius);
        }
    }

    #[test]
    fn direction_follows_the_target_theme() {
        assert_eq!(Direction::for_target(true), Direction::Forward);
        assert_eq!(Direction::for_target(false), Direction::Reverse);
        assert_eq!(
            Direction::Forward.initial_plan(&Geometry::new(64, 64, 32.0, 32.0)),
            Plan::WindowRect
        );
        assert!(matches!(
            Direction::Reverse.initial_plan(&Geometry::new(64, 64, 32.0, 32.0)),
            Plan::Ellipse { .. }
        ));
    }

    #[test]
    fn origin_is_scaled_and_clamped_into_the_client_rect() {
        assert_eq!(physical_origin((100.0, 50.0), 1.0, 832, 576), (100.0, 50.0));
        assert_eq!(
            physical_origin((100.0, 50.0), 1.25, 1040, 720),
            (125.0, 62.5)
        );
        assert_eq!(physical_origin((-30.0, -5.0), 1.0, 832, 576), (0.0, 0.0));
        assert_eq!(
            physical_origin((900.0, 700.0), 1.0, 832, 576),
            (832.0, 576.0)
        );
        // The debug flag uses the header theme-button centre.
        let (x, y) = header_origin(832.0, 1.0);
        assert!(close(x, 680.0, 1e-3));
        assert!(close(y, 35.2, 1e-3));
        let scaled = header_origin(1040.0, 1.25);
        assert!(close(scaled.0, 850.0, 1e-3));
        assert!(close(scaled.1, 44.0, 1e-3));
    }

    #[test]
    fn fallback_path_needs_a_visible_main_and_a_live_overlay() {
        assert_eq!(select_path(true, true, true), StartPath::Reveal);
        assert_eq!(select_path(false, true, true), StartPath::InstantToggle);
        assert_eq!(select_path(true, false, true), StartPath::InstantToggle);
        assert_eq!(select_path(true, true, false), StartPath::InstantToggle);
        assert_eq!(select_path(false, false, false), StartPath::InstantToggle);
    }

    #[test]
    fn border_candidates_prefer_without_border_then_fall_back_to_default() {
        assert_eq!(
            border_setting_candidates(),
            [
                DrawBorderSettings::WithoutBorder,
                DrawBorderSettings::Default,
            ]
        );
    }

    #[test]
    fn frame_count_is_46_for_750_ms_at_60_fps() {
        assert_eq!(frame_count(DURATION_MS, FPS), 46);
        assert_eq!(frame_count(DURATION_MS, 60.0), 46);
        assert_eq!(frame_count(1_000.0, 60.0), 61);
        assert_eq!(frame_count(0.0, 60.0), 1);
        assert!(close((1_000.0 / FPS) as f32, 16.6667, 1e-3));
        // The last frame lands on the 750 ms endpoint.
        assert!(close((45.0 * 1_000.0 / FPS) as f32, 750.0, 1e-3));
    }

    #[test]
    fn crop_math_matches_the_monitor_and_frame() {
        let monitor = RectI {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1080,
        };
        let window = RectI {
            left: 100,
            top: 50,
            right: 500,
            bottom: 450,
        };
        assert_eq!(
            crop_for_frame(window, monitor, 1920, 1080),
            Ok(CropRect {
                left: 100,
                top: 50,
                right: 500,
                bottom: 450
            })
        );
        assert!(crop_for_frame(window, monitor, 0, 1080).is_err());
        assert_eq!(intersect(window, monitor), Some(window));
    }
}
