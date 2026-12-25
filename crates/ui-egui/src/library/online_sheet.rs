//! The online library sheet: catalogs, popular picks, and the catalog form.

use std::collections::HashMap;

use egui::epaint::tessellator::path::rounded_rectangle;
use egui::epaint::{CornerRadiusF32, RoundedRect};
use egui::scroll_area::{DragScroll, ScrollSource};
use egui::{
    Align, CornerRadius, Frame, Id, Layout, Margin, Popup, PopupCloseBehavior, Rect, RichText,
    ScrollArea, Sense, Stroke, Ui, UiBuilder, pos2, vec2,
};
use mareader_choreo::Ease;
use mareader_engine::library::State as LibraryState;
use mareader_settings::{Catalog, DESCRIPTION_MAX, OpdsSettings, POPULAR};

use crate::icons::Icon;
use crate::modal::{self, primary, quiet, secondary, title_bar};
use crate::shared;
use crate::shared::drag_grid::{Dwell, DwellStep, HOLE_DWELL, Hole, Springs};
use crate::theme::{self, Tokens};
use crate::ui_command::{Commands, Sent};
use crate::z_order::{self, Tier};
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

/// A catalog being carried: its hole among the rest, and the grab.
#[derive(Clone)]
struct SheetLift {
    id: String,
    hole: Hole,
    rest: Dwell<usize>,
    /// Where the pointer grabbed the card, from its corner.
    offset: egui::Vec2,
    /// The card's size as lifted.
    size: egui::Vec2,
}

/// A dropped card easing home, over the slot it opened.
#[derive(Clone)]
struct SheetSettle {
    /// Card named.
    id: String,
    /// Slot it lands in, counted among the rest.
    at: usize,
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
    /// The catalog being carried, if any.
    lift: Option<SheetLift>,
    /// A dropped card still easing into its slot, if any.
    settle: Option<SheetSettle>,
    /// Row heights at the grab, kept while a card is carried.
    frozen_rows: Option<Vec<f32>>,
    /// Last natural row heights: the next grab's frozen size.
    natural_rows: Vec<f32>,
    /// Card springs toward their slots, as in the library grid.
    springs: Springs<String>,
    /// Card pressed by the pointer, with where it was grabbed. The
    /// sheet reads presses from the event stream itself: inside the
    /// modal, egui's own press routing loses them to the dialog.
    pressing: Option<(String, egui::Pos2)>,
    /// Rects of the cards' own controls (menu, switch, caption):
    /// a press there never starts a card drag or click.
    press_blocks: Vec<Rect>,
    /// Card whose press just ended without a drag: it opens.
    clicked_card: Option<String>,
    /// This frame's catalog card rects, in list order.
    card_rects: Vec<(String, Rect)>,
    /// Last frame's card rects: presses read these while the
    /// current frame's are still being laid down.
    prev_rects: Vec<(String, Rect)>,
    /// Last frame's slot rects: the hole's aim reads their targets.
    prev_slots: Vec<Rect>,
    /// Last frame's rest ids: every catalog but the held one.
    prev_rest: Vec<String>,
    /// The catalog grid's origin last frame, on screen.
    origin: egui::Pos2,
}

