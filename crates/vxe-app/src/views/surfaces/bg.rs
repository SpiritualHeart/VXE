//! Background-editor surface (Step 6B window, Step 7B persistence): 400 × 630.
//!
//! The preview
//! re-bakes the current wallpaper with the local draft (zoom / pan / blur / dim
//! / 90° rotation) whenever a control moves:
//!
//! * 保存 commits: writes the picked picture to `background.dat` (long edge
//!   3840, PNG/JPEG) on a worker thread, persists `bg_ratio` / `bg_dx` /
//!   `bg_dy` / `bg_blur` / `bg_dim` / `bg_rot` through
//!   [`AppState::save_background_settings`] and hides the window; a draft
//!   without a custom picture removes `background.dat` (built-in wallpaper);
//! * 取消 / close hide without writing; 重置 only clears the local draft (the
//!   staged picture removal is applied by the next 保存);
//! * opening the window loads the saved `background.dat` + `bg_*` values so the
//!   preview starts from the committed state.

use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::Duration;

use gpui::prelude::*;
use gpui::{
    Bounds, Context, Entity, FontWeight, Hsla, ImageSource, IntoElement, ObjectFit, RenderImage,
    ScrollHandle, SharedString, Subscription, Window, canvas, div, fill, img, point, px, size,
    solid_background,
};
use image::RgbaImage;
use serde_json::Value;
use vxe_core::events::ThemeId;
use vxe_core::surface::SurfaceId;
use vxe_ui::Theme;
use vxe_ui::glass::{self, BackgroundParams};
use vxe_ui::icons::LineIconName;
use vxe_ui::metrics::Metrics;
use vxe_ui::primitives::{
    ButtonSize, ControlStyle, HintTone, PillButtonVariant, RowSize, ScrollThumbGeometry,
    SegmentedOption, TextField, editable_stepper, icon_button, pill_button,
    pill_button_fill_compact, scroll_delta_px,
    scroll_thumb_geometry, segmented, setting_row, stepper, stepper_direction_for_wheel,
    text_field,
};
use vxe_ui::text::{FONT_BODY, TextSpec};
use vxe_ui::wallpaper::WallpaperParams;

use crate::services::images::{self, PreparedImage};
use crate::shell::shared_wallpaper;
use crate::state::{AppAction, AppState};
use crate::views::{AuxiliaryBackdrop, main_geometry, panel_extent, window_motion};

// ---------------------------------------------------------------------------
// Design geometry (400 × 630)
// ---------------------------------------------------------------------------

/// Design width.
pub const BG_WIDTH: f32 = 400.0;
/// Design height.
#[cfg(test)]
pub const BG_HEIGHT: f32 = 630.0;
/// Window corner radius.
pub const BG_RADIUS: f32 = 18.0;
/// Header height.
pub const BG_HEADER_H: f32 = 64.0;
/// Fixed preview block height (label + 1040:720 preview + actions).
pub const BG_PREVIEW_BLOCK_H: f32 = 287.0;
/// Scrolling parameter viewport.
#[cfg(test)]
pub const BG_BODY_H: f32 = 195.0;
/// Footer height (status line + actions).
pub const BG_FOOTER_H: f32 = 84.0;
/// Preview width.
pub const BG_PREVIEW_W: f32 = 288.0;
/// Preview aspect numerator (`1040 × 720` main panel).
pub const BG_PREVIEW_ASPECT_W: f32 = 1040.0;
/// Preview aspect denominator.
pub const BG_PREVIEW_ASPECT_H: f32 = 720.0;
/// Preview height from the 1040:720 aspect ratio.
pub const BG_PREVIEW_H: f32 = BG_PREVIEW_W * BG_PREVIEW_ASPECT_H / BG_PREVIEW_ASPECT_W;
/// Horizontal inset shared by the control column and its surrounding panels.
const BG_BODY_INSET: f32 = 22.0;
/// Space below the reset button at the end of the scroll content.
const BG_BODY_BOTTOM_PADDING: f32 = 12.0;
/// Scroll thumb hide delay.
const SCROLL_HIDE_MS: u64 = 950;
/// Panel pixels per coordinate stepper button click.
const BG_PAN_BUTTON_STEP: f32 = 1.0;
/// Panel pixels per vertical wheel step on a coordinate field.
const BG_PAN_WHEEL_STEP: f32 = 10.0;

/// Zoom bounds (`1.00–3.00×`, 0.05 steps).
pub const BG_RATIO_MIN: f32 = 1.0;
/// Zoom upper bound.
pub const BG_RATIO_MAX: f32 = 3.0;
/// Zoom step.
pub const BG_RATIO_STEP: f32 = 0.05;
/// Blur bounds (`0–24 px`).
pub const BG_BLUR_MAX: f32 = 24.0;
/// Default backdrop blur (`bg_blur = 12`).
pub const BG_BLUR_DEFAULT: f32 = 12.0;
/// Dim bounds (`0–60 %`, 5 % steps).
pub const BG_DIM_MAX: f32 = 60.0;
/// Rotation presets.
pub const BG_ROTATIONS: [u16; 4] = [0, 90, 180, 270];

// ---------------------------------------------------------------------------
// Pure draft
// ---------------------------------------------------------------------------

/// Local background draft (never persisted in Step 6).
#[derive(Clone, Debug, PartialEq)]
pub struct BgDraft {
    /// Wallpaper zoom on top of the cover fit.
    pub ratio: f32,
    /// Horizontal pan in logical pixels.
    pub dx: f32,
    /// Vertical pan in logical pixels.
    pub dy: f32,
    /// Backdrop blur in design pixels.
    pub blur: f32,
    /// Dim overlay in percent.
    pub dim: f32,
    /// 90° rotation preset.
    pub rotation: u16,
    /// Whether a custom wallpaper is selected (Step 7 loads `background.dat`).
    pub has_image: bool,
}

impl Default for BgDraft {
    fn default() -> Self {
        Self {
            ratio: 1.0,
            dx: 0.0,
            dy: 0.0,
            blur: BG_BLUR_DEFAULT,
            dim: 0.0,
            rotation: 0,
            has_image: false,
        }
    }
}

fn quantize(value: f32, step: f32, min: f32, max: f32, fallback: f32) -> f32 {
    if !value.is_finite() || step <= 0.0 {
        return fallback;
    }
    let stepped = (value / step).round() * step;
    stepped.clamp(min, max)
}

/// Clamp + quantize the zoom (`1.00–3.00`, 0.05 steps).
pub fn clamp_ratio(value: f32) -> f32 {
    quantize(value, BG_RATIO_STEP, BG_RATIO_MIN, BG_RATIO_MAX, 1.0)
}

pub fn clamp_pan(value: f32) -> f32 {
    if value.is_finite() {
        value.round()
    } else {
        0.0
    }
}

pub fn drag_pan_offset(start: f32, delta: f32, preview: f32, panel: f32) -> f32 {
    if preview <= 0.0 || !preview.is_finite() {
        return start;
    }
    let next = start + (delta / preview) * panel;
    if next.is_finite() {
        next.round()
    } else {
        start
    }
}

/// Clamp + quantize the backdrop blur (`0–24`, 1 px steps).
pub fn clamp_blur(value: f32) -> f32 {
    quantize(value, 1.0, 0.0, BG_BLUR_MAX, BG_BLUR_DEFAULT)
}

/// Clamp + quantize the dim overlay (`0–60`, 5 % steps).
pub fn clamp_dim(value: f32) -> f32 {
    quantize(value, 5.0, 0.0, BG_DIM_MAX, 0.0)
}

/// Snap an angle into the nearest `0/90/180/270` preset.
pub fn snap_rotation(deg: f32) -> u16 {
    if !deg.is_finite() {
        return 0;
    }
    let steps = ((deg / 90.0).round() as i64).rem_euclid(4);
    (steps * 90) as u16
}

impl BgDraft {
    /// Draft from the persisted `bg_*` values (`has_image = false` for now).
    pub fn from_config(ratio: f32, dx: f32, dy: f32, blur: f32, dim: f32) -> Self {
        Self {
            ratio: clamp_ratio(ratio),
            dx: clamp_pan(dx),
            dy: clamp_pan(dy),
            blur: clamp_blur(blur),
            dim: clamp_dim(dim),
            rotation: 0,
            has_image: false,
        }
    }

    /// Set the zoom; returns `true` when the draft changed.
    pub fn set_ratio(&mut self, value: f32) -> bool {
        let next = clamp_ratio(value);
        if (next - self.ratio).abs() < 1e-5 {
            return false;
        }
        self.ratio = next;
        true
    }

