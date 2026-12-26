//! Saved marks and AI answers grouped into per-book rows.
//!
//! Rows follow reading order; Explain's private marks stay out of Space.

use std::collections::BTreeMap;

use mareader_library::{AiSelection, BookId, Library, Mark, MarkId, MarkKind, Spot, Style};

use super::Shelf;
use crate::notes_panel::{query, reading_order};

/// The chips over the notes: everything, those written in, or bookmarks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kept {
    #[default]
    All,
    Highlights,
    Notes,
    Bookmarks,
    Ai,
}

impl Kept {
    pub const ALL: [Kept; 5] = [
        Kept::All,
        Kept::Highlights,
        Kept::Notes,
        Kept::Bookmarks,
        Kept::Ai,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Kept::All => "All",
            Kept::Highlights => "Highlights",
            Kept::Notes => "Notes",
            Kept::Bookmarks => "Bookmarks",
            Kept::Ai => "AI selection results",
        }
    }

    fn holds(self, mark: &Mark) -> bool {
        match self {
            Kept::All => true,
            Kept::Highlights => mark.kind == MarkKind::Highlight,
            Kept::Notes => mark.kind == MarkKind::Note || mark.note.value.is_some(),
            Kept::Bookmarks => mark.kind == MarkKind::Bookmark,
            Kept::Ai => false,
        }
    }
}

/// The order the notes stand in, newest written first by default.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum NotesSort {
    #[default]
    Newest,
    Oldest,
    BookPage,
}

impl NotesSort {
    pub const ALL: [NotesSort; 3] = [NotesSort::Newest, NotesSort::Oldest, NotesSort::BookPage];

    pub fn label(self) -> &'static str {
        match self {
            NotesSort::Newest => "Newest first",
            NotesSort::Oldest => "Oldest first",
            NotesSort::BookPage => "Book & page order",
        }
    }
}

/// Which notes show; the window keeps it while the page is away.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct NotesFilter {
    pub text: String,
    pub book: Option<BookId>,
    pub kept: Kept,
    pub sort: NotesSort,
    /// A heading per book; off lays every note in one list.
    pub grouped: bool,
}

impl Default for NotesFilter {
    fn default() -> Self {
        Self {
            text: String::new(),
            book: None,
            kept: Kept::All,
            sort: NotesSort::Newest,
            grouped: true,
        }
    }
}

/// One highlight, note or bookmark, ready to draw.
#[derive(Clone, Debug, PartialEq)]
pub struct NoteRow {
    pub id: MarkId,
    pub book: BookId,
    /// The words marked, or a bookmark's name.
    pub quote: String,
    pub note: Option<String>,
    pub style: Style,
    pub standalone_note: bool,
    pub bookmark: bool,
    pub spot: Spot,
    /// The page, when the spot names one without the book open.
    pub page: Option<usize>,
    pub added: u64,
}

/// One book's notes under its title.
#[derive(Clone, Debug, PartialEq)]
pub struct NoteGroup {
    pub book: BookId,
    pub title: String,
    pub rows: Vec<NoteRow>,
}

/// Saved selection answers in one book.
#[derive(Clone, Debug, PartialEq)]
pub struct AiNoteGroup {
    pub book: BookId,
    pub title: String,
    pub rows: Vec<AiSelection>,
}

/// Everything the notes page shows for one filter.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NotesView {
    pub groups: Vec<NoteGroup>,
    pub ai_groups: Vec<AiNoteGroup>,
    /// The books in the rail, each with every note it holds.
    pub books: Vec<Shelf>,
    /// Every note in every book, for the rail's first row.
    pub total: usize,
    /// The chips' counts in the picked book, ignoring the search.
    pub counts: [usize; 5],
    /// The rows shown, after the chips and the search.
    pub shown: usize,
}

