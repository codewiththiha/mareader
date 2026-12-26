//! Filtered Space views of studied words and saved notes.
//!
//! [`view`] and [`notes`] turn library state into rows; [`Scope`] controls
//! sighting grouping, while word status remains shared across books.

mod csv;
mod notes;
mod query;
mod room;
mod seed;
mod seed_ai_notes;
mod seed_marks;
mod seed_notes_stress;
mod tally;

use mareader_library::{BookId, Format, LearnedBy, MeaningBy, RecallAnswer, WordId, WordStatus};

pub use csv::{CSV_NAME, csv};
pub use notes::{AiNoteGroup, Kept, NoteGroup, NoteRow, NotesFilter, NotesSort, NotesView, notes};
pub use query::{date, day, detail_row, history, view};
pub use room::Room;
pub(crate) use seed::{seed, seed_masonry};
pub(crate) use seed_ai_notes::{seed_ai_at, seed_ai_notes};
pub(crate) use seed_marks::seed_marks;
pub(crate) use seed_notes_stress::seed_notes_stress;
pub use tally::{Tally, tally};

/// What Space asks of words; each acts in every book.
#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    /// Never shaded or carded again.
    Memorize(Vec<WordId>),
    /// Memorized words go back to learning; the rest stay.
    Unmemorize(Vec<WordId>),
    /// Gone from Space, and carded again when met.
    Forget(Vec<WordId>),
    /// Remove the selected book-word occurrences and their study history.
    RemoveOccurrences(Vec<(BookId, WordId)>),
    /// Delete saved AI selection results, without changing unrelated marks.
    RemoveAiSelections(Vec<mareader_library::AiSelectionId>),
}

/// A row per book's sighting, or a row per word.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Scope {
    #[default]
    Books,
    Merged,
}

impl Scope {
    pub const ALL: [Scope; 2] = [Scope::Books, Scope::Merged];

    pub fn label(self) -> &'static str {
        match self {
            Scope::Books => "With books",
            Scope::Merged => "Merged",
        }
    }
}

/// The status tabs above the rows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Tab {
    #[default]
    All,
    Memorized,
    Learning,
    Missed,
}

impl Tab {
    pub const ALL: [Tab; 4] = [Tab::All, Tab::Memorized, Tab::Learning, Tab::Missed];

    pub fn label(self) -> &'static str {
        match self {
            Tab::All => "All",
            Tab::Memorized => status_label(WordStatus::Memorized),
            Tab::Learning => status_label(WordStatus::Learning),
            Tab::Missed => status_label(WordStatus::Missed),
        }
    }

    fn holds(self, status: WordStatus) -> bool {
        match self {
            Tab::All => true,
            Tab::Memorized => status == WordStatus::Memorized,
            Tab::Learning => status == WordStatus::Learning,
            Tab::Missed => status == WordStatus::Missed,
        }
    }
}

/// What the rows are grouped under.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Group {
    None,
    /// Not offered when merged: a merged row has many books.
    #[default]
    Book,
    Level,
    Day,
    Month,
    Status,
}

impl Group {
    pub const ALL: [Group; 6] = [
        Group::None,
        Group::Book,
        Group::Level,
        Group::Day,
        Group::Month,
        Group::Status,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Group::None => "None",
            Group::Book => "Book",
            Group::Level => "Level",
            Group::Day => "Day",
            Group::Month => "Month",
            Group::Status => "Status",
        }
    }
}

/// The rows' order inside each group.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Sort {
    #[default]
    Recent,
    Az,
    Hardest,
    Tries,
    Book,
}

impl Sort {
    pub const ALL: [Sort; 5] = [
        Sort::Recent,
        Sort::Az,
        Sort::Hardest,
        Sort::Tries,
        Sort::Book,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Sort::Recent => "Recent",
            Sort::Az => "A–Z",
            Sort::Hardest => "Hardest first",
            Sort::Tries => "Most tries",
            Sort::Book => "Book",
        }
    }
}

/// Which words show, and how; empty fields filter nothing.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Filter {
    /// Matched in the lemma, the meaning and the sentence, any case.
    pub text: String,
    pub book: Option<BookId>,
    /// CEFR bands, 1 (A1) to 6 (C2).
    pub levels: Vec<u8>,
    pub by: Option<LearnedBy>,
    /// Who wrote the meaning; older rows, which don't say, show only for none.
    pub meaning_by: Option<MeaningBy>,
    pub pos: Option<String>,
    pub tab: Tab,
    pub scope: Scope,
    pub group: Group,
    pub sort: Sort,
}

