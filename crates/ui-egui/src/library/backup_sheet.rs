//! The backup sheet: what a pack carries, and how many packs it makes.

use egui::{Frame, Id, Key, Label, Margin, RichText, Ui};
use mareader_library::{BookId, Library};

use crate::modal::{buttons, primary, title};
use crate::shared;
use crate::theme::Tokens;
use crate::ui_command::{LibraryDialog, Sent, UiCommand};
use mareader_engine::backup::{ClashRule, Shape, Wanted};
use mareader_engine::command::Command;
use mareader_engine::library::{Action, BookAction, State as LibraryState};

/// As wide as the import sheet's form.
const WIDTH: f32 = 440.0;

/// What the reader ticked, kept while the sheet is up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Picks {
    wanted: Wanted,
    shape: Shape,
    native: bool,
}

fn seed() -> Picks {
    Picks {
        // Every book carries its file; the rest is what the reader added.
        wanted: Wanted::ALL,
        shape: Shape::Single,
        native: false,
    }
}

/// Enter packs what's ticked; Escape or Cancel leaves the books be.
pub(super) fn show(
    ui: &mut Ui,
    library: &LibraryState,
    books: &[BookId],
    to: &std::path::Path,
    t: &Tokens,
) -> Option<Sent> {
    let model = library.model();
    let width = WIDTH.min(ui.ctx().content_rect().width() - 80.0);
    ui.set_width(width.max(280.0));
    let heading = match books {
        [one] => match model.book(*one) {
            Some(book) => format!("Back up {}", book.title.value),
            None => "Back up a book".to_owned(),
        },
        many => format!("Back up {} books", many.len()),
    };
    title(ui, &heading, t);
    let key = Id::unique(("backup-sheet", books.len()));
    let mut picks = ui.data_mut(|d| *d.get_temp_mut_or_insert_with(key, seed));
    ui.spacing_mut().item_spacing.y = 6.0;
    ui.add_space(6.0);
    super::import_sheet::heading(ui, "Folder", t);
    let mut act = None;
    if super::import_sheet::folder_row(ui, to, t).clicked() {
        // The same picker as the menu's Back up, for the same books.
        act = Some(Sent::Ui(UiCommand::LibraryDialog(LibraryDialog::BackupTo(
            books.to_vec(),
        ))));
    }
    ui.add_space(8.0);
    picked(ui, "As original files", &mut picks.native, t);
    // The ticks stay as they were; this toggle returns them whole.
    ui.add_enabled_ui(!picks.native, |ui| {
        picked(ui, "Highlights and notes", &mut picks.wanted.marks, t);
        picked(ui, "AI answers", &mut picks.wanted.ai, t);
        picked(ui, "Reading place", &mut picks.wanted.place, t);
    });
    ui.add_space(8.0);
    let group = match picks.native {
        true => "Layout",
        false => "Packs",
    };
    ui.label(RichText::new(group).size(t.text_small).color(t.muted));
    for shape in Shape::ALL {
        let name = match picks.native {
            true => shape.folder_label(),
            false => shape.label(),
        };
        let text = RichText::new(name).color(t.ink);
        ui.radio_value(&mut picks.shape, shape, text);
    }
    hint_of(ui, model, books, t);
    let free = ui.ctx().memory(|m| m.focused().is_none());
    let enter = free && ui.input(|i| i.key_pressed(Key::Enter));
    ui.add_space(10.0);
    ui.horizontal(|ui| {
        buttons(ui, |ui| {
            if primary(ui, "Back up", t.accent, t).clicked() || enter {
                let pack = BookAction::Backup {
                    books: books.to_vec(),
                    wanted: picks.wanted,
                    shape: picks.shape,
                    native: picks.native,
                    to: to.to_path_buf(),
                };
                act = Some(Sent::Engine(Command::Library(Action::Book(pack))));
            }
            if ui.button("Cancel").clicked() {
                act = Some(Sent::Engine(Command::Library(Action::CloseSheet)));
            }
        });
    });
    ui.data_mut(|d| {
        if act.is_none() {
            d.insert_temp(key, picks);
        } else {
            d.remove::<Picks>(key);
        }
    });
    act
}

/// Copies that want one name, and the one rule that writes them all.
#[allow(clippy::too_many_arguments)]
pub(super) fn clashes(
    ui: &mut Ui,
    books: &[BookId],
    wanted: Wanted,
    shape: Shape,
    native: bool,
    to: &std::path::Path,
    shared_names: &[(String, usize)],
    t: &Tokens,
) -> Option<Sent> {
    let width = WIDTH.min(ui.ctx().content_rect().width() - 80.0);
    ui.set_width(width.max(280.0));
    title(ui, "Some copies share a name", t);
    ui.spacing_mut().item_spacing.y = 6.0;
    ui.add_space(6.0);
    for (name, many) in shared_names {
        small(ui, &format!("{name} — {many} copies want it"), t);
    }
    ui.add_space(6.0);
    small(ui, "One rule settles every name above.", t);
    ui.add_space(10.0);
    let asked = |rule: ClashRule| {
        Sent::Engine(Command::Library(Action::Book(BookAction::BackupResolved {
            books: books.to_vec(),
            wanted,
            shape,
            native,
            to: to.to_path_buf(),
            rule,
        })))
    };
    let mut act = None;
    ui.horizontal(|ui| {
        buttons(ui, |ui| {
            let rename = primary(ui, "Rename", t.accent, t);
            let rename = rename.on_hover_text("Each extra copy takes _1, _2, and so on.");
            if rename.clicked() {
                act = Some(asked(ClashRule::Rename));
            }
            let one = ui
                .button("Keep only one")
                .on_hover_text("Writes the first copy of each name.");
            if one.clicked() {
                act = Some(asked(ClashRule::KeepOne));
            }
            let replace = ui
                .button("Replace")
                .on_hover_text("Writes every copy; the last one stands.");
            if replace.clicked() {
                act = Some(asked(ClashRule::Replace));
            }
            if ui.button("Cancel").clicked() {
                act = Some(Sent::Engine(Command::Library(Action::AskBackupAt {
                    books: books.to_vec(),
                    to: to.to_path_buf(),
                })));
            }
        });
    });
    act
}

/// One thing a pack can carry, with a line saying what it means.
fn picked(ui: &mut Ui, label: &str, on: &mut bool, t: &Tokens) {
    let text = RichText::new(label).color(t.ink);
    shared::checkbox(ui, on, text);
}

/// Says which of these books keeps no metadata inside its file, if any.
///
/// The files always ride along; this is about what a book *is*.
fn hint_of(ui: &mut Ui, model: &Library, books: &[BookId], t: &Tokens) {
    let plain: Vec<&str> = books
        .iter()
        .filter_map(|id| model.book(*id))
        .filter(|book| mareader_library::embedded(book.format) == mareader_library::Embedded::None)
        .map(|book| book.format.label())
        .collect();
    if plain.is_empty() {
        return;
    }
    let mut said = plain.join(", ");
    said.push_str(" keeps no metadata inside the file; only its text is packed.");
    small(ui, &said, t);
}

/// A quiet line under a group.
fn small(ui: &mut Ui, text: &str, t: &Tokens) {
    let under = Margin {
        left: shared::CHECKBOX_INDENT.round() as i8,
        ..Margin::ZERO
    };
    Frame::new().inner_margin(under).show(ui, |ui| {
        ui.add(Label::new(RichText::new(text).size(t.text_small).color(t.muted)).wrap())
    });
}
