//! Native button feedback. Keep GPUI's layout and hitboxes; change only paint bounds.

use std::{
    any::Any,
    cell::Cell,
    panic::Location,
    rc::Rc,
    time::{Duration, Instant},
};

use gpui::prelude::*;
use gpui::{
    AnyElement, App, Bounds, BoxShadow, Corners, DispatchPhase, Div, Element, ElementId,
    GlobalElementId, Hitbox, HitboxBehavior, InspectorElementId, LayoutId, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, SharedString, Stateful, Svg,
    TextAlign, Window, px, rgba,
};

use crate::metrics::Metrics;

pub struct PressTheme(pub bool);
impl gpui::Global for PressTheme {}

const DOWN: Duration = Duration::from_millis(80);
const PEAK: Duration = Duration::from_millis(100);
const RELEASE: Duration = Duration::from_millis(280);

#[derive(Clone, Copy, Debug, PartialEq)]
struct Frame {
    scale: f32,
    depth: f32,
    moving: bool,
}

impl Frame {
    const REST: Self = Self {
        scale: 1.0,
        depth: 0.0,
        moving: false,
    };
    const HELD: Self = Self {
        scale: 0.96,
        depth: 1.0,
        moving: false,
    };
    const PEAK: Self = Self {
        scale: 1.018,
        depth: 0.0,
        moving: true,
    };

    fn toward(self, to: Self, elapsed: Duration, duration: Duration) -> Self {
        if elapsed >= duration {
            return to;
        }
        let t = elapsed.as_secs_f32() / duration.as_secs_f32();
        let t = t * (2.0 - t);
        Self {
            scale: self.scale + (to.scale - self.scale) * t,
            depth: self.depth + (to.depth - self.depth) * t,
            moving: true,
        }
    }
}

#[derive(Clone, Copy, Default)]
enum Press {
    #[default]
    Rest,
    Down {
        start: Instant,
        from: Frame,
    },
    Held,
    Up {
        start: Instant,
        from: Frame,
        remaining: Duration,
    },
}

impl Press {
    fn down(&mut self, now: Instant, reduced: bool) -> bool {
        if matches!(self, Self::Down { .. } | Self::Held) {
            return false;
        }
        *self = if reduced {
            Self::Held
        } else {
            Self::Down {
                start: now,
                from: self.sample(now, false),
            }
        };
        true
    }

    fn up(&mut self, now: Instant, reduced: bool) -> bool {
        let remaining = match *self {
            Self::Down { start, .. } => DOWN.saturating_sub(now.duration_since(start)),
            Self::Held => Duration::ZERO,
            _ => return false,
        };
        *self = if reduced {
            Self::Rest
        } else {
            Self::Up {
                start: now,
                from: self.sample(now, false),
                remaining,
            }
        };
        true
    }

    fn sample(self, now: Instant, reduced: bool) -> Frame {
        if reduced {
            return match self {
                Self::Down { .. } | Self::Held => Frame {
                    depth: 1.0,
                    ..Frame::REST
                },
                _ => Frame::REST,
            };
        }
        match self {
            Self::Rest => Frame::REST,
            Self::Held => Frame::HELD,
            Self::Down { start, from } => from.toward(Frame::HELD, now.duration_since(start), DOWN),
            Self::Up {
                start,
                from,
                remaining,
            } => {
                // Even a down/up dispatched between two paints completes its compression.
                // The remaining downstroke comes out of the 280 ms release budget.
                let elapsed = now.duration_since(start);
                if elapsed < remaining {
                    from.toward(Frame::HELD, elapsed, remaining)
                } else if elapsed < remaining + PEAK {
                    Frame::HELD.toward(Frame::PEAK, elapsed - remaining, PEAK)
                } else {
                    Frame::PEAK.toward(
                        Frame::REST,
                        elapsed - remaining - PEAK,
                        RELEASE - remaining - PEAK,
                    )
                }
            }
        }
    }
}