/// The sheet over the page: catalogs first, then the form or an asking.
pub(super) fn show(
    ui: &mut Ui,
    library: &LibraryState,
    catalogs: &OpdsSettings,
    margin: f32,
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
            close = list(ui, &mut state, library, catalogs, margin, t, out);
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

/// The lists: my catalogs, then the popular picks. The scroll bleeds
/// into the dialog margin (bar 2pt inside the card's edge, wheel over
/// the margins); the column keeps the header's range, clear of the
/// bar, and the host registers only the height, never the bleed.
fn list(
    ui: &mut Ui,
    state: &mut SheetUi,
    library: &LibraryState,
    catalogs: &OpdsSettings,
    margin: f32,
    t: &Tokens,
    out: &mut Commands,
) -> bool {
    let close = title_bar(ui, "Online Library", t).clicked();
    ui.label(small("Browse and download books from online catalogs", t));
    ui.add_space(12.0);
    // Scrolls at the room cap; shorter lists shrink the card to fit.
    let body_h = (crate::modal::room(ui.ctx()).y - 120.0).max(160.0);
    let inner = ui.max_rect();
    let below = ui.cursor().min.y.min(inner.bottom());
    const BAR_GAP: f32 = 2.0;
    let scroll_rect = Rect::from_min_max(
        pos2(inner.left() - margin, below),
        pos2(
            inner.right() + margin - BAR_GAP,
            (below + body_h).min(inner.bottom().max(below)),
        ),
    );
    let mut host = ui.new_child(
        UiBuilder::new()
            .max_rect(scroll_rect)
            .layout(Layout::top_down(Align::Min)),
    );
    // Cards drag to reorder; the wheel and the bar still scroll.
    ScrollArea::vertical()
        .scroll_source(ScrollSource {
            drag: DragScroll::Never,
            ..Default::default()
        })
        .max_height(body_h)
        .auto_shrink([false, true])
        .show(&mut host, |ui| {
            let top = ui.cursor().min.y;
            let rect =
                Rect::from_min_max(pos2(inner.left(), top), pos2(inner.right(), top + body_h));
            let mut colui = ui.new_child(
                UiBuilder::new()
                    .max_rect(rect)
                    .layout(Layout::top_down(Align::Min)),
            );
            colui.set_width(colui.available_width());
            catalog_body(&mut colui, state, library, catalogs, t, out);
            // Advance it, or scroll sees no content.
            let extent = colui.min_rect();
            ui.advance_cursor_after_rect(extent);
        });
    let extent = Rect::from_min_max(
        pos2(inner.left(), below),
        pos2(inner.right(), scroll_rect.bottom()),
    );
    ui.advance_cursor_after_rect(extent);
    close
}

/// Catalogs, then popular picks, in the sheet's column.
fn catalog_body(
    ui: &mut Ui,
    state: &mut SheetUi,
    library: &LibraryState,
    catalogs: &OpdsSettings,
    t: &Tokens,
    out: &mut Commands,
) {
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
    state.prev_rects = std::mem::take(&mut state.card_rects);
    let alive = |id: &str| catalogs.catalogs.iter().any(|saved| saved.id == id);
    if state.lift.as_ref().is_some_and(|lift| !alive(&lift.id)) {
        state.lift = None;
    }
    if state
        .settle
        .as_ref()
        .is_some_and(|settle| !alive(&settle.id))
    {
        state.settle = None;
    }
    if state.lift.is_none() && state.settle.is_none() {
        state.frozen_rows = None;
    }
    if state.pressing.as_ref().is_some_and(|(id, _)| !alive(id)) {
        state.pressing = None;
    }
    state.clicked_card = None;
    track_presses(ui, state, out);
    state.press_blocks.clear();
    let (cols, col_w) = grid_cols(ui);
    let dt = ui.input(|i| i.stable_dt).min(0.1);
    let shape = ((cols as u64) << 32) | (col_w.round() as u64);
    state
        .springs
        .begin(shape, dt, crate::motion::enabled(ui.ctx()));
    catalog_grid(ui, state, library, catalogs, t, out);
    if state.springs.end() {
        ui.ctx().request_repaint();
    }
    ghost(ui, state, catalogs, t);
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
}

/// The narrowest whole catalog card; below two of them, one column.
const MIN_CARD_W: f32 = 280.0;
/// The gap between catalog cards, across and down.
const CARD_GAP: f32 = 12.0;
/// Catalog-card hover fade: long enough to hide hand-offs between cards.
const CARD_HOVER_SECS: f32 = 0.12;

/// Columns and card width the sheet's width affords.
fn grid_cols(ui: &Ui) -> (usize, f32) {
    let avail = ui.available_width();
    let cols = if avail + CARD_GAP >= 2.0 * (MIN_CARD_W + CARD_GAP) {
        2
    } else {
        1
    };
    let col_w = ((avail - CARD_GAP * (cols - 1) as f32) / cols as f32).max(60.0);
    (cols, col_w)
}

/// Strict pairs: a lone card keeps one column, left aligned.
fn card_grid(ui: &mut Ui, heights: &[f32], mut card: impl FnMut(&mut Ui, usize, f32, f32)) {
    let count = heights.len();
    if count == 0 {
        return;
    }
    let gap = CARD_GAP;
    let (cols, col_w) = grid_cols(ui);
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

/// The catalogs as slots: a held card opens a hole, the rest ease around it.
fn catalog_grid(
    ui: &mut Ui,
    state: &mut SheetUi,
    library: &LibraryState,
    catalogs: &OpdsSettings,
    t: &Tokens,
    out: &mut Commands,
) {
    if catalogs.catalogs.is_empty() {
        return;
    }
    let (cols, col_w) = grid_cols(ui);
    let rest: Vec<String> = catalogs
        .catalogs
        .iter()
        .map(|saved| saved.id.clone())
        .filter(|id| {
            state.lift.as_ref().is_none_or(|lift| &lift.id != id)
                && state.settle.as_ref().is_none_or(|settle| &settle.id != id)
        })
        .collect();
    let mut slots: Vec<Option<String>> = rest.iter().cloned().map(Some).collect();
    let hole_at = state
        .lift
        .as_ref()
        .map(|lift| lift.hole.at)
        .or_else(|| state.settle.as_ref().map(|settle| settle.at));
    if let Some(at) = hole_at {
        slots.insert(at.min(slots.len()), None);
    }
    // Row height is its tallest card; the hole borrows the held card's.
    let height_of = |id: &str| {
        state
            .card_nat
            .get(id)
            .copied()
            .filter(|h| *h > 0.0)
            .or_else(|| state.card_h.get(id).copied().filter(|h| *h > 0.0))
            .unwrap_or(96.0)
    };
    let rows = slots.len().div_ceil(cols);
    let mut row_hs: Vec<f32> = Vec::with_capacity(rows);
    for row in 0..rows {
        let mut h = 0.0f32;
        for id in slots.iter().skip(row * cols).take(cols).flatten() {
            h = h.max(height_of(id));
        }
        if h == 0.0 {
            h = state
                .lift
                .as_ref()
                .map(|lift| height_of(&lift.id))
                .or_else(|| state.settle.as_ref().map(|settle| height_of(&settle.id)))
                .unwrap_or(96.0);
        }
        row_hs.push(h);
    }
    if let Some(held) = state.frozen_rows.clone().filter(|held| held.len() == rows) {
        row_hs = held;
    } else {
        state.natural_rows.clone_from(&row_hs);
    }
    let total = row_hs.iter().sum::<f32>() + CARD_GAP * rows as f32;
    let avail = ui.available_width();
    let (block, _) = ui.allocate_exact_size(vec2(avail, total), Sense::hover());
    let origin = block.min;
    state.origin = origin;
    state.prev_rest = rest;
    let mut targets: Vec<Rect> = Vec::with_capacity(slots.len());
    let mut y = origin.y;
    for &row_h in &row_hs {
        for col in 0..cols {
            if targets.len() >= slots.len() {
                break;
            }
            let at = pos2(origin.x + col as f32 * (col_w + CARD_GAP), y);
            targets.push(Rect::from_min_size(at, vec2(col_w, row_h)));
        }
        y += row_h + CARD_GAP;
    }
    state.prev_slots = targets.clone();
    for (i, (slot, target)) in slots.iter().zip(&targets).enumerate() {
        match slot {
            None => {
                let p = ui.painter();
                p.rect_filled(*target, t.radius, t.hover.gamma_multiply(0.6));
                let mut edge = Vec::new();
                rounded_rectangle(
                    &mut edge,
                    RoundedRect::new(target.shrink(0.5), CornerRadiusF32::same(t.radius)),
                );
                if let Some(&start) = edge.first() {
                    edge.push(start);
                }
                p.extend(egui::Shape::dashed_line(
                    &edge,
                    Stroke::new(1.0, t.muted.gamma_multiply(0.55)),
                    6.0,
                    5.0,
                ));
                // The dropped card rides home over its dashed slot.
                if let Some(settle) = state.settle.clone()
                    && settle.at == i
                    && let Some(catalog) =
                        catalogs.catalogs.iter().find(|saved| saved.id == settle.id)
                {
                    let goal = target.min.to_vec2() - origin.to_vec2();
                    let at = state.springs.place(&settle.id, goal);
                    let rect = Rect::from_min_size(origin + at, target.size());
                    card_at(ui, catalog, rect, library, state, t, out);
                    if at == goal {
                        state.settle = None;
                    }
                }
            }
            Some(id) => {
                let Some(catalog) = catalogs.catalogs.iter().find(|saved| &saved.id == id) else {
                    continue;
                };
                let at = state
                    .springs
                    .place(id, target.min.to_vec2() - origin.to_vec2());
                let rect = Rect::from_min_size(origin + at, target.size());
                card_at(ui, catalog, rect, library, state, t, out);
            }
        }
    }
}

/// One catalog card in a child ui over `rect`, where its spring put it.
fn card_at(
    ui: &mut Ui,
    catalog: &Catalog,
    rect: Rect,
    library: &LibraryState,
    state: &mut SheetUi,
    t: &Tokens,
    out: &mut Commands,
) {
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect)
            .layout(Layout::top_down(Align::Min)),
    );
    catalog_card(&mut child, catalog, rect, library, state, t, out);
}

