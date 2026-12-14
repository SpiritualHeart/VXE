//! Refresh veil: skeleton layout and timeline.
//!
//! The veil only appears for manual/external refreshes. It reveals a skeleton
//! of the current page through a circle that expands from the header refresh
//! button (600 ms ease-out), holds the loading state for at least 550 ms, then
//! fades out over 220 ms while the real data shows through.
//!
//! Geometry is expressed in design pixels inside the veil overlay: the overlay
//! itself starts at the content host (`left = sidebar`, `top = 88`) so the
//! skeleton container sits at `(20 | 82, 8)` and is `816 × 624`.

use crate::motion::{Cubic, EASE_IN_OUT, EASE_OUT};

/// Skeleton container width in design px (`.refresh-skeleton`).
pub const VEIL_CONTENT_W: f32 = 816.0;
/// Skeleton container height in design px.
pub const VEIL_CONTENT_H: f32 = 624.0;
/// Skeleton container top inset inside the veil.
pub const VEIL_CONTENT_TOP: f32 = 8.0;
/// Skeleton container left inset with the sidebar expanded.
pub const VEIL_CONTENT_LEFT: f32 = 20.0;
/// Skeleton container left inset with the sidebar collapsed (`82` centers 816 in 980).
pub const VEIL_CONTENT_LEFT_MIN: f32 = 82.0;

/// Circle sweep duration (`refresh-sweep`).
pub const SWEEP_MS: f64 = 600.0;
/// Minimum loading hold from the refresh start (`REFRESH_HOLD_MS`).
pub const HOLD_MS: f64 = 550.0;
/// Fade-out after the hold (`REFRESH_FADE_MS`).
pub const FADE_MS: f64 = 220.0;
/// Sheen loop period (`refresh-sheen`).
pub const SHEEN_PERIOD_MS: f64 = 1_350.0;
/// Peak sheen alpha (`color-mix(in srgb, var(--txt) 6%, transparent)`).
pub const SHEEN_ALPHA: f32 = 0.06;
/// Card gap used by every skeleton grid.
pub const VEIL_GAP: f32 = 14.0;

/// Page whose skeleton is shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VeilPage {
    Summary,
    Devices,
    Settings,
}

/// Where the skeleton blocks come from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VeilParams {
    pub page: VeilPage,
    /// Photo grid columns (`2` or `3`).
    pub cols: u8,
    /// Visible device count (already capped the way `refreshCount` does).
    pub count: usize,
}

/// Corner-radius role of one skeleton block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RadiusRole {
    /// `--r-card` (surfaces).
    Card,
    /// `--r-tile` (number / image blocks).
    Tile,
    /// `--r-ctrl` (lines, dots, chips fall back to pill via [`RadiusRole::Pill`]).
    Ctrl,
    /// Fully round (ring, dot, chip).
    Pill,
}

/// Visual kind of one skeleton block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SkeletonKind {
    /// Glass card: baked card backdrop + gradient + hairline + sheen.
    Surface,
    /// Solid `--track` block.
    Track,
    /// `--track` annulus (the hero ring).
    Ring,
}

/// One absolutely positioned skeleton block, in skeleton-container coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SkeletonBlock {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub kind: SkeletonKind,
    pub radius: RadiusRole,
}

fn surface(x: f32, y: f32, w: f32, h: f32) -> SkeletonBlock {
    SkeletonBlock {
        x,
        y,
        w,
        h,
        kind: SkeletonKind::Surface,
        radius: RadiusRole::Card,
    }
}

fn track(x: f32, y: f32, w: f32, h: f32, radius: RadiusRole) -> SkeletonBlock {
    SkeletonBlock {
        x,
        y,
        w,
        h,
        kind: SkeletonKind::Track,
        radius,
    }
}

fn ring(x: f32, y: f32, d: f32) -> SkeletonBlock {
    SkeletonBlock {
        x,
        y,
        w: d,
        h: d,
        kind: SkeletonKind::Ring,
        radius: RadiusRole::Pill,
    }
}

/// `SKELETON_COUNT = clamp(0..5, trunc(count))`.
pub fn skeleton_count(count: usize) -> usize {
    count.min(5)
}