/// Reads `lib`'s marks into the rows `filter` keeps.
pub fn notes(lib: &Library, filter: &NotesFilter) -> NotesView {
    let marks: Vec<&Mark> = kept(lib).collect();
    let mut books = shelves(lib, &marks);
    let saved: Vec<_> = lib
        .books()
        .flat_map(|book| lib.ai_selections(book.id))
        .collect();
    for item in &saved {
        if let Some(shelf) = books.iter_mut().find(|b| b.id == item.book.value) {
            shelf.count += 1;
        } else if let Some(book) = lib.book(item.book.value) {
            books.push(Shelf {
                id: book.id,
                title: book.title.value.clone(),
                format: book.format,
                count: 1,
            });
        }
    }
    books.sort_by(|a, b| a.title.cmp(&b.title).then(a.id.cmp(&b.id)));
    let book = filter.book.filter(|b| books.iter().any(|s| s.id == *b));
    let mine: Vec<&Mark> = marks
        .iter()
        .copied()
        .filter(|m| book.is_none_or(|b| m.book.value == b))
        .collect();
    let mut counts = Kept::ALL.map(|k| mine.iter().filter(|m| k.holds(m)).count());
    let ai_count = saved
        .iter()
        .filter(|s| book.is_none_or(|id| id == s.book.value))
        .count();
    counts[0] += ai_count;
    if let Some(count) = counts.get_mut(Kept::Ai as usize) {
        *count = ai_count;
    }
    let terms = query::terms(&filter.text);
    let kept = |m: &&Mark| {
        let note = m.note.value.as_deref().unwrap_or("");
        filter.kept.holds(m) && query::keeps(&terms, &[&m.word, note])
    };
    let rows: Vec<&Mark> = mine.into_iter().filter(kept).collect();
    let mut ai_groups = Vec::new();
    if matches!(filter.kept, Kept::All | Kept::Ai) {
        for shelf in &books {
            if book.is_some_and(|id| id != shelf.id) {
                continue;
            }
            let items: Vec<_> = saved
                .iter()
                .filter(|s| {
                    s.book.value == shelf.id
                        && query::keeps(&terms, &[&s.source, &s.result, &s.name])
                })
                .map(|s| (*s).clone())
                .collect();
            if !items.is_empty() {
                ai_groups.push(AiNoteGroup {
                    book: shelf.id,
                    title: shelf.title.clone(),
                    rows: items,
                });
            }
        }
    }
    let ai_shown: usize = ai_groups.iter().map(|g| g.rows.len()).sum();
    NotesView {
        shown: rows.len() + ai_shown,
        groups: groups(lib, rows, filter),
        ai_groups,
        total: marks.len() + saved.len(),
        books,
        counts,
    }
}

/// The rows in `sort` order, book by book or in one list.
fn groups(lib: &Library, rows: Vec<&Mark>, filter: &NotesFilter) -> Vec<NoteGroup> {
    fn order(marks: &mut [&Mark], sort: NotesSort) {
        match sort {
            NotesSort::Newest => marks.sort_by_key(|a| std::cmp::Reverse(a.added)),
            NotesSort::Oldest => marks.sort_by_key(|a| a.added),
            NotesSort::BookPage => {
                marks.sort_by_key(|m| (reading_order(&m.spot), m.added));
            }
        }
    }
    if !filter.grouped {
        let mut marks: Vec<&Mark> = rows;
        match filter.sort {
            NotesSort::BookPage => {
                marks.sort_by(|a, b| {
                    let title = |m: &Mark| {
                        lib.book(m.book.value)
                            .map_or("", |bk| bk.title.value.as_str())
                    };
                    title(a)
                        .cmp(title(b))
                        .then(reading_order(&a.spot).cmp(&reading_order(&b.spot)))
                        .then(a.added.cmp(&b.added))
                });
            }
            sort => order(&mut marks, sort),
        }
        let mut books: Vec<BookId> = Vec::new();
        for m in &marks {
            if !books.contains(&m.book.value) {
                books.push(m.book.value);
            }
        }
        let title = match books.as_slice() {
            [only] => lib
                .book(*only)
                .map_or_else(String::new, |b| b.title.value.clone()),
            _ => String::new(),
        };
        let book = books.first().copied().unwrap_or(BookId(0));
        return vec![NoteGroup {
            book,
            title,
            rows: marks.into_iter().map(row).collect(),
        }];
    }
    let mut by: BTreeMap<BookId, Vec<&Mark>> = BTreeMap::new();
    for m in rows {
        by.entry(m.book.value).or_default().push(m);
    }
    let mut out: Vec<(u64, u64, NoteGroup)> = by
        .into_iter()
        .map(|(book, mut marks)| {
            order(&mut marks, filter.sort);
            let first = marks.iter().map(|m| m.added).min().unwrap_or(0);
            let last = marks.iter().map(|m| m.added).max().unwrap_or(0);
            let title = lib.book(book).map(|b| b.title.value.clone());
            let group = NoteGroup {
                book,
                title: title.unwrap_or_default(),
                rows: marks.into_iter().map(row).collect(),
            };
            (first, last, group)
        })
        .collect();
    match filter.sort {
        NotesSort::Newest => {
            out.sort_by(|a, b| b.1.cmp(&a.1).then(a.2.title.cmp(&b.2.title)));
        }
        NotesSort::Oldest => {
            out.sort_by(|a, b| a.0.cmp(&b.0).then(a.2.title.cmp(&b.2.title)));
        }
        NotesSort::BookPage => {
            out.sort_by(|a, b| a.2.title.cmp(&b.2.title).then(a.2.book.cmp(&b.2.book)));
        }
    }
    out.into_iter().map(|(_, _, g)| g).collect()
}

