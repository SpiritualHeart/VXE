//! Embedded vector icons for the GPUI surfaces.
//!
//! Icons use embedded geometry; nothing is loaded from disk at runtime. GPUI
//! renders SVGs as monochrome alpha masks tinted by [`gpui::Styled::text_color`].
//! SVG luminance masks use white and black to control opacity. The photo grid
//! uses native quads rather than SVG masks.
//!
//! # Sources
//!
//! - 24-unit line set (1.6 design px stroke);
//! - 24-unit filled device set;
//! - 64-unit tray previews;
//! - refresh arc;
//! - Icon animations: menu morph (32 units, frames 0–21) and trash lid
//!   (32 units, frames 0–5), exposed as `progress 0..1`.
//!
//! The curves approximate the original animation JSON: trash lid rotates
//! 0→20° around (23.003, 10) and rises 3 units while the body drops 1 unit; menu
//! trims 23% and rotates the outer strokes ±45° around their anchors to form the X.
//!
//! # Stroke scaling
//!
//! The line set keeps the design stroke at 1.6 CSS px: the SVG stroke-width is
//! `1.6 × 24 / size_px` in viewBox units. The refresh arc
//! uses the same rule for its 2 px design stroke. Filled device and tray marks scale
//! their geometry with the element, exactly like the components.

use gpui::prelude::*;
use gpui::{
    Bounds, Hsla, IntoElement, PathBuilder, Pixels, Transformation, canvas, div, point, px,
    radians, size, svg,
};

use crate::motion::EASE_OUT;

/// Design stroke for the line icon set.
pub const LINE_STROKE_PX: f32 = 1.6;
/// Design stroke for the refresh arc.
pub const REFRESH_STROKE_PX: f32 = 2.0;

// -------------------------------------------------------------------------
// Line icons (18)
// -------------------------------------------------------------------------

/// The 18 line icons used by the VXE surfaces.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LineIconName {
    /// Gauge with needle (sidebar overview).
    Gauge,
    /// Mouse outline (device picker).
    Mouse,
    /// Slider rows (settings).
    Sliders,
    /// Plus.
    Plus,
    /// Minus.
    Minus,
    /// Close cross.
    Close,
    /// Refresh arc with arrow head.
    Refresh,
    /// Battery outline with fill.
    Battery,
    /// Filled lightning bolt.
    Bolt,
    /// Trash with lid and inner lines.
    Trash,
    /// Pencil.
    Pencil,
    /// Check mark.
    Check,
    /// Magnifier.
    Search,
    /// Power arc with stem.
    Power,
    /// Sun with eight rays.
    Sun,
    /// Filled moon.
    Moon,
    /// Right-pointing chevron.
    Chevron,
    /// Four-way move handle around a dot.
    Move,
}

impl LineIconName {
    /// Every line icon, in design order.
    pub const ALL: [LineIconName; 18] = [
        LineIconName::Gauge,
        LineIconName::Mouse,
        LineIconName::Sliders,
        LineIconName::Plus,
        LineIconName::Minus,
        LineIconName::Close,
        LineIconName::Refresh,
        LineIconName::Battery,
        LineIconName::Bolt,
        LineIconName::Trash,
        LineIconName::Pencil,
        LineIconName::Check,
        LineIconName::Search,
        LineIconName::Power,
        LineIconName::Sun,
        LineIconName::Moon,
        LineIconName::Chevron,
        LineIconName::Move,
    ];

    /// Number of line icons.
    pub const fn count() -> usize {
        Self::ALL.len()
    }

    /// The `name` string.
    pub const fn as_str(self) -> &'static str {
        match self {
            LineIconName::Gauge => "gauge",
            LineIconName::Mouse => "mouse",
            LineIconName::Sliders => "sliders",
            LineIconName::Plus => "plus",
            LineIconName::Minus => "minus",
            LineIconName::Close => "close",
            LineIconName::Refresh => "refresh",
            LineIconName::Battery => "battery",
            LineIconName::Bolt => "bolt",
            LineIconName::Trash => "trash",
            LineIconName::Pencil => "pencil",
            LineIconName::Check => "check",
            LineIconName::Search => "search",
            LineIconName::Power => "power",
            LineIconName::Sun => "sun",
            LineIconName::Moon => "moon",
            LineIconName::Chevron => "chevron",
            LineIconName::Move => "move",
        }
    }
}

