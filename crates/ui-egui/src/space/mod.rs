//! Space: the library's hub and study pages.
//!
//! The engine reads words and marks into rows and tracks the active room;
//! this module draws the hub and each tool's page.

mod ai_notes;
mod card_grid;
mod detail;
mod hub;
mod locateglow;
mod look;
mod note_selection;
mod notes;
mod notes_list;
mod press;
mod rail;
mod rows;
mod selection;
mod sentence;
mod shared;
mod top;

use egui::{Align, Align2, FontId, Layout, Rect, Sense, Ui, UiBuilder, pos2, vec2};
use mareader_engine::space::{self, Filter, NotesFilter, Room, View};
use mareader_library::{BookId, Library};
use mareader_settings::HighlightSettings;

use crate::icons::Icon;
use crate::theme::Tokens;
use crate::ui_command::Commands;

pub use hub::TITLE as HUB_TITLE;
pub use notes::TITLE as NOTES_TITLE;
pub use rows::{open_book, open_sentence};

/// The words page's own label, which tests and the titlebar find it by.
pub const TITLE: &str = "Vocabs";
/// The Export CSV button's label.
pub const EXPORT: &str = "Export CSV";
/// Notes list view's centred column cap.
const LIST_W: f32 = 1040.0;
const MARGIN: f32 = 20.0;
const MAX_W: f32 = 4096.0;
/// The hub's cards keep to this width.
const HUB_W: f32 = 980.0;

/// Which words and notes show, and how; kept while the page is away.
#[derive(Default)]
pub struct SpaceUi {
    pub filter: Filter,
    pub notes: NotesFilter,
    notes_selection: note_selection::Selection,
    notes_selection_filter: Option<NotesFilter>,
    /// Cards in a grid instead of the list, on the Words room.
    pub cards: bool,
    /// Notes keeps its own view choice; defaults to the card redesign.
    pub(crate) notes_cards: Option<bool>,
    /// The row opened to its sentence, by its key.
    open: Option<u128>,
    detail: Option<detail::Detail>,
    /// A CSV export the rail asked for this frame.
    pending_csv: Option<String>,
    lookup: Option<String>,
    selection: selection::Selection,
    selection_filter: Option<(Filter, bool)>,
    reveal: Option<(u128, bool, f64)>,
    note_reveal: Option<(u128, bool, f64)>,
    delete_ai: Option<Vec<(String, Option<String>)>>,
    delete_ticket: Option<mareader_dict::Ticket>,
    delete_error: Option<String>,
}

/// What a page draws from: the library, the room, the reader's colours.
pub struct Source<'a> {
    pub lib: &'a Library,
    pub room: Room,
    pub look: &'a HighlightSettings,
    /// The shared sidebar stands docked beside the page.
    pub docked: bool,
}

impl SpaceUi {
    /// Draws `from`'s room below `top`, filling `ui`.
    pub fn show(&mut self, ui: &mut Ui, from: Source<'_>, top: f32, out: &mut Commands) {
        let t = Tokens::get(ui.ctx());
        let full = ui.max_rect();
        ui.painter().rect_filled(full, 0.0, t.paper);
        let page = Rect::from_min_max(pos2(full.left(), top), full.max);
        match from.room {
            Room::Hub => {
                let col = column(page, page, HUB_W);
                let rect = Rect::from_min_max(pos2(page.left(), page.top() + 30.0), page.max);
                crate::shared::page_scroll(ui, rect, "space-hub", col, t.paper, |ui| {
                    hub::show(ui, from.lib, &t, out);
                });
            }
            Room::Words => self.words(ui, from.lib, page, from.docked, &t, out),
            Room::Notes => self.notes(ui, &from, page, &t, out),
        }
        if from.room != Room::Words {
            self.detail = None;
            self.lookup = None;
        }
        if let Some(detail) = &mut self.detail
            && !detail.show(ui.ctx(), &t, out)
        {
            self.detail = None;
        }
        self.notes_selection.dialog(ui.ctx(), &t, out);
        if let Some(words) = self.selection.dialog(ui.ctx(), from.lib, &t, out) {
            self.delete_ai = Some(words);
        }
    }

    pub fn take_delete_ai(&mut self) -> Option<Vec<(String, Option<String>)>> {
        self.delete_ai.take()
    }

