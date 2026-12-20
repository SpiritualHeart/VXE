//! Drives ordinary fades and clips settled panels without resizing their canvases.

use std::time::{Duration, Instant};

use gpui::{App, Entity};
use vxe_core::surface::SurfaceId;

use crate::state::AppState;

/// Release the first painted frame without restarting a superseded transition.
pub(crate) fn release_prepared_enter(
    cx: &mut App,
    state: &Entity<AppState>,
    id: SurfaceId,
    generation: Option<u64>,
) {
    if cx.reduce_motion() {
        cancel_prepared_enter(cx, state, id, generation);
        return;
    }
    let Some(generation) = generation else { return };
    let started = state.update(cx, |app, cx| {
        let started = app.activate_prepared_enter(id, generation);
        if started {
            cx.notify();
        }
        started
    });
    if started {
        start_ticker(cx, state);
    }
}

/// Discard only the motion prepared by this cold open.
pub(crate) fn cancel_prepared_enter(
    cx: &mut App,
    state: &Entity<AppState>,
    id: SurfaceId,
    generation: Option<u64>,
) {
    let Some(generation) = generation else { return };
    state.update(cx, |app, cx| {
        if app.is_current_motion(id, generation) {
            app.clear_window_motion(id);
            cx.notify();
        }
    });
}

#[derive(Default)]
pub struct PopupBlur(Option<Instant>);

impl PopupBlur {
    pub fn update(&mut self, now: Instant, focused: Option<bool>) -> bool {
        if focused != Some(false) {
            self.0 = None;
            return false;
        }
        now.saturating_duration_since(*self.0.get_or_insert(now)) >= Duration::from_millis(180)
    }
}

#[derive(Default)]
pub struct TooltipDwell(Option<Instant>);

#[derive(Debug, PartialEq, Eq)]
pub enum HoverAction {
    Keep,
    Show,
    Hide,
}

impl TooltipDwell {
    pub fn update(
        &mut self,
        now: Instant,
        delay: Duration,
        eligible: bool,
        open: bool,
        leaving: bool,
    ) -> HoverAction {
        if !eligible {
            self.0 = None;
            return if open && !leaving {
                HoverAction::Hide
            } else {
                HoverAction::Keep
            };
        }
        let elapsed = now.saturating_duration_since(*self.0.get_or_insert(now));
        if (!open || leaving) && elapsed >= delay {
            HoverAction::Show
        } else {
            HoverAction::Keep
        }
    }
}

