//! Packing picked books into `.mrbk` files, and saying how it went.

use std::path::{Path, PathBuf};

use mareader_backup::PackBook;
use mareader_library::{BookId, Library};

use super::{Job, Out, PackOut, PackRun, Packed, Sheet, State, UnpackedRun, file_name, wall_ms};
use crate::backup::{self, Carried, ClashRule, LAND_WAIT_MS, Shape, Wanted};
use crate::toast::Toast;

impl State {
    /// The sheet that asks what a pack carries, over whatever was up.
    pub(crate) fn ask_backup_at(&mut self, books: Vec<BookId>, to: PathBuf) {
        if books.is_empty() {
            return;
        }
        self.sheet = Some(Sheet::Backup { books, to });
    }

    /// Writes packs of the picked books into `to`, or their files as they are.
    ///
    /// Copies that want one name stop here for the clashes sheet; the run
    /// goes on through [`Self::backup_resolved`] once their rule is picked.
    pub(crate) fn backup(
        &mut self,
        books: Vec<BookId>,
        wanted: Wanted,
        shape: Shape,
        native: bool,
        to: PathBuf,
        out: &mut Vec<Out>,
    ) {
        let Some((rows, described, gone)) = self.backup_rows(&books, wanted, shape, native, out)
        else {
            return;
        };
        if native {
            let clashes = backup::clashes(shape, native, &described);
            if !clashes.is_empty() {
                self.sheet = Some(Sheet::BackupClashes {
                    books,
                    wanted,
                    shape,
                    native,
                    to,
                    clashes,
                });
                return;
            }
        }
        self.backup_now(
            rows,
            described,
            shape,
            native,
            to,
            ClashRule::Replace,
            gone,
            out,
        );
    }

    /// The run the clashes sheet settled: write them all under its one rule.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn backup_resolved(
        &mut self,
        books: Vec<BookId>,
        wanted: Wanted,
        shape: Shape,
        native: bool,
        to: PathBuf,
        rule: ClashRule,
        out: &mut Vec<Out>,
    ) {
        let Some((rows, described, gone)) = self.backup_rows(&books, wanted, shape, native, out)
        else {
            return;
        };
        self.backup_now(rows, described, shape, native, to, rule, gone, out);
    }

    /// The picked books as pack rows, or the empty answer said once.
    #[allow(clippy::type_complexity)]
    fn backup_rows(
        &mut self,
        books: &[BookId],
        wanted: Wanted,
        shape: Shape,
        native: bool,
        out: &mut Vec<Out>,
    ) -> Option<(Vec<(PackBook, PathBuf)>, Vec<PackBook>, usize)> {
        self.sheet = None;
        // Native files are the books alone; nothing the reader added rides.
        let wanted = match native {
            true => Wanted::BOOKS,
            false => wanted,
        };
        let mut rows: Vec<(PackBook, PathBuf)> = Vec::with_capacity(books.len());
        let mut gone = 0usize;
        for id in books {
            match backup::out_for(&self.model, *id, wanted) {
                Some((mut row, path)) => {
                    // One native folder keeps shelves; the rest drop them.
                    if native && shape == Shape::Single {
                        row.shelves = shelf_paths(&self.model, *id);
                    }
                    rows.push((row, path));
                }
                None => gone = gone.saturating_add(1),
            }
        }
        if rows.is_empty() {
            let note = match native {
                true => "Nothing to copy: those books have no file.",
                false => "Nothing to pack: those books have no file.",
            };
            out.push(Out::Toast(Toast::error(note)));
            return None;
        }
        let described: Vec<PackBook> = rows.iter().map(|(row, _)| row.clone()).collect();
        Some((rows, described, gone))
    }

    /// Sends the run off, and says it started.
    #[allow(clippy::too_many_arguments)]
    fn backup_now(
        &mut self,
        rows: Vec<(PackBook, PathBuf)>,
        described: Vec<PackBook>,
        shape: Shape,
        native: bool,
        to: PathBuf,
        rule: ClashRule,
        gone: usize,
        out: &mut Vec<Out>,
    ) {
        let flat = native && shape == Shape::PerBook;
        let packs = backup::plan(shape, native, &described)
            .into_iter()
            .map(|(name, at)| PackOut {
                name,
                books: at
                    .into_iter()
                    .filter_map(|i| rows.get(i).cloned())
                    .map(|(row, path)| (path, row))
                    .collect(),
            })
            .collect();
        let count = rows.len();
        self.io.send(Job::Pack(Box::new(PackRun {
            to,
            packs,
            created_ms: wall_ms(),
            native,
            flat,
            rule,
        })));
        let note = match (native, count) {
            (true, 1) => "Copying 1 book…".to_owned(),
            (true, n) => format!("Copying {n} books…"),
            (false, 1) => "Packing 1 book…".to_owned(),
            (false, n) => format!("Packing {n} books…"),
        };
        out.push(Out::Toast(Toast::info(note)));
        if gone > 0 {
            let note = match native {
                true => format!("{gone} of the picks have no file to copy."),
                false => format!("{gone} of the picks have no file to pack."),
            };
            out.push(Out::Toast(Toast::error(note)));
        }
    }

    /// What the worker wrote, and what it could not.
    pub(crate) fn packed(&mut self, done: &Packed, out: &mut Vec<Out>) {
        for (path, why) in &done.failed {
            let note = format!("Couldn't write {}: {why}", shown(path));
            out.push(Out::Toast(Toast::error(note)));
        }
        let written = done.written.len();
        if written > 0 {
            let note = match (done.native, done.flat, written) {
                (true, true, 1) => "Wrote 1 file.".to_owned(),
                (true, true, n) => format!("Wrote {n} files."),
                (true, false, 1) => "Wrote 1 folder.".to_owned(),
                (true, false, n) => format!("Wrote {n} folders."),
                (false, _, 1) => "Wrote 1 pack.".to_owned(),
                (false, _, n) => format!("Wrote {n} packs."),
            };
            out.push(Out::Toast(Toast::info(note)));
        }
        if done.renamed > 0 {
            let note = match done.renamed {
                1 => "1 same-named copy was renamed.".to_owned(),
                n => format!("{n} same-named copies were renamed."),
            };
            out.push(Out::Toast(Toast::info(note)));
        }
        if done.dropped > 0 {
            let note = match done.dropped {
                1 => "1 same-named copy was left out.".to_owned(),
                n => format!("{n} same-named copies were left out."),
            };
            out.push(Out::Toast(Toast::info(note)));
        }
        let skipped = done.skipped.len();
        if skipped > 0 {
            let note = format!("{skipped} book files were gone, so they were left out.");
            out.push(Out::Toast(Toast::error(note)));
        }
    }
}

