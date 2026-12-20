//! Low-battery notification capsule view (Step 6B static, Step 8A timeline).
//!
//! The alert surface is a transparent 696 × 160 design window that hosts one
//! centered capsule:
//!
//! - a 64 px accent badge (gradient + lightning) at the capsule's left edge;
//! - the title “电量不足” and the subtitle “{device} 剩余 {battery}%，请及时充电”;
//! - the right-aligned percentage;
//! - a blurred accent glow and the expanding accent ring behind/around the badge.
//!
//! Geometry comes from the old component constants (`WINDOW_W = 696`,
//! `BADGE = 64`, `TEXT_GAP = 14`, `MIN_PILL = 250`, `MAX_PILL = 600`) and every
//! design pixel is scaled through [`Metrics::surface`] with the user
//! `alert_scale`.
//!
//! # Timeline (Step 8A)
//!
//! [`NotificationView::new`] stores the start [`Instant`] and spawns one 16 ms
//! repaint task. Each `render` samples [`alert_channels`] at the elapsed
//! milliseconds and maps the [`AlertFrame`] onto the capsule: the pill width
//! interpolates 64 px → measured width (then shrinks after 5150 ms), the pop
//! transform is reproduced by rescaling the pill box about its center (GPUI has
//! no div `transform`), the badge/ring/glow follow their pop/out channels, the
//! text rises 10 px in / fades out, the shine band travels across the capsule
//! and the card background fades in at 180 ms. At 5850 ms the loop stops and the
//! frame holds the settled end state; hiding the window remains the Shell /
//! alert queue's job.
//!
//! Data: a queued low-battery alert ([`AppState::current_alert`]) supplies the
//! capsule name, level and accent; the debug `--surface alert` path falls back
//! to the first (lowest) readable status in [`AppState`], and a completely empty
//! list uses the core sample payload (threshold − 5 %). The title/subtitle honour
//! the `alert_title` / `alert_subtitle` templates from the config and otherwise
//! use the shipped defaults.

use std::time::{Duration, Instant};

use gpui::prelude::*;
use gpui::{
    BoxShadow, Context, Div, Entity, FontWeight, Hsla, IntoElement, Rgba, Subscription, Task, Window,
    div, linear_color_stop, linear_gradient, px, svg,
};
use serde_json::Value;
use vxe_core::battery::{BatteryState, DeviceStatus};
use vxe_core::refresh_policy::AlertPayload;
use vxe_core::surface::SurfaceId;
use vxe_ui::metrics::Metrics;
use vxe_ui::motion::{AlertFrame, alert_channels};
use vxe_ui::primitives::{color_mix, tracked_text_width};
use vxe_ui::text::{FONT_BODY, TextSpec};

use crate::state::AppState;
use crate::views::minimal_style::{pal, sync_button_motion};
use crate::views::window_motion;

// ---------------------------------------------------------------------------
// Design geometry (design pixels; scaled by Metrics)
// ---------------------------------------------------------------------------

/// Alert window design width (`WINDOW_W`).
pub const WINDOW_W: f32 = 696.0;
/// Alert window design height.
pub const WINDOW_H: f32 = 160.0;
/// Capsule height.
pub const PILL_H: f32 = 64.0;
/// Capsule corner radius (`border-radius: 32px`).
pub const PILL_RADIUS: f32 = 32.0;
/// Capsule top inset (vertically centered in the 160 px window).
pub const PILL_TOP: f32 = (WINDOW_H - PILL_H) / 2.0;
/// Smallest capsule width (`MIN_PILL`).
pub const MIN_PILL: f32 = 250.0;
/// Largest capsule width (`MAX_PILL`).
pub const MAX_PILL: f32 = 600.0;
/// Collapsed capsule width at the start of `pill-expand` / end of
/// `pill-shrink` (CSS keyframes use the 64 px badge width).
pub const COLLAPSED_PILL: f32 = BADGE_SIZE;

/// Badge diameter.
pub const BADGE_SIZE: f32 = 64.0;
/// Accent ring around the badge.
#[cfg(test)]
pub const BADGE_RING_SIZE: f32 = 72.0;
/// Accent ring stroke (`2.5px` in the old ring).
pub const BADGE_RING_STROKE: f32 = 2.5;
/// Lightning glyph size inside the badge.
pub const BADGE_BOLT_SIZE: f32 = 30.0;

/// Gap between the badge and the text block (`TEXT_GAP`).
pub const TEXT_GAP: f32 = 14.0;
/// Text block left inset (`left: 78px`).
pub const CONTENT_LEFT: f32 = BADGE_SIZE + TEXT_GAP;
/// Text block top inset (`top: 11px`).
pub const CONTENT_TOP: f32 = 11.0;
/// Title design font size.
pub const TITLE_SIZE: f32 = 19.0;
/// Title line height (`22px`).
pub const TITLE_LINE: f32 = 22.0;
/// Subtitle design font size.
pub const SUBTITLE_SIZE: f32 = 14.0;
/// Subtitle line height (`18px`).
pub const SUBTITLE_LINE: f32 = 18.0;
/// Title → subtitle gap.
pub const TEXT_GAP_Y: f32 = 3.0;

/// Text → capsule slack. The pill added `+4px` around an exactly measured
/// `scrollWidth`; GPUI has no pre-layout measurement, so the estimate gets a
/// wider 16 px pad to keep CJK + Latin lines from ellipsizing.
pub const TEXT_SLACK: f32 = 16.0;
/// Text block right inset from the capsule edge.
pub const CONTENT_RIGHT: f32 = 38.0;

/// Glow diameter (`width: 144px`).
pub const GLOW_SIZE: f32 = 144.0;
/// Glow top inset (`top: 8px`).
pub const GLOW_TOP: f32 = 8.0;
/// Glow starts 40 px left of the capsule (`- 40px`).
pub const GLOW_INSET: f32 = 40.0;

/// Shine band width (`width: 56px`).
pub const SHINE_W: f32 = 56.0;
/// Peak alpha of the CSS shine gradient (`rgb(255 255 255 / 16%)`).
pub const SHINE_ALPHA: f32 = 0.16;

// ---------------------------------------------------------------------------
// Timeline constants
// ---------------------------------------------------------------------------

/// Full alert display timeline, matching `MotionKind::Alert` (5850 ms).
pub const ALERT_TOTAL_MS: f32 = 5850.0;
/// Repaint interval of the timeline task.
pub const TIMELINE_FRAME_MS: u64 = 16;

// ---------------------------------------------------------------------------
// Text / sample constants
// ---------------------------------------------------------------------------

/// Fallback title (old `config.settings.alert_title` default).
pub const TITLE_FALLBACK: &str = "电量不足";
/// Fallback subtitle template.
pub const SUBTITLE_FALLBACK: &str = "{device} 剩余 {battery}%，请及时充电";
/// Sample device name when no status carries a level.
pub const SAMPLE_NAME: &str = "设备";
/// Sample level (old fallback payload `battery: 20`).
pub const SAMPLE_LEVEL: u8 = 20;
/// Low-band accent used when the config names an unknown colour.
pub const DEFAULT_ACCENT: &str = "red";

// ---------------------------------------------------------------------------
// Pure helpers
// ---------------------------------------------------------------------------

/// Text budget inside one capsule: `MAX_PILL − CONTENT_LEFT − CONTENT_RIGHT`.
pub fn text_budget() -> f32 {
    MAX_PILL - CONTENT_LEFT - CONTENT_RIGHT
}

