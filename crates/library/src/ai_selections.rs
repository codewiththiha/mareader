//! Selection AI answers saved with their book, separate from highlights.

use std::hash::{BuildHasher, RandomState};

use serde::{Deserialize, Serialize};

use crate::clock::{Field, Stamp};
use crate::extra::Extra;
use crate::id::{AiSelectionId, BookId};
use crate::library::Library;
use crate::marks::Spot;

/// A completed answer and the selection it was asked about.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AiSelection {
    pub id: AiSelectionId,
    pub book: Field<BookId>,
    /// A stable skill key, including custom skills.
    pub skill: String,
    /// The skill's name at the time of the request.
    pub name: String,
    pub spot: Spot,
    /// The selected text, kept to detect a changed passage.
    pub source: String,
    /// The translation target at the time of the request.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    pub result: String,
    /// Work was still running when this record was saved.
    #[serde(default)]
    pub pending: bool,
    pub by: String,
    pub added: u64,
    pub alive: Field<bool>,
    #[serde(flatten)]
    pub extra: Extra,
}

/// A completed selection answer to save.
#[derive(Clone, Debug, PartialEq)]
pub struct NewAiSelection {
    pub skill: String,
    pub name: String,
    pub spot: Spot,
    pub source: String,
    pub language: Option<String>,
    pub result: String,
    pub pending: bool,
    pub by: String,
}

impl Library {
    /// Changes when a selection answer is saved or removed.
    pub fn ai_selections_stamp(&self) -> u64 {
        self.ai_selections.stamp()
    }

    /// A book's saved answers, oldest first.
    pub fn ai_selections(&self, book: BookId) -> Vec<&AiSelection> {
        let mut out: Vec<_> = self
            .ai_selections
            .values()
            .filter(|s| s.alive.value && s.book.value == book)
            .collect();
        out.sort_by_key(|s| (s.added, s.id));
        out
    }

    pub fn ai_selection(&self, id: AiSelectionId) -> Option<&AiSelection> {
        self.ai_selections.get(&id).filter(|s| s.alive.value)
    }

    /// Saves an independent answer; overlapping selections are not replaced.
    pub fn add_ai_selection(
        &mut self,
        book: BookId,
        new: NewAiSelection,
        wall_ms: u64,
    ) -> Option<AiSelectionId> {
        self.book(book)?;
        let at = self.clock.tick(wall_ms);
        let id = self.new_ai_selection_id(at);
        let selection = AiSelection {
            id,
            book: Field::new(book, at),
            skill: new.skill,
            name: new.name,
            spot: new.spot,
            source: new.source,
            language: new.language,
            result: new.result,
            pending: new.pending,
            by: new.by,
            added: wall_ms,
            alive: Field::new(true, at),
            extra: Extra::default(),
        };
        self.ai_selections.insert(id, selection);
        Some(id)
    }

    /// Removes or restores an answer, unless its book's data was erased.
    pub fn set_ai_selection_alive(&mut self, id: AiSelectionId, alive: bool, wall_ms: u64) -> bool {
        let Some(selection) = self.ai_selections.get(&id) else {
            return false;
        };
        let erased = alive && self.erased(selection.book.value, selection.alive.at);
        if selection.alive.value == alive || self.book(selection.book.value).is_none() || erased {
            return false;
        }
        let at = self.clock.tick(wall_ms);
        if let Some(selection) = self.ai_selections.get_mut(&id) {
            selection.alive = Field::new(alive, at);
        }
        true
    }

    /// Marks a failed write for retry with the current record contents.
    pub fn retry_ai_selection(&mut self, id: AiSelectionId) {
        let _ = self.ai_selections.get_mut(&id);
    }

    pub(crate) fn move_ai_selections(&mut self, gone: BookId, keeper: BookId, at: Stamp) {
        for selection in self
            .ai_selections
            .values_mut_where(|s| s.book.value == gone)
        {
            selection.book = Field::new(keeper, at);
        }
    }