/// One word, as one book met it or as every book did.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    /// Unique in a view: the sighting's id, or the word's when merged.
    pub key: u128,
    pub word: WordId,
    pub lemma: String,
    pub pos: Option<String>,
    pub band: u8,
    pub status: WordStatus,
    pub meaning: String,
    /// The book's sentence around it.
    pub context: String,
    /// The form appearing in the chosen sentence.
    pub form: String,
    /// The titles of the books it was met in, most recent first.
    pub books: Vec<String>,
    /// The ids of `books`, in the same order.
    pub book_ids: Vec<BookId>,
    /// Where `context` was met, to open its book there.
    pub met_at: Option<MetAt>,
    /// When it was last met, in wall milliseconds.
    pub seen: u64,
    /// Answers given, summed over books; 0 for cards.
    pub tries: u32,
    pub by: LearnedBy,
    pub first_try: bool,
    pub synonyms: Vec<String>,
    pub usages: Vec<String>,
}

/// One recall session in a book.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct History {
    pub book: String,
    pub when: u64,
    pub answers: Vec<RecallAnswer>,
}

/// A sentence's book, and the words around the word to find it by.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MetAt {
    pub book: BookId,
    pub quote: String,
}

/// Rows under one heading; the heading is empty when ungrouped.
#[derive(Clone, Debug, PartialEq)]
pub struct Section {
    pub label: String,
    pub rows: Vec<Row>,
}

/// Rows per status tab, after every filter but the tab.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub all: usize,
    pub memorized: usize,
    pub learning: usize,
    pub missed: usize,
}

impl Counts {
    pub fn of(self, tab: Tab) -> usize {
        match tab {
            Tab::All => self.all,
            Tab::Memorized => self.memorized,
            Tab::Learning => self.learning,
            Tab::Missed => self.missed,
        }
    }
}

/// Recall answers and memorized words per level, after the filters.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    /// Reactive sightings answered on the first try.
    pub first_try: usize,
    /// Reactive sightings answered at all.
    pub answered: usize,
    /// Memorized rows at B1, B2, C1 and C2.
    pub by_level: [(u8, usize); 4],
}

impl Stats {
    /// First-try answers as a whole percentage; 0 with none answered.
    pub fn first_try_percent(&self) -> usize {
        (self.first_try * 100)
            .checked_div(self.answered)
            .unwrap_or(0)
    }
}

/// A book in the rail, with its sightings counted.
#[derive(Clone, Debug, PartialEq)]
pub struct Shelf {
    pub id: BookId,
    pub title: String,
    pub format: Format,
    pub count: usize,
}

/// Everything Space shows for one filter.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct View {
    pub sections: Vec<Section>,
    pub counts: Counts,
    pub stats: Stats,
    /// Each book with a sighting, by title.
    pub books: Vec<Shelf>,
    /// Every sighting, unfiltered: the rail's All books.
    pub total: usize,
    /// Each class a word has, sorted.
    pub poses: Vec<String>,
}

impl View {
    /// The rows shown, in order, across sections.
    pub fn rows(&self) -> impl Iterator<Item = &Row> {
        self.sections.iter().flat_map(|s| &s.rows)
    }
}

/// The bands the level chips offer: B1 to C2.
pub const BANDS: [u8; 4] = [3, 4, 5, 6];

pub fn status_label(status: WordStatus) -> &'static str {
    match status {
        WordStatus::Memorized => "Memorized",
        WordStatus::Learning => "Learning",
        WordStatus::Missed => "Missed",
    }
}

#[cfg(test)]
#[path = "space/test_support.rs"]
pub(super) mod test_support;

#[cfg(test)]
mod tests {
    use mareader_library::{DeviceId, Library, NewWord};

    use super::*;

    /// 2026-10-17 and 2026-11-16, UTC.
    const OCT: u64 = 1_792_225_800_000;
    const NOV: u64 = OCT + 30 * 86_400_000;

    use super::test_support::book;

    fn noun(lemma: &str, band: u8) -> NewWord {
        NewWord {
            lemma: lemma.into(),
            pos: Some("noun".into()),
            band,
            form: lemma.into(),
            context: format!("The {lemma} stood by the door."),
            meaning: format!("a kind of {lemma}"),
            ..NewWord::default()
        }
    }

