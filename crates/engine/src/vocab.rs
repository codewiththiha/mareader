//! Page-level vocabulary and role data for study shading.
//!
//! [`Vocab::page`] returns hard words and their text bounds; front ends place
//! those bounds on rendered pages.

use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::sync::Arc;

use mareader_cefr::{Part, Role, Span, State, Ticket, Vocabulary, normalize};
use mareader_pdf::Bounds;
use mareader_session::{DocId, TextLayer};

use crate::dict::Download;
use crate::study::words;
use crate::study_mode::Tags;
use crate::word_list::Levels;

/// Shaded words per page at most; a book's stream page holds many.
const PAGE_CAP: usize = 5_000;
/// Pages remembered; past this the least recently used goes.
const MEMO_CAP: usize = 32;
/// Deck tag asks held at once; answered ones go first when full.
const TAG_CAP: usize = 1_024;

/// One page's hard words: each one's characters and its run of `boxes`.
#[derive(Default)]
pub struct Words {
    pub words: Vec<(Range<usize>, Range<usize>, u8)>,
    pub boxes: Vec<Bounds>,
}

/// One page's hard words and their boxes, while nothing changed.
struct Memo {
    layer: usize,
    level: u8,
    generation: u64,
    /// The memorized set it was planned against.
    known: u64,
    /// When it was last asked for, to let the stalest go.
    used: u64,
    words: Arc<Words>,
}

#[derive(Default)]
pub struct Vocab {
    service: Vocabulary,
    memo: HashMap<(DocId, usize), Memo>,
    /// Counts memo asks, to know the least recently used.
    asks: u64,
    /// The words the reader memorized, normalized, and their library stamp.
    known: HashSet<Box<str>>,
    known_stamp: u64,
    /// The role asked for the open card, and its word, if any.
    role: Option<(Ticket, String)>,
    /// Study decks' tag asks: `None` while waiting, then the tag if any.
    tags: HashMap<Ticket, Option<Option<String>>>,
}

impl Vocab {
    /// Keeps the dataset in `dir`; `waker` repaints the app as work lands.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn attach(
        &mut self,
        dir: std::path::PathBuf,
        waker: mareader_cefr::Waker,
    ) -> Result<(), String> {
        self.memo.clear();
        self.service.attach(dir, waker)
    }

    /// Answers on this thread, as tests need.
    pub fn set_inline(&mut self, inline: bool) {
        self.service.set_inline(inline);
    }

    pub fn attached(&self) -> bool {
        self.service.attached()
    }

    pub fn state(&self, part: Part) -> &State {
        self.service.state(part)
    }

    /// Tests and shots: stands the dataset as fetching partway.
    pub fn seed_fetching(&mut self) {
        self.service.seed_fetching();
    }

    pub fn words(&self) -> Option<u64> {
        self.service.words()
    }

    pub fn act(&mut self, action: Download) {
        #[cfg(not(target_arch = "wasm32"))]
        match action {
            Download::Start => self.service.download(),
            Download::Pause => self.service.pause(),
            Download::Cancel => self.service.cancel(),
            Download::Remove => self.service.remove(),
        }
        let _ = action;
    }

    /// Whether word levels can be asked for.
    pub fn ready(&self) -> bool {
        *self.service.state(Part::Dataset) == State::Ready
    }

    /// Whether word levels are on their way: fetching or converting.
    pub fn coming(&self) -> bool {
        let state = self.service.state(Part::Dataset);
        matches!(state, State::Fetching { .. } | State::Converting)
    }

    /// Each key's band where known; the rest are asked for.
    pub fn bands(&mut self, keys: &[String]) -> Vec<Option<u8>> {
        self.service.bands(keys)
    }

    /// Asks for the open card's word's role; a newer card's replaces it.
    ///
    /// False when no tagger is there to answer.
    pub fn ask_role(&mut self, word: &str, sentence: &str) -> bool {
        let ticket = self.service.role(word, sentence);
        self.role = ticket.map(|t| (t, word.to_owned()));
        self.role.is_some()
    }

    /// Takes in answers; the open card's word and its role once the
    /// tagger answered, none inside when it found none.
    pub fn poll(&mut self) -> (bool, Option<(String, Option<Role>)>) {
        let polled = self.service.poll();
        let mut role = None;
        for (ticket, answer) in polled.roles {
            if let Some(slot) = self.tags.get_mut(&ticket) {
                *slot = Some(answer.map(|r| r.pos));
                continue;
            }
            if let Some((asked, word)) = self.role.take() {
                match asked == ticket {
                    true => role = Some((word, answer)),
                    false => self.role = Some((asked, word)),
                }
            }
        }
        (polled.changed, role)
    }
}

