//! Reactive recall state, hints, answers, and judgment jobs.
//!
//! Only one recall is open; failed judgments preserve the answer for retry,
//! and closing cancels outstanding jobs.

use std::ops::Range;
use std::sync::Arc;

use mareader_cefr::Ticket as TagTicket;
use mareader_dict::Ticket as ClassTicket;
use mareader_library::RecallAnswer;
use mareader_settings::{TaskId, no_model};
use mareader_study::mode::{
    About, Attempt, CardJob, Classes, Done, Judge, JudgeJob, Key, MAX_TRIES, Outcome, Phase, Pos,
    PriorAttempt, Recall, SenseJob, Verdict, Wanted, Written,
};
use mareader_workspace::PaneId;

use super::backs::Writer;

/// Ticks a sense pass waits for the word's class before asking without it.
const SENSE_WAIT: u8 = 2;

/// What the recall popover asks.
#[derive(Clone, Debug, PartialEq)]
pub enum Ask {
    /// Opens a recall on the word at `chars` of `page`.
    Open { page: usize, chars: Range<usize> },
    /// Sends an answer to be judged.
    Answer(String),
    /// Back to the answer box after a miss, or after the judge failed.
    Again,
    /// "I don't know", or "Show answer" after a miss.
    Reveal,
    /// Stops the verdict and the card; no try is spent and the field stays.
    Cancel,
    /// Opens the field again on a word whose verdict landed unread.
    Resume { page: usize, start: usize },
    /// Stops the card written behind the field; owed again at the next answer.
    StopCard,
    /// Stops the sense named before an answer; asked again at the next one.
    StopSense,
    /// Ends it: memorized or learning once correct, missed once revealed.
    Finish(Outcome),
    /// Closes it; `secs` is how long it may fade out before it goes.
    ///
    /// Zero closes it at once, which is what a client with motion off asks
    /// for and what a script means by "close".
    Close {
        /// How long the closing may take, in seconds.
        secs: f64,
    },
}

/// What still has to happen when a closing recall settles.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pending {
    /// The recall was left; what it learned is kept.
    Abandoned(Done),
    /// The field closed with work under way: the recall waits without it.
    Parked,
}

impl Pending {
    /// The outcome the recall leaves behind; none while it goes on without
    /// its field.
    pub fn done(&self) -> Option<Done> {
        match self {
            Pending::Abandoned(done) => Some(*done),
            Pending::Parked => None,
        }
    }

    /// Whether the work goes on after the field goes.
    pub fn parked(&self) -> bool {
        matches!(self, Pending::Parked)
    }
}

/// The word a recall asks about, where the page shows it.
#[derive(Clone, Debug, PartialEq)]
pub struct Word {
    pub key: Key,
    /// As printed.
    pub form: String,
    pub sentence: String,
    pub band: u8,
    pub page: usize,
    pub chars: Range<usize>,
    pub spot: Option<mareader_library::Spot>,
}

impl Word {
    /// The card asked for this word: its sentence, and the sense the judge
    /// named for it when it named one.
    fn wanted(&self, sense: Option<String>) -> Wanted {
        Wanted {
            key: self.key.clone(),
            form: self.form.clone(),
            sentence: self.sentence.clone(),
            sense,
        }
    }
}

/// One recall: a word, its question, its judgment and its card.
///
/// Its life runs `Input` to judged to `Result`/`Ask`/`Revealed`, then ends
/// one of three ways: saved, canceled with no try spent, or parked.
pub struct Recalling {
    pub pane: PaneId,
    pub word: Word,
    pub recall: Recall,
    /// The last answer sent, kept when the judge fails.
    pub answer: String,
    /// Judged answers in this recall, in the order sent.
    pub answers: Vec<RecallAnswer>,
    /// Why the judge failed, while the popover says so.
    pub failure: Option<String>,
    /// The word's back once written; none while it is, or when it can't be.
    pub back: Option<Written>,
    /// Who judges, as the popover names them while it waits.
    pub by: String,
    /// The tagger's and the dictionary's classes, as they answer.
    pub heard: Classes,
    /// Their asks while out: the tagger's, then the dictionary's.
    pub(crate) asks: (Option<TagTicket>, Option<ClassTicket>),
    /// The dictionary was asked; it is asked once at most.
    pub(crate) looked_up: bool,
    /// The sense the word has here, named from the word and its sentence
    /// alone before any answer. The card the reveal shows and the grade both
    /// come from it, so neither bends to what the reader wrote.
    sense: Option<String>,
    /// The reader asked for no sense pass: the card and the judge read the
    /// sentence themselves, and no sense is named before an answer.
    sense_off: bool,
    /// The sense being named, and whether naming it was given up.
    sense_job: Option<Box<SenseJob>>,
    sense_failed: bool,
    /// The sense is owed at the open, asked once the word's class is known.
    sense_wanted: bool,
    /// Ticks spent waiting for that class, so a slow one never holds it.
    sense_wait: u8,
    /// Whether the word's card was asked for, plain or taken from the cache.
    asked: bool,
    /// The sense a card was last asked for, if any: one at a time, and none
    /// twice.
    sense_asked: Option<String>,
    /// A card for the judge's sense is owed: a plain one was still out when
    /// the sense arrived.
    sense_owed: bool,
    /// The card set aside while one for the judge's sense is written: the
    /// word keeps a meaning while the better one is on its way.
    held: Option<Written>,
    /// The back being written: whose cache it goes in, the sense it was asked
    /// for, and the job.
    back_job: Option<(String, Option<String>, Box<CardJob>)>,
    /// The cache missed: the back is asked for the moment the recall needs it,
    /// not at the open, so a recall that never answers costs no request and
    /// the judge the reader waits on never queues behind a card's write.
    back_owed: bool,
    judging: Option<Box<JudgeJob>>,
    /// Whether the reader has seen its result: a verdict that landed in front
    /// of them, or a field opened again on it.
    pub seen: bool,
    /// When the dismissal began and how long it may take, if closing.
    closing: Option<(f64, f64)>,
    /// What still has to happen once the closing settles.
    pending: Option<Pending>,
}

impl Recalling {
    /// A recall on `word`, its back taken from `writer`'s cache or asked for.
    pub(crate) fn new(pane: PaneId, word: Word, writer: Option<Writer>, by: String) -> Self {
        let mut recalling = Self {
            pane,
            word,
            recall: Recall::default(),
            answer: String::new(),
            answers: Vec::new(),
            failure: None,
            back: None,
            by,
            heard: Classes::default(),
            asks: (None, None),
            looked_up: false,
            sense: None,
            sense_off: false,
            sense_job: None,
            sense_failed: false,
            sense_wanted: false,
            sense_wait: 0,
            asked: false,
            sense_asked: None,
            sense_owed: false,
            held: None,
            back_job: None,
            back_owed: false,
            judging: None,
            seen: false,
            closing: None,
            pending: None,
        };
        if let Some(writer) = writer {
            let id = writer.cards.id();
            recalling.back = writer.backs.get(&id, &recalling.word.wanted(None));
            recalling.asked = recalling.back.is_some();
            recalling.back_owed = !recalling.asked;
        }
        recalling
    }