    /// Dune and Emma: five sightings of four words, one memorized.
    fn shelf() -> Library {
        let mut lib = Library::new(DeviceId(1));
        let (dune, emma) = (book(&mut lib, "Dune", 1), book(&mut lib, "Emma", 2));
        lib.record_word(dune, noun("lintel", 5), OCT);
        lib.record_word(emma, noun("lintel", 5), NOV);
        let looked_up = NewWord {
            meaning_by: Some(MeaningBy::Dictionary),
            ..noun("sconce", 4)
        };
        let sconce = lib.record_word(dune, looked_up, NOV);
        let asked = |lemma, band, tries, first_try| NewWord {
            meaning_by: Some(MeaningBy::Ai),
            by: LearnedBy::Reactive,
            status: WordStatus::Missed,
            tries,
            first_try,
            ..noun(lemma, band)
        };
        lib.record_word(emma, asked("arcane", 6, 2, false), OCT);
        lib.record_word(dune, asked("gaunt", 3, 1, true), OCT);
        let memorized: Vec<WordId> = sconce.into_iter().collect();
        lib.set_word_status(&memorized, WordStatus::Memorized, NOV);
        lib
    }

    fn lemmas(view: &View) -> Vec<&str> {
        view.rows().map(|r| r.lemma.as_str()).collect()
    }

    fn labels(view: &View) -> Vec<&str> {
        view.sections.iter().map(|s| s.label.as_str()).collect()
    }

    fn az(scope: Scope) -> Filter {
        Filter {
            scope,
            group: Group::None,
            sort: Sort::Az,
            ..Filter::default()
        }
    }

    #[test]
    fn with_books_a_row_is_a_sighting_and_merged_a_word() {
        let lib = shelf();
        let books = view(&lib, &az(Scope::Books));
        assert_eq!(
            lemmas(&books),
            ["arcane", "gaunt", "lintel", "lintel", "sconce"]
        );
        assert_eq!((books.total, books.counts.all), (5, 5));
        let merged = view(&lib, &az(Scope::Merged));
        assert_eq!(lemmas(&merged), ["arcane", "gaunt", "lintel", "sconce"]);
        let lintel = merged.rows().find(|r| r.lemma == "lintel");
        let lintel = lintel.expect("lintel is listed");
        assert_eq!(lintel.books, ["Emma", "Dune"], "the latest book first");
        let emma = merged
            .books
            .iter()
            .find(|b| b.title == "Emma")
            .map(|b| b.id);
        assert_eq!(lintel.book_ids.first().copied(), emma, "ids follow titles");
        let at = lintel
            .met_at
            .as_ref()
            .expect("its sentence is met somewhere");
        assert_eq!(
            (Some(at.book), at.quote.as_str()),
            (emma, "The lintel stood by the door.")
        );
        assert_eq!(lintel.seen, NOV);
        let titles: Vec<&str> = merged.books.iter().map(|b| b.title.as_str()).collect();
        assert_eq!(titles, ["Dune", "Emma"]);
        assert_eq!(merged.books[0].count, 3);
    }

    #[test]
    fn merged_sentence_keeps_the_form_of_its_own_sighting() {
        let mut lib = Library::new(DeviceId(1));
        let older = book(&mut lib, "Older", 11);
        let newer = book(&mut lib, "Newer", 12);
        let earlier = NewWord {
            form: "ran".into(),
            context: "She ran home.".into(),
            ..noun("run", 2)
        };
        let later = NewWord {
            form: "run".into(),
            context: String::new(),
            ..noun("run", 2)
        };
        lib.record_word(older, earlier, OCT);
        lib.record_word(newer, later, NOV);
        let shown = view(&lib, &az(Scope::Merged));
        let row = shown.rows().next().expect("a merged word");
        assert_eq!((&*row.context, &*row.form), ("She ran home.", "ran"));
        assert_eq!(row.met_at.as_ref().map(|at| at.book), Some(older));
    }