impl Tags for Vocab {
    fn tagging(&self) -> bool {
        *self.service.state(Part::Tagger) == State::Ready
    }

    fn ask_tag(&mut self, word: &str, sentence: &str) -> Option<Ticket> {
        if self.tags.len() >= TAG_CAP {
            self.tags.retain(|_, tag| tag.is_none());
        }
        if self.tags.len() >= TAG_CAP {
            return None;
        }
        let ticket = self.service.role(word, sentence)?;
        self.tags.insert(ticket, None);
        Some(ticket)
    }

    fn take_tag(&mut self, ticket: Ticket) -> Option<Option<String>> {
        if matches!(self.tags.get(&ticket), Some(None)) {
            return None;
        }
        Some(self.tags.remove(&ticket).flatten().flatten())
    }
}

impl Vocab {
    /// Takes the memorized lemmas as of `stamp`, rebuilt when it moves.
    pub fn known<'a>(&mut self, stamp: u64, lemmas: impl Iterator<Item = &'a str>) {
        if stamp == self.known_stamp {
            return;
        }
        self.known_stamp = stamp;
        self.known = lemmas.map(|l| normalize(l).into_boxed_str()).collect();
    }

    /// Whether `span` of `text` is a word the reader already memorized.
    fn hides(&self, text: &[char], span: &Span) -> bool {
        if self.known.is_empty() {
            return false;
        }
        let chars = text.get(span.start..span.end).unwrap_or_default();
        let word: String = chars.iter().collect();
        self.known.contains(normalize(&word).as_str())
    }

    /// `page`'s hard words, planned again only when something changed.
    pub fn page(
        &mut self,
        doc: DocId,
        page: usize,
        layer: &Arc<TextLayer>,
        level: u8,
    ) -> Arc<Words> {
        self.page_in(doc, page, layer, level, None)
    }

    /// As [`Self::page`], for a document that says whether it is English.
    /// Nothing is hard in one that isn't: the levels are English words, and
    /// another language's words only meet them by accident.
    pub fn page_in(
        &mut self,
        doc: DocId,
        page: usize,
        layer: &Arc<TextLayer>,
        level: u8,
        english: Option<bool>,
    ) -> Arc<Words> {
        let id = Arc::as_ptr(layer).addr();
        let generation = self.service.generation();
        let known = self.known_stamp;
        self.asks += 1;
        if let Some(m) = self.memo.get_mut(&(doc, page))
            && (m.layer, m.level, m.generation, m.known) == (id, level, generation, known)
        {
            m.used = self.asks;
            return Arc::clone(&m.words);
        }
        let (text, index) = words::read(layer);
        let english = english.unwrap_or_else(|| mareader_cefr::english(&text));
        let spans = match english {
            true => self.service.plan_banded_chars(&text, level, PAGE_CAP),
            false => Vec::new(),
        };
        let mut words = Words::default();
        for (s, band) in spans {
            if self.hides(&text, &s) {
                continue;
            }
            let first = index.get(s.start).copied().flatten();
            let last = s
                .end
                .checked_sub(1)
                .and_then(|e| index.get(e).copied().flatten());
            let (Some(first), Some(last)) = (first, last) else {
                continue;
            };
            let start = words.boxes.len();
            words.boxes.extend(layer.text.line_boxes(first..last + 1));
            words
                .words
                .push((first..last + 1, start..words.boxes.len(), band));
        }
        words.words.shrink_to_fit();
        words.boxes.shrink_to_fit();
        let words = Arc::new(words);
        let stalest = (self.memo.len() >= MEMO_CAP)
            .then(|| self.memo.iter().min_by_key(|(_, m)| m.used))
            .flatten()
            .map(|(key, _)| *key);
        if let Some(key) = stalest {
            self.memo.remove(&key);
        }
        let memo = Memo {
            layer: id,
            level,
            generation,
            known,
            used: self.asks,
            words: Arc::clone(&words),
        };
        self.memo.insert((doc, page), memo);
        words
    }
}