    /// The reader asked for no sense pass: nothing is named before an answer,
    /// and the card and the judge read the sentence themselves.
    pub(crate) fn without_sense(&mut self) {
        self.sense_off = true;
    }

    /// Asks at the open for what the recall will need. With a sense pass it
    /// names the word's sense first and the card follows it; without one the
    /// card is asked for now, so it is ready before the reader answers.
    pub(crate) fn warm_up(&mut self, judge: Option<&dyn Judge>, writer: Option<&Writer>) {
        if self.sense_off {
            self.want_back(writer);
            return;
        }
        self.want_sense();
        if self.asks.0.is_none() {
            self.ask_sense(judge);
        }
    }

    /// Asks for the word's card at its first answer, so a word memorized on
    /// the first try still reaches Space with a meaning. The sense the word has
    /// here is already known, so the card is asked for that sense at once.
    /// Asked once; a card in the cache is taken with nothing asked.
    pub(crate) fn want_back(&mut self, writer: Option<&Writer>) {
        if self.asked || self.back_job.is_some() {
            return;
        }
        // The sense is on its way: the card is asked for it, not asked twice.
        if self.sense_job.is_some() || self.sense_wanted {
            self.back_owed = true;
            return;
        }
        self.asked = true;
        self.back_owed = false;
        let sense = self.sense.clone();
        self.ask(writer, sense);
    }

    /// Wants the sense pass at the open, asked on the tick that knows the
    /// word's class.
    pub(crate) fn want_sense(&mut self) {
        self.sense_wanted = true;
    }

    /// Asks the sense pass once the tagger has named the word's class, or
    /// after [`SENSE_WAIT`] ticks without one, so a slow tagger never holds it.
    pub(crate) fn ask_sense_when_classed(&mut self, judge: Option<&dyn Judge>, classed: bool) {
        if !self.sense_wanted || self.sense_off {
            return;
        }
        self.sense_wait = self.sense_wait.saturating_add(1);
        if classed || self.sense_wait > SENSE_WAIT {
            self.sense_wanted = false;
            self.ask_sense(judge);
        }
    }

    /// Whether a sense is named already, is on its way, or was given up on.
    fn sense_settled(&self) -> bool {
        self.sense.is_some() || self.sense_job.is_some() || self.sense_failed
    }

    /// Asks for the sense the word has here, from the word and its sentence
    /// alone, before the reader answers. Called at the open, so the sense is
    /// usually named by the time an answer is: the judge grades against it and
    /// the card is written for it.
    pub(crate) fn ask_sense(&mut self, judge: Option<&dyn Judge>) {
        if self.sense_off || self.sense_settled() {
            return;
        }
        let Some(judge) = judge else {
            return;
        };
        let about = About {
            form: self.word.form.clone(),
            lemma: self.word.key.lemma.clone(),
            sentence: self.word.sentence.clone(),
            pos: self.class(),
        };
        self.sense_job = judge.sense(about);
    }

    /// Asks for the card the reader is about to read, for the sense the judge
    /// named when it named one. Asked once for a sense, and the card the word
    /// already has is set aside while this one is written, so the reader never
    /// reads one sense and then another.
    pub(crate) fn want_readable_back(&mut self, writer: Option<&Writer>) {
        let sense = self
            .sense
            .clone()
            .filter(|s| self.sense_asked.as_ref() != Some(s));
        let Some(sense) = sense else {
            self.want_back(writer);
            return;
        };
        if self.back_job.is_some() {
            // A card is already out: this one follows it.
            self.sense_owed = true;
            return;
        }
        self.sense_owed = false;
        self.asked = true;
        self.back_owed = false;
        self.held = self.back.take();
        self.ask(writer, Some(sense));
    }

    /// Asks `writer` for the card, taking a cached one when there is one.
    fn ask(&mut self, writer: Option<&Writer>, sense: Option<String>) {
        let Some(writer) = writer else {
            return;
        };
        let id = writer.cards.id();
        let wanted = self.word.wanted(sense);
        self.sense_asked = wanted.sense.clone();
        match writer.backs.get(&id, &wanted) {
            Some(back) => {
                self.back = Some(back);
                self.held = None;
            }
            None => {
                let said = wanted.sense.clone();
                self.back_job = Some((id, said, writer.cards.write(vec![wanted])));
            }
        }
    }

    /// Sends `answer` to `judge`; false when there is nothing to send.
    pub(crate) fn send(&mut self, answer: &str, judge: Option<Arc<dyn Judge>>) -> bool {
        if !self.recall.check(answer) {
            return false;
        }
        self.answer = answer.trim().to_owned();
        self.failure = None;
        let Some(judge) = judge else {
            self.recall.failed();
            self.failure = Some(no_model(TaskId::StudyJudge));
            return true;
        };
        self.sense_wanted = false;
        self.ask_sense(Some(judge.as_ref()));
        let attempt = Attempt {
            form: self.word.form.clone(),
            lemma: self.word.key.lemma.clone(),
            sentence: self.word.sentence.clone(),
            answer: self.answer.clone(),
            pos: self.class(),
            sense: self.sense.clone(),
            prior: self.prior_attempts(),
        };
        self.judging = Some(judge.judge(attempt));
        true
    }

