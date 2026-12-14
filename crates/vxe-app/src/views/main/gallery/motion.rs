pub(super) fn slots(n: usize) -> usize {
    match n {
        0 => 0,
        _ if n.is_multiple_of(2) => 2,
        _ => 1,
    }
}

const GAP: f32 = 174.;
const SCALE: f32 = 1.05 * 0.76 * 1.12;
const FOCUS: f32 = 1.45;
const ANGLE: f32 = 20.;

pub(super) fn ease(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * t * (t * (6. * t - 15.) + 10.)
}

#[derive(Clone, Copy)]
pub(super) struct Pose {
    pub index: usize,
    pub x: f32,
    pub y: f32,
    pub angle: f32,
    pub scale: f32,
    pub alpha: f32,
    /// Design pixels: negative shifts only the chip, positive only the link.
    pub inset: f32,
    pub distance: f32,
}

impl Pose {
    pub fn contains(self, x: f32, y: f32) -> bool {
        let (s, c) = self.angle.to_radians().sin_cos();
        let dx = x - self.x;
        let dy = y - self.y;
        self.alpha >= 0.15
            && (c * dx + s * dy).abs() <= 81. * self.scale
            && (c * dy - s * dx).abs() <= 121.5 * self.scale
    }
}

pub(super) fn frame(n: usize, pos: f32, speed: f32) -> Vec<Pose> {
    let paired = slots(n) == 2;
    let offset = if paired { 0.5 } else { 0. };
    let half_pair = (162. * SCALE * FOCUS + GAP * 0.09) / 2.;
    let wrap = n as f32 / 2.;
    let step = GAP * (1. - 0.045 * (speed.abs() / 3.).min(1.));
    let r = ANGLE.to_radians();
    let mut cards = Vec::with_capacity(n.min(6));
    for index in 0..n {
        let mut d = (index as f32 - pos - offset).rem_euclid(n as f32);
        if d > wrap {
            d -= n as f32;
        }
        let distance = d.abs();
        if distance >= 3. {
            continue;
        }
        let arc = (distance - offset).max(0.);
        let (sin, cos) = (arc * r).sin_cos();
        let focus = (-2.55 * arc * arc).exp();
        let center = if paired {
            half_pair * (distance * 2.).min(1.)
        } else {
            0.
        };
        let outer = if paired { ease(arc - 1.) } else { 0. };
        let mut alpha = (0.91 + 0.09 * focus) * (1. - ease((distance - 2.5) * 2.));
        if (3..6).contains(&n) {
            alpha *= ease((wrap - distance) / 0.34);
        }
        cards.push(Pose {
            index,
            distance,
            x: d.signum() * (center + step * sin / r * (1. - 0.22 * outer) + 22. * ease(arc)),
            y: (243. * SCALE * FOCUS / 2. + 8.).max(141.)
                + step * (1. - cos) / r
                + 24. * (1. - focus),
            angle: d.signum() * arc * ANGLE * (1. - 0.86 * focus) - speed.clamp(-3., 3.) * 2.25,
            scale: SCALE * (1. + (FOCUS - 1.) * focus) * (1. - 0.21 * outer),
            alpha: alpha.clamp(0., 1.),
            inset: d.signum() * 13. * ease(1. - (arc - 1.).abs()),
        });
    }
    cards.sort_by(|a, b| b.distance.total_cmp(&a.distance));
    cards
}

// Match the active dot and readout even at a negative half-slot.
fn nearest(pos: f32) -> f32 {
    (pos + 0.5).floor()
}

fn focused_at(pos: f32, index: usize, n: usize) -> bool {
    n > 0 && (index as isize - nearest(pos) as isize).rem_euclid(n as isize) < slots(n) as isize
}

struct Tween {
    from: f32,
    initial_speed: f32,
    target: f32,
    start: f64,
    duration: f32,
}
struct Drag {
    start: f32,
    base: f32,
    initial_speed: f32,
    max_dx: f32,
    card: Option<usize>,
}

#[derive(Default)]
pub(super) struct Motion {
    pub pos: f32,
    pub speed: f32,
    pub paused: bool,
    tween: Option<Tween>,
    drag: Option<Drag>,
}