    pub fn set_delete_ticket(&mut self, ticket: mareader_dict::Ticket) {
        self.delete_ticket = Some(ticket);
    }

    pub fn take_delete_error(&mut self) -> Option<String> {
        self.delete_error.take()
    }

    pub fn remember_return(&mut self, row: u128, now: f64) {
        self.reveal = Some((row, true, now + 5.0));
    }

    pub fn remember_note_return(&mut self, row: u128, now: f64) {
        self.note_reveal = Some((row, true, now + 5.0));
    }

    /// Exports current Space filter, layout, and reveal state for persistence.
    pub fn to_stop(&self, room: Room) -> mareader_engine::history::SpaceStop {
        mareader_engine::history::SpaceStop {
            room,
            words: self.filter.clone(),
            notes: self.notes.clone(),
            cards: self.cards,
            notes_cards: self.notes_cards,
            reveal: self
                .reveal
                .map(|(r, _, _)| mareader_engine::history::format_row_key(r)),
            note_reveal: self
                .note_reveal
                .map(|(r, _, _)| mareader_engine::history::format_row_key(r)),
        }
    }

    /// Restores Space filter, layout, and reveal state from a history stop.
    pub fn apply_stop(&mut self, stop: &mareader_engine::history::SpaceStop, now: f64) {
        self.filter = stop.words.clone();
        self.notes = stop.notes.clone();
        self.cards = stop.cards;
        self.notes_cards = stop.notes_cards;
        self.selection = selection::Selection::default();
        self.notes_selection = note_selection::Selection::default();
        self.reveal = stop
            .reveal
            .as_deref()
            .and_then(mareader_engine::history::parse_row_key)
            .map(|r| (r, true, now + 5.0));
        self.note_reveal = stop
            .note_reveal
            .as_deref()
            .and_then(mareader_engine::history::parse_row_key)
            .map(|r| (r, true, now + 5.0));
    }

    /// Whether a non-default filter or sort narrows `room`'s list.
    pub fn rail_filtered(&self, room: Room) -> bool {
        let f = &self.filter;
        match room {
            Room::Words => {
                f.book.is_some()
                    || !f.text.is_empty()
                    || !f.levels.is_empty()
                    || f.by.is_some()
                    || f.meaning_by.is_some()
                    || f.pos.is_some()
                    || f.tab != Default::default()
                    || f.scope != Default::default()
                    || f.group != Default::default()
                    || f.sort != Default::default()
            }
            Room::Notes => {
                let n = &self.notes;
                n.book.is_some()
                    || !n.text.is_empty()
                    || n.kept != Default::default()
                    || n.sort != Default::default()
                    || !n.grouped
            }
            Room::Hub => false,
        }
    }

    pub fn escape(&mut self, _ctx: &egui::Context, room: Room) -> bool {
        if room == Room::Notes {
            if self.notes_selection.escape() {
                return true;
            }
            return false;
        }
        if self.selection.deleting() {
            return self.selection.escape();
        }
        if let Some(detail) = &mut self.detail {
            detail.close();
            return true;
        }
        self.selection.escape()
    }

    pub fn take_lookup(&mut self) -> Option<String> {
        self.lookup.take()
    }

    pub fn set_lookup_ticket(&mut self, ticket: mareader_dict::Ticket) {
        if let Some(detail) = &mut self.detail {
            detail.ticket(ticket);
        }
    }

    pub fn receive(&mut self, replies: &[mareader_dict::Reply]) -> bool {
        let mut changed = false;
        if let Some(reply) = replies
            .iter()
            .find(|r| Some(r.ticket) == self.delete_ticket)
        {
            self.delete_ticket = None;
            self.delete_error = reply.failed.clone();
            changed = reply.failed.is_none();
        }
        if let Some(detail) = &mut self.detail {
            for reply in replies {
                detail.receive(reply);
            }
        }
        changed
    }

    /// Shows only `book` in `room`, every chip and search let go.
    pub fn focus(&mut self, room: Room, book: BookId) {
        let book = Some(book);
        if room == Room::Notes {
            self.notes = NotesFilter {
                book,
                ..NotesFilter::default()
            };
            return;
        }
        // How the rows are laid out stays; what they're narrowed to goes.
        let old = std::mem::take(&mut self.filter);
        self.filter = Filter {
            book,
            group: old.group,
            sort: old.sort,
            scope: old.scope,
            ..Filter::default()
        };
    }

