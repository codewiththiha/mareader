//! Words studied: where each stands for the reader, and where it was met.

mod cap;
mod history;

pub use cap::{Cap, CapMode};
pub use history::{RecallAnswer, RecallHistory, RecallSession};

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::book::{Position, State};
use crate::clock::{Field, NEVER, Stamp};
use crate::extra::Extra;
use crate::id::{BookId, SightingId, WordId};
use crate::library::Library;
use crate::marks::Spot;
use crate::merge::{Merge, newest};

/// Where a word stands; memorized holds across every book.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WordStatus {
    #[default]
    Learning,
    Memorized,
    Missed,
}

/// Which study mode met the word.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LearnedBy {
    /// Its card came before the reading.
    #[default]
    Proactive,
    /// The reader was asked it after reading.
    Reactive,
}

/// Who wrote a sighting's meaning; rows from before it knew are unknown.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MeaningBy {
    /// A downloaded dictionary pack.
    Dictionary,
    /// An AI model, now or kept earlier in the AI dictionary.
    Ai,
}

/// One word for the reader, by lemma and class, in every book.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WordState {
    pub id: WordId,
    pub lemma: String,
    /// Its class, such as `noun`; none when the tagger gave none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pos: Option<String>,
    /// Its CEFR band, 1 (A1) to 6 (C2).
    pub band: u8,
    pub status: Field<WordStatus>,
    /// When it was first studied, in wall milliseconds.
    pub added: u64,
    pub alive: Field<bool>,
    #[serde(flatten)]
    pub extra: Extra,
}

/// A word met in one book: its sentence, meaning and tries there.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WordSighting {
    pub id: SightingId,
    pub book: Field<BookId>,
    pub word: WordId,
    pub by: Field<LearnedBy>,
    /// The word as the book spells it.
    pub form: Field<String>,
    /// The book's sentence around it.
    pub context: Field<String>,
    /// The occurrence that supplied form and context, absent in older data.
    #[serde(default, skip_serializing_if = "Field::is_unset")]
    pub spot: Field<Option<Spot>>,
    pub meaning: Field<String>,
    #[serde(default, skip_serializing_if = "Field::is_unset")]
    pub meaning_by: Field<Option<MeaningBy>>,
    /// Answers given the last time it was asked; 0 for a card.
    pub tries: Field<u8>,
    pub first_try: Field<bool>,
    #[serde(default, skip_serializing_if = "RecallHistory::is_empty")]
    pub recall_history: RecallHistory,
    #[serde(default)]
    pub synonyms: Field<Vec<String>>,
    #[serde(default)]
    pub usages: Field<Vec<String>>,
    pub added: u64,
    /// When it was last met, in wall milliseconds.
    pub seen: Field<u64>,
    pub alive: Field<bool>,
    #[serde(flatten)]
    pub extra: Extra,
}

impl WordSighting {
    /// A location is usable only when no newer context or form superseded it.
    pub fn location(&self) -> Option<Spot> {
        (self.spot.at >= self.form.at && self.spot.at >= self.context.at)
            .then_some(self.spot.value)
            .flatten()
    }
}

/// A word studied in a book, to keep.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NewWord {
    pub lemma: String,
    pub pos: Option<String>,
    pub band: u8,
    pub form: String,
    pub context: String,
    pub spot: Option<Spot>,
    pub meaning: String,
    pub meaning_by: Option<MeaningBy>,
    pub by: LearnedBy,
    pub status: WordStatus,
    pub tries: u8,
    pub first_try: bool,
    pub answers: Vec<RecallAnswer>,
    pub synonyms: Vec<String>,
    pub usages: Vec<String>,
}

impl WordId {
    /// The same lemma and class give the same id on every machine.
    pub fn of(lemma: &str, pos: Option<&str>) -> Self {
        let lemma = lemma.to_lowercase();
        let pos = pos.unwrap_or("");
        let parts: [&[u8]; 3] = [lemma.as_bytes(), b"|", pos.as_bytes()];
        Self(digest(&parts))
    }
}

impl SightingId {
    pub fn of(book: BookId, word: WordId) -> Self {
        let (book, word) = (book.0.to_le_bytes(), word.0.to_le_bytes());
        let parts: [&[u8]; 2] = [&book, &word];
        Self(digest(&parts))
    }
}

/// The first 16 bytes of the SHA-256 of `parts`.
fn digest(parts: &[&[u8]]) -> u128 {
    let mut hasher = Sha256::new();
    for part in parts {
        hasher.update(part);
    }
    let sum = hasher.finalize();
    let mut head = [0u8; 16];
    for (to, from) in head.iter_mut().zip(sum.iter()) {
        *to = *from;
    }
    u128::from_le_bytes(head)
}

/// Writes `value` only when it differs, so a save stays small.
fn put<T: PartialEq>(field: &mut Field<T>, value: T, at: Stamp) {
    if field.value != value {
        *field = Field::new(value, at);
    }
}

impl Library {
    /// New whenever a word or sighting changes; caches key on it.
    pub fn words_stamp(&self) -> u64 {
        self.words.stamp().max(self.sightings.stamp())
    }

