//! The hearts a place spends, in the book it is read in.
//!
//! A place is a word as it is printed, and its hearts are its own: the same
//! word at another place opens whole. What a place gave up on lasts an hour.

use std::collections::HashMap;

use mareader_library::BookId;
use mareader_study::mode::MAX_TRIES;

use super::PARKED_SECS;

/// One place: the word printed at `start` of `page`.
pub type Place = (usize, usize);

/// What a place spent, and when the last heart went.
type Entry = (u8, f64);

/// Every place's hearts, for the hour they last.
#[derive(Default)]
pub struct Hearts {
    /// The tries spent, by book and place.
    spent: HashMap<(Option<BookId>, Place), Entry>,
}

impl Hearts {
    /// Notes `tries` spent at `place` of `book`, and when the last one was.
    ///
    /// The most spent always wins, and the hour runs from the last new one;
    /// a step that spent nothing changes nothing.
    pub fn spend(&mut self, book: Option<BookId>, place: Place, tries: u8, now: f64) {
        let key = (book, place);
        if let Some((most, at)) = self.spent.get_mut(&key) {
            if tries > *most {
                (*most, *at) = (tries, now);
            }
            return;
        }
        if tries > 0 {
            self.spent.insert(key, (tries, now));
        }
    }

    /// The tries `place` of `book` has spent this hour.
    pub fn spent(&self, book: Option<BookId>, place: Place) -> u8 {
        self.spent
            .get(&(book, place))
            .map_or(0, |(tries, _)| *tries)
    }

    /// The hearts `place` of `book` has left.
    pub fn left(&self, book: Option<BookId>, place: Place) -> u8 {
        MAX_TRIES.saturating_sub(self.spent(book, place))
    }

    /// Whether every heart of `place` is gone: nothing opens it, and nothing
    /// shades it there.
    pub fn spent_out(&self, book: Option<BookId>, place: Place) -> bool {
        self.left(book, place) == 0
    }

    /// Every place of `book` given up on, whose shade waits out the hour.
    pub fn spent_out_places(&self, book: Option<BookId>) -> Vec<Place> {
        let mut places: Vec<Place> = self
            .spent
            .iter()
            .filter(|((owner, _), (tries, _))| *owner == book && *tries >= MAX_TRIES)
            .map(|((_, place), _)| *place)
            .collect();
        places.sort_unstable();
        places
    }

    /// Lets the hour take back the hearts it has held long enough.
    pub fn age(&mut self, now: f64) {
        self.spent.retain(|_, (_, at)| now - *at < PARKED_SECS);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_place_spends_its_own_hearts_in_its_own_book() {
        let mut hearts = Hearts::default();
        assert_eq!(hearts.left(None, (0, 2)), MAX_TRIES, "all of them");
        hearts.spend(None, (0, 2), 2, 10.0);
        assert_eq!(hearts.spent(None, (0, 2)), 2, "the place's own");
        assert_eq!(hearts.left(None, (0, 2)), 1);
        assert_eq!(hearts.spent(None, (5, 2)), 0, "another place has none");
        assert_eq!(hearts.spent(Some(BookId(7)), (0, 2)), 0, "nor another book");
    }

    #[test]
    fn the_same_word_elsewhere_is_untouched() {
        let mut hearts = Hearts::default();
        hearts.spend(None, (0, 2), MAX_TRIES, 10.0);
        assert!(hearts.spent_out(None, (0, 2)), "given up on at its place");
        assert!(!hearts.spent_out(None, (1, 2)), "whole on the next page");
        assert_eq!(
            hearts.spent_out_places(None),
            vec![(0, 2)],
            "one place to keep unshaded"
        );
    }

    #[test]
    fn the_most_spent_wins_and_the_hour_runs_from_it() {
        let mut hearts = Hearts::default();
        let book = Some(BookId(7));
        hearts.spend(book, (3, 4), 1, 20.0);
        hearts.spend(book, (3, 4), 2, 25.0);
        hearts.spend(book, (3, 4), 1, 30.0);
        assert_eq!(hearts.spent(book, (3, 4)), 2, "no heart comes back");
        let last = 25.0 + PARKED_SECS;
        hearts.age(last - 1.0);
        assert_eq!(hearts.spent(book, (3, 4)), 2, "not yet");
        hearts.age(last);
        assert_eq!(hearts.left(book, (3, 4)), MAX_TRIES, "an hour is the end");
    }

    #[test]
    fn a_step_that_spent_nothing_keeps_no_entry() {
        let mut hearts = Hearts::default();
        hearts.spend(None, (0, 2), 0, 10.0);
        assert_eq!(hearts.spent(None, (0, 2)), 0);
        assert!(
            hearts.spent_out_places(None).is_empty(),
            "nothing to unshade"
        );
    }
}