impl Motion {
    pub fn can_play(&self, n: usize) -> bool {
        n >= 4 && !self.paused && !self.moving() && !self.dragging()
    }
    pub fn focused(&self, index: usize, n: usize) -> bool {
        focused_at(self.pos, index, n)
    }
    pub fn moving(&self) -> bool {
        self.tween.is_some()
    }
    pub fn dragging(&self) -> bool {
        self.drag.is_some()
    }
    pub fn settle(&mut self, n: usize) {
        let target = self.tween.take().map_or(nearest(self.pos), |t| t.target);
        self.pos = target.rem_euclid(n.max(1) as f32);
        self.speed = 0.;
        self.drag = None;
    }
    fn go(&mut self, target: f32, now: f64) {
        let delta = target - self.pos;
        self.tween = (delta != 0. || self.speed != 0.).then_some(Tween {
            from: self.pos,
            initial_speed: self.speed,
            target,
            start: now,
            duration: 760. * delta.abs().sqrt().max(0.42),
        });
    }
    pub fn step(&mut self, n: usize, dir: i32, now: f64) {
        if !self.dragging() && n > slots(n) {
            let base = self.tween.as_ref().map_or(nearest(self.pos), |t| t.target);
            self.go(base + dir as f32, now);
        }
    }
    pub fn select(&mut self, index: usize, n: usize, now: f64) {
        if n <= slots(n) {
            return;
        }
        let span = (slots(n) - 1) as f32;
        let center = self.pos + span / 2.;
        let mut d = (index as f32 - center).rem_euclid(n as f32);
        if d > n as f32 / 2. {
            d -= n as f32;
        }
        self.go((center + d).round() - if d > 0. { span } else { 0. }, now);
    }
    pub fn tick(&mut self, n: usize, now: f64) {
        let Some(tween) = &self.tween else { return };
        let t = ((now - tween.start) as f32 / tween.duration).clamp(0., 1.);
        if t >= 1. {
            self.settle(n);
            return;
        }
        let delta = tween.target - tween.from;
        self.pos = tween.from + delta * ease(t);
        // Normalized smootherstep derivative peaks at t=0.5. Blend into that
        // peak instead of adding the interrupted tilt on top of the new one.
        let weight = (4. * t * (1. - t)).powi(2);
        let peak = 1875. * delta / tween.duration;
        let inherited = if t < 0.5 { tween.initial_speed } else { 0. };
        self.speed = inherited * (1. - weight) + peak * weight;
    }
    pub fn press(&mut self, x: f32, card: Option<usize>) {
        self.tween = None;
        self.drag = Some(Drag {
            start: x,
            base: self.pos,
            initial_speed: self.speed,
            max_dx: 0.,
            card,
        });
    }
    pub fn drag(&mut self, x: f32) {
        let Some(d) = &mut self.drag else { return };
        let dx = x - d.start;
        self.pos = d.base - dx / GAP;
        // Reversing the pointer must not bring back the interrupted tilt.
        d.max_dx = d.max_dx.max(dx.abs());
        self.speed = d.initial_speed * (1. - ease(d.max_dx / GAP));
    }
    pub fn release(&mut self, n: usize, now: f64) {
        let Some(d) = self.drag.take() else { return };
        if d.max_dx < 5.
            && let Some(i) = d.card
        {
            if n >= 4 && focused_at(d.base, i, n) {
                self.paused = !self.paused;
                self.go(nearest(d.base), now);
            } else {
                self.select(i, n, now);
            }
        } else {
            self.go(nearest(self.pos), now);
        }
    }
}

#[cfg(test)]
mod layout_tests {
    use super::*;
    #[test]
    fn six_cards_wrap_without_reversing_the_center_pair() {
        let cards = frame(6, 5., 0.);
        assert_eq!(cards.len(), 6);
        let left = cards.iter().find(|p| p.index == 5).unwrap();
        let right = cards.iter().find(|p| p.index == 0).unwrap();
        assert!((left.x + 112.80).abs() < 0.1);
        assert_eq!(right.x, -left.x);
        assert_eq!(left.angle, 0.);
        assert_eq!(left.scale, right.scale);
        assert!(left.contains(-110., 140.));
        assert!(!left.contains(0., 140.));
    }

