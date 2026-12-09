//! Per-pane study batches, gate and pending deck.
//!
//! Planning starts at the current page; pages before `unlocked` remain free.
//! Layout changes hold the pane at its planning position until remeasured.

use std::ops::Range;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError};

use mareader_library::{BookId, Spot};
use mareader_session::Document;
use mareader_study::mode::{Batch, Mode, Outcome, Size, Source, gate, retypeset};

use super::deck_job::{Built, DeckJob, Tags};
use super::known::Known;
pub use super::open::{Open, Prior};
use crate::session::Waker;
use crate::word_list::Meanings;
use crate::word_marks::off_thread;

/// The deck at the gate, as far as it got.
pub enum DeckState {
    /// No batch is locked, or none is planned yet.
    None,
    Making {
        batch: Batch,
        job: Box<DeckJob>,
    },
    Open(Open),
    Failed {
        batch: Batch,
        why: String,
        setup: Option<Setup>,
    },
}

/// What a failed deck needs set up; another try alone won't mend it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Setup {
    /// Nothing can write the cards: no model and no dictionary.
    Writer,
    /// The model turned the deck away over its keys or settings.
    Model,
    /// The word levels aren't here.
    WordData,
}

impl DeckState {
    fn batch(&self) -> Option<&Batch> {
        match self {
            Self::None => None,
            Self::Making { batch, .. } | Self::Failed { batch, .. } => Some(batch),
            Self::Open(open) => Some(&open.batch),
        }
    }
}

/// A deck made ahead, for a batch past the gate.
pub enum Ahead {
    Making {
        batch: Batch,
        job: Box<DeckJob>,
    },
    Ready {
        batch: Batch,
        built: Built,
    },
    Failed {
        batch: Batch,
        why: String,
        setup: Option<Setup>,
    },
}

impl Ahead {
    pub fn batch(&self) -> &Batch {
        match self {
            Self::Making { batch, .. } | Self::Ready { batch, .. } | Self::Failed { batch, .. } => {
                batch
            }
        }
    }

    /// Steps a deck being made; true once it is built or has failed.
    pub fn step(&mut self, words: &mut dyn Tags, meanings: &mut dyn Meanings, now: f64) -> bool {
        let Self::Making { batch, job } = self else {
            return false;
        };
        let next = match job.step(words, meanings, now) {
            Ok(None) => return false,
            Ok(Some(built)) => Self::Ready {
                batch: batch.clone(),
                built,
            },
            Err(why) => Self::Failed {
                batch: batch.clone(),
                why,
                setup: job.setup(),
            },
        };
        *self = next;
        true
    }
}

/// What planning reads from the session in one frame.
pub struct Sheet<'a> {
    pub document: &'a Arc<Document>,
    pub wake: Waker,
    pub inline: bool,
    pub size: Size,
    /// The saved gate on this layout, if the book has one.
    pub saved: Option<usize>,
    /// The run's first page on this layout, once it has one.
    pub start: Option<usize>,
    pub current: usize,
}

/// Study mode in one pane.
pub struct Run {
    pub mode: Mode,
    /// Who writes this run's cards, when the reader picked for this run.
    pub chosen: Option<Source>,
    pub book: Option<BookId>,
    pub batches: Vec<Batch>,
    /// The page the mode turned on at: the first batch starts there.
    pub start: usize,
    /// Where `start` stands in the book, so a re-typeset keeps it.
    pub anchor: Option<Spot>,
    /// The first locked page; past the last page, nothing is locked.
    pub unlocked: usize,
    pub deck: DeckState,
    /// Decks read with no time limit, offered again on coming back.
    pub kept: Vec<Open>,
    /// A kept deck opened again over its pages.
    pub review: Option<Open>,
    /// Decks for the batches past the gate's, nearest first.
    pub ahead: Vec<Ahead>,
    /// The batch, by its first page, whose deck the dictionary writes instead.
    pub fallback: Option<usize>,
    /// Words recalled this run: their page, characters and outcome.
    pub recalled: Vec<(usize, Range<usize>, Outcome)>,
    /// Words marked known this run; later decks skip them, saved or not.
    pub known: Known,
    /// What the decks were made from: the source, the level, the writer.
    recipe: String,
    /// The layout measured: the document's layout key and page count.
    layout: Option<(Option<u64>, usize)>,
    size: Option<Size>,
    sizes: Vec<usize>,
    measuring: Option<Receiver<(Vec<usize>, Tally)>>,
    tally: Tally,
    /// The page read last frame, to see the reader come back to a batch.
    seen: Option<usize>,
    /// Where the pane is held until batches are planned.
    at: usize,
    entered: bool,
    /// The saved gate moved: plan again from it.
    stale: bool,
}