// Static 24-unit geometry. Rect/knob insets are kept
// at their 24 px design values; the half-stroke difference is below 0.15 design px
// at the sizes used by the shell.
const LINE_GAUGE: &str = concat!(
    r#"<path d="M4.518 17.76 A8.64 8.64 0 1 1 19.482 17.76"/>"#,
    r#"<path d="M12 13.44 L8.703 9.219"/>"#,
    r#"<circle cx="12" cy="13.44" r="1.36" fill="currentColor" stroke="none"/>"#,
);
const LINE_MOUSE: &str = concat!(
    r#"<rect x="6.5" y="3.5" width="11" height="17" rx="5"/>"#,
    r#"<line x1="12" y1="3.5" x2="12" y2="9.4"/>"#,
    r#"<line x1="6.5" y1="9.4" x2="17.5" y2="9.4"/>"#,
);
const LINE_SLIDERS: &str = concat!(
    r#"<line x1="4" y1="6" x2="5.32" y2="6"/>"#,
    r#"<line x1="12.92" y1="6" x2="20" y2="6"/>"#,
    r#"<circle cx="9.12" cy="6" r="2.5"/>"#,
    r#"<line x1="4" y1="12" x2="11.08" y2="12"/>"#,
    r#"<line x1="18.68" y1="12" x2="20" y2="12"/>"#,
    r#"<circle cx="14.88" cy="12" r="2.5"/>"#,
    r#"<line x1="4" y1="18" x2="7.24" y2="18"/>"#,
    r#"<line x1="14.84" y1="18" x2="20" y2="18"/>"#,
    r#"<circle cx="11.04" cy="18" r="2.5"/>"#,
);
const LINE_PLUS: &str = concat!(
    r#"<line x1="0" y1="12" x2="24" y2="12"/>"#,
    r#"<line x1="12" y1="0" x2="12" y2="24"/>"#,
);
const LINE_MINUS: &str = r#"<line x1="0" y1="12" x2="24" y2="12"/>"#;
const LINE_CLOSE: &str = concat!(
    r#"<line x1="0" y1="0" x2="24" y2="24"/>"#,
    r#"<line x1="24" y1="0" x2="0" y2="24"/>"#,
);
const LINE_REFRESH: &str = concat!(
    r#"<path d="M16.08 4.933 A8.16 8.16 0 1 1 4.933 7.92"/>"#,
    r#"<path d="M8.192 11.178 L1.675 10.092 L7.105 4.662 Z" fill="currentColor" stroke="none"/>"#,
);
const LINE_BATTERY: &str = concat!(
    r#"<rect x="4" y="7" width="14" height="10" rx="2.4"/>"#,
    r#"<rect x="18.6" y="10" width="1.8" height="4" rx="1.2" fill="currentColor" stroke="none"/>"#,
    r#"<rect x="5.6" y="8.6" width="6.52" height="6.8" rx="1.2" fill="currentColor" stroke="none"/>"#,
);
const LINE_BOLT: &str = r#"<path d="M13.4 2.6 L5.6 13.6 L11.2 13.6 L9.6 21.4 L18.2 10.2 L12.2 10.2 Z" fill="currentColor" stroke="none"/>"#;
const LINE_TRASH: &str = concat!(
    r#"<line x1="5" y1="7" x2="19" y2="7"/>"#,
    r#"<line x1="9" y1="4" x2="15" y2="4"/>"#,
    r#"<path d="M6.4 9 L7.4 20 L16.6 20 L17.6 9"/>"#,
    r#"<line x1="10.2" y1="12" x2="10.2" y2="17"/>"#,
    r#"<line x1="13.8" y1="12" x2="13.8" y2="17"/>"#,
);
const LINE_PENCIL: &str = r#"<path d="M6 18 L7 14.4 L16.2 5.4 L18.4 7.6 L9.2 16.6 Z"/>"#;
const LINE_CHECK: &str = r#"<path d="M6.5 12.4 L10.4 16.4 L17.8 7.6"/>"#;
const LINE_SEARCH: &str = concat!(
    r#"<circle cx="10.56" cy="10.56" r="7.2"/>"#,
    r#"<line x1="15.744" y1="15.744" x2="20.64" y2="20.64"/>"#,
);
const LINE_POWER: &str = concat!(
    r#"<path d="M16.955 6.362 A8.64 8.64 0 1 1 7.045 6.362"/>"#,
    r#"<line x1="12" y1="4.32" x2="12" y2="14.4"/>"#,
);
const LINE_SUN: &str = concat!(
    r#"<circle cx="12" cy="12" r="6.72"/>"#,
    r#"<line x1="21.744" y1="12" x2="24.768" y2="12"/>"#,
    r#"<line x1="18.89" y1="18.89" x2="21.028" y2="21.028"/>"#,
    r#"<line x1="12" y1="21.744" x2="12" y2="24.768"/>"#,
    r#"<line x1="5.11" y1="18.89" x2="2.972" y2="21.028"/>"#,
    r#"<line x1="2.256" y1="12" x2="-0.768" y2="12"/>"#,
    r#"<line x1="5.11" y1="5.11" x2="2.972" y2="2.972"/>"#,
    r#"<line x1="12" y1="2.256" x2="12" y2="-0.768"/>"#,
    r#"<line x1="18.89" y1="5.11" x2="21.028" y2="2.972"/>"#,
);
const LINE_MOON: &str = r#"<path d="M20.7 14.2 A8.7 8.7 0 1 1 9.8 3.3 A7 7 0 0 0 20.7 14.2 Z" fill="currentColor" stroke="none"/>"#;
const LINE_CHEVRON: &str = r#"<path d="M9.6 7 L15 12 L9.6 17"/>"#;
const LINE_MOVE: &str = concat!(
    r#"<g transform="scale(1.5)">"#,
    r#"<circle cx="8" cy="8" r="0.55" fill="currentColor" stroke="none"/>"#,
    r#"<path d="M6 4.25 L8 2.25 L10 4.25"/>"#,
    r#"<path d="M11.75 6 L13.75 8 L11.75 10"/>"#,
    r#"<path d="M10 11.75 L8 13.75 L6 11.75"/>"#,
    r#"<path d="M4.25 10 L2.25 8 L4.25 6"/>"#,
    r#"</g>"#,
);

/// The static geometry for a line icon.
pub const fn line_body(name: LineIconName) -> &'static str {
    match name {
        LineIconName::Gauge => LINE_GAUGE,
        LineIconName::Mouse => LINE_MOUSE,
        LineIconName::Sliders => LINE_SLIDERS,
        LineIconName::Plus => LINE_PLUS,
        LineIconName::Minus => LINE_MINUS,
        LineIconName::Close => LINE_CLOSE,
        LineIconName::Refresh => LINE_REFRESH,
        LineIconName::Battery => LINE_BATTERY,
        LineIconName::Bolt => LINE_BOLT,
        LineIconName::Trash => LINE_TRASH,
        LineIconName::Pencil => LINE_PENCIL,
        LineIconName::Check => LINE_CHECK,
        LineIconName::Search => LINE_SEARCH,
        LineIconName::Power => LINE_POWER,
        LineIconName::Sun => LINE_SUN,
        LineIconName::Moon => LINE_MOON,
        LineIconName::Chevron => LINE_CHEVRON,
        LineIconName::Move => LINE_MOVE,
    }
}

/// Build the complete SVG document for a line icon at `size_px`.
///
/// `stroke-width` is expressed in viewBox units so the rendered stroke stays
/// [`LINE_STROKE_PX`] at any size (a size of 0 is clamped to 1 for the math).
pub fn line_svg(name: LineIconName, size_px: f32) -> String {
    line_svg_with_stroke(name, size_px, LINE_STROKE_PX)
}

fn line_svg_with_stroke(name: LineIconName, size_px: f32, stroke_px: f32) -> String {
    line_svg_in_viewbox(name, size_px, stroke_px, 0.0)
}

fn line_svg_in_viewbox(name: LineIconName, size_px: f32, stroke_px: f32, pad: f32) -> String {
    let stroke = stroke_px * 24.0 / clamp_size(size_px).max(1.0);
    let start = -pad + 0.0;
    let extent = 24.0 + 2.0 * pad;
    format!(
        concat!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="{start} {start} {extent} {extent}" fill="none">"#,
            r#"<g stroke="currentColor" stroke-width="{stroke:.4}" stroke-linecap="round" "#,
            r#"stroke-linejoin="round">{body}</g></svg>"#
        ),
        start = start,
        extent = extent,
        stroke = stroke,
        body = line_body(name),
    )
}

/// Render a line icon as a GPUI element.
pub fn line_icon(name: LineIconName, size_px: f32, color: impl Into<Hsla>) -> impl IntoElement {
    let data = line_svg(name, size_px);
    svg()
        .data(data.as_bytes())
        .size(px(clamp_size(size_px)))
        .text_color(color)
}