    #[test]
    fn enlarged_focus_keeps_the_top_inset_and_clears_the_ring() {
        for n in 1..=12 {
            let cards = frame(n, 0., 0.);
            for pose in cards.iter().rev().take(slots(n)) {
                let height = 243. * pose.scale;
                assert!((height - 314.92).abs() < 0.1);
                assert!((pose.y - height / 2. - 8.).abs() < 0.01);
                assert!(pose.y + height / 2. < 354.);
            }
        }
    }
    #[test]
    fn moving_deck_keeps_at_most_six_and_focus_on_top() {
        assert!(frame(0, 0., 0.).is_empty());
        for n in 1..=12 {
            for position in [-2.25, 0., 1.35, 4.9] {
                let cards = frame(n, position, 1.);
                assert!(cards.len() <= 6);
                assert!(cards.last().unwrap().scale > 1.);
            }
        }
    }

    #[test]
    fn inset_tracks_the_arc_continuously_on_both_sides() {
        for (n, offset) in [(7, 0.), (8, 0.5)] {
            for sign in [-1., 1.] {
                for (arc, pixels) in [
                    (0., 0.),
                    (0.25, 1.3457031),
                    (0.5, 6.5),
                    (1., 13.),
                    (1.5, 6.5),
                    (1.75, 1.3457031),
                    (2., 0.),
                    (2.25, 0.),
                ] {
                    let pos = -offset - sign * (arc + offset);
                    let p = frame(n, pos, 0.)
                        .into_iter()
                        .find(|p| p.index == 0)
                        .unwrap();
                    let inset = p.inset;
                    assert!(
                        (inset - sign * pixels).abs() < 0.0001,
                        "n={n}, arc={arc}, inset={inset}"
                    );
                }
            }
        }
    }

    #[test]
    fn tiny_click_motion_does_not_change_which_card_was_focused_on_press() {
        let mut m = Motion::default();
        m.step(6, 1, 0.);
        m.tick(6, 380.);
        m.press(100., Some(2));
        m.drag(101.);
        m.release(6, 400.);
        assert!(m.paused);
        m.tick(6, 1200.);
        assert_eq!(m.pos, 1.);
    }

    #[test]
    fn grabbing_and_releasing_a_playing_deck_preserves_the_rendered_pose() {
        for n in [5, 6] {
            let mut m = Motion::default();
            m.step(n, 1, 0.);
            m.tick(n, 380.);
            let pose = |m: &Motion| {
                let p = frame(n, m.pos, m.speed)
                    .into_iter()
                    .find(|p| p.index == 2)
                    .unwrap();
                (p.angle, p.x, p.y)
            };
            let before = pose(&m);
            m.press(100., None);
            m.tick(n, 500.);
            assert_eq!(pose(&m), before);
            m.drag(99.);
            let held = pose(&m);
            m.release(n, 600.);
            assert_eq!(pose(&m), held);
            m.tick(n, 600.);
            assert_eq!(pose(&m), held);
            m.tick(n, 1400.);
            assert_eq!((m.pos, m.speed), (1., 0.));
            assert!(m.can_play(n));
        }
    }

    #[test]
    fn drag_tracks_every_pixel_but_only_crossing_five_pixels_cancels_click() {
        let mut m = Motion::default();
        m.press(100., Some(0));
        for dx in [1., 4., 5., 6., -2.] {
            m.drag(100. + dx);
            assert!((m.pos * GAP + dx).abs() < 0.001, "dx={dx}, pos={}", m.pos);
        }
        let held = m.pos;
        m.release(6, 0.);
        m.tick(6, 0.);
        assert_eq!(m.pos, held);
        assert!(!m.paused);
        m.tick(6, 400.);
        assert_eq!(m.pos, 0.);
        m.press(100., Some(0));
        m.drag(104.);
        m.release(6, 500.);
        assert!(m.paused);
        m.tick(6, 900.);
        assert_eq!(m.pos, 0.);
    }

