//! Read pages' hard words, each once, set out as Markdown.

use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};

use mareader_cefr::{MAX_WORD_CHARS, candidates, normalize, tokenize};
use mareader_dict::{Entry, Found, fold};
use mareader_session::Document;
use mareader_settings::{WordFields, WordGroup, WordLayout, WordList, WordSort};
use mareader_study::Pos;

use crate::session::Waker;

/// A cell keeps at most this many rows; a word this many near words.
const CELL_ROWS: usize = 4;
const NEAR_WORDS: usize = 4;

/// One picked page as read.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Page {
    /// The page, counted from zero, as its number shows.
    pub page: usize,
    /// The outline chapter it falls in, if the book has an outline.
    pub chapter: Option<String>,
    pub text: String,
    /// Stable occurrence anchors keyed by extracted text character start.
    pub spots: HashMap<usize, mareader_library::Spot>,
}

/// A hard word where it first shows.
#[derive(Clone, Debug, PartialEq)]
pub struct Word {
    pub key: String,
    pub page: usize,
    pub chapter: Option<String>,
    pub band: u8,
    /// Its place in reading order.
    pub order: usize,
}

/// Every key the pages' words may be known by, each once.
pub fn keys(pages: &[Page]) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for word in pages.iter().flat_map(|p| words_of(&p.text)) {
        for key in candidates(&word) {
            if seen.insert(key.clone()) {
                out.push(key);
            }
        }
    }
    out
}

/// The picked pages' text, each own page once, with its chapter.
fn read(document: &Document, pages: &[usize], anchors: bool) -> Vec<Page> {
    let outline = document.outline();
    let top = outline.iter().map(|e| e.depth).min();
    let chapters: Vec<_> = outline.iter().filter(|e| Some(e.depth) == top).collect();
    let mut out: Vec<Page> = Vec::new();
    for &shown in pages {
        let page = document.to_base(shown);
        if out.iter().any(|p| p.page == page) {
            continue;
        }
        let Ok(layer) = document.text_layer(shown) else {
            continue;
        };
        let layer = Arc::new(layer);
        let (text, index) = crate::study::words::read(&layer);
        let mut spots = HashMap::new();
        if anchors {
            let source: String = text.iter().collect();
            for word in mareader_cefr::tokenize(&source).into_iter().take(20_000) {
                let first = index.get(word.start).and_then(|i| *i);
                let last = word
                    .end
                    .checked_sub(1)
                    .and_then(|i| index.get(i))
                    .and_then(|i| *i);
                if let (Some(first), Some(last)) = (first, last) {
                    let sel =
                        mareader_session::Selection::within(shown, first..last.saturating_add(1));
                    if let Some(spot) = crate::study::words::span(sel, |_| Some(Arc::clone(&layer)))
                    {
                        spots.insert(word.start, spot);
                    }
                }
            }
        }
        let mut before = chapters.iter().filter(|e| e.page <= shown);
        let chapter = before.next_back().map(|e| e.title.trim().to_owned());
        let text = text.into_iter().collect();
        out.push(Page {
            page,
            chapter,
            text,
            spots,
        });
    }
    out
}

/// Reads `pages` on a thread, so the frame never waits; `wake` asks for one.
pub fn spawn(
    wake: Waker,
    document: Arc<Document>,
    pages: Vec<usize>,
    inline: bool,
    anchors: bool,
) -> Receiver<Vec<Page>> {
    off_thread(wake, inline, "word-list", move || {
        read(&document, &pages, anchors)
    })
}

/// Runs `work` on a thread named `name`, or here when `inline`; then wakes.
///
/// A thread that can't be spawned leaves the receiver disconnected.
pub(crate) fn off_thread<T: Send + 'static>(
    wake: Waker,
    inline: bool,
    name: &str,
    work: impl FnOnce() -> T + Send + 'static,
) -> Receiver<T> {
    let (tx, rx) = channel();
    let run = move || {
        let _ = tx.send(work());
        wake();
    };
    if inline || cfg!(target_arch = "wasm32") {
        run();
    } else {
        let named = std::thread::Builder::new().name(name.into());
        let _ = named.spawn(run);
    }
    rx
}

fn words_of(text: &str) -> impl Iterator<Item = String> + '_ {
    let chars: Vec<char> = text.chars().collect();
    let spans = tokenize(text).into_iter();
    let spans = spans.filter(|s| s.len() <= MAX_WORD_CHARS);
    spans.filter_map(move |s| Some(chars.get(s.start..s.end)?.iter().collect()))
}

