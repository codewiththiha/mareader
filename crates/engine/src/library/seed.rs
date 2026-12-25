//! Made-up books and copies, so shots and tests start from a filled shelf.

use std::path::{Path, PathBuf};

use mareader_library::{ContentId, Copied, Format, Found, Measure, Opened, Position, disk};

use super::{Phase, State, wall_ms};

/// Titles the made-up books wear.
const SEEDS: [(&str, Option<&str>); 10] = [
    ("The Raven", Some("Edgar Allan Poe")),
    ("Middlemarch", Some("George Eliot")),
    ("A Field Guide to Ferns", None),
    ("Notes on Typography", Some("Ada Bringhurst")),
    ("The Voyage Out", Some("Virginia Woolf")),
    ("Collected Essays, Volume 10", Some("M. Aurel")),
    ("Letters from the Coast", None),
    ("An Atlas of Rivers", Some("Lena Ortiz")),
    ("Collected Essays, Volume 2", Some("M. Aurel")),
    ("Practical Rust", Some("Sam Okafor")),
];

impl State {
    /// Stands a folder walk mid-flight, begun long enough ago to be due.
    pub fn seed_walk(&mut self, label: &str) {
        let id = self.runs.start(label.to_owned(), Phase::Scanning);
        if let Some(run) = self.runs.list_mut().iter_mut().find(|r| r.id == id) {
            run.due(-1.0);
        }
    }

    /// Adds made-up imported copies, on no shelf.
    pub fn seed_copies(&mut self, count: usize) {
        let from = self.model.len();
        let pairs: Vec<(Found, Copied)> = (from..from + count)
            .map(|i| {
                let (title, author) = SEEDS
                    .get(i % SEEDS.len())
                    .copied()
                    .unwrap_or(("Book", None));
                let measure = mareader_library::Measure {
                    content: mareader_library::ContentId(i as u128 + 1),
                    stamp: Default::default(),
                };
                let path = PathBuf::from(format!("/store/{i}-{title}.epub"));
                let found = Found {
                    path: path.clone(),
                    format: Format::Epub,
                    measure,
                    title: Some(title.to_owned()),
                    author: author.map(str::to_owned),
                    series: None,
                };
                (found, Copied { path, measure })
            })
            .collect();
        self.model.land_copies(&pairs, None, wall_ms());
    }

    /// Books with real files behind them: a text one a sheet must refuse, and
    /// next to it an EPUB made of the same text, which it can write into.
    ///
    /// Each book's content id is its own number, so a shot can name it.
    pub fn seed_files(&mut self, count: usize, dir: &Path) {
        if std::fs::create_dir_all(dir).is_err() {
            return;
        }
        let now = wall_ms();
        for i in 0..count {
            let (title, author) = SEEDS
                .get(i % SEEDS.len())
                .copied()
                .unwrap_or(("Book", None));
            let text = format!("# {title}\n\nA page of text, for the sheets to write about.\n");
            let plain = dir.join(format!("{i:02}-{title}.txt"));
            if std::fs::write(&plain, text.as_bytes()).is_err() {
                continue;
            }
            let (wanted, format) = match i % 3 {
                0 => (plain, Format::Text),
                2 => {
                    // A PDF the reader writes, so the sheet has a real one.
                    let path = dir.join(format!("{i:02}-{title}.pdf"));
                    if std::fs::write(&path, mareader_pdf::sample::pdf(2, title)).is_err() {
                        continue;
                    }
                    (path, Format::Pdf)
                }
                _ => {
                    let Ok(epub) = mareader_epub::convert(
                        text.as_bytes(),
                        mareader_epub::Format::Markdown,
                        Some(title),
                        &|_| None,
                    ) else {
                        continue;
                    };
                    let path = dir.join(format!("{i:02}-{title}.epub"));
                    if std::fs::write(&path, epub).is_err() {
                        continue;
                    }
                    (path, Format::Epub)
                }
            };
            let Ok(measured) = disk::measure(&wanted, format) else {
                continue;
            };
            let content = ContentId(u128::try_from(i).unwrap_or(0).saturating_add(1));
            let opened = Opened {
                path: wanted,
                measure: Measure {
                    content,
                    stamp: measured.stamp,
                },
                format,
                title: title.to_owned(),
                author: author.map(str::to_owned),
            };
            self.model.record_open(opened, now);
        }
    }

    /// Adds made-up books: some started, one missing.
    pub fn seed(&mut self, count: usize) {
        let formats = [Format::Epub, Format::Pdf, Format::Markdown, Format::Text];
        let now = wall_ms();
        let from = self.model.len();
        for i in from..from + count {
            let (title, author) = SEEDS
                .get(i % SEEDS.len())
                .copied()
                .unwrap_or(("Book", None));
            let format = formats
                .get(i % formats.len())
                .copied()
                .unwrap_or(Format::Pdf);
            let opened = Opened {
                path: PathBuf::from(format!("/books/{i}-{title}")),
                measure: mareader_library::Measure {
                    content: mareader_library::ContentId(i as u128 + 1),
                    stamp: Default::default(),
                },
                format,
                title: title.to_owned(),
                author: author.map(str::to_owned),
            };
            let at = now.saturating_sub(i as u64 * 7_000_000);
            let id = self.model.record_open(opened, at);
            if i % 3 != 2 {
                let pages = 40 + 37 * i;
                let position = Position {
                    page: pages * (i - from + 1) / (count + 2),
                    pages,
                    place: None,
                    spine: None,
                };
                self.model.record_position(id, position, at);
            }
        }
        // The fourth seeded book has lost its file.
        self.model
            .check_present(|p| !p.to_string_lossy().starts_with("/books/3-"));
    }

    /// Every seeded book gains the details a real shelf's books carry.
    pub fn seed_catalog(&mut self) {
        let now = wall_ms();
        let ids: Vec<_> = self.model.books().map(|book| book.id).collect();
        for id in ids {
            let Some(book) = self.model.book(id) else {
                continue;
            };
            let (title, author) = (book.title.value.clone(), book.author.value.clone());
            let metadata = mareader_library::CatalogMetadata {
                subtitle: Some("A Poem".into()),
                publisher: Some("Penguin Random House".into()),
                published: Some("2005-04-01".into()),
                language: Some("en".into()),
                isbn: Some("978-0-306-40615-7".into()),
                identifier: Some("urn:penguin:the-raven".into()),
                catalog_entry: None,
                subjects: vec![
                    "Poetry".into(),
                    "American literature".into(),
                    "Gothic fiction".into(),
                ],
                tags: vec!["classic".into(), "gothic".into(), "annotated".into()],
                description: Some(
                    "A midnight visitor taps at the chamber door of a weary scholar mourning \
                     lost Lenore. Poe's poem builds through repetition and dread toward the \
                     raven's single, relentless word."
                        .into(),
                ),
                series: Some("Penguin Classics".into()),
                series_index: Some("2".into()),
                series_total: Some(5),
                cover_image_url: None,
            };
            self.model
                .set_catalog_metadata(id, &title, author, metadata, now);
        }
    }
}
