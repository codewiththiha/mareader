//! Book work from menus, the selection bar and drops: removal,
//! twins and imports.

use mareader_library::{LinkId, Move};

use super::Out;
use super::{Pick, Sheet, State, wall_ms};
use crate::toast::Toast;

pub use super::BookAction;

impl State {
    pub(crate) fn book_act(&mut self, action: BookAction, out: &mut Vec<Out>) {
        let now = wall_ms();
        match action {
            BookAction::AskRemove {
                books,
                shelves,
                links,
            } => {
                let asked = Sheet::Removal {
                    books,
                    shelves,
                    links,
                };
                self.sheet = Some(asked);
            }
            BookAction::AskRemoveMissing(books) => {
                let books = self.still_missing(books);
                if books.len() > 1 {
                    self.sheet = Some(Sheet::MissingRemoval { books });
                }
            }
            BookAction::RemoveMissing { books, forget } => {
                let books = self.still_missing(books);
                self.remove_entries((&books, &[]), false, forget, out);
            }
            BookAction::AskRemovePicked => {
                let books = self.picks.books();
                if books.is_empty() {
                    let note = "Pick the books to take out first.";
                    out.push(Out::Toast(Toast::info(note)));
                    return;
                }
                let (shelves, links) = (Vec::new(), Vec::new());
                let asked = Sheet::Removal {
                    books,
                    shelves,
                    links,
                };
                self.sheet = Some(asked);
            }
            BookAction::Remove {
                books,
                shelves,
                links,
                cascade,
                forget,
            } => {
                self.remove_links(&links, books.is_empty() && shelves.is_empty(), out);
                self.remove_entries((&books, &shelves), cascade, forget, out);
            }
            BookAction::Twin(id) => {
                let Some(twin) = self.model.twin(id, now) else {
                    return;
                };
                let title = |id| self.model.book(id).map(|b| b.title.value.clone());
                let (made, from) = (title(twin), title(id));
                let note = format!(
                    "“{}” reads separately from “{}”.",
                    made.unwrap_or_default(),
                    from.unwrap_or_default()
                );
                out.push(Out::Toast(Toast::info(note)));
            }
            BookAction::ForgetProgress { book } => {
                if self.model.forget_progress(book, now) {
                    out.push(Out::Toast(Toast::info("Statistics deleted.")));
                }
            }
            BookAction::CoverSearch { book, query } => self.lookup_cover(book, *query),
            BookAction::Import { paths, to } => self.import_files(paths, to, out),
            BookAction::ShelveTogether(picks) => {
                let picks = self.unheld_picks(picks, out);
                if !picks.is_empty() {
                    self.shelve_together(&picks, out);
                }
            }
            BookAction::Duplicate(picks) => self.duplicate(picks, out),
            BookAction::ConvertToEpub { books } => self.convert_to_epub(books, out),
            BookAction::WriteMeta { book, fields } => self.write_meta(book, fields, out),
            BookAction::SaveCatalogMetadata {
                book,
                title,
                author,
                metadata,
            } => self.save_catalog_metadata(book, title, author, *metadata, out),
            BookAction::SaveMetaEdit {
                book,
                title,
                author,
                fields,
                metadata,
            } => self.save_meta_edit(book, title, author, fields, *metadata, out),
            BookAction::SetCover { book, path } => self.set_cover(book, path, out),
            BookAction::RemoveCover { book } => self.remove_cover(book, out),
            BookAction::Backup {
                books,
                wanted,
                shape,
                native,
                to,
            } => self.backup(books, wanted, shape, native, to, out),
            BookAction::BackupResolved {
                books,
                wanted,
                shape,
                native,
                to,
                rule,
            } => self.backup_resolved(books, wanted, shape, native, to, rule, out),
            // File manager calls go through the host.
            BookAction::Reveal(_) => {}
        }
    }

    fn still_missing(&self, books: Vec<mareader_library::BookId>) -> Vec<mareader_library::BookId> {
        books
            .into_iter()
            .filter(|id| {
                self.model
                    .book(*id)
                    .is_some_and(|b| b.missing() && !super::offline(b, self.offline()))
            })
            .collect()
    }

    /// Links go at once: what they point at stays. `alone` tells of it.
    fn remove_links(&mut self, links: &[LinkId], alone: bool, out: &mut Vec<Out>) {
        let first = links.first().and_then(|l| self.model.link(*l));
        let first = first.map(|l| l.name.value.clone()).unwrap_or_default();
        let gone = self.model.remove_links(links, wall_ms());
        if !alone || gone == 0 {
            return;
        }
        self.sheet = None;
        self.picks.apply(super::PickAction::Clear);
        let note = match gone {
            1 => format!("Removed the link “{first}”."),
            n => format!("Removed {n} links."),
        };
        out.push(Out::Toast(Toast::info(note)));
    }

    /// A new shelf where the reader is, the picks added to it.
    fn shelve_together(&mut self, picks: &[Pick], out: &mut Vec<Out>) {
        let name = super::NEW_SHELF;
        let Ok(id) = self.model.create_shelf(name, self.at, wall_ms()) else {
            return;
        };
        let mv = Move {
            from: self.at,
            to: Some(id),
            keep: true,
            ..Move::of(picks)
        };
        self.carry(mv, out);
    }
}

#[cfg(test)]
mod tests {
    use super::{BookAction, Sheet, State};

    #[test]
    fn bulk_removal_rechecks_books_after_confirmation() {
        let mut state = State::default();
        state.seed(8);
        state.model.check_present(|path| {
            !path.to_string_lossy().starts_with("/books/3-")
                && !path.to_string_lossy().starts_with("/books/7-")
        });
        let ids: Vec<_> = state
            .model
            .books()
            .filter(|b| b.missing())
            .map(|b| b.id)
            .collect();
        assert_eq!(ids.len(), 2);
        let mut out = Vec::new();
        state.book_act(BookAction::AskRemoveMissing(ids.clone()), &mut out);
        assert!(matches!(state.sheet, Some(Sheet::MissingRemoval { .. })));
        state
            .model
            .check_present(|path| !path.to_string_lossy().starts_with("/books/7-"));
        let recovered = ids
            .iter()
            .copied()
            .find(|id| !state.model.book(*id).unwrap().missing())
            .unwrap();
        let absent = ids.iter().copied().find(|id| *id != recovered).unwrap();
        state.book_act(
            BookAction::RemoveMissing {
                books: ids,
                forget: false,
            },
            &mut out,
        );
        assert!(state.model.book(recovered).is_some());
        assert!(state.model.book(absent).is_none());
    }
}
