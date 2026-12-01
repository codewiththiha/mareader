//! Each book's notes and words as Space counts them, for library cards.

use std::collections::BTreeMap;

use mareader_library::{BookId, Library};

use super::notes::kept;
use super::query::met;

/// One book's highlights, notes and bookmarks, and its words met.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tally {
    pub notes: usize,
    pub words: usize,
}

impl Tally {
    pub fn is_empty(self) -> bool {
        self.notes == 0 && self.words == 0
    }
}

/// Every book with a note or a word, counted as Space's rails count them.
pub fn tally(lib: &Library) -> BTreeMap<BookId, Tally> {
    let mut out: BTreeMap<BookId, Tally> = BTreeMap::new();
    for mark in kept(lib) {
        out.entry(mark.book.value).or_default().notes += 1;
    }
    for m in met(lib) {
        out.entry(m.seen.book.value).or_default().words += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use mareader_library::{DeviceId, Library, NewMark, NewWord, Spot};

    use super::super::*;

    use super::super::test_support::book;

    fn word(lemma: &str) -> NewWord {
        NewWord {
            lemma: lemma.into(),
            form: lemma.into(),
            context: format!("The {lemma} stood by the door."),
            ..NewWord::default()
        }
    }

    #[test]
    fn a_book_counts_what_spaces_rooms_show_for_it() {
        let mut lib = Library::new(DeviceId(1));
        let (dune, emma) = (book(&mut lib, "Dune", 1), book(&mut lib, "Emma", 2));
        let lone = book(&mut lib, "Lone", 3);
        let at = Spot::Page {
            page: 2,
            rect: [0.1, 0.2, 0.8, 0.3],
        };
        lib.add_mark(dune, NewMark::bookmark("Chapter 3".into(), at), 2_000);
        let explained = NewMark::explain("spice".into(), String::new(), at);
        lib.add_mark(dune, explained, 3_000);
        for lemma in ["lintel", "sconce"] {
            lib.record_word(dune, word(lemma), 4_000);
        }
        lib.record_word(emma, word("lintel"), 5_000);
        let counts = tally(&lib);
        let dune_tally = Tally { notes: 1, words: 2 };
        let explain_out = "Explain's own mark stays out";
        assert_eq!(counts.get(&dune), Some(&dune_tally), "{explain_out}");
        assert_eq!(counts.get(&emma), Some(&Tally { notes: 0, words: 1 }));
        assert_eq!(counts.get(&lone), None, "a book with neither isn't listed");
        let all = view(&lib, &Filter::default());
        let rail: Vec<usize> = all.books.iter().map(|s| s.count).collect();
        assert_eq!(rail, [2, 1], "the same counts as Vocabs' rail");
        let notes = notes(&lib, &NotesFilter::default());
        assert_eq!(notes.total, 1, "the same count as the Notes room");
    }
}
