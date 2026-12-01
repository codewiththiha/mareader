//! Builds study decks through page reading, tagging and card writing.
//!
//! Tagging and dictionary lookups have timeouts; AI backs stream and may fall
//! back to dictionary answers while a slow model completes.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError};

use mareader_cefr::Ticket as TagTicket;
use mareader_dict::Ticket;
use mareader_session::Document;
use mareader_study::Failure;
use mareader_study::mode::build;
use mareader_study::mode::{Deck, Key, Missing, Pos, Sighting, Via, Written};

use super::backs::{Shown, Writer};
use super::known::Known;
use super::run::Setup;
use super::sightings::{self, Read};
use crate::session::Waker;
use crate::word_list::{INLINE, LEVEL_ROUND, Levels, Meanings};
use crate::word_marks::{self, Page};

mod classes;
mod early;
mod lookup;
mod progress;
mod reuse;
mod writing;

/// Words read from one batch at most.
const READ_CAP: usize = 20_000;
/// Hard words tagged at most; the rest keep no class.
const TAG_CAP: usize = 240;
/// Seconds the tagger is waited on.
pub const TAG_WAIT: f64 = 10.0;
/// Seconds the dictionaries are waited on; an evicted ask never answers.
pub const MEANING_WAIT: f64 = 20.0;

/// Word levels with the tagger beside them, which names a word's class.
pub trait Tags: Levels {
    /// A tagger is there to ask.
    fn tagging(&self) -> bool;

    /// Asks for `word`'s Penn tag in `sentence`; none if it can't be asked.
    fn ask_tag(&mut self, word: &str, sentence: &str) -> Option<TagTicket>;

    /// The tag `ticket` got once answered; `Some(None)` means no tag.
    fn take_tag(&mut self, ticket: TagTicket) -> Option<Option<String>>;
}

/// What one deck is made of, and from where.
pub struct Ask {
    pub document: Arc<Document>,
    /// The batch's pages, as the pane counts them.
    pub pages: Vec<usize>,
    pub level: u8,
    pub max: usize,
    pub known: Known,
    /// The dictionary language meanings are asked in.
    pub to: Option<String>,
    pub via: Via,
    /// The AI's writer, when there is one.
    pub writer: Option<Writer>,
}

/// A finished deck: its cards, the words it found, those set aside.
#[derive(Clone, Debug, PartialEq)]
pub struct Built {
    pub cards: Vec<Shown>,
    pub found: usize,
    pub skipped_known: usize,
    pub via: Via,
}

/// What a deck being made is doing, as its waiting card says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Doing {
    /// Reading the pages, their levels and word classes.
    Finding,
    Writing,
    LookingUp,
}

/// A word above the level, before its class is known.
struct Hard {
    read: usize,
    lemma: String,
    band: u8,
    pos: Option<Pos>,
    /// The tagger read it as a name.
    name: bool,
}

enum Stage {
    Reading(Receiver<Vec<Page>>),
    Levels {
        next: usize,
    },
    /// The tags still asked, of the `of` asked at first.
    Tags {
        asked: Vec<(usize, TagTicket)>,
        of: usize,
        since: Option<f64>,
    },
    Meanings {
        ticket: Ticket,
        since: Option<f64>,
    },
    /// The backs are in; each card's class is settled next.
    Settle,
    /// The dictionary is asked the classes no one else named.
    Classes {
        ticket: Ticket,
        since: Option<f64>,
    },
    /// The AI dictionary is asked for the backs it keeps.
    Reusing {
        ticket: Ticket,
        since: Option<f64>,
    },
    /// The writer's requests still out, and who was asked, whose cache
    /// the backs go in; a failure waits there for the other requests.
    Writing {
        jobs: Vec<writing::Chunk>,
        id: String,
        failed: Option<Failure>,
    },
    Done,
}