/// The words above `level`, each once, on the first page it shows.
pub fn hard(pages: &[Page], bands: &HashMap<String, u8>, level: u8) -> Vec<Word> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for page in pages {
        for word in words_of(&page.text) {
            let key = normalize(&word);
            if !seen.insert(key.clone()) {
                continue;
            }
            let band = (candidates(&word).iter())
                .filter_map(|k| bands.get(k).copied())
                .max()
                .unwrap_or(0);
            if band > level {
                let order = out.len();
                let chapter = page.chapter.clone();
                out.push(Word {
                    key,
                    page: page.page,
                    chapter,
                    band,
                    order,
                });
            }
        }
    }
    out
}

/// What a list is made from.
#[derive(Debug)]
pub struct Sheet<'a> {
    pub title: &'a str,
    /// The reader's level: the list holds words above it.
    pub level: u8,
    pub words: &'a [Word],
    /// Dictionary answers by word and language.
    pub found: &'a HashMap<(String, String), Found>,
    /// The asked languages that have a dictionary, in column order.
    pub languages: &'a [String],
    /// The first and last picked page.
    pub pages: (usize, usize),
}

/// The list as Markdown.
pub fn render(sheet: &Sheet<'_>, list: &WordList) -> String {
    let mut out = String::new();
    let title = match list.book && !sheet.title.trim().is_empty() {
        true => format!("{} · words", one_line(sheet.title)),
        false => "Word list".to_owned(),
    };
    let _ = writeln!(out, "# {title}\n");
    let (a, b) = (sheet.pages.0 + 1, sheet.pages.1 + 1);
    let pages = match a == b {
        true => format!("page {a}"),
        false => format!("pages {a}–{b}"),
    };
    let n = sheet.words.len();
    let level = mareader_cefr::label(sheet.level);
    let words = if n == 1 { "word" } else { "words" };
    let _ = writeln!(out, "*{n} {words} above {level} · {pages}*\n");
    let mut shown = Shown::new(sheet.words);
    let mut near_rows = false;
    for (name, mut words) in groups(sheet.words, list.group) {
        sort(&mut words, list.sort);
        if let Some(name) = name {
            let _ = writeln!(out, "## {}\n", one_line(&name));
        }
        let body = match list.layout {
            WordLayout::Table => table(sheet, list, &words, &mut shown),
            WordLayout::List => listed(sheet, list, &words, &mut shown),
        };
        near_rows |= body.1;
        out.push_str(&body.0);
    }
    if near_rows && list.layout == WordLayout::Table {
        out.push_str("*↳ marks a dictionary word near the book word above it.*\n");
    }
    out
}

/// Groups in reading order; names are chapters or pages.
fn groups(words: &[Word], group: WordGroup) -> Vec<(Option<String>, Vec<&Word>)> {
    let mut out: Vec<(Option<String>, Vec<&Word>)> = Vec::new();
    let chapters = words.iter().any(|w| w.chapter.is_some());
    for word in words {
        let name = match group {
            WordGroup::Chapter if chapters => Some(
                word.chapter
                    .clone()
                    .unwrap_or_else(|| "Opening pages".into()),
            ),
            WordGroup::Page => Some(format!("Page {}", word.page + 1)),
            _ => None,
        };
        match out.iter_mut().find(|(n, _)| *n == name) {
            Some((_, list)) => list.push(word),
            None => out.push((name, vec![word])),
        }
    }
    out
}

fn sort(words: &mut [&Word], sort: WordSort) {
    match sort {
        WordSort::Reading => words.sort_by_key(|w| w.order),
        WordSort::AToZ => words.sort_by(|a, b| a.key.cmp(&b.key).then(a.order.cmp(&b.order))),
        WordSort::ZToA => words.sort_by(|a, b| b.key.cmp(&a.key).then(a.order.cmp(&b.order))),
        WordSort::Level => words.sort_by(|a, b| b.band.cmp(&a.band).then(a.order.cmp(&b.order))),
    }
}

/// Near words already listed: the book's own words, then each shown one.
struct Shown(HashSet<String>);

impl Shown {
    fn new(words: &[Word]) -> Self {
        Self(words.iter().map(|w| fold(&w.key)).collect())
    }