    /// The living words, in id order.
    pub fn words(&self) -> impl Iterator<Item = &WordState> {
        self.words.values().filter(|w| w.alive.value)
    }

    pub fn word(&self, id: WordId) -> Option<&WordState> {
        self.words.get(&id).filter(|w| w.alive.value)
    }

    /// The lemmas memorized in any book, as shading matches them.
    pub fn memorized(&self) -> impl Iterator<Item = &str> {
        self.words()
            .filter(|w| w.status.value == WordStatus::Memorized)
            .map(|w| w.lemma.as_str())
    }

    /// Whether the reader memorized it, in any book.
    pub fn is_memorized(&self, lemma: &str, pos: Option<&str>) -> bool {
        let word = self.word(WordId::of(lemma, pos));
        word.is_some_and(|w| w.status.value == WordStatus::Memorized)
    }

    /// `book`'s living sightings, oldest first.
    pub fn sightings(&self, book: BookId) -> Vec<&WordSighting> {
        let of = |s: &&WordSighting| s.alive.value && s.book.value == book;
        let mut out: Vec<&WordSighting> = self.sightings.values().filter(of).collect();
        out.sort_by_key(|s| (s.added, s.id));
        out
    }

    /// Where `word` was met, in books still here, oldest first.
    pub fn sightings_of(&self, word: WordId) -> Vec<&WordSighting> {
        let of = |s: &&WordSighting| s.alive.value && s.word == word;
        let here = |s: &&WordSighting| self.book(s.book.value).is_some();
        let found = self.sightings.values().filter(of).filter(here);
        let mut out: Vec<&WordSighting> = found.collect();
        out.sort_by_key(|s| (s.added, s.id));
        out
    }

    /// Every living sighting of a living word, in books still here.
    pub fn every_sighting(&self) -> impl Iterator<Item = &WordSighting> {
        let here = |s: &&WordSighting| s.alive.value && self.book(s.book.value).is_some();
        let known = |s: &&WordSighting| self.word(s.word).is_some();
        self.sightings.values().filter(here).filter(known)
    }

    /// Keeps a word studied in `book`; a card never lowers Memorized.
    pub fn record_word(&mut self, book: BookId, new: NewWord, wall_ms: u64) -> Option<WordId> {
        self.book(book)?;
        let id = WordId::of(&new.lemma, new.pos.as_deref());
        let at = self.clock.tick(wall_ms);
        self.keep_word(id, &new, at, wall_ms);
        self.keep_seen(book, id, new, at, wall_ms);
        Some(id)
    }

    fn keep_word(&mut self, id: WordId, new: &NewWord, at: Stamp, wall_ms: u64) {
        let Some(word) = self.words.get_mut(&id) else {
            let word = WordState {
                id,
                lemma: new.lemma.to_lowercase(),
                pos: new.pos.clone(),
                band: new.band,
                status: Field::new(new.status, at),
                added: wall_ms,
                alive: Field::new(true, at),
                extra: Extra::default(),
            };
            self.words.insert(id, word);
            return;
        };
        let keep = word.alive.value
            && word.status.value == WordStatus::Memorized
            && new.status == WordStatus::Learning;
        if !keep {
            put(&mut word.status, new.status, at);
        }
        put(&mut word.alive, true, at);
    }

    fn keep_seen(&mut self, book: BookId, word: WordId, new: NewWord, at: Stamp, wall_ms: u64) {
        let id = SightingId::of(book, word);
        let Some(seen) = self.sightings.get_mut(&id) else {
            let sighting = WordSighting {
                id,
                book: Field::new(book, at),
                word,
                by: Field::new(new.by, at),
                form: Field::new(new.form, at),
                context: Field::new(new.context, at),
                spot: Field::new(new.spot, at),
                meaning: Field::new(new.meaning, at),
                meaning_by: Field::new(new.meaning_by, at),
                tries: Field::new(new.tries, at),
                first_try: Field::new(new.first_try, at),
                recall_history: {
                    let mut history = RecallHistory::default();
                    history.add(at, wall_ms, new.answers);
                    history
                },
                synonyms: Field::new(new.synonyms, at),
                usages: Field::new(new.usages, at),
                added: wall_ms,
                seen: Field::new(wall_ms, at),
                alive: Field::new(true, at),
                extra: Extra::default(),
            };
            self.sightings.insert(id, sighting);
            return;
        };
        if !new.context.is_empty() {
            let changed = seen.form.value != new.form || seen.context.value != new.context;
            let stale = seen.spot.at < seen.form.at || seen.spot.at < seen.context.at;
            if changed || new.spot.is_some() && (stale || seen.spot.value != new.spot) {
                seen.spot = Field::new(new.spot, at);
            }
            put(&mut seen.form, new.form, at);
            put(&mut seen.context, new.context, at);
        }
        if !new.meaning.is_empty() {
            put(&mut seen.meaning, new.meaning, at);
            put(&mut seen.meaning_by, new.meaning_by, at);
        }
        if !new.synonyms.is_empty() {
            put(&mut seen.synonyms, new.synonyms, at);
        }
        if !new.usages.is_empty() {
            put(&mut seen.usages, new.usages, at);
        }
        seen.recall_history.add(at, wall_ms, new.answers);
        put(&mut seen.by, new.by, at);
        put(&mut seen.tries, new.tries, at);
        put(&mut seen.first_try, new.first_try, at);
        put(&mut seen.seen, wall_ms, at);
        put(&mut seen.alive, true, at);
    }

