//! The living grid's engine: springs, the hole a carry opens, and rest dwell.
//!
//! Cards ease to their slots on critically damped springs; a lifted card
//! leaves a hole among the rest, which steps aside only once the pointer
//! has rested on its new place. The maths lives in `mareader_choreo`.

use std::collections::HashMap;
use std::hash::Hash;

use egui::Vec2;
use mareader_choreo::{Spring as CoreSpring, SpringTuning};

/// The grid's spring: cards settle in about a fifth of a second, critically
/// damped so they never fly past their slot. The maths lives in the engine.
const TUNING: SpringTuning = SpringTuning {
    omega: 30.0,
    near: 0.25,
    slow: 4.0,
    step: 1.0 / 120.0,
};
/// Rests before the hole moves.
pub const HOLE_DWELL: f64 = 0.18;

#[derive(Clone, Copy, Debug)]
struct Spring {
    core: CoreSpring<2>,
    seen: u64,
}

impl Spring {
    /// A spring resting at `pos`, first drawn on `frame`.
    fn at(pos: Vec2, seen: u64) -> Self {
        Spring {
            core: CoreSpring::at([pos.x, pos.y]),
            seen,
        }
    }

    /// Critically damped toward `target`; true while still moving.
    fn step(&mut self, target: Vec2, dt: f32) -> bool {
        self.core.step([target.x, target.y], dt, TUNING)
    }

    /// Where the card is drawn this frame.
    fn pos(&self) -> Vec2 {
        let [x, y] = self.core.pos();
        egui::vec2(x, y)
    }
}

/// Per-item springs easing cards to their slots, kept between frames.
#[derive(Clone, Debug)]
pub struct Springs<K> {
    map: HashMap<K, Spring>,
    /// Layout shape; a change snaps every card.
    shape: u64,
    frame: u64,
    dt: f32,
    animate: bool,
    busy: bool,
}

impl<K> Default for Springs<K> {
    fn default() -> Self {
        Springs {
            map: HashMap::new(),
            shape: 0,
            frame: 0,
            dt: 0.0,
            animate: false,
            busy: false,
        }
    }
}

impl<K: Eq + Hash + Clone> Springs<K> {
    /// Starts a frame of the grid.
    pub fn begin(&mut self, shape: u64, dt: f32, animate: bool) {
        if shape != self.shape || !animate {
            self.map.clear();
            self.shape = shape;
        }
        self.frame += 1;
        (self.dt, self.animate, self.busy) = (dt, animate, false);
    }

    /// Where `key` is drawn this frame, on its way to `target`.
    pub fn place(&mut self, key: &K, target: Vec2) -> Vec2 {
        if !self.animate {
            return target;
        }
        let frame = self.frame;
        let spring = self
            .map
            .entry(key.clone())
            .or_insert_with(|| Spring::at(target, frame));
        spring.seen = frame;
        self.busy |= spring.step(target, self.dt);
        spring.pos()
    }

    /// Seeds `key` at `at`, so its next place springs home from there.
    pub fn seed(&mut self, key: K, at: Vec2) {
        let frame = self.frame;
        self.map.insert(key, Spring::at(at, frame));
    }

    /// Ends a frame: forgets keys not drawn; true while any moves.
    pub fn end(&mut self) -> bool {
        let frame = self.frame;
        self.map.retain(|_, s| s.seen == frame);
        self.busy
    }

    /// Whether cards ease at all this frame.
    pub fn animate(&self) -> bool {
        self.animate
    }
}

/// Where the lifted cards will land: `size` slots from `at` among the rest.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hole {
    pub at: usize,
    pub size: usize,
    /// Where cards lifted here opened it; none for cards from elsewhere.
    pub start: Option<usize>,
}

impl Hole {
    /// What slot `slot` shows: a rest index, or none for the hole.
    pub fn rest_at(&self, slot: usize) -> Option<usize> {
        match slot {
            s if s < self.at => Some(s),
            s if s < self.at + self.size => None,
            s => Some(s - self.size),
        }
    }
}

/// What a dwell came to this frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DwellStep<A> {
    /// Nothing is being asked.
    Idle,
    /// Still resting; this many seconds to go.
    Wait(f64),
    /// Rested long enough; the aim is made.
    Ready(A),
}

/// How long the pointer must rest on an aim before it lands.
#[derive(Clone, Copy, Debug)]
pub struct Dwell<A> {
    aim: Option<(A, f64)>,
}

impl<A> Default for Dwell<A> {
    fn default() -> Self {
        Dwell { aim: None }
    }
}