/// One deck being made; dropping it abandons its asks.
pub struct DeckJob {
    level: u8,
    max: usize,
    known: Known,
    to: Option<String>,
    via: Via,
    writer: Option<Writer>,
    stage: Stage,
    read: Vec<Read>,
    keys: Vec<String>,
    bands: HashMap<String, u8>,
    hard: Vec<Hard>,
    deck: Deck,
    /// Backs found so far, by card; cached ones come first.
    written: Vec<Option<Written>>,
    /// Dictionary cards with a meaning so far; the cards before `looked`
    /// are looked up, and those before `upto` asked.
    kept: Vec<Shown>,
    /// Each looked-up lemma's class, as its dictionary rows name it.
    dictionary: HashMap<String, Pos>,
    /// The finished cards, each with the class its back named, if any.
    settling: Vec<(Shown, Option<Pos>)>,
    looked: usize,
    upto: usize,
    started: Option<f64>,
    built: Option<Built>,
    /// What the reader must set up, once it failed for want of it.
    setup: Option<Setup>,
    /// The cards went to the reader half written ([`Self::early`]).
    handed: bool,
}

impl DeckJob {
    pub fn new(wake: Waker, ask: Ask) -> Self {
        let inline = ask.pages.len() <= INLINE || ask.document.is_reflowable();
        let rx = word_marks::spawn(wake, ask.document, ask.pages, inline, true);
        Self {
            level: ask.level,
            max: ask.max,
            known: ask.known,
            to: ask.to,
            via: ask.via,
            writer: ask.writer,
            stage: Stage::Reading(rx),
            read: Vec::new(),
            keys: Vec::new(),
            bands: HashMap::new(),
            hard: Vec::new(),
            deck: Deck::default(),
            written: Vec::new(),
            kept: Vec::new(),
            dictionary: HashMap::new(),
            settling: Vec::new(),
            looked: 0,
            upto: 0,
            started: None,
            built: None,
            setup: None,
            handed: false,
        }
    }

    /// Who writes the cards.
    pub fn via(&self) -> Via {
        self.via
    }

    /// Memorized words set aside, once the deck is drawn up.
    pub fn skipped(&self) -> usize {
        self.deck.skipped_known
    }

    /// The writer's name, when the AI writes the cards.
    pub fn by(&self) -> Option<String> {
        self.writer.as_ref().map(|w| w.cards.by())
    }

    /// What a failure needs set up, when another try can't mend it.
    pub fn setup(&self) -> Option<Setup> {
        self.setup
    }

    /// Seconds since the first step, as the slow offer counts them.
    pub fn waited(&self, now: f64) -> f64 {
        self.started.map_or(0.0, |since| (now - since).max(0.0))
    }

    /// Moves on as far as answers allow: the deck once built, or why not.
    ///
    /// After it hands the deck over once, it answers `Ok(None)`.
    pub fn step(
        &mut self,
        words: &mut dyn Tags,
        meanings: &mut dyn Meanings,
        now: f64,
    ) -> Result<Option<Built>, String> {
        self.started.get_or_insert(now);
        loop {
            let moved = match &mut self.stage {
                Stage::Reading(rx) => match rx.try_recv() {
                    Ok(pages) => {
                        self.take_pages(&pages);
                        true
                    }
                    Err(TryRecvError::Empty) => false,
                    Err(TryRecvError::Disconnected) => {
                        return Err("Couldn't read those pages".to_owned());
                    }
                },
                Stage::Levels { .. } => self.levels(words)?,
                Stage::Tags { .. } => self.tags(words, meanings, now)?,
                Stage::Meanings { .. } => self.meanings(meanings, now)?,
                Stage::Reusing { .. } => self.reusing(meanings, now),
                Stage::Writing { .. } => self.writing(meanings)?,
                Stage::Settle => self.settle(meanings),
                Stage::Classes { .. } => self.classes(meanings, now),
                Stage::Done => return Ok(self.built.take()),
            };
            if !moved {
                return Ok(None);
            }
        }
    }

    fn take_pages(&mut self, pages: &[Page]) {
        let read = pages.iter().flat_map(|p| {
            sightings::words(&p.text).into_iter().map(|mut word| {
                word.spot = p
                    .spots
                    .get(&word.chars.start)
                    .copied()
                    .and_then(super::location::from_spot);
                word
            })
        });
        self.read = read.take(READ_CAP).collect();
        let mut seen = HashSet::new();
        let keys = self.read.iter().flat_map(Read::keys);
        self.keys = keys.filter(|k| seen.insert(k.clone())).collect();
        self.stage = Stage::Levels { next: 0 };
    }