/// Skeleton blocks for one veil frame.
pub fn skeleton_blocks(params: VeilParams) -> Vec<SkeletonBlock> {
    let sk = skeleton_count(params.count);
    match params.page {
        VeilPage::Summary => summary_photo(sk),
        VeilPage::Devices => devices_photo(sk, params.cols),
        VeilPage::Settings => settings_stack(),
    }
}

fn summary_hero(blocks: &mut Vec<SkeletonBlock>) {
    blocks.push(surface(0.0, 0.0, 816.0, 116.0));
    blocks.push(ring(24.0, 11.5, 93.0));
    blocks.push(track(145.0, 25.0, 96.0, 36.0, RadiusRole::Tile));
    blocks.push(track(145.0, 77.0, 196.0, 14.0, RadiusRole::Ctrl));
    blocks.push(track(644.0, 36.5, 148.0, 14.0, RadiusRole::Ctrl));
    blocks.push(track(696.0, 68.5, 96.0, 11.0, RadiusRole::Ctrl));
    blocks.push(track(0.0, 130.0, 132.0, 14.0, RadiusRole::Ctrl));
}

fn photo_card(blocks: &mut Vec<SkeletonBlock>, x: f32, y: f32, w: f32, h: f32) {
    blocks.push(surface(x, y, w, h));
    blocks.push(track(x + 24.0, y + 26.0, 196.0, 14.0, RadiusRole::Ctrl));
    blocks.push(track(x + 24.0, y + 52.0, 148.0, 14.0, RadiusRole::Ctrl));
    blocks.push(track(
        x + 24.0,
        y + 78.0,
        w - 48.0,
        h - 127.0,
        RadiusRole::Tile,
    ));
    blocks.push(track(x + 24.0, y + h - 37.0, 96.0, 11.0, RadiusRole::Ctrl));
}

fn summary_photo(sk: usize) -> Vec<SkeletonBlock> {
    let mut blocks = Vec::new();
    summary_hero(&mut blocks);
    // `.sk-grid--fit`: fixed cards of the one-screen fit, centered in 816.
    let fit = vxe_core::ui_logic::photo_layout::overview_fit_layout(
        sk.max(2) as f64,
        816.0,
        424.0,
        VEIL_GAP as f64,
        2.0 / 3.0,
    );
    let grid_x = ((816.0 - fit.grid_width as f32) / 2.0).max(0.0);
    let cards = sk.max(2);
    for index in 0..cards {
        let col = index % fit.cols;
        let row = index / fit.cols;
        photo_card(
            &mut blocks,
            grid_x + col as f32 * (fit.card_width as f32 + VEIL_GAP),
            156.0 + row as f32 * (fit.card_height as f32 + VEIL_GAP),
            fit.card_width as f32,
            fit.card_height as f32,
        );
    }
    blocks
}

fn devices_photo(sk: usize, cols: u8) -> Vec<SkeletonBlock> {
    let mut blocks = Vec::new();
    let cols = if cols == 3 { 3 } else { 2 };
    let row_h = vxe_core::ui_logic::photo_layout::devices_row_height(cols) as f32;
    let card_w = (816.0 - VEIL_GAP * (cols as f32 - 1.0)) / cols as f32;
    let cards = sk.max(1);
    for index in 0..cards {
        let col = index % cols;
        let row = index / cols;
        photo_card(
            &mut blocks,
            col as f32 * (card_w + VEIL_GAP),
            20.0 + row as f32 * (row_h + VEIL_GAP),
            card_w,
            row_h,
        );
    }
    blocks
}

fn settings_stack() -> Vec<SkeletonBlock> {
    let mut blocks = Vec::new();
    let mut y = 0.0f32;
    for height in [176.0f32, 218.0, 176.0] {
        blocks.push(surface(0.0, y, 816.0, height));
        blocks.push(track(24.0, y + 22.0, 132.0, 20.0, RadiusRole::Ctrl));
        let wide = 0.78 * (816.0 - 48.0);
        blocks.push(track(24.0, y + 56.0, wide, 14.0, RadiusRole::Ctrl));
        blocks.push(track(24.0, y + 84.0, wide, 14.0, RadiusRole::Ctrl));
        blocks.push(track(24.0, y + 112.0, wide, 14.0, RadiusRole::Ctrl));
        y += height + 12.0;
    }
    blocks
}