    #[test]
    fn history_respects_the_selected_books_and_keeps_every_session() {
        use mareader_library::RecallAnswer;
        let mut lib = Library::new(DeviceId(1));
        let (one, two) = (book(&mut lib, "One", 11), book(&mut lib, "Two", 12));
        let answer = |text: &str| NewWord {
            by: LearnedBy::Reactive,
            answers: vec![RecallAnswer {
                text: text.into(),
                ..Default::default()
            }],
            ..noun("run", 2)
        };
        lib.record_word(one, answer("first"), OCT);
        lib.record_word(one, answer("second"), OCT + 1);
        lib.record_word(two, answer("third"), NOV);
        let merged = view(&lib, &az(Scope::Merged));
        let row = merged.rows().next().expect("a word");
        let all = history(&lib, row);
        assert_eq!(all.len(), 3);
        assert_eq!(all[0].answers[0].text, "third");
        let filter = Filter {
            book: Some(one),
            ..az(Scope::Merged)
        };
        let selected = view(&lib, &filter);
        let row = selected.rows().next().expect("a word");
        assert_eq!(history(&lib, row).len(), 2);
        let detail = detail_row(&lib, row.clone());
        assert_eq!(detail.books, ["One", "Two"]);
        assert_eq!(detail.seen, NOV);
        assert_eq!(history(&lib, &detail).len(), 3);
    }

    #[test]
    fn a_word_answered_in_two_books_keeps_its_tries_apart_and_sums_them_merged() {
        let mut lib = Library::new(DeviceId(1));
        let (one, two) = (book(&mut lib, "One", 21), book(&mut lib, "Two", 22));
        let answered = |status: WordStatus, first_try: bool| NewWord {
            by: LearnedBy::Reactive,
            status,
            tries: 3,
            first_try,
            ..noun("run", 2)
        };
        lib.record_word(one, answered(WordStatus::Missed, false), OCT);
        lib.record_word(two, answered(WordStatus::Learning, false), NOV);
        let apart = view(&lib, &az(Scope::Books));
        let rows: Vec<_> = apart.rows().filter(|r| r.lemma == "run").collect();
        assert_eq!(rows.len(), 2, "a row for each book it was met in");
        assert!(rows.iter().all(|r| r.tries == 3), "each book's own tries");
        assert!(
            rows.iter().all(|r| r.status == WordStatus::Learning),
            "the status is the word's, shared by both"
        );
        let merged = view(&lib, &az(Scope::Merged));
        let row = merged.rows().find(|r| r.lemma == "run").expect("a word");
        assert_eq!(row.tries, 6, "merged rows add the books' tries");
        assert!(!row.first_try);
        assert_eq!(row.books, ["Two", "One"]);
    }

    #[test]
    fn detail_lists_all_books_with_the_clicked_book_first() {
        let lib = shelf();
        let view = view(&lib, &az(Scope::Books));
        for (clicked, other) in [("Dune", "Emma"), ("Emma", "Dune")] {
            let source = view
                .rows()
                .find(|r| r.lemma == "lintel" && r.books == [clicked])
                .expect("sighting");
            let detail = detail_row(&lib, source.clone());
            assert_eq!(detail.books, [clicked, other]);
            assert_eq!(detail.book_ids.first(), source.book_ids.first());
            assert_eq!(detail.context, source.context);
            assert_eq!(detail.meaning, source.meaning);
        }
    }

    #[test]
    fn the_tabs_count_every_filter_but_their_own() {
        let lib = shelf();
        let filter = Filter {
            tab: Tab::Memorized,
            ..az(Scope::Books)
        };
        let shown = view(&lib, &filter);
        assert_eq!(lemmas(&shown), ["sconce"]);
        let counts = shown.counts;
        assert_eq!((counts.all, counts.memorized), (5, 1));
        assert_eq!((counts.learning, counts.missed), (2, 2));
        assert_eq!(counts.of(Tab::Missed), 2);
    }

    #[test]
    fn filters_narrow_by_book_level_class_learner_and_words() {
        let lib = shelf();
        let dune = view(&lib, &az(Scope::Books)).books[0].id;
        let only = |filter: Filter| {
            let shown = view(&lib, &filter);
            lemmas(&shown).join(" ")
        };
        let book = Filter {
            book: Some(dune),
            ..az(Scope::Books)
        };
        assert_eq!(only(book), "gaunt lintel sconce");
        let hard = Filter {
            levels: vec![6, 3],
            ..az(Scope::Books)
        };
        assert_eq!(only(hard), "arcane gaunt");
        let recalled = Filter {
            by: Some(LearnedBy::Reactive),
            ..az(Scope::Merged)
        };
        assert_eq!(only(recalled), "arcane gaunt");
        let verbs = Filter {
            pos: Some("verb".into()),
            ..az(Scope::Merged)
        };
        assert_eq!(only(verbs), "");
        let typed = Filter {
            text: "  KIND OF SCON ".into(),
            ..az(Scope::Merged)
        };
        assert_eq!(only(typed), "sconce");
        assert_eq!(view(&lib, &az(Scope::Books)).poses, ["noun"]);
    }