    /// Keeps at most `cap.kept` of `word`'s tries, counting every book.
    ///
    /// Returns how many went; `Even` takes from the fullest book, so a word
    /// met once in a book keeps that try.
    pub fn cap_tries(&mut self, word: WordId, cap: Cap) -> usize {
        let mut gone = 0;
        while let Some((id, at)) = self.try_to_give_up(word, cap) {
            let Some(seen) = self.sightings.get_mut(&id) else {
                break;
            };
            if !seen.recall_history.forget(at) {
                break;
            }
            gone += 1;
        }
        gone
    }

    /// The sighting and stamp of the try `cap` gives up for `word`, if any.
    fn try_to_give_up(&self, word: WordId, cap: Cap) -> Option<(SightingId, Stamp)> {
        let held: Vec<(SightingId, usize, (u64, Stamp))> = self
            .sightings
            .iter()
            .filter(|(_, seen)| seen.alive.value && seen.word == word)
            .filter_map(|(id, seen)| {
                let oldest = seen.recall_history.oldest()?;
                Some((*id, seen.recall_history.sessions.len(), oldest))
            })
            .collect();
        let total: usize = held.iter().map(|(_, count, _)| *count).sum();
        if total <= cap.kept {
            return None;
        }
        let given_up = match cap.mode {
            CapMode::Oldest => held.iter().min_by_key(|(id, _, oldest)| (*oldest, *id)),
            CapMode::Even => {
                let most = held.iter().map(|(_, count, _)| *count).max()?;
                let fullest = held.iter().filter(|(_, count, _)| *count == most);
                fullest.min_by_key(|(id, _, oldest)| (*oldest, *id))
            }
        }?;
        let (id, _, (_, at)) = given_up;
        Some((*id, *at))
    }

    /// Forgets what a deck saved for cards nobody marked known.
    ///
    /// A word only a deck met, still learning, was left by the finish that
    /// saved every card; its sightings go, and it goes with its last one.
    pub fn clean_deck_learning(&mut self, wall_ms: u64) -> usize {
        let mut recalled: BTreeSet<WordId> = BTreeSet::new();
        let mut met: BTreeMap<WordId, Vec<BookId>> = BTreeMap::new();
        for seen in self.sightings.values().filter(|s| s.alive.value) {
            if seen.by.value == LearnedBy::Reactive {
                recalled.insert(seen.word);
            }
            met.entry(seen.word).or_default().push(seen.book.value);
        }
        let deck: Vec<WordId> = self
            .words()
            .filter(|w| w.status.value == WordStatus::Learning)
            .map(|w| w.id)
            .filter(|id| !recalled.contains(id))
            .collect();
        let mut cleared = 0;
        for id in deck {
            for book in met.get(&id).cloned().unwrap_or_default() {
                self.remove_word_from_book(book, id, wall_ms);
            }
            cleared += usize::from(self.word(id).is_none());
        }
        cleared
    }

    /// Sets living words' status; how many changed.
    pub fn set_word_status(&mut self, ids: &[WordId], status: WordStatus, wall_ms: u64) -> usize {
        let differs = |id: &&WordId| self.word(**id).is_some_and(|w| w.status.value != status);
        let ids: Vec<WordId> = ids.iter().filter(differs).copied().collect();
        if ids.is_empty() {
            return 0;
        }
        let at = self.clock.tick(wall_ms);
        for id in &ids {
            if let Some(word) = self.words.get_mut(id) {
                word.status = Field::new(status, at);
            }
        }
        ids.len()
    }

    /// Forgets words or brings them back; how many changed.
    pub fn set_words_alive(&mut self, ids: &[WordId], alive: bool, wall_ms: u64) -> usize {
        let flips = |id: &&WordId| self.words.get(id).is_some_and(|w| w.alive.value != alive);
        let ids: Vec<WordId> = ids.iter().filter(flips).copied().collect();
        if ids.is_empty() {
            return 0;
        }
        let at = self.clock.tick(wall_ms);
        for id in &ids {
            if let Some(word) = self.words.get_mut(id) {
                word.alive = Field::new(alive, at);
            }
        }
        ids.len()
    }

    /// Removes one book's studied occurrence without changing other books.
    pub fn remove_word_from_book(&mut self, book: BookId, word: WordId, wall_ms: u64) -> bool {
        let exists = self
            .sightings
            .values()
            .any(|s| s.alive.value && s.book.value == book && s.word == word);
        if !exists {
            return false;
        }
        let at = self.clock.tick(wall_ms);
        for seen in self
            .sightings
            .values_mut_where(|s| s.alive.value && s.book.value == book && s.word == word)
        {
            clear_sighting(seen, at);
        }
        if self.sightings_of(word).is_empty()
            && let Some(state) = self.words.get_mut(&word)
        {
            state.alive = Field::new(false, at);
        }
        true
    }