    /// The words page: rail, fixed deck, then its column in the page scroll.
    fn words(
        &mut self,
        ui: &mut Ui,
        lib: &Library,
        page: Rect,
        docked: bool,
        t: &Tokens,
        out: &mut Commands,
    ) {
        let key = (self.filter.clone(), self.cards);
        if self
            .selection_filter
            .as_ref()
            .is_some_and(|old| old != &key)
        {
            self.selection = selection::Selection::default();
        }
        self.selection_filter = Some(key);
        if self
            .reveal
            .as_ref()
            .is_some_and(|r| ui.ctx().input(|i| i.time) > r.2)
        {
            self.reveal = None;
        }
        let view = space::view(lib, &self.filter);
        let col = column(page, page, MAX_W);
        let mut picked = None;
        let mut below = col.bottom();
        // Fixed deck in the column; the scroll under it spans the page.
        ui.scope_builder(down(col), |ui| {
            self.command_deck(ui, &view, !docked, t);
            self.selection.toolbar(ui, self.filter.scope, t);
            below = ui.cursor().min.y.min(col.bottom());
        });
        let scroll_rect = Rect::from_min_max(
            pos2(page.left(), below),
            pos2(page.right(), page.bottom().max(below)),
        );
        let height = scroll_rect.height();
        ui.scope_builder(
            UiBuilder::new()
                .max_rect(scroll_rect)
                .layout(Layout::top_down(Align::Min)),
            |ui| {
                let body = egui::ScrollArea::vertical()
                    .id_salt("space-page")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let top = ui.cursor().min.y;
                        let rect = Rect::from_min_max(
                            pos2(col.left(), top),
                            pos2(col.right(), top + height),
                        );
                        let mut colui = ui.new_child(
                            UiBuilder::new()
                                .max_rect(rect)
                                .layout(Layout::top_down(Align::Min)),
                        );
                        colui.set_width(colui.available_width());
                        let scope = self.filter.scope;
                        let shown = rows::Shown {
                            cards: self.cards,
                            columns: None,
                            width: col.width(),
                            filter: &mut self.filter,
                            open: &mut self.open,
                            picked: &mut picked,
                            selection: &mut self.selection,
                            scope,
                            reveal: &mut self.reveal,
                        };
                        rows::show(&mut colui, &view, shown, t, out);
                        colui.add_space(12.0);
                        // Advance it, or scroll sees no content.
                        let extent = colui.min_rect();
                        ui.advance_cursor_after_rect(extent);
                    });
                crate::shared::scroll_fades(ui, &body, t.paper);
            },
        );
        if let Some((row, _rect)) = picked {
            let row = space::detail_row(lib, row);
            let history = space::history(lib, &row);
            let detail = detail::Detail::new(row, history);
            self.lookup = Some(detail.word().to_owned());
            self.detail = Some(detail);
            ui.ctx().request_repaint();
        }
    }

    /// The notes page: the books down the rail, then its column.
    fn notes(
        &mut self,
        ui: &mut Ui,
        from: &Source<'_>,
        page: Rect,
        t: &Tokens,
        out: &mut Commands,
    ) {
        if self.notes_selection_filter.as_ref() != Some(&self.notes) {
            self.notes_selection = note_selection::Selection::default();
            self.notes_selection_filter = Some(self.notes.clone());
        }
        if self
            .note_reveal
            .as_ref()
            .is_some_and(|r| ui.ctx().input(|i| i.time) > r.2)
        {
            self.note_reveal = None;
        }
        let view = space::notes(from.lib, &self.notes);
        let filtered = self.rail_filtered(Room::Notes);
        let cards_mode = self.notes_cards.get_or_insert(true);
        let cap = match *cards_mode {
            true => MAX_W,
            false => LIST_W,
        };
        let col = column(page, page, cap);
        let mut below = col.bottom();
        ui.scope_builder(down(col), |ui| {
            notes::controls(ui, &view, &mut self.notes, cards_mode, t);
            if !from.docked && filtered {
                notes_pills(ui, &mut self.notes, &view, t);
            }
            ui.add_space(4.0);
            below = ui.cursor().min.y.min(col.bottom());
        });
        let rect = Rect::from_min_max(
            pos2(page.left(), below),
            pos2(page.right(), page.bottom().max(below)),
        );
        crate::shared::page_scroll(ui, rect, "space-notes", col, t.paper, |ui| {
            notes::column(
                ui,
                (&view, &mut self.notes),
                (from.look, *cards_mode),
                &mut self.notes_selection,
                &mut self.note_reveal,
                t,
                out,
            );
            ui.add_space(MARGIN);
        });
    }

    /// The shared sidebar's body: this room's rail in its own scroll.
    pub fn rail_body(&mut self, ui: &mut Ui, lib: &Library, room: Room) -> bool {
        let t = Tokens::get(ui.ctx());
        match room {
            Room::Hub => false,
            Room::Notes => {
                egui::ScrollArea::vertical()
                    .id_salt("space-rail")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        padded(ui, 14.0, |ui| {
                            let view = space::notes(lib, &self.notes);
                            notes_rail(ui, &view, &mut self.notes, &t);
                        });
                    });
                true
            }
            Room::Words => {
                let view = space::view(lib, &self.filter);
                egui::ScrollArea::vertical()
                    .id_salt("space-rail")
                    .auto_shrink([false, false])
                    .max_height((ui.available_height() - EXPORT_FOOTER).max(0.0))
                    .show(ui, |ui| {
                        padded(ui, 14.0, |ui| rail::show(ui, &view, &mut self.filter, &t));
                    });
                padded(ui, 0.0, |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    rail::rule(ui, &t);
                    ui.add_space(10.0);
                    if rail::export(ui, &t) {
                        self.pending_csv = Some(space::csv(&view));
                    }
                    ui.add_space(16.0);
                });
                true
            }
        }
    }

    /// A CSV the rail asked to save, once.
    pub fn take_pending_csv(&mut self) -> Option<String> {
        self.pending_csv.take()
    }

    fn command_deck(&mut self, ui: &mut Ui, view: &View, folded: bool, t: &Tokens) {
        ui.add_space(8.0);
        ui.spacing_mut().item_spacing.y = 4.0;
        ui.horizontal(|ui| {
            top::search(ui, &mut self.filter);
            top::view_switch(ui, &mut self.cards);
        });
        ui.horizontal(|ui| {
            top::tabs(ui, view, &mut self.filter, t);
            if view.stats.answered > 0 {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    look::quiet(
                        ui,
                        &format!("First try {}%", view.stats.first_try_percent()),
                        t.text_small,
                        t,
                    );
                });
            }
        });
        if folded && self.rail_filtered(Room::Words) {
            words_pills(ui, &mut self.filter, view, t);
        }
    }
}