    /// Set the horizontal pan.
    pub fn set_dx(&mut self, value: f32) -> bool {
        let next = clamp_pan(value);
        if (next - self.dx).abs() < f32::EPSILON {
            return false;
        }
        self.dx = next;
        true
    }

    /// Set the vertical pan.
    pub fn set_dy(&mut self, value: f32) -> bool {
        let next = clamp_pan(value);
        if (next - self.dy).abs() < f32::EPSILON {
            return false;
        }
        self.dy = next;
        true
    }

    fn step_pan_button(&mut self, axis: usize, direction: i32) -> bool {
        self.nudge_pan(axis, BG_PAN_BUTTON_STEP * direction as f32)
    }

    fn step_pan(&mut self, axis: usize, delta: gpui::ScrollDelta) -> bool {
        let delta_y = f32::from(delta.pixel_delta(px(20.0)).y);
        if !delta_y.is_finite() {
            return false;
        }
        // Like the other steppers, take one step per vertical wheel event,
        // independent of the platform's scroll-lines setting.
        let direction = stepper_direction_for_wheel(delta_y);
        if direction == 0 {
            return false;
        }
        self.nudge_pan(axis, BG_PAN_WHEEL_STEP * direction as f32)
    }

    fn nudge_pan(&mut self, axis: usize, step: f32) -> bool {
        if axis == 0 {
            self.set_dx(self.dx + step)
        } else {
            self.set_dy(self.dy + step)
        }
    }

    /// Set the backdrop blur.
    pub fn set_blur(&mut self, value: f32) -> bool {
        let next = clamp_blur(value);
        if (next - self.blur).abs() < f32::EPSILON {
            return false;
        }
        self.blur = next;
        true
    }

    /// Set the dim overlay.
    pub fn set_dim(&mut self, value: f32) -> bool {
        let next = clamp_dim(value);
        if (next - self.dim).abs() < f32::EPSILON {
            return false;
        }
        self.dim = next;
        true
    }

    /// Snap and set the rotation preset.
    pub fn set_rotation(&mut self, deg: f32) -> bool {
        let next = snap_rotation(deg);
        if next == self.rotation {
            return false;
        }
        self.rotation = next;
        true
    }

    /// Toggle the custom-wallpaper flag.
    pub fn set_has_image(&mut self, has_image: bool) -> bool {
        if self.has_image == has_image {
            return false;
        }
        self.has_image = has_image;
        true
    }

    /// Restore the built-in wallpaper defaults.
    pub fn reset(&mut self) -> bool {
        let next = BgDraft::default();
        if *self == next {
            return false;
        }
        *self = next;
        true
    }

    /// Bake parameters for the preview (dim rounded into `u8`).
    pub fn wallpaper_params(&self, fill_dark: bool) -> WallpaperParams {
        WallpaperParams::custom(
            self.ratio,
            self.dx,
            self.dy,
            self.blur,
            self.dim.round() as u8,
            fill_dark,
        )
    }
}

/// Staged picture change; only 保存 touches `background.dat`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PendingBg {
    /// New picture (downscaled/encoded, written on save).
    Set(PreparedImage),
    /// Remove `background.dat` (back to the built-in wallpaper) on save.
    Clear,
}

/// Persisted `bg_*` keys, in the old `commit_background` order plus `bg_rot`.
///
/// The old app baked the 90° steps into the JPEG canvas and had no rotation
/// key; the GPUI preview rotates at bake time, so the angle is stored as
/// `bg_rot` and the image itself stays unrotated.
pub fn background_keys(draft: &BgDraft) -> [(&'static str, f64); 6] {
    [
        ("bg_ratio", f64::from(draft.ratio)),
        ("bg_dx_px", f64::from(draft.dx)),
        ("bg_dy_px", f64::from(draft.dy)),
        ("bg_blur", f64::from(draft.blur)),
        ("bg_dim", f64::from(draft.dim)),
        ("bg_rot", f64::from(draft.rotation)),
    ]
}

/// Which number format a stepper shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NumberFormat {
    /// `1.00×`
    Ratio,
    /// `12%`
    Percent,
    /// `12px`
    Pixels,
}

impl NumberFormat {
    /// Render one draft value.
    pub fn render(self, value: f32) -> String {
        match self {
            NumberFormat::Ratio => format!("{value:.2}×"),
            NumberFormat::Percent => format!("{}%", value.round() as i32),
            NumberFormat::Pixels => format!("{}px", value.round() as i32),
        }
    }
}

fn bg_scroll_thumb(viewport: f32, max_offset: f32, offset: f32) -> ScrollThumbGeometry {
    scroll_thumb_geometry(viewport, viewport + max_offset, -offset)
}

fn now_ms() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs_f64() * 1000.0)
        .unwrap_or(0.0)
}

// ---------------------------------------------------------------------------
// View
// ---------------------------------------------------------------------------

fn preview_size(main_size: Option<(i32, i32)>) -> (f32, f32) {
    let Some((width, height)) = main_size.filter(|&(w, h)| w > 0 && h > 0) else {
        return (BG_PREVIEW_W, BG_PREVIEW_H);
    };
    let height_per_width = height as f32 / width as f32;
    let width = BG_PREVIEW_W.min(BG_PREVIEW_H / height_per_width);
    (width, width * height_per_width)
}

/// Cache key of one preview bake.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct PreviewKey {
    ratio: i32,
    pan: (u32, u32),
    blur: i32,
    dim: i32,
    rotation: u16,
    theme: ThemeId,
    pixels: (u32, u32),
    blur_scale: u32,
}

fn finish_image_worker(
    prepared: Result<PreparedImage, String>,
) -> Result<(PreparedImage, RgbaImage), String> {
    let image = prepared.map_err(|message| format!("图片读取失败：{message}"))?;
    let preview = images::decode_preview(&image).ok_or_else(|| "图片解码失败".to_owned())?;
    Ok((image, preview))
}

/// The background-editor root view.
pub struct BgEditorView {
    state: Entity<AppState>,
    draft: BgDraft,
    pan_fields: [Entity<TextField>; 2],
    status: String,
    image_pending: Option<PendingBg>,
    image_busy: bool,
    image_rx: Option<Receiver<Result<(PreparedImage, RgbaImage), String>>>,
    scroll: ScrollHandle,
    scroll_generation: u64,
    scroll_active_until_ms: f64,
    source: Arc<RgbaImage>,
    rotated: Option<Arc<RgbaImage>>,
    rotated_for: Option<u16>,
    preview: Option<Arc<RenderImage>>,
    preview_key: Option<PreviewKey>,
    /// Key of the background bake currently requested, and its result channel.
    preview_pending: Option<PreviewKey>,
    preview_rx: Option<Receiver<(PreviewKey, Arc<RenderImage>)>>,
    preview_pumping: bool,
    /// Bumped whenever the preview source changes; in-flight loads compare it.
    source_epoch: u64,
    source_loaded: bool,
    source_loading: bool,
    backdrop: AuxiliaryBackdrop,
    resize_gate: crate::views::ResizeBakeGate,
    /// Active preview drag: (pointer x, pointer y, start dx, start dy).
    drag_origin: Option<(f32, f32, f32, f32)>,
    _state_observation: Subscription,
}

struct BackgroundInputBindings;
impl gpui::Global for BackgroundInputBindings {}