    #[test]
    fn landing_exactly_on_a_slot_still_relaxes_the_interrupted_tilt() {
        let mut m = Motion::default();
        m.step(6, 1, 0.);
        m.tick(6, 380.);
        let speed = m.speed;
        m.press(0., None);
        m.drag(-GAP / 2.);
        assert_eq!(m.pos, 1.);
        assert!(m.speed > 0. && m.speed < speed);
        let held = m.speed;
        m.release(6, 400.);
        m.tick(6, 400.);
        assert_eq!(m.speed, held);
        m.tick(6, 500.);
        assert_eq!(m.pos, 1.);
        assert!(m.speed > 0. && m.speed < held);
        m.tick(6, 800.);
        assert_eq!((m.pos, m.speed), (1., 0.));
        assert!(m.can_play(6));
    }

    #[test]
    fn continuing_toward_the_same_slot_does_not_pulse_the_tilt() {
        let mut m = Motion::default();
        m.step(5, 1, 0.);
        m.tick(5, 380.);
        m.press(100., None);
        m.drag(99.);
        m.release(5, 400.);
        for frame in 1..=35 {
            let previous = m.speed;
            m.tick(5, 400. + frame as f64 * 16.);
            assert!(
                m.speed <= previous,
                "frame={frame}: {previous} -> {}",
                m.speed
            );
        }
    }

    #[test]
    fn reversing_a_step_keeps_tilt_until_the_new_tween_takes_over() {
        let mut m = Motion::default();
        m.step(5, 1, 0.);
        m.tick(5, 380.);
        let speed = m.speed;
        assert!(speed > 2.);
        m.step(5, -1, 380.);
        m.tick(5, 380.);
        assert_eq!(m.speed, speed);
        m.tick(5, 400.);
        assert!((m.speed - speed).abs() < 0.1);
        m.tick(5, 1000.);
        assert_eq!((m.pos, m.speed), (0., 0.));
    }

    #[test]
    fn release_at_negative_half_keeps_the_displayed_focus() {
        let mut m = Motion::default();
        m.press(0., None);
        m.drag(GAP / 2.);
        assert!(m.focused(0, 3));
        m.release(3, 0.);
        m.tick(3, 800.);
        assert_eq!(m.pos, 0.);
        assert!(!m.can_play(3));
    }

    #[test]
    fn nearly_exact_drag_lands_on_the_slot_instead_of_leaving_a_residue() {
        let mut m = Motion::default();
        m.press(0., None);
        m.drag(-GAP + 0.01);
        m.release(5, 0.);
        m.tick(5, 800.);
        assert_eq!(m.pos, 1.);
    }

    #[test]
    fn focus_click_toggles_both_cards_even_across_wrap() {
        let mut m = Motion {
            pos: 3.,
            ..Default::default()
        };
        m.press(120., Some(0));
        m.release(4, 0.);
        assert!(!m.can_play(4));
        assert!(!m.moving());
        m.press(120., Some(3));
        m.release(4, 5.);
        assert!(m.can_play(4));
    }

    #[test]
    fn dragging_and_side_clicks_leave_pause_alone() {
        let mut m = Motion::default();
        assert!(!m.can_play(3));
        assert!(m.can_play(4));
        m.press(120., Some(0));
        m.release(5, 0.);
        m.press(120., Some(1));
        m.release(5, 5.);
        m.tick(5, 800.);
        assert_eq!(m.pos, 1.);
        m.press(140., Some(1));
        m.drag(10.);
        m.release(5, 850.);
        m.tick(5, 2000.);
        assert_eq!(m.pos, 2.);
        assert!(m.paused);
        m.press(120., Some(2));
        m.release(5, 2200.);
        assert!(m.can_play(5));
    }

    #[test]
    fn selection_and_drag_snap_to_nearest_slot() {
        let mut m = Motion::default();
        m.select(5, 6, 0.);
        m.tick(6, 380.);
        assert!((m.pos + 0.5).abs() < 0.001);
        m.tick(6, 760.);
        assert_eq!(m.pos, 5.);
        m.press(200., None);
        m.drag(70.);
        m.release(6, 1000.);
        m.tick(6, 1800.);
        assert_eq!(m.pos, 0.);
        m.step(2, 1, 1800.);
        assert!(!m.moving());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gallery_focus_counts_visible_cards_even_with_cached_readings() {
        let counts: Vec<_> = (0..=12).map(slots).collect();
        assert_eq!(counts, [0, 1, 2, 1, 2, 1, 2, 1, 2, 1, 2, 1, 2]);
    }
}