/// One removable filter chip; true when its × is clicked.
fn pill(ui: &mut Ui, label: &str, t: &Tokens) -> bool {
    ui.horizontal(|ui| {
        look::tag(ui, label, (t.ink, t.card), 10.0);
        crate::shared::small_icon_button(ui, Icon::Close, &format!("Clear filter {label}"))
            .clicked()
    })
    .inner
}

/// The words page's active filters as chips, while its rail is folded.
fn words_pills(ui: &mut Ui, filter: &mut Filter, view: &View, t: &Tokens) {
    use mareader_library::{LearnedBy, MeaningBy};
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        if !filter.text.is_empty() && pill(ui, &format!("“{}”", filter.text), t) {
            filter.text.clear();
        }
        if let Some(book) = filter.book {
            let name = view
                .books
                .iter()
                .find(|s| s.id == book)
                .map_or_else(|| "One book".to_owned(), |s| look::title(&s.title));
            if pill(ui, &name, t) {
                filter.book = None;
            }
        }
        for level in filter.levels.clone() {
            if pill(ui, mareader_cefr::label(level), t) {
                filter.levels.retain(|b| *b != level);
            }
        }
        if let Some(pos) = filter.pos.clone()
            && pill(ui, &pos, t)
        {
            filter.pos = None;
        }
        if let Some(by) = filter.by
            && pill(
                ui,
                match by {
                    LearnedBy::Proactive => "Cards",
                    LearnedBy::Reactive => "Recall",
                },
                t,
            )
        {
            filter.by = None;
        }
        if let Some(by) = filter.meaning_by
            && pill(
                ui,
                match by {
                    MeaningBy::Dictionary => "Dictionary",
                    MeaningBy::Ai => "AI",
                },
                t,
            )
        {
            filter.meaning_by = None;
        }
        if filter.scope != space::Scope::Books && pill(ui, filter.scope.label(), t) {
            filter.scope = space::Scope::Books;
        }
        if filter.group != space::Group::Book && pill(ui, filter.group.label(), t) {
            filter.group = space::Group::Book;
        }
        if filter.sort != space::Sort::Recent && pill(ui, space::Sort::label(filter.sort), t) {
            filter.sort = space::Sort::Recent;
        }
    });
}