impl Run {
    pub fn new(mode: Mode, book: Option<BookId>, at: usize) -> Self {
        Self {
            mode,
            chosen: None,
            book,
            batches: Vec::new(),
            start: at,
            anchor: None,
            unlocked: 0,
            deck: DeckState::None,
            kept: Vec::new(),
            review: None,
            ahead: Vec::new(),
            fallback: None,
            recalled: Vec::new(),
            known: Known::default(),
            recipe: String::new(),
            layout: None,
            size: None,
            sizes: Vec::new(),
            measuring: None,
            tally: Tally::default(),
            seen: None,
            at,
            entered: false,
            stale: false,
        }
    }

    /// Whether batches stand on the current layout.
    pub fn planned(&self) -> bool {
        self.layout.is_some() && self.measuring.is_none() && self.size.is_some()
    }

    /// The page the pane may not pass, if any is locked.
    pub fn gate(&self) -> Option<usize> {
        if self.mode == Mode::Reactive {
            return None;
        }
        if !self.planned() {
            return Some(self.at);
        }
        (self.unlocked < self.sizes.len()).then_some(self.unlocked)
    }

    /// The batch waiting on its deck.
    pub fn gate_batch(&self) -> Option<&Batch> {
        if self.mode == Mode::Reactive || !self.planned() {
            return None;
        }
        gate(&self.batches, self.unlocked)
    }

    /// The first page the pane may show: the start with `lock`, else 0.
    pub fn floor(&self, lock: bool) -> usize {
        match lock && self.mode == Mode::Proactive {
            true => self.start,
            false => 0,
        }
    }

    /// The page just before the gate, where Read back goes; with `lock`
    /// never one before the start.
    pub fn back(&self, lock: bool) -> Option<usize> {
        let page = self.gate()?.checked_sub(1)?;
        (!lock || page >= self.start).then_some(page)
    }

    /// The deck on screen when the gate is reached: one opened again first.
    pub fn shown_deck(&self) -> Option<&Open> {
        if self.review.is_some() {
            return self.review.as_ref();
        }
        match &self.deck {
            DeckState::Open(open) => Some(open),
            _ => None,
        }
    }

    pub fn shown_deck_mut(&mut self) -> Option<&mut Open> {
        if self.review.is_some() {
            return self.review.as_mut();
        }
        match &mut self.deck {
            DeckState::Open(open) => Some(open),
            _ => None,
        }
    }

    /// The batch whose cards to offer, as the reader comes into it from the
    /// pages before: the gate's left unfinished, or one kept.
    pub fn arrived(&mut self, current: usize) -> Option<Batch> {
        let before = self.seen.replace(current)?;
        let into = |b: &Batch| before < b.from && current >= b.from;
        if self.review.is_some() {
            return None;
        }
        if let DeckState::Open(open) = &self.deck {
            let back = open.away && into(&open.batch);
            if back {
                return Some(open.batch.clone());
            }
        }
        let mut kept = self.kept.iter().map(|k| &k.batch);
        kept.find(|&b| into(b) && b.holds(current)).cloned()
    }

    /// Shows the cards again: the gate's left unfinished, else those kept
    /// for the batch read now.
    pub fn reopen(&mut self) -> bool {
        if let DeckState::Open(open) = &mut self.deck {
            let away = std::mem::replace(&mut open.away, false);
            if away {
                return true;
            }
        }
        let Some(at) = self.seen else {
            return false;
        };
        let Some(i) = self.kept.iter().position(|k| k.batch.holds(at)) else {
            return false;
        };
        self.review = Some(self.kept.remove(i));
        true
    }

    /// Puts a deck opened again back with those kept.
    pub fn close_review(&mut self) -> bool {
        let Some(open) = self.review.take() else {
            return false;
        };
        self.kept.push(open);
        true
    }

    pub fn busy(&self) -> bool {
        let making = |a: &Ahead| matches!(a, Ahead::Making { .. });
        self.measuring.is_some()
            || self.counting()
            || matches!(self.deck, DeckState::Making { .. })
            || self.ahead.iter().any(making)
    }

    /// Up to `count` batches past the gate's, nearest first.
    pub fn upcoming(&self, count: usize) -> Vec<Batch> {
        let Some(at) = self.gate_batch() else {
            return Vec::new();
        };
        let past = self.batches.iter().filter(|b| b.from > at.to);
        past.take(count).cloned().collect()
    }

