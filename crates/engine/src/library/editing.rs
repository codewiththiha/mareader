//! Editing app-owned book details and embedded file metadata.

use std::path::{Path, PathBuf};

use mareader_library::{BookId, CatalogMetadata};

use super::{
    BookMeta, CatalogLookup, CatalogQuery, ConvertRun, Converted, Job, MetaDone, MetaRead, MetaRun,
    Named, Out, Sheet, State, file_name, wall_ms,
};
use crate::backup::Fields;
use crate::toast::Toast;

impl State {
    /// Opens app-owned metadata seeded from the current library record.
    pub(crate) fn ask_catalog_metadata(&mut self, book: BookId) {
        let Some(found) = self.model.book(book) else {
            return;
        };
        self.sheet = Some(Sheet::CatalogMetadata {
            book,
            title: found.title.value.clone(),
            author: found.author.value.clone(),
            metadata: Box::new(found.catalog_metadata()),
            lookup: Box::new(CatalogLookup::Idle),
        });
    }

    /// Starts a provider search on the library worker, never on the UI frame.
    pub(crate) fn lookup_catalog_metadata(&mut self, book: BookId, query: CatalogQuery) {
        let Some(Sheet::CatalogMetadata {
            book: active,
            lookup,
            ..
        }) = &mut self.sheet
        else {
            return;
        };
        if *active != book {
            return;
        }
        if self.inline || !self.io.has_worker() {
            **lookup = CatalogLookup::Failed {
                query,
                message: "Catalog lookup needs the library background worker.".into(),
            };
            return;
        }
        **lookup = CatalogLookup::Searching(query.clone());
        self.io.send(Job::CatalogLookup(query));
    }

    /// Applies lookup results only to the still-open catalog editor.
    pub(crate) fn catalog_lookup_completed(
        &mut self,
        query: CatalogQuery,
        result: Result<Vec<super::CatalogCandidate>, String>,
    ) {
        let Some(Sheet::CatalogMetadata { lookup, .. }) = &mut self.sheet else {
            return;
        };
        if !matches!(lookup.as_ref(), CatalogLookup::Searching(active) if active == &query) {
            return;
        }
        **lookup = match result {
            Ok(candidates) if candidates.is_empty() => CatalogLookup::Failed {
                query,
                message: "Open Library found no matching books.".into(),
            },
            Ok(candidates) => CatalogLookup::Results { query, candidates },
            Err(message) => CatalogLookup::Failed { query, message },
        };
    }

    /// Stores catalog metadata in the library, without rewriting the book file.
    pub(crate) fn save_catalog_metadata(
        &mut self,
        book: BookId,
        title: String,
        author: Option<String>,
        metadata: CatalogMetadata,
        out: &mut Vec<Out>,
    ) {
        if title.trim().is_empty() {
            out.push(Out::Toast(Toast::error("A title is required.")));
            return;
        }
        let changed = self
            .model
            .set_catalog_metadata(book, &title, author, metadata, wall_ms());
        self.sheet = None;
        let note = match changed {
            true => "Book details saved to the library.",
            false => "No book details changed.",
        };
        out.push(Out::Toast(Toast::info(note)));
    }

    /// Turns text books into EPUBs: the only way a text can carry a name.
    pub(crate) fn convert_to_epub(&mut self, books: Vec<BookId>, out: &mut Vec<Out>) {
        let store = self.store();
        let mut asked = 0usize;
        for book in books {
            let Some(found) = self.model.book(book) else {
                continue;
            };
            let (format, path) = (found.format, found.path().map(Path::to_path_buf));
            let stem = found
                .path()
                .and_then(|path| path.file_stem())
                .map(|stem| stem.to_string_lossy().into_owned())
                .unwrap_or_else(|| found.title.value.clone());
            let Some(path) = path.filter(|_| mareader_library::convertible(format)) else {
                let note = format!("{} cannot be converted.", format.label());
                out.push(Out::Toast(Toast::error(note)));
                continue;
            };
            // The library's copy is replaced; the reader's own file stays.
            let keep = !store.as_ref().is_some_and(|root| path.starts_with(root));
            asked = asked.saturating_add(1);
            self.io.send(Job::Convert(Box::new(ConvertRun {
                book,
                path,
                format,
                stem,
                keep,
            })));
        }
        if asked > 0 {
            out.push(Out::Toast(Toast::info("Making EPUBs of the text…")));
        }
    }