    /// Takes in the back and the verdict: whether anything moved, and the
    /// finished recall when a correct verdict ends it at once.
    pub(crate) fn step(&mut self, ask: bool, writer: Option<&Writer>) -> (bool, Option<Done>) {
        let mut moved = false;
        let named = self.sense_job.as_mut().and_then(|job| job.take());
        if let Some(named) = named {
            self.sense_job = None;
            moved = true;
            match named {
                Ok(sense) if !sense.trim().is_empty() => {
                    self.sense = Some(sense);
                    // A card asked before the sense asks again; a held one now.
                    if self.asked || self.back_owed {
                        self.want_readable_back(writer);
                    }
                }
                _ => {
                    self.sense_failed = true;
                    // No sense is coming: the card the word is owed goes plain.
                    if self.back_owed {
                        self.want_back(writer);
                    }
                }
            }
        }
        let landed = self.back_job.as_mut().and_then(|(_, _, job)| job.take());
        if let Some(answer) = landed {
            let (id, said) = match self.back_job.take() {
                Some((id, said, _)) => (id, said),
                None => (String::new(), None),
            };
            moved = true;
            let back = answer
                .ok()
                .and_then(|backs| backs.into_iter().next().flatten());
            if let (Some(back), Some(writer)) = (&back, writer) {
                writer.backs.put(&id, &self.word.wanted(said), back.clone());
            }
            // Nothing written never takes the card the reader already has.
            match back {
                Some(back) => {
                    self.back = Some(back);
                    self.held = None;
                }
                None if self.back.is_none() => self.back = self.held.take(),
                None => {}
            }
            // The sense's card follows the plain one it waited on.
            if self.sense_owed {
                self.want_readable_back(writer);
            }
        }
        let Some(judged) = self.judging.as_mut().and_then(|job| job.take()) else {
            return (moved, None);
        };
        self.judging = None;
        match judged {
            Ok(j) => {
                let verdict = match j.verdict {
                    mareader_study::mode::Verdict::Correct => "Correct",
                    mareader_study::mode::Verdict::Close => "Close",
                    mareader_study::mode::Verdict::Wrong => "Wrong",
                };
                self.answers.push(RecallAnswer {
                    text: self.answer.clone(),
                    verdict: verdict.to_owned(),
                    feedback: j.feedback.clone(),
                });
                let done = self.recall.judged(j.verdict, j.feedback, ask);
                self.hear_sense(j.sense, writer);
                (true, done)
            }
            Err(failure) => {
                self.recall.failed();
                self.failure = Some(failure.said());
                (true, None)
            }
        }
    }

    /// The class the word is kept under: its back's, else the tagger's,
    /// else the dictionary's.
    pub fn class(&self) -> Option<Pos> {
        let ai = self.card().and_then(|b| b.pos);
        Classes { ai, ..self.heard }.class()
    }

    /// The card the word keeps: the one shown, or the one set aside while a
    /// card for the judge's sense is written.
    pub fn card(&self) -> Option<&Written> {
        self.back.as_ref().or(self.held.as_ref())
    }

    /// Keeps the sense the judge named, when no pass named one: a judge that
    /// failed to be asked still leaves the word a sense, and a miss may be
    /// given up for lost, so *I don't know* shows its card rather than wait.
    fn hear_sense(&mut self, sense: Option<String>, writer: Option<&Writer>) {
        // Nobody asked for a sense: the judge's own reading is not passed on,
        // so it can neither hold a card back nor ask for a second one.
        if self.sense_off || self.sense.is_some() {
            return;
        }
        let Some(named) = sense.filter(|sense| !sense.trim().is_empty()) else {
            return;
        };
        self.sense = Some(named);
        let missed = matches!(self.recall.phase, Phase::Result | Phase::Revealed);
        if missed {
            self.want_readable_back(writer);
        }
    }

    /// The sense the word has here, once one was named.
    pub fn sense(&self) -> Option<&str> {
        self.sense.as_deref()
    }

    /// The tries already judged here, oldest first, for the judge's next look.
    fn prior_attempts(&self) -> Vec<PriorAttempt> {
        self.answers
            .iter()
            .filter_map(|a| {
                Some(PriorAttempt {
                    answer: a.text.clone(),
                    verdict: Verdict::parse(&a.verdict)?,
                    feedback: a.feedback.clone(),
                })
            })
            .collect()
    }

    /// Whether the dictionary is the one source left to ask: the tagger
    /// and the back are in and named no class, and it was not yet asked.
    pub(crate) fn wants_dictionary(&self) -> bool {
        let others_done = self.asks.0.is_none() && !self.writing_back() && !self.back_owed;
        others_done && self.class().is_none() && !self.looked_up
    }

    /// The hearts the word has spent; giving up for lost spends the rest.
    pub fn hearts_spent(&self) -> u8 {
        match self.recall.phase == Phase::Revealed {
            true => MAX_TRIES,
            false => self.recall.attempts,
        }
    }

    /// The hearts the word has left, as its ring counts them.
    pub fn hearts_left(&self) -> u8 {
        MAX_TRIES.saturating_sub(self.hearts_spent())
    }

    /// Whether its result is in front of the reader: a verdict, a word to
    /// memorize, or the answer revealed.
    pub fn shows_result(&self) -> bool {
        matches!(
            self.recall.phase,
            Phase::Result | Phase::Ask | Phase::Revealed
        )
    }

    /// Whether closing the field leaves something to come back to: a try
    /// spent, or a verdict to read. A card the app is writing on its own is
    /// not: the reader never asked for that place, and a field reopened on an
    /// empty recall would say nothing.
    pub fn keepable(&self) -> bool {
        self.recall.attempts > 0 || self.recall.phase != Phase::Input
    }

    /// Stops the check that is out, and nothing else, for the cross that says
    /// so. The card and the sense are the app's own work on the word, owed to
    /// the reader either way, so they go on unwatched.
    ///
    /// No try is spent; the answer stays for another go.
    pub(crate) fn cancel(&mut self) -> bool {
        let checking = self.judging.take().is_some();
        self.recall.cancel();
        checking
    }

    /// The field has gone: the surface is over, its work goes on.
    pub(crate) fn settle_parked(&mut self) {
        self.closing = None;
        self.pending = None;
        self.recall.reopen();
    }

    /// Open again after the field closed, with its tries and its verdict.
    pub(crate) fn resume(&mut self) {
        self.closing = None;
        self.pending = None;
        self.seen = true;
        self.recall.reopen();
    }

    /// Whether a back or a verdict is still coming.
    pub fn busy(&self) -> bool {
        self.back_job.is_some() || self.judging.is_some()
    }

    /// Whether the app still owes the word a card: one being written, or the
    /// sense it is written for being named. The reader waits on nothing.
    pub fn owing(&self) -> bool {
        self.back_job.is_some() || self.sense_job.is_some()
    }

    /// Lets the field go and keeps the app's work: no check is left to stop,
    /// and the card and the sense go on unwatched.
    pub(crate) fn orphan(&mut self) {
        self.judging = None;
        self.closing = None;
        self.pending = None;
        self.recall.cancel();
    }

    /// Whether the judge's verdict is in, the field open or closed: the
    /// answer the reader gave was read. A right answer asks whether to keep
    /// it, so its verdict is in on `Phase::Ask` as a miss's is on `Result`.
    pub fn checked(&self) -> bool {
        self.recall.verdict.is_some()
    }

    /// Stops the card being written behind the field, as *Cancel* on its
    /// line asks. The word is owed it again at the next answer or reveal.
    pub(crate) fn stop_card(&mut self) -> bool {
        let writing = self.back_job.take().is_some();
        if writing {
            self.asked = false;
            self.back_owed = false;
            self.sense_owed = false;
        }
        writing
    }

