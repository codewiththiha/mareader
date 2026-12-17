//! Engine state for per-pane deck study and Reactive recalls.
//!
//! Read `run` (a deck), `recalling` (a word), this file (runs, parked recalls,
//! `hearts`), then `crate::session`'s study files, which drive all three.

pub mod backs;
pub mod counts;
pub mod deck_job;
mod hearts;
pub mod known;
pub(crate) mod location;
pub mod open;
pub mod recalling;
pub mod run;
pub mod sightings;
pub mod stand;

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use mareader_library::{BookId, Spot};
use mareader_session::DocId;
use mareader_settings::{Settings, TaskId};
use mareader_study::mode::{CardWriter, Judge, Key, Mode, Source};
use mareader_workspace::PaneId;

pub use backs::{Backs, Shown, Writer};
pub use deck_job::{Built, DeckJob, Doing, Tags};
pub(crate) use hearts::Hearts;
pub use hearts::Place;
pub use known::Known;
pub use open::Rest;
pub use recalling::{Ask, Pending, Recalling, Word};
pub use run::{Ahead, DeckState, Open, Prior, Run, Setup};
pub use stand::{Stand, Stands};

/// Who could write study's cards: a model chosen for study (the desktop
/// app's AI), and a downloaded pack. The AI dictionary's rows extend a
/// pack's coverage and are no floor of their own, so they never write a
/// deck alone: a card matched against only those comes back with nothing.
pub fn writers(settings: &Settings, dict: &crate::dict::Service) -> (bool, bool) {
    let ai = cfg!(not(target_arch = "wasm32")) && settings.ai.model(TaskId::StudyCards).is_some();
    (ai, dict.has_pack())
}

/// What the study menu and the deck ask of the app.
#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    /// Turns `mode` on in `pane`, or off when it is already on there; the
    /// cards come from `source` this run when the reader picked one.
    Toggle {
        pane: PaneId,
        mode: Mode,
        source: Option<Source>,
    },
    Off(PaneId),
    /// Ends the open deck at once: its words are kept and its pages unlock.
    Start(PaneId),
    /// The deck came into sight or left it: its time runs only in sight.
    Shown {
        pane: PaneId,
        shown: bool,
    },
    /// Opens again the cards left unfinished, or those kept for these pages.
    Reopen(PaneId),
    /// Saves a card's word as memorized; its card leaves the deck.
    Known {
        pane: PaneId,
        key: Key,
    },
    /// Brings back the last card marked known.
    Undo(PaneId),
    /// Takes the pane to the gate, where the deck waits.
    NextBatch(PaneId),
    /// Asks again for a deck that failed.
    Retry(PaneId),
    /// Writes the gate's deck from the dictionary, as the AI is slow or failed.
    UseDictionary(PaneId),
    /// Takes the pane to the page just before the gate.
    ReadPrevious(PaneId),
    /// Goes on with the cards an open deck has, its rest failed or slow.
    SkipRest(PaneId),
    /// What Reactive mode's recall popover asks.
    Recall {
        pane: PaneId,
        ask: Ask,
    },
}

pub const ON: &str = "Proactive study mode on. Words come first, then the pages.";
pub const ON_REACTIVE: &str = "Reactive study mode on. Click a shaded word to recall it.";
/// Why a recall can't open where it was asked.
pub const REACTIVE_ONLY: &str = "Recall works in Reactive study mode.";
pub const OFF: &str = "Study mode off.";
pub const AUTO_OFF: &str = "Study mode turned off: what it needs is no longer available.";
pub const READ_BACK: &str = "Read back as long as you like. The cards wait for your return.";
/// The button on the toast that brings the cards back.
pub const OPEN_CARDS: &str = "Open cards";
pub const REFUSED: &str = "Locked in study mode: no cards or dictionary until you turn it off.";
pub const READ_ALOUD_STOP: &str = "Read aloud stops at the study gate.";

/// The words for a locked batch, as its toast says.
pub fn locked(range: &str) -> String {
    format!("Locked. Study the words for {range} first.")
}

/// Why a page before a locked start won't show.
pub fn before(start: usize) -> String {
    format!("Pages before {} are locked while you study.", start + 1)
}

/// The cards offered again on coming back to `range`, with the time left.
pub fn ask_back(range: &str, left: Option<f64>) -> String {
    match left {
        Some(secs) => {
            let whole = secs.max(0.0).ceil().min(f64::from(u32::MAX)) as u64;
            let (m, s) = (whole / 60, whole % 60);
            format!("Open the cards for {range}? {m}:{s:02} left.")
        }
        None => format!("Open the cards for {range} again?"),
    }
}

