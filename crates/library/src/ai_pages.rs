//! Pages the AI summarized, translated or simplified, kept with the book.

use std::hash::{BuildHasher, RandomState};

use serde::{Deserialize, Serialize};

use crate::clock::{Field, Stamp};
use crate::extra::Extra;
use crate::id::{AiPageId, BookId};
use crate::library::Library;

/// What was asked of the page.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "do", rename_all = "snake_case")]
pub enum AiTask {
    Summary,
    /// A summary as key points.
    Points,
    Translate {
        language: String,
    },
    Simplify,
}

/// The part of the book a result covers.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PageSpan {
    /// A PDF's page.
    Page { page: usize },
    /// A book's text from `[block, byte]` up to `[block, byte]`.
    Blocks { from: [usize; 2], to: [usize; 2] },
    /// A PDF's pages `from` to `to`, both in, asked as one.
    Pages { from: usize, to: usize },
}

/// One page's result. Only `book` and `alive` change.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AiPage {
    pub id: AiPageId,
    pub book: Field<BookId>,
    pub task: AiTask,
    pub span: PageSpan,
    /// A hash of the text sent, to tell when the page has changed.
    pub source: String,
    /// The result as the app reads it, kept as written.
    pub result: String,
    /// The provider and model, as the bubble's menu names them.
    pub by: String,
    /// When it was made, in wall milliseconds.
    pub added: u64,
    pub alive: Field<bool>,
    #[serde(flatten)]
    pub extra: Extra,
}

/// A result to keep.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewAiPage {
    pub task: AiTask,
    pub span: PageSpan,
    pub source: String,
    pub result: String,
    pub by: String,
}

impl Library {
    /// New whenever any result changes; caches of results key on it.
    pub fn ai_pages_stamp(&self) -> u64 {
        self.ai_pages.stamp()
    }

    /// `book`'s living results, oldest first.
    pub fn ai_pages(&self, book: BookId) -> Vec<&AiPage> {
        let mut out: Vec<&AiPage> = self
            .ai_pages
            .values()
            .filter(|p| p.alive.value && p.book.value == book)
            .collect();
        out.sort_by_key(|p| (p.added, p.id));
        out
    }

    /// Whether `book` keeps any result, without sorting them.
    pub fn has_ai_pages(&self, book: BookId) -> bool {
        let of = |p: &AiPage| p.alive.value && p.book.value == book;
        self.ai_pages.values().any(of)
    }

    pub fn ai_page(&self, id: AiPageId) -> Option<&AiPage> {
        self.ai_pages.get(&id).filter(|p| p.alive.value)
    }

    /// Keeps a result; it replaces one for the same task and span.
    pub fn add_ai_page(&mut self, book: BookId, new: NewAiPage, wall_ms: u64) -> Option<AiPageId> {
        self.book(book)?;
        let same = |p: &&AiPage| p.task == new.task && p.span == new.span;
        let old: Vec<AiPageId> = self
            .ai_pages(book)
            .into_iter()
            .filter(same)
            .map(|p| p.id)
            .collect();
        let at = self.clock.tick(wall_ms);
        for id in old {
            if let Some(page) = self.ai_pages.get_mut(&id) {
                page.alive = Field::new(false, at);
            }
        }
        let id = self.new_ai_page_id(at);
        let page = AiPage {
            id,
            book: Field::new(book, at),
            task: new.task,
            span: new.span,
            source: new.source,
            result: new.result,
            by: new.by,
            added: wall_ms,
            alive: Field::new(true, at),
            extra: Extra::default(),
        };
        self.ai_pages.insert(id, page);
        Some(id)
    }

    /// Removes or brings back results; how many changed.
    pub fn set_ai_pages_alive(&mut self, ids: &[AiPageId], alive: bool, wall_ms: u64) -> usize {
        let flips = |id: &&AiPageId| {
            let page = self.ai_pages.get(id);
            page.is_some_and(|p| {
                let back = alive && self.erased(p.book.value, p.alive.at);
                p.alive.value != alive && self.book(p.book.value).is_some() && !back
            })
        };
        let ids: Vec<AiPageId> = ids.iter().filter(flips).copied().collect();
        if ids.is_empty() {
            return 0;
        }
        let at = self.clock.tick(wall_ms);
        for id in &ids {
            if let Some(page) = self.ai_pages.get_mut(id) {
                page.alive = Field::new(alive, at);
            }
        }
        ids.len()
    }

    /// `gone`'s results go to `keeper`, as a merge folding them decides.
    pub(crate) fn move_ai_pages(&mut self, gone: BookId, keeper: BookId, at: Stamp) {
        for page in self.ai_pages.values_mut_where(|p| p.book.value == gone) {
            page.book = Field::new(keeper, at);
        }
    }

