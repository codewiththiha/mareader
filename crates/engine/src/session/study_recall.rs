//! Reactive recall lifecycle, judgment and saved outcomes.
//!
//! `open` asks a word, `step` hears its judge and card, `dismiss` closes its
//! field (parking it), `settle` saves it; the ticks step the rest.

use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;

use mareader_library::{BookId, Cap, LearnedBy, Library, MeaningBy, NewWord, WordId, WordStatus};
use mareader_session::TextLayer;
use mareader_study::mode::{Done, Judge, Key, Outcome, Phase, Pos};
use mareader_workspace::PaneId;

use super::Session;
use crate::event::Event;
use crate::library::wall_ms;
use crate::study::words::{asked_at, read};
use crate::study_mode::backs::said;
use crate::study_mode::deck_job::Tags;
use crate::study_mode::sightings::{Read, sentence_of};
use crate::study_mode::{self as mode, Ask, Pending, Recalling, Word};
use crate::toast::Toast;
use crate::vocab::Vocab;

impl Session {
    /// Lets Reactive mode's AI judge recalls with `judge`.
    pub fn study_set_judge(&mut self, judge: Arc<dyn Judge>) {
        self.study_mode.set_judge(judge);
    }

    /// Does what the recall popover asks; whether anything changed.
    pub(crate) fn study_recall(
        &mut self,
        pane: PaneId,
        ask: Ask,
        now: f64,
    ) -> Result<bool, String> {
        match ask {
            Ask::Open { page, chars } => return self.study_recall_open(pane, page, chars, now),
            Ask::Resume { page, start } => return self.study_recall_resume(pane, page, start, now),
            Ask::Finish(outcome) => return self.study_recall_finish(pane, outcome),
            Ask::Close { secs } => return Ok(self.study_recall_dismiss(pane, now, secs)),
            Ask::Cancel => return Ok(self.study_recall_cancel(pane)),
            Ask::StopCard => return Ok(self.study_recall_stop_card(pane)),
            Ask::StopSense => return Ok(self.study_recall_stop_sense(pane)),
            Ask::Answer(_) | Ask::Again | Ask::Reveal => {}
        }
        let judge = self.study_mode.judge();
        let writer = self.study_mode.writer();
        let Some(recalling) = self.study_mode.recalling_mut(pane) else {
            return Ok(false);
        };
        let moved = match ask {
            // The judge is sent first, so its verdict never queues for a card.
            Ask::Answer(text) => {
                let sent = recalling.send(&text, judge);
                if sent {
                    recalling.want_back(writer.as_ref());
                }
                sent
            }
            Ask::Again => recalling.recall.again(),
            Ask::Reveal => {
                let was = recalling.recall.phase;
                recalling.recall.reveal();
                let moved = recalling.recall.phase != was;
                if moved {
                    // The card the reader reads, for the sense the judge named.
                    recalling.want_readable_back(writer.as_ref());
                }
                moved
            }
            Ask::Open { .. }
            | Ask::Resume { .. }
            | Ask::Finish(_)
            | Ask::Close { .. }
            | Ask::Cancel
            | Ask::StopCard
            | Ask::StopSense => false,
        };
        Ok(moved)
    }