    /// Study mode's gate in `book`: the text unlocked so far.
    pub fn unlocked(&self, book: BookId) -> Option<&Spot> {
        self.states.get(&book)?.unlocked.value.as_ref()
    }

    /// Moves `book`'s gate; false if the book is gone or nothing changed.
    pub fn set_unlocked(&mut self, book: BookId, spot: Option<Spot>, wall_ms: u64) -> bool {
        if self.book(book).is_none() || self.unlocked(book) == spot.as_ref() {
            return false;
        }
        let at = self.clock.tick(wall_ms);
        self.state_mut(book).unlocked = Field::new(spot, at);
        true
    }

    /// `gone`'s sightings and gate go to `keeper`, as a fold decides.
    pub(crate) fn move_study(&mut self, gone: BookId, keeper: BookId, at: Stamp) {
        for seen in self.sightings.values_mut_where(|s| s.book.value == gone) {
            seen.book = Field::new(keeper, at);
        }
        let theirs = self.states.get(&gone).map(|s| s.unlocked.clone());
        let theirs = theirs.filter(|f| f.value.is_some());
        if let Some(theirs) = theirs.filter(|_| self.unlocked(keeper).is_none()) {
            self.state_mut(keeper).unlocked = theirs;
        }
    }

    /// `book`'s state to change, made unread if it has none; saved next.
    fn state_mut(&mut self, book: BookId) -> &mut State {
        self.states_dirty.insert(book);
        let start = Position {
            page: 0,
            pages: 0,
            place: None,
            spine: None,
        };
        (self.states)
            .entry(book)
            .or_insert_with(|| State::new(Field::new(start, NEVER)))
    }

    /// `book`'s sightings die with their words, kept only for Undo.
    pub(crate) fn forget_sightings(&mut self, book: BookId, at: Stamp) {
        for seen in self.sightings.values_mut_where(|s| s.book.value == book) {
            clear_sighting(seen, at);
        }
    }
}

fn clear_sighting(seen: &mut WordSighting, at: Stamp) {
    seen.alive = Field::new(false, at);
    seen.form = Field::new(String::new(), at);
    seen.context = Field::new(String::new(), at);
    seen.meaning = Field::new(String::new(), at);
    seen.meaning_by = Field::new(None, at);
    seen.synonyms = Field::new(Vec::new(), at);
    seen.usages = Field::new(Vec::new(), at);
    seen.tries = Field::new(0, at);
    seen.first_try = Field::new(false, at);
    seen.recall_history.clear(at);
}

impl Merge for WordState {
    fn merge(&mut self, other: Self) {
        self.band = self.band.max(other.band);
        self.added = self.added.min(other.added);
        self.status.merge(other.status);
        self.alive.merge(other.alive);
        self.extra.merge(other.extra);
    }

    fn latest(&self) -> Stamp {
        let fields = [Some(self.status.at), Some(self.alive.at)];
        newest(fields.into_iter().chain([self.extra.latest()]))
    }
}

impl Merge for WordSighting {
    fn merge(&mut self, other: Self) {
        self.added = self.added.min(other.added);
        self.book.merge(other.book);
        self.by.merge(other.by);
        self.form.merge(other.form);
        self.context.merge(other.context);
        self.spot.merge(other.spot);
        self.meaning.merge(other.meaning);
        self.meaning_by.merge(other.meaning_by);
        self.tries.merge(other.tries);
        self.first_try.merge(other.first_try);
        self.recall_history.merge(other.recall_history);
        self.synonyms.merge(other.synonyms);
        self.usages.merge(other.usages);
        self.seen.merge(other.seen);
        self.alive.merge(other.alive);
        self.extra.merge(other.extra);
    }

    fn latest(&self) -> Stamp {
        let fields = [
            self.book.at,
            self.by.at,
            self.form.at,
            self.context.at,
            self.spot.at,
            self.meaning.at,
            self.meaning_by.at,
            self.tries.at,
            self.first_try.at,
            self.synonyms.at,
            self.usages.at,
            self.seen.at,
            self.alive.at,
        ];
        let fields = fields.map(Some);
        newest(
            fields
                .into_iter()
                .chain([self.extra.latest(), self.recall_history.latest()]),
        )
    }
}

#[cfg(test)]
mod tests {
    use crate::disk::Folder;
    use crate::merge::Merge;
    use crate::tests::save;
    use crate::tests::support::{opened, unsent};
    use crate::{
        BookId, Cap, CapMode, Data, DeviceId, Format, Kind, LearnedBy, Library, NewWord, Spot,
        WordId, WordStatus,
    };

    const A: DeviceId = DeviceId(1);
    const B: DeviceId = DeviceId(2);

    fn word(lemma: &str, status: WordStatus) -> NewWord {
        NewWord {
            lemma: lemma.into(),
            pos: Some("noun".into()),
            band: 5,
            form: format!("{lemma}s"),
            context: format!("Two {lemma}s stood by the door."),
            meaning: "a meaning".into(),
            meaning_by: Some(crate::MeaningBy::Dictionary),
            by: LearnedBy::Proactive,
            status,
            tries: 0,
            first_try: false,
            ..NewWord::default()
        }
    }