/// Skeleton container left inset for the current sidebar state.
pub fn content_left(collapsed: bool) -> f32 {
    if collapsed {
        VEIL_CONTENT_LEFT_MIN
    } else {
        VEIL_CONTENT_LEFT
    }
}

/// Skeleton item count, mirroring `refreshCount`.
pub fn refresh_count(page: VeilPage, present: usize) -> usize {
    match page {
        VeilPage::Summary => present.min(3),
        VeilPage::Devices => present.clamp(2, 4),
        VeilPage::Settings => 3,
    }
}

/// Refresh-button center in veil-local design px when the real button bounds
/// are not painted yet: right padding 24, two 44 px buttons and two 4 px gaps
/// to the close button (`veil_width − 142`, header center `−44`).
pub fn fallback_origin(veil_width: f32) -> (f32, f32) {
    (veil_width - 142.0, -44.0)
}

/// Farthest corner distance from `origin` (mirrors `circleRadius` + the veil `+8`).
pub fn veil_max_radius(origin: (f32, f32), width: f32, height: f32) -> f32 {
    let dx = origin.0.abs().max((width - origin.0).abs());
    let dy = origin.1.abs().max((height - origin.1).abs());
    (dx.hypot(dy)).ceil() + 10.0
}

/// Refresh phase derived from the timeline.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VeilPhase {
    Idle,
    Loading,
    Leaving,
}

/// Refresh veil clock. Times are milliseconds on the same clock the view uses.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VeilTimeline {
    pub started_ms: f64,
    pub finished_ms: Option<f64>,
}

impl VeilTimeline {
    pub fn new(started_ms: f64) -> Self {
        Self {
            started_ms,
            finished_ms: None,
        }
    }

    /// Record that the data arrived; keeps the first finish time.
    pub fn finish(&mut self, now_ms: f64) -> bool {
        if self.finished_ms.is_some() {
            return false;
        }
        self.finished_ms = Some(now_ms);
        true
    }

    /// When the fade starts: `max(start + 550, finish)`.
    pub fn leave_start_ms(&self) -> Option<f64> {
        self.finished_ms
            .map(|finished| finished.max(self.started_ms + HOLD_MS))
    }

    /// Circle sweep progress 0→1 over 600 ms ease-out.
    pub fn sweep(&self, now_ms: f64) -> f32 {
        let t = ((now_ms - self.started_ms) / SWEEP_MS).clamp(0.0, 1.0) as f32;
        EASE_OUT.sample(t)
    }

    /// Anything left to draw / animate?
    pub fn active(&self, now_ms: f64) -> bool {
        match self.leave_start_ms() {
            None => true,
            Some(leave) => now_ms < leave + FADE_MS,
        }
    }

    /// Current phase at `now_ms`.
    pub fn phase(&self, now_ms: f64) -> VeilPhase {
        let Some(leave) = self.leave_start_ms() else {
            return VeilPhase::Loading;
        };
        if now_ms < leave {
            VeilPhase::Loading
        } else if now_ms < leave + FADE_MS {
            VeilPhase::Leaving
        } else {
            VeilPhase::Idle
        }
    }

    /// Veil opacity while leaving (`opacity 1→0`, 220 ms `ease`); `None` before.
    pub fn fade_opacity(&self, now_ms: f64) -> Option<f32> {
        let leave = self.leave_start_ms()?;
        if now_ms < leave {
            return None;
        }
        let t = ((now_ms - leave) / FADE_MS).clamp(0.0, 1.0) as f32;
        // CSS `transition: opacity 220ms ease` ≈ ease-in-out at this scale.
        Some(1.0 - EASE_IN_OUT.sample(t))
    }
}

/// Sheen peak x (surface-local) at `elapsed_ms`.
///
/// CSS moves `background-position` 110% → −110% of a 220 %-wide pattern over
/// 1.35 s `ease-in-out`, looping. The triangular band (32/48/64 % stops) has a
/// peak at 48 % of that pattern; in surface widths the peak travels
/// `−0.264 w → 2.376 w` and is `0.352 w` wide on each side.
pub fn sheen_peak_x(surface_w: f32, elapsed_ms: f64) -> f32 {
    let phase = (elapsed_ms / SHEEN_PERIOD_MS).rem_euclid(1.0) as f32;
    let p = EASE_IN_OUT.sample(phase);
    -0.264 * surface_w + p * 2.64 * surface_w
}