    /// Opens a recall on the word at `chars` of `page`.
    fn study_recall_open(
        &mut self,
        pane: PaneId,
        page: usize,
        chars: Range<usize>,
        now: f64,
    ) -> Result<bool, String> {
        if !self.study_mode.reactive(pane) {
            return Err(mode::REACTIVE_ONLY.to_owned());
        }
        let layer = self
            .documents
            .layer(pane, page)
            .ok_or("That page has no text.")?;
        let asked = asked_at(&layer, page, chars).ok_or("No word is there.")?;
        let start = asked.chars.start;
        let around = sentence_around(&layer, &asked.chars);
        let sentence = around.unwrap_or(asked.context);
        let spot = crate::study::words::span(
            mareader_session::Selection::within(page, asked.chars.clone()),
            |_| Some(Arc::clone(&layer)),
        );
        let mut word = self.study_word(asked.word, sentence, page, asked.chars);
        word.spot = spot;
        let judge = self.study_mode.judge();
        let by = judge.as_ref().map(|judge| judge.by()).unwrap_or_default();
        let writer = self.study_mode.writer();
        let tag = self.vocab.ask_tag(&word.form, &word.sentence);
        if let Some(open) = self.study_mode.recalling_pane() {
            self.study_recall_park(open, now);
        }
        let book = self.study_mode.run(pane).and_then(|run| run.book);
        let place = (page, start);
        // A closed field leaves its word its tries and its verdict.
        let form = word.form.clone();
        if let Some(mut kept) = self.study_mode.unpark(pane, page, start, &form) {
            kept.resume();
            self.study_mode.open_recall(kept);
            return Ok(true);
        }
        // Every heart spent here: this place waits out the hour, and no other.
        if self.study_mode.hearts.spent_out(book, place) {
            return Ok(false);
        }
        let mut recalling = Recalling::new(pane, word, writer.clone(), by);
        // The tries are this place's own: the same word elsewhere starts whole.
        recalling.asks.0 = tag;
        look_up(&mut recalling, &mut self.dict);
        // Naming the word's sense is the reader's choice, and off by default.
        if !self.settings.study.mode.sense {
            recalling.without_sense();
        }
        recalling.warm_up(judge.as_deref(), writer.as_ref());
        self.study_mode.open_recall(recalling);
        Ok(true)
    }

    /// Opens the field again on the word whose verdict landed unread, as
    /// *View* on its line asks. A field already open on it is left as it is.
    fn study_recall_resume(
        &mut self,
        pane: PaneId,
        page: usize,
        start: usize,
        now: f64,
    ) -> Result<bool, String> {
        if !self.study_mode.reactive(pane) {
            return Err(mode::REACTIVE_ONLY.to_owned());
        }
        let same = |r: &&Recalling| r.word.page == page && r.word.chars.start == start;
        let elsewhere = self.study_mode.recalling(pane).is_some_and(|r| !same(&r));
        if elsewhere {
            self.study_recall_park(pane, now);
        }
        let Some(mut kept) = self.study_mode.unpark_at(pane, page, start) else {
            return Ok(false);
        };
        kept.resume();
        self.study_mode.open_recall(kept);
        Ok(true)
    }

    /// Stops the card the app is writing behind the field, at *Cancel* on
    /// its line; the word is owed it again at the next answer.
    fn study_recall_stop_card(&mut self, pane: PaneId) -> bool {
        // A card written for a field that has gone is the reader's to stop.
        if let Some(recalling) = self.study_mode.recalling_mut(pane) {
            return recalling.stop_card();
        }
        self.study_mode
            .writes_mut(pane)
            .map(|recalling| recalling.stop_card())
            .unwrap_or(false)
    }

    /// Stops the sense being named, at *Cancel* on its line; the next answer
    /// asks for it again.
    fn study_recall_stop_sense(&mut self, pane: PaneId) -> bool {
        if let Some(recalling) = self.study_mode.recalling_mut(pane) {
            return recalling.stop_sense();
        }
        self.study_mode
            .writes_mut(pane)
            .map(|recalling| recalling.stop_sense())
            .unwrap_or(false)
    }

    /// The word printed as `form`, keyed and banded by the levels.
    fn study_word(
        &mut self,
        form: String,
        sentence: String,
        page: usize,
        chars: Range<usize>,
    ) -> Word {
        let read = Read {
            norm: mareader_cefr::normalize(&form),
            form,
            sentence,
            chars: 0..0,
            spot: None,
        };
        let keys = read.keys();
        let found: HashMap<String, u8> = keys
            .iter()
            .cloned()
            .zip(self.vocab.bands(&keys))
            .filter_map(|(key, band)| Some((key, band?)))
            .collect();
        let band = read.band(&found);
        Word {
            key: Key::new(read.lemma(&found, band), None),
            form: read.form,
            sentence: read.sentence,
            band,
            page,
            chars,
            spot: None,
        }
    }

    /// Ends the recall with `outcome`, saving the word, when it may end so.
    fn study_recall_finish(&mut self, pane: PaneId, outcome: Outcome) -> Result<bool, String> {
        let Some(recalling) = self.study_mode.recalling(pane) else {
            return Ok(false);
        };
        let done = recalling
            .ending(outcome)
            .ok_or("The recall can't end that way now.")?;
        self.save_open_recall(pane, done);
        Ok(true)
    }

