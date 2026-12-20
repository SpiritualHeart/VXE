//! Self-driving hover transitions (the CSS `transition` equivalent).
//!
//! `gpui-pre 0.3.14` has no CSS transitions: `hover()` refinements snap to the
//! final style. [`hover_fade`] wraps a stateful div whose style is rebuilt each
//! frame from an eased 0..1 hover progress, reproducing the 180–260 ms
//! transitions without any view-level ticker: the element stores its own state
//! through `window.with_element_state` and `on_hover` requests the next frame.
//!
//! The wrapper owns the element's single `on_hover`; callers that need the
//! hover edges (preview hooks, Lottie drivers) pass them through
//! [`HoverFade::on_hover`] instead of attaching another listener.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Instant;

use gpui::prelude::*;
use gpui::{
    AnyElement, App, Div, Element, ElementId, GlobalElementId, InspectorElementId, IntoElement,
    LayoutId, Stateful, Window,
};

use crate::motion::EASE;

/// Build a hover-faded div: `build(progress)` re-styles it every frame while
/// the eased progress travels between `0.0` (rest) and `1.0` (hovered).
pub fn hover_fade(
    id: impl Into<ElementId>,
    duration_ms: f32,
    build: impl Fn(f32) -> Stateful<Div> + 'static,
) -> HoverFade {
    HoverFade {
        id: id.into(),
        duration_ms: if duration_ms.is_finite() {
            duration_ms.max(0.0)
        } else {
            0.0
        },
        build: Box::new(build),
        press: false,
        on_hover: None,
    }
}

/// Extra hover-edge listener (`hovered, window, app`).
pub type HoverListener = Box<dyn Fn(&bool, &mut Window, &mut App)>;

/// Hover-fade wrapper element (see [`hover_fade`]).
pub struct HoverFade {
    id: ElementId,
    duration_ms: f32,
    build: Box<dyn Fn(f32) -> Stateful<Div>>,
    press: bool,
    on_hover: Option<HoverListener>,
}

impl HoverFade {
    pub fn with_press(mut self) -> Self {
        self.press = true;
        self
    }

    /// Extra hover listener fired after the fade flag updates.
    pub fn on_hover(mut self, listener: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_hover = Some(Box::new(listener));
        self
    }
}

/// Linear step of the hover clock: `dt_ms` of `duration_ms` moves `progress`
/// toward `target`, clamped at the target. `duration_ms == 0` snaps.
pub fn hover_step(progress: f32, target: f32, dt_ms: f32, duration_ms: f32) -> f32 {
    let progress = if progress.is_finite() {
        progress.clamp(0.0, 1.0)
    } else {
        0.0
    };
    if !target.is_finite() {
        return progress;
    }
    let target = target.clamp(0.0, 1.0);
    if duration_ms <= 0.0 || !duration_ms.is_finite() {
        return target;
    }
    let step = (dt_ms.max(0.0) / duration_ms).clamp(0.0, 1.0);
    if progress < target {
        (progress + step).min(target)
    } else if progress > target {
        (progress - step).max(target)
    } else {
        target
    }
}

struct HoverFadeState {
    progress: f32,
    /// Target the current progress is heading toward (0 or 1).
    target: f32,
    hovered: Rc<Cell<bool>>,
    last_frame: Instant,
}