    fn levels(&mut self, words: &mut dyn Tags) -> Result<bool, String> {
        let Stage::Levels { next } = &mut self.stage else {
            return Ok(false);
        };
        if words.coming() {
            return Ok(false);
        }
        if !words.ready() {
            self.setup = Some(Setup::WordData);
            return Err(Missing::Levels.reason().to_owned());
        }
        let start = *next;
        let round = self.keys.get(start..).unwrap_or_default();
        let end = LEVEL_ROUND.min(round.len());
        let round = round.get(..end).unwrap_or_default();
        if round.is_empty() {
            self.find_hard();
            self.ask_tags(words);
            return Ok(true);
        }
        let mut all = true;
        for (key, band) in round.iter().zip(words.bands(round)) {
            match band {
                Some(b) => {
                    self.bands.insert(key.clone(), b);
                }
                None => all = false,
            }
        }
        if all {
            *next = start.saturating_add(round.len());
        }
        Ok(all)
    }

    /// The words the book's shading marks at this level, with their lemmas.
    fn find_hard(&mut self) {
        let bands = &self.bands;
        let mut hard = Vec::new();
        for (i, read) in self.read.iter().enumerate() {
            let band = read.band(bands);
            if band > self.level {
                hard.push(Hard {
                    read: i,
                    lemma: read.lemma(bands, band),
                    band,
                    pos: None,
                    name: false,
                });
            }
        }
        self.hard = hard;
    }

    fn ask_tags(&mut self, tags: &mut dyn Tags) {
        let mut asked = Vec::new();
        if tags.tagging() {
            for (i, hard) in self.hard.iter().enumerate().take(TAG_CAP) {
                let Some(read) = self.read.get(hard.read) else {
                    continue;
                };
                if let Some(ticket) = tags.ask_tag(&read.form, &read.sentence) {
                    asked.push((i, ticket));
                }
            }
        }
        let of = asked.len();
        self.stage = Stage::Tags {
            asked,
            of,
            since: None,
        };
    }

    fn tags(
        &mut self,
        tags: &mut dyn Tags,
        meanings: &mut dyn Meanings,
        now: f64,
    ) -> Result<bool, String> {
        let Stage::Tags { asked, since, .. } = &mut self.stage else {
            return Ok(false);
        };
        let since = *since.get_or_insert(now);
        let mut waiting = Vec::new();
        for (i, ticket) in asked.drain(..) {
            match tags.take_tag(ticket) {
                None => waiting.push((i, ticket)),
                Some(tag) => {
                    if let Some(hard) = self.hard.get_mut(i) {
                        hard.name = tag.as_deref().is_some_and(|t| t.trim().starts_with("NNP"));
                        hard.pos = tag.as_deref().and_then(Pos::of_tag);
                    }
                }
            }
        }
        let gave_up = !tags.tagging() || now - since > TAG_WAIT;
        if !waiting.is_empty() && !gave_up {
            *asked = waiting;
            return Ok(false);
        }
        self.build_deck(meanings)?;
        Ok(true)
    }

    fn build_deck(&mut self, meanings: &mut dyn Meanings) -> Result<(), String> {
        let read = &self.read;
        let seen = self.hard.iter().filter(|h| !h.name).filter_map(|h| {
            let r = read.get(h.read)?;
            Some(Sighting {
                key: Key::new(&*h.lemma, h.pos),
                form: r.form.clone(),
                band: h.band,
                sentence: r.sentence.clone(),
                spot: r.spot,
            })
        });
        let known = &self.known;
        // The dictionary may lack some words, so it sees every one in turn.
        let max = match self.via {
            Via::Ai => self.max,
            Via::Dictionary => usize::MAX,
        };
        self.deck = build(seen, self.level, |k| known.has(k), max);
        if self.via == Via::Ai {
            return self.ask_backs(meanings);
        }
        self.look_up(meanings)
    }