/// Capsule width from the measured (estimated) text width.
///
/// Same rule as `pillWidth`: the text gets [`TEXT_SLACK`] slack, is
/// capped at [`text_budget`] and the badge, gaps and percentage cell are added
/// back; the result is clamped to `MIN_PILL..=MAX_PILL`.
pub fn pill_width(text_width: f32) -> f32 {
    let text_width = if text_width.is_finite() {
        text_width.max(0.0)
    } else {
        0.0
    };
    let text = (text_width + TEXT_SLACK).min(text_budget());
    (CONTENT_LEFT + text + CONTENT_RIGHT).clamp(MIN_PILL, MAX_PILL)
}

/// Horizontal capsule origin: `(696 − width) / 2`, never negative.
pub fn pill_left(width: f32) -> f32 {
    let width = if width.is_finite() {
        width.clamp(MIN_PILL, MAX_PILL)
    } else {
        MIN_PILL
    };
    ((WINDOW_W - width) / 2.0).max(0.0)
}

/// Frame-true capsule origin for any animated width (`64..=600`).
///
/// [`pill_left`] clamps to the static `MIN_PILL..=MAX_PILL` band; the animate
/// path needs the collapsed 64 px width too, so it clamps to the window only.
pub fn centered_pill_left(width: f32) -> f32 {
    let width = if width.is_finite() {
        width.clamp(0.0, WINDOW_W)
    } else {
        MIN_PILL
    };
    ((WINDOW_W - width) / 2.0).max(0.0)
}

/// Capsule width at `factor` (`0.0` = collapsed 64 px, `1.0` = measured target).
///
/// Mirrors `AlertFrame::pill_width` with an extra `MIN_PILL..=MAX_PILL` clamp so
/// the `1.0` endpoint always equals the static [`pill_width`] geometry.
pub fn pill_width_at(factor: f32, target: f32) -> f32 {
    let target = if target.is_finite() {
        target.clamp(MIN_PILL, MAX_PILL)
    } else {
        MIN_PILL
    };
    let factor = if factor.is_finite() {
        factor.clamp(0.0, 1.0)
    } else {
        0.0
    };
    (COLLAPSED_PILL + (target - COLLAPSED_PILL) * factor).clamp(COLLAPSED_PILL, MAX_PILL)
}

/// Ring / glow horizontal origin while `follow` runs (`0` collapsed center,
/// `1` final capsule origin). Background SVG has no shared `left` transition for
/// the absolute overlay, so callers interpolate between the two layouts.
pub fn follow_left(final_left: f32, follow: f32) -> f32 {
    let final_left = if final_left.is_finite() {
        final_left
    } else {
        centered_pill_left(COLLAPSED_PILL)
    };
    let follow = if follow.is_finite() {
        follow.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let collapsed = centered_pill_left(COLLAPSED_PILL);
    collapsed + (final_left - collapsed) * follow
}

/// Width of the wider text line using the design-font estimate.
///
/// GPUI cannot measure before layout; the estimate comes from
/// [`tracked_text_width`] (CJK ≈ 1 em, ASCII ≈ 0.55 em) and mirrors the
/// hidden-ruler measurement closely enough for the 696 px canvas.
pub fn pill_text_width(title: &str, subtitle: &str) -> f32 {
    let title_width = tracked_text_width(
        title,
        TextSpec::new(FONT_BODY, TITLE_SIZE, FontWeight::BOLD),
        0.0,
    );
    let subtitle_width = tracked_text_width(
        subtitle,
        TextSpec::new(FONT_BODY, SUBTITLE_SIZE, FontWeight::NORMAL),
        0.0,
    );
    title_width.max(subtitle_width)
}

/// Whether the shine band overlaps the capsule interior.
///
/// The band starts at `left: -56px` and travels `pill width + 112px`; the CSS
/// clip (`overflow: hidden`) is what fades it at both ends, so the renderer only
/// paints it while it intersects `0..pill_width`.
pub fn shine_visible(band_left: f32, band_width: f32, pill_width: f32) -> bool {
    if !band_left.is_finite() || !band_width.is_finite() || !pill_width.is_finite() {
        return false;
    }
    band_width > 0.0 && pill_width > 0.0 && band_left + band_width > 0.0 && band_left < pill_width
}

/// Height of the capsule's silhouette at horizontal offset `x` from its left
/// edge (same units as `width`/`height`/`radius`). GPUI's `overflow_hidden` is
/// rectangular only, so the shine strip is column-clipped with this chord to
/// stay inside the fully rounded capsule ends.
pub fn pill_chord_height(x: f32, width: f32, height: f32, radius: f32) -> f32 {
    if !x.is_finite() || !width.is_finite() || !height.is_finite() || !radius.is_finite() {
        return 0.0;
    }
    if width <= 0.0 || height <= 0.0 {
        return 0.0;
    }
    let r = radius.max(0.0).min(width * 0.5).min(height * 0.5);
    let dx = if x < r {
        r - x
    } else if x > width - r {
        x - (width - r)
    } else {
        0.0
    };
    if dx <= 0.0 {
        return height;
    }
    if dx >= r {
        return 0.0;
    }
    (2.0 * (r * r - dx * dx).max(0.0).sqrt()).min(height)
}

/// Triangular horizontal alpha profile of the shine band: 0 at the band edges,
/// 1 at its centre, 0 outside `0..=band_width`.
pub fn shine_weight(local: f32, band_width: f32) -> f32 {
    if !local.is_finite() || !band_width.is_finite() || band_width <= 0.0 {
        return 0.0;
    }
    if local < 0.0 || local > band_width {
        return 0.0;
    }
    let t = local / band_width;
    if t < 0.5 { t * 2.0 } else { (1.0 - t) * 2.0 }
}

/// Sample the alert timeline at `elapsed_ms`, clamped to the display window.
///
/// Negative / NaN input resolves to the first frame and values past
/// [`ALERT_TOTAL_MS`] hold the settled end frame, so the caller never flashes
/// outside the 5850 ms display.
pub fn frame_at(elapsed_ms: f32) -> AlertFrame {
    let elapsed = if elapsed_ms.is_nan() {
        0.0
    } else {
        elapsed_ms.clamp(0.0, ALERT_TOTAL_MS)
    };
    alert_channels(elapsed)
}

/// Whether the timeline task still needs to run at `elapsed_ms`.
pub fn timeline_running(elapsed_ms: f32) -> bool {
    elapsed_ms.is_finite() && (0.0..ALERT_TOTAL_MS).contains(&elapsed_ms)
}

/// Elapsed milliseconds since `started` (saturating, never negative).
pub fn timeline_elapsed_ms(started: Instant, now: Instant) -> f32 {
    now.saturating_duration_since(started).as_secs_f32() * 1000.0
}

/// Display level of a status (`level`, else the cached `last`).
pub fn status_level(status: &DeviceStatus) -> Option<u8> {
    status.level.or(status.last)
}

/// Lowest readable status; disconnected (`Absent`) entries are ignored and ties
/// keep the first status, matching “first low status” semantics.
pub fn lowest_status(statuses: &[DeviceStatus]) -> Option<&DeviceStatus> {
    statuses
        .iter()
        .filter(|status| status.state != BatteryState::Absent)
        .filter_map(|status| status_level(status).map(|level| (status, level)))
        .min_by_key(|(_, level)| *level)
        .map(|(status, _)| status)
}

/// Capsule text payload (device name + rounded level).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AlertContent {
    /// Device or sample name.
    pub name: String,
    /// Displayed level (`0..=100`).
    pub level: u8,
}

/// The fallback payload of the old view.
pub fn sample_content() -> AlertContent {
    AlertContent {
        name: SAMPLE_NAME.to_owned(),
        level: SAMPLE_LEVEL,
    }
}

