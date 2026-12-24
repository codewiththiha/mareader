//! The online library sheet: catalogs, popular picks, and the catalog form.

use std::collections::HashMap;

use egui::{
    Align, Frame, Id, Layout, Margin, Popup, PopupCloseBehavior, Rect, RichText, ScrollArea, Sense,
    Stroke, Ui, vec2,
};
use mareader_engine::library::State as LibraryState;
use mareader_settings::{Catalog, OpdsSettings, POPULAR};

use crate::icons::Icon;
use crate::modal::{self, primary, quiet, secondary, title_bar};
use crate::shared;
use crate::theme::{self, Tokens};
use crate::ui_command::{Commands, Sent};
use mareader_engine::command::Command;
use mareader_engine::library::Action as LibraryAction;
use mareader_engine::opds::Action as OpdsAction;
use mareader_engine::opds::fetch::feed_key;

/// One catalog form being filled.
#[derive(Clone, Default)]
struct Form {
    /// Catalog edited; none when adding.
    editing: Option<String>,
    name: String,
    url: String,
    description: String,
    username: String,
    password: String,
    auto_download: bool,
    /// A feed check is deciding this form's save.
    validating: bool,
    /// Why the last save attempt stopped.
    error: String,
}

impl Form {
    /// The catalog this form would save.
    fn catalog(&self) -> Catalog {
        Catalog {
            id: self.editing.clone().unwrap_or_default(),
            name: self.name.clone(),
            url: self.url.clone(),
            description: self.description.clone(),
            username: self.username.clone(),
            password: self.password.clone(),
            auto_download: self.auto_download,
        }
    }
}

/// Where the sheet stands: the lists, the form, or an asking view.
#[derive(Clone, Default)]
enum Mode {
    /// Catalogs and popular picks.
    #[default]
    List,
    /// Adding or editing one catalog.
    Form(Form),
    /// Asking before automatic downloads switch.
    ConfirmToggle {
        /// Catalog named.
        id: String,
        /// Its name, for the asking.
        name: String,
        /// The way it is about to go.
        on: bool,
    },
    /// Asking before a catalog goes.
    ConfirmRemove {
        /// Catalog named.
        id: String,
        /// Its name, for the asking.
        name: String,
    },
}

/// The sheet's own memory between frames.
#[derive(Clone, Default)]
struct SheetUi {
    mode: Mode,
    /// A popular pick (by URL key) to open once its add lands.
    pending_browse: Option<String>,
    /// Last frame's card heights, by catalog id.
    card_h: HashMap<String, f32>,
    /// Last frame's natural card heights, by catalog id.
    card_nat: HashMap<String, f32>,
    /// Height the current grid row targets.
    row_h: f32,
}

/// The sheet over the page: catalogs first, then the form or an asking.
pub(super) fn show(
    ui: &mut Ui,
    library: &LibraryState,
    catalogs: &OpdsSettings,
    t: &Tokens,
    out: &mut Commands,
) -> Option<Sent> {
    let key = Id::unique("online-library-sheet");
    let mut state = ui.data_mut(|data| {
        data.get_temp_mut_or_insert_with(key, SheetUi::default)
            .clone()
    });
    // A popular pick opens once its add has landed.
    if let Some(wanted) = &state.pending_browse
        && let Some(catalog) = catalogs
            .catalogs
            .iter()
            .find(|saved| saved.url_key() == *wanted)
    {
        let id = catalog.id.clone();
        state.pending_browse = None;
        browse(out, &id);
    }
    let mut close = false;
    // Take the mode out so a view may hand the next one back.
    match std::mem::take(&mut state.mode) {
        Mode::List => {
            close = list(ui, &mut state, library, catalogs, t, out);
        }
        Mode::Form(mut form) => {
            state.mode = form_view(ui, &mut form, library, t, out).unwrap_or(Mode::Form(form));
        }
        Mode::ConfirmToggle { id, name, on } => {
            state.mode = confirm_toggle(ui, &id, &name, on, t, out)
                .unwrap_or(Mode::ConfirmToggle { id, name, on });
        }
        Mode::ConfirmRemove { id, name } => {
            state.mode =
                confirm_remove(ui, &id, &name, t, out).unwrap_or(Mode::ConfirmRemove { id, name });
        }
    }
    if close {
        state.mode = Mode::List;
        out.push(Sent::Engine(Command::Library(LibraryAction::CloseSheet)));
    }
    ui.data_mut(|data| data.insert_temp(key, state));
    None
}

