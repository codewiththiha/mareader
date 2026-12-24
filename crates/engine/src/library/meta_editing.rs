//! Editing app-owned book details and embedded file metadata.

use std::path::{Path, PathBuf};

use mareader_library::{BookId, CatalogMetadata, MetaField};

use super::{
    BookMeta, CatalogLookup, CatalogQuery, ConvertRun, Converted, Job, MetaDone, MetaRead, MetaRun,
    Named, Out, Sheet, State, file_name, wall_ms,
};
use crate::backup::Fields;
use crate::toast::Toast;

impl State {
    /// The read-only details sheet, with its cover and its facts.
    pub(crate) fn ask_book_details(&mut self, book: BookId) {
        if self.model.book(book).is_none() {
            return;
        }
        self.sheet = Some(Sheet::BookDetails { book });
    }

    /// The one metadata editor, seeded from the file when there is one.
    pub(crate) fn ask_meta_edit(&mut self, book: BookId) {
        match place_of(self.model.book(book)) {
            Some((path, format)) => {
                // The editor opens on the record at once; the file's
                // own words follow when the worker has read them.
                let seed = self.seed_of(book);
                self.open_meta_edit(book, seed.clone());
                if !self.inline && self.io.has_worker() {
                    self.io.send(Job::MetaRead(Box::new(MetaRead {
                        book,
                        path,
                        format,
                        seed,
                    })));
                }
            }
            None => self.open_meta_edit(book, Fields::default()),
        }
    }

