//! Writing what a book says about itself into the book's own file.

use std::path::{Path, PathBuf};

use mareader_library::BookId;

use super::{
    BookMeta, ConvertRun, Converted, Job, MetaDone, MetaRead, MetaRun, Named, Out, Sheet, State,
    file_name, wall_ms,
};
use crate::backup::Fields;
use crate::toast::Toast;

impl State {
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
