//! Reactive recall lifecycle, judgment and saved outcomes.
//!
//! Completed library recalls save the shaded word and attempt count; documents
//! outside the library are not persisted.

use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;

use mareader_library::{BookId, LearnedBy, Library, MeaningBy, NewWord, WordId, WordStatus};
use mareader_session::TextLayer;
use mareader_study::mode::{Done, Judge, Key, MAX_TRIES, Mode, Outcome, Phase, Pos};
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
            Ask::Finish(outcome) => return self.study_recall_finish(pane, outcome),
            Ask::Close { secs } => return Ok(self.study_recall_dismiss(pane, now, secs)),
            Ask::Cancel => return Ok(self.study_recall_cancel(pane)),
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
                    recalling.want_back(writer.as_ref());
                }
                moved
            }
            Ask::Open { .. } | Ask::Finish(_) | Ask::Close { .. } | Ask::Cancel => false,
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
        let reactive = self
            .study_mode
            .run(pane)
            .is_some_and(|r| r.mode == Mode::Reactive);
        if !reactive {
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
        let by = self.study_mode.judge().map(|j| j.by()).unwrap_or_default();
        let writer = self.study_mode.writer();
        let tag = self.vocab.ask_tag(&word.form, &word.sentence);
        if let Some(open) = self.study_mode.recalling_pane() {
            self.study_recall_park(open, now);
        }
        let book = self.study_mode.run(pane).and_then(|run| run.book);
        let lemma = word.key.lemma.clone();
        // Every heart spent: the word waits out the hour, here or elsewhere.
        let spent = self.study_mode.spent_hearts(book, &lemma);
        if spent >= MAX_TRIES {
            return Ok(false);
        }
        // A word whose field closed comes back with its tries and its verdict.
        let form = word.form.clone();
        if let Some(mut kept) = self.study_mode.unpark(pane, page, start, &form) {
            kept.resume();
            self.study_mode.open_recall(kept);
            return Ok(true);
        }
        let mut recalling = Recalling::new(pane, word, writer, by);
        // The word's hearts are the word's, wherever it is tried in the book.
        recalling.recall.attempts = spent;
        recalling.asks.0 = tag;
        look_up(&mut recalling, &mut self.dict);
        self.study_mode.open_recall(recalling);
        Ok(true)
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
        self.study_recall_save(pane, done);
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
        match recalling.ending(Outcome::Missed) {
            Some(done) => self.study_recall_save(pane, done),
            None => {
                let book = self.study_mode.run(pane).and_then(|run| run.book);
                if let (Some(book), Some(recalling)) = (book, self.study_mode.take_recall())
                    && !recalling.answers.is_empty()
                {
                    let first = recalling.recall.attempts == 1
                        && recalling.recall.verdict == Some(mareader_study::mode::Verdict::Correct);
                    let done = Done {
                        outcome: Outcome::Learning,
                        attempts: recalling.recall.attempts,
                        first_try: first,
                    };
                    keep(&mut self.library.model, book, &recalling, done, true);
                }
            }
        }
        true
    }

    /// Dismisses the recall: it fades out, then goes.
    ///
    /// The save waits until the closing settles, so the word is kept even
    /// though the surface is still on its way out.
    pub(super) fn study_recall_dismiss(&mut self, pane: PaneId, now: f64, secs: f64) -> bool {
        let Some(recalling) = self.study_mode.recalling(pane) else {
            return false;
        };
        if recalling.closing() {
            return true;
        }
        // A revealed word is done: it is saved and the surface fades out.
        if let Some(done) = recalling.ending(Outcome::Missed) {
            if let Some(recalling) = self.study_mode.recalling_mut(pane) {
                recalling.begin_close(now, Pending::Ended(done), secs);
            }
            if secs <= 0.0 {
                // Motion is off: the recall goes at once, with no in-between.
                self.study_recall_settle(pane, now);
            }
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
    /// The verdict and the card go on; the word shows a ring until the reader
    /// comes back to it or an hour passes.
    pub(super) fn study_recall_park(&mut self, pane: PaneId, now: f64) -> bool {
        let Some(recalling) = self.study_mode.recalling(pane) else {
            return false;
        };
        if !recalling.keepable() {
            self.study_mode.take_recall();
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
            Pending::Ended(_) => {
                let word = &recalling.word;
                let run = self.study_mode.run_mut(pane);
                let book = run.and_then(|r| {
                    r.recalled
                        .push((word.page, word.chars.clone(), done.outcome));
                    r.book
                });
                if let Some(book) = book {
                    keep(&mut self.library.model, book, &recalling, done, false);
                }
                if done.outcome == Outcome::Memorized {
                    let said = format!("“{}” added to memorized.", recalling.word.key.lemma);
                    self.emit(Event::Toast(Toast::info(said)));
                }
            }
            Pending::Abandoned(_) => {
                let book = self.study_mode.run(pane).and_then(|run| run.book);
                if let Some(book) = book
                    && !recalling.answers.is_empty()
                {
                    keep(&mut self.library.model, book, &recalling, done, true);
                }
            }
            Pending::Parked => {}
        }
        true
    }

    /// Saves `done` for the open recall's word and closes it.
    fn study_recall_save(&mut self, pane: PaneId, done: Done) {
        let Some(recalling) = self.study_mode.take_recall() else {
            return;
        };
        self.keep_recall(pane, &recalling, done, false);
    }

    /// Saves `done` for `recalling`, wherever its field is.
    fn keep_recall(&mut self, pane: PaneId, recalling: &Recalling, done: Done, preserve: bool) {
        self.keep_recall_in(pane, None, recalling, done, preserve);
    }

    /// Saves `done` for `recalling`, in `fallback`'s book when its pane has no
    /// run left to ask.
    fn keep_recall_in(
        &mut self,
        pane: PaneId,
        fallback: Option<BookId>,
        recalling: &Recalling,
        done: Done,
        preserve: bool,
    ) {
        let word = &recalling.word;
        let run = self.study_mode.run_mut(pane);
        let book = match run {
            Some(r) => {
                r.recalled
                    .push((word.page, word.chars.clone(), done.outcome));
                r.book
            }
            None => fallback,
        };
        if let Some(book) = book {
            keep(&mut self.library.model, book, recalling, done, preserve);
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
        let ask = self.settings.study.mode.ask_memorize;
        let writer = self.study_mode.writer();
        let Some(pane) = self.study_mode.recalling_pane() else {
            return changed;
        };
        let Some(recalling) = self.study_mode.recalling_mut(pane) else {
            return changed;
        };
        let heard = hear(recalling, &mut self.vocab, &mut self.dict);
        let (moved, done) = recalling.step(ask, writer.as_ref());
        // The result landed with its field open, so the reader saw it.
        if matches!(
            recalling.recall.phase,
            Phase::Result | Phase::Ask | Phase::Revealed
        ) {
            recalling.seen = true;
        }
        look_up(recalling, &mut self.dict);
        let spent = (recalling.hearts(), recalling.word.key.lemma.clone());
        if let Some(done) = done {
            self.study_recall_save(pane, done);
        }
        if spent.0 > 0 {
            let book = self.study_mode.run(pane).and_then(|run| run.book);
            self.study_mode.spend_hearts(book, &spent.1, spent.0, now);
        }
        moved || heard || changed
    }

    /// Takes in what the recalls without a field have written; whether any of
    /// them moved. One that finishes is saved and dropped.
    fn tick_parked_recalls(&mut self, now: f64) -> bool {
        let mut moved = false;
        let mut at = 0;
        while at < self.study_mode.parked_len() {
            let ask = self.settings.study.mode.ask_memorize;
            let writer = self.study_mode.writer();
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
            let (stepped, done) = recalling.step(ask, writer.as_ref());
            look_up(recalling, &mut self.dict);
            let spent = (recalling.hearts(), recalling.word.key.lemma.clone());
            moved |= stepped || heard;
            if spent.0 > 0 {
                let book = self.study_mode.parked_book(at);
                self.study_mode.spend_hearts(book, &spent.1, spent.0, now);
            }
            match done {
                Some(done) => {
                    moved = true;
                    let Some(recalling) = self.study_mode.take_parked(at) else {
                        break;
                    };
                    let pane = recalling.pane;
                    self.keep_recall(pane, &recalling, done, false);
                }
                None => at += 1,
            }
        }
        moved
    }

    /// Keeps what a recall swept from the background learned: tried, and left.
    pub(super) fn forget_recall(&mut self, recalling: &Recalling, book: Option<BookId>) {
        if recalling.answers.is_empty() {
            return;
        }
        let first = recalling.recall.attempts == 1
            && recalling.recall.verdict == Some(mareader_study::mode::Verdict::Correct);
        let done = Done {
            outcome: Outcome::Learning,
            attempts: recalling.recall.attempts,
            first_try: first,
        };
        self.keep_recall_in(recalling.pane, book, recalling, done, true);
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

/// Keeps a recalled word and where `book` showed it, with its tries.
fn keep(model: &mut Library, book: BookId, recalling: &Recalling, done: Done, preserve: bool) {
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
    let meaning = recalling.back.as_ref().map(|b| b.meaning.clone());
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
            .back
            .as_ref()
            .map_or_else(Vec::new, |b| b.synonyms.clone()),
        usages: recalling.back.as_ref().map_or_else(Vec::new, |b| {
            if b.usage.is_empty() {
                Vec::new()
            } else {
                vec![b.usage.clone()]
            }
        }),
    };
    model.record_word(book, new, wall_ms());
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

    use mareader_library::{ContentId, DeviceId, Format, Measure, Opened, RecallAnswer};
    use mareader_study::mode::Written;

    use super::*;

    #[test]
    fn keeping_and_dismissing_sessions_preserves_answers_and_existing_status() {
        let mut lib = Library::new(DeviceId(1));
        let book = lib.record_open(
            Opened {
                path: PathBuf::from("/recall.epub"),
                measure: Measure {
                    content: ContentId(1),
                    stamp: Default::default(),
                },
                format: Format::Epub,
                title: "A book".into(),
                author: None,
            },
            1_000,
        );
        let mut recall = Recalling::new(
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
        keep(&mut lib, book, &recall, done, false);
        recall.answers[0].text = "rapid".into();
        let dismissed = Done {
            outcome: Outcome::Learning,
            attempts: 1,
            first_try: false,
        };
        keep(&mut lib, book, &recall, dismissed, true);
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