/// Closes the sheet and opens one catalog's shelves.
fn browse(out: &mut Commands, id: &str) {
    out.push(Sent::Engine(Command::Library(LibraryAction::CloseSheet)));
    out.push(Sent::Engine(Command::Opds(OpdsAction::Browse(
        id.to_owned(),
    ))));
}

/// The lists: my catalogs, then the popular picks.
fn list(
    ui: &mut Ui,
    state: &mut SheetUi,
    library: &LibraryState,
    catalogs: &OpdsSettings,
    t: &Tokens,
    out: &mut Commands,
) -> bool {
    let close = title_bar(ui, "Online Library", t).clicked();
    ui.label(small("Browse and download books from online catalogs", t));
    ui.add_space(12.0);
    // Scrolls at the room cap; shorter lists shrink the card to fit.
    let body_h = (crate::modal::room(ui.ctx()).y - 120.0).max(160.0);
    ScrollArea::vertical()
        .max_height(body_h)
        .auto_shrink([false, true])
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(section_title("My Catalogs", t));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if secondary(ui, "+ Add Catalog", t).clicked() {
                        state.mode = Mode::Form(Form::default());
                    }
                });
            });
            ui.add_space(8.0);
            if catalogs.catalogs.is_empty() {
                ui.label(small(
                    "No catalogs yet. Add one, or pick from the popular list.",
                    t,
                ));
            }
            let mine_h: Vec<f32> = catalogs
                .catalogs
                .iter()
                .map(|saved| state.card_nat.get(&saved.id).copied().unwrap_or(0.0))
                .collect();
            card_grid(ui, &mine_h, |ui, i, col_w, row_h| {
                state.row_h = row_h;
                catalog_card(ui, &catalogs.catalogs[i], col_w, library, state, t, out);
            });
            let popular: Vec<_> = POPULAR
                .iter()
                .filter(|preset| {
                    !catalogs
                        .catalogs
                        .iter()
                        .any(|saved| saved.url_key() == mareader_settings::url_key(preset.url))
                })
                .collect();
            if !popular.is_empty() {
                ui.add_space(14.0);
                heading(ui, "Popular Catalogs", t);
                let pop_h: Vec<f32> = popular
                    .iter()
                    .map(|preset| {
                        state
                            .card_nat
                            .get(&format!("popular:{}", preset.id))
                            .copied()
                            .unwrap_or(0.0)
                    })
                    .collect();
                card_grid(ui, &pop_h, |ui, i, col_w, row_h| {
                    state.row_h = row_h;
                    popular_card(ui, popular[i], col_w, state, t, out);
                });
            }
            ui.add_space(14.0);
        });
    close
}

/// The narrowest whole catalog card; below two of them, one column.
const MIN_CARD_W: f32 = 280.0;

/// Strict pairs: a lone card keeps one column, left aligned.
fn card_grid(ui: &mut Ui, heights: &[f32], mut card: impl FnMut(&mut Ui, usize, f32, f32)) {
    let count = heights.len();
    if count == 0 {
        return;
    }
    let gap = 12.0;
    let avail = ui.available_width();
    let cols = if avail + gap >= 2.0 * (MIN_CARD_W + gap) {
        2
    } else {
        1
    };
    let col_w = ((avail - gap * (cols - 1) as f32) / cols as f32).max(60.0);
    for row in 0..count.div_ceil(cols) {
        let row_h = heights[row * cols..((row + 1) * cols).min(count)]
            .iter()
            .copied()
            .fold(0.0f32, f32::max);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for at in (row * cols)..((row * cols + cols).min(count)) {
                card(ui, at, col_w, row_h);
            }
        });
        ui.add_space(gap);
    }
}