/// Text payload for the first low status, or the sample when none is readable.
pub fn alert_content(statuses: &[DeviceStatus]) -> AlertContent {
    match lowest_status(statuses) {
        Some(status) => AlertContent {
            name: match status.label.trim() {
                "" => SAMPLE_NAME.to_owned(),
                label => label.to_owned(),
            },
            level: status_level(status).unwrap_or(SAMPLE_LEVEL),
        },
        None => sample_content(),
    }
}

/// Capsule text from one queued alert payload (`state.current_alert`).
pub fn payload_content(payload: &AlertPayload) -> AlertContent {
    AlertContent {
        name: match payload.device.trim() {
            "" => SAMPLE_NAME.to_owned(),
            name => name.to_owned(),
        },
        level: payload.battery.min(100),
    }
}

/// Accent name from the payload (device/global band color); falls back to the
/// configured low band when the payload carries no color.
pub fn payload_accent(payload: &AlertPayload, fallback: &str) -> String {
    payload
        .color
        .as_deref()
        .map(str::trim)
        .filter(|color| !color.is_empty())
        .unwrap_or(fallback)
        .to_owned()
}

/// Render one config template (`{device}` / `{battery}`) or its fallback.
pub fn format_alert(template: &str, fallback: &str, name: &str, level: u8) -> String {
    let template = if template.trim().is_empty() {
        fallback
    } else {
        template
    };
    template
        .replace("{device}", name)
        .replace("{battery}", &level.to_string())
}

/// Right-hand percentage label.
#[cfg(test)]
pub fn percent_label(level: u8) -> String {
    format!("{level}%")
}

/// Old `accentMap`: the six palette names used by the alert payload.
pub fn accent_for(name: &str) -> Rgba {
    let hex = match name {
        "green" => 0x22C55E,
        "blue" => 0x3B82F6,
        "purple" => 0xA06BFF,
        "amber" => 0xF5920B,
        "cyan" => 0x22C7D6,
        // `red` and every unknown name: the low-battery default.
        _ => 0xEF4444,
    };
    hex_rgba(hex)
}

const fn hex_rgba(hex: u32) -> Rgba {
    Rgba {
        r: ((hex >> 16) & 0xFF) as f32 / 255.0,
        g: ((hex >> 8) & 0xFF) as f32 / 255.0,
        b: (hex & 0xFF) as f32 / 255.0,
        a: 1.0,
    }
}

// The pill's ::before, scaled with the capsule pop as well as
// the surface. The renderer's blur radius is sigma (half the CSS blur).
fn pill_card_shadows(metrics: Metrics, scale: f32, alpha: f32) -> [BoxShadow; 3] {
    let scaled = |value| px(metrics.s(value * scale));
    [
        BoxShadow::new(
            px(0.0),
            px(0.0),
            Hsla::from(hex_rgba(0x141417)).opacity(alpha),
        )
        .spread_radius(scaled(1.0))
        .inset(),
        BoxShadow::new(px(0.0), scaled(7.0), gpui::black().opacity(0.38 * alpha))
            .blur_radius(scaled(14.0 / 2.0)),
        BoxShadow::new(px(0.0), scaled(14.0), gpui::black().opacity(0.26 * alpha))
            .blur_radius(scaled(30.0 / 2.0))
            .spread_radius(scaled(8.0)),
    ]
}

fn lighten(color: Hsla, weight: f32) -> Hsla {
    color_mix(color, gpui::white(), weight)
}

fn darken(color: Hsla, weight: f32) -> Hsla {
    color_mix(color, gpui::black(), weight)
}