    fn book(lib: &mut Library, path: &str, content: u128) -> BookId {
        lib.record_open(opened(path, content, Format::Epub, None), 1_000)
    }

    fn status(lib: &Library, lemma: &str) -> Option<WordStatus> {
        lib.word(WordId::of(lemma, Some("noun")))
            .map(|w| w.status.value)
    }

    #[test]
    fn a_word_is_kept_once_and_met_in_each_book() {
        let mut lib = Library::new(A);
        let (one, two) = (book(&mut lib, "/a.epub", 1), book(&mut lib, "/b.epub", 2));
        let id = lib.record_word(one, word("Lintel", WordStatus::Learning), 2_000);
        assert_eq!(id, Some(WordId::of("lintel", Some("noun"))));
        lib.record_word(two, word("lintel", WordStatus::Learning), 2_100);
        assert_eq!(lib.words().count(), 1, "lemmas fold to lower case");
        assert_eq!(lib.sightings(one).len() + lib.sightings(two).len(), 2);
        let id = id.unwrap();
        assert_eq!(lib.sightings_of(id).len(), 2);
        assert_eq!(
            lib.record_word(BookId(9), word("x", WordStatus::Learning), 2_200),
            None
        );
    }

    #[test]
    fn every_sighting_skips_forgotten_words() {
        let mut lib = Library::new(A);
        let (one, two) = (book(&mut lib, "/a.epub", 1), book(&mut lib, "/b.epub", 2));
        lib.record_word(one, word("lintel", WordStatus::Learning), 2_000);
        let gone = lib.record_word(two, word("sconce", WordStatus::Learning), 2_100);
        assert_eq!(lib.every_sighting().count(), 2);
        let ids: Vec<WordId> = gone.into_iter().collect();
        lib.set_words_alive(&ids, false, 3_000);
        let left: Vec<WordId> = lib.every_sighting().map(|s| s.word).collect();
        assert_eq!(left, [WordId::of("lintel", Some("noun"))]);
    }

    /// A word a recall wrote, which keeps its row.
    fn recalled(lemma: &str, status: WordStatus) -> NewWord {
        NewWord {
            by: LearnedBy::Reactive,
            tries: 2,
            ..word(lemma, status)
        }
    }

    #[test]
    fn a_deck_leftover_goes_while_a_recall_and_a_marked_card_stay() {
        let mut lib = Library::new(A);
        let (one, two) = (book(&mut lib, "/a.epub", 1), book(&mut lib, "/b.epub", 2));
        lib.record_word(one, word("lintel", WordStatus::Learning), 2_000);
        lib.record_word(one, word("sconce", WordStatus::Memorized), 2_100);
        lib.record_word(one, word("gaunt", WordStatus::Learning), 2_200);
        lib.record_word(two, recalled("gaunt", WordStatus::Learning), 2_300);
        assert_eq!(lib.clean_deck_learning(3_000), 1, "one word goes");
        assert_eq!(status(&lib, "lintel"), None);
        let mut kept: Vec<&str> = lib.words().map(|w| w.lemma.as_str()).collect();
        kept.sort_unstable();
        assert_eq!(kept, ["gaunt", "sconce"], "both stay");
        assert_eq!(lib.sightings(one).len(), 2, "only the deck's left");
        assert_eq!(lib.clean_deck_learning(3_100), 0, "the pass is spent");
    }

    #[test]
    fn a_memorized_word_is_named_and_its_stamp_moves_with_it() {
        let mut lib = Library::new(A);
        let one = book(&mut lib, "/a.epub", 1);
        let id = lib.record_word(one, word("lintel", WordStatus::Learning), 2_000);
        assert_eq!(lib.memorized().count(), 0);
        let before = lib.words_stamp();
        let ids: Vec<WordId> = id.into_iter().collect();
        lib.set_word_status(&ids, WordStatus::Memorized, 2_100);
        assert_eq!(lib.memorized().collect::<Vec<_>>(), ["lintel"]);
        assert_ne!(lib.words_stamp(), before, "shading replans on the change");
        lib.set_word_status(&ids, WordStatus::Learning, 2_200);
        assert_eq!(lib.memorized().count(), 0, "un-memorizing brings it back");
    }

    #[test]
    fn a_card_never_lowers_a_memorized_word() {
        let mut lib = Library::new(A);
        let one = book(&mut lib, "/a.epub", 1);
        lib.record_word(one, word("lintel", WordStatus::Memorized), 2_000);
        lib.record_word(one, word("lintel", WordStatus::Learning), 2_100);
        assert_eq!(status(&lib, "lintel"), Some(WordStatus::Memorized));
        assert!(lib.is_memorized("lintel", Some("noun")));
        lib.record_word(one, word("lintel", WordStatus::Missed), 2_200);
        assert_eq!(status(&lib, "lintel"), Some(WordStatus::Missed));
        lib.record_word(one, word("lintel", WordStatus::Learning), 2_300);
        assert_eq!(status(&lib, "lintel"), Some(WordStatus::Learning));
    }