    /// Closes the recall; a revealed word is saved as missed first.
    ///
    /// The recall goes at once: the study mode itself is changing, so there
    /// is nothing to fade out.
    pub(super) fn study_recall_close(&mut self, pane: PaneId) -> bool {
        let Some(recalling) = self.study_mode.recalling(pane) else {
            return false;
        };
        if let Some(done) = recalling.ending(Outcome::Missed) {
            self.save_open_recall(pane, done);
            return true;
        }
        let book = self.study_mode.run(pane).and_then(|run| run.book);
        if let Some(recalling) = self.study_mode.take_recall() {
            self.forget_recall(&recalling, book);
        }
        true
    }

    /// Dismisses the recall: it fades out, then goes.
    ///
    /// Only the reader ends a recall: a verdict, a check, or an answer shown
    /// waits below the closed field until *Got it* or *Memorized* is pressed.
    pub(super) fn study_recall_dismiss(&mut self, pane: PaneId, now: f64, secs: f64) -> bool {
        let Some(recalling) = self.study_mode.recalling(pane) else {
            return false;
        };
        if recalling.closing() {
            return true;
        }
        // Work and verdicts outlive the field: it fades, they wait below it.
        let first = recalling.recall.attempts == 1
            && recalling.recall.verdict == Some(mareader_study::mode::Verdict::Correct);
        let done = Done {
            outcome: Outcome::Learning,
            attempts: recalling.recall.attempts,
            first_try: first,
        };
        let keep = recalling.keepable();
        if let Some(recalling) = self.study_mode.recalling_mut(pane) {
            match keep {
                true => recalling.begin_park(now, secs),
                false => recalling.begin_close(now, Pending::Abandoned(done), secs),
            }
        }
        if secs <= 0.0 {
            self.study_recall_settle(pane, now);
        }
        true
    }

    /// Closes `pane`'s field and keeps its recall under way without it.
    ///
    /// The verdict goes on; the word shows a ring until the reader comes back
    /// to it or an hour passes. A recall nobody answered is let go instead.
    pub(super) fn study_recall_park(&mut self, pane: PaneId, now: f64) -> bool {
        let Some(recalling) = self.study_mode.recalling(pane) else {
            return false;
        };
        if !recalling.keepable() {
            if let Some(let_go) = self.study_mode.take_recall().filter(Recalling::owing) {
                self.study_mode.write_on(let_go);
            }
            return true;
        }
        let book = self.study_mode.run(pane).and_then(|run| run.book);
        let Some(recalling) = self.study_mode.take_recall() else {
            return false;
        };
        self.study_mode.park(recalling, now, book);
        true
    }

    /// Stops `pane`'s verdict and card, spending no try; the field stays.
    pub(super) fn study_recall_cancel(&mut self, pane: PaneId) -> bool {
        let Some(recalling) = self.study_mode.recalling_mut(pane) else {
            return false;
        };
        recalling.cancel()
    }

    /// Settles a closing recall: it saves what it must, or waits without its
    /// field, then goes.
    pub(super) fn study_recall_settle(&mut self, pane: PaneId, now: f64) -> bool {
        let Some(recalling) = self.study_mode.take_recall() else {
            return false;
        };
        let Some(pending) = recalling.pending() else {
            return true;
        };
        if pending.parked() {
            let book = self.study_mode.run(pane).and_then(|run| run.book);
            self.study_mode.resume_parked(recalling, now, book);
            return true;
        }
        let Some(done) = pending.done() else {
            return true;
        };
        match pending {
            Pending::Abandoned(_) => {
                if !recalling.answers.is_empty() {
                    let book = self.study_mode.run(pane).and_then(|run| run.book);
                    self.keep_recall(pane, book, &recalling, done, true);
                } else if recalling.owing() {
                    // The place is let go; the card it was owed is not.
                    self.study_mode.write_on(recalling);
                }
            }
            Pending::Parked => {}
        }
        true
    }

    /// Saves `done` for the open recall's word and closes it.
    fn save_open_recall(&mut self, pane: PaneId, done: Done) {
        let Some(recalling) = self.study_mode.take_recall() else {
            return;
        };
        self.keep_recall(pane, None, &recalling, done, false);
    }