/// Read-time source of hard words for page shading.
pub trait ShadingSource {
    /// `page`'s hard words, planned again only when something changed.
    fn page(&mut self, doc: DocId, page: usize, layer: &Arc<TextLayer>, level: u8) -> Arc<Words>;
}

impl ShadingSource for Vocab {
    fn page(&mut self, doc: DocId, page: usize, layer: &Arc<TextLayer>, level: u8) -> Arc<Words> {
        Vocab::page(self, doc, page, layer, level)
    }
}

/// The level cache answers what a word list asks for.
impl Levels for Vocab {
    fn coming(&self) -> bool {
        Vocab::coming(self)
    }

    fn ready(&self) -> bool {
        Vocab::ready(self)
    }

    fn bands(&mut self, keys: &[String]) -> Vec<Option<u8>> {
        Vocab::bands(self, keys)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn span(start: usize, end: usize) -> Span {
        Span { start, end }
    }

    fn layer(words: &str) -> Arc<TextLayer> {
        let box_ = Bounds {
            x0: 0.0,
            y0: 0.0,
            x1: 10.0,
            y1: 20.0,
        };
        let chars = words.chars().map(|ch| (ch, box_));
        let text = mareader_pdf::PageText::from_lines([(false, chars.collect())]);
        Arc::new(TextLayer {
            text,
            ..TextLayer::default()
        })
    }

    #[test]
    fn nothing_is_hard_in_a_page_that_is_not_english() {
        let turkish = layer(
            "Küçük bir kasabanın deniz kenarında eski bir fener vardı ve her akşam bekçi demir merdivenlerden yukarı çıkardı",
        );
        let Ok(doc) = crate::sample::doc() else {
            return;
        };
        let mut vocab = Vocab::default();
        // Told it isn't English, then told nothing and read off the page.
        assert!(
            vocab
                .page_in(doc, 0, &turkish, 1, Some(false))
                .words
                .is_empty()
        );
        assert!(vocab.page_in(doc, 1, &turkish, 1, None).words.is_empty());
    }

    #[test]
    fn a_memorized_word_is_not_shaded_again() {
        let text: Vec<char> = "The Quick walk".chars().collect();
        let mut vocab = Vocab::default();
        vocab.known(1, ["quick"].into_iter());
        assert!(vocab.hides(&text, &span(4, 9)), "Quick is the one kept");
        assert!(!vocab.hides(&text, &span(10, 14)), "walk is still hard");
    }

    #[test]
    fn the_memorized_set_waits_for_the_library_stamp_to_move() {
        let mut vocab = Vocab::default();
        vocab.known(1, ["run"].into_iter());
        vocab.known(1, ["walk"].into_iter());
        assert!(vocab.known.contains("run") && !vocab.known.contains("walk"));
        vocab.known(2, ["walk"].into_iter());
        assert!(vocab.known.contains("walk") && !vocab.known.contains("run"));
        assert_eq!(vocab.known_stamp, 2);
    }
}
