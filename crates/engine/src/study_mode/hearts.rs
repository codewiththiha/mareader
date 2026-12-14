//! The hearts a word spends, in the book it is read in.
//!
//! A word has [`MAX_TRIES`] hearts. They belong to the word and not to the
//! place it is printed, so every occurrence in a book shares them; they last
//! an hour from the last one spent, and then all of them come back.

use std::collections::HashMap;

use mareader_library::BookId;
use mareader_study::mode::MAX_TRIES;

use super::PARKED_SECS;

/// What a word spent, and when the last heart went.
type Entry = (u8, f64);

/// Every word's hearts, for the hour they last.
#[derive(Default)]
pub struct Hearts {
    /// The tries spent, by book and lemma.
    spent: HashMap<(Option<BookId>, String), Entry>,
}

impl Hearts {
    /// Notes `tries` spent on `lemma` of `book`, and when the last one was.
    ///
    /// The most spent always wins, and the hour runs from the last new one;
    /// a step that spent nothing changes nothing.
    pub fn spend(&mut self, book: Option<BookId>, lemma: &str, tries: u8, now: f64) {
        let key = (book, lemma.to_owned());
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

    /// The tries `lemma` of `book` has spent this hour.
    pub fn spent(&self, book: Option<BookId>, lemma: &str) -> u8 {
        self.spent
            .get(&(book, lemma.to_owned()))
            .map_or(0, |(tries, _)| *tries)
    }

    /// The hearts `lemma` of `book` has left.
    pub fn left(&self, book: Option<BookId>, lemma: &str) -> u8 {
        MAX_TRIES.saturating_sub(self.spent(book, lemma))
    }

    /// Whether every heart is gone: nothing opens the word, nothing shades it.
    pub fn spent_out(&self, book: Option<BookId>, lemma: &str) -> bool {
        self.left(book, lemma) == 0
    }

    /// Every word of `book` whose hearts are all gone.
    pub fn spent_out_words(&self, book: Option<BookId>) -> Vec<String> {
        let mut words: Vec<String> = self
            .spent
            .iter()
            .filter(|((owner, _), (tries, _))| *owner == book && *tries >= MAX_TRIES)
            .map(|((_, lemma), _)| lemma.clone())
            .collect();
        words.sort();
        words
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
    fn a_word_spends_its_own_hearts_in_its_own_book() {
        let mut hearts = Hearts::default();
        assert_eq!(hearts.left(None, "brisk"), MAX_TRIES, "all of them");
        hearts.spend(None, "brisk", 2, 10.0);
        assert_eq!(hearts.spent(None, "brisk"), 2, "the word's own");
        assert_eq!(hearts.left(None, "brisk"), 1);
        assert_eq!(hearts.spent(None, "quick"), 0, "another word has none");
        assert_eq!(
            hearts.spent(Some(BookId(7)), "brisk"),
            0,
            "nor another book"
        );
    }

    #[test]
    fn the_most_spent_wins_and_the_hour_runs_from_it() {
        let mut hearts = Hearts::default();
        let book = Some(BookId(7));
        hearts.spend(book, "brisk", 1, 20.0);
        hearts.spend(book, "brisk", 2, 25.0);
        hearts.spend(book, "brisk", 1, 30.0);
        assert_eq!(hearts.spent(book, "brisk"), 2, "no heart comes back");
        let last = 25.0 + PARKED_SECS;
        hearts.age(last - 1.0);
        assert_eq!(hearts.spent(book, "brisk"), 2, "not yet");
        hearts.age(last);
        assert_eq!(hearts.left(book, "brisk"), MAX_TRIES, "an hour is the end");
    }

    #[test]
    fn a_step_that_spent_nothing_keeps_no_entry() {
        let mut hearts = Hearts::default();
        hearts.spend(None, "brisk", 0, 10.0);
        assert_eq!(hearts.spent(None, "brisk"), 0);
        hearts.age(10.0 + PARKED_SECS);
        hearts.spend(None, "brisk", 1, 20.0);
        hearts.spend(None, "brisk", 1, 30.0);
        hearts.age(20.0 + PARKED_SECS);
        assert_eq!(hearts.spent(None, "brisk"), 0, "the hour counts new spends");
    }

    #[test]
    fn a_spent_out_word_is_listed_for_its_book_until_the_hour() {
        let mut hearts = Hearts::default();
        hearts.spend(None, "brisk", 2, 10.0);
        assert!(hearts.spent_out_words(None).is_empty(), "one heart left");
        assert!(!hearts.spent_out(None, "brisk"), "so it still opens");
        hearts.spend(None, "brisk", MAX_TRIES, 20.0);
        assert_eq!(hearts.spent_out_words(None), vec!["brisk".to_owned()]);
        assert!(hearts.spent_out(None, "brisk"), "nothing opens it");
        assert!(
            hearts.spent_out_words(Some(BookId(7))).is_empty(),
            "not in another book"
        );
        hearts.age(20.0 + PARKED_SECS);
        assert!(hearts.spent_out_words(None).is_empty(), "till the hour");
    }
}