fn scaled_bounds(bounds: Bounds<Pixels>, center: Point<Pixels>, scale: f32) -> Bounds<Pixels> {
    if scale == 1.0 {
        return bounds;
    }
    Bounds::new(
        center + (bounds.origin - center) * scale,
        gpui::size(bounds.size.width * scale, bounds.size.height * scale),
    )
}

/// Finish a button after attaching its styles, children and click handlers.
/// Use a stable `.id(...)` for buttons constructed in a loop.
pub trait PressExt: IntoElement + Sized {
    /// Add left-button feedback without taking over click or hover handling.
    #[track_caller]
    fn press_feedback(self) -> impl IntoElement {
        press_feedback(self)
    }
}

impl PressExt for Stateful<Div> {}
impl PressExt for Div {}

/// Paint the button face about its center, retaining its original layout and hit area.
/// Attach before type erasure. Anonymous elements use the call site as their ID.
/// GPUI does not propagate paint bounds to already laid-out descendants; use the
/// control constructors for coordinated scaling of text and glyphs.
#[track_caller]
pub fn press_feedback(child: impl IntoElement) -> impl IntoElement {
    Pressed::new(child.into_element(), Metrics::default(), None)
}

struct Pressed<E> {
    child: E,
    id: ElementId,
    metrics: Metrics,
    parts: Option<PressParts>,
}

impl<E: Element> Pressed<E> {
    #[track_caller]
    fn new(child: E, metrics: Metrics, parts: Option<PressParts>) -> Self {
        let id = child
            .id()
            .unwrap_or_else(|| ElementId::CodeLocation(*Location::caller()));
        Self {
            child,
            id,
            metrics,
            parts,
        }
    }
}

fn listen(window: &mut Window, hitbox: &Hitbox, state: Rc<Cell<Press>>, reduced: bool) {
    let view = window.current_view();
    let hit = hitbox.id;
    let down = state.clone();
    window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
        if phase == DispatchPhase::Bubble
            && event.button == MouseButton::Left
            && hit.is_hovered(window)
        {
            let mut press = down.get();
            if press.down(Instant::now(), reduced || cx.reduce_motion()) {
                down.set(press);
                cx.notify(view);
            }
        }
    });
    // Capture on the window, not the button: release can be outside, and the
    // click handler may stop bubbling or replace the entire control.
    let release = move |cx: &mut App| {
        let mut press = state.get();
        if matches!(press, Press::Down { .. } | Press::Held)
            && press.up(Instant::now(), reduced || cx.reduce_motion())
        {
            state.set(press);
            cx.notify(view);
        }
    };
    let recover = release.clone();
    window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
        if phase == DispatchPhase::Capture && event.pressed_button.is_none() {
            recover(cx);
        }
    });
    window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
        if phase == DispatchPhase::Capture && event.button == MouseButton::Left {
            release(cx);
        }
    });
}

impl<E: Element> Element for Pressed<E> {
    type RequestLayoutState = E::RequestLayoutState;
    type PrepaintState = (E::PrepaintState, Hitbox);

    fn id(&self) -> Option<ElementId> {
        Some(self.id.clone())
    }
    fn source_location(&self) -> Option<&'static Location<'static>> {
        self.child.source_location()
    }
    fn a11y_role(&self) -> Option<gpui::Role> {
        self.child.a11y_role()
    }
    fn write_a11y_info(&self, node: &mut gpui::accesskit::Node) {
        self.child.write_a11y_info(node);
    }
    fn a11y_synthetic_children(
        &mut self,
        state: &mut Self::PrepaintState,
        builder: &mut gpui::A11ySubtreeBuilder,
    ) {
        self.child.a11y_synthetic_children(&mut state.0, builder);
    }

    fn request_layout(
        &mut self,
        id: Option<&GlobalElementId>,
        inspector: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        self.child.request_layout(id, inspector, window, cx)
    }