    /// `word`'s near headwords not shown yet, with their rows per language.
    fn near(&mut self, sheet: &Sheet<'_>, word: &Word) -> Vec<(String, Vec<Vec<Entry>>)> {
        let mut out: Vec<(String, Vec<Vec<Entry>>)> = Vec::new();
        for (i, lang) in sheet.languages.iter().enumerate() {
            let Some(found) = sheet.found.get(&(word.key.clone(), lang.clone())) else {
                continue;
            };
            for entry in &found.near {
                let head = fold(&entry.word);
                if self.0.contains(&head) && !out.iter().any(|(h, _)| *h == head) {
                    continue;
                }
                let at = match out.iter().position(|(h, _)| *h == head) {
                    Some(at) => at,
                    None if out.len() < NEAR_WORDS => {
                        out.push((head, vec![Vec::new(); sheet.languages.len()]));
                        out.len() - 1
                    }
                    None => continue,
                };
                if let Some(rows) = out.get_mut(at).and_then(|(_, r)| r.get_mut(i)) {
                    rows.push(entry.clone());
                }
            }
        }
        self.0.extend(out.iter().map(|(h, _)| h.clone()));
        out
    }
}

/// `word`'s own rows, one list per language.
fn own(sheet: &Sheet<'_>, word: &Word) -> Vec<Vec<Entry>> {
    let rows = sheet.languages.iter().map(|lang| {
        let found = sheet.found.get(&(word.key.clone(), lang.clone()));
        found.map(|f| f.own.clone()).unwrap_or_default()
    });
    rows.collect()
}

/// The classes the rows name, each once, as cards read them: "noun, verb".
fn kinds(rows: &[Vec<Entry>]) -> String {
    let mut out: Vec<Pos> = Vec::new();
    let cells = rows.iter().flatten().filter_map(|e| e.pos.as_deref());
    for class in cells.flat_map(Pos::read_all) {
        if !out.contains(&class) {
            out.push(class);
        }
    }
    let names: Vec<&str> = out.iter().map(|p| p.name()).collect();
    names.join(", ")
}

/// One language's rows as text, each kept part once.
fn cell(rows: &[Entry], fields: WordFields) -> String {
    let mut out: Vec<String> = Vec::new();
    for e in rows {
        let mut s = String::new();
        if fields.definition {
            s.push_str(&one_line(&e.definition));
        }
        if let (true, Some(r)) = (fields.romanization, &e.romanization) {
            let _ = write!(s, " ({})", one_line(r));
        }
        if let (true, Some(sense)) = (fields.sense, &e.sense) {
            let _ = write!(s, " — *{}*", one_line(sense));
        }
        let s = s.trim().to_owned();
        if !s.is_empty() && !out.contains(&s) && out.len() < CELL_ROWS {
            out.push(s);
        }
    }
    out.join("; ")
}

/// Whether any row part shows, so language columns mean something.
fn meanings(fields: WordFields) -> bool {
    fields.definition || fields.romanization || fields.sense
}

fn table(sheet: &Sheet<'_>, list: &WordList, words: &[&Word], shown: &mut Shown) -> (String, bool) {
    let f = list.fields;
    let langs: &[String] = if meanings(f) { sheet.languages } else { &[] };
    let mut head = vec!["Word".to_owned()];
    if f.level {
        head.push("Level".into());
    }
    if f.part_of_speech && !sheet.languages.is_empty() {
        head.push("Part of speech".into());
    }
    head.extend(langs.iter().map(|l| mareader_dict::language(l)));
    if list.pages {
        head.push("Page".into());
    }
    let mut out = format!("| {} |\n", head.join(" | "));
    let _ = writeln!(out, "|{}", " --- |".repeat(head.len()));
    let mut any_near = false;
    let row = |out: &mut String, word: String, level: String, rows: &[Vec<Entry>], page| {
        let mut cells = vec![word];
        if f.level {
            cells.push(level);
        }
        if f.part_of_speech && !sheet.languages.is_empty() {
            cells.push(kinds(rows));
        }
        for i in 0..langs.len() {
            let text = rows.get(i).map(|r| cell(r, f)).unwrap_or_default();
            cells.push(if text.is_empty() {
                "—".into()
            } else {
                escape(&text)
            });
        }
        if list.pages {
            cells.push(page);
        }
        let _ = writeln!(out, "| {} |", cells.join(" | "));
    };
    for word in words {
        let level = mareader_cefr::label(word.band).to_owned();
        let page = (word.page + 1).to_string();
        row(
            &mut out,
            format!("**{}**", word.key),
            level,
            &own(sheet, word),
            page,
        );
        if !list.similar {
            continue;
        }
        for (head, rows) in shown.near(sheet, word) {
            any_near = true;
            let name = format!("↳ {} *(like {})*", escape(&head), word.key);
            row(&mut out, name, String::new(), &rows, String::new());
        }
    }
    out.push('\n');
    (out, any_near)
}