    /// Saves what `recalling` learned in its run, and in the library.
    ///
    /// `book` stands in when the pane has no run left; `preserve` keeps a
    /// status the word already had.
    fn keep_recall(
        &mut self,
        pane: PaneId,
        book: Option<BookId>,
        recalling: &Recalling,
        done: Done,
        preserve: bool,
    ) {
        let word = &recalling.word;
        let book = match self.study_mode.run_mut(pane) {
            Some(run) => {
                run.recalled
                    .push((word.page, word.chars.clone(), done.outcome));
                run.book
            }
            None => book,
        };
        if let Some(book) = book {
            let cap = self.settings.space.cap();
            save_word(
                &mut self.library.model,
                book,
                recalling,
                done,
                preserve,
                cap,
            );
        }
        if done.outcome == Outcome::Memorized {
            let said = format!("“{}” added to memorized.", recalling.word.key.lemma);
            self.emit(Event::Toast(Toast::info(said)));
        }
    }

    /// Takes in the open recall's back and verdict; whether anything moved.
    pub(super) fn tick_study_recall(&mut self, now: f64) -> bool {
        let swept = self.study_mode.sweep_parked(now);
        let mut changed = !swept.is_empty();
        for parked in &swept {
            self.forget_recall(&parked.recalling, parked.book);
        }
        changed |= self.tick_parked_recalls(now);
        changed |= self.tick_orphaned_writes();
        let ask = self.settings.study.mode.ask_memorize;
        let writer = self.study_mode.writer();
        let judge = self.study_mode.judge();
        let Some(pane) = self.study_mode.recalling_pane() else {
            return changed;
        };
        let Some(recalling) = self.study_mode.recalling_mut(pane) else {
            return changed;
        };
        let heard = hear(recalling, &mut self.vocab, &mut self.dict);
        recalling.ask_sense_when_classed(judge.as_deref(), recalling.asks.0.is_none());
        let (moved, done) = recalling.step(ask, writer.as_ref());
        // A result that lands with its field open is one the reader has read.
        recalling.seen |= recalling.shows_result();
        look_up(recalling, &mut self.dict);
        let spent = recalling.hearts_spent();
        let place = (recalling.word.page, recalling.word.chars.start);
        if let Some(done) = done {
            self.save_open_recall(pane, done);
        }
        let book = self.study_mode.run(pane).and_then(|run| run.book);
        self.study_mode.hearts.spend(book, place, spent, now);
        moved || heard || changed
    }

    /// Takes in the cards written for fields that have gone; whether any of
    /// them moved. One that owes nothing more is forgotten, having shown
    /// nothing all along.
    fn tick_orphaned_writes(&mut self) -> bool {
        let mut moved = false;
        let ask = self.settings.study.mode.ask_memorize;
        let writer = self.study_mode.writer();
        let judge = self.study_mode.judge();
        let mut at = 0;
        while at < self.study_mode.writes_len() {
            let Some(recalling) = self.study_mode.write_mut(at) else {
                break;
            };
            let heard = hear(recalling, &mut self.vocab, &mut self.dict);
            recalling.ask_sense_when_classed(judge.as_deref(), recalling.asks.0.is_none());
            let (stepped, _) = recalling.step(ask, writer.as_ref());
            look_up(recalling, &mut self.dict);
            let owing = recalling.owing();
            moved |= stepped || heard;
            if owing {
                at += 1;
            } else {
                self.study_mode.take_write(at);
                moved = true;
            }
        }
        moved
    }