    #[test]
    fn status_and_forgetting_change_only_what_differs() {
        let mut lib = Library::new(A);
        let one = book(&mut lib, "/a.epub", 1);
        let id = lib.record_word(one, word("lintel", WordStatus::Learning), 2_000);
        let ids: Vec<WordId> = id.into_iter().collect();
        lib.take_dirty();
        assert_eq!(lib.set_word_status(&ids, WordStatus::Memorized, 3_000), 1);
        assert_eq!(lib.set_word_status(&ids, WordStatus::Memorized, 3_100), 0);
        let kinds: Vec<Kind> = unsent(&mut lib).iter().map(|r| r.kind).collect();
        assert_eq!(kinds, [Kind::Word]);
        assert_eq!(lib.set_words_alive(&ids, false, 3_200), 1);
        assert_eq!(lib.words().count(), 0);
        assert!(!lib.is_memorized("lintel", Some("noun")));
        assert_eq!(lib.set_words_alive(&ids, true, 3_300), 1);
        assert_eq!(status(&lib, "lintel"), Some(WordStatus::Memorized));
    }

    #[test]
    fn removing_a_book_word_keeps_other_books_and_does_not_restore_old_answers() {
        let mut lib = Library::new(A);
        let (one, two) = (book(&mut lib, "/a.epub", 1), book(&mut lib, "/b.epub", 2));
        let mut first = word("lintel", WordStatus::Memorized);
        first.answers.push(crate::RecallAnswer {
            text: "old answer".into(),
            verdict: "Wrong".into(),
            feedback: "old feedback".into(),
        });
        let id = lib.record_word(one, first, 2_000).unwrap();
        lib.record_word(two, word("lintel", WordStatus::Learning), 2_100);
        assert!(lib.remove_word_from_book(one, id, 3_000));
        assert!(!lib.remove_word_from_book(one, id, 3_100));
        assert!(lib.sightings(one).is_empty());
        assert_eq!(lib.sightings(two).len(), 1);
        assert_eq!(status(&lib, "lintel"), Some(WordStatus::Memorized));
        lib.record_word(one, word("lintel", WordStatus::Learning), 4_000);
        assert!(lib.sightings(one)[0].recall_history.sessions.is_empty());
        assert!(lib.remove_word_from_book(one, id, 5_000));
        assert!(lib.remove_word_from_book(two, id, 5_100));
        assert!(lib.word(id).is_none());
    }

    #[test]
    fn the_gate_is_kept_with_the_place_and_travels() {
        let dir = tempfile::tempdir().unwrap();
        let folder = Folder::new(dir.path());
        let mut lib = folder.load(A).library;
        let one = book(&mut lib, "/a.epub", 1);
        let gate = Spot::Blocks {
            from: [0, 0],
            to: [12, 40],
        };
        assert!(lib.set_unlocked(one, Some(gate), 2_000));
        assert!(!lib.set_unlocked(one, Some(gate), 2_100), "unchanged");
        let mut occurrence = word("lintel", WordStatus::Memorized);
        let spot = Spot::Blocks {
            from: [3, 12],
            to: [3, 19],
        };
        occurrence.spot = Some(spot);
        lib.record_word(one, occurrence, 2_200);
        save(&folder, &mut lib);
        let mut back = folder.load(A).library;
        assert_eq!(back.unlocked(one), Some(&gate));
        assert_eq!(back.sightings(one).len(), 1);
        assert_eq!(
            back.sightings(one)[0].location(),
            Some(spot),
            "survives restart"
        );
        let mut other = Library::new(B);
        book(&mut other, "/elsewhere/a.epub", 1);
        back.mark_all();
        let rows = unsent(&mut back);
        assert!(rows.iter().any(|r| r.kind == Kind::Sighting));
        other.absorb(rows, 2_500);
        assert_eq!(other.sightings(one).len(), 1);
        assert_eq!(
            other.sightings(one)[0].location(),
            Some(spot),
            "sync carries the spot"
        );
        assert_eq!(status(&other, "lintel"), Some(WordStatus::Memorized));
    }

    #[test]
    fn erasing_a_book_takes_its_words_and_gate() {
        let mut lib = Library::new(A);
        let one = book(&mut lib, "/a.epub", 1);
        lib.record_word(one, word("lintel", WordStatus::Learning), 2_000);
        let gate = Spot::Page {
            page: 4,
            rect: [0.0; 4],
        };
        lib.set_unlocked(one, Some(gate), 2_100);
        assert_eq!(lib.receipt(&[one]).words, 1);
        lib.remove_books(&[one], Data::Delete, 3_000);
        assert!(lib.sightings(one).is_empty());
        assert_eq!(lib.unlocked(one), None);
        let gone = lib.sightings.values().all(|s| s.context.value.is_empty());
        assert!(gone, "the book's sentences leave too");
        assert_eq!(lib.words().count(), 1, "the word itself is the reader's");
    }