fn listed(
    sheet: &Sheet<'_>,
    list: &WordList,
    words: &[&Word],
    shown: &mut Shown,
) -> (String, bool) {
    let f = list.fields;
    let mut out = String::new();
    let mut any_near = false;
    let lines = |rows: &[Vec<Entry>]| -> Vec<String> {
        if !meanings(f) {
            return Vec::new();
        }
        let named = sheet.languages.iter().zip(rows);
        let named = named.map(|(l, r)| (mareader_dict::language(l), cell(r, f)));
        let named = named.filter(|(_, c)| !c.is_empty());
        named.map(|(l, c)| format!("{l}: {c}")).collect()
    };
    for word in words {
        let rows = own(sheet, word);
        let mut head = vec![format!("**{}**", word.key)];
        if f.level {
            head.push(mareader_cefr::label(word.band).to_owned());
        }
        let said = kinds(&rows);
        if f.part_of_speech && !said.is_empty() {
            head.push(format!("*{said}*"));
        }
        if list.pages {
            head.push(format!("p. {}", word.page + 1));
        }
        let _ = writeln!(out, "{}\n", head.join(" · "));
        let mut items = lines(&rows);
        if items.is_empty() && meanings(f) && !sheet.languages.is_empty() {
            items.push("*Not in the dictionary*".into());
        }
        for item in items {
            let _ = writeln!(out, "- {item}");
        }
        let near = if list.similar {
            shown.near(sheet, word)
        } else {
            Vec::new()
        };
        if !near.is_empty() {
            any_near = true;
            let _ = writeln!(out, "- Near *{}*:", word.key);
            for (head, rows) in near {
                let kinds = kinds(&rows);
                let kinds = if kinds.is_empty() {
                    String::new()
                } else {
                    format!(" *({kinds})*")
                };
                let said = lines(&rows).join("; ");
                let said = if said.is_empty() {
                    String::new()
                } else {
                    format!(" — {said}")
                };
                let _ = writeln!(out, "  - **{head}**{kinds}{said}");
            }
        }
        out.push('\n');
    }
    (out, any_near)
}

/// Text on one line, as a table cell or heading needs.
fn one_line(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A table cell's text: its own bars kept as text.
fn escape(s: &str) -> String {
    s.replace('|', "\\|")
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::indexing_slicing)]
mod tests {
    use super::*;
    use mareader_dict::WordMatch;

    fn page(page: usize, chapter: Option<&str>, text: &str) -> Page {
        Page {
            page,
            chapter: chapter.map(String::from),
            text: text.into(),
            spots: HashMap::new(),
        }
    }

    fn bands(of: &[(&str, u8)]) -> HashMap<String, u8> {
        of.iter().map(|(k, b)| ((*k).to_owned(), *b)).collect()
    }

    fn entry(word: &str, pos: &str, definition: &str) -> Entry {
        Entry {
            word: word.into(),
            pos: Some(pos.into()),
            definition: definition.into(),
            romanization: Some(format!("{definition}-rom")),
            sense: Some("a sense".into()),
            pack: "test",
            via: None,
            fit: WordMatch::Exact,
            flipped: false,
            ai: None,
        }
    }

    fn found(word: &str, to: &str, own: Vec<Entry>, near: Vec<Entry>) -> ((String, String), Found) {
        let f = Found {
            word: word.into(),
            to: to.into(),
            own,
            near,
        };
        ((word.into(), to.into()), f)
    }

    /// Two chapters' pages with three hard words, one twice.
    fn book() -> (Vec<Page>, HashMap<String, u8>) {
        let pages = vec![
            page(2, Some("One"), "The Ephemeral cat was obdurate."),
            page(3, Some("Two"), "An ephemeral zephyr | and a cat."),
        ];
        let known = bands(&[
            ("the", 1),
            ("ephemeral", 5),
            ("cat", 1),
            ("was", 1),
            ("obdurate", 6),
            ("an", 1),
            ("zephyr", 5),
            ("and", 1),
            ("a", 1),
        ]);
        (pages, known)
    }

