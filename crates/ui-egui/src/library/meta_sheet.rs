//! The metadata sheet: what a book says about itself, written into its file.

use egui::{Id, Key, Label, RichText, Ui};
use mareader_library::{BookId, Embedded, Format, MetaField};

use crate::modal::{buttons, primary, title};
use crate::theme::Tokens;
use crate::ui_command::Sent;
use mareader_engine::backup::Fields;
use mareader_engine::command::Command;
use mareader_engine::library::{Action, BookAction, State as LibraryState};

/// Room for a description, and for the row it sits in.
const WIDTH: f32 = 460.0;
const LINES: usize = 4;

/// One field as the sheet holds it: the text, and whether it can be written.
#[derive(Clone)]
struct Shown {
    fields: Fields,
    writable: bool,
    format: Format,
}

fn seed(fields: &Fields, format: Format) -> Shown {
    Shown {
        fields: fields.clone(),
        // A writer that exists, not a format that could.
        writable: mareader_library::writable(format),
        format,
    }
}

/// Save writes the file; Escape or Cancel leaves it as it is.
pub(super) fn show(
    ui: &mut Ui,
    library: &LibraryState,
    book: BookId,
    fields: &Fields,
    t: &Tokens,
) -> Option<Sent> {
    let model = library.model();
    let Some(found) = model.book(book) else {
        return Some(Sent::Engine(Command::Library(Action::CloseSheet)));
    };
    let format = found.format;
    let width = WIDTH.min(ui.ctx().content_rect().width() - 80.0);
    ui.set_width(width.max(280.0));
    title(ui, &format!("What {} says", found.title.value), t);
    let key = Id::unique(("meta-sheet", book));
    let mut shown = ui.data_mut(|d| {
        d.get_temp_mut_or_insert_with(key, || seed(fields, format))
            .clone()
    });
    ui.spacing_mut().item_spacing.y = 6.0;
    ui.add_space(6.0);
    ui.add_enabled_ui(shown.writable, |ui| {
        // A field the file has nowhere to keep is shown, and not offered.
        let keeps = |field: MetaField| mareader_library::carries(shown.format, field);
        row(ui, keeps(MetaField::Title), |ui| {
            line(ui, "Title", &mut shown.fields.title, t);
        });
        row(ui, keeps(MetaField::Author), |ui| {
            line(ui, "Author", &mut shown.fields.author, t);
        });
        row(ui, keeps(MetaField::Language), |ui| {
            line(ui, "Language", &mut shown.fields.language, t);
        });
        row(ui, keeps(MetaField::Publisher), |ui| {
            line(ui, "Publisher", &mut shown.fields.publisher, t);
        });
        row(ui, keeps(MetaField::Description), |ui| {
            description(ui, &mut shown.fields.description, t);
        });
    });
    if let Some(note) = left_behind(shown.format) {
        small(ui, &note, t);
    }
    if !shown.writable {
        small(ui, &why(shown.format), t);
        if mareader_library::convertible(shown.format) {
            let text = "Convert to EPUB";
            if primary(ui, text, t.accent, t).clicked() {
                let books = vec![book];
                let convert = BookAction::ConvertToEpub { books };
                return Some(Sent::Engine(Command::Library(Action::Book(convert))));
            }
        }
    }
    ui.add_space(10.0);
    let free = ui.ctx().memory(|m| m.focused().is_none());
    let enter = free && ui.input(|i| i.key_pressed(Key::Enter));
    let mut act = None;
    ui.horizontal(|ui| {
        buttons(ui, |ui| {
            let save = ui.add_enabled_ui(shown.writable, |ui| primary(ui, "Save", t.accent, t));
            if save.inner.clicked() || (enter && shown.writable) {
                let write = BookAction::WriteMeta {
                    book,
                    fields: said(&shown.fields),
                };
                act = Some(Sent::Engine(Command::Library(Action::Book(write))));
            }
            if ui.button("Cancel").clicked() {
                act = Some(Sent::Engine(Command::Library(Action::CloseSheet)));
            }
        });
    });
    ui.data_mut(|d| {
        if act.is_none() {
            d.insert_temp(key, shown.clone());
        } else {
            d.remove::<Shown>(key);
        }
    });
    act
}

/// Why this file cannot be written into, in the reader's words.
fn why(format: Format) -> String {
    match mareader_library::embedded(format) {
        Embedded::None => format!(
            "{} keeps no metadata inside the file. An EPUB gives it somewhere to keep one.",
            format.label()
        ),
        _ => format!(
            "Writing {} metadata is not built yet, so these are shown, not saved.",
            format.label()
        ),
    }
}

/// The fields as the file will get them: what is here, empty ones cleared.
fn said(fields: &Fields) -> Fields {
    let text = |value: &Option<String>| Some(value.clone().unwrap_or_default());
    Fields {
        title: text(&fields.title),
        author: text(&fields.author),
        language: text(&fields.language),
        publisher: text(&fields.publisher),
        description: text(&fields.description),
    }
}

/// One line: the field's name, then its text, which answers to that name.
fn line(ui: &mut Ui, label: &str, value: &mut Option<String>, t: &Tokens) {
    ui.horizontal(|ui| {
        ui.add_sized([96.0, 0.0], Label::new(RichText::new(label).color(t.muted)));
        let mut text = value.clone().unwrap_or_default();
        let wrote = ui.add(egui::TextEdit::singleline(&mut text));
        // Said aloud, the box is the field it writes.
        wrote.widget_info(|| egui::WidgetInfo::labeled(egui::Role::TextInput, true, label));
        if wrote.changed() {
            *value = Some(text);
        }
    });
}

/// One row of the sheet, live only when the file has somewhere to keep it.
fn row(ui: &mut Ui, keeps: bool, body: impl FnOnce(&mut Ui)) {
    ui.add_enabled_ui(keeps, body);
}

/// What this format has nowhere to keep, in the reader's words.
fn left_behind(format: Format) -> Option<String> {
    let left = mareader_library::left_out(format);
    let (last, rest) = left.split_last()?;
    let named = if rest.is_empty() {
        (*last).to_owned()
    } else {
        format!("{} and {last}", rest.join(", "))
    };
    Some(format!(
        "{} keeps a title and an author in the file; {named} {} nowhere to go.",
        format.label(),
        if left.len() == 1 { "has" } else { "have" }
    ))
}

/// The description, over a few lines.
fn description(ui: &mut Ui, value: &mut Option<String>, t: &Tokens) {
    ui.label(RichText::new("Description").color(t.muted));
    let mut text = value.clone().unwrap_or_default();
    let wrote = ui.add(egui::TextEdit::multiline(&mut text).desired_rows(LINES));
    let said = || egui::WidgetInfo::labeled(egui::Role::MultilineTextInput, true, "Description");
    wrote.widget_info(said);
    if wrote.changed() {
        *value = Some(text);
    }
}

fn small(ui: &mut Ui, text: &str, t: &Tokens) {
    ui.add(Label::new(RichText::new(text).size(t.text_small).color(t.muted)).wrap());
}