fn row(m: &Mark) -> NoteRow {
    let page = match m.spot {
        Spot::Page { page, .. } => Some(page),
        Spot::Chars { from, .. } => Some(from[0]),
        Spot::Text { .. } | Spot::Blocks { .. } => None,
    };
    NoteRow {
        id: m.id,
        book: m.book.value,
        quote: m.word.clone(),
        note: m.note.value.clone(),
        style: m.look(),
        standalone_note: m.kind == MarkKind::Note,
        bookmark: m.kind == MarkKind::Bookmark,
        spot: m.spot,
        page,
        added: m.added,
    }
}

/// The marks Space shows: living, in a held book, Explain's own left out.
pub(super) fn kept(lib: &Library) -> impl Iterator<Item = &Mark> {
    lib.every_mark()
        .filter(move |m| m.kind != MarkKind::Explain && lib.book(m.book.value).is_some())
}

/// Each book with a note, by title.
fn shelves(lib: &Library, marks: &[&Mark]) -> Vec<Shelf> {
    let mut counts: BTreeMap<BookId, usize> = BTreeMap::new();
    for m in marks {
        *counts.entry(m.book.value).or_default() += 1;
    }
    let mut out: Vec<Shelf> = counts
        .into_iter()
        .filter_map(|(id, count)| {
            let book = lib.book(id)?;
            Some(Shelf {
                id,
                title: book.title.value.clone(),
                format: book.format,
                count,
            })
        })
        .collect();
    out.sort_by(|a, b| a.title.cmp(&b.title).then(a.id.cmp(&b.id)));
    out
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use mareader_library::{ContentId, DeviceId, Library, Measure, NewMark, Opened, Pen, Spot};

    use super::super::*;

    fn book(lib: &mut Library, title: &str, content: u128) -> BookId {
        let opened = Opened {
            path: PathBuf::from(format!("/{title}.pdf")),
            measure: Measure {
                content: ContentId(content),
                stamp: Default::default(),
            },
            format: Format::Pdf,
            title: title.to_owned(),
            author: None,
        };
        lib.record_open(opened, 1_000)
    }

    fn at(page: usize) -> Spot {
        Spot::Page {
            page,
            rect: [0.1, 0.2, 0.8, 0.3],
        }
    }

    fn lit(words: &str, page: usize) -> NewMark {
        NewMark::highlight(words.to_owned(), at(page), Pen::Full, None)
    }

    /// Dune: two highlights, one noted, and Explain's own mark. Emma, marked
    /// later: a bookmark.
    fn shelf() -> (Library, BookId, BookId) {
        let mut lib = Library::new(DeviceId(1));
        let (dune, emma) = (book(&mut lib, "Dune", 1), book(&mut lib, "Emma", 2));
        let late = lib.add_mark(dune, lit("spice must flow", 9), 2_000);
        lib.add_mark(dune, lit("fear is the mind-killer", 3), 3_000);
        let explained = NewMark::explain("arrakis".into(), String::new(), at(1));
        lib.add_mark(dune, explained, 4_000);
        if let Some(id) = late {
            lib.set_note(id, Some("Ask about the guild".into()), 5_000);
        }
        lib.add_mark(emma, NewMark::bookmark("Chapter 3".into(), at(40)), 6_000);
        (lib, dune, emma)
    }

    fn quotes(view: &NotesView) -> Vec<&str> {
        let rows = view.groups.iter().flat_map(|g| &g.rows);
        rows.map(|r| r.quote.as_str()).collect()
    }

    #[test]
    fn every_book_groups_its_notes_in_reading_order_and_explain_stays_out() {
        let (lib, ..) = shelf();
        let view = notes(&lib, &NotesFilter::default());
        let titles: Vec<&str> = view.groups.iter().map(|g| g.title.as_str()).collect();
        assert_eq!(titles, ["Emma", "Dune"], "the latest marked book first");
        let want = ["Chapter 3", "fear is the mind-killer", "spice must flow"];
        assert_eq!(quotes(&view), want);
        assert_eq!((view.total, view.shown), (3, 3));
        assert_eq!(view.counts, [3, 2, 1, 1, 0]);
        let pages: Vec<Option<usize>> = view.groups[1].rows.iter().map(|r| r.page).collect();
        assert_eq!(pages, [Some(3), Some(9)]);
    }

    #[test]
    fn a_book_the_chips_and_the_search_narrow_the_rows() {
        let (lib, dune, _) = shelf();
        let mut filter = NotesFilter {
            book: Some(dune),
            ..NotesFilter::default()
        };
        let view = notes(&lib, &filter);
        assert_eq!(
            quotes(&view),
            ["fear is the mind-killer", "spice must flow"]
        );
        assert_eq!(
            view.counts,
            [2, 2, 1, 0, 0],
            "the chips count the book picked"
        );
        let rail: Vec<(&str, usize)> = view
            .books
            .iter()
            .map(|s| (s.title.as_str(), s.count))
            .collect();
        assert_eq!(
            rail,
            [("Dune", 2), ("Emma", 1)],
            "the rail keeps every book"
        );
        filter.kept = Kept::Highlights;
        assert_eq!(
            quotes(&notes(&lib, &filter)),
            ["fear is the mind-killer", "spice must flow"]
        );
        filter.kept = Kept::Notes;
        assert_eq!(quotes(&notes(&lib, &filter)), ["spice must flow"]);
        filter.kept = Kept::All;
        filter.text = "GUILD".into();
        assert_eq!(
            quotes(&notes(&lib, &filter)),
            ["spice must flow"],
            "notes are searched"
        );
        filter.book = None;
        filter.text = String::new();
        filter.kept = Kept::Bookmarks;
        assert_eq!(quotes(&notes(&lib, &filter)), ["Chapter 3"]);
    }

    #[test]
    fn the_seeded_marks_fill_three_books() {
        let mut lib = Library::new(DeviceId(1));
        for (i, title) in ["Ann", "Bea", "Cy"].iter().enumerate() {
            book(&mut lib, title, i as u128 + 1);
        }
        assert_eq!(seed_marks(&mut lib, 10_000_000_000), 9);
        let view = notes(&lib, &NotesFilter::default());
        assert_eq!(view.groups.len(), 3);
        assert_eq!(view.counts, [9, 7, 4, 2, 0]);
    }

    #[test]
    fn stress_fixture_spreads_long_ai_answers_across_many_books() {
        let mut lib = Library::new(DeviceId(1));
        for index in 0..24 {
            book(
                &mut lib,
                &format!("Stress volume {index:02}"),
                index as u128 + 1,
            );
        }
        seed_notes_stress(&mut lib, 50_000);

        let view = notes(&lib, &NotesFilter::default());
        assert_eq!(
            view.groups
                .iter()
                .map(|group| group.rows.len())
                .sum::<usize>(),
            192
        );
        assert_eq!(view.groups.len(), 24);
        assert_eq!(view.ai_groups.len(), 24);
        assert!(view.ai_groups.iter().all(|group| group.rows.len() == 4));
        assert!(
            view.ai_groups
                .iter()
                .flat_map(|group| &group.rows)
                .all(|row| { row.source.len() > 1_000 && row.result.len() > 3_000 })
        );
    }

    #[test]
    fn saved_ai_selections_appear_in_all_and_search() {
        let (mut lib, ..) = shelf();
        seed_ai_notes(&mut lib, 8_000);
        let all = notes(&lib, &NotesFilter::default());
        assert_eq!(all.total, 4);
        assert_eq!(all.counts, [4, 2, 1, 1, 1]);
        let ai = notes(
            &lib,
            &NotesFilter {
                kept: Kept::Ai,
                ..NotesFilter::default()
            },
        );
        assert_eq!(ai.shown, 1);
        assert!(ai.groups.is_empty());
        assert_eq!(ai.ai_groups.len(), 1);
        assert_eq!(all.ai_groups.iter().map(|g| g.rows.len()).sum::<usize>(), 1);
        let filter = NotesFilter {
            text: "passage".into(),
            ..NotesFilter::default()
        };
        let found = notes(&lib, &filter);
        assert_eq!(found.shown, 1);
        let filter = NotesFilter {
            kept: Kept::Bookmarks,
            ..NotesFilter::default()
        };
        assert!(notes(&lib, &filter).ai_groups.is_empty());
    }
}