/// A deck whose time ran out, as its toast says.
pub fn time_up(range: &str) -> String {
    format!("Time's up for the cards on {range}. Read on.")
}

/// A deck with nothing new, as its toast says.
pub fn nothing_new(range: &str) -> String {
    format!("No new words in {range}. Read on.")
}

/// Every pane's study mode, and the gates of documents outside the library.
/// How long a recall whose field closed is kept, in seconds.
pub const PARKED_SECS: f64 = 3600.0;

/// How long a failed card write is remembered: as long as its line lives.
const FAILURE_SECS: f64 = crate::activity::BACKGROUND + crate::activity::OUTRO;

/// A recall whose field closed while its word was still under way.
///
/// Its judgment and its card go on without the field, and its tries are
/// there when the word is clicked again.
pub(crate) struct Parked {
    pub(crate) recalling: Recalling,
    /// When the field closed.
    pub(crate) since: f64,
    /// The book it was read in, kept so its word can still be saved once the
    /// pane's run is gone.
    pub(crate) book: Option<BookId>,
}

#[derive(Default)]
pub struct State {
    runs: BTreeMap<PaneId, (DocId, Run)>,
    loose: HashMap<DocId, Spot>,
    /// The AI's card writer, once the app has one.
    cards: Option<Arc<dyn CardWriter>>,
    backs: Backs,
    /// The AI's judge of recalls, once the app has one.
    judge: Option<Arc<dyn Judge>>,
    /// The recall open in a Reactive pane, if any.
    recalling: Option<Recalling>,
    /// Recalls whose field closed, oldest first; kept for [`PARKED_SECS`].
    parked: Vec<Parked>,
    /// Recalls nobody answered, kept only while the app still owes their
    /// cards: they are written and kept, and nothing of them shows.
    writes: Vec<Recalling>,
    /// Card writes that failed, by word, kept while their line says so.
    failures: Vec<((PaneId, usize, usize), f64)>,
    /// What each place has spent of its hearts, in the book it is read in.
    pub(crate) hearts: Hearts,
}

impl State {
    pub(crate) fn set_cards(&mut self, cards: Arc<dyn CardWriter>) {
        self.cards = Some(cards);
    }

    pub(crate) fn set_judge(&mut self, judge: Arc<dyn Judge>) {
        self.judge = Some(judge);
    }

    pub(crate) fn judge(&self) -> Option<Arc<dyn Judge>> {
        self.judge.clone()
    }

    /// The recall open in `pane`, if any.
    pub fn recalling(&self, pane: PaneId) -> Option<&Recalling> {
        self.recalling.as_ref().filter(|r| r.pane == pane)
    }

    pub(crate) fn recalling_pane(&self) -> Option<PaneId> {
        self.recalling.as_ref().map(|r| r.pane)
    }

    pub(crate) fn recalling_mut(&mut self, pane: PaneId) -> Option<&mut Recalling> {
        self.recalling.as_mut().filter(|r| r.pane == pane)
    }

    /// Opens `recalling`, closing any other.
    pub(crate) fn open_recall(&mut self, recalling: Recalling) {
        self.recalling = Some(recalling);
    }

    pub(crate) fn take_recall(&mut self) -> Option<Recalling> {
        self.recalling.take()
    }

    /// Keeps `recalling` for later, its field closed.
    pub(crate) fn park(&mut self, recalling: Recalling, now: f64, book: Option<BookId>) {
        self.parked.push(Parked {
            recalling,
            since: now,
            book,
        });
    }

    /// Keeps `recalling` for later once its field has gone.
    pub(crate) fn resume_parked(
        &mut self,
        mut recalling: Recalling,
        now: f64,
        book: Option<BookId>,
    ) {
        recalling.settle_parked();
        self.park(recalling, now, book);
    }

    /// Takes the parked recall on `form` at `start` of `page` back out.
    pub(crate) fn unpark(
        &mut self,
        pane: PaneId,
        page: usize,
        start: usize,
        form: &str,
    ) -> Option<Recalling> {
        let at = self.parked.iter().position(|parked| {
            let word = &parked.recalling.word;
            parked.recalling.pane == pane
                && word.page == page
                && word.chars.start == start
                && word.form == form
        })?;
        Some(self.parked.remove(at).recalling)
    }