/// One saved catalog: name and menu, its note and address, its switch row.
fn catalog_card(
    ui: &mut Ui,
    catalog: &Catalog,
    col_w: f32,
    library: &LibraryState,
    state: &mut SheetUi,
    t: &Tokens,
    out: &mut Commands,
) {
    let inner_w = (col_w - 24.0).max(60.0);
    let mut browse_now = false;
    let mut menu_open = false;
    // Card click first, under the controls that sit on it.
    let last_h = state.card_h.get(&catalog.id).copied().unwrap_or(0.0);
    let card_rect = Rect::from_min_size(ui.cursor().min, vec2(col_w, last_h));
    let resp = ui.interact(
        card_rect,
        Id::unique(("online-catalog-card", catalog.id.clone())),
        Sense::click(),
    );
    // Labels and controls sit over the card and take egui's hover;
    // the pointer over the card still hovers the card.
    let hovered = resp.hovered() || shared::hovering(ui, card_rect);
    let prev_nat = state.card_nat.get(&catalog.id).copied().unwrap_or(0.0);
    let spacer = (state.row_h - prev_nat).max(0.0);
    let fill = if hovered {
        t.card.lerp_to_gamma(t.hover, 0.6)
    } else {
        t.card
    };
    let frame = Frame::new()
        .fill(fill)
        .stroke(Stroke::new(1.0, t.line))
        .corner_radius(t.radius)
        .inner_margin(Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.vertical(|ui| {
                ui.set_width(inner_w);
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.push_id(catalog.id.clone(), |ui| {
                    ui.horizontal(|ui| {
                        let name_h = line_h(ui, &theme::medium(14.0));
                        let name_w = (inner_w - t.control - 8.0).max(40.0);
                        ui.allocate_ui(vec2(name_w, name_h), |ui| {
                            let name = ui.add(
                                egui::Label::new(
                                    RichText::new(&catalog.name)
                                        .font(theme::medium(14.0))
                                        .color(t.ink),
                                )
                                .wrap_mode(egui::TextWrapMode::Truncate)
                                .sense(Sense::click()),
                            );
                            if name
                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                .clicked()
                            {
                                browse_now = true;
                            }
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let menu_id = Id::unique(("online-card-menu", catalog.id.clone()));
                            let open = Popup::is_id_open(ui.ctx(), menu_id);
                            menu_open = open;
                            let kebab =
                                shared::icon_button(ui, Icon::More, "Catalog options", open);
                            let popup = Popup::from_toggle_button_response(&kebab)
                                .id(menu_id)
                                .sense(shared::POPUP_SENSE)
                                .close_behavior(PopupCloseBehavior::CloseOnClick)
                                .gap(4.0)
                                .width(180.0);
                            shared::popup::show(popup, |ui| {
                                ui.set_width(180.0);
                                ui.spacing_mut().item_spacing.y = 2.0;
                                if shared::menu_row(ui, Icon::Rename, "Edit", None, false).clicked()
                                {
                                    state.mode = Mode::Form(Form {
                                        editing: Some(catalog.id.clone()),
                                        name: catalog.name.clone(),
                                        url: catalog.url.clone(),
                                        description: catalog.description.clone(),
                                        username: catalog.username.clone(),
                                        password: catalog.password.clone(),
                                        auto_download: catalog.auto_download,
                                        ..Form::default()
                                    });
                                }
                                if shared::menu_row_danger(ui, Icon::Remove, "Remove").clicked() {
                                    state.mode = Mode::ConfirmRemove {
                                        id: catalog.id.clone(),
                                        name: catalog.name.clone(),
                                    };
                                }
                                crate::shared::close_on_key(ui);
                            });
                        });
                    });
                    if !catalog.description.is_empty()
                        && trunc(ui, small(&catalog.description, t))
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .clicked()
                    {
                        browse_now = true;
                    }
                    if trunc(ui, small(&catalog.url, t))
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked()
                    {
                        browse_now = true;
                    }
                    if let Some(why) = library
                        .opds
                        .record(&catalog.id)
                        .map(|record| record.last_error.as_str())
                        .filter(|why| !why.is_empty())
                    {
                        let note = format!("Last check failed: {why}");
                        ui.label(RichText::new(note).size(t.text_small).color(t.danger));
                    }
                    ui.add_space(4.0);
                    let line_y = ui.cursor().min.y + 0.5;
                    let span = ui.cursor().min.x..=ui.max_rect().max.x;
                    ui.painter().hline(span, line_y, Stroke::new(1.0, t.line));
                    ui.add_space(5.0);
                    ui.horizontal(|ui| {
                        let caption = egui::Label::new(
                            RichText::new("Auto-download")
                                .size(t.text_small)
                                .color(t.muted),
                        )
                        .sense(Sense::click());
                        if ui
                            .add(caption)
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .clicked()
                        {
                            browse_now = true;
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let mut on = catalog.auto_download;
                            if shared::switch(ui, &mut on, "Auto-download").clicked() {
                                state.mode = Mode::ConfirmToggle {
                                    id: catalog.id.clone(),
                                    name: catalog.name.clone(),
                                    on: !catalog.auto_download,
                                };
                            }
                        });
                    });
                    if spacer > 0.0 {
                        ui.add_space(spacer);
                    }
                });
            });
        });
    let rect = frame.response.rect;
    state.card_h.insert(catalog.id.clone(), rect.height());
    state
        .card_nat
        .insert(catalog.id.clone(), rect.height() - spacer);
    if resp.hovered() || shared::hovering(ui, rect) {
        ui.painter().rect_stroke(
            rect,
            t.radius,
            Stroke::new(1.5, t.accent),
            egui::StrokeKind::Inside,
        );
    }
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &catalog.name));
    if resp.clicked() && !menu_open {
        browse_now = true;
    }
    if browse_now {
        browse(out, &catalog.id);
    }
}