/// A line glyph with an explicit layout-pixel stroke, including the visible round caps.
pub fn line_icon_with_stroke(
    name: LineIconName,
    size_px: f32,
    stroke_px: f32,
    color: impl Into<Hsla>,
) -> impl IntoElement {
    let side = clamp_size(size_px).max(1.0);
    let data = line_svg_in_viewbox(name, side, stroke_px, 12.0 * stroke_px / side);
    div().relative().flex_none().size(px(side)).child(
        svg()
            .data(data.as_bytes())
            .absolute()
            .top(px(-stroke_px * 0.5))
            .left(px(-stroke_px * 0.5))
            .size(px(side + stroke_px))
            .text_color(color),
    )
}

const PHOTO_BATTERY_FRAME: &str = concat!(
    r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 30 16">"#,
    r#"<rect x="1" y="1.6" width="24" height="12.8" rx="3.4" fill="none" stroke="white" stroke-width="1.4"/>"#,
    r#"<rect x="26.2" y="5.2" width="2.6" height="5.6" rx="1.2" fill="white"/></svg>"#,
);

fn photo_battery_fill_width(level: Option<f32>) -> f32 {
    let level = level.filter(|value| value.is_finite()).unwrap_or(0.0);
    (18.0 * (level.clamp(0.0, 100.0) / 100.0)).max(1.2)
}

/// The photo card's 30×16 battery, rendered as two independently tinted alpha masks.
pub fn photo_battery_icon(
    width_px: f32,
    height_px: f32,
    level: Option<f32>,
    frame: Hsla,
    fill: Hsla,
) -> impl IntoElement {
    let width = photo_battery_fill_width(level);
    let fill_svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 30 16"><rect x="3" y="3.6" width="{width:.2}" height="8.8" rx="2" fill="white"/></svg>"#,
    );
    div()
        .relative()
        .flex_none()
        .w(px(width_px))
        .h(px(height_px))
        .child(
            svg()
                .absolute()
                .inset_0()
                .size_full()
                .data(PHOTO_BATTERY_FRAME.as_bytes())
                .text_color(frame.opacity(0.45)),
        )
        .child(
            svg()
                .absolute()
                .inset_0()
                .size_full()
                .data(fill_svg.as_bytes())
                .text_color(fill),
        )
}

/// Nine rounded paths sharing a viewport without per-tile pixel snapping.
pub fn photo_grid_icon(size_px: f32, scales: [f32; 9], color: Hsla) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            let mut path = PathBuilder::fill();
            for (index, scale) in scales.into_iter().enumerate() {
                if !scale.is_finite() || scale <= 0.0 {
                    continue;
                }
                let (tile, r) = photo_grid_tile(index, scale, bounds);
                let (l, t, right, b) = (tile.left(), tile.top(), tile.right(), tile.bottom());
                let radii = point(r, r);
                path.move_to(point(l + r, t));
                path.line_to(point(right - r, t));
                path.arc_to(radii, px(0.0), false, true, point(right, t + r));
                path.line_to(point(right, b - r));
                path.arc_to(radii, px(0.0), false, true, point(right - r, b));
                path.line_to(point(l + r, b));
                path.arc_to(radii, px(0.0), false, true, point(l, b - r));
                path.line_to(point(l, t + r));
                path.arc_to(radii, px(0.0), false, true, point(l + r, t));
                path.close();
            }
            if let Ok(path) = path.build() {
                window.paint_path(path, color);
            }
        },
    )
    .flex_none()
    .size(px(clamp_size(size_px)))
}

fn photo_grid_tile(index: usize, scale: f32, viewport: Bounds<Pixels>) -> (Bounds<Pixels>, Pixels) {
    // 24-unit viewBox: 5-unit tiles on a 6.3-unit pitch.
    let unit = viewport.size.width / 24.0;
    let center = viewport.origin
        + point(
            unit * (5.7 + 6.3 * (index % 3) as f32),
            unit * (5.7 + 6.3 * (index / 3) as f32),
        );
    let side = unit * (5.0 * scale);
    let tile = Bounds {
        origin: center - point(side / 2.0, side / 2.0),
        size: size(side, side),
    };
    (tile, unit * (1.5 * scale))
}

fn theme_toggle_svg(sun_amount: f32) -> String {
    // GPUI keys the alpha atlas by SVG data and raster size. Limit the morph
    // to 49 reusable masks per size; rounding moves a ray tip by about 1/8 unit.
    const MORPH_STEPS: f32 = 48.0;
    let sun = (clamp01(sun_amount) * MORPH_STEPS).round() / MORPH_STEPS;
    // The cutout scales about its top-right corner, not its center.
    let cutout = 1.0 - sun;
    format!(
        concat!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="-12 -12 24 24" fill="currentColor">"##,
            r##"<defs><mask id="vxe-theme-cutout" maskUnits="userSpaceOnUse" x="-12" y="-12" width="24" height="24" mask-type="luminance">"##,
            r##"<rect x="-12" y="-12" width="24" height="24" fill="white"/>"##,
            r##"<circle cx="-5.5" cy="5.5" r="5.5" transform="translate(8.5 -6.5) scale({cutout:.6})" fill="black"/>"##,
            r##"</mask></defs><g mask="url(#vxe-theme-cutout)">"##,
            r##"<g transform="scale({sun:.6})">"##,
            r##"<path d="M-1.5 -12h3v4h-3z M-1.5 8h3v4h-3z"/>"##,
            r##"<path d="M-1.5 -12h3v4h-3z M-1.5 8h3v4h-3z" transform="rotate(120)"/>"##,
            r##"<path d="M-1.5 -12h3v4h-3z M-1.5 8h3v4h-3z" transform="rotate(240)"/>"##,
            r##"</g><circle r="7.5"/></g></svg>"##,
        ),
        sun = sun,
        cutout = cutout,
    )
}

/// The theme toggle's centered 24-unit glyph: a 15 px disc with either an 11 px
/// crescent cutout or six 3×4 px rays. `sun_amount` ranges from 0 to 1.
/// The cutout reveals the actual button; the old background argument is unused.
pub fn theme_toggle_icon(
    zoom: f32,
    sun_amount: f32,
    foreground: Hsla,
    _background: Hsla,
) -> impl IntoElement {
    svg()
        .data(theme_toggle_svg(sun_amount).as_bytes())
        .flex_none()
        .size(px(clamp_size(24.0 * zoom)))
        .text_color(foreground)
}

// -------------------------------------------------------------------------
// Device icons (6)
// -------------------------------------------------------------------------

/// The six filled device silhouettes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DeviceIconName {
    /// Mouse with a slot mask.
    Mouse,
    /// Keyboard with key cut-outs.
    Keyboard,
    /// Headset (arc + ear cups).
    Headset,
    /// Earbuds (two buds + stems).
    Earbuds,
    /// Gamepad with two button holes.
    Gamepad,
}

impl DeviceIconName {
    /// Every device icon, in design order.
    pub const ALL: [DeviceIconName; 5] = [
        DeviceIconName::Mouse,
        DeviceIconName::Keyboard,
        DeviceIconName::Headset,
        DeviceIconName::Earbuds,
        DeviceIconName::Gamepad,
    ];