    /// Takes the parked recall on `page` at `start`, whatever it was read as:
    /// what *View* on a verdict's line asks for.
    pub(crate) fn unpark_at(
        &mut self,
        pane: PaneId,
        page: usize,
        start: usize,
    ) -> Option<Recalling> {
        let at = self
            .parked
            .iter()
            .position(|parked| at_word(&parked.recalling, pane, page, start))?;
        Some(self.parked.remove(at).recalling)
    }

    /// The open or parked recall on the word at `page`/`start`, to stop a card.
    pub(crate) fn recalling_at(
        &mut self,
        pane: PaneId,
        page: usize,
        at: usize,
    ) -> Option<&mut Recalling> {
        if self
            .recalling
            .as_ref()
            .is_some_and(|recalling| at_word(recalling, pane, page, at))
        {
            return self.recalling.as_mut();
        }
        self.parked
            .iter_mut()
            .find(|parked| at_word(&parked.recalling, pane, page, at))
            .map(|parked| &mut parked.recalling)
    }

    /// How many recalls wait without a field.
    pub fn parked_len(&self) -> usize {
        self.parked.len()
    }

    /// The book the `at`th parked recall was read in.
    pub(crate) fn parked_book(&self, at: usize) -> Option<BookId> {
        self.parked.get(at).and_then(|parked| parked.book)
    }

    /// The pane the `at`th parked recall belongs to.
    pub(crate) fn parked_pane(&self, at: usize) -> Option<PaneId> {
        self.parked.get(at).map(|parked| parked.recalling.pane)
    }

    /// The `at`th parked recall, to step its verdict and its card.
    pub(crate) fn parked_mut(&mut self, at: usize) -> Option<&mut Recalling> {
        self.parked.get_mut(at).map(|parked| &mut parked.recalling)
    }

    /// Drops the `at`th parked recall, handing it back.
    pub(crate) fn take_parked(&mut self, at: usize) -> Option<Recalling> {
        let parked = self.parked.remove(at);
        Some(parked.recalling)
    }

    /// Drops the recalls kept longer than [`PARKED_SECS`], handing them back
    /// so what they learned can be kept first.
    pub(crate) fn sweep_parked(&mut self, now: f64) -> Vec<Parked> {
        let mut kept = Vec::new();
        let mut live = Vec::with_capacity(self.parked.len());
        for parked in self.parked.drain(..) {
            match now - parked.since >= PARKED_SECS {
                true => kept.push(parked),
                false => live.push(parked),
            }
        }
        self.parked = live;
        self.hearts.age(now);
        kept
    }

    /// Every recall `pane` has: the open one, then those without a field.
    pub fn recalls(&self, pane: PaneId) -> Vec<&Recalling> {
        let open = self.recalling.as_ref().filter(|r| r.pane == pane);
        let parked = self
            .parked
            .iter()
            .filter(|parked| parked.recalling.pane == pane)
            .map(|parked| &parked.recalling);
        open.into_iter().chain(parked).collect()
    }

    /// The AI's writer with the backs it wrote before; none without one.
    pub(crate) fn writer(&self) -> Option<Writer> {
        let backs = self.backs.clone();
        self.cards.clone().map(|cards| {
            let cards = cards.snapshot().unwrap_or(cards);
            Writer { cards, backs }
        })
    }

    pub fn run(&self, pane: PaneId) -> Option<&Run> {
        self.runs.get(&pane).map(|(_, run)| run)
    }

    /// Every studying pane's run, by pane.
    pub fn runs(&self) -> impl Iterator<Item = (PaneId, &Run)> {
        self.runs.iter().map(|(pane, (_, run))| (*pane, run))
    }

    /// Whether study mode is on in `pane`.
    pub fn on(&self, pane: PaneId) -> bool {
        self.runs.contains_key(&pane)
    }

    /// Whether `pane` studies by recalling words, not by working a deck.
    pub fn reactive(&self, pane: PaneId) -> bool {
        self.run(pane).is_some_and(|run| run.mode == Mode::Reactive)
    }

    /// The first page `pane` may not pass, if one is locked.
    pub fn gate(&self, pane: PaneId) -> Option<usize> {
        self.run(pane)?.gate()
    }

    pub fn busy(&self) -> bool {
        let recalling = self.recalling.as_ref().is_some_and(Recalling::busy);
        let parked = self.parked.iter().any(|p| p.recalling.busy());
        // A card written for a field that has gone needs frames too.
        let writing = !self.writes.is_empty();
        recalling || parked || writing || self.runs.values().any(|(_, run)| run.busy())
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.runs.is_empty() && self.parked.is_empty() && self.writes.is_empty()
    }