    /// Drops the decks made ahead for batches past the window, which
    /// cancels their asks.
    pub fn trim_ahead(&mut self, count: usize) {
        let coming = self.upcoming(count);
        self.ahead.retain(|a| coming.contains(a.batch()));
    }

    pub fn has_ahead(&self, batch: &Batch) -> bool {
        self.ahead.iter().any(|a| a.batch() == batch)
    }

    /// Takes the deck made ahead for `batch`, as the gate reaches it.
    pub fn take_ahead(&mut self, batch: &Batch) -> Option<Ahead> {
        let at = self.ahead.iter().position(|a| a.batch() == batch)?;
        Some(self.ahead.remove(at))
    }

    /// Plans again from the gate saved elsewhere, as another pane moved it.
    pub fn restale(&mut self) {
        self.stale = true;
    }

    /// Measures when the layout moved and plans once sizes land.
    ///
    /// True when the gate was planned this frame and should be saved.
    pub fn plan(&mut self, sheet: Sheet<'_>) -> Result<bool, String> {
        let document = sheet.document;
        let layout = (document.layout(), document.page_count());
        if self.layout != Some(layout) && document.is_complete() {
            self.layout = Some(layout);
            self.at = sheet.current;
            let measured = Arc::clone(document);
            let work = move || measure(&measured);
            self.measuring = Some(off_thread(sheet.wake, sheet.inline, "study-sizes", work));
        }
        if let Some(rx) = &self.measuring {
            match rx.try_recv() {
                Ok((sizes, tally)) => {
                    self.sizes = sizes;
                    self.tally = tally;
                    self.measuring = None;
                    self.stale = true;
                }
                Err(TryRecvError::Empty) => return Ok(false),
                Err(TryRecvError::Disconnected) => return Err("Couldn't read the pages".into()),
            }
        }
        if self.layout.is_none() || (!self.stale && self.size == Some(sheet.size)) {
            return Ok(false);
        }
        self.start = match (self.entered, sheet.start) {
            (true, Some(start)) => start,
            (true, None) => self.start,
            (false, _) => self.at,
        };
        self.start = self.start.min(self.sizes.len());
        if self.words_wait(sheet.size, self.start) {
            return Ok(false);
        }
        self.stale = false;
        self.size = Some(sheet.size);
        self.batches = self.layout_batches(sheet.size, self.start);
        self.unlocked = match (self.entered, sheet.saved) {
            (true, Some(saved)) if saved > self.start => {
                retypeset(saved, &self.batches, self.sizes.len())
            }
            _ => self.start,
        };
        self.entered = true;
        self.drop_stale_deck();
        Ok(true)
    }

    /// Forgets the decks made from another recipe, but for one open now.
    pub fn follow(&mut self, recipe: String) -> bool {
        if self.recipe == recipe {
            return false;
        }
        let first = self.recipe.is_empty();
        self.recipe = recipe;
        if first {
            return false;
        }
        self.ahead.clear();
        self.fallback = None;
        if !matches!(self.deck, DeckState::Open(_)) {
            self.deck = DeckState::None;
        }
        true
    }

    /// Unlocks every page through `to`; the deck before them is done.
    pub fn unlock_through(&mut self, to: usize) {
        self.unlocked = self.unlocked.max(to.saturating_add(1));
        self.deck = DeckState::None;
    }

    /// Forgets a deck made for a batch other than the one at the gate.
    pub fn drop_stale_deck(&mut self) {
        if self.deck.batch() != self.gate_batch() {
            self.deck = DeckState::None;
        }
    }
}

#[path = "run_words.rs"]
mod words;
use words::{Tally, measure};

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::indexing_slicing)]
mod tests {
    use std::sync::Arc;

    use mareader_reflow::Typography;
    use mareader_study::mode::{Card, Key, Pos, Unit, Via, plan_from};

    use crate::study_mode::backs::Shown;
    use crate::study_mode::counts::Lengths;

    use super::*;

    const PAGES: usize = 6;

    fn document() -> Arc<Document> {
        let bytes = mareader_pdf::sample::pdf(PAGES, "Sample");
        let opened = Document::open(Arc::new(bytes), &Typography::default());
        Arc::new(opened.unwrap())
    }

    fn size(pages: usize) -> Size {
        Size {
            unit: Unit::Pages,
            pages,
            words: 12,
        }
    }