    #[test]
    fn who_wrote_the_meaning_narrows_and_older_rows_show_only_for_any() {
        let lib = shelf();
        let only = |by: Option<MeaningBy>| {
            let filter = Filter {
                meaning_by: by,
                ..az(Scope::Merged)
            };
            lemmas(&view(&lib, &filter)).join(" ")
        };
        assert_eq!(only(Some(MeaningBy::Ai)), "arcane gaunt");
        assert_eq!(only(Some(MeaningBy::Dictionary)), "sconce");
        assert_eq!(only(None), "arcane gaunt lintel sconce");
    }

    #[test]
    fn groups_follow_the_first_row_and_levels_go_hardest_first() {
        let lib = shelf();
        let level = Filter {
            group: Group::Level,
            ..az(Scope::Merged)
        };
        let bands = [6, 5, 4, 3].map(mareader_cefr::label);
        assert_eq!(labels(&view(&lib, &level)), bands);
        let days = Filter {
            group: Group::Day,
            sort: Sort::Recent,
            ..az(Scope::Books)
        };
        assert_eq!(labels(&view(&lib, &days)), ["Nov 16, 2026", "Oct 17, 2026"]);
        let month = Filter {
            group: Group::Month,
            sort: Sort::Recent,
            ..az(Scope::Books)
        };
        assert_eq!(
            labels(&view(&lib, &month)),
            ["November 2026", "October 2026"]
        );
        let book = Filter {
            group: Group::Book,
            ..az(Scope::Merged)
        };
        assert_eq!(
            labels(&view(&lib, &book)),
            [""],
            "merged rows have many books"
        );
        let tries = Filter {
            sort: Sort::Tries,
            ..az(Scope::Merged)
        };
        assert_eq!(lemmas(&view(&lib, &tries))[..2], ["arcane", "gaunt"]);
    }

    #[test]
    fn stats_count_first_try_answers_and_memorized_levels() {
        let stats = view(&shelf(), &az(Scope::Books)).stats;
        assert_eq!((stats.first_try, stats.answered), (1, 2));
        assert_eq!(stats.first_try_percent(), 50);
        assert_eq!(stats.by_level, [(3, 0), (4, 1), (5, 0), (6, 0)]);
        assert_eq!(Stats::default().first_try_percent(), 0);
    }

    #[test]
    fn the_csv_quotes_every_cell_and_names_each_book() {
        let lib = shelf();
        let filter = Filter {
            text: "lintel".into(),
            ..az(Scope::Merged)
        };
        let text = csv(&view(&lib, &filter));
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines[0], "lemma,pos,level,meaning,context,book,status,date");
        let level = mareader_cefr::label(5);
        let row = format!(
            "\"lintel\",\"noun\",\"{level}\",\"a kind of lintel\",\
             \"The lintel stood by the door.\",\"Emma; Dune\",\"learning\",\"2026-11-16\""
        );
        assert_eq!(lines[1], row);
        assert_eq!(lines.len(), 2);
        assert_eq!(csv::quote("say \"hi\""), "\"say \"\"hi\"\"\"");
        assert_eq!(day(NOV), "Nov 16");
    }

    #[test]
    fn the_seed_fills_every_tab_and_meets_two_words_twice() {
        let mut lib = Library::new(DeviceId(1));
        assert_eq!(seed(&mut lib, NOV), 0, "no book, nowhere to keep them");
        book(&mut lib, "Dune", 1);
        book(&mut lib, "Emma", 2);
        assert_eq!(seed(&mut lib, NOV), 10);
        let shown = view(&lib, &az(Scope::Merged));
        let counts = shown.counts;
        assert_eq!(counts.all, 8);
        assert!(Tab::ALL.iter().all(|&tab| counts.of(tab) > 0));
        assert!(shown.stats.answered > 0);
    }

    #[test]
    fn a_sentence_is_found_by_the_words_around_its_word() {
        let long = "One two three four five six seven eight nine ten eleven.";
        assert_eq!(
            query::words_around(long, "Eight"),
            "five six seven eight nine ten eleven."
        );
        assert_eq!(
            query::words_around(long, "two"),
            "One two three four five six seven"
        );
        assert_eq!(
            query::words_around("Short, it said.", "absent"),
            "Short, it said."
        );
    }
}