    /// Number of device icons.
    pub const fn count() -> usize {
        Self::ALL.len()
    }

    /// The `name` string.
    pub const fn as_str(self) -> &'static str {
        match self {
            DeviceIconName::Mouse => "mouse",
            DeviceIconName::Keyboard => "keyboard",
            DeviceIconName::Headset => "headset",
            DeviceIconName::Earbuds => "earbuds",
            DeviceIconName::Gamepad => "gamepad",
        }
    }
}

const DEVICE_MOUSE: &str = concat!(
    r#"<defs><mask id="vxe-device-mouse" maskUnits="userSpaceOnUse" x="0" y="0" width="24" height="24">"#,
    r#"<rect x="4.56" y="0" width="14.88" height="24" rx="7.44" fill="white"/>"#,
    r#"<g stroke="black" stroke-width="2.6" stroke-linecap="round" fill="none">"#,
    r#"<line x1="12" y1="0" x2="12" y2="9.6"/><line x1="4.56" y1="9.6" x2="19.44" y2="9.6"/>"#,
    r#"</g></mask></defs>"#,
    r#"<rect x="4.56" y="0" width="14.88" height="24" rx="7.44" fill="currentColor" mask="url(#vxe-device-mouse)"/>"#,
);
const DEVICE_KEYBOARD: &str = concat!(
    r#"<defs><mask id="vxe-device-keyboard" maskUnits="userSpaceOnUse" x="0" y="0" width="24" height="24">"#,
    r#"<rect x="0" y="5.066" width="24" height="13.868" rx="2.496" fill="white"/>"#,
    r#"<g fill="black">"#,
    r#"<rect x="1.6" y="7.111" width="4.467" height="2.667" rx="0.622"/>"#,
    r#"<rect x="7.045" y="7.111" width="4.467" height="2.667" rx="0.622"/>"#,
    r#"<rect x="12.49" y="7.111" width="4.467" height="2.667" rx="0.622"/>"#,
    r#"<rect x="17.935" y="7.111" width="4.467" height="2.667" rx="0.622"/>"#,
    r#"<rect x="1.6" y="12.8" width="3.2" height="2.667" rx="0.622"/>"#,
    r#"<rect x="5.778" y="12.8" width="16.622" height="2.667" rx="0.622"/>"#,
    r#"</g></mask></defs>"#,
    r#"<rect x="0" y="5.066" width="24" height="13.868" rx="2.496" fill="currentColor" mask="url(#vxe-device-keyboard)"/>"#,
);
const DEVICE_HEADSET: &str = concat!(
    r#"<path d="M2.51 10.21 A10.1 12.63 0 0 1 21.49 10.21" fill="none" stroke="currentColor" stroke-width="3.79" stroke-linecap="butt"/>"#,
    r#"<rect x="0.07" y="11.75" width="5.79" height="12.25" rx="2.53" fill="currentColor"/>"#,
    r#"<rect x="18.14" y="11.75" width="5.79" height="12.25" rx="2.53" fill="currentColor"/>"#,
);
const DEVICE_EARBUDS: &str = concat!(
    r#"<circle cx="6.24" cy="7.2" r="3.84" fill="currentColor"/>"#,
    r#"<circle cx="17.76" cy="7.2" r="3.84" fill="currentColor"/>"#,
    r#"<rect x="4.8" y="7.2" width="2.88" height="12.96" rx="1.44" fill="currentColor"/>"#,
    r#"<rect x="16.32" y="7.2" width="2.88" height="12.96" rx="1.44" fill="currentColor"/>"#,
);
// Smooth closed outline generated from the PAD_HALF table
// (Catmull-Rom control points, scale 0.6, centred at 12,12).
const DEVICE_GAMEPAD_PATH: &str = "M12 3.66 C13.1 3.66 14.37 3.56 15.3 3.66 C16.23 3.76 16.85 3.9 17.58 4.26 C18.31 4.62 19.09 5.32 19.68 5.82 C20.27 6.32 20.77 6.82 21.12 7.26 C21.47 7.7 21.49 7.7 21.78 8.46 C22.07 9.22 22.52 10.75 22.86 11.82 C23.2 12.89 23.63 14.09 23.82 14.88 C24.01 15.67 24.02 15.97 24 16.56 C23.98 17.15 23.91 17.9 23.7 18.42 C23.49 18.94 23.16 19.35 22.74 19.68 C22.32 20.01 21.52 20.32 21.18 20.4 C20.84 20.48 21.33 20.75 20.7 20.16 C20.07 19.57 18.25 17.54 17.4 16.86 C16.55 16.18 16.5 16.21 15.6 16.08 C14.7 15.95 13.2 16.08 12 16.08 C10.8 16.08 9.3 15.95 8.4 16.08 C7.5 16.21 7.45 16.18 6.6 16.86 C5.75 17.54 3.93 19.57 3.3 20.16 C2.67 20.75 3.16 20.48 2.82 20.4 C2.48 20.32 1.68 20.01 1.26 19.68 C0.84 19.35 0.51 18.94 0.3 18.42 C0.09 17.9 0.02 17.15 0 16.56 C-0.02 15.97 -0.01 15.67 0.18 14.88 C0.37 14.09 0.8 12.89 1.14 11.82 C1.48 10.75 1.93 9.22 2.22 8.46 C2.51 7.7 2.53 7.7 2.88 7.26 C3.23 6.82 3.73 6.32 4.32 5.82 C4.91 5.32 5.69 4.62 6.42 4.26 C7.15 3.9 7.77 3.76 8.7 3.66 C9.63 3.56 10.9 3.66 12 3.66 Z";

/// The static geometry for a device icon.
pub const fn device_body(name: DeviceIconName) -> &'static str {
    match name {
        DeviceIconName::Mouse => DEVICE_MOUSE,
        DeviceIconName::Keyboard => DEVICE_KEYBOARD,
        DeviceIconName::Headset => DEVICE_HEADSET,
        DeviceIconName::Earbuds => DEVICE_EARBUDS,
        DeviceIconName::Gamepad => DEVICE_GAMEPAD_PATH,
    }
}

/// Build the complete SVG document for a device icon.
pub fn device_svg(name: DeviceIconName) -> String {
    let body = match name {
        // The gamepad outline needs a mask around its button holes.
        DeviceIconName::Gamepad => format!(
            concat!(
                r#"<defs><mask id="vxe-device-gamepad" maskUnits="userSpaceOnUse" x="0" y="0" width="24" height="24">"#,
                r#"<path d="{path}" fill="white"/>"#,
                r#"<circle cx="6.18" cy="8.34" r="1.56" fill="black"/>"#,
                r#"<circle cx="15.12" cy="11.82" r="1.56" fill="black"/>"#,
                r#"</mask></defs>"#,
                r#"<path d="{path}" fill="currentColor" mask="url(#vxe-device-gamepad)"/>"#
            ),
            path = DEVICE_GAMEPAD_PATH,
        ),
        other => device_body(other).to_string(),
    };
    format!(
        concat!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none">"#,
            r#"{body}</svg>"#
        ),
        body = body,
    )
}