    fn sheet(document: &Arc<Document>, saved: Option<usize>, current: usize) -> Sheet<'_> {
        Sheet {
            document,
            wake: Arc::new(|| {}),
            inline: true,
            size: size(3),
            saved,
            start: None,
            current,
        }
    }

    /// A run planned by hand on nine pages of three-page batches.
    fn planned(unlocked: usize) -> Run {
        let mut run = Run::new(Mode::Proactive, None, 0);
        run.sizes = vec![400; 9];
        run.batches = plan_from(&run.sizes, size(3), 0);
        run.layout = Some((None, 9));
        run.size = Some(size(3));
        run.unlocked = unlocked;
        run
    }

    fn shown(lemma: &str) -> Shown {
        let card = Card {
            key: Key::new(lemma, None),
            form: lemma.to_owned(),
            sentence: String::new(),
            spot: None,
            band: 5,
            count: 1,
            also: Vec::new(),
        };
        Shown::new(card, String::new())
    }

    #[test]
    fn an_unplanned_run_holds_the_pane_where_it_was() {
        let run = Run::new(Mode::Proactive, None, 4);
        assert!(!run.planned());
        assert_eq!(run.gate(), Some(4));
        assert!(run.gate_batch().is_none());
    }

    #[test]
    fn a_fresh_book_locks_its_first_batch_and_a_finished_one_nothing() {
        let doc = document();
        let mut run = Run::new(Mode::Proactive, None, 0);
        assert_eq!(run.plan(sheet(&doc, None, 0)), Ok(true));
        assert!(run.planned());
        assert_eq!(run.gate(), Some(0));
        assert_eq!(run.gate_batch().map(|b| b.from), Some(0));
        assert_eq!(run.plan(sheet(&doc, None, 0)), Ok(false), "nothing moved");

        let mut done = Run::new(Mode::Proactive, None, 0);
        assert_eq!(done.plan(sheet(&doc, Some(PAGES), 0)), Ok(true));
        assert_eq!(
            done.gate(),
            Some(0),
            "turning on starts over where it stands"
        );
        done.restale();
        assert_eq!(done.plan(sheet(&doc, Some(PAGES), 0)), Ok(true));
        assert_eq!(done.gate(), None, "a saved gate past the end unlocks all");
    }

    #[test]
    fn the_first_batch_starts_where_the_mode_turned_on() {
        let doc = document();
        let mut run = Run::new(Mode::Proactive, None, 2);
        assert_eq!(run.plan(sheet(&doc, None, 2)), Ok(true));
        assert_eq!(run.start, 2);
        assert_eq!(run.gate(), Some(2));
        assert_eq!(run.gate_batch().map(|b| b.from), Some(2));
        assert_eq!(run.back(false), Some(1), "Read back shows the page before");
        assert_eq!(run.back(true), None, "a lock keeps the pages before shut");
        assert_eq!((run.floor(true), run.floor(false)), (2, 0));
    }

    #[test]
    fn the_gate_follows_unlocking_and_the_batch_before_it_reads_again() {
        let mut run = planned(3);
        assert_eq!(run.gate(), Some(3));
        assert_eq!(run.gate_batch().map(|b| (b.from, b.to)), Some((3, 5)));
        assert_eq!(run.back(true), Some(2));
        run.unlock_through(5);
        assert_eq!(run.gate(), Some(6));
        run.unlock_through(8);
        assert_eq!(run.gate(), None);
        assert!(planned(0).back(false).is_none());
    }

    #[test]
    fn a_deck_for_a_batch_no_longer_at_the_gate_is_dropped() {
        let mut run = planned(3);
        let first = run.batches[0].clone();
        run.deck = DeckState::Failed {
            batch: first,
            why: String::new(),
            setup: None,
        };
        run.drop_stale_deck();
        assert!(matches!(run.deck, DeckState::None));
    }

    #[test]
    fn known_cards_leave_the_deck_and_undo_puts_them_back_in_place() {
        let built = Built {
            cards: vec![shown("arcane"), shown("brisk"), shown("candid")],
            found: 3,
            skipped_known: 0,
            via: Via::Dictionary,
        };
        let batch = planned(0).batches[0].clone();
        let mut open = Open::new(batch, built, Some(20));
        assert_eq!(open.allowance.left(0.0), Some(60.0), "3 cards at 20 s");

        let key = Key::new("brisk", None);
        let (at, taken) = open.take_known(&key).unwrap();
        assert_eq!(at, 1);
        open.keep_known(at, taken, Prior::New);
        assert_eq!(open.cards.len(), 2);
        assert!(open.take_known(&key).is_none());

        assert_eq!(open.undo_known(), Some((key, Prior::New)));
        assert_eq!(open.cards[1].card.key.lemma, "brisk");
        assert!(!open.can_undo());
        assert_eq!(open.undo_known(), None);
    }

    #[test]
    fn decks_ahead_follow_the_batches_still_coming() {
        let mut run = planned(0);
        assert_eq!(
            run.upcoming(2).iter().map(|b| b.from).collect::<Vec<_>>(),
            [3, 6]
        );
        let failed = |batch: Batch| Ahead::Failed {
            batch,
            why: String::new(),
            setup: None,
        };
        let (second, third) = (run.batches[1].clone(), run.batches[2].clone());
        run.ahead = vec![failed(second.clone()), failed(third.clone())];
        run.trim_ahead(1);
        assert!(
            run.has_ahead(&second) && !run.has_ahead(&third),
            "past the window"
        );
        run.unlock_through(2);
        assert!(run.take_ahead(&second).is_some(), "the gate takes its deck");
        run.ahead.push(failed(second));
        run.trim_ahead(2);
        assert!(
            run.ahead.is_empty(),
            "a batch now at the gate is no longer ahead"
        );
        assert!(!run.busy());
    }

    #[test]
    fn a_new_recipe_forgets_the_decks_not_yet_open() {
        let mut run = planned(0);
        assert!(
            !run.follow("auto|b2".to_owned()),
            "the first recipe is only noted"
        );
        let first = run.batches[0].clone();
        run.deck = DeckState::Failed {
            batch: first,
            why: String::new(),
            setup: None,
        };
        run.fallback = Some(0);
        assert!(
            !run.follow("auto|b2".to_owned()),
            "the same recipe keeps all"
        );
        assert!(run.follow("ai|b2".to_owned()));
        assert!(matches!(run.deck, DeckState::None));
        assert_eq!(run.fallback, None);
    }

    fn built() -> Built {
        Built {
            cards: vec![shown("arcane")],
            found: 1,
            skipped_known: 0,
            via: Via::Dictionary,
        }
    }

    #[test]
    fn a_deck_left_unfinished_is_offered_on_coming_back() {
        let mut run = planned(3);
        let batch = run.batches[1].clone();
        let mut open = Open::new(batch.clone(), built(), Some(5));
        open.away = true;
        run.deck = DeckState::Open(open);
        assert_eq!(run.arrived(2), None, "the first frame only notes the page");
        assert_eq!(run.arrived(3), Some(batch));
        assert_eq!(run.arrived(3), None, "asked once per return");
        assert!(run.reopen());
        assert!(run.shown_deck().is_some_and(|o| !o.away));
        assert!(!run.reopen(), "nothing left to open");
    }

    #[test]
    fn a_deck_read_with_no_limit_opens_again_over_its_pages() {
        let mut run = planned(6);
        let batch = run.batches[1].clone();
        run.kept.push(Open::new(batch.clone(), built(), None));
        run.arrived(1);
        assert_eq!(run.arrived(4), Some(batch.clone()));
        assert!(run.reopen());
        assert_eq!(run.shown_deck().map(|o| o.batch.from), Some(3));
        assert_eq!(run.arrived(1), None, "no offer while one is open");
        assert!(run.close_review());
        assert_eq!(run.kept.len(), 1, "closing keeps it for next time");
    }

    /// A deck being made for `pages`, its writer `via`, not yet stepped.
    fn making(pages: &Batch, via: Via) -> Box<DeckJob> {
        let ask = crate::study_mode::deck_job::Ask {
            document: document(),
            pages: (pages.from..=pages.to).collect(),
            level: 4,
            max: 10,
            known: Known::default(),
            to: None,
            via,
            writer: None,
        };
        Box::new(DeckJob::new(Arc::new(|| {}), ask))
    }

    #[test]
    fn locked_pages_stand_as_their_decks_do() {
        use crate::study_mode::Stand::{Ready, Shut, Writing};
        let mut run = planned(3);
        let ai = |_: &Batch| Some(Via::Ai);
        assert_eq!(run.stands(false, ai), [(3..6, Shut), (6..9, Shut)]);
        let (second, third) = (run.batches[1].clone(), run.batches[2].clone());
        run.deck = DeckState::Open(Open::new(second.clone(), built(), None));
        let job = making(&third, Via::Ai);
        run.ahead.push(Ahead::Making { batch: third, job });
        assert_eq!(run.stands(false, ai), [(3..6, Ready), (6..9, Writing)]);
        run.ahead.clear();
        run.start = 2;
        let dictionary = run.stands(true, |_| Some(Via::Dictionary));
        assert_eq!(dictionary, [(0..2, Shut), (3..6, Ready), (6..9, Ready)]);
        let why = String::new();
        run.deck = DeckState::Failed {
            batch: second,
            why,
            setup: None,
        };
        let nobody = run.stands(false, |_| None);
        assert_eq!(nobody, [(3..6, Shut), (6..9, Shut)], "failed, or nobody");
        let unplanned = Run::new(Mode::Proactive, None, 4);
        assert_eq!(unplanned.stands(false, ai), [(4..usize::MAX, Shut)]);
    }

    /// The sample book planned in words mode, `target` words a batch.
    fn by_words(document: &Arc<Document>, target: usize) -> Sheet<'_> {
        Sheet {
            size: Size {
                unit: Unit::Words,
                pages: 3,
                words: target,
            },
            ..sheet(document, None, 0)
        }
    }

    #[test]
    fn words_mode_counts_the_pages_before_it_plans_by_their_words() {
        let doc = document();
        let mut run = Run::new(Mode::Proactive, None, 0);
        let size = by_words(&doc, 4).size;
        assert_eq!(run.plan(by_words(&doc, 4)), Ok(false), "counting first");
        assert_eq!((run.planned(), run.gate()), (false, Some(0)));
        assert!(run.wants_count(size));
        let none = Known::default();
        while run.count(size, &mut Lengths(true), &none, 3) {}
        assert!(!run.wants_count(size) && !run.counting());
        assert_eq!(run.plan(by_words(&doc, 4)), Ok(true));
        let b = &run.batches;
        assert_eq!((b[0].from, b[b.len() - 1].to), (0, PAGES - 1));
        assert!(b.windows(2).all(|w| w[1].from == w[0].to + 1));
        assert!(b.iter().any(|b| b.words > 0), "the sample has long words");
    }

    #[test]
    fn words_mode_without_the_word_data_plans_by_pages() {
        let doc = document();
        let mut run = Run::new(Mode::Proactive, None, 0);
        let size = by_words(&doc, 4).size;
        assert_eq!(run.plan(by_words(&doc, 4)), Ok(false));
        assert!(run.count(size, &mut Lengths(false), &Known::default(), 3));
        assert_eq!(run.plan(by_words(&doc, 4)), Ok(true));
        let spans: Vec<_> = run.batches.iter().map(|b| (b.from, b.to)).collect();
        assert_eq!(spans, [(0, 2), (3, 5)]);
    }

    #[test]
    fn a_crowded_deck_comes_in_timed_parts_and_is_saved_whole() {
        let batch = planned(0).batches[0].clone();
        let crowded = Built {
            cards: (0..25).map(|i| shown(&format!("word{i}"))).collect(),
            found: 25,
            skipped_known: 0,
            via: Via::Dictionary,
        };
        let open = Open::new(batch.clone(), crowded, Some(10));
        let mut open = open.in_parts(12, Some(10));
        let first = (open.cards.len(), open.part, open.parts_left());
        assert_eq!(first, (13, (1, 2), 1));
        assert_eq!(open.allowance.left(0.0), Some(130.0));
        open.allowance.resume(0.0);
        assert!(open.next_part(Some(10), 5.0));
        assert_eq!((open.cards.len(), open.part), (12, (2, 2)));
        assert_eq!(open.allowance.left(5.0), Some(120.0), "its own time");
        assert!(!open.next_part(Some(10), 6.0), "the last part");
        open.gather();
        assert_eq!(open.cards.len(), 25);
        let small = Open::new(batch, built(), None).in_parts(12, None);
        assert_eq!(small.part, (1, 1));
    }

    #[test]
    fn the_rest_lands_without_the_cards_the_deck_has() {
        let batch = planned(0).batches[0].clone();
        let mut open = Open::new(batch, built(), Some(10));
        let mut named = shown("arcane");
        named.card.key = Key::new("arcane", Some(Pos::Noun));
        let rest = vec![named, shown("brisk"), shown("brisk")];
        open.land(rest, Some(10));
        let lemmas: Vec<&str> = (open.cards.iter())
            .map(|s| s.card.key.lemma.as_str())
            .collect();
        assert_eq!(lemmas, ["arcane", "brisk"]);
        assert_eq!(open.allowance.left(0.0), Some(20.0));
    }
}