    /// Keeps `recalling` for the card it still owes, with nothing of it on
    /// screen: the field went unanswered, so the place is let go.
    pub(crate) fn write_on(&mut self, mut recalling: Recalling) {
        recalling.orphan();
        self.writes.push(recalling);
    }

    /// The cards being written for fields that have gone, to list their work.
    pub(crate) fn writes(&self) -> impl Iterator<Item = &Recalling> {
        self.writes.iter()
    }

    /// Takes the card being written for a field that has gone, on the word at
    /// `page`/`at`: the field is open on it again, so its write goes with it.
    pub(crate) fn take_write(&mut self, pane: PaneId, page: usize, at: usize) -> Option<Recalling> {
        let found = self
            .writes
            .iter()
            .position(|recalling| at_word(recalling, pane, page, at))?;
        Some(self.writes.remove(found))
    }

    /// Moves every card write that failed onto its word, and forgets the ones
    /// whose line has gone: a failure is news for as long as its line lives.
    pub(crate) fn note_write_failures(&mut self, now: f64) {
        let open = self.recalling.iter_mut();
        let parked = self.parked.iter_mut().map(|parked| &mut parked.recalling);
        let mut failed = Vec::new();
        for recalling in open.chain(parked).chain(self.writes.iter_mut()) {
            if recalling.take_failed() {
                let word = &recalling.word;
                failed.push((recalling.pane, word.page, word.chars.start));
            }
        }
        self.failures.retain(|(_, at)| now - at < FAILURE_SECS);
        for (pane, page, at) in failed {
            self.note_write_failure(pane, page, at, now);
        }
    }

    /// Notes that the card for the word at `page`/`at` failed to write.
    pub(crate) fn note_write_failure(&mut self, pane: PaneId, page: usize, at: usize, now: f64) {
        self.failures.push(((pane, page, at), now));
    }

    /// Whether the card for the word at `page`/`at` failed to write.
    pub(crate) fn write_failure(&self, pane: PaneId, page: usize, at: usize) -> bool {
        self.failures
            .iter()
            .any(|(word, _)| *word == (pane, page, at))
    }

    /// A new ask for the card: what failed before is not news any more.
    pub(crate) fn forget_write_failure(&mut self, pane: PaneId, page: usize, at: usize) {
        self.failures.retain(|(word, _)| *word != (pane, page, at));
    }

    /// The card written for the word at `page`/`at`, if one is being written.
    pub(crate) fn write_at(
        &mut self,
        pane: PaneId,
        page: usize,
        at: usize,
    ) -> Option<&mut Recalling> {
        self.writes
            .iter_mut()
            .find(|recalling| at_word(recalling, pane, page, at))
    }

    /// Steps every card written for a field that has gone, through `step`,
    /// which says whether it moved and whether it still owes anything; one
    /// that owes nothing is dropped. Whether any of them moved.
    pub(crate) fn tick_writes(
        &mut self,
        mut step: impl FnMut(&mut Recalling) -> (bool, bool),
    ) -> bool {
        let mut moved = false;
        let mut at = 0;
        while let Some(recalling) = self.writes.get_mut(at) {
            let (stepped, owing) = step(recalling);
            moved |= stepped;
            match owing {
                true => at += 1,
                false => {
                    self.writes.remove(at);
                    moved = true;
                }
            }
        }
        moved
    }

    pub(crate) fn panes(&self) -> Vec<PaneId> {
        self.runs.keys().copied().collect()
    }

    pub(crate) fn doc(&self, pane: PaneId) -> Option<DocId> {
        self.runs.get(&pane).map(|(doc, _)| *doc)
    }

    pub(crate) fn run_mut(&mut self, pane: PaneId) -> Option<&mut Run> {
        self.runs.get_mut(&pane).map(|(_, run)| run)
    }

    pub(crate) fn start(&mut self, pane: PaneId, doc: DocId, run: Run) {
        self.runs.insert(pane, (doc, run));
    }

    pub(crate) fn stop(&mut self, pane: PaneId) -> bool {
        if self.recalling(pane).is_some() {
            self.recalling = None;
        }
        self.runs.remove(&pane).is_some()
    }

    pub(crate) fn loose(&self, doc: DocId) -> Option<&Spot> {
        self.loose.get(&doc)
    }

    pub(crate) fn set_loose(&mut self, doc: DocId, spot: Spot) {
        self.loose.insert(doc, spot);
    }