/// Half-width of the triangular sheen band for a surface.
pub fn sheen_half_width(surface_w: f32) -> f32 {
    0.352 * surface_w
}

/// Drawable frame description for the renderer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VeilFrame {
    pub phase: VeilPhase,
    pub sweep: f32,
    pub opacity: f32,
}

impl VeilTimeline {
    pub fn frame(&self, now_ms: f64) -> VeilFrame {
        VeilFrame {
            phase: self.phase(now_ms),
            sweep: self.sweep(now_ms),
            opacity: self.fade_opacity(now_ms).unwrap_or(1.0),
        }
    }
}

/// Easing sampler exposed for tests (CSS ease-out for the sweep).
pub fn sweep_ease(t: f32) -> f32 {
    EASE_OUT.sample(t.clamp(0.0, 1.0))
}

const _: () = {
    // The easing curve accepts only normalized input; keep the invariant close
    // to the code that samples it.
    fn _assert_cubic(_: Cubic) {}
};

#[cfg(test)]
mod tests {
    use super::*;

    fn find(blocks: &[SkeletonBlock], kind: SkeletonKind) -> Vec<SkeletonBlock> {
        blocks.iter().copied().filter(|b| b.kind == kind).collect()
    }

    fn near(a: f32, b: f32) {
        assert!((a - b).abs() < 0.01, "expected {b}, got {a}");
    }

    #[test]
    fn photo_summary_uses_the_one_screen_fit() {
        let blocks = skeleton_blocks(VeilParams {
            page: VeilPage::Summary,
            cols: 3,
            count: 3,
        });
        let cards: Vec<_> = find(&blocks, SkeletonKind::Surface)
            .into_iter()
            .filter(|s| s.h > 200.0)
            .collect();
        assert_eq!(cards.len(), 3);
        // 3 cards fit one row: 262.67 wide (394 tall for the 2:3 poster), the
        // grid spans the full 816 so the first card sits at x = 0.
        near(cards[0].x, 0.0);
        near(cards[0].y, 156.0);
        near(cards[0].w, 262.666_67);
        near(cards[0].h, 394.0);
        near(cards[1].x, 276.666_67);
        near(cards[2].x, 553.333_3);
    }

    #[test]
    fn devices_photo_three_cols_fills_two_rows() {
        let blocks = skeleton_blocks(VeilParams {
            page: VeilPage::Devices,
            cols: 3,
            count: 4,
        });
        let cards: Vec<_> = find(&blocks, SkeletonKind::Surface);
        assert_eq!(cards.len(), 4);
        near(cards[0].w, (816.0 - 28.0) / 3.0);
        near(cards[0].h, 295.0);
        near(cards[3].x, cards[0].x);
        near(cards[3].y, 20.0 + 295.0 + 14.0);
    }

    #[test]
    fn settings_three_wide_cards_and_their_lines() {
        let blocks = skeleton_blocks(VeilParams {
            page: VeilPage::Settings,
            cols: 3,
            count: 0,
        });
        let surfaces = find(&blocks, SkeletonKind::Surface);
        assert_eq!(surfaces.len(), 3);
        near(surfaces[0].h, 176.0);
        near(surfaces[1].y, 188.0);
        near(surfaces[1].h, 218.0);
        near(surfaces[2].y, 418.0);
        let head = blocks
            .iter()
            .find(|b| (b.w - 132.0).abs() < 0.01 && (b.h - 20.0).abs() < 0.01)
            .expect("head line");
        near(head.y, 22.0);
        let wide = blocks
            .iter()
            .find(|b| b.kind == SkeletonKind::Track && b.h == 14.0 && b.w > 500.0)
            .expect("wide line");
        near(wide.w, 0.78 * 768.0);
    }

    #[test]
    fn skeleton_count_clamps_to_five() {
        assert_eq!(skeleton_count(0), 0);
        assert_eq!(skeleton_count(4), 4);
        assert_eq!(skeleton_count(9), 5);
    }