impl Element for HoverFade {
    type RequestLayoutState = AnyElement;
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        Some(self.id.clone())
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        global_id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        window.with_element_state(global_id.unwrap(), |state, window| {
            let now = Instant::now();
            let mut state: HoverFadeState = state.unwrap_or_else(|| HoverFadeState {
                progress: 0.0,
                target: 0.0,
                hovered: Rc::new(Cell::new(false)),
                last_frame: now,
            });
            let target = if state.hovered.get() { 1.0 } else { 0.0 };
            // A hover flip after an idle stretch must not count the whole idle
            // time as animation progress (that made the fade jump to the end).
            let dt_ms = if target != state.target {
                state.target = target;
                0.0
            } else {
                now.duration_since(state.last_frame).as_secs_f32() * 1000.0
            };
            state.last_frame = now;
            let instant = cx.reduce_motion() || crate::motion::instant_buttons();
            state.progress = if instant {
                target
            } else {
                hover_step(state.progress, target, dt_ms, self.duration_ms)
            };
            let animating = state.progress != target;
            let eased = if state.progress <= 0.0 {
                0.0
            } else if state.progress >= 1.0 {
                1.0
            } else {
                EASE.sample(state.progress)
            };

            let flag = state.hovered.clone();
            let extra = self.on_hover.take();
            // `on_hover` fires during mouse-event dispatch, where
            // `request_animation_frame` (which reads `current_view`) is invalid;
            // capture the owning view here and repaint it instead. The next
            // layout pass reads the flag and drives the fade itself.
            let view = window.current_view();
            let button = (self.build)(eased).on_hover(move |hovered, _window, cx| {
                if flag.get() != *hovered {
                    flag.set(*hovered);
                    cx.notify(view);
                }
                if let Some(extra) = &extra {
                    extra(hovered, _window, cx);
                }
            });
            let mut element = if self.press {
                super::press_feedback(button).into_any_element()
            } else {
                button.into_any_element()
            };

            if animating {
                window.request_animation_frame();
            }
            ((element.request_layout(window, cx), element), state)
        })
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: gpui::Bounds<gpui::Pixels>,
        element: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) {
        element.prepaint(window, cx);
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: gpui::Bounds<gpui::Pixels>,
        element: &mut Self::RequestLayoutState,
        _: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        element.paint(window, cx);
    }
}

/// Colour interpolation for hover styles (`t = 0` → `a`, `t = 1` → `b`).
pub fn lerp_color(a: gpui::Rgba, b: gpui::Rgba, t: f32) -> gpui::Rgba {
    let t = if t.is_finite() {
        t.clamp(0.0, 1.0)
    } else {
        0.0
    };
    gpui::Rgba {
        r: a.r + (b.r - a.r) * t,
        g: a.g + (b.g - a.g) * t,
        b: a.b + (b.b - a.b) * t,
        a: a.a + (b.a - a.a) * t,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hover_step_walks_toward_the_target_and_clamps() {
        // 180 ms fade: 90 ms moves half way in either direction.
        assert_eq!(hover_step(0.0, 1.0, 90.0, 180.0), 0.5);
        assert_eq!(hover_step(1.0, 0.0, 90.0, 180.0), 0.5);
        assert_eq!(hover_step(0.9, 1.0, 90.0, 180.0), 1.0);
        assert_eq!(hover_step(0.1, 0.0, 90.0, 180.0), 0.0);
        // Zero duration snaps; non-finite values stay finite.
        assert_eq!(hover_step(0.0, 1.0, 16.0, 0.0), 1.0);
        assert!((hover_step(f32::NAN, 1.0, 16.0, 180.0) - 16.0 / 180.0).abs() < 1e-6);
        assert_eq!(hover_step(0.5, f32::NAN, 16.0, 180.0), 0.5);
        assert!(hover_step(0.5, 1.0, f32::INFINITY, 180.0) <= 1.0);
    }

    #[test]
    fn lerp_color_mixes_and_clamps() {
        let a = gpui::Rgba {
            r: 0.0,
            g: 0.2,
            b: 0.4,
            a: 1.0,
        };
        let b = gpui::Rgba {
            r: 1.0,
            g: 0.6,
            b: 0.0,
            a: 0.5,
        };
        let mid = lerp_color(a, b, 0.5);
        assert!((mid.r - 0.5).abs() < 1e-6);
        assert!((mid.g - 0.4).abs() < 1e-6);
        assert!((mid.b - 0.2).abs() < 1e-6);
        assert!((mid.a - 0.75).abs() < 1e-6);
        assert_eq!(lerp_color(a, b, -1.0), a);
        assert_eq!(lerp_color(a, b, 2.0), b);
        assert_eq!(lerp_color(a, b, f32::NAN), a);
    }
}