/// One saved catalog: name and menu, its note and address, its switch row.
/// The grip at the title's left is always there: press and drag reorders.
fn catalog_card(
    ui: &mut Ui,
    catalog: &Catalog,
    card_rect: Rect,
    library: &LibraryState,
    state: &mut SheetUi,
    t: &Tokens,
    out: &mut Commands,
) {
    let inner_w = (card_rect.width() - 24.0).max(60.0);
    const GRIP_W: f32 = 24.0;
    let mut browse_now = false;
    let mut menu_open = false;
    // Card click under its controls; presses read in `track_presses` (`list`).
    let resp = ui.interact(
        card_rect,
        Id::unique(("online-catalog-card", catalog.id.clone())),
        Sense::click(),
    );
    // Whole-rect hover: labels and controls never steal the card's hover.
    let suppressed = state.lift.is_some() || state.settle.is_some() || Popup::is_any_open(ui.ctx());
    let hovered = !suppressed && shared::hovering(ui, card_rect);
    let mut grip_hovered = false;
    let hover_k = shared::engine::follow_bool_with(
        ui.ctx(),
        resp.id.with("hover"),
        hovered,
        CARD_HOVER_SECS,
        Ease::InOut,
    );
    let prev_nat = state.card_nat.get(&catalog.id).copied().unwrap_or(0.0);
    let spacer = (card_rect.height() - prev_nat).max(0.0);
    let fill = t.card.lerp_to_gamma(t.hover, 0.6 * hover_k);
    let edge = t.line.lerp_to_gamma(t.muted, 0.45 * hover_k);
    let painter = ui.painter();
    painter.rect_filled(card_rect, t.radius, fill);
    painter.rect_stroke(
        card_rect,
        t.radius,
        Stroke::new(1.0, edge),
        egui::StrokeKind::Inside,
    );
    let frame = Frame::new()
        .inner_margin(Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.vertical(|ui| {
                ui.set_width(inner_w);
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.push_id(catalog.id.clone(), |ui| {
                    ui.horizontal(|ui| {
                        let name_h = line_h(ui, &theme::medium(14.0));
                        let name_w =
                            (inner_w - t.control - GRIP_W - ui.spacing().item_spacing.x - 8.0)
                                .max(40.0);
                        let (grip_rect, grip_resp) =
                            ui.allocate_exact_size(vec2(GRIP_W, name_h), Sense::hover());
                        let grip_resp = grip_resp.on_hover_text("Drag to reorder");
                        grip_hovered = grip_resp.hovered();
                        let dot = t.muted.lerp_to_gamma(t.ink, hover_k);
                        for dx in [-4.0, 4.0] {
                            for dy in [-5.0, 0.0, 5.0] {
                                let at = grip_rect.center() + vec2(dx, dy);
                                ui.painter().circle_filled(at, 1.6, dot);
                            }
                        }
                        ui.allocate_ui(vec2(name_w, name_h), |ui| {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(&catalog.name)
                                        .font(theme::medium(14.0))
                                        .color(t.ink),
                                )
                                .wrap_mode(egui::TextWrapMode::Truncate)
                                .sense(Sense::empty())
                                .selectable(false),
                            );
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let menu_id = Id::unique(("online-card-menu", catalog.id.clone()));
                            let open = Popup::is_id_open(ui.ctx(), menu_id);
                            menu_open = open;
                            let kebab =
                                shared::icon_button(ui, Icon::More, "Catalog options", open);
                            state.press_blocks.push(kebab.rect);
                            let popup = Popup::from_toggle_button_response(&kebab)
                                .id(menu_id)
                                .sense(shared::POPUP_SENSE)
                                .close_behavior(PopupCloseBehavior::CloseOnClick)
                                .gap(4.0)
                                .width(180.0);
                            shared::popup::show(popup, |ui| {
                                ui.set_width(180.0);
                                ui.spacing_mut().item_spacing.y = 2.0;
                                let edit = shared::menu_row(ui, Icon::Rename, "Edit", None, false);
                                state.press_blocks.push(edit.rect);
                                if edit.clicked() {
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
                                let remove = shared::menu_row_danger(ui, Icon::Remove, "Remove");
                                state.press_blocks.push(remove.rect);
                                if remove.clicked() {
                                    state.mode = Mode::ConfirmRemove {
                                        id: catalog.id.clone(),
                                        name: catalog.name.clone(),
                                    };
                                }
                                crate::shared::close_on_key(ui);
                            });
                        });
                    });
                    // Note fronts the card; address stands in without one.
                    if catalog.description.is_empty() {
                        trunc(ui, small(&catalog.url, t));
                    } else {
                        trunc(ui, small(&catalog.description, t));
                    }
                    if let Some(why) = library
                        .opds
                        .record(&catalog.id)
                        .map(|record| record.last_error.as_str())
                        .filter(|why| !why.is_empty())
                    {
                        let note = format!("Last check failed: {why}");
                        ui.add(
                            egui::Label::new(
                                RichText::new(note).size(t.text_small).color(t.danger),
                            )
                            .sense(Sense::empty())
                            .selectable(false),
                        );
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
                        .sense(Sense::click())
                        .selectable(false);
                        let caption_resp = ui
                            .add(caption)
                            .on_hover_cursor(egui::CursorIcon::PointingHand);
                        state.press_blocks.push(caption_resp.rect);
                        if caption_resp.clicked() {
                            browse_now = true;
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let mut on = catalog.auto_download;
                            let switch_resp = shared::switch(ui, &mut on, "Auto-download");
                            state.press_blocks.push(switch_resp.rect);
                            if switch_resp.clicked() {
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
    state.card_rects.push((catalog.id.clone(), card_rect));
    let dragging = state
        .lift
        .as_ref()
        .is_some_and(|lift| lift.id == catalog.id);
    if dragging {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
    } else if grip_hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
    } else if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &catalog.name));
    if resp.clicked() && !menu_open {
        browse_now = true;
    }
    if state.clicked_card.as_deref() == Some(catalog.id.as_str()) {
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
        None,
        t,
    );
    field(
        ui,
        "OPDS URL",
        &mut form.url,
        "https://catalog.example/opds",
        false,
        None,
        t,
    );
    field(
        ui,
        "Description (optional)",
        &mut form.description,
        "e.g. Books from my home server",
        false,
        Some(DESCRIPTION_MAX),
        t,
    );
    field(
        ui,
        "Username (optional)",
        &mut form.username,
        "",
        false,
        None,
        t,
    );
    field(
        ui,
        "Password (optional)",
        &mut form.password,
        "",
        true,
        None,
        t,
    );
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

/// One labelled text field; `limit` caps its characters when given.
fn field(
    ui: &mut Ui,
    label: &str,
    text: &mut String,
    hint: &str,
    password: bool,
    limit: Option<usize>,
    t: &Tokens,
) {
    ui.label(small(label, t));
    let mut input = shared::input(text)
        .id(ui.make_persistent_id(("online-field", label)))
        .hint(hint)
        .label(label)
        .password(password);
    if let Some(limit) = limit {
        input = input.char_limit(limit);
    }
    input.show(ui);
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
/// No press sense of its own: the card under it takes clicks and drags.
fn trunc(ui: &mut Ui, text: RichText) -> egui::Response {
    // Passive words: the card under them takes the pointer.
    ui.add(
        egui::Label::new(text)
            .wrap_mode(egui::TextWrapMode::Truncate)
            .sense(Sense::empty())
            .selectable(false),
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

/// The slot a drop at `p` opens: the first slot whose middle the
/// pointer has not passed, row by row.
fn drop_index(slots: &[Rect], p: egui::Pos2) -> usize {
    for (i, r) in slots.iter().enumerate() {
        if p.y < r.top() {
            return i;
        }
        if p.y <= r.bottom() && p.x < r.center().x {
            return i;
        }
    }
    slots.len()
}

/// The rest index a point at `p` aims the hole at, among the rest.
fn aim_rest(state: &SheetUi, p: egui::Pos2, lift: &SheetLift) -> usize {
    let raw = drop_index(&state.prev_slots, p);
    let ins = held_inside(&state.prev_slots, p, lift.hole.at, raw);
    ins.saturating_sub(usize::from(ins > lift.hole.at))
        .min(state.prev_rest.len())
}

/// The insertion a point really asks for: inside the dragged card's
/// row, the aim holds until the pointer is a fifth of a card past
/// the next slot's middle, so grazing a boundary never flip-flops.
fn held_inside(slots: &[Rect], p: egui::Pos2, near: usize, raw: usize) -> usize {
    let Some(here) = slots.get(near) else {
        return raw;
    };
    if raw == near || p.y < here.top() || p.y > here.bottom() {
        return raw;
    }
    let margin = here.width() * 0.2;
    if raw > near {
        let deeper = slots
            .get(near + 1)
            .is_some_and(|slot| p.x >= slot.center().x + margin);
        if deeper { raw } else { near }
    } else {
        let deeper = slots
            .get(near - 1)
            .is_some_and(|slot| p.x <= slot.center().x - margin);
        if deeper { raw } else { near }
    }
}

/// Card presses from the event stream: move a few points to lift,
/// release to drop; an unmoved press opens its card. Presses in
/// `press_blocks` belong to the card's controls; while held, the
/// hole follows the pointer's resting place, as in the library grid.
fn track_presses(ui: &Ui, state: &mut SheetUi, out: &mut Commands) {
    let events = ui.ctx().input(|i| i.events.clone());
    for event in &events {
        let egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            ..
        } = event
        else {
            continue;
        };
        if *pressed {
            if state.press_blocks.iter().any(|rect| rect.contains(*pos)) {
                continue;
            }
            if let Some((id, _)) = state
                .prev_rects
                .iter()
                .find(|(_, rect)| rect.contains(*pos))
            {
                state.pressing = Some((id.clone(), *pos));
            }
        } else if let Some((id, _)) = state.pressing.take() {
            if let Some(lift) = state.lift.take() {
                drop_lift(state, &lift, *pos, out);
            } else if !Popup::is_any_open(ui.ctx())
                && state
                    .prev_rects
                    .iter()
                    .any(|(saved, rect)| *saved == id && rect.contains(*pos))
            {
                state.clicked_card = Some(id);
            }
        }
    }
    if state.lift.is_none()
        && state.settle.is_none()
        && let Some((id, start)) = state.pressing.clone()
        && let Some(p) = ui.ctx().input(|i| i.pointer.interact_pos())
        && (p - start).length() > 6.0
        && let Some(found) = state
            .prev_rects
            .iter()
            .enumerate()
            .find(|(_, (saved, _))| *saved == id)
    {
        let (at, (_, rect)) = found;
        state.lift = Some(SheetLift {
            id: id.clone(),
            hole: Hole {
                at,
                size: 1,
                start: Some(at),
            },
            rest: Dwell::default(),
            offset: start.to_vec2() - rect.min.to_vec2(),
            size: rect.size(),
        });
        if !state.natural_rows.is_empty() {
            state.frozen_rows = Some(state.natural_rows.clone());
        }
    }
    let want = state.lift.as_ref().and_then(|lift| {
        ui.ctx()
            .pointer_latest_pos()
            .map(|p| aim_rest(state, p, lift))
    });
    if let Some(want) = want {
        let now = ui.ctx().input(|i| i.time);
        if let Some(lift) = &mut state.lift {
            match lift.rest.step(Some(want), now, HOLE_DWELL) {
                DwellStep::Ready(at) => lift.hole.at = at,
                DwellStep::Wait(left) => ui.ctx().request_repaint_after_secs(left as f32),
                DwellStep::Idle => {}
            }
        }
    }
}

/// Lets the held card go at `at`: a settle springs it home from
/// the ghost over its slot, and the new order goes out if it moved.
fn drop_lift(state: &mut SheetUi, lift: &SheetLift, at: egui::Pos2, out: &mut Commands) {
    let want = aim_rest(state, at, lift);
    state.springs.seed(
        lift.id.clone(),
        (at - lift.offset).to_vec2() - state.origin.to_vec2(),
    );
    state.settle = Some(SheetSettle {
        id: lift.id.clone(),
        at: want,
    });
    let mut ids = state.prev_rest.clone();
    ids.insert(want.min(ids.len()), lift.id.clone());
    let current: Vec<String> = state
        .prev_rects
        .iter()
        .map(|(saved, _)| saved.clone())
        .collect();
    if ids != current {
        out.push(Sent::Engine(Command::Opds(OpdsAction::ReorderCatalogs(
            ids,
        ))));
    }
}

/// The held card riding the pointer, raised above the sheet.
fn ghost(ui: &Ui, state: &SheetUi, catalogs: &OpdsSettings, t: &Tokens) {
    let Some(lift) = &state.lift else {
        return;
    };
    let Some(pointer) = ui.ctx().pointer_latest_pos() else {
        return;
    };
    let Some(catalog) = catalogs.catalogs.iter().find(|saved| saved.id == lift.id) else {
        return;
    };
    ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
    let rect = Rect::from_min_size(pointer - lift.offset, lift.size);
    let bounds = rect.expand(rect.width() * 0.03);
    let p = z_order::painter(ui.ctx(), Tier::Tooltip, Id::unique("online-catalog-ghost"));
    let shadow = egui::Shadow {
        offset: [0, 10],
        blur: 28,
        spread: 0,
        color: t.shadow,
    };
    p.add(shadow.as_shape(bounds, CornerRadius::from(t.radius)));
    p.rect_filled(bounds, t.radius, t.card);
    p.rect_stroke(
        bounds,
        t.radius,
        Stroke::new(1.0, t.line),
        egui::StrokeKind::Inside,
    );
    let inner = bounds.shrink2(vec2(12.0, 8.0));
    let name = p.layout_job(shared::one_line(
        &catalog.name,
        theme::medium(14.0),
        t.ink,
        inner.width(),
    ));
    let name_h = name.size().y;
    p.galley(inner.left_top(), name, t.ink);
    let note = if catalog.description.is_empty() {
        catalog.url.as_str()
    } else {
        catalog.description.as_str()
    };
    let note_y = inner.top() + name_h + 2.0;
    let note_g = p.layout_job(shared::one_line(
        note,
        egui::FontId::proportional(t.text_small),
        t.muted,
        inner.width(),
    ));
    let note_h = note_g.size().y;
    p.galley(pos2(inner.left(), note_y), note_g, t.muted);
    let line_y = note_y + note_h + 4.5;
    p.hline(
        inner.left()..=inner.right(),
        line_y,
        Stroke::new(1.0, t.line),
    );
    let row_y = line_y + 5.0;
    let caption = p.layout_no_wrap(
        "Auto-download".to_owned(),
        egui::FontId::proportional(t.text_small),
        t.muted,
    );
    p.galley(pos2(inner.left(), row_y), caption, t.muted);
    let pill = Rect::from_min_size(pos2(inner.right() - 36.0, row_y), vec2(36.0, 20.0));
    let (track, thumb) = shared::switch_colors(t, catalog.auto_download);
    p.rect_filled(pill, 10.0, track);
    let knob_at = if catalog.auto_download {
        pill.right() - 10.0
    } else {
        pill.left() + 10.0
    };
    let edge = egui::Stroke::new(
        1.0,
        egui::Color32::from_black_alpha(if t.dark { 0 } else { 28 }),
    );
    p.circle(pos2(knob_at, pill.center().y), 8.0, thumb, edge);
}

#[cfg(test)]
mod drop_index_tests {
    use super::drop_index;
    use egui::{Rect, pos2, vec2};

    /// Two columns, two rows, cards 200x90 with 12px gaps, reading order.
    fn grid() -> Vec<Rect> {
        let card = |x: f32, y: f32| Rect::from_min_size(pos2(x, y), vec2(200.0, 90.0));
        vec![
            card(0.0, 0.0),
            card(212.0, 0.0),
            card(0.0, 102.0),
            card(212.0, 102.0),
        ]
    }

    #[test]
    fn drops_land_where_the_pointer_sits() {
        let rects = grid();
        assert_eq!(drop_index(&rects, pos2(10.0, 10.0)), 0);
        assert_eq!(drop_index(&rects, pos2(190.0, 45.0)), 1);
        assert_eq!(drop_index(&rects, pos2(400.0, 45.0)), 2);
        assert_eq!(drop_index(&rects, pos2(10.0, 110.0)), 2);
        assert_eq!(drop_index(&rects, pos2(400.0, 150.0)), 4);
        assert_eq!(drop_index(&rects, pos2(100.0, 500.0)), 4);
        assert_eq!(drop_index(&rects, pos2(100.0, -50.0)), 0);
    }

    /// A grid mid-carry: four slots, three resting catalogs.
    fn carry(hole_at: usize) -> (super::SheetUi, super::SheetLift) {
        let state = super::SheetUi {
            prev_slots: grid(),
            prev_rest: vec!["a".into(), "b".into(), "c".into()],
            ..Default::default()
        };
        let lift = super::SheetLift {
            id: "held".into(),
            hole: super::Hole {
                at: hole_at,
                size: 1,
                start: None,
            },
            rest: Default::default(),
            offset: egui::Vec2::ZERO,
            size: egui::vec2(200.0, 90.0),
        };
        (state, lift)
    }

    #[test]
    fn the_aim_holds_inside_the_dead_zone() {
        let (state, lift) = carry(0);
        assert_eq!(super::aim_rest(&state, pos2(330.0, 45.0), &lift), 0);
        assert_eq!(super::aim_rest(&state, pos2(370.0, 45.0), &lift), 1);
        let (state, lift) = carry(1);
        assert_eq!(super::aim_rest(&state, pos2(80.0, 45.0), &lift), 1);
        assert_eq!(super::aim_rest(&state, pos2(50.0, 45.0), &lift), 0);
    }
}