    fn new_ai_page_id(&self, at: Stamp) -> AiPageId {
        let state = RandomState::new();
        let seed = (at.ms, at.counter, self.device().0);
        let half = |salt: u8| u128::from(state.hash_one((seed, salt)));
        let mut id = AiPageId(half(3) << 64 | half(4));
        while self.ai_pages.contains_key(&id) {
            id = AiPageId(id.0.wrapping_add(1));
        }
        id
    }
}

#[cfg(test)]
mod tests {
    use crate::disk::Folder;
    use crate::tests::save;
    use crate::tests::support::{opened, unsent};
    use crate::{AiTask, DeviceId, Format, Kind, Library, NewAiPage, PageSpan};

    const A: DeviceId = DeviceId(1);
    const B: DeviceId = DeviceId(2);

    fn french(page: usize, result: &str) -> NewAiPage {
        NewAiPage {
            task: AiTask::Translate {
                language: "French".into(),
            },
            span: PageSpan::Page { page },
            source: "00ff".into(),
            result: result.into(),
            by: "Gemini · flash".into(),
        }
    }

    fn results(lib: &Library, book: crate::BookId) -> Vec<String> {
        lib.ai_pages(book)
            .iter()
            .map(|p| p.result.clone())
            .collect()
    }

    #[test]
    fn a_redo_replaces_the_same_task_on_the_same_page() {
        let mut lib = Library::new(A);
        let book = lib.record_open(opened("/a.epub", 1, Format::Epub, None), 1_000);
        let first = lib.add_ai_page(book, french(3, "one"), 2_000).unwrap();
        let summary = NewAiPage {
            task: AiTask::Summary,
            ..french(3, "gist")
        };
        lib.add_ai_page(book, summary, 2_100).unwrap();
        lib.add_ai_page(book, french(4, "next page"), 2_200)
            .unwrap();
        let again = lib.add_ai_page(book, french(3, "two"), 2_300).unwrap();
        assert_ne!(again, first);
        assert_eq!(results(&lib, book), ["gist", "next page", "two"]);
        assert!(lib.ai_page(first).is_none());
        assert_eq!(
            lib.add_ai_page(crate::BookId(9), french(1, "x"), 2_400),
            None
        );
    }

    #[test]
    fn removing_one_is_a_tombstone_and_undo_brings_it_back() {
        let mut lib = Library::new(A);
        let book = lib.record_open(opened("/a.epub", 1, Format::Epub, None), 1_000);
        let id = lib.add_ai_page(book, french(0, "bonjour"), 2_000).unwrap();
        lib.take_dirty();
        assert_eq!(lib.set_ai_pages_alive(&[id], false, 3_000), 1);
        assert!(lib.ai_pages(book).is_empty());
        let kinds: Vec<Kind> = unsent(&mut lib).iter().map(|r| r.kind).collect();
        assert_eq!(kinds, [Kind::AiPage]);
        assert_eq!(lib.set_ai_pages_alive(&[id], false, 3_100), 0);
        assert_eq!(lib.set_ai_pages_alive(&[id], true, 3_200), 1);
        assert_eq!(results(&lib, book), ["bonjour"]);
    }

    #[test]
    fn results_are_saved_read_back_and_travel() {
        let dir = tempfile::tempdir().unwrap();
        let folder = Folder::new(dir.path());
        let mut lib = folder.load(A).library;
        let book = lib.record_open(opened("/a.epub", 1, Format::Epub, None), 1_000);
        let span = PageSpan::Blocks {
            from: [3, 0],
            to: [5, 120],
        };
        let new = NewAiPage {
            span: span.clone(),
            task: AiTask::Points,
            ..french(0, "{\"outs\":[]}")
        };
        let id = lib.add_ai_page(book, new, 2_000).unwrap();
        save(&folder, &mut lib);
        let mut back = folder.load(A).library;
        let page = back.ai_page(id).unwrap();
        assert_eq!((&page.span, &page.task), (&span, &AiTask::Points));
        let mut other = Library::new(B);
        other.record_open(opened("/elsewhere/a.epub", 1, Format::Epub, None), 1_100);
        back.mark_all();
        other.absorb(unsent(&mut back), 2_500);
        assert_eq!(results(&other, book), ["{\"outs\":[]}"]);
        other.set_ai_pages_alive(&[id], false, 3_000);
        back.absorb(unsent(&mut other), 3_500);
        assert!(back.ai_pages(book).is_empty(), "the removal came across");
    }

    #[test]
    fn a_group_of_pages_is_kept_in_its_own_shape() {
        let span = PageSpan::Pages { from: 2, to: 6 };
        let json = serde_json::to_string(&span).unwrap();
        assert_eq!(json, r#"{"pages":{"from":2,"to":6}}"#);
        let mut lib = Library::new(A);
        let book = lib.record_open(opened("/a.pdf", 1, Format::Epub, None), 1_000);
        let new = NewAiPage {
            span: span.clone(),
            ..french(0, "{}")
        };
        let id = lib.add_ai_page(book, new, 2_000).unwrap();
        assert_eq!(lib.ai_page(id).map(|p| &p.span), Some(&span));
    }
}