    /// The book has a new file, and a new format to go with it.
    pub(crate) fn converted(&mut self, done: &Converted, out: &mut Vec<Out>) {
        let Some(to) = &done.to else {
            let note = done
                .error
                .clone()
                .unwrap_or_else(|| "nothing was written".to_owned());
            out.push(Out::Toast(Toast::error(note)));
            return;
        };
        let (Some(measure), Some(found)) = (&done.measure, self.model.book(done.book)) else {
            return;
        };
        let opened = mareader_library::Opened {
            path: to.clone(),
            measure: *measure,
            format: mareader_library::Format::Epub,
            title: found.title.value.clone(),
            author: found.author.value.clone(),
        };
        self.model
            .record_open_as(opened, wall_ms(), Some(done.book));
        let note = format!("{} is an EPUB now: it can carry metadata.", file_name(to));
        out.push(Out::Toast(Toast::info(note)));
    }

    /// Reads what the book's file says, then opens the sheet with it.
    pub(crate) fn ask_meta(&mut self, book: BookId, out: &mut Vec<Out>) {
        let Some((path, format)) = place_of(self.model.book(book)) else {
            let note = "This book has no file to write into.";
            out.push(Out::Toast(Toast::error(note)));
            return;
        };
        let seed = self.seed_of(book);
        self.io.send(Job::MetaRead(Box::new(MetaRead {
            book,
            path,
            format,
            seed,
        })));
    }

    /// The sheet opens on what the file says; a failure opens it anyway.
    pub(crate) fn read_meta(&mut self, done: &BookMeta, out: &mut Vec<Out>) {
        if let Some(why) = &done.error {
            out.push(Out::Toast(Toast::error(why.clone())));
        }
        self.sheet = Some(Sheet::Meta {
            book: done.book,
            fields: done.fields.clone(),
        });
    }

    /// Sends the book's file to the worker with the fields the sheet gave.
    pub(crate) fn write_meta(&mut self, book: BookId, fields: Fields, out: &mut Vec<Out>) {
        if fields.empty() {
            out.push(Out::Toast(Toast::error("Nothing was changed.")));
            return;
        }
        let Some((path, format)) = place_of(self.model.book(book)) else {
            let note = "This book has no file to write into.";
            out.push(Out::Toast(Toast::error(note)));
            return;
        };
        let named = file_name(&path);
        self.io.send(Job::Meta(Box::new(MetaRun {
            book,
            path,
            format,
            fields,
        })));
        out.push(Out::Toast(Toast::info(format!("Writing {named}…"))));
    }

    /// What the file says now, or why it says what it did.
    pub(crate) fn wrote_meta(&mut self, done: &MetaDone, out: &mut Vec<Out>) {
        if let Some(why) = &done.error {
            out.push(Out::Toast(Toast::error(why.clone())));
            return;
        }
        // The row's name follows the file: the file is what the book is.
        if let Some(title) = &done.title {
            self.rename(Named::Book(done.book), title);
        }
        let note = "The file says so now.";
        out.push(Out::Toast(Toast::info(note)));
    }
}

impl State {
    /// What the library knows: the start when nothing is read back.
    fn seed_of(&self, book: BookId) -> Fields {
        let Some(found) = self.model.book(book) else {
            return Fields::default();
        };
        let title = found.title.value.trim();
        Fields {
            title: (!title.is_empty()).then(|| title.to_owned()),
            author: found.author.value.clone(),
            ..Fields::default()
        }
    }
}

/// A book's file and format, when it has a file.
fn place_of(book: Option<&mareader_library::Book>) -> Option<(PathBuf, mareader_library::Format)> {
    let book = book?;
    let path = book.path()?;
    Some((Path::to_path_buf(path), book.format))
}

#[cfg(test)]
mod catalog_tests {
    use super::CatalogMetadata;
    use crate::library::{Sheet, State};
    use mareader_library::{ContentId, FileStamp, Format, Measure, Opened};

    #[test]
    fn catalog_edit_saves_to_library_and_leaves_source_file_unchanged()
    -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("book.pdf");
        std::fs::write(&path, b"source bytes")?;
        let mut state = State::default();
        let id = state.model_mut().record_open(
            Opened {
                path: path.clone(),
                measure: Measure {
                    content: ContentId(17),
                    stamp: FileStamp::default(),
                },
                format: Format::Pdf,
                title: "Old title".into(),
                author: Some("Old author".into()),
            },
            1,
        );
        state.ask_catalog_metadata(id);
        assert!(matches!(state.sheet, Some(Sheet::CatalogMetadata { book, .. }) if book == id));
        let metadata = CatalogMetadata {
            publisher: Some("A publisher".into()),
            tags: vec!["to read".into()],
            ..CatalogMetadata::default()
        };
        let mut out = Vec::new();
        state.save_catalog_metadata(
            id,
            "New title".into(),
            Some("New author".into()),
            metadata.clone(),
            &mut out,
        );
        assert!(state.model().book(id).is_some_and(|book| {
            book.title.value == "New title"
                && book.author.value.as_deref() == Some("New author")
                && book.catalog_metadata() == metadata
        }));
        assert!(state.sheet.is_none());
        assert!(!out.is_empty());
        assert_eq!(std::fs::read(path)?, b"source bytes");
        Ok(())
    }
}