    fn prepaint(
        &mut self,
        id: Option<&GlobalElementId>,
        inspector: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        layout: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        let child = self
            .child
            .prepaint(id, inspector, bounds, layout, window, cx);
        let hit = (&child as &dyn Any)
            .downcast_ref::<Option<Hitbox>>()
            .and_then(Clone::clone)
            .unwrap_or_else(|| window.insert_hitbox(bounds, HitboxBehavior::Normal));
        (child, hit)
    }

    fn paint(
        &mut self,
        id: Option<&GlobalElementId>,
        inspector: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        layout: &mut Self::RequestLayoutState,
        (child, hit): &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        if crate::motion::instant_buttons() {
            self.child
                .paint(id, inspector, bounds, layout, child, window, cx);
            return;
        }
        let state = window.with_element_state(
            id.expect("press always supplies an ID"),
            |state: Option<Rc<Cell<Press>>>, _| {
                let state = state.unwrap_or_default();
                (state.clone(), state)
            },
        );
        let reduced = self.metrics.reduced_motion
            || cx.reduce_motion()
            || crate::motion::instant_buttons();
        let frame = state.get().sample(Instant::now(), reduced);
        if frame.moving {
            window.request_animation_frame();
        } else {
            state.set(if frame.depth > 0.0 {
                Press::Held
            } else {
                Press::Rest
            });
        }
        listen(window, hit, state, reduced);
        if let Some(parts) = &self.parts {
            parts.0.set((bounds.center(), frame.scale));
        }
        let face = scaled_bounds(bounds, bounds.center(), frame.scale);
        self.child
            .paint(id, inspector, face, layout, child, window, cx);
        if frame.depth > 0.0 {
            let element = &mut self.child as &mut dyn Any;
            let radii = if let Some(div) = element.downcast_mut::<Stateful<Div>>() {
                div.style().corner_radii.clone()
            } else if let Some(div) = element.downcast_mut::<Div>() {
                div.style().corner_radii.clone()
            } else {
                Default::default()
            };
            let mut corners = Corners::default();
            corners.refine(&radii);
            let corners = corners
                .to_pixels(window.rem_size())
                .clamp_radii_for_quad_size(face.size);
            let unit = px(self.metrics.s(frame.scale));
            // A soft upper occlusion, tight contact edge and reflected lower rim.
            let shadow = |y: f32, blur: f32, color| {
                BoxShadow::new(
                    px(0.),
                    unit * y,
                    gpui::Hsla::from(rgba(color)).opacity(frame.depth),
                )
                .blur_radius(unit * blur)
                .inset()
            };
            let dark = cx.try_global::<PressTheme>().is_some_and(|theme| theme.0);
            window.paint_inset_shadows(
                face,
                corners,
                &[
                    shadow(2.5, 5.0, if dark { 0x02051077 } else { 0x060b1c47 }),
                    shadow(1.0, 1.5, if dark { 0x02071948 } else { 0x02071924 }),
                    shadow(-1.0, 1.0, if dark { 0xffffff27 } else { 0xffffff55 }),
                ],
            );
        }
    }
}

// GPUI stores each child's paint bounds separately during prepaint. Share one
// transform per button for its visual leaves, not a window-wide scale override.
#[derive(Clone)]
pub struct PressParts(Rc<Cell<(Point<Pixels>, f32)>>);

impl Default for PressParts {
    fn default() -> Self {
        Self(Rc::new(Cell::new((Point::default(), 1.0))))
    }
}

impl PressParts {
    pub fn button(self, child: Stateful<Div>, metrics: Metrics) -> impl IntoElement {
        Pressed::new(child, metrics, Some(self))
    }

    pub fn part<E: IntoElement>(&self, child: E) -> impl IntoElement + use<E> {
        Part {
            child: child.into_element(),
            parts: self.clone(),
        }
    }

    pub(super) fn glyph(&self, mut glyph: AnyElement) -> AnyElement {
        if let Some(svg) = glyph.downcast_mut::<Svg>() {
            return self
                .part(std::mem::replace(svg, gpui::svg()))
                .into_any_element();
        }
        glyph
    }
}

struct Part<E> {
    child: E,
    parts: PressParts,
}