/// The notes page's active filters as chips, while its rail is folded.
fn notes_pills(ui: &mut Ui, filter: &mut NotesFilter, view: &space::NotesView, t: &Tokens) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        if !filter.text.is_empty() && pill(ui, &format!("“{}”", filter.text), t) {
            filter.text.clear();
        }
        if let Some(book) = filter.book {
            let name = view
                .books
                .iter()
                .find(|s| s.id == book)
                .map_or_else(|| "One book".to_owned(), |s| look::title(&s.title));
            if pill(ui, &name, t) {
                filter.book = None;
            }
        }
        if filter.kept != space::Kept::All && pill(ui, filter.kept.label(), t) {
            filter.kept = space::Kept::All;
        }
        if filter.sort != space::NotesSort::Newest && pill(ui, filter.sort.label(), t) {
            filter.sort = space::NotesSort::Newest;
        }
        if !filter.grouped && pill(ui, "Ungrouped", t) {
            filter.grouped = true;
        }
    });
}

/// The notes room's rail: books, type, sort, and grouping.
fn notes_rail(ui: &mut Ui, view: &space::NotesView, filter: &mut NotesFilter, t: &Tokens) {
    ui.spacing_mut().item_spacing.y = 10.0;
    look::caption(ui, "Books", t);
    rail::books(ui, (&view.books, view.total), &mut filter.book, t);
    rail::rule(ui, t);
    look::caption(ui, "View", t);
    rail::field_row(ui, "Type", t, |ui| {
        let width = ui.available_width();
        let types: Vec<_> = space::Kept::ALL
            .iter()
            .map(|k| (*k, k.label().to_owned()))
            .collect();
        crate::dropdown::select(
            ui,
            egui::Id::unique("space-notes-kept"),
            filter.kept.label(),
            width,
            &mut filter.kept,
            &types,
        )
        .accessible_name("Note type");
    });
    rail::field_row(ui, "Sort", t, |ui| {
        let width = ui.available_width();
        let sorts: Vec<_> = space::NotesSort::ALL
            .iter()
            .map(|s| (*s, s.label().to_owned()))
            .collect();
        crate::dropdown::select(
            ui,
            egui::Id::unique("space-notes-sort"),
            filter.sort.label(),
            width,
            &mut filter.sort,
            &sorts,
        )
        .accessible_name("Notes sort");
    });
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        let (rect, _) = ui.allocate_exact_size(vec2(96.0, 34.0), Sense::hover());
        ui.painter().text(
            rect.left_center(),
            Align2::LEFT_CENTER,
            "Group by book",
            FontId::proportional(t.text_small),
            t.muted,
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            crate::shared::switch(ui, &mut filter.grouped, "Group by book");
        });
    });
    ui.add_space(16.0);
}

/// `body` inset 14px from both rail edges, `top` from its top.
fn padded(ui: &mut Ui, top: f32, body: impl FnOnce(&mut Ui)) {
    ui.add_space(top);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.add_space(14.0);
        ui.vertical(|ui| {
            ui.set_max_width((ui.available_width() - 14.0).max(0.0));
            body(ui);
        });
    });
}

/// The pinned Export footer's height: rule, gap, button, bottom pad.
const EXPORT_FOOTER: f32 = 13.0 + 10.0 + 38.0 + 16.0 + 12.0;

/// A column at most `max` wide, centred in `main`, from below `page`'s top.
fn column(page: Rect, main: Rect, max: f32) -> Rect {
    let width = (main.width() - 2.0 * MARGIN).clamp(0.0, max);
    let left = main.center().x - width / 2.0;
    let top = page.top();
    let bottom = page.bottom().max(top + 12.0);
    Rect::from_min_max(pos2(left, top + 28.0), pos2(left + width, bottom))
}

/// A top-down area filling `rect`.
fn down(rect: Rect) -> UiBuilder {
    UiBuilder::new()
        .max_rect(rect)
        .layout(Layout::top_down(Align::Min))
}