/// Render a device icon as a GPUI element.
pub fn device_icon(name: DeviceIconName, size_px: f32, color: impl Into<Hsla>) -> impl IntoElement {
    let data = device_svg(name);
    svg()
        .data(data.as_bytes())
        .size(px(clamp_size(size_px)))
        .text_color(color)
}

// -------------------------------------------------------------------------
// Tray style previews (3)
// -------------------------------------------------------------------------

/// The tray icon styles previewed in settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TrayStyleIcon {
    /// Lightning bolt with a level clip.
    Bolt,
    /// Progress ring.
    Ring,
    /// Battery body with a fill bar.
    Battery,
}

impl TrayStyleIcon {
    /// Every tray style.
    pub const ALL: [TrayStyleIcon; 3] = [
        TrayStyleIcon::Bolt,
        TrayStyleIcon::Ring,
        TrayStyleIcon::Battery,
    ];

    /// Number of tray styles.
    pub const fn count() -> usize {
        Self::ALL.len()
    }

    /// Settings key (`bolt` / `ring` / `battery`).
    pub const fn as_str(self) -> &'static str {
        match self {
            TrayStyleIcon::Bolt => "bolt",
            TrayStyleIcon::Ring => "ring",
            TrayStyleIcon::Battery => "battery",
        }
    }
}

const TRAY_BOLT_PATH: &str = "M36 6.667 L16 36 H29.333 L26.667 57.333 L48 28 H33.333 Z";

/// Build the 64-unit SVG document for a tray style preview at `level` (0..100).
pub fn tray_style_svg(kind: TrayStyleIcon, level: f32) -> String {
    let level = if level.is_nan() {
        0.0
    } else {
        level.clamp(0.0, 100.0)
    };
    let body = match kind {
        TrayStyleIcon::Bolt => {
            let clip_y = 57.333 - 50.666 * level / 100.0;
            let fill = if level > 0.0 {
                format!(
                    r#"<path d="{TRAY_BOLT_PATH}" fill="currentColor" clip-path="url(#vxe-tray-bolt-clip)"/>"#
                )
            } else {
                String::new()
            };
            format!(
                concat!(
                    r#"<defs><clipPath id="vxe-tray-bolt-clip"><rect x="0" y="{clip_y:.3}" width="64" height="64"/></clipPath></defs>"#,
                    r#"{fill}<path d="{path}" stroke="currentColor" stroke-width="4" stroke-linejoin="round" opacity="0.63"/>"#
                ),
                clip_y = clip_y,
                fill = fill,
                path = TRAY_BOLT_PATH,
            )
        }
        TrayStyleIcon::Ring => {
            let dash = 2.0 * std::f32::consts::PI * 24.0 * level / 100.0;
            let progress = if level > 0.0 {
                format!(
                    r#"<circle cx="32" cy="32" r="24" stroke="currentColor" stroke-width="8" stroke-dasharray="{dash:.2} 150.80" transform="rotate(-90 32 32)"/>"#
                )
            } else {
                String::new()
            };
            let mut body = String::from(
                r#"<circle cx="32" cy="32" r="24" stroke="currentColor" stroke-width="8" opacity="0.32"/>"#,
            );
            body.push_str(&progress);
            body
        }
        TrayStyleIcon::Battery => {
            let fill_width = 38.0 * (level / 100.0).max(0.06);
            format!(
                concat!(
                    r#"<rect x="6" y="18" width="46" height="28" rx="6" stroke="currentColor" stroke-width="4"/>"#,
                    r#"<rect x="54" y="26" width="4" height="12" rx="2" fill="currentColor"/>"#,
                    r#"<rect x="10" y="22" width="{fill_width:.2}" height="20" rx="3" fill="currentColor"/>"#
                ),
                fill_width = fill_width,
            )
        }
    };
    format!(
        concat!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64" fill="none">"#,
            r#"{body}</svg>"#
        ),
        body = body,
    )
}

/// Render a tray style preview as a GPUI element.
pub fn tray_style_icon(
    kind: TrayStyleIcon,
    level: f32,
    size_px: f32,
    color: impl Into<Hsla>,
) -> impl IntoElement {
    let data = tray_style_svg(kind, level);
    svg()
        .data(data.as_bytes())
        .size(px(clamp_size(size_px)))
        .text_color(color)
}

// -------------------------------------------------------------------------
// Refresh arc
// -------------------------------------------------------------------------

const REFRESH_PATHS: &str = concat!(
    r#"<path d="M23 4 L23 10 L17 10"/>"#,
    r#"<path d="M1 20 L1 14 L7 14"/>"#,
    r#"<path d="M3.51 9 C4.541 6.087 6.994 3.906 10.008 3.224 C13.022 2.542 16.175 3.454 18.36 5.64 L23 10"/>"#,
    r#"<path d="M1 14 L5.64 18.36 C7.825 20.546 10.978 21.458 13.992 20.776 C17.006 20.094 19.459 17.913 20.49 15"/>"#,
);

/// Build the static refresh arc SVG at `size_px`, rotated by `rotation_deg`.
///
/// The icon itself never animates: `busy` callers drive `rotation_deg` from
/// [`crate::motion::refresh_spin_rotation`]. When `busy` is false the arc rests at
/// 0°, the paused state.
pub fn refresh_svg(size_px: f32, busy: bool, rotation_deg: f32) -> String {
    let rotation = if busy && rotation_deg.is_finite() {
        clean_zero(rotation_deg)
    } else {
        0.0
    };
    refresh_svg_in_viewbox(size_px, REFRESH_STROKE_PX, rotation, "0 0 24 24")
}

fn refresh_svg_in_viewbox(size_px: f32, stroke_px: f32, rotation: f32, viewbox: &str) -> String {
    let stroke = stroke_px * 24.0 / clamp_size(size_px).max(1.0);
    format!(
        concat!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="{viewbox}" fill="none">"#,
            r#"<g transform="rotate({rotation:.3} 12 12)" stroke="currentColor" "#,
            r#"stroke-width="{stroke:.4}" stroke-linecap="round" stroke-linejoin="round">"#,
            r#"{paths}</g></svg>"#
        ),
        viewbox = viewbox,
        rotation = rotation,
        stroke = stroke,
        paths = REFRESH_PATHS,
    )
}

