//! The living grid's state: the hole a carry opens, over shared springs.

use std::collections::HashSet;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

use egui::{Pos2, Vec2, vec2};
use mareader_library::{BookId, ShelfId};

use mareader_library::picks::Pick;

use crate::shared::drag_grid::{Dwell, DwellStep, Grab, HOLE_DWELL, Hole, Springs};

/// Rests before a stack forms, or a shelf opens.
const STACK_DWELL: f64 = 0.3;
pub(super) const OPEN_DWELL: f64 = 0.7;

/// What can sit in a slot and move.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Slot {
    Session(usize),
    Card(Pick),
    /// The plus card that ends the grid.
    Add,
}

/// What resting the pointer on a place asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Aim {
    /// The hole, at a rest index.
    Hole(usize),
    /// A new shelf of this book and what's carried.
    Stack(BookId),
    /// This shelf opened, to carry on inside it.
    Open(ShelfId),
}

impl Aim {
    fn dwell(self) -> f64 {
        match self {
            Self::Hole(_) => HOLE_DWELL,
            Self::Stack(_) => STACK_DWELL,
            Self::Open(_) => OPEN_DWELL,
        }
    }
}

/// What a rest came to this frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Rested {
    Nothing,
    /// Still resting; this many seconds to go.
    Wait(f64),
    Open(ShelfId),
}

/// Cards carried over this level, hidden from the grid while held.
#[derive(Debug)]
pub struct Lift {
    /// In the order shown.
    pub moving: Vec<Pick>,
    set: HashSet<Pick>,
    pub hole: Hole,
    /// The level shown when it was lifted; none is the top.
    pub level: Option<ShelfId>,
    /// The book a rest made ready to stack onto.
    pub stack: Option<BookId>,
    /// What the pointer rests on, and since when.
    rest: Dwell<Aim>,
    /// Where the pointer was as a shelf opened; nothing aims till it moves.
    pub hold: Option<Pos2>,
}

impl Lift {
    pub fn holds(&self, pick: Pick) -> bool {
        self.set.contains(&pick)
    }

    /// Whether the cards came from this level, not from elsewhere.
    pub fn native(&self) -> bool {
        self.hole.start.is_some()
    }

    fn done(&self, want: Aim) -> bool {
        match want {
            Aim::Hole(at) => at == self.hole.at,
            Aim::Stack(book) => self.stack == Some(book),
            Aim::Open(_) => false,
        }
    }

    /// The pointer on `want` at `now`; a long enough rest makes it so.
    pub fn aim(&mut self, want: Option<Aim>, now: f64) -> Rested {
        // A stack holds only while the pointer stays on its book.
        if self.stack.map(Aim::Stack) != want {
            self.stack = None;
        }
        let want = want.filter(|w| !self.done(*w));
        let secs = want.map_or(0.0, Aim::dwell);
        match self.rest.step(want, now, secs) {
            DwellStep::Wait(left) => Rested::Wait(left),
            DwellStep::Idle => Rested::Nothing,
            DwellStep::Ready(want) => match want {
                Aim::Hole(at) => {
                    self.hole.at = at;
                    Rested::Nothing
                }
                Aim::Stack(book) => {
                    self.stack = Some(book);
                    Rested::Nothing
                }
                Aim::Open(shelf) => Rested::Open(shelf),
            },
        }
    }
}

/// The grid's moving parts, kept between frames for cards drawn.
#[derive(Debug, Default)]
pub struct Motion {
    springs: Springs<Slot>,
    pub lift: Option<Lift>,
    pub grab: Option<Grab<Pick>>,
    /// The grid's content origin this frame, on screen.
    pub origin: Pos2,
    /// A card's size, its text included.
    pub card: Vec2,
    /// Where the ghost was last drawn, in content space.
    pub ghost: Option<Vec2>,
}

impl Motion {
    /// Starts a frame of the grid.
    pub fn begin(&mut self, shape: (usize, f32, Option<ShelfId>), dt: f32, animate: bool) {
        let (cols, card, level) = shape;
        let mut hasher = DefaultHasher::new();
        (cols, card.round() as u32, level).hash(&mut hasher);
        self.springs.begin(hasher.finish(), dt, animate);
    }

    /// Where `slot` is drawn this frame, on its way to `target`.
    pub fn place(&mut self, slot: Slot, target: Vec2) -> Vec2 {
        self.springs.place(&slot, target)
    }

    /// Ends a frame: forgets cards not drawn; true while any moves.
    pub fn end(&mut self) -> bool {
        self.springs.end()
    }