fn clamp01(value: f32) -> f32 {
    if value.is_finite() {
        value.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

// ---------------------------------------------------------------------------
// View
// ---------------------------------------------------------------------------

/// The low-battery capsule root view.
pub struct NotificationView {
    state: Entity<AppState>,
    _state_observation: Subscription,
    /// Timeline origin; `None` until the window's first real frame, so the
    /// entry pop starts when the capsule is actually shown (`onMounted`),
    /// not while the off-screen native window is still being created.
    timeline_started: Option<Instant>,
    /// `false` once the 5850 ms timeline task has stopped.
    timeline_active: bool,
    /// Keyboard focus for interactive positioning mode.
    focus: gpui::FocusHandle,
    /// Whether the last render was already in position mode (focus handoff).
    position_mode_last: bool,
    /// Cancelled automatically when the view entity (and this task) are dropped.
    _timeline_task: Option<Task<()>>,
}

impl NotificationView {
    /// Build the view and follow the shared state. The 5850 ms timeline starts
    /// on the first render, i.e. when the shell has shown the capsule.
    pub fn new(state: Entity<AppState>, _window: &mut Window, cx: &mut Context<Self>) -> Self {
        let observation = cx.observe(&state, |_view, _state, cx| cx.notify());
        let view = Self {
            state,
            _state_observation: observation,
            timeline_started: None,
            timeline_active: true,
            focus: cx.focus_handle(),
            position_mode_last: false,
            _timeline_task: None,
        };
        println!("[alert] notification capsule view ready (timeline {ALERT_TOTAL_MS:.0} ms)");
        view
    }

    /// Start the 5850 ms capsule timeline on the first painted frame.
    fn start_timeline(&mut self, cx: &mut Context<Self>) {
        let started = Instant::now();
        self.timeline_started = Some(started);
        self._timeline_task = Some(cx.spawn(async move |this, cx| {
            loop {
                let elapsed = timeline_elapsed_ms(started, Instant::now());
                if !timeline_running(elapsed) {
                    break;
                }
                // Repaint first, then wait one frame (shortening the last wait so
                // the loop lands on the 5850 ms hold). A dead entity returns `Err`
                // and ends the loop (the task is also cancelled on drop).
                if this.update(cx, |_view, cx| cx.notify()).is_err() {
                    return;
                }
                let wait_ms = (ALERT_TOTAL_MS - elapsed).min(TIMELINE_FRAME_MS as f32);
                cx.background_executor()
                    .timer(Duration::from_secs_f32(wait_ms / 1000.0))
                    .await;
            }
            let elapsed = timeline_elapsed_ms(started, Instant::now());
            let _ = this.update(cx, |view, cx| {
                view.timeline_active = false;
                cx.notify();
            });
            println!(
                "[alert] timeline stopped at {elapsed:.0} ms \
                 ({ALERT_TOTAL_MS:.0} ms hold; the shell hides the window)"
            );
        }));
        println!("[alert] timeline started at show");
    }
}


impl NotificationView {
    fn render_minimal(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let (theme_id, content, title_template, subtitle_template, alert_scale, position_mode) = {
            let app = self.state.read(cx);
            let statuses = app.statuses.clone();
            let preview =
                app.scale_preview == Some(SurfaceId::Alert) && !app.alert_position_mode;
            let payload = if preview {
                Some(crate::services::alerts::preview_alert(
                    &statuses,
                    app.store.notify_level(),
                ))
            } else {
                app.current_alert.clone()
            };
            let content = match &payload {
                Some(payload) => payload_content(payload),
                None if statuses.is_empty() => {
                    let sample =
                        crate::services::alerts::preview_alert(&statuses, app.store.notify_level());
                    AlertContent {
                        name: sample.device,
                        level: sample.battery.min(100),
                    }
                }
                None => alert_content(&statuses),
            };
            let text = |key: &str| {
                app.store
                    .get(key)
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned()
            };
            (
                app.theme,
                content,
                text("alert_title"),
                text("alert_subtitle"),
                app.store.alert_scale() as f32,
                app.alert_position_mode,
            )
        };
        let pal = pal(theme_id);
        let metrics = Metrics::surface(SurfaceId::Alert, alert_scale);
        let title = format_alert(
            &title_template,
            TITLE_FALLBACK,
            &content.name,
            content.level,
        );
        let subtitle = format_alert(
            &subtitle_template,
            SUBTITLE_FALLBACK,
            &content.name,
            content.level,
        );
        let level = content.level.min(100);
        let fill = (level as f32 / 100.0).clamp(0.0, 1.0);

        let card = div()
            .flex_none()
            .w(px(metrics.s(560.0)))
            .h(px(metrics.s(72.0)))
            .rounded(px(metrics.s(16.0)))
            .bg(pal.surface)
            .border_1()
            .border_color(pal.line)
            .flex()
            .items_center()
            .gap(px(metrics.s(12.0)))
            .pl(px(metrics.s(16.0)))
            .pr(px(metrics.s(16.0)))
            .font_family(FONT_BODY)
            .child(
                div()
                    .flex_none()
                    .size(px(metrics.s(40.0)))
                    .rounded(px(metrics.s(10.0)))
                    .bg(pal.surface2)
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_color(pal.low)
                    .child(vxe_ui::icons::line_icon(
                        vxe_ui::icons::LineIconName::Battery,
                        metrics.s(21.0),
                        pal.low,
                    )),
            )
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .font_family(FONT_BODY)
                            .text_size(px(metrics.s(15.0)))
                            .line_height(px(metrics.s(19.0)))
                            .font_weight(gpui::FontWeight::BOLD)
                            .text_color(pal.ink)
                            .truncate()
                            .child(title),
                    )
                    .child(
                        div()
                            .mt(px(metrics.s(4.0)))
                            .font_family(FONT_BODY)
                            .text_size(px(metrics.s(12.5)))
                            .line_height(px(metrics.s(17.0)))
                            .font_weight(gpui::FontWeight::NORMAL)
                            .text_color(pal.ink2)
                            .truncate()
                            .child(subtitle),
                    ),
            )
            .child(
                div()
                    .flex_none()
                    .flex()
                    .flex_col()
                    .items_end()
                    .child(
                        div()
                            .flex()
                            .items_baseline()
                            .gap(px(metrics.s(1.0)))
                            .child(
                                div()
                                    .font_family(vxe_ui::text::FONT_NUM)
                                    .text_size(px(metrics.s(23.0)))
                                    .line_height(px(metrics.s(26.0)))
                                    .font_weight(gpui::FontWeight::BOLD)
                                    .text_color(pal.low)
                                    .child(format!("{level}")),
                            )
                            .child(
                                div()
                                    .font_family(FONT_BODY)
                                    .text_size(px(metrics.s(12.0)))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(pal.low)
                                    .child("%"),
                            ),
                    )
                    .child(
                        div()
                            .mt(px(metrics.s(8.0)))
                            .w(px(metrics.s(84.0)))
                            .h(px(metrics.s(4.0)))
                            .rounded(px(metrics.s(2.0)))
                            .bg(pal.surface2)
                            .overflow_hidden()
                            .child(
                                div()
                                    .h_full()
                                    .w(gpui::relative(fill))
                                    .rounded(px(metrics.s(2.0)))
                                    .bg(pal.low),
                            ),
                    ),
            );

        let mut root = div().size_full().flex().items_center().justify_center();
        if position_mode {
            if !self.position_mode_last {
                self.position_mode_last = true;
                let focus = self.focus.clone();
                window.defer(cx, move |window, cx| focus.focus(window, cx));
            }
            let focus = self.focus.clone();
            root = root.track_focus(&focus).on_key_down(|event, _, cx| {
                let step = if event.keystroke.modifiers.shift { 10 } else { 1 };
                let action = match event.keystroke.key.as_str() {
                    "left" => Some(crate::state::AppAction::AlertPositionMove(-step, 0)),
                    "right" => Some(crate::state::AppAction::AlertPositionMove(step, 0)),
                    "up" => Some(crate::state::AppAction::AlertPositionMove(0, -step)),
                    "down" => Some(crate::state::AppAction::AlertPositionMove(0, step)),
                    "enter" => Some(crate::state::AppAction::AlertPositionCommit),
                    "escape" => Some(crate::state::AppAction::AlertPositionCancel),
                    _ => None,
                };
                if let Some(action) = action {
                    cx.stop_propagation();
                    crate::state::send_global_action(action);
                }
            });
        }
        root.child(card)
    }
}