impl State {
    /// A pack's books go in by the road dropped files take; their marks wait.
    pub(crate) fn unpacked(&mut self, done: &UnpackedRun, out: &mut Vec<Out>) {
        for pack in &done.packs {
            let named = file_name(&pack.source);
            if let Some(why) = &pack.error {
                out.push(Out::Toast(Toast::error(format!("{named}: {why}"))));
                continue;
            }
            if pack.missing > 0 {
                let note = format!("{named}: {} of its books were damaged.", pack.missing);
                out.push(Out::Toast(Toast::error(note)));
            }
            if pack.files.is_empty() {
                let note = format!("{named} held no books this library could take.");
                out.push(Out::Toast(Toast::error(note)));
                continue;
            }
            let until = wall_ms().saturating_add(LAND_WAIT_MS);
            let rows = pack.rows.iter().cloned().map(|row| Carried { row, until });
            self.carrying.extend(rows);
            self.import_files(pack.files.clone(), None, out);
        }
    }

    /// Puts what a pack carried onto its book, once the book is there.
    pub(crate) fn restore_carried(&mut self, out: &mut Vec<Out>) {
        if self.carrying.is_empty() {
            return;
        }
        let now = wall_ms();
        let found = self.model.registry();
        let mut waiting = Vec::new();
        for carried in std::mem::take(&mut self.carrying) {
            let book = found.get(&carried.row.content).map(|known| known.id);
            let Some(book) = book else {
                match now < carried.until {
                    true => waiting.push(carried),
                    false => {
                        let note = format!("{} never landed.", named_of(&carried));
                        out.push(Out::Toast(Toast::error(note)));
                    }
                }
                continue;
            };
            let Some(extras) = carried.row.extras.as_ref() else {
                continue;
            };
            let done = mareader_backup::restore(&mut self.model, book, extras, now);
            if let Some(note) = put_back(&done, &named_of(&carried)) {
                out.push(Out::Toast(Toast::info(note)));
            }
        }
        self.carrying = waiting;
    }
}

/// The book a carried row names, as a toast should say it.
fn named_of(carried: &Carried) -> String {
    match carried.row.title.as_deref() {
        Some(title) => title.to_owned(),
        None => carried.row.file.clone(),
    }
}

/// What came back, said in words; none when nothing did.
fn put_back(done: &mareader_backup::Restored, named: &str) -> Option<String> {
    if done.total() == 0 {
        return None;
    }
    let mut parts = Vec::new();
    if done.marks > 0 {
        parts.push(count(done.marks, "mark"));
    }
    if done.notes > 0 {
        parts.push(count(done.notes, "note"));
    }
    if done.ai > 0 {
        parts.push(count(done.ai, "AI answer"));
    }
    Some(format!("{named}: {} back.", parts.join(", ")))
}

fn count(n: usize, what: &str) -> String {
    match n {
        1 => format!("1 {what}"),
        many => format!("{many} {what}s"),
    }
}

/// A path as a toast names it: the file's own name where it has one.
fn shown(path: &Path) -> String {
    match path.file_name() {
        Some(name) => name.to_string_lossy().into_owned(),
        None => file_name(path),
    }
}

/// Each shelf folder path holding one book, outermost name first.
fn shelf_paths(model: &Library, book: BookId) -> Vec<String> {
    model
        .shelves_of(book)
        .into_iter()
        .map(|id| {
            let mut names = Vec::new();
            let mut at = Some(id);
            // Bounded: a merged loop is cut, not followed.
            for _ in 0..32 {
                let Some(shelf) = at.and_then(|s| model.shelf(s)) else {
                    break;
                };
                names.push(shelf.name.value.clone());
                at = model.parent_of(shelf);
            }
            names.reverse();
            names.join("/")
        })
        .collect()
}