/// Render the static refresh arc as a GPUI element.
pub fn refresh_icon(
    size_px: f32,
    color: impl Into<Hsla>,
    busy: bool,
    rotation_deg: f32,
) -> impl IntoElement {
    let data = refresh_svg(size_px, busy, rotation_deg);
    svg()
        .data(data.as_bytes())
        .size(px(clamp_size(size_px)))
        .text_color(color)
}

fn caption_refresh_svg(size_px: f32, stroke_px: f32) -> String {
    refresh_svg_in_viewbox(size_px, stroke_px, 0.0, "-4 -4 32 32")
}

/// The header refresh glyph; its 2 px design stroke scales with the header.
pub fn caption_refresh_icon(
    size_px: f32,
    stroke_px: f32,
    color: impl Into<Hsla>,
    rotation_deg: f32,
) -> impl IntoElement {
    let side = clamp_size(size_px).max(1.0);
    // The SVG lets the ends extend past the viewBox. Pad the sprite before
    // rotating so the full silhouette survives in GPUI's alpha atlas.
    let data = caption_refresh_svg(side, stroke_px);
    div().relative().flex_none().size(px(side)).child(
        svg()
            .data(data.as_bytes())
            .absolute()
            .top(px(-side / 6.0))
            .left(px(-side / 6.0))
            .size(px(side * 4.0 / 3.0))
            .text_color(color)
            .with_transformation(Transformation::rotate(radians(rotation_deg.to_radians()))),
    )
}

// -------------------------------------------------------------------------
// Lottie approximations (trash / menu)
// -------------------------------------------------------------------------

/// Trash icon opened by animation progress (`0.0` closed, `1.0` lid fully open).
///
/// Frames 0–5: the lid group rotates 0→20° around `(23.003, 10)` and rises
/// 3 units; the body drops 1 unit. Progress is eased with the original
/// translate curve's ease-out.
pub fn trash_svg(progress: f32) -> String {
    let p = clamp01(progress);
    let eased = EASE_OUT.sample(p);
    let lid_dy = clean_zero(-3.0 * eased);
    let lid_rotation = clean_zero(20.0 * eased);
    let body_dy = clean_zero(eased);
    format!(
        concat!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32" fill="none">"#,
            r#"<g stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">"#,
            r#"<g transform="translate(0 {lid_dy:.3}) rotate({lid_rotation:.3} 23.003 10)">"#,
            r#"<path d="M12 10 L12 8 Q12 6 14 6 L18 6 Q20 6 20 8 L20 10"/>"#,
            r#"<path d="M7 10 H25"/>"#,
            r#"</g>"#,
            r#"<g transform="translate(0 {body_dy:.3})">"#,
            r#"<path d="M23 10 L23 24 Q23 26 21 26 L11 26 Q9 26 9 24 L9 10"/>"#,
            r#"<path d="M18 15 V21"/><path d="M14 15 V21"/>"#,
            r#"</g></g></svg>"#
        ),
        lid_dy = lid_dy,
        lid_rotation = lid_rotation,
        body_dy = body_dy,
    )
}

/// Render the trash icon at Lottie `progress` (`0.0..=1.0`).
pub fn trash_icon(size_px: f32, color: impl Into<Hsla>, progress: f32) -> impl IntoElement {
    let data = trash_svg(progress);
    svg()
        .data(data.as_bytes())
        .size(px(clamp_size(size_px)))
        .text_color(color)
}

/// Menu toggle icon at animation `progress` (`0.0` hamburger, `1.0` X).
///
/// Frames 0–21: the top stroke trims its start by
/// 23% and moves 1.25 units left before rotating +45° around `(7.504, 6.429)`; the
/// middle stroke rotates −45° around `(11.998, 12.168)`; the bottom stroke trims
/// its end by 23%, moves 1.125 units right and rotates +45° around
/// `(16.5, 17.828)`.
pub fn menu_svg(progress: f32) -> String {
    menu_svg_in_viewbox(progress, "0 0 32 32")
}

pub(crate) fn menu_svg_in_viewbox(progress: f32, viewbox: &str) -> String {
    let p = clamp01(progress);

    // Frames 0–10: horizontal position; frames 10–20: rotation.
    let move_p = EASE_OUT.sample(clamp01(p * 2.0));
    let rotate_p = EASE_OUT.sample(clamp01((p - 0.5) * 2.0));
    let middle_rotate_p = EASE_OUT.sample(clamp01(p / 0.75));

    // Top stroke: trim-start 0→23%, translate 0→−1.25, rotate 0→45°.
    let top_x1 = clean_zero(16.5 - 9.0 * 0.23 * p);
    let top_dx = clean_zero(-1.25 * move_p);
    let top_rotation = clean_zero(45.0 * rotate_p);

    // Middle stroke: rotate 0→−45° around its centre.
    let middle_rotation = clean_zero(-45.0 * middle_rotate_p);

    // Bottom stroke: trim-end 100→77%, translate 0→+1.125, rotate 0→45°.
    let bottom_x2 = clean_zero(7.5 + 9.0 * 0.23 * p);
    let bottom_dx = clean_zero(1.125 * move_p);
    let bottom_rotation = clean_zero(45.0 * rotate_p);

    format!(
        concat!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="{viewbox}" fill="none">"#,
            r#"<g stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">"#,
            r#"<g transform="translate({top_dx:.3} 0) rotate({top_rotation:.3} 7.504 6.429)">"#,
            r#"<line x1="{top_x1:.3}" y1="6.443" x2="7.5" y2="6.443"/></g>"#,
            r#"<g transform="rotate({middle_rotation:.3} 11.998 12.168)">"#,
            r#"<line x1="20" y1="12.172" x2="4" y2="12.172"/></g>"#,
            r#"<g transform="translate({bottom_dx:.3} 0) rotate({bottom_rotation:.3} 16.5 17.828)">"#,
            r#"<line x1="16.5" y1="17.828" x2="{bottom_x2:.3}" y2="17.828"/></g>"#,
            r#"</g></svg>"#
        ),
        viewbox = viewbox,
        top_dx = top_dx,
        top_rotation = top_rotation,
        top_x1 = top_x1,
        middle_rotation = middle_rotation,
        bottom_dx = bottom_dx,
        bottom_rotation = bottom_rotation,
        bottom_x2 = bottom_x2,
    )
}

/// Render the menu toggle at Lottie `progress` (`0.0..=1.0`).
pub fn menu_icon(size_px: f32, color: impl Into<Hsla>, progress: f32) -> impl IntoElement {
    let data = menu_svg(progress);
    svg()
        .data(data.as_bytes())
        .size(px(clamp_size(size_px)))
        .text_color(color)
}

// -------------------------------------------------------------------------
// Helpers
// -------------------------------------------------------------------------

/// Clamp a user size into a finite, non-negative pixel value.
fn clamp_size(size_px: f32) -> f32 {
    if size_px.is_finite() {
        size_px.max(0.0)
    } else {
        0.0
    }
}