    /// Lifts `moving` over `level`; cards from elsewhere open the hole last.
    pub fn pick_up(
        &mut self,
        mut moving: Vec<Pick>,
        shown: &[Pick],
        level: Option<ShelfId>,
        native: bool,
    ) {
        let set: HashSet<Pick> = moving.iter().copied().collect();
        let first = shown.iter().position(|p| set.contains(p));
        if native && first.is_none() {
            return;
        }
        let place: std::collections::HashMap<Pick, usize> = shown
            .iter()
            .enumerate()
            .filter(|(_, p)| set.contains(*p))
            .map(|(n, p)| (*p, n))
            .collect();
        if native {
            moving.retain(|p| place.contains_key(p));
        }
        // Shown cards in their order; the rest after, as carried.
        moving.sort_by_key(|p| place.get(p).copied().unwrap_or(usize::MAX));
        let at = first.unwrap_or(shown.len());
        let hole = Hole {
            at,
            size: moving.len(),
            start: native.then_some(at),
        };
        self.lift = Some(Lift {
            moving,
            set,
            hole,
            level,
            stack: None,
            rest: Dwell::default(),
            hold: None,
        });
    }

    /// Drops any carry without a landing, as the list does.
    pub fn forget(&mut self) {
        (self.lift, self.grab, self.ghost) = (None, None, None);
    }

    /// Ends a carry: lifted cards fly from the ghost to their slots.
    pub fn put_down(&mut self) {
        let lift = self.lift.take();
        let ghost = self.ghost.take();
        self.grab = None;
        let (Some(lift), Some(from)) = (lift, ghost) else {
            return;
        };
        if !self.springs.animate() {
            return;
        }
        for (n, pick) in lift.moving.into_iter().enumerate() {
            // A selection fans out a little as it lands.
            self.springs.seed(
                Slot::Card(pick),
                from + vec2(n as f32 * 4.0, n as f32 * 4.0),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn book(n: u128) -> Pick {
        Pick::Book(BookId(n))
    }

    fn lifted(at: usize) -> Lift {
        let mut motion = Motion::default();
        let shown: Vec<Pick> = (0..6).map(book).collect();
        motion.pick_up(vec![book(at as u128)], &shown, None, true);
        motion.lift.unwrap()
    }

    #[test]
    fn the_hole_moves_only_where_the_pointer_rests() {
        let mut lift = lifted(0);
        assert_eq!(lift.aim(Some(Aim::Hole(0)), 0.0), Rested::Nothing);
        // Passing over a place on the way leaves the hole put.
        let pass = [(1, 1.0), (3, 1.1), (3, 1.2)];
        for (at, now) in pass {
            let rested = lift.aim(Some(Aim::Hole(at)), now);
            assert!(matches!(rested, Rested::Wait(_)));
        }
        assert_eq!(lift.hole.at, 0);
        assert_eq!(lift.aim(Some(Aim::Hole(3)), 1.3), Rested::Nothing);
        assert_eq!(lift.hole.at, 3);
        let hole = lift.hole;
        assert_eq!(
            (hole.rest_at(2), hole.rest_at(3), hole.rest_at(4)),
            (Some(2), None, Some(3))
        );
        // Leaving for empty space forgets what was asked.
        lift.aim(Some(Aim::Hole(1)), 2.0);
        lift.aim(None, 2.1);
        let again = lift.aim(Some(Aim::Hole(1)), 2.2);
        assert!(matches!(again, Rested::Wait(_)));
    }

    #[test]
    fn a_longer_rest_stacks_while_held_and_opens_once() {
        let mut lift = lifted(0);
        let on = Some(Aim::Stack(BookId(2)));
        lift.aim(on, 0.0);
        lift.aim(on, 0.2);
        assert_eq!(lift.stack, None, "not yet");
        lift.aim(on, 0.31);
        assert_eq!(lift.stack, Some(BookId(2)));
        lift.aim(on, 0.5);
        assert_eq!(lift.stack, Some(BookId(2)), "held");
        lift.aim(Some(Aim::Hole(4)), 0.6);
        assert_eq!(lift.stack, None, "moved off");
        let shelf = Some(Aim::Open(ShelfId(7)));
        lift.aim(shelf, 1.0);
        assert!(matches!(lift.aim(shelf, 1.5), Rested::Wait(_)));
        assert_eq!(lift.aim(shelf, 1.71), Rested::Open(ShelfId(7)));
    }

    #[test]
    fn a_lift_keeps_the_order_shown_and_opens_where_the_first_was() {
        let mut motion = Motion::default();
        let shown = [book(1), book(2), book(3), book(4)];
        motion.pick_up(vec![book(4), book(2), book(9)], &shown, None, true);
        let lift = motion.lift.as_ref().unwrap();
        assert_eq!(lift.moving, [book(2), book(4)]);
        assert_eq!((lift.hole.at, lift.hole.size), (1, 2));
        assert!(lift.holds(book(4)) && !lift.holds(book(3)));
        let mut none = Motion::default();
        none.pick_up(vec![book(9)], &shown, None, true);
        assert!(none.lift.is_none());
        // Brought from elsewhere, cards open a hole at the end.
        let mut visit = Motion::default();
        visit.pick_up(vec![book(9), book(8)], &shown, None, false);
        let lift = visit.lift.as_ref().unwrap();
        assert_eq!((lift.hole.at, lift.hole.size, lift.native()), (4, 2, false));
    }
}