/// One popular pick: add it, or open it straight away.
fn popular_card(
    ui: &mut Ui,
    preset: &mareader_settings::PopularCatalog,
    col_w: f32,
    state: &mut SheetUi,
    t: &Tokens,
    out: &mut Commands,
) {
    let inner_w = (col_w - 24.0).max(60.0);
    let small_h = line_h(ui, &egui::FontId::proportional(t.text_small));
    let key = format!("popular:{}", preset.id);
    let prev_nat = state.card_nat.get(&key).copied().unwrap_or(0.0);
    let spacer = (state.row_h - prev_nat).max(0.0);
    let frame = Frame::new()
        .fill(t.card)
        .stroke(Stroke::new(1.0, t.line))
        .corner_radius(t.radius)
        .inner_margin(Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.vertical(|ui| {
                ui.set_width(inner_w);
                ui.spacing_mut().item_spacing.y = 2.0;
                let _ = trunc(
                    ui,
                    RichText::new(preset.name)
                        .font(theme::medium(14.0))
                        .color(t.ink),
                );
                ui.vertical(|ui| {
                    ui.set_min_height(small_h * 2.0 + 2.0);
                    ui.label(small(preset.blurb, t));
                });
                ui.add_space(4.0);
                ui.separator();
                ui.add_space(4.0);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    // First in sits rightmost: Browse keeps Add company.
                    if quiet(ui, "Browse \u{203a}", t).clicked() {
                        state.pending_browse = Some(mareader_settings::url_key(preset.url));
                        out.push(Sent::Engine(Command::Opds(OpdsAction::AddPopular(
                            preset.id.to_owned(),
                        ))));
                    }
                    if primary(ui, "+ Add", t.accent, t).clicked() {
                        out.push(Sent::Engine(Command::Opds(OpdsAction::AddPopular(
                            preset.id.to_owned(),
                        ))));
                    }
                });
                if spacer > 0.0 {
                    ui.add_space(spacer);
                }
            });
        });
    state
        .card_h
        .insert(key.clone(), frame.response.rect.height());
    state
        .card_nat
        .insert(key, frame.response.rect.height() - spacer);
}

/// The catalog form: name, address, credentials, and the switch.
fn form_view(
    ui: &mut Ui,
    form: &mut Form,
    library: &LibraryState,
    t: &Tokens,
    out: &mut Commands,
) -> Option<Mode> {
    let title = match &form.editing {
        Some(_) => "Edit Catalog",
        None => "Add Catalog",
    };
    if title_bar(ui, title, t).clicked() {
        return Some(Mode::List);
    }
    // A check that just landed decides the save it was started for.
    if form.validating {
        let key = feed_key(&form.catalog(), &form.url);
        if !library.opds.fetching(&key) {
            form.validating = false;
            if library.opds.feed(&key).is_some() {
                save_form(form, out);
                return Some(Mode::List);
            }
            form.error = library
                .opds
                .feed_error(&key)
                .unwrap_or("That address didn't answer with an OPDS feed.")
                .to_owned();
        }
    }
    field(
        ui,
        "Catalog name",
        &mut form.name,
        "e.g. My Library",
        false,
        t,
    );
    field(
        ui,
        "OPDS URL",
        &mut form.url,
        "https://catalog.example/opds",
        false,
        t,
    );
    field(
        ui,
        "Description (optional)",
        &mut form.description,
        "e.g. Books from my home server",
        false,
        t,
    );
    field(ui, "Username (optional)", &mut form.username, "", false, t);
    field(ui, "Password (optional)", &mut form.password, "", true, t);
    shared::checkbox(ui, &mut form.auto_download, "Auto-download new items");
    if form.validating {
        ui.horizontal(|ui| {
            crate::shared::loading_mark::slot(ui, 14.0, t.accent);
            ui.label(small("Checking the catalog…", t));
        });
    }
    if !form.error.is_empty() {
        ui.label(
            RichText::new(&form.error)
                .size(t.text_small)
                .color(t.danger),
        );
    }
    ui.add_space(4.0);
    let mut done = false;
    modal::buttons(ui, |ui| {
        let save = primary(ui, "Save", t.accent, t);
        if save.clicked() && !form.validating && save_clicked(form, library, out) {
            done = true;
        }
        if quiet(ui, "Cancel", t).clicked() {
            done = true;
        }
    });
    done.then_some(Mode::List)
}