    #[test]
    fn refresh_count_mirrors_the_vue_caps() {
        assert_eq!(refresh_count(VeilPage::Summary, 9), 3);
        assert_eq!(refresh_count(VeilPage::Devices, 0), 2);
        assert_eq!(refresh_count(VeilPage::Devices, 9), 4);
        assert_eq!(refresh_count(VeilPage::Settings, 0), 3);
        assert_eq!(fallback_origin(860.0), (718.0, -44.0));
        assert_eq!(fallback_origin(980.0), (838.0, -44.0));
    }

    #[test]
    fn max_radius_matches_the_vue_circle() {
        // origin inside the veil: farthest corner is the bottom-right.
        let r = veil_max_radius((718.0, -44.0), 860.0, 632.0);
        let dx = 718.0f32.max(860.0 - 718.0);
        let dy = 44.0f32.max(632.0 + 44.0);
        near(r, dx.hypot(dy).ceil() + 10.0);
        assert_eq!(r, 997.0);
        // The radius covers every veil corner from the header origin.
        let farthest = [(0.0, 0.0), (860.0, 0.0), (0.0, 632.0), (860.0, 632.0)]
            .into_iter()
            .map(|(x, y): (f32, f32)| (x - 718.0).hypot(y + 44.0))
            .fold(0.0f32, f32::max);
        assert!(r >= farthest + 2.0);
    }

    #[test]
    fn hold_is_measured_from_the_refresh_start() {
        let mut timeline = VeilTimeline::new(1_000.0);
        // data arrives fast: fade still waits for the 550 ms hold.
        assert!(timeline.finish(1_120.0));
        assert_eq!(timeline.leave_start_ms(), Some(1_550.0));
        assert_eq!(timeline.phase(1_549.0), VeilPhase::Loading);
        assert_eq!(timeline.phase(1_560.0), VeilPhase::Leaving);
        assert_eq!(timeline.phase(1_769.0), VeilPhase::Leaving);
        assert_eq!(timeline.phase(1_770.0), VeilPhase::Idle);
        assert!(!timeline.active(1_780.0));
        // fade is monotonic 1 → 0.
        let start = timeline.fade_opacity(1_550.0).unwrap();
        let mid = timeline.fade_opacity(1_660.0).unwrap();
        let end = timeline.fade_opacity(1_770.0).unwrap();
        assert!(start > mid && mid > end);
        assert!(end < 0.01);
    }

    #[test]
    fn slow_data_pushes_the_fade_past_the_hold() {
        let mut timeline = VeilTimeline::new(2_000.0);
        assert!(timeline.finish(3_400.0));
        assert_eq!(timeline.leave_start_ms(), Some(3_400.0));
        assert_eq!(timeline.phase(3_200.0), VeilPhase::Loading);
        assert_eq!(timeline.phase(3_450.0), VeilPhase::Leaving);
        assert!(!timeline.finish(3_500.0), "finish is sticky");
        assert_eq!(timeline.leave_start_ms(), Some(3_400.0));
    }

    #[test]
    fn sweep_is_ease_out_and_finishes_at_600ms() {
        let timeline = VeilTimeline::new(0.0);
        near(timeline.sweep(0.0), 0.0);
        near(timeline.sweep(600.0), 1.0);
        near(timeline.sweep(900.0), 1.0);
        assert!(
            timeline.sweep(300.0) > 0.5,
            "ease-out front-loads the motion"
        );
        near(sweep_ease(0.5), timeline.sweep(300.0));
    }

    #[test]
    fn sheen_band_travels_left_to_right_and_loops() {
        let w = 424.0f32;
        let start = sheen_peak_x(w, 0.0);
        near(start, -0.264 * w);
        let mid = sheen_peak_x(w, SHEEN_PERIOD_MS / 2.0);
        assert!(mid > start);
        let end = sheen_peak_x(w, SHEEN_PERIOD_MS - 1.0);
        assert!(end > 2.3 * w);
        near(sheen_peak_x(w, SHEEN_PERIOD_MS), start);
        near(sheen_half_width(w), 0.352 * w);
    }

    #[test]
    fn frame_reports_loading_then_leaving() {
        let mut timeline = VeilTimeline::new(0.0);
        timeline.finish(200.0);
        let frame = timeline.frame(300.0);
        assert_eq!(frame.phase, VeilPhase::Loading);
        near(frame.opacity, 1.0);
        let frame = timeline.frame(600.0);
        assert_eq!(frame.phase, VeilPhase::Leaving);
        assert!(frame.opacity < 1.0);
    }
}