    /// Other panes' runs on the same book or document plan again.
    pub(crate) fn restale_others(&mut self, pane: PaneId) {
        let Some((doc, book)) = self.runs.get(&pane).map(|(d, r)| (*d, r.book)) else {
            return;
        };
        for (other, (their_doc, run)) in &mut self.runs {
            let same = *their_doc == doc || (book.is_some() && run.book == book);
            if *other != pane && same {
                run.restale();
            }
        }
    }
}

/// Whether `recalling` is the word at `page`/`start` of `pane`.
fn at_word(recalling: &Recalling, pane: PaneId, page: usize, start: usize) -> bool {
    let word = &recalling.word;
    recalling.pane == pane && word.page == page && word.chars.start == start
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::study_mode::recalling::Word;
    use mareader_study::mode::Key;

    fn brisk(page: usize) -> Recalling {
        brisk_in(PaneId(1), page)
    }

    fn brisk_in(pane: PaneId, page: usize) -> Recalling {
        let word = Word {
            key: Key::new("brisk", None),
            form: "brisk".to_owned(),
            sentence: "A brisk walk.".to_owned(),
            band: 4,
            page,
            chars: 2..7,
            spot: None,
        };
        Recalling::new(pane, word, None, String::new())
    }

    #[test]
    fn a_card_that_failed_is_news_until_its_line_goes() {
        let mut state = State::default();
        let (pane, page, at) = (PaneId(1), 2, 3);
        state.note_write_failure(pane, page, at, 10.0);
        assert!(state.write_failure(pane, page, at), "its line says so");
        assert!(!state.write_failure(pane, page, 4), "and names its word");
        state.note_write_failures(10.0 + FAILURE_SECS);
        assert!(!state.write_failure(pane, page, at), "the line has gone");
        state.note_write_failure(pane, page, at, 20.0);
        state.forget_write_failure(pane, page, at);
        assert!(!state.write_failure(pane, page, at), "a new ask forgets it");
    }

    #[test]
    fn a_word_opened_again_takes_back_the_write_it_left() {
        let mut state = State::default();
        state.write_on(brisk(0));
        assert!(
            state.take_write(PaneId(1), 0, 2).is_some(),
            "its card comes back"
        );
        assert!(state.take_write(PaneId(1), 0, 2).is_none(), "and only once");
        assert!(
            state.take_write(PaneId(2), 0, 2).is_none(),
            "another pane has none"
        );
    }

    #[test]
    fn a_parked_recall_comes_back_by_its_word() {
        let mut state = State::default();
        state.park(brisk(0), 10.0, None);
        state.park(brisk(1), 20.0, None);
        assert_eq!(state.parked_len(), 2);
        let back = state.unpark(PaneId(1), 1, 2, "brisk");
        assert_eq!(
            back.map(|r| r.word.page),
            Some(1),
            "its own word, not the first"
        );
        assert_eq!(state.parked_len(), 1, "and only that one came out");
        assert!(
            state.unpark(PaneId(2), 0, 2, "brisk").is_none(),
            "another pane has none"
        );
    }

    #[test]
    fn a_parked_recall_is_swept_after_an_hour() {
        let mut state = State::default();
        state.park(brisk(0), 100.0, None);
        state.park(brisk(1), 3900.0, None);
        let kept = state.sweep_parked(100.0 + PARKED_SECS);
        assert_eq!(kept.len(), 1, "the older one goes");
        assert_eq!(state.parked_len(), 1, "the newer one stays");
        assert_eq!(
            state.recalls(PaneId(1)).len(),
            1,
            "and it is still a recall"
        );
        let kept = state.sweep_parked(3900.0 + PARKED_SECS);
        assert_eq!(kept.len(), 1, "an hour is measured per recall");
        assert!(state.recalls(PaneId(1)).is_empty());
    }

    #[test]
    fn turning_the_mode_off_leaves_the_parked_recalls_where_they_are() {
        let mut state = State::default();
        state.park(brisk(0), 0.0, None);
        assert!(!state.is_empty(), "a parked word keeps the state ticking");
        // The mode ends here, and the parking outlives it.
        assert!(state.stop(PaneId(1)) || state.parked_len() == 1);
        assert_eq!(state.parked_len(), 1);
        let back = state.unpark(PaneId(1), 0, 2, "brisk");
        assert!(back.is_some(), "and comes back by its word");
        assert!(state.is_empty(), "nothing left to tick");
    }
}