/// Clamp progress to `0..=1` treating NaN as 0.
fn clamp01(value: f32) -> f32 {
    if value.is_nan() {
        0.0
    } else {
        value.clamp(0.0, 1.0)
    }
}

/// Fold `-0.0` into `0.0` so formatted SVG data is stable and readable.
fn clean_zero(value: f32) -> f32 {
    if value == 0.0 { 0.0 } else { value }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::black;

    fn has_geometry(svg: &str) -> bool {
        ["<path", "<line", "<circle", "<rect"]
            .iter()
            .any(|tag| svg.contains(tag))
    }

    #[test]
    fn line_icon_count_and_order_match_the_baseline() {
        assert_eq!(LineIconName::count(), 18);
        assert_eq!(LineIconName::ALL.len(), 18);
        let names: Vec<&str> = LineIconName::ALL.iter().map(|n| n.as_str()).collect();
        assert_eq!(
            names,
            vec![
                "gauge", "mouse", "sliders", "plus", "minus", "close", "refresh", "battery",
                "bolt", "trash", "pencil", "check", "search", "power", "sun", "moon", "chevron",
                "move",
            ]
        );
        for name in LineIconName::ALL {
            assert!(!line_body(name).is_empty(), "{name:?}");
            assert!(has_geometry(line_body(name)), "{name:?}");
        }
    }

    #[test]
    fn every_line_icon_builds_a_valid_recolorable_document() {
        for name in LineIconName::ALL {
            for size in [0.0_f32, 14.0, 18.0, 24.0, 30.0] {
                let doc = line_svg(name, size);
                assert!(doc.starts_with("<svg"), "{name:?} {size}");
                assert!(doc.ends_with("</svg>"), "{name:?} {size}");
                assert!(doc.contains("viewBox=\"0 0 24 24\""), "{name:?}");
                assert!(doc.contains("currentColor"), "{name:?}");
                assert!(has_geometry(&doc), "{name:?}");
                assert!(!doc.contains("NaN"), "{name:?} {size}");
                assert!(!doc.contains("inf"), "{name:?} {size}");
            }
        }
    }

    #[test]
    fn line_stroke_scales_with_size() {
        let at_24 = line_svg(LineIconName::Plus, 24.0);
        let at_48 = line_svg(LineIconName::Plus, 48.0);
        assert!(at_24.contains("stroke-width=\"1.6000\""));
        assert!(at_48.contains("stroke-width=\"0.8000\""));
        // Size 0 cannot divide by zero: the stroke math clamps to a 1 px reference.
        let at_0 = line_svg(LineIconName::Plus, 0.0);
        assert!(at_0.contains("stroke-width=\"38.4000\""));
    }

    #[test]
    fn device_icon_count_and_documents() {
        assert_eq!(DeviceIconName::count(), 5);
        let names: Vec<&str> = DeviceIconName::ALL.iter().map(|n| n.as_str()).collect();
        assert_eq!(
            names,
            vec!["mouse", "keyboard", "headset", "earbuds", "gamepad"]
        );
        for name in DeviceIconName::ALL {
            assert!(!device_body(name).is_empty(), "{name:?}");
            let doc = device_svg(name);
            assert!(doc.contains("currentColor"), "{name:?}");
            assert!(has_geometry(&doc), "{name:?}");
            assert!(doc.contains("viewBox=\"0 0 24 24\""), "{name:?}");
            // Masks must carry their own ids and a reference to them.
            if doc.contains("<mask") {
                assert!(doc.contains("url(#vxe-device-"), "{name:?}");
            }
        }
        // The gamepad outline is generated from its own path constant.
        assert!(DEVICE_GAMEPAD_PATH.starts_with("M12 3.66 C"));
        assert!(DEVICE_GAMEPAD_PATH.ends_with('Z'));
    }

    #[test]
    fn tray_style_count_and_levels() {
        assert_eq!(TrayStyleIcon::count(), 3);
        assert_eq!(TrayStyleIcon::Bolt.as_str(), "bolt");
        assert_eq!(TrayStyleIcon::Ring.as_str(), "ring");
        assert_eq!(TrayStyleIcon::Battery.as_str(), "battery");

        for kind in TrayStyleIcon::ALL {
            for level in [-20.0_f32, 0.0, 60.0, 100.0, 200.0] {
                let doc = tray_style_svg(kind, level);
                assert!(doc.contains("currentColor"), "{kind:?} {level}");
                assert!(has_geometry(&doc), "{kind:?} {level}");
                assert!(doc.contains("viewBox=\"0 0 64 64\""), "{kind:?}");
                assert!(!doc.contains("NaN"), "{kind:?} {level}");
            }
        }

        let empty = tray_style_svg(TrayStyleIcon::Bolt, 0.0);
        let full = tray_style_svg(TrayStyleIcon::Bolt, 100.0);
        assert!(!empty.contains("clip-path"));
        assert!(full.contains("clip-path"));
        assert_ne!(empty, full);

        let ring_0 = tray_style_svg(TrayStyleIcon::Ring, 0.0);
        let ring_50 = tray_style_svg(TrayStyleIcon::Ring, 50.0);
        assert_ne!(ring_0, ring_50);
        assert!(ring_50.contains("75.39") || ring_50.contains("75.40")); // π×24
        assert!(tray_style_svg(TrayStyleIcon::Battery, 0.0).contains("width=\"2.28\""));
        assert!(tray_style_svg(TrayStyleIcon::Battery, 100.0).contains("width=\"38.00\""));
        // Out-of-range levels clamp identically to the endpoints.
        assert_eq!(full, tray_style_svg(TrayStyleIcon::Bolt, 200.0));
        assert_eq!(ring_0, tray_style_svg(TrayStyleIcon::Ring, -20.0));
    }

    #[test]
    fn photo_battery_fill_keeps_the_empty_sliver_and_full_headroom() {
        for (level, width) in [
            (None, 1.2),
            (Some(0.0), 1.2),
            (Some(50.0), 9.0),
            (Some(100.0), 18.0),
        ] {
            assert_eq!(photo_battery_fill_width(level), width);
        }
    }

    #[test]
    fn theme_toggle_raster_has_a_transparent_cutout_and_six_sun_rays() {
        let renderer = gpui::SvgRenderer::new(std::sync::Arc::new(()));
        let raster = |sun| {
            renderer
                .render_single_frame(theme_toggle_svg(sun).as_bytes(), 2.0)
                .expect("the theme toggle should rasterize with GPUI's resvg backend")
        };
        let moon = raster(0.0);
        let mid = raster(0.5);
        let sun = raster(1.0);
        let alpha = |image: &gpui::RenderImage, x: usize, y: usize| {
            assert_eq!(
                image.size(0),
                size(gpui::DevicePixels(96), gpui::DevicePixels(96))
            );
            image.as_bytes(0).expect("raster should have one frame")[(y * 96 + x) * 4 + 3]
        };

        assert_eq!(alpha(&moon, 32, 52), 255, "the crescent body stays opaque");
        assert_eq!(
            alpha(&moon, 60, 40),
            0,
            "the crescent cuts through to the button"
        );
        assert_eq!(
            alpha(&mid, 60, 40),
            255,
            "the cutout shrinks toward its top-right anchor"
        );
        assert_eq!(
            alpha(&mid, 70, 32),
            0,
            "the cutout is still present halfway through"
        );
        assert_eq!(alpha(&sun, 68, 36), 255, "the sun disc fills the cutout");
        for (x, y) in [(48, 7), (82, 28), (82, 68), (48, 88), (13, 68), (13, 28)] {
            assert_eq!(alpha(&moon, x, y), 0, "moon ray at ({x}, {y})");
            assert_eq!(alpha(&sun, x, y), 255, "sun ray at ({x}, {y})");
        }
    }

    #[test]
    fn theme_toggle_reuses_svg_bytes_for_nearby_samples() {
        assert_eq!(theme_toggle_svg(0.5), theme_toggle_svg(0.501));
        assert_eq!(theme_toggle_svg(f32::NAN), theme_toggle_svg(0.0));
        assert_eq!(theme_toggle_svg(2.0), theme_toggle_svg(1.0));
        assert_ne!(theme_toggle_svg(0.5), theme_toggle_svg(0.55));
    }

    #[test]
    fn photo_grid_tiles_scale_around_their_own_centers() {
        let viewport = gpui::Bounds {
            origin: gpui::point(px(20.0), px(40.0)),
            size: size(px(24.0), px(24.0)),
        };
        let close = |actual: Pixels, expected: f32| (f32::from(actual) - expected).abs() < 0.001;
        for (index, (x, y)) in [
            (25.7, 45.7),
            (32.0, 45.7),
            (38.3, 45.7),
            (25.7, 52.0),
            (32.0, 52.0),
            (38.3, 52.0),
            (25.7, 58.3),
            (32.0, 58.3),
            (38.3, 58.3),
        ]
        .into_iter()
        .enumerate()
        {
            for (scale, side, corner) in [(1.0, 5.0, 1.5), (1.18, 5.9, 1.77)] {
                let (tile, radius) = photo_grid_tile(index, scale, viewport);
                assert!(
                    close(tile.center().x, x) && close(tile.center().y, y),
                    "tile {index} moved at scale {scale}"
                );
                assert!(close(tile.size.width, side) && close(tile.size.height, side));
                assert!(close(radius, corner));
            }
        }
    }

    #[test]
    fn caption_icon_strokes_keep_their_ratio_at_main_zoom() {
        let close = line_svg_with_stroke(LineIconName::Close, 14.4, 2.56);
        let refresh = caption_refresh_svg(14.4, 1.6);
        assert!(close.contains("stroke-width=\"4.2667\""));
        assert!(refresh.contains("stroke-width=\"2.6667\""));
    }

    #[test]
    fn refresh_arc_is_static_and_reduced_motion_friendly() {
        let resting = refresh_svg(18.0, false, 370.0);
        assert!(resting.contains("rotate(0.000 12 12)"));
        assert!(resting.contains("currentColor"));
        assert!(resting.contains("M23 4 L23 10 L17 10"));
        assert!(resting.contains("stroke-width=\"2.6667\""));

        let busy = refresh_svg(18.0, true, 370.0);
        assert!(busy.contains("rotate(370.000 12 12)"));
        assert_ne!(resting, busy);

        // No NaN leaks into the document.
        assert!(refresh_svg(0.0, true, f32::NAN).contains("rotate(0.000 12 12)"));
        assert!(refresh_svg(0.0, true, f32::INFINITY).contains("rotate(0.000 12 12)"));
    }

    #[test]
    fn trash_progress_endpoints_and_lid_geometry() {
        let closed = trash_svg(0.0);
        let open = trash_svg(1.0);
        assert_ne!(closed, open);
        assert!(closed.contains("translate(0 0.000) rotate(0.000 23.003 10)"));
        assert!(open.contains("rotate(20.000 23.003 10)"));
        assert!(open.contains("translate(0 -3.000)"));
        assert!(open.contains("translate(0 1.000)"));
        assert!(closed.contains("viewBox=\"0 0 32 32\""));
        assert!(closed.contains("currentColor"));
        assert!(!trash_svg(f32::NAN).contains("NaN"));
        assert_eq!(trash_svg(-1.0), closed);
        assert_eq!(trash_svg(2.0), open);
    }

    #[test]
    fn menu_progress_endpoints_and_x_rotation() {
        let hamburger = menu_svg(0.0);
        let cross = menu_svg(1.0);
        assert_ne!(hamburger, cross);
        assert!(hamburger.contains("rotate(0.000 7.504 6.429)"));
        assert!(hamburger.contains("rotate(0.000 11.998 12.168)"));
        assert!(hamburger.contains("x1=\"16.500\" y1=\"6.443\" x2=\"7.5\""));
        assert!(cross.contains("rotate(45.000 7.504 6.429)"));
        assert!(cross.contains("rotate(-45.000 11.998 12.168)"));
        assert!(cross.contains("rotate(45.000 16.5 17.828)"));
        assert!(cross.contains("viewBox=\"0 0 32 32\""));
        assert!(cross.contains("currentColor"));
        assert!(!menu_svg(f32::NAN).contains("NaN"));
        assert_eq!(menu_svg(-1.0), hamburger);
        assert_eq!(menu_svg(2.0), cross);
    }

    #[test]
    fn zero_sizes_never_panic() {
        // Builders and elements at every entry point; SVG elements are plain
        // structs, so this runs without an app context.
        let _ = line_svg(LineIconName::Gauge, 0.0);
        let _ = line_icon(LineIconName::Gauge, 0.0, black());
        let _ = line_icon(LineIconName::Move, -4.0, black());
        let _ = line_icon(LineIconName::Close, f32::NAN, black());
        let _ = device_svg(DeviceIconName::Keyboard);
        let _ = device_icon(DeviceIconName::Gamepad, 0.0, black());
        let _ = tray_style_svg(TrayStyleIcon::Ring, 0.0);
        let _ = tray_style_icon(TrayStyleIcon::Bolt, f32::NAN, 0.0, black());
        let _ = refresh_svg(0.0, true, 0.0);
        let _ = refresh_icon(0.0, black(), true, 0.0);
        let _ = trash_svg(0.0);
        let _ = trash_icon(0.0, black(), 0.5);
        let _ = menu_svg(0.0);
        let _ = menu_icon(0.0, black(), 0.5);
    }
}