impl<E: Element> Element for Part<E> {
    type RequestLayoutState = E::RequestLayoutState;
    type PrepaintState = E::PrepaintState;
    fn id(&self) -> Option<ElementId> {
        self.child.id()
    }
    fn source_location(&self) -> Option<&'static Location<'static>> {
        self.child.source_location()
    }
    fn request_layout(
        &mut self,
        id: Option<&GlobalElementId>,
        inspector: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        self.child.request_layout(id, inspector, window, cx)
    }
    fn prepaint(
        &mut self,
        id: Option<&GlobalElementId>,
        inspector: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        layout: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        self.child
            .prepaint(id, inspector, bounds, layout, window, cx)
    }
    fn paint(
        &mut self,
        id: Option<&GlobalElementId>,
        inspector: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        layout: &mut Self::RequestLayoutState,
        prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let (center, scale) = self.parts.0.get();
        let bounds = scaled_bounds(bounds, center, scale);
        // SharedString paints from a cached TextLayout, ignoring paint bounds.
        // Re-shape only moving single-line labels, never the layout text itself.
        if scale != 1.0
            && let Some(label) = (&self.child as &dyn Any).downcast_ref::<SharedString>()
            && !label.contains('\n')
        {
            let style = window.text_style();
            let font_size = style.font_size.to_pixels(window.rem_size()) * scale;
            let line = window.text_system().shape_line(
                label.clone(),
                font_size,
                &[style.to_run(label.len())],
                None,
            );
            if line
                .paint(
                    bounds.origin,
                    bounds.size.height,
                    TextAlign::Center,
                    Some(bounds.size.width),
                    window,
                    cx,
                )
                .is_ok()
            {
                return;
            }
        }
        self.child
            .paint(id, inspector, bounds, layout, prepaint, window, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{div, point, px, size};
    use std::time::{Duration, Instant};

    #[test]
    fn press_reaches_depth_holds_without_frames_and_settles_after_one_peak() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let mut press = Press::default();
        assert!(!press.sample(start, false).moving);
        assert!(press.down(start, false));
        let mid = press.sample(at(40), false);
        assert!(mid.moving && mid.scale > 0.96 && mid.scale < 1.0);
        assert!(mid.depth > 0.0 && mid.depth < 1.0);
        let held = press.sample(at(80), false);
        assert_eq!((held.scale, held.depth, held.moving), (0.96, 1.0, false));
        assert_eq!(press.sample(at(1000), false), held);
        assert!(press.up(at(1000), false));
        let peak = press.sample(at(1100), false);
        assert_eq!((peak.scale, peak.depth), (1.018, 0.0));
        assert!(press.sample(at(1279), false).moving);
        let rest = press.sample(at(1280), false);
        assert_eq!((rest.scale, rest.depth, rest.moving), (1.0, 0.0, false));
    }

    #[test]
    fn press_tap_between_frames_is_visible_and_repress_is_continuous() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let mut press = Press::default();
        press.down(start, false);
        press.up(start, false);
        assert!(press.sample(at(32), false).scale < 1.0);
        assert!(press.sample(at(32), false).depth > 0.0);
        assert_eq!(press.sample(at(280), false).scale, 1.0);
        assert!(!press.sample(at(280), false).moving);
        let before = press.sample(at(140), false);
        assert!(before.scale > 1.0);
        assert!(press.down(at(140), false));
        assert_eq!(press.sample(at(140), false), before);
        assert_eq!(press.sample(at(220), false).scale, 0.96);
    }

    #[test]
    fn press_reduced_motion_has_static_depth_and_ignores_stray_releases() {
        let now = Instant::now();
        let mut press = Press::default();
        assert!(!press.up(now, true));
        assert!(press.down(now, true));
        let held = press.sample(now, true);
        assert_eq!((held.scale, held.depth, held.moving), (1.0, 1.0, false));
        assert!(press.up(now, true));
        assert!(!press.up(now, true));
        assert_eq!(press.sample(now, false), Frame::REST);
    }