/// Save, once the catalog's own feed has answered; true when saved.
fn save_clicked(form: &mut Form, library: &LibraryState, out: &mut Commands) -> bool {
    let catalog = form.catalog();
    if !catalog.usable() {
        form.error = "A name and a valid catalog address are needed.".to_owned();
        return false;
    }
    let key = feed_key(&catalog, &catalog.url);
    if library.opds.feed(&key).is_some() {
        save_form(form, out);
        return true;
    }
    form.error.clear();
    form.validating = true;
    let url = form.url.clone();
    out.push(Sent::Engine(Command::Opds(OpdsAction::FetchFeed {
        catalog,
        url,
    })));
    false
}

/// Writes the form's catalog; the caller returns to the lists.
fn save_form(form: &Form, out: &mut Commands) {
    let act = match &form.editing {
        Some(_) => OpdsAction::EditCatalog(form.catalog()),
        None => OpdsAction::AddCatalog(form.catalog()),
    };
    out.push(Sent::Engine(Command::Opds(act)));
}

/// Asks before automatic downloads switch for one catalog.
fn confirm_toggle(
    ui: &mut Ui,
    id: &str,
    name: &str,
    on: bool,
    t: &Tokens,
    out: &mut Commands,
) -> Option<Mode> {
    let title = if on {
        "Auto-download"
    } else {
        "Stop auto-download"
    };
    if title_bar(ui, title, t).clicked() {
        return Some(Mode::List);
    }
    let body = if on {
        format!(
            "Auto-download from “{name}”?\n\nMareader will check this catalog regularly and \
             download new books into your library. This may download a large number of \
             books, and use a lot of space and data."
        )
    } else {
        format!(
            "Stop auto-download from “{name}”?\n\nNew books will no longer arrive on their \
             own. Books already downloaded stay in your library."
        )
    };
    ui.label(RichText::new(body).color(t.ink));
    ui.add_space(6.0);
    let mut done = false;
    modal::buttons(ui, |ui| {
        let label = if on { "Enable" } else { "Turn off" };
        if primary(ui, label, t.accent, t).clicked() {
            out.push(Sent::Engine(Command::Opds(OpdsAction::SetAutoDownload {
                id: id.to_owned(),
                on,
            })));
            done = true;
        }
        if quiet(ui, "Cancel", t).clicked() {
            done = true;
        }
    });
    done.then_some(Mode::List)
}

/// Asks before one catalog leaves the list.
fn confirm_remove(
    ui: &mut Ui,
    id: &str,
    name: &str,
    t: &Tokens,
    out: &mut Commands,
) -> Option<Mode> {
    if title_bar(ui, "Remove catalog", t).clicked() {
        return Some(Mode::List);
    }
    ui.label(RichText::new(format!(
        "Remove “{name}” from your catalogs?\n\nBooks already in your library stay where \
         they are."
    )));
    ui.add_space(6.0);
    let mut done = false;
    modal::buttons(ui, |ui| {
        if primary(ui, "Remove", t.danger, t).clicked() {
            out.push(Sent::Engine(Command::Opds(OpdsAction::RemoveCatalog(
                id.to_owned(),
            ))));
            done = true;
        }
        if quiet(ui, "Cancel", t).clicked() {
            done = true;
        }
    });
    done.then_some(Mode::List)
}

/// One labelled text field.
fn field(ui: &mut Ui, label: &str, text: &mut String, hint: &str, password: bool, t: &Tokens) {
    ui.label(small(label, t));
    shared::input(text)
        .id(ui.make_persistent_id(("online-field", label)))
        .hint(hint)
        .password(password)
        .show(ui);
}

/// Small muted words.
fn small(text: &str, t: &Tokens) -> RichText {
    RichText::new(text).size(t.text_small).color(t.muted)
}

/// A section heading over the cards.
fn heading(ui: &mut Ui, text: &str, t: &Tokens) {
    ui.label(section_title(text, t));
    ui.add_space(4.0);
}

/// A section heading's words.
fn section_title(text: &str, t: &Tokens) -> RichText {
    RichText::new(text).font(theme::medium(13.5)).color(t.ink)
}

/// One line of words, cut with an ellipsis when the card is narrow.
fn trunc(ui: &mut Ui, text: RichText) -> egui::Response {
    ui.add(
        egui::Label::new(text)
            .wrap_mode(egui::TextWrapMode::Truncate)
            .sense(Sense::click()),
    )
}

/// The height of one typeset line in `font`.
fn line_h(ui: &Ui, font: &egui::FontId) -> f32 {
    let paint = egui::Color32::TRANSPARENT;
    ui.ctx().fonts_mut(|fonts| {
        fonts
            .layout_no_wrap("Ag".into(), font.clone(), paint)
            .size()
            .y
    })
}