    pub(super) fn done(&mut self, cards: Vec<Shown>, found: usize, skipped_known: usize) {
        self.built = Some(Built {
            cards,
            found,
            skipped_known,
            via: self.via,
        });
        self.stage = Stage::Done;
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::indexing_slicing)]
mod tests {
    use mareader_cefr::{Levels as Shading, plan};
    use mareader_dict::{Reply, Saved};
    use mareader_reflow::Typography;
    use mareader_study::mode::{Card, CardJob, CardWriter, Practice, Wanted};

    use super::*;
    use crate::study_mode::Backs;
    use crate::study_mode::backs::wanted;
    use mareader_study::mode::{Written, practice_back};
    use mareader_study::pending::{News, Pending};
    use mareader_study::{Failure, Why};

    const TEXT: &str = "After the storm the ephemeral badgers stayed, and Alice watched them. \
                        The well-known aftermath came.";

    /// Every key the text holds; "aft" and "badge" are words of their own.
    const BANDS: &[(&str, u8)] = &[
        ("after", 1),
        ("aft", 6),
        ("the", 1),
        ("storm", 2),
        ("ephemeral", 6),
        ("badgers", 6),
        ("badger", 6),
        ("badge", 4),
        ("stayed", 1),
        ("stay", 1),
        ("and", 1),
        ("alice", 6),
        ("watched", 1),
        ("watch", 1),
        ("them", 1),
        ("well-known", 0),
        ("well", 1),
        ("known", 1),
        ("aftermath", 5),
        ("came", 1),
    ];

    /// The words the shading marks above `level`, as printed.
    fn shaded(level: u8) -> Vec<String> {
        let mut levels = Shading::default();
        for (key, band) in BANDS {
            levels.insert(key, *band);
        }
        let planned = plan(TEXT, &levels, level, usize::MAX);
        assert!(planned.misses.is_empty(), "{:?}", planned.misses);
        let chars: Vec<char> = TEXT.chars().collect();
        let form = |s: &mareader_cefr::Span| chars[s.start..s.end].iter().collect();
        planned.hard.iter().map(form).collect()
    }

    /// The words a deck above `level` keeps: each as printed, and its lemma.
    fn carded(level: u8) -> Vec<(String, String)> {
        let bytes = mareader_pdf::sample::pdf(1, "Sample");
        let opened = Document::open(Arc::new(bytes), &Typography::default());
        let ask = Ask {
            document: Arc::new(opened.unwrap()),
            pages: Vec::new(),
            level,
            max: 10,
            known: Known::default(),
            to: None,
            via: Via::Dictionary,
            writer: None,
        };
        let mut job = DeckJob::new(Arc::new(|| {}), ask);
        let page = Page {
            page: 0,
            chapter: None,
            text: TEXT.to_owned(),
            spots: Default::default(),
        };
        job.take_pages(&[page]);
        job.bands = BANDS.iter().map(|(k, b)| ((*k).to_owned(), *b)).collect();
        job.find_hard();
        let pair = |h: &Hard| (job.read[h.read].form.clone(), h.lemma.clone());
        job.hard.iter().map(pair).collect()
    }

    #[test]
    fn the_deck_takes_the_words_the_shading_marks() {
        for level in 1..=6 {
            let (shaded, carded) = (shaded(level), carded(level));
            for (form, _) in &carded {
                assert!(shaded.contains(form), "{form} unshaded at {level}");
            }
            let left = shaded
                .iter()
                .filter(|f| !carded.iter().any(|(c, _)| c == *f));
            let left: Vec<&String> = left.collect();
            assert!(left.iter().all(|f| *f == "Alice"), "{left:?} at {level}");
        }
        let c1 = carded(5);
        let pairs: Vec<(&str, &str)> = c1.iter().map(|(f, l)| (f.as_str(), l.as_str())).collect();
        assert_eq!(pairs, [("ephemeral", "ephemeral"), ("badgers", "badger")]);
        assert!(carded(6).is_empty(), "nothing stands above C2");
    }

    #[test]
    fn after_makes_no_card_and_never_aft() {
        let all: Vec<(String, String)> = (1..=6).flat_map(carded).collect();
        let fine = |(form, lemma): &(String, String)| form != "After" && lemma != "aft";
        assert!(all.iter().all(fine));
        assert!(!shaded(5).iter().any(|f| f == "After"));
    }