    fn new_ai_selection_id(&self, at: Stamp) -> AiSelectionId {
        let state = RandomState::new();
        let seed = (at.ms, at.counter, self.device().0);
        let half = |salt: u8| u128::from(state.hash_one((seed, salt)));
        let mut id = AiSelectionId(half(1) << 64 | half(2));
        while self.ai_selections.contains_key(&id) {
            id = AiSelectionId(id.0.wrapping_add(1));
        }
        id
    }
}

#[cfg(test)]
mod tests {
    use crate::disk::Folder;
    use crate::tests::save;
    use crate::tests::support::{opened, unsent};
    use crate::{BookId, Data, DeviceId, Format, Kind, Library, NewAiSelection, Spot};

    const A: DeviceId = DeviceId(1);
    const B: DeviceId = DeviceId(2);

    fn selection(spot: Spot, text: &str) -> NewAiSelection {
        NewAiSelection {
            skill: "simplify".into(),
            name: "Simplify".into(),
            spot,
            source: "a passage".into(),
            language: None,
            result: text.into(),
            pending: false,
            by: "example model".into(),
        }
    }

    #[test]
    fn selections_round_trip_and_overlaps_remain_distinct() {
        let dir = tempfile::tempdir().unwrap();
        let folder = Folder::new(dir.path());
        let mut lib = folder.load(A).library;
        let book = lib.record_open(opened("/a.epub", 1, Format::Epub, None), 1_000);
        let spot = Spot::Blocks {
            from: [3, 4],
            to: [5, 120],
        };
        let mut translation = selection(spot, "one");
        translation.language = Some("my".into());
        let first = lib.add_ai_selection(book, translation, 2_000).unwrap();
        let second = lib
            .add_ai_selection(book, selection(spot, "two"), 2_100)
            .unwrap();
        assert_ne!(first, second);
        assert!(
            lib.add_ai_selection(BookId(99), selection(spot, "x"), 2_200)
                .is_none()
        );
        save(&folder, &mut lib);
        let mut back = folder.load(A).library;
        let saved = back.ai_selection(first).unwrap();
        assert_eq!(
            (saved.spot, saved.source.as_str(), saved.result.as_str()),
            (spot, "a passage", "one")
        );
        assert_eq!(saved.language.as_deref(), Some("my"));
        assert_eq!(back.ai_selections(book).len(), 2);
        back.take_dirty();
        assert!(back.set_ai_selection_alive(first, false, 3_000));
        let rows = unsent(&mut back);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].kind, Kind::AiSelection);
        assert_eq!(back.ai_selections(book).len(), 1);
        assert!(back.set_ai_selection_alive(first, true, 3_100));
    }

    #[test]
    fn selections_sync_and_erased_book_data_cannot_be_restored() {
        let mut lib = Library::new(A);
        let book = lib.record_open(opened("/a.pdf", 1, Format::Pdf, None), 1_000);
        let spot = Spot::Chars {
            from: [0, 4],
            to: [1, 9],
        };
        let id = lib
            .add_ai_selection(book, selection(spot, "answer"), 2_000)
            .unwrap();
        assert_eq!(lib.receipt(&[book]).ai_selections, 1);
        assert!(lib.receipt(&[book]).has_data());
        let mut other = Library::new(B);
        other.absorb(unsent(&mut lib), 2_100);
        assert_eq!(other.ai_selection(id).unwrap().spot, spot);
        assert!(other.set_ai_selection_alive(id, false, 2_200));
        lib.absorb(unsent(&mut other), 2_300);
        assert!(lib.ai_selection(id).is_none());
        assert!(lib.set_ai_selection_alive(id, true, 2_400));
        lib.remove_books(&[book], Data::Delete, 2_500);
        let saved = lib.ai_selections.get(&id).unwrap();
        assert!(saved.source.is_empty() && saved.result.is_empty());
        lib.record_open(opened("/a.pdf", 1, Format::Pdf, None), 2_600);
        assert!(!lib.set_ai_selection_alive(id, true, 2_700));
    }
}