impl BgEditorView {
    /// Build the view from the persisted `bg_*` values and `background.dat`.
    pub fn new(state: Entity<AppState>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        if !cx.has_global::<BackgroundInputBindings>() {
            gpui_base::init(cx);
            cx.set_global(BackgroundInputBindings);
        }
        let observation = cx.observe(&state, |_view, _state, cx| cx.notify());
        let (theme, mut draft) = {
            let app = state.read(cx);
            let store = &app.store;
            let extent = panel_extent(main_geometry(cx), app.ui_scale());
            let (dx, dy) = store.background_offsets(extent);
            (
                Theme::from_id(app.theme),
                BgDraft::from_config(
                    store.bg_ratio() as f32,
                    dx,
                    dy,
                    store.bg_blur() as f32,
                    store.bg_dim() as f32,
                ),
            )
        };
        let rotation = state
            .read(cx)
            .store
            .get("bg_rot")
            .and_then(Value::as_f64)
            .unwrap_or(0.0) as f32;
        draft.rotation = snap_rotation(rotation);
        // Decoding background.dat can take tens of ms; the first render loads
        // it on the background executor (see `ensure_source_loaded`).
        let has_image = images::background_exists();
        draft.has_image = has_image;
        let source = shared_wallpaper()
            .unwrap_or_else(|| Arc::new(crate::views::fallback_wallpaper(theme)));
        println!(
            "[bg] view ratio={:.2} dx={} dy={} blur={} dim={} rot={} custom={}",
            draft.ratio, draft.dx, draft.dy, draft.blur, draft.dim, draft.rotation, has_image
        );
        let style = ControlStyle::new(theme, Metrics::default());
        let weak = cx.weak_entity();
        let initial_pan = [draft.dx, draft.dy];
        let pan_fields = std::array::from_fn(|axis| {
            let weak = weak.clone();
            let normalize = weak.clone();
            let field = cx.new(|cx| {
                text_field(
                    window,
                    cx,
                    "0",
                    move |text, _, cx| {
                        if let Ok(value) = text.trim().parse::<f32>()
                            && value.is_finite()
                            && let Some(view) = weak.upgrade()
                        {
                            view.update(cx, |view, cx| {
                                let changed = if axis == 0 {
                                    view.draft.set_dx(value)
                                } else {
                                    view.draft.set_dy(value)
                                };
                                if changed {
                                    cx.notify();
                                }
                            });
                        }
                    },
                    |_, _, _| {},
                    style,
                )
                .for_stepper(cx)
                .with_on_blur(move |_, window, cx| {
                    if let Some(view) = normalize.upgrade() {
                        // Defer normalization until the field's blur callback has returned.
                        let view = view.downgrade();
                        window.defer(cx, move |window, cx| {
                            if let Some(view) = view.upgrade() {
                                view.update(cx, |view, cx| view.sync_pan_field(axis, window, cx));
                            }
                        });
                    }
                })
            });
            field.update(cx, |field, cx| {
                field.set_value(format!("{:.0}", initial_pan[axis]), window, cx)
            });
            field
        });
        Self {
            state,
            draft,
            pan_fields,
            status: String::new(),
            image_pending: None,
            image_busy: false,
            image_rx: None,
            scroll: ScrollHandle::new(),
            scroll_generation: 0,
            scroll_active_until_ms: 0.0,
            source,
            rotated: None,
            rotated_for: None,
            preview: None,
            preview_key: None,
            preview_pending: None,
            preview_rx: None,
            preview_pumping: false,
            source_epoch: 0,
            source_loaded: false,
            source_loading: false,
            backdrop: AuxiliaryBackdrop::default(),
            resize_gate: crate::views::ResizeBakeGate::new(),
            drag_origin: None,
            _state_observation: observation,
        }
    }

    fn sync_pan_field(&self, axis: usize, window: &mut Window, cx: &mut Context<Self>) {
        let field = &self.pan_fields[axis];
        let value = [self.draft.dx, self.draft.dy][axis];
        let text = format!("{value:.0}");
        if field.read(cx).value(cx).as_ref() != text {
            field.update(cx, |field, cx| field.set_value(text, window, cx));
        }
    }

    fn sync_pan_fields(&self, window: &mut Window, cx: &mut Context<Self>) {
        for axis in 0..self.pan_fields.len() {
            self.sync_pan_field(axis, window, cx);
        }
    }

    /// Begin a preview pan from the current pointer position and draft offsets.
    fn begin_preview_drag(&mut self, position: gpui::Point<gpui::Pixels>) {
        self.drag_origin = Some((
            f32::from(position.x),
            f32::from(position.y),
            self.draft.dx,
            self.draft.dy,
        ));
    }

    /// Apply a pointer delta to the draft, using the preview's on-screen
    /// width/height as the extent. Returns whether the draft changed.
    fn update_preview_drag(
        &mut self,
        position: gpui::Point<gpui::Pixels>,
        extent: (f32, f32),
        panel: (f32, f32),
    ) -> bool {
        let Some((x0, y0, dx0, dy0)) = self.drag_origin else {
            return false;
        };
        let dx = drag_pan_offset(dx0, f32::from(position.x) - x0, extent.0, panel.0);
        let dy = drag_pan_offset(dy0, f32::from(position.y) - y0, extent.1, panel.1);
        let changed_x = self.draft.set_dx(dx);
        let changed_y = self.draft.set_dy(dy);
        changed_x || changed_y
    }

    /// End the active preview drag, if any.
    fn end_preview_drag(&mut self) -> bool {
        self.drag_origin.take().is_some()
    }

    fn preview_key(
        &self,
        theme: ThemeId,
        pixels: (u32, u32),
        blur_scale: f32,
        (x, y): (f32, f32),
    ) -> PreviewKey {
        PreviewKey {
            ratio: (self.draft.ratio * 100.0).round() as i32,
            pan: (x.to_bits(), y.to_bits()),
            blur: self.draft.blur.round() as i32,
            dim: self.draft.dim.round() as i32,
            rotation: self.draft.rotation,
            theme,
            pixels,
            blur_scale: blur_scale.to_bits(),
        }
    }