    /// Writes as [`Practice::Ready`] does, noting each request's size; the
    /// request numbered `fail` fails instead.
    struct Counting {
        sizes: std::sync::Mutex<Vec<usize>>,
        fail: Option<usize>,
    }

    impl CardWriter for Counting {
        fn by(&self) -> String {
            "Counting".to_owned()
        }

        fn id(&self) -> String {
            "counting".to_owned()
        }

        fn per_request(&self) -> usize {
            10
        }

        fn language(&self) -> Option<&'static str> {
            Some("English")
        }

        fn write(&self, words: Vec<Wanted>) -> Box<CardJob> {
            let mut sizes = self.sizes.lock().unwrap();
            let practice = match Some(sizes.len()) == self.fail {
                true => Practice::Failing,
                false => Practice::Ready,
            };
            sizes.push(words.len());
            practice.write(words)
        }
    }

    /// A dictionary that only keeps what the AI dictionary is given, and
    /// answers with `kept` when asked what it keeps.
    #[derive(Default)]
    struct Filed {
        saved: Vec<Saved>,
        kept: Vec<Saved>,
        asked: Vec<String>,
    }

    impl Meanings for Filed {
        fn languages(&self) -> Vec<String> {
            Vec::new()
        }

        fn ask_words(&mut self, _: Vec<String>, _: Vec<String>, _: bool) -> Ticket {
            Ticket(0)
        }

        fn take_words(&mut self, _: Ticket) -> Option<Reply> {
            None
        }

        fn remember(&mut self, saved: Vec<Saved>) {
            self.saved.extend(saved);
        }

        fn ask_kept(&mut self, words: Vec<String>, lang: String) -> Option<Ticket> {
            assert_eq!(lang, "en");
            self.asked = words;
            (!self.kept.is_empty()).then_some(Ticket(1))
        }

        fn take_kept(&mut self, _: Ticket) -> Option<Reply> {
            let saved = self.kept.clone();
            Some(Reply {
                saved,
                ..Reply::default()
            })
        }
    }

    /// An AI deck of `n` cards, ready to be written by `writer`; every other
    /// card has a class.
    fn ai_deck(n: usize, writer: &Writer) -> DeckJob {
        let bytes = mareader_pdf::sample::pdf(1, "Sample");
        let opened = Document::open(Arc::new(bytes), &Typography::default());
        let ask = Ask {
            document: Arc::new(opened.unwrap()),
            pages: Vec::new(),
            level: 3,
            max: n,
            known: Known::default(),
            to: None,
            via: Via::Ai,
            writer: Some(writer.clone()),
        };
        let mut job = DeckJob::new(Arc::new(|| {}), ask);
        job.deck.cards = (0..n)
            .map(|i| Card {
                key: Key::new(format!("word{i}"), (i % 2 == 0).then_some(Pos::Noun)),
                form: format!("word{i}"),
                sentence: format!("The word{i} here."),
                spot: None,
                band: 5,
                count: 1,
                also: Vec::new(),
            })
            .collect();
        job
    }

    #[test]
    fn a_deck_is_written_in_even_requests_and_goes_on_once_all_answer() {
        let counting = Arc::new(Counting {
            sizes: std::sync::Mutex::new(Vec::new()),
            fail: None,
        });
        let writer = Writer {
            cards: counting.clone(),
            backs: Backs::default(),
        };
        let mut job = ai_deck(25, &writer);
        job.ask_backs(&mut Filed::default()).unwrap();
        assert_eq!(*counting.sizes.lock().unwrap(), [9, 8, 8], "25 by 10");
        let mut filed = Filed::default();
        assert_eq!(job.writing(&mut filed), Ok(true));
        assert_eq!(filed.saved.len(), 13, "those with a class are filed");
        assert!(matches!(job.stage, Stage::Settle), "every request answered");
        assert_eq!(job.settling.len(), 25);
        assert!(job.settling.iter().all(|(s, _)| !s.meaning.is_empty()));
        let mut small = ai_deck(13, &writer);
        small.ask_backs(&mut Filed::default()).unwrap();
        assert_eq!(counting.sizes.lock().unwrap().len(), 3, "13 cached already");
    }

    #[test]
    fn a_failed_request_keeps_the_others_backs_for_the_next_try() {
        let counting = Arc::new(Counting {
            sizes: std::sync::Mutex::new(Vec::new()),
            fail: Some(1),
        });
        let writer = Writer {
            cards: counting.clone(),
            backs: Backs::default(),
        };
        let mut job = ai_deck(32, &writer);
        job.ask_backs(&mut Filed::default()).unwrap();
        let written = job.writing(&mut Filed::default());
        assert!(written.is_err(), "one failed request fails the deck");
        assert_eq!(writer.backs.count(), 24, "the other three are kept");
        let mut again = ai_deck(32, &writer);
        again.ask_backs(&mut Filed::default()).unwrap();
        assert_eq!(*counting.sizes.lock().unwrap(), [8, 8, 8, 8, 8]);
        assert_eq!(again.writing(&mut Filed::default()), Ok(true));
    }

    #[test]
    fn half_a_deck_is_shown_while_the_rest_is_written() {
        let counting = Arc::new(Counting {
            sizes: std::sync::Mutex::new(Vec::new()),
            fail: None,
        });
        let writer = Writer {
            cards: counting.clone(),
            backs: Backs::default(),
        };
        let mut job = ai_deck(25, &writer);
        let id = writer.cards.id();
        let back = Written {
            meaning: "a meaning".to_owned(),
            ..Written::default()
        };
        for card in job.deck.cards.iter().take(12) {
            writer.backs.put(&id, &wanted(card), back.clone());
        }
        job.ask_backs(&mut Filed::default()).unwrap();
        assert!(job.early().is_none(), "12 of 25 is under half");
        let mut job = ai_deck(25, &writer);
        writer.backs.put(&id, &wanted(&job.deck.cards[12]), back);
        job.ask_backs(&mut Filed::default()).unwrap();
        let early = job.early().expect("13 of 25");
        assert_eq!(early.cards.len(), 13);
        assert!(job.early().is_none(), "only once");
        assert!(job.handed);
        assert_eq!(job.writing(&mut Filed::default()), Ok(true));
        assert_eq!(job.settling.len(), 25, "the whole deck goes on");
    }

    #[test]
    fn a_card_the_ai_dictionary_keeps_by_lemma_and_class_is_not_written() {
        let counting = Arc::new(Counting {
            sizes: std::sync::Mutex::new(Vec::new()),
            fail: None,
        });
        let writer = Writer {
            cards: counting.clone(),
            backs: Backs::default(),
        };
        let kept = |word: &str, pos: &str| Saved {
            word: word.into(),
            pos: pos.into(),
            lang: "en".into(),
            meaning: format!("kept {word}"),
            synonyms: (0..5).map(|i| format!("s{i}")).collect(),
            usages: vec!["One.".into(), "Two.".into()],
            ..Saved::default()
        };
        let mut filed = Filed {
            kept: vec![kept("Word0", "noun"), kept("word2", "verb")],
            ..Filed::default()
        };
        let mut job = ai_deck(4, &writer);
        let location = mareader_study::mode::Location::Chars {
            from: [2, 10],
            to: [2, 15],
        };
        job.deck.cards[0].spot = Some(location);
        job.ask_backs(&mut filed).unwrap();
        assert_eq!(filed.asked, ["word0", "word2"], "only cards with a class");
        assert!(counting.sizes.lock().unwrap().is_empty(), "none yet");
        assert!(job.reusing(&mut filed, 0.0));
        assert_eq!(*counting.sizes.lock().unwrap(), [3], "word2 is a noun here");
        let reused = job.written[0].clone().unwrap();
        assert_eq!(reused.meaning, "kept Word0");
        assert_eq!(
            job.deck.cards[0].spot,
            Some(location),
            "reuse keeps this book's location"
        );
        assert_eq!(reused.synonyms.len(), 3, "as many as a written back");
        assert_eq!(reused.usage, "One.");
        assert_eq!(job.writing(&mut filed), Ok(true));
        assert_eq!(
            job.settling[0].0.card.spot,
            Some(location),
            "the shown reused card retains its location"
        );
        assert_eq!(filed.saved.len(), 1, "only word2 was written with a class");
    }

    struct WriterAt {
        fallback: bool,
    }

    impl CardWriter for WriterAt {
        fn compatible_snapshot(&self) -> Option<Arc<dyn CardWriter>> {
            (!self.fallback).then(|| Arc::new(Self { fallback: true }) as Arc<dyn CardWriter>)
        }
        fn by(&self) -> String {
            "Apple".into()
        }
        fn id(&self) -> String {
            format!("Apple|{}", self.language().unwrap())
        }
        fn per_request(&self) -> usize {
            10
        }
        fn language(&self) -> Option<&'static str> {
            Some(if self.fallback { "English" } else { "Burmese" })
        }
        fn write(&self, words: Vec<Wanted>) -> Box<CardJob> {
            if self.fallback {
                Box::new(Once(Some(Ok(words
                    .iter()
                    .map(|w| Some(practice_back(w)))
                    .collect()))))
            } else {
                Box::new(Once(Some(Err(Why::Language.into()))))
            }
        }
    }

    struct Once(Option<Result<Vec<Option<Written>>, Failure>>);
    impl Pending<Vec<Option<Written>>> for Once {
        fn news(&mut self) -> Vec<News<Vec<Option<Written>>>> {
            self.0.take().map(News::Done).into_iter().collect()
        }
    }

    #[derive(Default)]
    struct Tracked {
        languages: Vec<String>,
        saved: Vec<Saved>,
    }
    impl Meanings for Tracked {
        fn languages(&self) -> Vec<String> {
            Vec::new()
        }
        fn ask_words(&mut self, _: Vec<String>, _: Vec<String>, _: bool) -> Ticket {
            Ticket(0)
        }
        fn take_words(&mut self, _: Ticket) -> Option<Reply> {
            None
        }
        fn remember(&mut self, saved: Vec<Saved>) {
            self.saved.extend(saved);
        }
        fn ask_kept(&mut self, _: Vec<String>, language: String) -> Option<Ticket> {
            self.languages.push(language);
            None
        }
    }

    #[test]
    fn an_unhanded_deck_reuses_only_the_new_languages_cache_and_filing() {
        let writer = Writer {
            cards: Arc::new(WriterAt { fallback: false }),
            backs: Backs::default(),
        };
        let mut deck = ai_deck(4, &writer);
        let word = wanted(&deck.deck.cards[0]);
        let old = Written {
            meaning: "old Burmese".into(),
            ..Written::default()
        };
        writer.backs.put("Apple|Burmese", &word, old.clone());
        let mut filed = Tracked::default();
        deck.ask_backs(&mut filed).unwrap();
        assert_eq!(deck.written[0], Some(old.clone()));
        assert_eq!(deck.writing(&mut filed), Ok(true), "replanned");
        assert_eq!(filed.languages, ["my", "en"]);
        assert!(
            deck.written.iter().all(Option::is_none),
            "old backs discarded"
        );
        assert_eq!(deck.writing(&mut filed), Ok(true));
        assert_eq!(writer.backs.get("Apple|Burmese", &word), Some(old));
        assert_ne!(
            writer.backs.get("Apple|English", &word).unwrap().meaning,
            "old Burmese"
        );
        assert!(filed.saved.iter().all(|s| s.lang == "en"));
        assert_eq!(filed.saved.len(), 2);
    }

    #[test]
    fn a_deck_already_handed_to_the_reader_is_not_silently_retargeted() {
        let writer = Writer {
            cards: Arc::new(WriterAt { fallback: false }),
            backs: Backs::default(),
        };
        let mut deck = ai_deck(4, &writer);
        let mut filed = Tracked::default();
        deck.ask_backs(&mut filed).unwrap();
        deck.handed = true;
        assert!(deck.writing(&mut filed).is_err());
        assert_eq!(
            deck.writer.as_ref().unwrap().cards.language(),
            Some("Burmese")
        );
        assert_eq!(filed.languages, ["my"]);
    }
}