    /// Stops the sense being named, as *Cancel* on its line asks. Nothing is
    /// given up on: the next answer asks for it again.
    pub(crate) fn stop_sense(&mut self) -> bool {
        let naming = self.sense_job.take().is_some();
        if naming {
            self.sense_wanted = false;
        }
        naming
    }

    /// Whether the judge works on an answer: none when not judging, else
    /// whether it waits in line for its model.
    pub fn judging(&self) -> Option<bool> {
        self.judging.as_ref().map(|job| job.queued())
    }

    /// Whether the word's sense is being named: the recall needs frames, but
    /// the reader waits on nothing.
    pub fn naming_sense(&self) -> bool {
        self.sense_job.is_some()
    }

    /// Whether the word's back is still being written.
    pub fn writing_back(&self) -> bool {
        self.back_job.is_some()
    }

    /// The hint after the first miss: the class the word works as here.
    ///
    /// It names no synonym, so an answer in the reader's own words, in any
    /// language, is never pushed aside.
    pub fn hint(&self) -> Option<String> {
        if !self.recall.hint() {
            return None;
        }
        let name = self.class()?.name();
        match name.chars().next() {
            Some('a' | 'e' | 'i' | 'o' | 'u') => Some(format!("Hint: it is an {name} here.")),
            _ => Some(format!("Hint: it is a {name} here.")),
        }
    }

    /// Starts the closing with the verdict and the card still coming: the
    /// recall waits without its field, for up to an hour.
    pub fn begin_park(&mut self, now: f64, secs: f64) {
        if self.closing.is_none() {
            self.closing = Some((now, secs.max(0.0)));
            self.pending = Some(Pending::Parked);
            self.recall.begin_park();
        }
    }

    /// Starts the closing, remembering what still has to be saved.
    ///
    /// The recall stays on screen while it fades out.
    pub fn begin_close(&mut self, now: f64, pending: Pending, secs: f64) {
        if self.closing.is_none() {
            self.closing = Some((now, secs.max(0.0)));
            self.pending = Some(pending);
            self.recall.begin_close();
        }
    }

    /// Whether the recall is on its way out.
    pub fn closing(&self) -> bool {
        self.recall.closing()
    }

    /// When the dismissal began, if it is closing.
    pub fn closing_start(&self) -> Option<f64> {
        self.closing.map(|(start, _)| start)
    }

    /// How far the closing has got, `0..=1`.
    ///
    /// A recall that is not closing has not begun to fade: it is at zero.
    pub fn closing_progress(&self, now: f64) -> f32 {
        match self.closing {
            Some((start, secs)) => {
                if secs <= 0.0 {
                    return 1.0;
                }
                (((now - start) / secs).clamp(0.0, 1.0)) as f32
            }
            None => 0.0,
        }
    }

    /// Whether the closing has run its time.
    ///
    /// A recall that is not closing has nothing to wait for.
    pub fn closing_settled(&self, now: f64) -> bool {
        match self.closing {
            Some((start, secs)) => (now - start) >= secs,
            None => true,
        }
    }

    /// What still has to happen once the closing settles.
    pub fn pending(&self) -> Option<Pending> {
        self.pending
    }