    #[test]
    fn a_word_past_its_cap_gives_up_its_oldest_tries() {
        use crate::RecallAnswer;
        let mut lib = Library::new(A);
        let one = book(&mut lib, "/a.epub", 1);
        let said = |text: &str| NewWord {
            by: LearnedBy::Reactive,
            answers: vec![RecallAnswer {
                text: text.into(),
                ..Default::default()
            }],
            ..word("lintel", WordStatus::Learning)
        };
        let mut id = None;
        for n in 0..5 {
            let at = 1_000 + n;
            id = lib.record_word(one, said("beam"), at);
        }
        let id = id.unwrap();
        let cap = Cap {
            kept: 3,
            mode: CapMode::Oldest,
        };
        assert_eq!(lib.cap_tries(id, cap), 2, "two went past the cap");
        let seen = lib.sightings(one).into_iter().next().cloned().unwrap();
        let kept: Vec<u64> = seen
            .recall_history
            .sessions
            .values()
            .map(|r| r.when)
            .collect();
        assert_eq!(kept, [1_002, 1_003, 1_004], "the newest three stay");
        assert_eq!(lib.cap_tries(id, cap), 0, "a capped word stops");
    }

    #[test]
    fn an_even_cap_keeps_a_books_only_try_and_takes_from_the_fullest() {
        use crate::RecallAnswer;
        let mut lib = Library::new(A);
        let first = book(&mut lib, "/a.epub", 1);
        let second = book(&mut lib, "/b.epub", 2);
        let said = |text: &str| NewWord {
            by: LearnedBy::Reactive,
            answers: vec![RecallAnswer {
                text: text.into(),
                ..Default::default()
            }],
            ..word("lintel", WordStatus::Learning)
        };
        let id = lib.record_word(first, said("beam"), 1_000).unwrap();
        for n in 0..4 {
            lib.record_word(second, said("door"), 2_000 + n);
        }
        let even = Cap {
            kept: 4,
            mode: CapMode::Even,
        };
        assert_eq!(lib.cap_tries(id, even), 1);
        let first_only = lib.sightings(first).into_iter().next().cloned().unwrap();
        assert_eq!(first_only.recall_history.sessions.len(), 1, "it stays");
        let full = lib.sightings(second).into_iter().next().cloned().unwrap();
        assert_eq!(full.recall_history.sessions.len(), 3, "one went");
        assert_eq!(
            first_only.recall_history.oldest().map(|(when, _)| when),
            Some(1_000),
            "its try is the oldest of the word"
        );
        let oldest = Cap {
            kept: 3,
            mode: CapMode::Oldest,
        };
        assert_eq!(lib.cap_tries(id, oldest), 1);
        let first_now = lib.sightings(first).into_iter().next().cloned().unwrap();
        assert!(first_now.recall_history.sessions.is_empty(), "it goes");
    }

    #[test]
    fn two_machines_meeting_one_word_merge_either_way() {
        let mut a = Library::new(A);
        let mut b = Library::new(B);
        let (one, _) = (book(&mut a, "/a.epub", 1), book(&mut b, "/a.epub", 1));
        let id = a.record_word(one, word("lintel", WordStatus::Learning), 2_000);
        b.record_word(one, word("lintel", WordStatus::Memorized), 2_500);
        let id = id.unwrap();
        let (mut left, mut right) = (a.word(id).cloned().unwrap(), b.word(id).cloned().unwrap());
        let (ours, theirs) = (left.clone(), right.clone());
        left.merge(theirs);
        right.merge(ours);
        assert_eq!(left, right, "commutes");
        assert_eq!(left.status.value, WordStatus::Memorized, "later wins");
        let seen = |lib: &Library| lib.sightings(one).into_iter().next().cloned().unwrap();
        let (mut left, right) = (seen(&a), seen(&b));
        left.merge(right.clone());
        let mut twice = left.clone();
        twice.merge(right);
        assert_eq!(twice, left, "idempotent");
    }

    #[test]
    fn who_wrote_a_meaning_is_kept_and_older_rows_say_nothing() {
        use crate::MeaningBy::Ai;
        let mut lib = Library::new(A);
        let one = book(&mut lib, "/a.epub", 1);
        let written = NewWord {
            meaning_by: Some(Ai),
            ..word("lintel", WordStatus::Learning)
        };
        lib.record_word(one, written, 1_000);
        let seen = |lib: &Library| lib.sightings(one).into_iter().next().cloned().unwrap();
        assert_eq!(seen(&lib).meaning_by.value, Some(Ai));
        let blank = NewWord {
            meaning: String::new(),
            meaning_by: None,
            ..word("lintel", WordStatus::Learning)
        };
        lib.record_word(one, blank, 2_000);
        let kept = seen(&lib).meaning_by.value;
        assert_eq!(kept, Some(Ai), "no meaning, no change");
        let mut row = serde_json::to_value(seen(&lib)).unwrap();
        row.as_object_mut().unwrap().remove("meaning_by");
        let older: crate::WordSighting = serde_json::from_value(row).unwrap();
        assert_eq!(older.meaning_by.value, None);
    }