    /// Takes in what the recalls without a field have written; whether any of
    /// them moved. One that finishes is saved and dropped.
    fn tick_parked_recalls(&mut self, now: f64) -> bool {
        let mut moved = false;
        let mut at = 0;
        while at < self.study_mode.parked_len() {
            let ask = self.settings.study.mode.ask_memorize;
            let writer = self.study_mode.writer();
            let judge = self.study_mode.judge();
            // No run: the word waits where it is, hearts and all.
            let Some(pane) = self.study_mode.parked_pane(at) else {
                break;
            };
            if self.study_mode.run(pane).is_none() {
                at += 1;
                continue;
            }
            let Some(recalling) = self.study_mode.parked_mut(at) else {
                break;
            };
            let heard = hear(recalling, &mut self.vocab, &mut self.dict);
            recalling.ask_sense_when_classed(judge.as_deref(), recalling.asks.0.is_none());
            let (stepped, done) = recalling.step(ask, writer.as_ref());
            look_up(recalling, &mut self.dict);
            let spent = recalling.hearts_spent();
            let place = (recalling.word.page, recalling.word.chars.start);
            moved |= stepped || heard;
            let book = self.study_mode.parked_book(at);
            self.study_mode.hearts.spend(book, place, spent, now);
            match done {
                Some(done) => {
                    moved = true;
                    let Some(recalling) = self.study_mode.take_parked(at) else {
                        break;
                    };
                    let pane = recalling.pane;
                    self.keep_recall(pane, book, &recalling, done, false);
                }
                None => at += 1,
            }
        }
        moved
    }

    /// Keeps what a recall swept from the background learned: tried, and left.
    ///
    /// A word whose answer was already shown is missed, however long it waited
    /// for its field to come back; any other keeps the status it had.
    pub(super) fn forget_recall(&mut self, recalling: &Recalling, book: Option<BookId>) {
        if recalling.answers.is_empty() {
            return;
        }
        let shown = recalling.recall.phase == Phase::Revealed;
        let first = recalling.recall.attempts == 1
            && recalling.recall.verdict == Some(mareader_study::mode::Verdict::Correct);
        let done = Done {
            outcome: match shown {
                true => Outcome::Missed,
                false => Outcome::Learning,
            },
            attempts: recalling.recall.attempts,
            first_try: first,
        };
        self.keep_recall(recalling.pane, book, recalling, done, !shown);
    }
}

/// Asks the dictionary the word's class once no other source named one.
fn look_up(recalling: &mut Recalling, dict: &mut crate::dict::Service) {
    if recalling.wants_dictionary() {
        recalling.asks.1 = dict.ask_class(&recalling.word.key.lemma);
        recalling.looked_up = true;
    }
}

/// Takes the tagger's and the dictionary's classes in, as they come.
fn hear(recalling: &mut Recalling, vocab: &mut Vocab, dict: &mut crate::dict::Service) -> bool {
    let mut heard = false;
    if let Some(tag) = recalling.asks.0.and_then(|t| vocab.take_tag(t)) {
        recalling.heard.tagger = tag.as_deref().and_then(Pos::of_tag);
        recalling.asks.0 = None;
        heard = true;
    }
    if let Some(class) = recalling.asks.1.and_then(|t| dict.take_class(t)) {
        recalling.heard.dictionary = class;
        recalling.asks.1 = None;
        heard = true;
    }
    heard
}

/// Saves a recalled word and where `book` showed it, with its tries.
///
/// The word's tries are then kept under `cap`, whatever book they came from.
fn save_word(
    model: &mut Library,
    book: BookId,
    recalling: &Recalling,
    done: Done,
    preserve: bool,
    cap: Cap,
) {
    let word = &recalling.word;
    let status = match done.outcome {
        Outcome::Learning => WordStatus::Learning,
        Outcome::Memorized => WordStatus::Memorized,
        Outcome::Missed => WordStatus::Missed,
    };
    let class = recalling.class().map(|p| p.name().to_owned());
    let id = WordId::of(&word.key.lemma, class.as_deref());
    let status = if preserve {
        model
            .word(id)
            .map_or(status, |existing| existing.status.value)
    } else {
        status
    };
    let meaning = recalling.card().map(|b| b.meaning.clone());
    let new = NewWord {
        lemma: word.key.lemma.clone(),
        pos: class,
        band: word.band,
        form: word.form.clone(),
        context: word.sentence.clone(),
        spot: word.spot,
        meaning_by: meaning.as_deref().and_then(|m| said(m, MeaningBy::Ai)),
        meaning: meaning.unwrap_or_default(),
        by: LearnedBy::Reactive,
        status,
        tries: done.attempts,
        first_try: done.first_try,
        answers: recalling.answers.clone(),
        synonyms: recalling
            .card()
            .map_or_else(Vec::new, |b| b.synonyms.clone()),
        usages: recalling.card().map_or_else(Vec::new, |b| {
            if b.usage.is_empty() {
                Vec::new()
            } else {
                vec![b.usage.clone()]
            }
        }),
    };
    if let Some(id) = model.record_word(book, new, wall_ms()) {
        model.cap_tries(id, cap);
    }
}