pub fn start_ticker(cx: &mut App, state: &Entity<AppState>) {
    let started = state.update(cx, |app, cx| {
        if app.motion_ticker || !app.window_motion_active() {
            return false;
        }
        app.motion_ticker = true;
        cx.notify();
        true
    });
    if !started {
        return;
    }
    let state = state.clone();
    cx.spawn(async move |cx| {
        loop {
            cx.background_executor()
                .timer(Duration::from_millis(16))
                .await;
            let active = cx.update(|cx| {
                let (frames, active) = state.update(cx, |app, _| {
                    let frames = app.window_motion.clone();
                    app.motion_ticker = app.prune_window_motion();
                    (frames, app.motion_ticker)
                });
                for (id, motion) in frames {
                    let Some(handle) = motion.window else {
                        continue;
                    };
                    if motion.started.is_none() {
                        continue;
                    }
                    if let Some(flight) = motion.flight {
                        use crate::state::WindowMotionKind::{Enter, Settled};
                        if motion.kind != Enter
                            || !state.read(cx).window_motion.get(&id).is_some_and(|m| {
                                m.kind == Settled && m.generation == motion.generation
                            })
                        {
                            continue;
                        }
                        let state_for_frame = state.clone();
                        let _ = handle.update(cx, |_, window, _cx| {
                            // Collapse inside the frame callback so the resized
                            // swapchain is redrawn and presented in the same
                            // frame request (no blank frame at settle).
                            window.on_next_frame(move |window, cx| {
                                let settled = state_for_frame
                                    .read(cx)
                                    .window_motion
                                    .get(&id)
                                    .is_some_and(|m| {
                                        m.kind == crate::state::WindowMotionKind::Settled
                                            && m.generation == motion.generation
                                            && m.flight.is_some()
                                    });
                                if !settled {
                                    return;
                                }
                                let surface = vxe_win::hwnd::Surface::from_raw(flight.hwnd);
                                let panel = flight.panel.map(|v| v as i32);
                                let inset = surface.frame_inset().unwrap_or((0, 0));
                                let target = [
                                    panel[0],
                                    panel[1],
                                    panel[2] + inset.0,
                                    panel[3] + inset.1,
                                ];
                                // When the panel sits away from the canvas origin
                                // (side panels), cover the move/resize with a frozen
                                // snapshot so the cleared swapchain never shows.
                                let cover = surface.outer_rect().and_then(|rect| {
                                    (rect.left != target[0] || rect.top != target[1])
                                        .then(|| {
                                            vxe_win::hwnd::SnapshotCover::capture_and_show(
                                                target,
                                            )
                                        })
                                        .flatten()
                                });
                                // Enter settled: collapse the HWND from the union
                                // canvas onto the final panel so client size, native
                                // border hit-testing and resize saving all match the
                                // visible panel from here on. When the panel is away
                                // from the canvas origin (side panels), hide the
                                // window region across the move/resize and cover it
                                // with a frozen screen snapshot; the next frame
                                // restores the region once the new frame is presented.
                                if cover.is_some() {
                                    surface.hide_shape();
                                }
                                flight.set_bounds(panel, window, cx);
                                if cover.is_none() {
                                    surface.clear_shape();
                                }
                                surface.thumbnail_clip([0, 0, panel[2], panel[3]]);
                                state_for_frame.update(cx, |app, _| {
                                    if let Some(entry) = app.window_motion.get_mut(&id)
                                        && entry.generation == motion.generation
                                    {
                                        entry.flight = None;
                                    }
                                });
                                if let Some(cover) = cover {
                                    let hwnd = flight.hwnd;
                                    window.on_next_frame(move |_, _| {
                                        drop(cover);
                                        vxe_win::hwnd::Surface::from_raw(hwnd).clear_shape();
                                    });
                                }
                                window.refresh();
                            });
                            window.refresh();
                        });
                    } else {
                        let _ = handle.update(cx, |_, window, _| window.refresh());
                    }
                }
                active
            });
            if !active {
                break;
            }
        }
    })
    .detach();
}

#[cfg(test)]
mod dwell_tests {
    use super::*;
    use std::time::Instant;

    #[test]
    fn popup_does_not_expire_while_focused_and_refocus_cancels_blur() {
        let t = Instant::now();
        let mut blur = PopupBlur::default();
        assert!(!blur.update(t, Some(true)));
        assert!(!blur.update(t + Duration::from_secs(90), Some(true)));
        assert!(!blur.update(t, Some(false)));
        assert!(!blur.update(t + Duration::from_millis(179), Some(false)));
        assert!(!blur.update(t + Duration::from_millis(180), Some(true)));
        assert!(!blur.update(t + Duration::from_millis(190), Some(false)));
        assert!(blur.update(t + Duration::from_millis(370), Some(false)));
    }

    #[test]
    fn held_popup_clears_pending_blur() {
        let t = Instant::now();
        let mut blur = PopupBlur::default();
        assert!(!blur.update(t, Some(false)));
        assert!(!blur.update(t + Duration::from_secs(1), None));
        assert!(!blur.update(t + Duration::from_secs(2), Some(false)));
    }

    #[test]
    fn tooltip_dwell_resets_when_blocked_and_can_cancel_leave() {
        let t = Instant::now();
        let mut hover = TooltipDwell::default();
        let delay = Duration::from_millis(300);
        assert_eq!(
            hover.update(t, delay, true, false, false),
            HoverAction::Keep
        );
        assert_eq!(
            hover.update(t + delay, delay, false, false, false),
            HoverAction::Keep
        );
        assert_eq!(
            hover.update(t + delay, delay, true, false, false),
            HoverAction::Keep
        );
        assert_eq!(
            hover.update(t + delay * 2, delay, true, false, false),
            HoverAction::Show
        );
        assert_eq!(
            hover.update(t + delay * 2, delay, false, true, false),
            HoverAction::Hide
        );
        assert_eq!(
            hover.update(
                t + delay * 2 + Duration::from_millis(40),
                delay,
                true,
                true,
                true
            ),
            HoverAction::Keep
        );
        assert_eq!(
            hover.update(
                t + delay * 2 + Duration::from_millis(40),
                Duration::ZERO,
                true,
                true,
                true
            ),
            HoverAction::Show
        );
    }
}