impl<A: Copy + PartialEq> Dwell<A> {
    /// A frame asking for `want` at `now`; ready after `secs` of rest.
    pub fn step(&mut self, want: Option<A>, now: f64, secs: f64) -> DwellStep<A> {
        let Some(want) = want else {
            self.aim = None;
            return DwellStep::Idle;
        };
        let since = match self.aim {
            Some((aim, since)) if aim == want => since,
            _ => now,
        };
        let left = secs - (now - since);
        if left > 0.0 {
            self.aim = Some((want, since));
            return DwellStep::Wait(left);
        }
        self.aim = None;
        DwellStep::Ready(want)
    }
}

/// The card a drag picked up, and where in it the pointer pressed.
#[derive(Clone, Copy, Debug)]
pub struct Grab<K> {
    pub item: K,
    pub offset: Vec2,
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::vec2;

    #[test]
    fn springs_settle_on_target_without_flying_past_it() {
        let mut springs = Springs::<u32>::default();
        springs.begin(1, 1.0 / 60.0, true);
        springs.place(&1, Vec2::ZERO);
        let mut frames = 0;
        loop {
            springs.begin(1, 1.0 / 60.0, true);
            let at = springs.place(&1, vec2(170.0, 0.0));
            assert!(at.x <= 170.5, "{at:?}");
            frames += 1;
            if !springs.end() {
                break;
            }
            assert!(frames < 60, "still moving after a second");
        }
        assert!(frames > 3, "it eased");
    }

    #[test]
    fn a_new_shape_or_motion_off_puts_cards_straight_in_place() {
        let mut springs = Springs::<u32>::default();
        springs.begin(1, 1.0 / 60.0, true);
        springs.place(&2, Vec2::ZERO);
        springs.begin(2, 1.0 / 60.0, true);
        assert_eq!(springs.place(&2, vec2(90.0, 0.0)), vec2(90.0, 0.0));
        springs.begin(2, 1.0 / 60.0, false);
        assert_eq!(springs.place(&2, vec2(10.0, 0.0)), vec2(10.0, 0.0));
        assert!(!springs.end());
    }

    #[test]
    fn a_seeded_card_springs_home_from_where_it_was_seeded() {
        let mut springs = Springs::<u32>::default();
        springs.begin(1, 1.0 / 60.0, true);
        springs.seed(3, vec2(200.0, 0.0));
        let mut frames = 0;
        loop {
            springs.begin(1, 1.0 / 60.0, true);
            let at = springs.place(&3, Vec2::ZERO);
            assert!(at.x >= -0.5, "{at:?}");
            frames += 1;
            if !springs.end() {
                break;
            }
            assert!(frames < 60, "still moving after a second");
        }
        assert!(frames > 3, "it eased");
    }

    #[test]
    fn the_hole_skips_its_slots_among_the_rest() {
        let hole = Hole {
            at: 2,
            size: 2,
            start: Some(2),
        };
        assert_eq!(hole.rest_at(0), Some(0));
        assert_eq!(hole.rest_at(1), Some(1));
        assert_eq!(hole.rest_at(2), None);
        assert_eq!(hole.rest_at(3), None);
        assert_eq!(hole.rest_at(4), Some(2));
        assert_eq!(hole.rest_at(9), Some(7));
    }

    #[test]
    fn a_dwell_waits_for_a_rest_then_is_ready() {
        let mut dwell = Dwell::<usize>::default();
        let near = |a: f64, b: f64| (a - b).abs() < 1e-9;
        // Passing over a place on the way leaves it put.
        assert!(
            matches!(dwell.step(Some(1), 1.0, 0.18), DwellStep::Wait(left) if near(left, 0.18))
        );
        assert!(
            matches!(dwell.step(Some(3), 1.1, 0.18), DwellStep::Wait(left) if near(left, 0.18))
        );
        assert!(
            matches!(dwell.step(Some(3), 1.2, 0.18), DwellStep::Wait(left) if near(left, 0.08))
        );
        assert_eq!(dwell.step(Some(3), 1.29, 0.18), DwellStep::Ready(3));
        // Leaving for empty space forgets what was asked.
        assert!(
            matches!(dwell.step(Some(1), 2.0, 0.18), DwellStep::Wait(left) if near(left, 0.18))
        );
        assert_eq!(dwell.step(None, 2.1, 0.18), DwellStep::Idle);
        assert!(matches!(dwell.step(Some(1), 2.2, 0.18), DwellStep::Wait(_)));
    }
}