/// The whole sentence around page characters `chars`, as a card shows it.
fn sentence_around(layer: &TextLayer, chars: &Range<usize>) -> Option<String> {
    let (text, index) = read(layer);
    let at = index.iter().position(|i| *i == Some(chars.start))?;
    let full: String = text.iter().collect();
    Some(sentence_of(&full, at))
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    /// Room for every try the tests save, so the cap never trims them.
    const CAP: Cap = Cap {
        kept: 50,
        mode: mareader_library::CapMode::Even,
    };

    use mareader_library::{ContentId, DeviceId, Format, Measure, Opened, RecallAnswer};
    use mareader_study::mode::Written;

    use super::*;

    /// A library with one book and a recall of `quick` in it.
    fn recalling_once() -> (Library, BookId, Recalling) {
        let mut lib = Library::new(DeviceId(1));
        let book = lib.record_open(
            Opened {
                path: PathBuf::from("/cap.epub"),
                measure: Measure {
                    content: ContentId(2),
                    stamp: Default::default(),
                },
                format: Format::Epub,
                title: "A book".into(),
                author: None,
            },
            1_000,
        );
        let recall = Recalling::new(
            PaneId(1),
            Word {
                key: Key::new("quick", None),
                form: "quick".into(),
                sentence: "A quick walk.".into(),
                band: 4,
                page: 0,
                chars: 2..7,
                spot: Some(mareader_library::Spot::Blocks {
                    from: [1, 2],
                    to: [1, 7],
                }),
            },
            None,
            String::new(),
        );
        (lib, book, recall)
    }

    #[test]
    fn saving_a_recall_keeps_a_words_tries_under_the_cap() {
        let (mut lib, book, mut recall) = recalling_once();
        recall.back = Some(Written::default());
        let done = Done {
            outcome: Outcome::Learning,
            attempts: 1,
            first_try: false,
        };
        let cap = Cap {
            kept: 2,
            mode: mareader_library::CapMode::Oldest,
        };
        for n in 0..4 {
            recall.answers.push(RecallAnswer {
                text: format!("try {n}"),
                ..Default::default()
            });
            save_word(&mut lib, book, &recall, done, true, cap);
        }
        let seen = lib.sightings(book).into_iter().next().unwrap();
        assert_eq!(seen.recall_history.sessions.len(), 2, "the cap holds");
        let kept: Vec<&str> = seen
            .recall_history
            .sessions
            .values()
            .filter_map(|run| run.answers.last())
            .map(|answer| answer.text.as_str())
            .collect();
        assert_eq!(kept, ["try 2", "try 3"], "the oldest goes");
    }

    #[test]
    fn keeping_and_dismissing_sessions_preserves_answers_and_existing_status() {
        let (mut lib, book, mut recall) = recalling_once();
        recall.back = Some(Written {
            meaning: "fast".into(),
            synonyms: vec!["brisk".into()],
            usage: "A quick reply.".into(),
            ..Written::default()
        });
        recall.answers.push(RecallAnswer {
            text: "fast".into(),
            verdict: "Correct".into(),
            feedback: "Yes".into(),
        });
        let done = Done {
            outcome: Outcome::Memorized,
            attempts: 1,
            first_try: true,
        };
        save_word(&mut lib, book, &recall, done, false, CAP);
        recall.answers[0].text = "rapid".into();
        let dismissed = Done {
            outcome: Outcome::Learning,
            attempts: 1,
            first_try: false,
        };
        save_word(&mut lib, book, &recall, dismissed, true, CAP);
        let seen = lib.sightings(book).into_iter().next().unwrap();
        assert_eq!(seen.recall_history.sessions.len(), 2);
        assert_eq!(
            seen.location(),
            Some(mareader_library::Spot::Blocks {
                from: [1, 2],
                to: [1, 7]
            })
        );
        assert_eq!(seen.synonyms.value, ["brisk"]);
        assert_eq!(seen.usages.value, ["A quick reply."]);
        assert_eq!(
            lib.word(seen.word).unwrap().status.value,
            WordStatus::Memorized
        );
    }
}