    #[test]
    fn recall_history_survives_save_and_concurrent_merges() {
        use crate::RecallAnswer;
        let dir = tempfile::tempdir().unwrap();
        let folder = Folder::new(dir.path());
        let mut a = folder.load(A).library;
        let mut b = Library::new(B);
        let one = book(&mut a, "/a.epub", 1);
        book(&mut b, "/a.epub", 1);
        let answered = |text: &str| NewWord {
            by: LearnedBy::Reactive,
            answers: vec![RecallAnswer {
                text: text.into(),
                verdict: "Wrong".into(),
                feedback: "Try again".into(),
            }],
            ..word("lintel", WordStatus::Learning)
        };
        a.record_word(one, answered("beam"), 2_000);
        a.record_word(one, answered("door"), 2_100);
        b.record_word(one, answered("frame"), 2_050);
        let seen = |lib: &Library| lib.sightings(one).into_iter().next().cloned().unwrap();
        let (left, right) = (seen(&a), seen(&b));
        let (mut ab, mut ba) = (left.clone(), right.clone());
        ab.merge(right);
        ba.merge(left);
        assert_eq!(ab, ba);
        assert_eq!(ab.recall_history.sessions.len(), 3);
        save(&folder, &mut a);
        let loaded = folder.load(A).library;
        assert_eq!(seen(&loaded).recall_history.sessions.len(), 2);
        let mut old = serde_json::to_value(seen(&loaded)).unwrap();
        for key in ["recall_history", "synonyms", "usages"] {
            old.as_object_mut().unwrap().remove(key);
        }
        let older: crate::WordSighting = serde_json::from_value(old).unwrap();
        assert!(older.recall_history.sessions.is_empty());
    }

    #[test]
    fn erasing_a_book_tombstones_recall_text_on_sync() {
        use crate::RecallAnswer;
        let mut lib = Library::new(A);
        let one = book(&mut lib, "/a.epub", 1);
        let new = NewWord {
            by: LearnedBy::Reactive,
            answers: vec![RecallAnswer {
                text: "my answer".into(),
                ..Default::default()
            }],
            ..word("lintel", WordStatus::Learning)
        };
        lib.record_word(one, new, 2_000);
        let before = lib.sightings(one).into_iter().next().cloned().unwrap();
        lib.remove_books(&[one], Data::Delete, 3_000);
        let after = lib.sightings.values().next().cloned().unwrap();
        let mut combined = before;
        combined.merge(after);
        assert!(combined.recall_history.sessions.is_empty());
    }

    #[test]
    fn removing_one_occurrence_tombstones_its_answers_on_sync() {
        let mut lib = Library::new(A);
        let one = book(&mut lib, "/a.epub", 1);
        let new = NewWord {
            answers: vec![crate::RecallAnswer {
                text: "private answer".into(),
                ..Default::default()
            }],
            ..word("lintel", WordStatus::Learning)
        };
        let id = lib.record_word(one, new, 2_000).unwrap();
        let mut old = lib.sightings(one).into_iter().next().cloned().unwrap();
        assert!(lib.remove_word_from_book(one, id, 3_000));
        let removed = lib
            .sightings
            .values()
            .find(|s| s.word == id)
            .unwrap()
            .clone();
        old.merge(removed);
        assert!(!old.alive.value);
        assert!(old.recall_history.sessions.is_empty());
        assert!(old.context.value.is_empty());
    }

    #[test]
    fn locations_are_per_book_and_old_rows_have_no_location() {
        let mut lib = Library::new(A);
        let (one, two) = (book(&mut lib, "/a.epub", 1), book(&mut lib, "/b.epub", 2));
        let a = Spot::Blocks {
            from: [2, 4],
            to: [2, 11],
        };
        let b = Spot::Blocks {
            from: [8, 1],
            to: [8, 8],
        };
        let mut first = word("lintel", WordStatus::Learning);
        first.spot = Some(a);
        let id = lib.record_word(one, first.clone(), 2_000).unwrap();
        first.spot = Some(b);
        first.meaning_by = Some(crate::MeaningBy::Ai);
        lib.record_word(two, first.clone(), 2_100);
        assert_eq!(lib.sightings(one)[0].spot.value, Some(a));
        assert_eq!(lib.sightings(two)[0].spot.value, Some(b));
        let mut raw = serde_json::to_value(lib.sightings(one)[0]).unwrap();
        raw.as_object_mut().unwrap().remove("spot");
        let old: crate::WordSighting = serde_json::from_value(raw).unwrap();
        assert_eq!(old.spot.value, None);
        let mut stale = lib.sightings(one)[0].clone();
        stale.context.at = lib.sightings(two)[0].context.at;
        assert_eq!(
            stale.location(),
            None,
            "a newer context from an old client invalidates the spot"
        );
        let mut without = word("lintel", WordStatus::Learning);
        without.context = "Different lintels.".into();
        lib.record_word(one, without, 3_000);
        assert_eq!(
            lib.sightings(one)[0].spot.value,
            None,
            "do not retain a stale place"
        );
        assert_eq!(lib.sightings_of(id).len(), 2);
    }
}