    fn ensure_preview(
        &mut self,
        theme: Theme,
        pixels: (u32, u32),
        blur_scale: f32,
        panel: (f32, f32),
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<Arc<RenderImage>> {
        self.ensure_source_loaded(cx);
        self.poll_preview_worker(window);
        let mut wallpaper = self
            .draft
            .wallpaper_params(theme.is_dark())
            .project_pan(panel);
        let key = self.preview_key(theme.id, pixels, blur_scale, (wallpaper.dx, wallpaper.dy));
        if self.preview.is_some() && self.preview_key == Some(key) {
            return self.preview.clone();
        }
        if self.preview_pending == Some(key) {
            // Keep the previous texture on screen until the new bake lands.
            return self.preview.clone();
        }
        wallpaper.bg_blur *= blur_scale;
        let params = BackgroundParams {
            wallpaper,
            custom: self.draft.has_image,
        };
        let source = Arc::clone(&self.source);
        let rotation = self.draft.rotation;
        let worker_source = Arc::clone(&source);
        let (sender, receiver) = mpsc::channel();
        let spawned = std::thread::Builder::new()
            .name("vxe-bg-preview".to_owned())
            .spawn(move || {
                let source = if rotation == 0 {
                    worker_source
                } else {
                    Arc::new(rotate_source(&worker_source, rotation))
                };
                let preview = glass::bake_window(&source, &theme, pixels.0, pixels.1, 1.0, params);
                let _ = sender.send((key, preview));
            });
        match spawned {
            Ok(_) => {
                self.preview_pending = Some(key);
                self.preview_rx = Some(receiver);
                self.pump_preview(cx);
            }
            Err(_) => {
                // Fall back to an inline bake if the worker thread can't start.
                let source = if rotation == 0 {
                    source
                } else {
                    Arc::new(rotate_source(&source, rotation))
                };
                let preview = glass::bake_window(&source, &theme, pixels.0, pixels.1, 1.0, params);
                if let Some(old) = self.preview.replace(preview.clone()) {
                    crate::views::retire_glass_images(window, [old]);
                }
                self.preview_key = Some(key);
                return Some(preview);
            }
        }
        self.preview.clone()
    }

    /// Decode the saved custom wallpaper once on the background executor.
    fn ensure_source_loaded(&mut self, cx: &mut Context<Self>) {
        if !self.draft.has_image || self.source_loaded || self.source_loading {
            return;
        }
        self.source_loading = true;
        let epoch = self.source_epoch;
        cx.spawn(async move |view, cx| {
            let source = cx
                .background_executor()
                .spawn(async { images::read_background_preview() })
                .await;
            let _ = view.update(cx, |view, cx| {
                view.source_loading = false;
                view.source_loaded = true;
                if view.source_epoch != epoch {
                    return;
                }
                if let Some(source) = source {
                    view.source = Arc::new(source);
                    view.invalidate_preview();
                } else {
                    view.draft.set_has_image(false);
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn poll_preview_worker(&mut self, window: &Window) {
        let Some(receiver) = self.preview_rx.as_ref() else {
            return;
        };
        match receiver.try_recv() {
            Ok((key, preview)) => {
                self.preview_rx = None;
                if self.preview_pending != Some(key) {
                    // A newer request replaced this bake; the next render starts it.
                    self.preview_pending = None;
                    return;
                }
                self.preview_pending = None;
                if let Some(old) = self.preview.replace(preview) {
                    crate::views::retire_glass_images(window, [old]);
                }
                self.preview_key = Some(key);
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => {
                self.preview_rx = None;
                self.preview_pending = None;
            }
        }
    }

    /// Wake the view while a preview bake is in flight so the result is picked up.
    fn pump_preview(&mut self, cx: &mut Context<Self>) {
        if self.preview_pumping {
            return;
        }
        self.preview_pumping = true;
        cx.spawn(async move |view, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(30))
                    .await;
                let keep = view
                    .update(cx, |view, cx| {
                        let waiting = view.preview_rx.is_some();
                        if waiting {
                            cx.notify();
                        } else {
                            view.preview_pumping = false;
                        }
                        waiting
                    })
                    .unwrap_or_default();
                if !keep {
                    break;
                }
            }
        })
        .detach();
    }

    fn invalidate_preview(&mut self) {
        self.rotated = None;
        self.rotated_for = None;
        self.preview_key = None;
        self.preview_pending = None;
        self.preview_rx = None;
        self.source_epoch = self.source_epoch.wrapping_add(1);
    }

    /// Restore the shared built-in wallpaper for the preview.
    fn use_builtin_source(&mut self, cx: &Context<Self>) {
        let theme = Theme::from_id(self.state.read(cx).theme);
        self.source = shared_wallpaper()
            .unwrap_or_else(|| Arc::new(crate::views::fallback_wallpaper(theme)));
        self.source_loaded = true;
        self.invalidate_preview();
    }

    fn pick_image(&mut self, cx: &mut Context<Self>) {
        if self.image_busy {
            return;
        }
        self.image_busy = true;
        let selection = cx.prompt_for_paths(gpui::PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("选择背景图片".into()),
        });
        cx.notify();
        cx.spawn(async move |view, cx| {
            let selected = selection.await;
            let _ = view.update(cx, |view, cx| {
                view.image_busy = false;
                match selected {
                    Ok(Ok(Some(paths))) => {
                        if let Some(path) = paths.into_iter().next() {
                            view.read_image(path, cx);
                        }
                    }
                    Ok(Ok(None)) => {}
                    Ok(Err(error)) => view.status = format!("无法选择图片：{error}"),
                    Err(error) => view.status = format!("图片选择已中断：{error}"),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn read_image(&mut self, path: std::path::PathBuf, cx: &mut Context<Self>) {
        println!("[bg] image picked path={}", path.display());
        let (sender, receiver) = mpsc::channel();
        let spawned = std::thread::Builder::new()
            .name("vxe-bg-image".to_owned())
            .spawn(move || {
                let result = finish_image_worker(images::prepare_background_image_from_path(&path));
                let _ = sender.send(result);
            });
        match spawned {
            Ok(_) => {
                self.image_busy = true;
                self.status = "正在读取图片…".to_owned();
                self.image_rx = Some(receiver);
                self.pump(cx);
            }
            Err(error) => {
                self.status = format!("图片线程不可用：{error}");
            }
        }
        cx.notify();
    }

    /// Poll the picture worker without blocking the UI thread.
    fn pump(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |view, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(50))
                    .await;
                let keep = view
                    .update(cx, |view, cx| {
                        if view.apply_image_worker() {
                            cx.notify();
                        }
                        view.image_rx.is_some()
                    })
                    .unwrap_or_default();
                if !keep {
                    break;
                }
            }
        })
        .detach();
    }

    fn apply_image_worker(&mut self) -> bool {
        let Some(receiver) = self.image_rx.take() else {
            return false;
        };
        match receiver.try_recv() {
            Ok(Ok((image, preview))) => {
                self.image_busy = false;
                self.source = Arc::new(preview);
                self.draft.has_image = true;
                self.draft.set_rotation(0.0);
                self.source_loaded = true;
                self.invalidate_preview();
                self.status = format!("图片已就绪 · {}×{}，保存后生效", image.width, image.height);
                self.image_pending = Some(PendingBg::Set(image));
                true
            }
            Ok(Err(message)) => {
                self.image_busy = false;
                self.status = message;
                true
            }
            Err(TryRecvError::Empty) => {
                self.image_rx = Some(receiver);
                false
            }
            Err(TryRecvError::Disconnected) => {
                self.image_busy = false;
                self.status = "图片线程异常结束".to_owned();
                true
            }
        }
    }

    fn clear_image(&mut self, cx: &mut Context<Self>) {
        if self.image_busy {
            return;
        }
        self.draft.set_has_image(false);
        self.draft.set_ratio(1.0);
        self.draft.set_dx(0.0);
        self.draft.set_dy(0.0);
        self.draft.set_blur(BG_BLUR_DEFAULT);
        self.draft.set_dim(0.0);
        self.draft.set_rotation(0.0);
        self.image_pending = Some(PendingBg::Clear);
        self.use_builtin_source(cx);
        self.status = "已清除壁纸，保存后生效".to_owned();
        println!("[bg] clear wallpaper staged");
        cx.notify();
    }

    fn preview_source(&mut self) -> Arc<RgbaImage> {
        let rotation = self.draft.rotation;
        if self.rotated_for != Some(rotation) {
            self.rotated = (rotation != 0).then(|| Arc::new(rotate_source(&self.source, rotation)));
            self.rotated_for = Some(rotation);
        }
        self.rotated.as_ref().unwrap_or(&self.source).clone()
    }

    fn apply_preview(&mut self, cx: &mut Context<Self>) {
        let source = self.preview_source();
        self.state.update(cx, |app, cx| {
            let params = BackgroundParams {
                wallpaper: self.draft.wallpaper_params(!app.theme.is_light()),
                custom: self.draft.has_image,
            };
            app.background_preview = Some((source, params));
            app.background_revision = app.background_revision.wrapping_add(1);
            cx.notify();
        });
        self.status = "预览已应用（未保存）".to_owned();
    }

    fn save(&mut self, cx: &mut Context<Self>) {
        if self.image_busy {
            self.status = "图片仍在处理，请稍后再保存".to_owned();
            cx.notify();
            return;
        }
        let write = match &self.image_pending {
            Some(PendingBg::Set(image)) => {
                images::write_background(Some(image)).map(|()| "已写入 background.dat")
            }
            Some(PendingBg::Clear) => {
                images::write_background(None).map(|()| "已移除 background.dat")
            }
            None => Ok("未改动 background.dat"),
        };
        match write {
            Ok(note) => println!("[bg] save image: {note}"),
            Err(message) => {
                eprintln!("[bg] save image failed: {message}");
                self.status = format!("保存失败：{message}");
                cx.notify();
                return;
            }
        }
        let keys = background_keys(&self.draft);
        if let Err(message) = self.state.update(cx, |app, cx| {
            app.save_background_settings(&keys)?;
            cx.notify();
            Ok::<(), String>(())
        }) {
            eprintln!("[bg] save settings failed: {message}");
            self.status = format!("保存失败：{message}");
            cx.notify();
            return;
        }
        self.image_pending = None;
        println!(
            "[bg] saved ratio={:.2} dx={} dy={} blur={} dim={} rot={} custom={}",
            self.draft.ratio,
            self.draft.dx,
            self.draft.dy,
            self.draft.blur,
            self.draft.dim,
            self.draft.rotation,
            self.draft.has_image
        );
        self.status = "已保存".to_owned();
        crate::state::send_global_action(AppAction::Hide(vxe_core::surface::SurfaceId::Bg));
        cx.notify();
    }

    fn cancel(&mut self) {
        println!("[bg] cancel requested (draft discarded)");
        self.status = "已取消（草稿未保存）".to_owned();
        crate::state::send_global_action(AppAction::Hide(vxe_core::surface::SurfaceId::Bg));
    }

    fn reset(&mut self, cx: &mut Context<Self>) {
        if self.draft.reset() {
            self.image_pending = Some(PendingBg::Clear);
            self.use_builtin_source(cx);
            println!("[bg] reset requested (built-in wallpaper defaults)");
            self.status = "已重置为内置壁纸（保存后生效）".to_owned();
        }
    }
}


impl BgEditorView {
    fn render_minimal(&mut self, window: &mut Window, cx: &mut Context<Self>) -> gpui::Div {
        let (theme_id, motion) = {
            let app = self.state.read(cx);
            (
                app.theme,
                window_motion::panel_frame(app, SurfaceId::Bg, window),
            )
        };
        let pal = crate::views::minimal_style::pal(theme_id);
        let metrics = window_motion::metrics(Metrics::default(), &motion);
        let ink: Hsla = pal.ink;
        let ink2: Hsla = pal.ink2;
        let ink3: Hsla = pal.ink3;
        let card = div()
            .relative()
            .size_full()
            .rounded(px(metrics.s(16.0)))
            .bg(pal.surface)
            .border_1()
            .border_color(pal.line)
            .font_family(FONT_BODY)
            .flex()
            .flex_col()
            .p(px(metrics.s(22.0)))
            .child(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .child(text_el(
                                "界面背景",
                                TextSpec::new(FONT_BODY, 18.0, FontWeight::BOLD),
                                ink,
                            ))
                            .child(
                                div().mt(px(metrics.s(4.0))).child(text_el(
                                    "各窗口共用；极简风格固定为纯色背景",
                                    TextSpec::new(FONT_BODY, 12.5, FontWeight::NORMAL),
                                    ink3,
                                )),
                            ),
                    )
                    .child(
                        div()
                            .id("min-bg-close")
                            .flex_none()
                            .size(px(metrics.s(30.0)))
                            .rounded(px(metrics.s(8.0)))
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .hover(move |s| s.bg(pal.hover))
                            .on_click(|_, _, _| {
                                crate::state::send_global_action(AppAction::Hide(SurfaceId::Bg))
                            })
                            .child(vxe_ui::icons::line_icon(
                                vxe_ui::icons::LineIconName::Close,
                                metrics.s(14.0),
                                ink2,
                            )),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .min_h(px(0.0))
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap(px(metrics.s(8.0)))
                    .child(vxe_ui::icons::line_icon(
                        vxe_ui::icons::LineIconName::Sliders,
                        metrics.s(28.0),
                        ink3,
                    ))
                    .child(text_el(
                        "极简风格固定为纯色背景",
                        TextSpec::new(FONT_BODY, 15.0, FontWeight::SEMIBOLD),
                        ink,
                    ))
                    .child(text_el(
                        "不使用壁纸、磨砂或自定义背景图。",
                        TextSpec::new(FONT_BODY, 12.5, FontWeight::NORMAL),
                        ink3,
                    )),
            );
        window_motion::wrap_panel(self.state.read(cx), SurfaceId::Bg, card, &motion, metrics)
    }
}

impl Render for BgEditorView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.state.read(cx).awaiting_panel_bounds(SurfaceId::Bg) {
            return div().size_full();
        }
        let minimal = {
            let app = self.state.read(cx);
            let minimal = crate::views::minimal_style::is_minimal(&app.store);
            crate::views::minimal_style::sync_button_motion(minimal);
            minimal
        };
        if minimal {
            return self.render_minimal(window, cx);
        }
        let (theme, motion) = {
            let app = self.state.read(cx);
            (
                Theme::from_id(app.theme),
                window_motion::panel_frame(app, SurfaceId::Bg, window),
            )
        };
        let tokens = theme.tokens;
        let metrics = window_motion::metrics(Metrics::default(), &motion);
        let style = ControlStyle::new(theme, metrics);
        for field in &self.pan_fields {
            if field.read(cx).style() != style {
                field.update(cx, |field, cx| field.set_style(style, cx));
            }
        }
        let scale = window.scale_factor();
        let settled = self.resize_gate.settled(motion.panel_size(window), cx);
        let (backdrop, label) = self.backdrop.panel_texture(
            theme,
            window,
            self.state.read(cx),
            motion,
            BG_RADIUS,
            settled,
        );
        let window_size = motion.panel_size(window);
        let main_geometry = main_geometry(cx);
        let panel_extent = panel_extent(main_geometry, self.state.read(cx).ui_scale());
        let (mut preview_w, mut preview_h) = preview_size(main_geometry.map(|(size, _)| size));
        let design_width = window_size.0 / metrics.zoom;
        let design_height = window_size.1 / metrics.zoom;
        // Wider windows can grow the preview (up to 360 design px) while the
        // control rows keep stretching across the body.
        let extra_w = (design_width - BG_WIDTH).max(0.0);
        if extra_w > 0.0 {
            let max_w = (design_width - 44.0).max(preview_w);
            let grown = (preview_w + extra_w * 0.6).min(360.0).min(max_w);
            let factor = grown / preview_w;
            preview_w *= factor;
            preview_h *= factor;
        }
        // Narrow windows shrink the preview instead of overflowing the body.
        let max_preview_w = (design_width - BG_BODY_INSET * 2.0).max(1.0);
        if preview_w > max_preview_w {
            let factor = max_preview_w / preview_w;
            preview_w *= factor;
            preview_h *= factor;
        }
        let fixed_height = BG_HEADER_H + BG_FOOTER_H;
        let preview_padding = BG_PREVIEW_BLOCK_H - BG_PREVIEW_H;
        let available = (design_height - fixed_height).max(0.0);
        let preview_budget = (available - available.min(96.0) - preview_padding).max(1.0);
        let fit = (preview_budget / preview_h).min(1.0);
        let (preview_w, preview_h) = (preview_w * fit, preview_h * fit);
        let preview_block_height = preview_padding + preview_h;
        // The scroll body takes the remaining height (no upper cap): at the
        // 630 design height it equals BG_BODY_H, taller windows use the space.
        let body_height = (available - preview_block_height).max(0.0);
        let pixels = (
            (preview_w * scale).round().max(1.0) as u32,
            (preview_h * scale).round().max(1.0) as u32,
        );
        let blur_scale = match main_geometry {
            Some(((width, height), dpi)) if width > 0 && height > 0 => {
                pixels.0 as f32 * dpi / width as f32
            }
            _ => pixels.0 as f32 / (BG_PREVIEW_ASPECT_W * 0.8),
        };
        let preview_extent = (metrics.s(preview_w), metrics.s(preview_h));
        let preview = self.ensure_preview(theme, pixels, blur_scale, panel_extent, window, cx);
        let ink: Hsla = tokens.ink().into();
        let ink3: Hsla = tokens.ink3().into();
        let line = tokens.color("card-line");
        let entity = cx.entity();

        let header = div()
            .absolute()
            .top_0()
            .left_0()
            .right_0()
            .h(px(metrics.s(BG_HEADER_H)))
            .when(!motion.transitioning(), |el| {
                el.on_mouse_down(gpui::MouseButton::Left, crate::shell::drag_caption)
            })
            .px(px(metrics.s(18.0)))
            .pl(px(metrics.s(24.0)))
            .flex()
            .items_center()
            .gap(px(metrics.s(8.0)))
            .border_b_1()
            .border_color(tokens.color("line"))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .min_w(px(0.0))
                    .child(text_el(
                        "自定义背景",
                        TextSpec::new(FONT_BODY, 18.0, FontWeight::BOLD),
                        ink,
                    ))
                    .child(div().mt(px(metrics.s(3.0))).child(text_el(
                        "调整后可先预览，窗口保持打开",
                        TextSpec::new(FONT_BODY, 12.5, FontWeight::NORMAL),
                        ink3,
                    ))),
            )
            .child(div().flex_1())
            .child(div().flex_none().occlude().child(icon_button(
                "bg-close",
                LineIconName::Close,
                34,
                PillButtonVariant::Soft,
                false,
                |_, _, _| {
                    crate::state::send_global_action(AppAction::Hide(
                        vxe_core::surface::SurfaceId::Bg,
                    ))
                },
                style,
            )));

        let tag_text = if matches!(self.image_pending, Some(PendingBg::Clear)) {
            "内置壁纸"
        } else if self.draft.has_image {
            "自选图片"
        } else {
            "内置壁纸"
        };
        let preview_panel = div()
            .absolute()
            .top(px(metrics.s(BG_HEADER_H)))
            .left_0()
            .right_0()
            .h(px(metrics.s(preview_block_height)))
            .px(px(metrics.s(22.0)))
            .pt(px(metrics.s(8.0)))
            .pb(px(metrics.s(6.0)))
            .flex()
            .flex_col()
            .child(text_el(
                "背景图片",
                TextSpec::new(FONT_BODY, 15.0, FontWeight::BOLD),
                ink,
            ))
            .child(
                div()
                    .mt(px(metrics.s(10.0)))
                    .w_full()
                    .flex()
                    .justify_center()
                    .child(
                        div()
                            .relative()
                            .w(px(preview_extent.0))
                            .h(px(preview_extent.1))
                            .rounded(px(metrics.s(tokens.r_tile())))
                            .overflow_hidden()
                            .bg(solid_background(tokens.color("wallpaper-fill")))
                            .cursor(gpui::CursorStyle::OpenHand)
                            .on_mouse_down(gpui::MouseButton::Left, {
                                let drag_entity = entity.clone();
                                move |event, _, cx| {
                                    drag_entity.update(cx, |view, cx| {
                                        view.begin_preview_drag(event.position);
                                        cx.notify();
                                    });
                                }
                            })
                            .on_mouse_up(gpui::MouseButton::Left, {
                                let drag_entity = entity.clone();
                                move |_, _, cx| {
                                    drag_entity.update(cx, |view, cx| {
                                        if view.end_preview_drag() {
                                            cx.notify();
                                        }
                                    });
                                }
                            })
                            .on_mouse_up_out(gpui::MouseButton::Left, {
                                let drag_entity = entity.clone();
                                move |_, _, cx| {
                                    drag_entity.update(cx, |view, cx| {
                                        if view.end_preview_drag() {
                                            cx.notify();
                                        }
                                    });
                                }
                            })
                            .when_some(preview, |el, texture| {
                                el.child(
                                    img(ImageSource::Render(texture))
                                        .absolute()
                                        .inset_0()
                                        .size_full()
                                        .object_fit(ObjectFit::Fill),
                                )
                            })
                            .child(
                                div()
                                    .absolute()
                                    .left(px(metrics.s(10.0)))
                                    .bottom(px(metrics.s(8.0)))
                                    .px(px(metrics.s(8.0)))
                                    .py(px(metrics.s(2.0)))
                                    .rounded(px(metrics.s(tokens.length("r-chip"))))
                                    .bg(solid_background(Hsla::from(gpui::rgba(0x00000052))))
                                    .child(text_el(
                                        tag_text,
                                        TextSpec::new(FONT_BODY, 11.0, FontWeight::NORMAL),
                                        gpui::white(),
                                    )),
                            )
                            .child(
                                div()
                                    .absolute()
                                    .right(px(metrics.s(10.0)))
                                    .bottom(px(metrics.s(8.0)))
                                    .px(px(metrics.s(8.0)))
                                    .py(px(metrics.s(2.0)))
                                    .rounded(px(metrics.s(tokens.length("r-chip"))))
                                    .bg(solid_background(Hsla::from(gpui::rgba(0x00000042))))
                                    .child(text_el(
                                        "拖动预览可调整位置",
                                        TextSpec::new(FONT_BODY, 11.0, FontWeight::NORMAL),
                                        gpui::white(),
                                    )),
                            ),
                    ),
            )
            .child(
                div()
                    .mt(px(metrics.s(14.0)))
                    .flex()
                    .justify_center()
                    .gap(px(metrics.s(12.0)))
                    .child(pill_button(
                        "bg-pick-image",
                        if self.image_busy {
                            "正在读取…"
                        } else {
                            "选择图片"
                        },
                        PillButtonVariant::Soft,
                        ButtonSize::Sm,
                        None,
                        self.image_busy,
                        {
                            let pick_entity = entity.clone();
                            move |_, _, cx| {
                                pick_entity.update(cx, |view, cx| view.pick_image(cx));
                            }
                        },
                        style,
                    ))
                    .child(pill_button(
                        "bg-clear-image",
                        "清除壁纸",
                        PillButtonVariant::Soft,
                        ButtonSize::Sm,
                        None,
                        self.image_busy,
                        {
                            let clear_entity = entity.clone();
                            move |_, window, cx| {
                                clear_entity.update(cx, |view, cx| {
                                    view.clear_image(cx);
                                    view.sync_pan_fields(window, cx);
                                });
                            }
                        },
                        style,
                    )),
            );

        let rotation_options: Vec<SegmentedOption> = BG_ROTATIONS
            .iter()
            .map(|deg| SegmentedOption::new(format!("{deg}"), format!("{deg}°")))
            .collect();
        let rotation_selected = format!("{}", self.draft.rotation);
        let rotation_entity = entity.clone();
        let controls = div()
            .w_full()
            .flex_none()
            .px(px(metrics.s(BG_BODY_INSET)))
            .pb(px(metrics.s(BG_BODY_BOTTOM_PADDING)))
            .flex()
            .flex_col()
            .child(div().pb(px(metrics.s(2.0))).child(text_el(
                "画面",
                TextSpec::new(FONT_BODY, 15.0, FontWeight::BOLD),
                ink,
            )))
            .child(stepper_row(
                "缩放",
                "bg-ratio",
                self.draft.ratio,
                BG_RATIO_MIN,
                BG_RATIO_MAX,
                BG_RATIO_STEP,
                NumberFormat::Ratio,
                entity.clone(),
                style,
                |view, value| view.draft.set_ratio(value),
            ))
            .children(
                [("bg-dx", "水平偏移 X (px)"), ("bg-dy", "垂直偏移 Y (px)")]
                    .into_iter()
                    .zip(self.pan_fields.iter().cloned())
                    .enumerate()
                    .map(|(axis, ((id, label), field))| {
                        let button_entity = entity.clone();
                        let wheel_entity = entity.clone();
                        let control = editable_stepper(
                            id,
                            field,
                            move |direction, window, cx| {
                                button_entity.update(cx, |view, cx| {
                                    if view.draft.step_pan_button(axis, direction) {
                                        view.sync_pan_field(axis, window, cx);
                                        cx.notify();
                                    }
                                });
                            },
                            move |delta, window, cx| {
                                wheel_entity.update(cx, |view, cx| {
                                    if !view.draft.step_pan(axis, delta) {
                                        return false;
                                    }
                                    view.sync_pan_field(axis, window, cx);
                                    cx.notify();
                                    true
                                })
                            },
                            style,
                            window,
                            cx,
                        );
                        setting_row(
                            id,
                            label,
                            None,
                            HintTone::Muted,
                            RowSize::Sub,
                            control,
                            None,
                            style,
                        )
                    }),
            )
            .child(stepper_row(
                "磨砂强度",
                "bg-blur",
                self.draft.blur,
                0.0,
                BG_BLUR_MAX,
                1.0,
                NumberFormat::Pixels,
                entity.clone(),
                style,
                |view, value| view.draft.set_blur(value),
            ))
            .child(stepper_row(
                "暗化",
                "bg-dim",
                self.draft.dim,
                0.0,
                BG_DIM_MAX,
                5.0,
                NumberFormat::Percent,
                entity.clone(),
                style,
                |view, value| view.draft.set_dim(value),
            ))
            .child(
                div()
                    .mt(px(metrics.s(8.0)))
                    .flex()
                    .flex_col()
                    .gap(px(metrics.s(7.0)))
                    .child(text_el(
                        "旋转",
                        TextSpec::new(FONT_BODY, 14.0, FontWeight::BOLD),
                        ink,
                    ))
                    .child(div().flex().justify_center().child(segmented(
                        "bg-rotation",
                        &rotation_options,
                        &rotation_selected,
                        None,
                        move |id: &str, _, cx| {
                            let value = id.parse::<f32>().unwrap_or(0.0);
                            rotation_entity.update(cx, |view, cx| {
                                if view.draft.set_rotation(value) {
                                    println!("[bg] rotation={}°", view.draft.rotation);
                                    cx.notify();
                                }
                            });
                        },
                        |_, _, _| {},
                        style,
                    )))
                    .when(!self.draft.has_image, |el| {
                        el.child(text_el(
                            "选择图片后可旋转（内置壁纸按 90° 步进预览）",
                            TextSpec::new(FONT_BODY, 12.5, FontWeight::NORMAL),
                            ink3,
                        ))
                    }),
            )
            .child(
                div()
                    .mt(px(metrics.s(6.0)))
                    .flex()
                    .justify_center()
                    .child(pill_button(
                        "bg-reset",
                        "重置",
                        PillButtonVariant::Soft,
                        ButtonSize::Sm,
                        None,
                        false,
                        {
                            let reset_entity = entity.clone();
                            move |_, window, cx| {
                                reset_entity.update(cx, |view, cx| {
                                    view.reset(cx);
                                    view.sync_pan_fields(window, cx);
                                    cx.notify();
                                });
                            }
                        },
                        style,
                    )),
            );

        let thumb_scroll = self.scroll.clone();
        let thumb_color = tokens.color("thumb");
        let show_thumb = now_ms() < self.scroll_active_until_ms;
        let body_area = div()
            .absolute()
            .top(px(metrics.s(BG_HEADER_H + preview_block_height)))
            .left_0()
            .right_0()
            .h(px(metrics.s(body_height)))
            // Controls can consume the wheel first; native scrolling owns the offset.
            .on_scroll({
                let entity = entity.clone();
                move |event, _, cx| {
                    if scroll_delta_px(event.delta) == 0.0 {
                        return;
                    }
                    entity.update(cx, |view, cx| {
                        view.scroll_active_until_ms = now_ms() + SCROLL_HIDE_MS as f64;
                        view.scroll_generation = view.scroll_generation.wrapping_add(1);
                        let generation = view.scroll_generation;
                        cx.notify();
                        cx.spawn(async move |view, cx| {
                            cx.background_executor()
                                .timer(Duration::from_millis(SCROLL_HIDE_MS))
                                .await;
                            let _ = view.update(cx, |view, cx| {
                                if view.scroll_generation == generation {
                                    cx.notify();
                                }
                            });
                        })
                        .detach();
                    });
                }
            })
            .child(
                div()
                    .id("bg-scroll")
                    .size_full()
                    .overflow_y_scroll()
                    .restrict_scroll_to_axis()
                    .track_scroll(&self.scroll)
                    .child(controls),
            )
            .when(show_thumb && body_height > 0.0, |el| {
                el.child(
                    canvas(
                        |_, _, _| (),
                        move |_, _, window, _| {
                            let bounds = thumb_scroll.bounds();
                            let thumb = bg_scroll_thumb(
                                f32::from(bounds.size.height),
                                f32::from(thumb_scroll.max_offset().y),
                                f32::from(thumb_scroll.offset().y),
                            );
                            if thumb.visible {
                                // The gutter lives inside the permanent right inset, outside the rows.
                                let width = px(metrics.s(thumb.thumb_width));
                                let gutter_center =
                                    px(metrics.s(BG_BODY_INSET - thumb.track_width * 0.5));
                                let origin = point(
                                    bounds.right() - gutter_center - width * 0.5,
                                    bounds.top() + px(thumb.thumb_offset),
                                );
                                window.paint_quad(
                                    fill(
                                        Bounds::new(origin, size(width, px(thumb.thumb_height))),
                                        thumb_color,
                                    )
                                    .corner_radii(width * 0.5),
                                );
                            }
                        },
                    )
                    .absolute()
                    .inset_0(),
                )
            });

        let cancel_entity = entity.clone();
        let preview_entity = entity.clone();
        let save_entity = entity.clone();
        let footer_pad_x = if design_width < 340.0 { 14.0 } else { 22.0 };
        let footer_gap = if design_width < 340.0 { 6.0 } else { 10.0 };
        let footer = div()
            .absolute()
            .bottom_0()
            .left_0()
            .right_0()
            .h(px(metrics.s(BG_FOOTER_H)))
            .px(px(metrics.s(footer_pad_x)))
            .pt(px(metrics.s(10.0)))
            .pb(px(metrics.s(14.0)))
            .flex()
            .flex_col()
            .gap(px(metrics.s(10.0)))
            .border_t_1()
            .border_color(tokens.color("line"))
            .child(
                div()
                    .h(px(metrics.s(16.0)))
                    .flex()
                    .justify_center()
                    .child(text_el(
                        self.status.clone(),
                        TextSpec::new(FONT_BODY, 12.0, FontWeight::NORMAL),
                        ink3,
                    )),
            )
            .child(
                div()
                    .flex()
                    .gap(px(metrics.s(footer_gap)))
                    .child(div().flex_1().flex().justify_center().child(pill_button_fill_compact(
                        "bg-cancel",
                        "取消",
                        PillButtonVariant::Soft,
                        ButtonSize::Sm,
                        None,
                        false,
                        move |_, _, cx| {
                            cancel_entity.update(cx, |view, cx| {
                                view.cancel();
                                cx.notify();
                            });
                        },
                        style,
                    )))
                    .child(div().flex_1().flex().justify_center().child(pill_button_fill_compact(
                        "bg-preview",
                        "预览",
                        PillButtonVariant::Soft,
                        ButtonSize::Sm,
                        None,
                        false,
                        move |_, _, cx| {
                            preview_entity.update(cx, |view, cx| {
                                view.apply_preview(cx);
                                cx.notify();
                            });
                        },
                        style,
                    )))
                    .child(div().flex_1().flex().justify_center().child(pill_button_fill_compact(
                        "bg-save",
                        "保存",
                        PillButtonVariant::Primary,
                        ButtonSize::Sm,
                        Some(LineIconName::Check),
                        self.image_busy,
                        move |_, _, cx| {
                            save_entity.update(cx, |view, cx| view.save(cx));
                        },
                        style,
                    ))),
            );

        window_motion::wrap_panel(
            self.state.read(cx),
            SurfaceId::Bg,
            motion
                .panel(window, window_size, BG_RADIUS)
                .when(tokens.theme().is_light(), |el| {
                    el.border_1().border_color(line)
                })
                .font_family(FONT_BODY)
                .when(tokens.theme().is_light(), |el| {
                    el.bg(tokens.color("bg").opacity(motion.texture_opacity()))
                })
                .when(motion.transitioning() || self.drag_origin.is_some(), |el| {
                    el.on_mouse_move(move |event, window, cx| {
                        entity.update(cx, |view, cx| {
                            if view.update_preview_drag(
                                event.position,
                                preview_extent,
                                panel_extent,
                            ) {
                                view.sync_pan_fields(window, cx);
                                cx.notify();
                            }
                        });
                    })
                })
                .child(backdrop)
                .child(motion.group(0, header))
                .child(motion.group(1, preview_panel))
                .child(motion.group(1, body_area))
                .child(motion.group(2, footer)),
            &motion,
            metrics,
        )
        .children(label)
    }
}

// ---------------------------------------------------------------------------
// Element helpers
// ---------------------------------------------------------------------------

fn text_el(text: impl Into<SharedString>, spec: TextSpec, color: Hsla) -> impl IntoElement {
    let text: SharedString = text.into();
    div()
        .font_family(spec.family)
        .text_size(px(spec.size))
        .font_weight(spec.weight)
        .text_color(color)
        .child(text)
}

#[allow(clippy::too_many_arguments)]
fn stepper_row(
    label: &'static str,
    id: &'static str,
    value: f32,
    min: f32,
    max: f32,
    step: f32,
    format: NumberFormat,
    entity: Entity<BgEditorView>,
    style: ControlStyle,
    apply: impl Fn(&mut BgEditorView, f32) -> bool + 'static,
) -> impl IntoElement {
    let control = stepper(
        id,
        value,
        min,
        max,
        step,
        move |value: f32| format.render(value),
        move |next: f32, _, cx| {
            entity.update(cx, |view, cx| {
                if apply(view, next) {
                    cx.notify();
                }
            });
        },
        style,
    );
    setting_row(
        format!("{id}-row"),
        label,
        None,
        HintTone::Muted,
        RowSize::Sub,
        control,
        None,
        style,
    )
}

fn rotate_source(source: &RgbaImage, rotation: u16) -> RgbaImage {
    match rotation {
        90 => image::imageops::rotate90(source),
        180 => image::imageops::rotate180(source),
        270 => image::imageops::rotate270(source),
        _ => source.clone(),
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn approx(left: f32, right: f32) {
        assert!((left - right).abs() < 1e-4, "{left} != {right}");
    }

    #[test]
    fn image_worker_returns_unchanged_image_and_lanczos_preview() {
        for (width, height) in [(32, 16), (2048, 12)] {
            let source =
                image::DynamicImage::ImageRgba8(RgbaImage::from_fn(width, height, |x, y| {
                    image::Rgba([(x * 31) as u8, (y * 27) as u8, 64, ((x + y) * 29) as u8])
                }));
            let mut bytes = Vec::new();
            source
                .write_to(
                    &mut std::io::Cursor::new(&mut bytes),
                    image::ImageFormat::Png,
                )
                .unwrap();
            let (preview_w, preview_h) =
                images::resize_dimensions(width, height, images::PREVIEW_MAX_SIDE);
            let expected = source
                .resize(preview_w, preview_h, image::imageops::FilterType::Lanczos3)
                .into_rgba8();

            let (image, preview) =
                finish_image_worker(images::prepare_background_image(&bytes)).unwrap();
            assert_eq!(image.bytes, bytes);
            assert_eq!(image.mime, "image/png");
            assert_eq!((image.width, image.height), (width, height));
            assert_eq!(preview, expected, "{width}×{height}");
        }
    }

    #[test]
    fn image_worker_preserves_read_failure_message() {
        assert_eq!(
            finish_image_worker(Err("文件是空的".to_owned())).unwrap_err(),
            "图片读取失败：文件是空的"
        );
    }

    #[test]
    fn image_worker_rejects_undecodable_preview() {
        let image = PreparedImage {
            bytes: b"not an image".to_vec(),
            mime: "image/png",
            width: 32,
            height: 16,
        };
        assert_eq!(finish_image_worker(Ok(image)).unwrap_err(), "图片解码失败");
    }

    #[test]
    fn bg_geometry_matches_the_window() {
        assert_eq!((BG_WIDTH, BG_HEIGHT), (400.0, 630.0));
        assert_eq!(
            BG_HEADER_H + BG_PREVIEW_BLOCK_H + BG_BODY_H + BG_FOOTER_H,
            630.0
        );
        approx(BG_PREVIEW_H, 288.0 * 720.0 / 1040.0);
        const { assert!(BG_PREVIEW_H > 190.0 && BG_PREVIEW_H < 200.0) };
    }

    #[test]
    fn bg_thumb_tracks_measured_overflow_to_the_bottom() {
        // Changing content (e.g. removing the rotation hint) changes the range.
        let taller = bg_scroll_thumb(195.0, 130.0, -130.0);
        let shorter = bg_scroll_thumb(195.0, 65.0, -65.0);
        assert!(taller.visible && shorter.visible);
        approx(taller.thumb_height, 117.0);
        approx(shorter.thumb_height, 146.25);
        for thumb in [taller, shorter] {
            approx(thumb.thumb_offset + thumb.thumb_height, 195.0);
        }
        assert!(!bg_scroll_thumb(195.0, 0.0, 0.0).visible);
    }

    #[test]
    fn bg_preview_fits_the_actual_panel_aspect_without_stretching() {
        assert_eq!(preview_size(None), (BG_PREVIEW_W, BG_PREVIEW_H));
        assert_eq!(preview_size(Some((0, 0))), preview_size(None));
        assert_eq!(preview_size(Some((1280, 640))), (288.0, 144.0));
        let (width, height) = preview_size(Some((600, 800)));
        approx(width / height, 0.75);
        approx(height, BG_PREVIEW_H);
    }

    #[test]
    fn bg_slider_clamps_and_quantizes() {
        assert_eq!(clamp_ratio(0.5), 1.0);
        assert_eq!(clamp_ratio(4.0), 3.0);
        assert_eq!(clamp_ratio(1.234), 1.25);
        assert_eq!(clamp_ratio(f32::NAN), 1.0);
        assert_eq!(clamp_pan(1200.0), 1200.0);
        assert_eq!(clamp_pan(-1700.0), -1700.0);
        assert_eq!(clamp_pan(12.4), 12.0);
        assert_eq!(clamp_blur(30.0), 24.0);
        assert_eq!(clamp_blur(-1.0), 0.0);
        assert_eq!(clamp_blur(f32::NAN), BG_BLUR_DEFAULT);
        assert_eq!(clamp_dim(58.0), 60.0);
        assert_eq!(clamp_dim(17.0), 15.0);
        assert_eq!(clamp_dim(-4.0), 0.0);
    }

    #[test]
    fn bg_drag_pan_offset_maps_pointer_delta_to_panel_pixels() {
        for (start, delta, preview, panel, expected) in [
            (0.0, 28.8, 288.0, 832.0, 83.0),
            (1200.0, 144.0, 288.0, 832.0, 1616.0),
            (-80.0, -100.0, 200.0, 576.0, -368.0),
            (3.0, 100.0, 0.0, 576.0, 3.0),
        ] {
            approx(drag_pan_offset(start, delta, preview, panel), expected);
        }
    }

    #[test]
    fn bg_coordinate_buttons_step_one_pixel_without_clamping() {
        let mut draft = BgDraft::from_config(1.0, 1203.0, -1707.0, 12.0, 0.0);
        assert!(draft.step_pan_button(0, 1));
        assert_eq!((draft.dx, draft.dy), (1204.0, -1707.0));
        assert!(draft.step_pan_button(1, -1));
        assert_eq!((draft.dx, draft.dy), (1204.0, -1708.0));
        assert!(draft.step_pan_button(0, -1));
        assert_eq!((draft.dx, draft.dy), (1203.0, -1708.0));
        assert!(draft.step_pan_button(1, 1));
        assert_eq!((draft.dx, draft.dy), (1203.0, -1707.0));
    }

    #[test]
    fn bg_coordinate_wheel_does_not_consume_a_step_that_cannot_change_the_value() {
        let mut draft = BgDraft::from_config(1.0, f32::MAX, 0.0, 12.0, 0.0);
        assert!(!draft.step_pan(0, gpui::ScrollDelta::Lines(point(0.0, 1.0))));
        assert_eq!(draft.dx, f32::MAX);
    }

    #[test]
    fn bg_coordinate_wheel_steps_only_the_selected_axis_without_clamping() {
        let mut draft = BgDraft::from_config(1.0, 1203.0, -1707.0, 12.0, 0.0);
        assert!(draft.step_pan(0, gpui::ScrollDelta::Lines(gpui::point(0.0, 3.0))));
        assert_eq!((draft.dx, draft.dy), (1213.0, -1707.0));
        assert!(draft.step_pan(1, gpui::ScrollDelta::Lines(gpui::point(0.0, -3.0))));
        assert_eq!((draft.dx, draft.dy), (1213.0, -1717.0));
        assert!(draft.step_pan(1, gpui::ScrollDelta::Pixels(gpui::point(px(0.0), px(8.0)))));
        assert_eq!((draft.dx, draft.dy), (1213.0, -1707.0));
    }

    #[test]
    fn bg_coordinate_wheel_leaves_horizontal_and_invalid_deltas_unhandled() {
        let mut draft = BgDraft::from_config(1.0, 13.0, -17.0, 12.0, 0.0);
        for delta in [
            gpui::ScrollDelta::Lines(gpui::point(3.0, 0.0)),
            gpui::ScrollDelta::Pixels(gpui::point(px(0.0), px(0.0))),
            gpui::ScrollDelta::Lines(gpui::point(0.0, f32::INFINITY)),
            gpui::ScrollDelta::Pixels(gpui::point(px(0.0), px(f32::NAN))),
        ] {
            assert!(!draft.step_pan(0, delta), "unexpectedly handled {delta:?}");
        }
        assert_eq!((draft.dx, draft.dy), (13.0, -17.0));
    }

    #[test]
    fn bg_draft_setters_and_reset() {
        let mut draft = BgDraft::default();
        assert_eq!(draft.ratio, 1.0);
        assert_eq!(draft.blur, BG_BLUR_DEFAULT);
        assert!(!draft.has_image);

        assert!(draft.set_ratio(2.5));
        approx(draft.ratio, 2.5);
        assert!(!draft.set_ratio(2.5));
        assert!(draft.set_dx(-50.0));
        assert_eq!(draft.dx, -50.0);
        assert!(draft.set_dy(-99.0));
        assert_eq!(draft.dy, -99.0);
        assert!(draft.set_blur(24.0));
        assert_eq!(draft.blur, 24.0);
        assert!(draft.set_dim(60.0));
        assert_eq!(draft.dim, 60.0);
        assert!(draft.set_has_image(true));
        assert!(!draft.set_has_image(true));

        let mut seeded = BgDraft::from_config(1.8, -12.0, 8.0, 4.0, 20.0);
        approx(seeded.ratio, 1.8);
        assert_eq!(
            (seeded.dx, seeded.dy, seeded.blur, seeded.dim),
            (-12.0, 8.0, 4.0, 20.0)
        );
        assert!(!seeded.has_image);
        assert!(seeded.reset());
        assert_eq!(seeded, BgDraft::default());
        assert!(!seeded.reset());
    }

    #[test]
    fn bg_rotation_presets_and_snap() {
        assert_eq!(BG_ROTATIONS, [0, 90, 180, 270]);
        assert_eq!(snap_rotation(45.0), 90);
        assert_eq!(snap_rotation(225.0), 270);
        assert_eq!(snap_rotation(-90.0), 270);
        assert_eq!(snap_rotation(f32::NAN), 0);
        let mut draft = BgDraft::default();
        assert!(draft.set_rotation(180.0));
        assert_eq!(draft.rotation, 180);
        assert!(!draft.set_rotation(180.0));
        assert!(draft.set_rotation(270.0));
        assert_eq!(draft.rotation, 270);
        assert_eq!(NumberFormat::Ratio.render(1.0), "1.00×");
        assert_eq!(NumberFormat::Percent.render(50.0), "50%");
        assert_eq!(NumberFormat::Pixels.render(12.0), "12px");
    }

    #[test]
    fn background_keys_map_the_draft_to_config() {
        let draft = BgDraft::from_config(1.8, -12.0, 8.0, 4.0, 20.0);
        let keys = background_keys(&draft);
        assert_eq!(
            keys.map(|(key, _)| key),
            [
                "bg_ratio", "bg_dx_px", "bg_dy_px", "bg_blur", "bg_dim", "bg_rot"
            ]
        );
        let values = keys.map(|(_, value)| value);
        assert!((values[0] - 1.8).abs() < 1e-5);
        assert_eq!(&values[1..], &[-12.0, 8.0, 4.0, 20.0, 0.0]);

        let mut rotated = draft;
        rotated.set_rotation(270.0);
        assert_eq!(background_keys(&rotated)[5], ("bg_rot", 270.0));

        let two_x = background_keys(&BgDraft::from_config(2.0, 0.0, 0.0, 12.0, 0.0));
        assert_eq!(two_x[0], ("bg_ratio", 2.0));
        assert_eq!(two_x[3], ("bg_blur", 12.0));
    }
}