    fn sheet<'a>(
        words: &'a [Word],
        found: &'a HashMap<(String, String), Found>,
        langs: &'a [String],
    ) -> Sheet<'a> {
        Sheet {
            title: "A Book",
            level: 4,
            words,
            found,
            languages: langs,
            pages: (2, 3),
        }
    }

    #[test]
    fn keys_are_asked_once_each() {
        let (pages, _) = book();
        let keys = keys(&pages);
        assert_eq!(keys.iter().filter(|k| *k == "ephemeral").count(), 1);
        assert!(keys.contains(&"zephyr".to_owned()));
    }

    #[test]
    fn hard_words_show_once_on_their_first_page() {
        let (pages, known) = book();
        let words = hard(&pages, &known, 4);
        let got: Vec<_> = words
            .iter()
            .map(|w| (w.key.as_str(), w.page, w.band))
            .collect();
        assert_eq!(
            got,
            [("ephemeral", 2, 5), ("obdurate", 2, 6), ("zephyr", 3, 5)]
        );
        assert_eq!(words[2].chapter.as_deref(), Some("Two"));
        assert!(hard(&pages, &known, 6).is_empty(), "nothing is above C2");
    }

    #[test]
    fn a_table_has_a_column_per_language_in_order() {
        let (pages, known) = book();
        let words = hard(&pages, &known, 4);
        let found: HashMap<_, _> = [
            found(
                "ephemeral",
                "my",
                vec![entry("ephemeral", "adj", "yaayi")],
                vec![],
            ),
            found(
                "ephemeral",
                "jp",
                vec![entry("ephemeral", "adj", "ichiji")],
                vec![],
            ),
            found(
                "zephyr",
                "my",
                vec![entry("zephyr", "n", "le | pyay")],
                vec![],
            ),
        ]
        .into_iter()
        .collect();
        let langs = ["jp".to_owned(), "my".to_owned()];
        let list = WordList {
            group: WordGroup::None,
            ..WordList::default()
        };
        let md = render(&sheet(&words, &found, &langs), &list);
        assert!(
            md.starts_with("# A Book · words\n\n*3 words above B2 · pages 3–4*\n"),
            "{md}"
        );
        assert!(
            md.contains("| Word | Level | Part of speech | Japanese | Burmese | Page |"),
            "{md}"
        );
        assert!(
            md.contains("| **ephemeral** | C1 | adjective | ichiji | yaayi | 3 |"),
            "{md}"
        );
        assert!(md.contains("| **obdurate** | C2 |  | — | — | 3 |"), "{md}");
        assert!(md.contains("le \\| pyay"), "a bar stays text: {md}");
        assert!(!md.contains("## "), "no groups");
    }

    #[test]
    fn fields_choose_what_a_row_says() {
        let (pages, known) = book();
        let words = hard(&pages, &known, 4);
        let found: HashMap<_, _> = [found(
            "ephemeral",
            "my",
            vec![entry("ephemeral", "adj", "yaayi")],
            vec![],
        )]
        .into();
        let langs = ["my".to_owned()];
        let mut list = WordList {
            group: WordGroup::None,
            pages: false,
            book: false,
            ..WordList::default()
        };
        list.fields = WordFields {
            level: false,
            part_of_speech: false,
            definition: true,
            romanization: true,
            sense: true,
        };
        let md = render(&sheet(&words, &found, &langs), &list);
        assert!(md.starts_with("# Word list\n"));
        assert!(md.contains("| Word | Burmese |"), "{md}");
        assert!(
            md.contains("| **ephemeral** | yaayi (yaayi-rom) — *a sense* |"),
            "{md}"
        );
    }

    #[test]
    fn sorts_and_groups() {
        let (pages, known) = book();
        let words = hard(&pages, &known, 4);
        let found = HashMap::new();
        let order = |md: &str| {
            let at = |w: &str| md.find(&format!("**{w}**")).unwrap();
            let mut keys = ["ephemeral", "obdurate", "zephyr"];
            keys.sort_by_key(|w| at(w));
            keys
        };
        let with = |sort, group| {
            let list = WordList {
                sort,
                group,
                ..WordList::default()
            };
            render(&sheet(&words, &found, &[]), &list)
        };
        let md = with(WordSort::ZToA, WordGroup::None);
        assert_eq!(order(&md), ["zephyr", "obdurate", "ephemeral"]);
        let md = with(WordSort::Level, WordGroup::None);
        assert_eq!(order(&md), ["obdurate", "ephemeral", "zephyr"]);
        let md = with(WordSort::AToZ, WordGroup::Chapter);
        assert!(md.find("## One").unwrap() < md.find("## Two").unwrap());
        assert!(md.find("**zephyr**").unwrap() > md.find("## Two").unwrap());
        let md = with(WordSort::Reading, WordGroup::Page);
        assert!(
            md.contains("## Page 3\n") && md.contains("## Page 4\n"),
            "{md}"
        );
        assert!(
            md.contains("| Word | Level | Page |"),
            "no languages, no meanings: {md}"
        );
    }

    #[test]
    fn chapters_without_an_outline_make_no_groups() {
        let pages = vec![page(0, None, "obdurate")];
        let words = hard(&pages, &bands(&[("obdurate", 6)]), 4);
        let md = render(&sheet(&words, &HashMap::new(), &[]), &WordList::default());
        assert!(!md.contains("## "), "{md}");
        assert!(md.contains("*1 word above B2"), "{md}");
    }

    #[test]
    fn near_words_sit_under_the_word_that_found_them_once() {
        let (pages, known) = book();
        let words = hard(&pages, &known, 4);
        let near = vec![
            entry("ephemera", "n", "short-lived thing"),
            entry("zephyr", "n", "breeze"),
        ];
        let found: HashMap<_, _> = [
            found("ephemeral", "my", vec![], near.clone()),
            found(
                "obdurate",
                "my",
                vec![],
                vec![entry("ephemera", "n", "again")],
            ),
        ]
        .into();
        let langs = ["my".to_owned()];
        let list = WordList {
            similar: true,
            group: WordGroup::None,
            ..WordList::default()
        };
        let md = render(&sheet(&words, &found, &langs), &list);
        assert!(
            md.contains("| ↳ ephemera *(like ephemeral)* |  | noun | short-lived thing |  |"),
            "{md}"
        );
        assert_eq!(md.matches("↳ ephemera").count(), 1, "shown once: {md}");
        assert!(!md.contains("↳ zephyr"), "a book word is not near: {md}");
        assert!(md.ends_with("*↳ marks a dictionary word near the book word above it.*\n"));
        let list = WordList {
            layout: WordLayout::List,
            ..list
        };
        let md = render(&sheet(&words, &found, &langs), &list);
        assert!(md.contains("**ephemeral** · C1 · p. 3\n\n- *Not in the dictionary*\n- Near *ephemeral*:\n  - **ephemera** *(noun)* — Burmese: short-lived thing\n"), "{md}");
        assert!(!md.contains("↳"), "{md}");
    }

    #[test]
    fn extracted_occurrences_resolve_on_pdf_and_reflowed_epub() {
        use mareader_reflow::Typography;
        for (bytes, reflow) in [
            (mareader_pdf::sample::pdf(2, "Sample"), false),
            (mareader_epub::sample::epub(2, "Sample"), true),
        ] {
            let doc = Document::open(Arc::new(bytes.clone()), &Typography::default()).unwrap();
            let all: Vec<usize> = (0..doc.page_count()).collect();
            let pages = read(&doc, &all, true);
            let found = pages
                .iter()
                .find_map(|page| {
                    crate::study_mode::sightings::words(&page.text)
                        .into_iter()
                        .find_map(|r| page.spots.get(&r.chars.start).map(|s| (r, *s)))
                })
                .unwrap_or_else(|| {
                    panic!(
                        "no words or anchors: reflow={reflow}, pages={}, samples={:?}",
                        pages.len(),
                        pages
                            .iter()
                            .map(|p| (&p.text, p.spots.len()))
                            .take(2)
                            .collect::<Vec<_>>()
                    )
                });
            assert!(crate::skills::resolve(&doc, found.1, &found.0.form).is_some());
            assert!(crate::skills::resolve(&doc, found.1, "different").is_none());
            if reflow {
                let typo = Typography {
                    font_size: 24.0,
                    ..Typography::default()
                };
                let resized = Document::open(Arc::new(bytes), &typo).unwrap();
                assert!(crate::skills::resolve(&resized, found.1, &found.0.form).is_some());
            }
        }
    }
}