    #[test]
    fn press_paint_scales_face_and_off_center_content_about_same_point() {
        let face = Bounds::new(point(px(20.), px(30.)), size(px(100.), px(50.)));
        let icon = Bounds::new(point(px(35.), px(45.)), size(px(20.), px(20.)));
        let scaled = scaled_bounds(face, face.center(), 0.96);
        assert_eq!(scaled.center(), face.center());
        assert_eq!(scaled.size, size(px(96.), px(48.)));
        let glyph = scaled_bounds(icon, face.center(), 0.96);
        assert_eq!(glyph.center(), point(px(46.), px(55.)));
        assert_eq!(scaled_bounds(face, face.center(), 1.0), face);
    }

    #[cfg(target_os = "windows")]
    #[test]
    #[ignore = "requires a Windows desktop and GPU; window stays hidden"]
    fn press_hidden_window_releases_outside_and_preserves_edge_click() {
        use gpui::{Application, Context, PlatformInput, Render, WindowOptions};

        #[derive(Default)]
        struct Probe {
            parts: PressParts,
            clicks: Rc<Cell<usize>>,
        }
        impl Render for Probe {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                let clicks = self.clicks.clone();
                let face = div()
                    .id("button")
                    .w(px(100.))
                    .h(px(40.))
                    .rounded_full()
                    .child(self.parts.part(SharedString::from("Test")))
                    .on_click(move |_, _, _| clicks.set(clicks.get() + 1));
                div().child(self.parts.clone().button(face, Metrics::default()))
            }
        }
        let result = Rc::new(Cell::new(None));
        let output = result.clone();
        Application::new_inaccessible(gpui_platform::current_platform(false)).run(move |cx| {
            let handle = cx
                .open_window(
                    WindowOptions {
                        show: false,
                        focus: false,
                        ..Default::default()
                    },
                    |window, cx| {
                        window.resize(size(px(200.), px(120.)));
                        cx.new(|_| Probe::default())
                    },
                )
                .expect("open hidden button window");
            let executor = cx.background_executor().clone();
            cx.spawn(async move |cx| {
                let down = || {
                    PlatformInput::MouseDown(MouseDownEvent {
                        button: MouseButton::Left,
                        position: point(px(1.), px(20.)),
                        modifiers: Default::default(),
                        click_count: 1,
                        first_mouse: false,
                    })
                };
                let up = |x| {
                    PlatformInput::MouseUp(MouseUpEvent {
                        button: MouseButton::Left,
                        position: point(px(x), px(20.)),
                        modifiers: Default::default(),
                        click_count: 1,
                    })
                };
                let mut frames = Vec::new();
                for (delay, event) in [
                    (0, Some(down())),
                    (100, Some(up(150.))),
                    (310, Some(down())),
                    (100, Some(up(1.))),
                    (0, None),
                ] {
                    executor.timer(Duration::from_millis(delay)).await;
                    cx.update(|cx| {
                        cx.update_window(handle.into(), |_, window, cx| {
                            window.draw(cx).clear(cx);
                            if let Some(event) = event {
                                window.dispatch_event(event, cx);
                            }
                        })
                        .expect("draw and dispatch to button");
                        frames.push(
                            handle
                                .update(cx, |probe, _, _| {
                                    (probe.parts.0.get().1, probe.clicks.get())
                                })
                                .expect("read button"),
                        );
                    });
                }
                output.set(Some((frames[1], frames[2], frames[3])));
                cx.update(|cx| cx.quit());
            })
            .detach();
        });
        assert_eq!(result.get(), Some(((0.96, 0), (1.0, 0), (0.96, 1))));
    }

    #[test]
    fn press_api_accepts_buttons_and_plain_divs() {
        use crate::primitives::{PressExt, press_feedback};
        fn accepts(_: impl gpui::IntoElement) {}
        accepts(
            div()
                .id("press-test")
                .on_click(|_, _, _| {})
                .press_feedback(),
        );
        accepts(div().press_feedback());
        accepts(press_feedback(div().id("other")));
    }
}