impl Render for NotificationView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let minimal = {
            let app = self.state.read(cx);
            let minimal = crate::views::minimal_style::is_minimal(&app.store);
            sync_button_motion(minimal);
            minimal
        };
        if minimal {
            return self.render_minimal(window, cx);
        }
        if self.timeline_started.is_none() {
            // The shell draws the first frame off-screen and only then moves the
            // capsule into place; start the entry pop on the first on-screen
            // frame so the 180 ms card-in / pill expansion is not consumed
            // while the window is still at (-10000, -10000).
            let bounds = window.bounds();
            let onscreen =
                f32::from(bounds.origin.x) > -9000.0 && f32::from(bounds.origin.y) > -9000.0;
            if onscreen {
                self.start_timeline(cx);
            }
        }
        let (
            alert_scale,
            payload,
            title_template,
            subtitle_template,
            low_color,
            content,
            motion,
            position_mode,
            scale_preview,
        ) = {
            let app = self.state.read(cx);
            let text = |key: &str| {
                app.store
                    .get(key)
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned()
            };
            let low_color = app
                .store
                .get("band_colors")
                .and_then(Value::as_object)
                .and_then(|bands| bands.get("low"))
                .and_then(Value::as_str)
                .unwrap_or(DEFAULT_ACCENT)
                .to_owned();
            let statuses = app.statuses.clone();
            let preview = app.scale_preview == Some(SurfaceId::Alert) && !app.alert_position_mode;
            let payload = if preview {
                Some(crate::services::alerts::preview_alert(
                    &statuses,
                    app.store.notify_level(),
                ))
            } else {
                app.current_alert.clone()
            };
            // A queued alert wins; the debug surface falls back to the lowest
            // status, and an empty config to the core sample payload.
            let content = match &payload {
                Some(payload) => payload_content(payload),
                None if statuses.is_empty() => {
                    let sample =
                        crate::services::alerts::preview_alert(&statuses, app.store.notify_level());
                    AlertContent {
                        name: sample.device,
                        level: sample.battery.min(100),
                    }
                }
                None => alert_content(&statuses),
            };
            (
                app.store.alert_scale() as f32,
                payload,
                text("alert_title"),
                text("alert_subtitle"),
                low_color,
                content,
                window_motion::frame(app, SurfaceId::Alert),
                app.alert_position_mode,
                preview,
            )
        };
        let metrics =
            window_motion::metrics(Metrics::surface(SurfaceId::Alert, alert_scale), &motion);

        // Timeline frame. Once the task stops the settled end frame is held; the
        // shell owns hiding the window at 5850 ms.
        let elapsed = timeline_elapsed_ms(
            self.timeline_started.unwrap_or_else(Instant::now),
            Instant::now(),
        );
        let frame = if position_mode || scale_preview {
            // Interactive positioning freezes the capsule in its expanded state
            // (animations are disabled in `.position-mode`).
            frame_at(1200.0)
        } else {
            frame_at(if self.timeline_active {
                elapsed
            } else {
                ALERT_TOTAL_MS
            })
        };

        let title = format_alert(
            &title_template,
            TITLE_FALLBACK,
            &content.name,
            content.level,
        );
        let subtitle = format_alert(
            &subtitle_template,
            SUBTITLE_FALLBACK,
            &content.name,
            content.level,
        );
        let width = pill_width(pill_text_width(&title, &subtitle));
        let final_left = pill_left(width);
        let accent_name = payload.as_ref().map_or_else(
            || low_color.clone(),
            |payload| payload_accent(payload, &low_color),
        );
        let accent: Hsla = accent_for(&accent_name).into();

        // Pop/shrink scale is applied to the capsule box itself: GPUI has no div
        // `transform`, so the layout width/height are multiplied and the origin is
        // kept at the CSS default centre (348, 80).
        let scale = frame.pill_scale.max(0.0);
        let layout_w = pill_width_at(frame.pill_width_factor, width);
        let visual_w = layout_w * scale;
        let visual_h = PILL_H * scale;
        let pill_l = centered_pill_left(visual_w);
        let pill_t = PILL_TOP + (PILL_H - visual_h) * 0.5;
        let radius = (PILL_RADIUS * scale).min(visual_h * 0.5);

        let card_alpha = clamp01(frame.card_opacity * frame.pill_opacity);
        let badge_alpha = clamp01(frame.badge_opacity * frame.pill_opacity);
        let text_alpha = clamp01(frame.text_opacity * frame.pill_opacity);

        let card_bg = Hsla::from(hex_rgba(0x1e1e21)).opacity(card_alpha);
        let title_ink: Hsla = gpui::white();
        let subtitle_ink: Hsla = hex_rgba(0xC8C8CE).into();

        let badge_scale = scale * frame.badge_scale.max(0.0);
        let badge_size = BADGE_SIZE * badge_scale;
        let badge_inset = (BADGE_SIZE * scale - badge_size) * 0.5;
        let badge_bg = linear_gradient(
            180.0,
            linear_color_stop(lighten(accent, 0.74).opacity(badge_alpha), 0.0),
            linear_color_stop(darken(accent, 0.70).opacity(badge_alpha), 1.0),
        );

        let ring_follow = follow_left(final_left, frame.follow);
        let ring_size = BADGE_SIZE * frame.ring_scale;
        let ring_l = ring_follow + (BADGE_SIZE - ring_size) * 0.5;
        let ring_t = PILL_TOP + (BADGE_SIZE - ring_size) * 0.5;

        let glow_follow = follow_left(final_left, frame.follow) - GLOW_INSET;
        let glow_size = GLOW_SIZE * frame.glow_scale;
        let glow_l = glow_follow + (GLOW_SIZE - glow_size) * 0.5;
        let glow_t = GLOW_TOP + (GLOW_SIZE - glow_size) * 0.5;

        let shine_band = (-SHINE_W + frame.shine_offset(width)) * scale;
        let shine_alpha = if shine_visible(shine_band, SHINE_W * scale, visual_w) {
            SHINE_ALPHA * frame.pill_opacity
        } else {
            0.0
        };

        let pill_shadows = pill_card_shadows(metrics, scale, card_alpha);
        let glow_shadows = vec![
            BoxShadow::new(px(0.0), px(0.0), accent.opacity(0.24 * frame.glow_opacity))
                .blur_radius(px(metrics.s(34.0 * frame.glow_scale))),
            BoxShadow::new(px(0.0), px(0.0), accent.opacity(0.10 * frame.glow_opacity))
                .blur_radius(px(metrics.s(6.0 * frame.glow_scale)))
                .spread_radius(px(metrics.s(12.0 * frame.glow_scale))),
        ];

        let shine = (shine_alpha > 0.0).then(|| {
            // 端头是整圆：按胶囊弦高逐列裁切扫光带（2 单位一列，透明度步进不可见），
            // 否则整高竖带会在两端圆角外露出矩形直角。
            let band = div().absolute().top_0().left_0();
            let band_w = SHINE_W * scale;
            let column = 2.0_f32;
            let mut columns = Vec::new();
            let mut x = 0.0_f32;
            while x < visual_w {
                let seg_w = column.min(visual_w - x);
                let center = x + seg_w * 0.5;
                let alpha = shine_alpha * shine_weight(center - shine_band, band_w);
                let chord = pill_chord_height(center, visual_w, visual_h, radius);
                if alpha > 0.001 && chord > 0.25 {
                    columns.push(
                        div()
                            .absolute()
                            .left(px(metrics.s(x)))
                            .top(px(metrics.s((visual_h - chord) * 0.5)))
                            .w(px(metrics.s(seg_w)))
                            .h(px(metrics.s(chord)))
                            .bg(Hsla::from(gpui::white()).opacity(alpha))
                            .into_any_element(),
                    );
                }
                x += column;
            }
            band.children(columns)
        });

        if position_mode && !self.position_mode_last {
            self.position_mode_last = true;
            let focus = self.focus.clone();
            window.defer(cx, move |window, cx| focus.focus(window, cx));
        }
        let position_focus = self.focus.clone();
        window_motion::wrap(
            div()
                // Accent glow (bottom layer), following the capsule during expand.
                .relative()
                .size_full()
                .font_family(FONT_BODY)
                .when(position_mode, |el| {
                    el.track_focus(&position_focus).on_key_down(|event, _, cx| {
                        let step = if event.keystroke.modifiers.shift { 10 } else { 1 };
                        let action = match event.keystroke.key.as_str() {
                            "left" => Some(crate::state::AppAction::AlertPositionMove(-step, 0)),
                            "right" => Some(crate::state::AppAction::AlertPositionMove(step, 0)),
                            "up" => Some(crate::state::AppAction::AlertPositionMove(0, -step)),
                            "down" => Some(crate::state::AppAction::AlertPositionMove(0, step)),
                            "enter" => Some(crate::state::AppAction::AlertPositionCommit),
                            "escape" => Some(crate::state::AppAction::AlertPositionCancel),
                            _ => None,
                        };
                        if let Some(action) = action {
                            cx.stop_propagation();
                            crate::state::send_global_action(action);
                        }
                    })
                })
                .child(
                    div()
                        .absolute()
                        .left(px(metrics.s(glow_l)))
                        .top(px(metrics.s(glow_t)))
                        .size(px(metrics.s(glow_size)))
                        .rounded_full()
                        .shadow(glow_shadows),
                )
                // Capsule (card + shine + badge + text + percentage).
                .child(
                    div()
                        .absolute()
                        .left(px(metrics.s(pill_l)))
                        .top(px(metrics.s(pill_t)))
                        .w(px(metrics.s(visual_w)))
                        .h(px(metrics.s(visual_h)))
                        .rounded(px(metrics.s(radius)))
                        // Paint the card and its single inset hairline without a
                        // layout border that offsets the badge or text.
                        .bg(card_bg)
                        .shadow(pill_shadows.to_vec())
                        .overflow_hidden()
                        // Shine band (clipped by the capsule's rounded overflow).
                        .children(shine)
                        // Badge: accent gradient disc + white battery glyph.
                        .child(
                            div()
                                .absolute()
                                .left(px(metrics.s(badge_inset)))
                                .top(px(metrics.s(badge_inset)))
                                .size(px(metrics.s(badge_size)))
                                .rounded_full()
                                .bg(badge_bg)
                                .flex()
                                .items_center()
                                .justify_center()
                                .child({
                                    let fill = 11.2 * f32::from(content.level.min(100)) / 100.0;
                                    let data = format!(
                                        concat!(
                                            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" "#,
                                            r#"stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round">"#,
                                            r#"<rect x="2.4" y="6.8" width="14.4" height="10.4" rx="2.9"/>"#,
                                            r#"<rect x="18" y="10" width="2.4" height="4" rx="1.2" fill="currentColor" stroke="none"/>"#,
                                            r#"<rect x="4" y="8.4" width="{fill:.2}" height="7.2" rx="1.4" fill="currentColor" stroke="none"/>"#,
                                            r#"</svg>"#
                                        ),
                                        fill = fill,
                                    );
                                    svg()
                                        .data(data.as_bytes())
                                        .size(px(metrics.s(BADGE_BOLT_SIZE * badge_scale)))
                                        .text_color(gpui::white().opacity(badge_alpha))
                                }),
                        )
                        .child(
                            div()
                                .absolute()
                                .left(px(metrics.s(CONTENT_LEFT * scale)))
                                .top(px(metrics.s((CONTENT_TOP + frame.text_offset_y) * scale)))
                                .right(px(metrics.s(CONTENT_RIGHT * scale)))
                                .flex()
                                .flex_col()
                                .gap(px(metrics.s(TEXT_GAP_Y * scale)))
                                .overflow_hidden()
                                .child(
                                    div()
                                        .font_family(FONT_BODY)
                                        .text_size(px(metrics.font(TITLE_SIZE * scale)))
                                        .line_height(px(metrics.font(TITLE_LINE * scale)))
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(title_ink.opacity(text_alpha))
                                        .truncate()
                                        .child(title),
                                )
                                .child(
                                    div()
                                        .font_family(FONT_BODY)
                                        .text_size(px(metrics.font(SUBTITLE_SIZE * scale)))
                                        .line_height(px(metrics.font(SUBTITLE_LINE * scale)))
                                        .font_weight(FontWeight::NORMAL)
                                        .text_color(subtitle_ink.opacity(text_alpha))
                                        .truncate()
                                        .child(subtitle),
                                ),
                        ),
                )
                // Expanding accent ring (above the capsule, like `z-index: 3`).
                .child(
                    div()
                        .absolute()
                        .left(px(metrics.s(ring_l)))
                        .top(px(metrics.s(ring_t)))
                        .size(px(metrics.s(ring_size)))
                        .rounded_full()
                        .border(px(metrics.s(BADGE_RING_STROKE * frame.ring_scale)))
                        .border_color(accent.opacity(0.62 * frame.ring_opacity)),
                )
                // Position mode frames the capsule with the accent outline
                // (`outline: 1.5px solid var(--accent); outline-offset: 2px`).
                .when(position_mode, |el| {
                    el.child(
                        div()
                            .absolute()
                            .left(px(metrics.s(pill_l - 2.0)))
                            .top(px(metrics.s(pill_t - 2.0)))
                            .w(px(metrics.s(visual_w + 4.0)))
                            .h(px(metrics.s(visual_h + 4.0)))
                            .rounded(px(metrics.s(radius + 2.0)))
                            .border(px(metrics.s(1.5)))
                            .border_color(accent),
                    )
                }),
            &motion,
            metrics,
        )
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use vxe_ui::motion::MotionKind;

    #[test]
    fn subtitle_fallback_uses_the_vue_wording() {
        assert_eq!(SUBTITLE_FALLBACK, "{device} 剩余 {battery}%，请及时充电");
    }

    fn status(label: &str, level: Option<u8>, state: BatteryState) -> DeviceStatus {
        DeviceStatus {
            id: label.to_owned(),
            label: label.to_owned(),
            vid: String::new(),
            pid: String::new(),
            state,
            level,
            charging: false,
            link: "2.4G".to_owned(),
            color: "blue".to_owned(),
            colors: Default::default(),
            profile: String::new(),
            icon: String::new(),
            last: level,
        channels: Vec::new(),
        }
    }

    fn approx(actual: f32, expected: f32) -> bool {
        (actual - expected).abs() < 1e-4
    }

    #[test]
    fn capsule_shadows_match_vue_and_fade_with_the_card() {
        let [rim, near, far] = pill_card_shadows(Metrics::default(), 1.0, 1.0);
        assert!(rim.inset && !near.inset && !far.inset);
        assert_eq!(rim.color, Hsla::from(hex_rgba(0x141417)));
        assert_eq!(rim.offset, gpui::point(px(0.0), px(0.0)));
        assert_eq!((rim.blur_radius, rim.spread_radius), (px(0.0), px(1.0)));
        assert_eq!((near.offset.y, near.blur_radius), (px(7.0), px(7.0)));
        assert_eq!(
            (far.offset.y, far.blur_radius, far.spread_radius),
            (px(14.0), px(15.0), px(8.0))
        );
        assert_eq!((near.color.a, far.color.a), (0.38, 0.26));

        let [rim, near, far] = pill_card_shadows(Metrics::default(), 0.5, 0.5);
        assert_eq!(rim.spread_radius, px(0.5));
        assert_eq!(near.offset.y, px(3.5));
        assert_eq!((rim.color.a, near.color.a, far.color.a), (0.5, 0.19, 0.13));
    }

    #[test]
    fn frame_samples_match_the_vue_keyframe_times() {
        // 0 ms: everything is at the CSS from-state.
        let at_0 = frame_at(0.0);
        assert_eq!(at_0.card_opacity, 0.0);
        assert_eq!(at_0.pill_width_factor, 0.0);
        assert_eq!(at_0.pill_scale, 0.2);
        assert_eq!(at_0.pill_opacity, 0.0);
        assert_eq!(at_0.badge_opacity, 0.0);
        assert_eq!(at_0.badge_scale, 0.0);
        assert_eq!(at_0.ring_opacity, 0.6);
        assert_eq!(at_0.text_opacity, 0.0);
        assert_eq!(at_0.text_offset_y, 10.0);
        assert_eq!(at_0.shine_x, 0.0);

        // 180 ms: card fade is about to start, expansion has not begun.
        let at_180 = frame_at(180.0);
        assert_eq!(at_180.card_opacity, 0.0);
        assert_eq!(at_180.pill_width_factor, 0.0);
        assert!(at_180.pill_scale > 0.2);

        // 620 ms: pop/expand done, badge in, shine about to start.
        let at_620 = frame_at(620.0);
        assert_eq!(at_620.pill_width_factor, 1.0);
        assert_eq!(at_620.pill_scale, 1.0);
        assert_eq!(at_620.badge_opacity, 1.0);
        assert_eq!(at_620.badge_scale, 1.0);
        assert_eq!(at_620.shine_x, 0.0);
        assert!(at_620.text_opacity > 0.5);

        // 5000 ms: full display state, text-out begins.
        let at_5000 = frame_at(5000.0);
        assert_eq!(at_5000.pill_width_factor, 1.0);
        assert_eq!(at_5000.pill_opacity, 1.0);
        assert_eq!(at_5000.badge_opacity, 1.0);
        assert_eq!(at_5000.card_opacity, 1.0);
        assert_eq!(at_5000.ring_opacity, 0.0);
        assert_eq!(at_5000.text_opacity, 1.0);
        assert_eq!(at_5000.text_offset_y, 0.0);
        assert_eq!(at_5000.shine_x, 1.0);

        // 5150 ms: shrink starts but nothing has moved yet.
        let at_5150 = frame_at(5150.0);
        assert_eq!(at_5150.pill_width_factor, 1.0);
        assert_eq!(at_5150.badge_opacity, 1.0);
        assert!(frame_at(5300.0).pill_width_factor < 1.0);

        // 5750 ms: shrink and badge-out finished.
        let at_5750 = frame_at(5750.0);
        assert_eq!(at_5750.pill_width_factor, 0.0);
        assert!(approx(at_5750.pill_opacity, 0.35));
        assert_eq!(at_5750.badge_opacity, 0.0);
        assert_eq!(at_5750.badge_scale, 0.0);
        assert_eq!(at_5750.text_opacity, 0.0);

        // Clamps: negative/NaN -> first frame, past the hold -> settled end.
        assert_eq!(frame_at(-10.0).pill_scale, 0.2);
        assert_eq!(frame_at(f32::NAN).pill_scale, 0.2);
        assert_eq!(frame_at(9000.0), at_5750);
        assert_eq!(frame_at(f32::INFINITY), at_5750);
    }

    #[test]
    fn pill_width_expands_from_64_and_clamps() {
        assert_eq!(COLLAPSED_PILL, 64.0);
        assert_eq!(pill_width_at(0.0, 600.0), COLLAPSED_PILL);
        assert_eq!(pill_width_at(1.0, 600.0), 600.0);
        assert_eq!(pill_width_at(1.0, MIN_PILL), MIN_PILL);
        assert_eq!(pill_width_at(0.5, 300.0), 182.0);
        assert_eq!(pill_width_at(-3.0, 300.0), COLLAPSED_PILL);
        assert_eq!(pill_width_at(4.0, 300.0), 300.0);
        assert_eq!(pill_width_at(f32::NAN, 300.0), COLLAPSED_PILL);
        // The `1.0` endpoint is exactly the static helper, so the settled
        // capsule keeps the Step 6B geometry.
        for text in [0.0, 120.0, 240.0, 10_000.0] {
            let width = pill_width(text);
            assert_eq!(pill_width_at(1.0, width), width);
            assert_eq!(centered_pill_left(width), pill_left(width));
        }
        // Collapsed width follows `(696 - w) / 2`; the centre stays at 348.
        assert_eq!(centered_pill_left(COLLAPSED_PILL), 316.0);
        assert_eq!(centered_pill_left(MAX_PILL), 48.0);
        assert_eq!(centered_pill_left(0.0), 348.0);
        assert_eq!(centered_pill_left(f32::NAN), 223.0);
        assert_eq!(
            centered_pill_left(300.0) + 300.0 + centered_pill_left(300.0),
            WINDOW_W
        );
    }

    #[test]
    fn badge_text_and_ring_opacity_endpoints() {
        let start = frame_at(0.0);
        assert_eq!(start.badge_opacity * start.pill_opacity, 0.0);
        assert_eq!(start.text_opacity * start.pill_opacity, 0.0);

        // Text begins rising at 380 ms (offset 10 -> 0) and is gone by 5180.
        let at_380 = frame_at(380.0);
        assert_eq!(at_380.text_offset_y, 10.0);
        assert_eq!(at_380.text_opacity, 0.0);
        assert!(frame_at(450.0).text_offset_y < 10.0);
        let at_5000 = frame_at(5000.0);
        assert_eq!(at_5000.text_opacity, 1.0);
        assert_eq!(at_5000.text_offset_y, 0.0);
        assert_eq!(frame_at(5180.0).text_opacity, 0.0);

        // Badge pops in by 320 ms and out between 5450 and 5750.
        assert_eq!(frame_at(320.0).badge_opacity, 1.0);
        assert_eq!(frame_at(5450.0).badge_opacity, 1.0);
        assert_eq!(frame_at(5450.0).badge_scale, 1.0);
        assert_eq!(frame_at(5750.0).badge_opacity, 0.0);
        assert_eq!(frame_at(5750.0).badge_scale, 0.0);

        // Ring fades 0.6 -> 0 over 600 ms; glow peaks at 280 ms.
        assert_eq!(frame_at(0.0).ring_opacity, 0.6);
        assert_eq!(frame_at(600.0).ring_opacity, 0.0);
        assert_eq!(frame_at(280.0).glow_opacity, 0.9);
        assert_eq!(frame_at(0.0).glow_opacity, 0.0);
        assert_eq!(frame_at(700.0).glow_opacity, 0.0);
        assert_eq!(frame_at(5000.0).pill_opacity, 1.0);
        assert!(approx(frame_at(5750.0).pill_opacity, 0.35));
    }

    #[test]
    fn timeline_stops_at_the_5850_ms_hold() {
        assert_eq!(ALERT_TOTAL_MS, MotionKind::Alert.spec().duration_ms);
        assert_eq!(TIMELINE_FRAME_MS, 16);
        assert!(timeline_running(0.0));
        assert!(timeline_running(5850.0 - 0.1));
        assert!(!timeline_running(5850.0));
        assert!(!timeline_running(9000.0));
        assert!(!timeline_running(-1.0));
        assert!(!timeline_running(f32::NAN));
        assert!(!timeline_running(f32::INFINITY));
        // ~366 ticks at 16 ms cover the whole display without overshooting it.
        let ticks = (ALERT_TOTAL_MS / TIMELINE_FRAME_MS as f32).ceil() as u32;
        assert_eq!(ticks, 366);

        // Duration helper is monotonic and never negative.
        let now = Instant::now();
        assert_eq!(timeline_elapsed_ms(now, now), 0.0);
        let later = timeline_elapsed_ms(now, now + Duration::from_millis(16));
        assert!((later - 16.0).abs() < 0.01, "got {later}");
        assert_eq!(
            timeline_elapsed_ms(now, now - Duration::from_millis(5)),
            0.0
        );

        // The final frame is stable and equals every clamped late sample.
        assert_eq!(frame_at(5850.0), frame_at(9000.0));
        assert_eq!(frame_at(5850.0).pill_width_factor, 0.0);
    }

    #[test]
    fn shine_band_and_follow_geometry() {
        assert_eq!(SHINE_W, 56.0);
        assert!(!shine_visible(-SHINE_W, SHINE_W, 64.0));
        assert!(shine_visible(-55.0, SHINE_W, 64.0));
        assert!(!shine_visible(64.0, SHINE_W, 64.0));
        assert!(shine_visible(63.0, SHINE_W, 64.0));
        assert!(!shine_visible(f32::NAN, SHINE_W, 64.0));

        // Capsule chord: full height on the straight section, 0 at the round ends,
        // symmetric between both caps; invalid dimensions collapse to 0.
        assert_eq!(pill_chord_height(32.0, 300.0, 64.0, 32.0), 64.0);
        assert_eq!(pill_chord_height(0.0, 300.0, 64.0, 32.0), 0.0);
        assert_eq!(pill_chord_height(300.0, 300.0, 64.0, 32.0), 0.0);
        let quarter = pill_chord_height(16.0, 300.0, 64.0, 32.0);
        assert!((quarter - 2.0 * (32.0_f32 * 32.0 - 16.0 * 16.0).sqrt()).abs() < 0.01);
        assert!((pill_chord_height(284.0, 300.0, 64.0, 32.0) - quarter).abs() < 0.01);
        // Non-capsule radius keeps the middle at full height too.
        assert_eq!(pill_chord_height(50.0, 300.0, 64.0, 16.0), 64.0);
        assert_eq!(pill_chord_height(f32::NAN, 300.0, 64.0, 32.0), 0.0);

        // Shine weight: triangle peaking at the band centre, 0 outside the band.
        assert_eq!(shine_weight(0.0, 56.0), 0.0);
        assert_eq!(shine_weight(56.0, 56.0), 0.0);
        assert!((shine_weight(28.0, 56.0) - 1.0).abs() < 0.001);
        assert!((shine_weight(14.0, 56.0) - 0.5).abs() < 0.001);
        assert!((shine_weight(42.0, 56.0) - 0.5).abs() < 0.001);
        assert_eq!(shine_weight(-1.0, 56.0), 0.0);
        assert_eq!(shine_weight(57.0, 56.0), 0.0);
        assert_eq!(shine_weight(28.0, 0.0), 0.0);

        // Frame travel starts under the collapsed capsule and leaves the target.
        let start = frame_at(620.0);
        assert!(approx(start.shine_offset(300.0), 0.0));
        let end = frame_at(1150.0);
        assert_eq!(end.shine_x, 1.0);
        assert!(approx(end.shine_offset(300.0), 412.0));

        // Follow slides from the collapsed centre to the final capsule origin.
        let collapsed = centered_pill_left(COLLAPSED_PILL);
        assert_eq!(follow_left(48.0, 0.0), collapsed);
        assert_eq!(follow_left(48.0, 1.0), 48.0);
        assert_eq!(follow_left(48.0, 0.5), 182.0);
        assert_eq!(follow_left(48.0, f32::NAN), collapsed);
        assert_eq!(follow_left(f32::NAN, 1.0), collapsed);
    }

    #[test]
    fn pill_width_clamps_between_250_and_600() {
        assert_eq!(pill_width(0.0), MIN_PILL);
        assert_eq!(pill_width(-40.0), MIN_PILL);
        assert_eq!(pill_width(f32::NAN), MIN_PILL);
        assert_eq!(pill_width(10_000.0), MAX_PILL);

        let mid = pill_width(200.0);
        assert_eq!(mid, CONTENT_LEFT + 200.0 + TEXT_SLACK + CONTENT_RIGHT);
        assert!(mid > MIN_PILL && mid < MAX_PILL);
        assert!(pill_width(500.0) >= mid);
        assert_eq!(text_budget(), MAX_PILL - CONTENT_LEFT - CONTENT_RIGHT);
        assert!(text_budget() > TEXT_SLACK);
    }

    #[test]
    fn badge_ring_and_window_geometry_match_the_vue_capsule() {
        assert_eq!((WINDOW_W, WINDOW_H), (696.0, 160.0));
        assert_eq!((PILL_H, PILL_RADIUS, PILL_TOP), (64.0, 32.0, 48.0));
        assert_eq!(BADGE_SIZE, 64.0);
        assert_eq!(CONTENT_LEFT, 78.0);
        assert_eq!(BADGE_RING_SIZE - BADGE_SIZE, 8.0);
        assert_eq!(BADGE_RING_STROKE, 2.5);
        assert_eq!(BADGE_BOLT_SIZE, 30.0);
        assert_eq!(pill_left(MIN_PILL), 223.0);
        assert_eq!(pill_left(MAX_PILL), 48.0);
        assert_eq!(pill_left(250.0) + 250.0 + pill_left(250.0), WINDOW_W);
    }

    #[test]
    fn lowest_status_drives_the_capsule_text() {
        let statuses = vec![
            status("鼠标", Some(80), BatteryState::Ok),
            status("键盘", Some(45), BatteryState::Sleep),
            status("耳机", Some(20), BatteryState::Ok),
            status("未连接", Some(5), BatteryState::Absent),
            status("手柄", None, BatteryState::Error),
        ];
        assert_eq!(
            lowest_status(&statuses).map(|status| status.label.as_str()),
            Some("耳机")
        );
        let content = alert_content(&statuses);
        assert_eq!(content.name, "耳机");
        assert_eq!(content.level, 20);
        assert_eq!(percent_label(content.level), "20%");

        let tied = vec![
            status("第一台", Some(20), BatteryState::Ok),
            status("第二台", Some(20), BatteryState::Sleep),
        ];
        assert_eq!(
            lowest_status(&tied).map(|status| status.label.as_str()),
            Some("第一台")
        );

        assert_eq!(alert_content(&[]), sample_content());
        assert_eq!(sample_content().name, "设备");
        assert_eq!(sample_content().level, 20);
    }

    #[test]
    fn alert_text_uses_config_templates_and_fallbacks() {
        assert_eq!(format_alert("", TITLE_FALLBACK, "耳机", 20), "电量不足");
        assert_eq!(
            format_alert("   ", SUBTITLE_FALLBACK, "耳机", 20),
            "耳机 剩余 20%，请及时充电"
        );
        assert_eq!(
            format_alert("{device} 只剩 {battery}%", SUBTITLE_FALLBACK, "鼠标", 9),
            "鼠标 只剩 9%"
        );
        assert_eq!(percent_label(7), "7%");
        assert_eq!(percent_label(100), "100%");
    }

    #[test]
    fn accent_palette_falls_back_to_alert_red() {
        let red = accent_for(DEFAULT_ACCENT);
        assert_eq!(red, accent_for(""));
        assert_eq!(red, accent_for("unknown"));
        assert_eq!(red, hex_rgba(0xEF4444));
        let blue = accent_for("blue");
        assert_ne!(blue, red);
        assert_eq!(blue, hex_rgba(0x3B82F6));
        let colors = [
            accent_for("green"),
            blue,
            red,
            accent_for("purple"),
            accent_for("amber"),
            accent_for("cyan"),
        ];
        for (index, color) in colors.iter().enumerate() {
            assert_eq!(color.a, 1.0);
            for other in &colors[index + 1..] {
                assert_ne!(color, other);
            }
        }
    }

    #[test]
    fn estimated_text_width_bounds_the_pill() {
        let short = pill_text_width("电量不足", "设备 剩余 20%，请及时充电");
        assert!(short > 100.0, "got {short}");
        assert!(short < text_budget(), "got {short}");

        let long_name = "很长的设备名称".repeat(8);
        let long = pill_text_width("电量不足", &format!("{long_name} 剩余 20%，请及时充电"));
        assert!(long > short);
        assert_eq!(pill_width(long), MAX_PILL);
        assert!(pill_width(short) >= MIN_PILL);
        assert!(pill_width(short) <= MAX_PILL);
    }

    #[test]
    fn queued_payload_drives_the_capsule_text_and_accent() {
        let payload = AlertPayload::new("星岚 H2 耳机", 12, Some("amber".to_owned()));
        let content = payload_content(&payload);
        assert_eq!(content.name, "星岚 H2 耳机");
        assert_eq!(content.level, 12);
        assert_eq!(percent_label(content.level), "12%");
        assert_eq!(payload_accent(&payload, "red"), "amber");

        // Missing/blank color → the configured low band; blank name → sample.
        let bare = AlertPayload::new("   ", 150, None);
        let content = payload_content(&bare);
        assert_eq!(content.name, SAMPLE_NAME);
        assert_eq!(content.level, 100, "levels clamp to the capsule range");
        assert_eq!(payload_accent(&bare, "red"), "red");
        assert_eq!(
            payload_accent(&AlertPayload::new("x", 9, Some(" ".into())), "blue"),
            "blue"
        );
    }

    #[test]
    fn timeline_frames_are_finite_for_the_whole_hold() {
        for step in 0..=366 {
            let frame = frame_at(step as f32 * TIMELINE_FRAME_MS as f32);
            for value in [
                frame.card_opacity,
                frame.pill_width_factor,
                frame.pill_scale,
                frame.pill_opacity,
                frame.badge_opacity,
                frame.badge_scale,
                frame.ring_opacity,
                frame.ring_scale,
                frame.glow_opacity,
                frame.glow_scale,
                frame.follow,
                frame.text_opacity,
                frame.text_offset_y,
                frame.shine_x,
            ] {
                assert!(value.is_finite());
            }
            assert!((0.0..=1.0).contains(&frame.card_opacity));
            assert!((0.0..=1.0).contains(&frame.pill_width_factor));
            assert!((0.0..=1.0).contains(&frame.text_opacity));
        }
    }
}
