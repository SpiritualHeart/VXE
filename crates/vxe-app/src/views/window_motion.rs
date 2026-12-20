//! Window enter / leave application shared by every surface.
//!
//! Bind the shared window timelines to a content fade and a short rise without
//! changing the native bounds or re-scaling the view layout.

use gpui::prelude::*;
use gpui::{Div, IntoElement, div, px};
use vxe_core::surface::SurfaceId;
use vxe_ui::metrics::Metrics;

use crate::state::AppState;

/// One frame of the window transition.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    pub alpha: f32,
    sample: Option<crate::fluid::Sample>,
    settled: bool,
    /// Downward offset in design px from the shared timeline.
    pub dy: f32,
}

fn smooth(value: f32) -> f32 {
    let t = value.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

impl Frame {
    pub const DONE: Frame = Frame {
        alpha: 1.0,
        sample: None,
        settled: false,
        dy: 0.0,
    };

    pub fn geometry(self, viewport: (f32, f32), dpi: f32, radius: f32) -> ((f32, f32), f32) {
        let Some(s) = self.sample else {
            return (viewport, radius);
        };
        let p = s.spring.p.clamp(0., 1.);
        (
            (s.rect[2] / dpi, s.rect[3] / dpi),
            s.radius / dpi * (1. - p) + radius * p,
        )
    }
    fn origin(self, dpi: f32) -> (f32, f32) {
        self.sample
            .map_or((0., 0.), |s| (s.offset[0] / dpi, s.offset[1] / dpi))
    }
    pub fn panel_size(self, window: &gpui::Window) -> (f32, f32) {
        if let Some(s) = self.sample {
            let dpi = window.scale_factor();
            (s.panel_size[0] / dpi, s.panel_size[1] / dpi)
        } else {
            let size = window.viewport_size();
            (size.width.into(), size.height.into())
        }
    }
    pub fn sample(self) -> Option<crate::fluid::Sample> {
        self.sample
    }
    pub fn capsule_opacity(self) -> f32 {
        self.sample.map_or(0., |s| 1. - smooth(s.spring.p / 0.4))
    }
    pub fn texture_opacity(self) -> f32 {
        self.sample.map_or(1., |s| smooth(s.spring.p / 0.15))
    }
    pub fn label_opacity(self) -> f32 {
        self.sample.map_or(0., |s| 1. - smooth(s.spring.p / 0.15))
    }
    fn content_opacity(self, index: usize) -> f32 {
        let start = 0.4 + index.min(3) as f32 * 0.06;
        self.sample
            .map_or(1., |s| smooth((s.spring.p - start) / 0.22))
    }
    pub fn panel(self, window: &gpui::Window, size: (f32, f32), radius: f32) -> Div {
        let dpi = window.scale_factor();
        let (x, y) = self.origin(dpi);
        let ((w, h), radius) = self.geometry(size, dpi, radius);
        div()
            .absolute()
            .left(px(x))
            .top(px(y))
            .w(px(w))
            .h(px(h))
            .overflow_hidden()
            .rounded(px(radius))
    }
    pub fn group(self, index: usize, child: impl IntoElement) -> gpui::AnyElement {
        let q = self.content_opacity(index);
        if q >= 1. {
            return child.into_any_element();
        }
        div()
            .absolute()
            .inset_0()
            .top(px((1. - q) * 9.))
            .opacity(q)
            .child(child)
            .into_any_element()
    }
    pub fn transitioning(self) -> bool {
        self.sample.is_some() && !self.settled
    }
    fn from_sample((alpha, _, dy): (f32, f32, f32)) -> Self {
        Self {
            alpha,
            dy,
            sample: None,
            settled: false,
        }
    }
}

/// Whether a motion timeline still needs animation frames.
///
/// A `Leave` entry stays in the map until its finish task removes the window;
/// once the timeline has elapsed no more frames may be requested, otherwise the
/// request loop keeps the UI busy and starves the finish task itself.
pub(crate) fn timeline_running(started: bool, elapsed_ms: u128, duration_ms: u64) -> bool {
    started && elapsed_ms < u128::from(duration_ms)
}

pub fn panel_frame(app: &AppState, id: SurfaceId, window: &mut gpui::Window) -> Frame {
    let frame = frame(app, id);
    let running = app.window_motion.get(&id).is_some_and(|motion| {
        timeline_running(
            motion.started.is_some(),
            motion
                .started
                .map_or(0, |start| start.elapsed().as_millis()),
            motion.duration_ms(),
        )
    });
    if frame.transitioning() && app.motion_freeze.is_none() && running {
        window.request_animation_frame();
    }
    frame
}

/// Current frame for `id` (`DONE` when no animation is running).
pub fn frame(app: &AppState, id: SurfaceId) -> Frame {
    if let Some(motion) = app.window_motion.get(&id)
        && let Some(sample) = motion.sample()
    {
        return Frame {
            settled: motion.kind == crate::state::WindowMotionKind::Settled,
            sample: Some(sample),
            ..Frame::DONE
        };
    }
    let mut frame = app
        .window_frame(id)
        .map(Frame::from_sample)
        .unwrap_or(Frame::DONE);
    if let Some(sample) = app.window_motion.get(&id).and_then(|m| m.fade_from) {
        frame.sample = Some(sample);
        frame.dy = 0.;
    }
    frame
}

/// Keep the same metrics for every frame, including the prepared first paint.
pub fn metrics(base: Metrics, _frame: &Frame) -> Metrics {
    base
}

pub fn wrap_panel(
    app: &AppState,
    id: SurfaceId,
    child: impl IntoElement,
    frame: &Frame,
    metrics: Metrics,
) -> Div {
    let landing = frame.sample().filter(|s| s.spring.p <= 0.01).and_then(|s| {
        let image = app.window_motion.get(&id)?.landing.clone()?;
        Some(
            gpui::canvas(
                |_, _, _| (),
                move |_, _, window, _| {
                    let dpi = window.scale_factor();
                    let [x, y, w, h] = s.source.map(f32::round);
                    let bounds = gpui::Bounds::new(
                        gpui::point(
                            px((x - s.canvas[0] as f32) / dpi),
                            px((y - s.canvas[1] as f32) / dpi),
                        ),
                        gpui::size(px(w / dpi), px(h / dpi)),
                    );
                    let _ = window.paint_image(
                        bounds,
                        bounds,
                        gpui::Corners::default(),
                        image,
                        0,
                        false,
                    );
                },
            )
            .absolute()
            .inset_0(),
        )
    });
    wrap(
        div().relative().size_full().children(landing).child(child),
        frame,
        metrics,
    )
}

/// Wrap a view root so it fades / slides during the 200 / 140 ms transition.
pub fn wrap(child: impl IntoElement, frame: &Frame, metrics: Metrics) -> Div {
    div()
        .relative()
        .size_full()
        .overflow_hidden()
        .child(
            gpui::canvas(
                |_, _, _| (),
                |_, _, window, _| {
                    crate::shell::track_caption_drag(window);
                },
            )
            .absolute()
            .inset_0(),
        )
        .child(
            div()
                .relative()
                .size_full()
                .opacity(frame.alpha)
                .top(px(metrics.s(frame.dy)))
                .child(child),
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    use vxe_ui::motion::{window_enter, window_leave};

    fn flight() -> crate::fluid::Flight {
        crate::fluid::Flight {
            capsule: crate::fluid::Capsule::Header,
            hwnd: 0,
            retained_canvas: None,
            source: [870., 45., 142., 44.],
            panel: [250., 160., 459., 587.],
            spring: Default::default(),
            radius: 22.,
        }
    }

    #[test]
    fn animation_frames_stop_once_the_timeline_has_elapsed() {
        assert!(timeline_running(true, 0, 720));
        assert!(timeline_running(true, 719, 720));
        assert!(!timeline_running(true, 720, 720));
        assert!(!timeline_running(true, 2000, 720));
        assert!(!timeline_running(false, 0, 720));
    }

    #[test]
    fn background_content_stays_at_rest_during_the_last_pixels_of_expansion() {
        let f = crate::fluid::Flight {
            capsule: crate::fluid::Capsule::Background,
            source: [1241., 574., 102., 28.],
            panel: [1388., 245., 400., 630.],
            ..flight()
        };
        for ms in (510..=720).step_by(5) {
            let sample = f.sample(ms as f32 / 1000., 1.);
            let frame = Frame {
                sample: Some(sample),
                ..Frame::DONE
            };
            let (x, y) = frame.origin(1.);
            let ((w, h), _) = frame.geometry((400., 630.), 1., 18.);
            assert_eq!([x, y, w, h], [147., 0., 400., 630.], "{ms}ms");
        }
    }

    #[test]
    fn morph_exposes_the_final_material_before_content_appears() {
        for (p, expected) in [(0., 1.), (0.2, 0.5), (0.4, 0.), (0.7, 0.), (1., 0.)] {
            let mut s = flight().sample(0., 1.);
            s.spring.p = p;
            let frame = Frame {
                sample: Some(s),
                ..Frame::DONE
            };
            assert_eq!(frame.capsule_opacity(), expected, "progress {p}");
        }
    }

    #[test]
    fn morph_label_and_groups_follow_the_same_progress_in_both_directions() {
        for p in [0., 0.075, 0.15, 0.4, 0.8, 1.] {
            let mut sample = flight().sample(0., 1.);
            sample.spring.p = p;
            let frame = Frame {
                sample: Some(sample),
                ..Frame::DONE
            };
            if p == 0. {
                assert_eq!(frame.texture_opacity(), 0.);
                assert_eq!(frame.label_opacity(), 1.);
            }
            if p == 0.075 {
                assert_eq!(frame.label_opacity(), 0.5);
            }
            if p >= 0.15 {
                assert_eq!(frame.texture_opacity(), 1.);
                assert_eq!(frame.label_opacity(), 0.);
            }
            for group in 0..4 {
                if p <= 0.4 {
                    assert_eq!(frame.content_opacity(group), 0.);
                }
                if p >= 0.8 {
                    assert_eq!(frame.content_opacity(group), 1.);
                }
            }
        }
    }

    #[test]
    fn morph_capsule_fades_continuously_to_the_final_material() {
        let mut previous = 1.;
        let mut partial = false;
        for ms in (0..=720).step_by(4) {
            let frame = Frame {
                sample: Some(flight().sample(ms as f32 / 1000., 1.)),
                ..Frame::DONE
            };
            let opacity = frame.capsule_opacity();
            assert!((0.0..=previous).contains(&opacity));
            assert!(previous - opacity < 0.06);
            partial |= opacity > 0. && opacity < 1.;
            previous = opacity;
        }
        assert!(partial);
        assert_eq!(previous, 0.);
    }

    #[test]
    fn morph_paints_position_and_size_inside_one_fixed_canvas() {
        for panel in [
            flight().panel,
            [-600., -90., 400., 630.],
            [1150., 0., 832., 576.],
        ] {
            let f = crate::fluid::Flight { panel, ..flight() };
            let canvas = f.canvas();
            for ms in (0..=720).step_by(4) {
                let s = f.sample(ms as f32 / 1000., 1.);
                assert_eq!(s.panel_size, [panel[2], panel[3]]);
                let frame = Frame {
                    sample: Some(s),
                    ..Frame::DONE
                };
                let (x, y) = frame.origin(1.25);
                let ((w, h), _) = frame.geometry((0., 0.), 1.25, 16.);
                assert!((canvas[0] as f32 + x * 1.25 - s.rect[0]).abs() < 0.01);
                assert!((canvas[1] as f32 + y * 1.25 - s.rect[1]).abs() < 0.01);
                assert!(x >= 0. && y >= 0.);
                assert!((x + w) * 1.25 <= canvas[2] as f32 + 0.01);
                assert!((y + h) * 1.25 <= canvas[3] as f32 + 0.01);
            }
        }
    }

    #[test]
    fn window_motion_keeps_the_configured_layout_scale() {
        let base = Metrics::main(1.25);
        for (alpha, scale, dy) in [window_enter(0.0), window_enter(0.5), window_leave(0.5)] {
            let frame = Frame::from_sample((alpha, scale, dy));
            assert_eq!(metrics(base, &frame), base);
            assert_eq!((frame.alpha, frame.dy), (alpha, dy));
        }
    }
}