    /// How the recall ends if `outcome` is asked for now; none when it can't.
    pub fn ending(&self, outcome: Outcome) -> Option<Done> {
        let fits = match outcome {
            Outcome::Memorized | Outcome::Learning => self.recall.phase == Phase::Ask,
            Outcome::Missed => self.recall.phase == Phase::Revealed,
        };
        fits.then(|| self.recall.finish(outcome))
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use mareader_study::mode::{
        CardWriter, Judged, PER_REQUEST, Practice, Verdict, practice_back, practice_verdict,
        sense_ready,
    };
    use mareader_study::pending::{News, Pending as Job};

    use super::*;
    use crate::study_mode::Backs;

    fn word() -> Word {
        Word {
            key: Key::new("brisk", None),
            form: "brisk".to_owned(),
            sentence: "A brisk walk.".to_owned(),
            band: 4,
            page: 0,
            chars: 2..7,
            spot: None,
        }
    }

    fn writer(practice: Practice) -> Writer {
        Writer {
            cards: Arc::new(practice),
            backs: Backs::default(),
        }
    }

    #[test]
    fn a_dismissed_recall_fades_before_it_goes() {
        let mut r = Recalling::new(PaneId(1), word(), None, String::new());
        assert!(!r.closing(), "it is still open");
        assert_eq!(r.closing_progress(0.0), 0.0, "nothing to fade yet");
        let pending = Pending::Abandoned(r.recall.finish(Outcome::Learning));
        r.begin_close(0.0, pending, 0.24);
        assert!(r.closing());
        assert_eq!(r.closing_progress(0.0), 0.0, "it starts at the beginning");
        assert_eq!(r.closing_progress(0.12), 0.5, "it is half way");
        assert!(!r.closing_settled(0.12));
        assert!(r.closing_settled(0.24), "the closing is over");
        assert_eq!(
            r.pending().and_then(|p| p.done()).map(|d| d.outcome),
            Some(Outcome::Learning)
        );
    }

    #[test]
    fn a_closing_that_starts_twice_keeps_the_first_time() {
        let mut r = Recalling::new(PaneId(1), word(), None, String::new());
        let pending = Pending::Abandoned(r.recall.finish(Outcome::Learning));
        r.begin_close(1.0, pending, 0.24);
        r.begin_close(5.0, pending, 0.24);
        assert_eq!(
            r.closing_progress(1.12),
            0.5,
            "the first close still counts"
        );
    }

    #[test]
    fn a_miss_hints_the_class_and_a_correct_answer_asks() {
        let ready = writer(Practice::Ready);
        let judge: Arc<dyn Judge> = Arc::new(Practice::Ready);
        let mut r = Recalling::new(PaneId(1), word(), Some(ready.clone()), String::new());
        assert!(
            !r.writing_back() && !r.busy(),
            "an open recall asks for nothing yet"
        );
        assert!(r.send("slow", Some(Arc::clone(&judge))));
        r.want_back(Some(&ready));
        assert!(
            r.writing_back(),
            "the answer asks for the card, after the judge"
        );
        assert!(r.step(true, Some(&ready)).0, "the back comes in");
        assert_eq!(ready.backs.count(), 1, "and is kept");
        assert_eq!(r.recall.verdict, Some(Verdict::Wrong));
        assert_eq!(r.answers.len(), 1);
        assert_eq!(r.answers[0].text, "slow");
        assert_eq!(r.hint(), None, "no class, no hint");
        r.heard.tagger = Some(Pos::Adjective);
        assert_eq!(r.hint().as_deref(), Some("Hint: it is an adjective here."));
        assert_eq!(r.ending(Outcome::Memorized), None, "only once correct");
        assert!(r.recall.again());
        assert!(r.send("right: lively", Some(judge)));
        r.step(true, Some(&ready));
        assert_eq!(r.recall.phase, Phase::Ask);
        let done = r
            .ending(Outcome::Memorized)
            .map(|d| (d.attempts, d.first_try));
        assert_eq!(done, Some((2, false)));
        let again = Recalling::new(PaneId(1), word(), Some(ready), String::new());
        assert!(
            again.back.is_some() && !again.busy(),
            "a kept back is not asked again"
        );
    }

    /// The cross stops the check it names and nothing else: the card the app
    /// is writing for the word is owed to the reader either way.
    #[test]
    fn a_cross_stops_a_check_and_leaves_the_card_alone() {
        let slow = writer(Practice::Slow);
        let judge: Arc<dyn Judge> = Arc::new(Practice::Silent);
        let mut r = Recalling::new(PaneId(1), word(), Some(slow.clone()), String::new());
        assert!(r.send("slow", Some(judge)), "the answer goes to the judge");
        r.want_back(Some(&slow));
        assert!(
            r.judging().is_some() && r.writing_back(),
            "a check and a card, together"
        );
        assert!(r.cancel(), "a check was running");
        assert!(r.judging().is_none(), "the check stopped");
        assert_eq!(r.recall.phase, Phase::Input, "ready for another go");
        assert_eq!(r.recall.attempts, 0, "no heart spent");
        assert!(r.writing_back(), "the card goes on without the reader");
        assert!(!r.cancel(), "and there is no second cross to take");
    }

    /// With the sense pass off, the card is asked for at the open and the
    /// sense is never named: the card and the judge read the sentence.
    #[test]
    fn without_a_sense_pass_the_card_is_asked_at_the_open() {
        let ready = writer(Practice::Ready);
        let judge = Sensing::new("the name of a programming language");
        let mut r = Recalling::new(PaneId(1), rust(), Some(ready.clone()), String::new());
        r.without_sense();
        r.warm_up(Some(judge.as_ref()), Some(&ready));
        assert!(r.writing_back(), "the card is asked for at once");
        assert!(!r.naming_sense(), "and no sense is named");
        r.step(true, Some(&ready));
        assert!(r.sense().is_none(), "no sense is ever set");
        let seen = judge.abouts.lock().expect("the pass's log");
        assert!(seen.is_empty(), "the sense pass is never asked");
    }

    /// With the sense pass on, the sense is asked at the open and the card
    /// waits for it, as the reader's setting asked.
    #[test]
    fn with_a_sense_pass_the_card_waits_for_the_sense() {
        let slow = writer(Practice::Slow);
        let judge = Sensing::new("the name of a programming language");
        let mut r = Recalling::new(PaneId(1), rust(), Some(slow.clone()), String::new());
        r.warm_up(Some(judge.as_ref()), Some(&slow));
        assert!(r.naming_sense(), "the sense is asked first");
        assert!(!r.writing_back(), "and the card waits for it");
        r.step(true, Some(&slow));
        assert!(r.writing_back(), "the card follows the sense");
    }

    /// A judge names a sense of its own in its reply: nobody asked for one
    /// when the pass is off, so it is dropped rather than kept, and no second
    /// card is written for it.
    #[test]
    fn with_the_sense_pass_off_a_judge_s_naming_is_not_kept() {
        let ready = writer(Practice::Ready);
        let mut r = Recalling::new(PaneId(1), rust(), Some(ready.clone()), String::new());
        r.without_sense();
        r.warm_up(None, Some(&ready));
        assert!(r.writing_back(), "the card is asked for at the open");
        r.step(true, Some(&ready));
        assert!(!r.writing_back(), "and it lands before any answer");
        assert!(r.send("brown things on iron", Some(Arc::new(ReadsIt))));
        r.step(true, Some(&ready));
        assert!(r.sense().is_none(), "the judge's naming is let go");
        assert!(!r.writing_back(), "so no card is asked for one");
    }

    /// A judge that names a sense in its own reply, unasked.
    struct ReadsIt;

    impl Judge for ReadsIt {
        fn by(&self) -> String {
            "A reading judge".to_owned()
        }

        fn judge(&self, attempt: Attempt) -> Box<JudgeJob> {
            let verdict = practice_verdict(&attempt.answer);
            Box::new(AtHand(Some(Judged {
                verdict,
                feedback: "Read it again.".to_owned(),
                sense: Some("a meaning the judge named itself".to_owned()),
            })))
        }
    }

    /// A judgment made at once, handed over on the first look.
    struct AtHand(Option<Judged>);

    impl Job<Judged> for AtHand {
        fn news(&mut self) -> Vec<News<Judged>> {
            self.0
                .take()
                .map(|judged| News::Done(Ok(judged)))
                .into_iter()
                .collect()
        }
    }

    /// A judge that keeps every attempt it is handed, for a test to read.
    #[derive(Default)]
    struct Watching(Mutex<Vec<Attempt>>);

    impl Judge for Watching {
        fn by(&self) -> String {
            "Watching answers".to_owned()
        }

        fn judge(&self, attempt: Attempt) -> Box<JudgeJob> {
            let verdict = practice_verdict(&attempt.answer);
            let feedback = format!("on “{}”", attempt.lemma);
            if let Ok(mut seen) = self.0.lock() {
                seen.push(attempt);
            }
            Box::new(AtHand(Some(Judged {
                verdict,
                feedback,
                sense: None,
            })))
        }
    }

    #[test]
    fn a_retry_shows_the_judge_the_class_and_the_try_before() {
        let ready = writer(Practice::Ready);
        let judge = Arc::new(Watching::default());
        let mut r = Recalling::new(PaneId(1), word(), Some(ready.clone()), String::new());
        r.heard.tagger = Some(Pos::Adjective);
        assert!(r.send("slow", Some(judge.clone())));
        r.step(true, Some(&ready));
        assert_eq!(r.recall.verdict, Some(Verdict::Wrong));
        assert!(r.recall.again());
        assert!(r.send("a brisk trot", Some(judge.clone())));
        r.step(true, Some(&ready));
        let seen = judge.0.lock().expect("the judge's log");
        assert_eq!(seen.len(), 2, "one attempt per send");
        assert!(seen[0].prior.is_empty(), "the first try has none before it");
        assert_eq!(seen[0].pos, Some(Pos::Adjective), "the class travels");
        assert_eq!(seen[1].prior.len(), 1);
        assert_eq!(seen[1].prior[0].answer, "slow");
        assert_eq!(seen[1].prior[0].verdict, Verdict::Wrong);
        assert!(!seen[1].prior[0].feedback.is_empty(), "its nudge too");
    }

    /// A writer that keeps the words it is asked for and means what it is
    /// told the sense is.
    #[derive(Default)]
    struct Naming(Arc<Mutex<Vec<Wanted>>>);

    impl CardWriter for Naming {
        fn by(&self) -> String {
            "Naming answers".to_owned()
        }

        fn id(&self) -> String {
            "naming".to_owned()
        }

        fn per_request(&self) -> usize {
            usize::from(PER_REQUEST)
        }

        fn write(&self, words: Vec<Wanted>) -> Box<CardJob> {
            if let Ok(mut seen) = self.0.lock() {
                seen.extend(words.iter().cloned());
            }
            let backs = words
                .iter()
                .map(|w| {
                    let meaning = match &w.sense {
                        Some(sense) => sense.clone(),
                        None => "a state of oxidation in metal".to_owned(),
                    };
                    Some(Written {
                        meaning,
                        ..Written::default()
                    })
                })
                .collect();
            Box::new(AtOnce(Some(Ok(backs))))
        }
    }

    /// A judge that names the sense before it grades.
    struct NamingJudge;

    impl Judge for NamingJudge {
        fn by(&self) -> String {
            "Naming answers".to_owned()
        }

        fn judge(&self, attempt: Attempt) -> Box<JudgeJob> {
            let verdict = practice_verdict(&attempt.answer);
            Box::new(AtHand(Some(Judged {
                verdict,
                feedback: "That is the other sense.".to_owned(),
                sense: Some("the name of a programming language".to_owned()),
            })))
        }
    }

    /// A judge that names a word's sense from its sentence, and keeps both
    /// what it was asked and what it graded, for a test to read.
    struct Sensing {
        abouts: Arc<Mutex<Vec<About>>>,
        attempts: Arc<Mutex<Vec<Attempt>>>,
        sense: &'static str,
    }

    impl Sensing {
        fn new(sense: &'static str) -> Arc<Self> {
            Arc::new(Self {
                abouts: Arc::new(Mutex::new(Vec::new())),
                attempts: Arc::new(Mutex::new(Vec::new())),
                sense,
            })
        }
    }

    impl Judge for Sensing {
        fn by(&self) -> String {
            "A sensing judge".to_owned()
        }

        fn judge(&self, attempt: Attempt) -> Box<JudgeJob> {
            let verdict = practice_verdict(&attempt.answer);
            if let Ok(mut seen) = self.attempts.lock() {
                seen.push(attempt);
            }
            Box::new(AtHand(Some(Judged {
                verdict,
                feedback: "That does not fit here.".to_owned(),
                sense: None,
            })))
        }

        fn sense(&self, about: About) -> Option<Box<SenseJob>> {
            if let Ok(mut seen) = self.abouts.lock() {
                seen.push(about);
            }
            Some(sense_ready(Some(self.sense.to_owned())))
        }
    }

    #[test]
    fn the_sense_is_named_from_the_sentence_before_any_answer() {
        let ready = writer(Practice::Ready);
        let judge = Sensing::new("the name of a programming language");
        let mut r = Recalling::new(PaneId(1), rust(), Some(ready.clone()), String::new());
        r.ask_sense(Some(judge.as_ref()));
        r.ask_sense(Some(judge.as_ref()));
        assert!(
            r.sense().is_none(),
            "the sense is asked for, not made up on the spot"
        );
        r.step(true, Some(&ready));
        let seen = judge.abouts.lock().expect("the pass's log");
        assert_eq!(seen.len(), 1, "asked once, not once per look");
        assert_eq!(seen[0].form, "Rust");
        assert_eq!(seen[0].lemma, "rust");
        assert!(
            seen[0].sentence.contains("A type in Rust"),
            "the sentence is what the sense is read from"
        );
        drop(seen);
        assert_eq!(r.sense(), Some("the name of a programming language"));
    }

    #[test]
    fn the_first_answer_asks_for_the_card_of_the_sense_the_sentence_gave() {
        let naming = Arc::new(Naming::default());
        let ready = Writer {
            cards: naming.clone(),
            backs: Backs::default(),
        };
        let judge = Sensing::new("the name of a programming language");
        let mut r = Recalling::new(PaneId(1), rust(), Some(ready.clone()), String::new());
        r.ask_sense(Some(judge.as_ref()));
        r.step(true, Some(&ready));
        assert!(r.send("brown things on iron", Some(judge.clone())));
        r.want_back(Some(&ready));
        let seen = naming.0.lock().expect("the writer's log");
        assert_eq!(
            seen[0].sense.as_deref(),
            Some("the name of a programming language"),
            "the card is asked for the sense before any verdict"
        );
        drop(seen);
        let heard = judge.attempts.lock().expect("the judge's log");
        assert_eq!(
            heard[0].sense.as_deref(),
            Some("the name of a programming language"),
            "the judge grades against the same sense"
        );
    }

    #[test]
    fn a_card_owed_while_the_sense_is_out_is_asked_for_it_once() {
        let naming = Arc::new(Naming::default());
        let ready = Writer {
            cards: naming.clone(),
            backs: Backs::default(),
        };
        let judge = Sensing::new("the name of a programming language");
        let mut r = Recalling::new(PaneId(1), rust(), Some(ready.clone()), String::new());
        // The answer comes before the sense does.
        r.ask_sense(Some(judge.as_ref()));
        assert!(r.send("brown things on iron", Some(judge.clone())));
        r.want_back(Some(&ready));
        assert!(
            naming.0.lock().expect("the writer's log").is_empty(),
            "no card is asked while the sense is out: it would be thrown away"
        );
        r.step(true, Some(&ready));
        let seen = naming.0.lock().expect("the writer's log");
        assert_eq!(seen.len(), 1, "one card, asked once the sense lands");
        assert_eq!(
            seen[0].sense.as_deref(),
            Some("the name of a programming language"),
            "and asked for the sense, not for the word's common meaning"
        );
    }

    #[test]
    fn a_card_owed_to_a_sense_that_fails_is_asked_plain() {
        /// A judge whose sense pass cannot name one.
        struct Mute;

        impl Judge for Mute {
            fn by(&self) -> String {
                "A mute judge".to_owned()
            }

            fn judge(&self, attempt: Attempt) -> Box<JudgeJob> {
                Box::new(AtHand(Some(Judged {
                    verdict: practice_verdict(&attempt.answer),
                    feedback: String::new(),
                    sense: None,
                })))
            }

            fn sense(&self, _about: About) -> Option<Box<SenseJob>> {
                Some(sense_ready(None))
            }
        }

        let naming = Arc::new(Naming::default());
        let ready = Writer {
            cards: naming.clone(),
            backs: Backs::default(),
        };
        let judge: Arc<dyn Judge> = Arc::new(Mute);
        let mut r = Recalling::new(PaneId(1), rust(), Some(ready.clone()), String::new());
        r.ask_sense(Some(judge.as_ref()));
        assert!(r.send("brown things on iron", Some(judge)));
        r.want_back(Some(&ready));
        r.step(true, Some(&ready));
        let seen = naming.0.lock().expect("the writer's log");
        assert_eq!(seen.len(), 1, "the card the word was owed is not lost");
        assert_eq!(seen[0].sense, None, "with no sense, it is asked plainly");
    }

    #[test]
    fn the_sense_pass_waits_for_the_word_s_class() {
        let ready = writer(Practice::Ready);
        let judge = Sensing::new("the name of a programming language");
        let mut r = Recalling::new(PaneId(1), rust(), Some(ready.clone()), String::new());
        r.heard.tagger = Some(Pos::Noun);
        r.want_sense();
        r.ask_sense_when_classed(Some(judge.as_ref()), false);
        assert!(
            judge.abouts.lock().expect("the pass's log").is_empty(),
            "a class still coming is waited for, not raced"
        );
        r.ask_sense_when_classed(Some(judge.as_ref()), true);
        let seen = judge.abouts.lock().expect("the pass's log");
        assert_eq!(seen.len(), 1, "asked once the class is in");
        assert_eq!(
            seen[0].pos,
            Some(Pos::Noun),
            "and the pass reads the class the judge is given"
        );
    }

    #[test]
    fn a_class_that_never_comes_does_not_hold_the_sense() {
        let ready = writer(Practice::Ready);
        let judge = Sensing::new("the name of a programming language");
        let mut r = Recalling::new(PaneId(1), rust(), Some(ready), String::new());
        r.want_sense();
        for _ in 0..SENSE_WAIT {
            r.ask_sense_when_classed(Some(judge.as_ref()), false);
        }
        assert!(
            judge.abouts.lock().expect("the pass's log").is_empty(),
            "a tick or two, no more"
        );
        r.ask_sense_when_classed(Some(judge.as_ref()), false);
        assert_eq!(
            judge.abouts.lock().expect("the pass's log").len(),
            1,
            "then the pass is asked without one"
        );
    }

    fn rust() -> Word {
        Word {
            key: Key::new("rust", None),
            form: "Rust".to_owned(),
            sentence: "A type in Rust is for recoverable failures.".to_owned(),
            band: 6,
            page: 0,
            chars: 9..13,
            spot: None,
        }
    }

    /// A judge whose wording of the sense drifts, as a model's does.
    struct Varying(AtomicUsize);

    impl Judge for Varying {
        fn by(&self) -> String {
            "Varying answers".to_owned()
        }

        fn judge(&self, attempt: Attempt) -> Box<JudgeJob> {
            let nth = self.0.fetch_add(1, Ordering::SeqCst);
            Box::new(AtHand(Some(Judged {
                verdict: practice_verdict(&attempt.answer),
                feedback: "Not that one.".to_owned(),
                sense: Some(format!("sense {nth}")),
            })))
        }
    }

    #[test]
    fn a_revealed_card_is_written_for_the_sense_the_judge_named() {
        let naming = Arc::new(Naming::default());
        let ready = Writer {
            cards: naming.clone(),
            backs: Backs::default(),
        };
        let judge: Arc<dyn Judge> = Arc::new(NamingJudge);
        let mut r = Recalling::new(PaneId(1), rust(), Some(ready.clone()), String::new());
        assert!(r.send("brown things on iron", Some(judge)));
        r.want_back(Some(&ready));
        // The verdict names the sense, and its card is asked there and then.
        r.step(true, Some(&ready));
        let first = r.card().cloned().expect("the card already written");
        assert_eq!(
            first.meaning, "a state of oxidation in metal",
            "asked before the verdict, the card is the word's common sense"
        );
        assert_eq!(
            r.sense(),
            Some("the name of a programming language"),
            "the judge's sense is kept"
        );
        assert!(
            r.writing_back(),
            "a miss asks for its sense's card before the reveal"
        );
        assert!(
            r.back.is_none() && r.card().is_some(),
            "the other sense steps aside while this one is written"
        );
        r.step(true, Some(&ready));
        assert_eq!(
            r.back.as_ref().map(|b| b.meaning.as_str()),
            Some("the name of a programming language"),
            "the card the reader reads is the judge's sense"
        );
        // The reveal finds it ready, so it asks for nothing.
        r.recall.reveal();
        r.want_readable_back(Some(&ready));
        assert!(!r.writing_back(), "the reveal waits for no card");
        let seen = naming.0.lock().expect("the writer's log");
        assert_eq!(
            seen.len(),
            2,
            "one card before the verdict, one for its sense"
        );
        assert_eq!(seen[0].sense, None);
        assert_eq!(
            seen[1].sense.as_deref(),
            Some("the name of a programming language")
        );
        assert_eq!(ready.backs.count(), 2, "each sense keeps its own card");
    }

    #[test]
    fn answers_after_the_first_ask_for_no_more_cards() {
        let naming = Arc::new(Naming::default());
        let ready = Writer {
            cards: naming.clone(),
            backs: Backs::default(),
        };
        let judge: Arc<dyn Judge> = Arc::new(Varying(AtomicUsize::new(1)));
        let mut r = Recalling::new(PaneId(1), rust(), Some(ready.clone()), String::new());
        assert!(r.send("brown things on iron", Some(judge.clone())));
        r.want_back(Some(&ready));
        // The first miss names the sense; the next look lands its card.
        r.step(true, Some(&ready));
        r.step(true, Some(&ready));
        for answer in ["metal flaking", "the colour of iron"] {
            assert!(r.recall.again());
            assert!(r.send(answer, Some(judge.clone())));
            r.want_back(Some(&ready));
            assert!(
                !r.writing_back(),
                "a card is asked for once, not per answer"
            );
            r.step(true, Some(&ready));
        }
        let asked = naming.0.lock().expect("the writer's log").len();
        assert_eq!(asked, 2, "one card, and one for the sense first named");
        assert_eq!(
            r.sense(),
            Some("sense 1"),
            "a sense named for the sentence is not renamed by the next answer"
        );
        r.recall.reveal();
        r.want_readable_back(Some(&ready));
        assert!(
            !r.writing_back(),
            "the reveal reads the card already written"
        );
        assert_eq!(naming.0.lock().expect("the writer's log").len(), 2);
    }

    #[test]
    fn a_card_for_a_later_sense_follows_the_one_already_out() {
        let naming = Arc::new(Naming::default());
        let ready = Writer {
            cards: naming.clone(),
            backs: Backs::default(),
        };
        let mut r = Recalling::new(PaneId(1), rust(), Some(ready.clone()), String::new());
        r.sense = Some("the first sense".to_owned());
        r.want_readable_back(Some(&ready));
        assert!(r.writing_back(), "one card at a time");
        r.sense = Some("a second sense".to_owned());
        r.want_readable_back(Some(&ready));
        let asked = naming.0.lock().expect("the writer's log").len();
        assert_eq!(asked, 1, "the second waits for the first");
        r.step(true, Some(&ready));
        let seen = naming.0.lock().expect("the writer's log");
        assert_eq!(seen.len(), 2, "and is asked once the first has landed");
        assert_eq!(seen[1].sense.as_deref(), Some("a second sense"));
    }

    #[test]
    fn the_dictionary_is_asked_only_when_tagger_and_back_name_no_class() {
        let ready = writer(Practice::Ready);
        let judge: Arc<dyn Judge> = Arc::new(Practice::Ready);
        let mut r = Recalling::new(PaneId(1), word(), Some(ready.clone()), String::new());
        r.asks.0 = Some(TagTicket(1));
        assert!(!r.wants_dictionary(), "the tagger is still out");
        r.asks.0 = None;
        assert!(!r.wants_dictionary(), "the back is still owed");
        assert!(r.send("a quick walk", Some(judge)));
        r.want_back(Some(&ready));
        r.step(true, Some(&ready));
        assert!(r.wants_dictionary(), "neither named a class");
        r.looked_up = true;
        assert!(!r.wants_dictionary(), "asked once at most");
        let mut tagged = Recalling::new(PaneId(1), word(), None, String::new());
        tagged.heard.tagger = Some(Pos::Adjective);
        assert!(!tagged.wants_dictionary(), "the tagger named it");
        assert_eq!(tagged.class(), Some(Pos::Adjective));
    }

    /// A writer that counts the requests a recall makes of it.
    struct Counting(Arc<AtomicUsize>);

    /// A request answered at once, as a fast model's answer would be.
    type Answer = Vec<Option<Written>>;

    struct AtOnce(Option<Result<Answer, mareader_study::Failure>>);

    impl Job<Answer> for AtOnce {
        fn news(&mut self) -> Vec<News<Answer>> {
            self.0.take().map(News::Done).into_iter().collect()
        }
    }

    impl CardWriter for Counting {
        fn by(&self) -> String {
            "Counting answers".to_owned()
        }

        fn id(&self) -> String {
            "counting".to_owned()
        }

        fn per_request(&self) -> usize {
            usize::from(PER_REQUEST)
        }

        fn write(&self, words: Vec<Wanted>) -> Box<CardJob> {
            self.0.fetch_add(words.len(), Ordering::SeqCst);
            let backs = words.iter().map(|w| Some(practice_back(w))).collect();
            Box::new(AtOnce(Some(Ok(backs))))
        }
    }

    fn counting() -> (Arc<AtomicUsize>, Writer) {
        let cards = Arc::new(AtomicUsize::new(0));
        let writer = Writer {
            cards: Arc::new(Counting(Arc::clone(&cards))),
            backs: Backs::default(),
        };
        (cards, writer)
    }

    #[test]
    fn a_recall_asks_for_one_word_and_never_for_a_deck() {
        let (asked, ready) = counting();
        let judge: Arc<dyn Judge> = Arc::new(Practice::Ready);
        let mut r = Recalling::new(PaneId(1), word(), Some(ready.clone()), String::new());
        assert_eq!(asked.load(Ordering::SeqCst), 0, "the open asks nothing");
        assert!(r.send("slow", Some(Arc::clone(&judge))));
        r.want_back(Some(&ready));
        assert_eq!(asked.load(Ordering::SeqCst), 1, "the answer asks one");
        r.step(true, Some(&ready));
        assert_eq!(r.recall.verdict, Some(Verdict::Wrong));
        assert_eq!(asked.load(Ordering::SeqCst), 1, "a miss asks no more");
        assert!(r.recall.again());
        assert!(r.send("right: lively", Some(judge)));
        r.want_back(Some(&ready));
        assert_eq!(asked.load(Ordering::SeqCst), 1, "a retry takes it");
        r.step(true, Some(&ready));
        r.recall.reveal();
        r.want_back(Some(&ready));
        assert_eq!(asked.load(Ordering::SeqCst), 1, "the reveal does too");
        let (none, bare) = counting();
        let mut open = Recalling::new(PaneId(1), word(), Some(bare.clone()), String::new());
        open.recall.reveal();
        open.want_back(Some(&bare));
        assert_eq!(none.load(Ordering::SeqCst), 1, "one word, one card");
        assert_eq!(open.recall.phase, Phase::Revealed);
    }

    #[test]
    fn a_failed_judge_keeps_the_answer_and_costs_no_try() {
        let judge: Arc<dyn Judge> = Arc::new(Practice::Failing);
        let mut r = Recalling::new(PaneId(1), word(), None, String::new());
        assert!(!r.send("  ", Some(Arc::clone(&judge))), "nothing to send");
        assert!(r.send(" right ", Some(judge)));
        r.step(false, None);
        assert_eq!((r.recall.phase, r.recall.attempts), (Phase::Failed, 0));
        assert!(r.answers.is_empty());
        assert_eq!(r.answer, "right");
        assert!(
            r.failure
                .as_deref()
                .is_some_and(|f| f.contains("couldn't be reached"))
        );
        assert!(r.recall.again());
        assert!(r.send("right", None));
        assert_eq!(r.failure, Some(no_model(TaskId::StudyJudge)));
        r.recall.again();
        r.recall.reveal();
        let done = r.ending(Outcome::Missed).map(|d| d.attempts);
        assert_eq!(done, Some(1), "a reveal counts one attempt");
    }

    #[test]
    fn giving_up_spends_every_heart_on_the_word() {
        let mut r = Recalling::new(PaneId(1), word(), None, String::new());
        assert_eq!(r.hearts_left(), MAX_TRIES, "not tried yet");
        r.recall.attempts = 1;
        assert_eq!(r.hearts_spent(), 1, "one miss");
        assert_eq!(r.hearts_left(), MAX_TRIES - 1);
        r.recall.reveal();
        assert_eq!(
            r.hearts_spent(),
            MAX_TRIES,
            "\"I don't know\" spends the rest"
        );
        assert_eq!(r.hearts_left(), 0);
    }
}