    /// Starts a provider search on the library worker, never on the UI frame.
    pub(crate) fn lookup_catalog_metadata(&mut self, book: BookId, query: CatalogQuery) {
        let Some(Sheet::MetaEdit {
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

    /// Asks the worker for the catalog's cover art for this book.
    pub(crate) fn lookup_cover(&mut self, book: BookId, query: CatalogQuery) {
        if self.inline || !self.io.has_worker() {
            return;
        }
        self.io.send(Job::CoverSearch {
            book,
            query: Box::new(query),
        });
    }

    /// A fetched cover has landed: keep it like any chosen cover.
    pub(crate) fn cover_found(&mut self, book: BookId, path: Option<PathBuf>, out: &mut Vec<Out>) {
        match path {
            Some(path) => self.set_cover(book, path, out),
            None => out.push(Out::Toast(Toast::info("No cover found."))),
        }
    }

    /// Seeds the open editor's lookup as still searching, for test fixtures.
    pub(crate) fn seed_lookup_searching(&mut self, book: BookId, query: CatalogQuery) {
        let Some(Sheet::MetaEdit {
            book: active,
            lookup,
            ..
        }) = &mut self.sheet
        else {
            return;
        };
        if *active == book {
            **lookup = CatalogLookup::Searching(query);
        }
    }

    /// Seeds the open editor's lookup results directly, for test fixtures.
    pub(crate) fn seed_lookup_results(
        &mut self,
        book: BookId,
        query: CatalogQuery,
        candidates: Vec<super::CatalogCandidate>,
    ) {
        let Some(Sheet::MetaEdit {
            book: active,
            lookup,
            ..
        }) = &mut self.sheet
        else {
            return;
        };
        if *active == book {
            **lookup = CatalogLookup::Results { query, candidates };
        }
    }

    /// Applies lookup results only to the still-open catalog editor.
    pub(crate) fn catalog_lookup_completed(
        &mut self,
        query: CatalogQuery,
        result: Result<Vec<super::CatalogCandidate>, String>,
    ) {
        let Some(Sheet::MetaEdit { lookup, .. }) = &mut self.sheet else {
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
        let changed = self.store_details(book, &title, author, metadata);
        self.sheet = None;
        let note = match changed {
            true => "Book details saved to the library.",
            false => "No book details changed.",
        };
        out.push(Out::Toast(Toast::info(note)));
    }

    /// The library keeps the details; the file is left as it is.
    fn store_details(
        &mut self,
        book: BookId,
        title: &str,
        author: Option<String>,
        metadata: CatalogMetadata,
    ) -> bool {
        self.model
            .set_catalog_metadata(book, title, author, metadata, wall_ms())
    }

    /// One save: the file's fields into the file, everything into the library.
    pub(crate) fn save_meta_edit(
        &mut self,
        book: BookId,
        title: String,
        author: Option<String>,
        fields: Fields,
        metadata: CatalogMetadata,
        out: &mut Vec<Out>,
    ) {
        if title.trim().is_empty() {
            out.push(Out::Toast(Toast::error("A title is required.")));
            return;
        }
        let kept = self.file_fields(book, &fields);
        let changed = self.store_details(book, &title, author, metadata);
        self.sheet = None;
        if kept.empty() {
            let note = match changed {
                true => "Book details saved to the library.",
                false => "No book details changed.",
            };
            out.push(Out::Toast(Toast::info(note)));
            return;
        }
        self.write_meta(book, kept, out);
    }

    /// Only the fields this format keeps go into the book's own file.
    fn file_fields(&self, book: BookId, fields: &Fields) -> Fields {
        let Some(found) = self.model.book(book) else {
            return Fields::default();
        };
        if !mareader_library::writable(found.format) {
            return Fields::default();
        }
        let keeps =
            |field: mareader_library::MetaField| mareader_library::carries(found.format, field);
        let pick = |keep: bool, value: &Option<String>| keep.then(|| value.clone()).flatten();
        Fields {
            title: pick(keeps(MetaField::Title), &fields.title),
            author: pick(keeps(MetaField::Author), &fields.author),
            language: pick(keeps(MetaField::Language), &fields.language),
            publisher: pick(keeps(MetaField::Publisher), &fields.publisher),
            description: pick(keeps(MetaField::Description), &fields.description),
        }
    }

    /// Keeps a picked image as the book's cover, beside the cache's copies.
    pub(crate) fn set_cover(&mut self, book: BookId, path: PathBuf, out: &mut Vec<Out>) {
        let Some(found) = self.model.book(book) else {
            return;
        };
        let stem = found.content.cover_stem();
        let Some(cache) = self.cache.clone() else {
            out.push(Out::Toast(Toast::error(
                "Covers need the app's own folder.",
            )));
            return;
        };
        let ext = match path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_lowercase())
            .as_deref()
        {
            Some("jpg") | Some("jpeg") => "jpg",
            Some("png") => "png",
            _ => {
                out.push(Out::Toast(Toast::error("Pick a JPEG or PNG image.")));
                return;
            }
        };
        let Ok(bytes) = std::fs::read(&path) else {
            out.push(Out::Toast(Toast::error("That image could not be read.")));
            return;
        };
        if bytes.len() > 64 << 20 {
            out.push(Out::Toast(Toast::error("That image is too large.")));
            return;
        }
        let claimed = match ext {
            "jpg" => bytes.starts_with(&[0xFF, 0xD8]),
            _ => bytes.starts_with(&[0x89, b'P', b'N', b'G']),
        };
        if !claimed {
            out.push(Out::Toast(Toast::error(
                "That file is not the image it says.",
            )));
            return;
        }
        let to = cache.join(format!("{stem}.{ext}"));
        if std::fs::create_dir_all(&cache).is_err()
            || mareader_library::disk::write_atomic(&to, &bytes).is_err()
        {
            out.push(Out::Toast(Toast::error("The cover could not be kept.")));
            return;
        }
        // The other encoding's copy is stale now.
        let stale = if ext == "jpg" { "png" } else { "jpg" };
        let _ = std::fs::remove_file(cache.join(format!("{stem}.{stale}")));
        out.push(Out::CoverTouched(found.content));
        out.push(Out::Toast(Toast::info("Cover replaced.")));
    }

    /// Takes the kept cover away; the book's own art returns.
    pub(crate) fn remove_cover(&mut self, book: BookId, out: &mut Vec<Out>) {
        let Some(found) = self.model.book(book) else {
            return;
        };
        let content = found.content;
        let stem = content.cover_stem();
        let Some(cache) = self.cache.clone() else {
            out.push(Out::Toast(Toast::error(
                "Covers need the app's own folder.",
            )));
            return;
        };
        for ext in ["jpg", "png"] {
            let _ = std::fs::remove_file(cache.join(format!("{stem}.{ext}")));
        }
        out.push(Out::CoverTouched(content));
        out.push(Out::Toast(Toast::info("Cover removed.")));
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

    /// The file's words land in the open editor; a shut one stays shut.
    pub(crate) fn read_meta_edit(&mut self, done: &BookMeta, out: &mut Vec<Out>) {
        let Some(Sheet::MetaEdit { book, fields, .. }) = &mut self.sheet else {
            return;
        };
        if *book != done.book {
            return;
        }
        if let Some(why) = &done.error {
            out.push(Out::Toast(Toast::error(why.clone())));
        }
        *fields = done.fields.clone();
    }

    /// The editor's seeds: the file's fields beside the library's record.
    fn open_meta_edit(&mut self, book: BookId, fields: Fields) {
        let Some(found) = self.model.book(book) else {
            return;
        };
        self.sheet = Some(Sheet::MetaEdit {
            book,
            title: found.title.value.clone(),
            author: found.author.value.clone(),
            fields,
            metadata: Box::new(found.catalog_metadata()),
            lookup: Box::new(CatalogLookup::Idle),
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
    use crate::backup::Fields;
    use crate::library::{BookMeta, Io, Sheet, State};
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
        state.ask_meta_edit(id);
        assert!(matches!(state.sheet, Some(Sheet::MetaEdit { book, .. }) if book == id));
        let metadata = CatalogMetadata {
            publisher: Some("A publisher".into()),
            tags: vec!["to read".into()],
            ..CatalogMetadata::default()
        };
        let mut out = Vec::new();
        state.save_meta_edit(
            id,
            "New title".into(),
            Some("New author".into()),
            Fields::default(),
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

    #[test]
    fn meta_edit_opens_at_once_and_the_file_words_follow() -> Result<(), Box<dyn std::error::Error>>
    {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("book.pdf");
        std::fs::write(&path, b"source bytes")?;
        let mut state = State::default();
        state.io = Io::thread(std::sync::Arc::new(|| {}));
        let id = state.model_mut().record_open(
            Opened {
                path,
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
        state.ask_meta_edit(id);
        assert!(
            matches!(state.sheet, Some(Sheet::MetaEdit { book, .. }) if book == id),
            "the editor opens before the worker reads the file"
        );
        let done = BookMeta {
            book: id,
            fields: Fields {
                title: Some("File title".into()),
                ..Fields::default()
            },
            error: None,
        };
        let mut out = Vec::new();
        state.read_meta_edit(&done, &mut out);
        assert!(
            matches!(&state.sheet, Some(Sheet::MetaEdit { fields, .. }) if fields.title.as_deref() == Some("File title")),
            "the file's words land in the open editor"
        );
        state.sheet = None;
        state.read_meta_edit(&done, &mut out);
        assert!(state.sheet.is_none(), "a late reply reopens nothing");
        Ok(())
    }
}
