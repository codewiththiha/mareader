//! Renders Space note groups, filters, and per-book mark cards.
//!
//! Engine rows come from `mareader_engine::space::notes`; opening a row
//! navigates to its mark.

use egui::text::LayoutJob;
use egui::{
    Align2, Color32, CornerRadius, CursorIcon, FontId, Galley, Rect, Sense, Stroke, StrokeKind, Ui,
};
use egui::{pos2, vec2};
use mareader_engine::space::{self, Kept, NoteGroup, NoteRow, NotesFilter, NotesView};
use mareader_settings::HighlightSettings;
use std::sync::Arc;

use super::{
    card_grid::{self, GAP},
    look,
    note_selection::{Item, Selection},
};
use crate::icons::Icon;
use crate::shared;
use crate::theme::{self, Tokens};
use crate::ui_command::Commands;

/// The page's own label, which tests and the titlebar find it by.
pub const TITLE: &str = "Notes";
const SEARCH_W: f32 = 320.0;
const NONE_YET: &str = "Highlight words while reading, or add a note or a bookmark.";
const NONE_MATCH: &str = "Try other words, another chip or another book.";
/// A card's insets and its coloured rule.
const PAD_X: f32 = 20.0;
const PAD_Y: f32 = 14.0;
const RULE_W: f32 = 3.0;
const META_H: f32 = 18.0;
/// At most this many lines of a quote, and of a note.
const QUOTE_ROWS: usize = 3;
const NOTE_ROWS: usize = 4;

/// Fixed controls: search, filters, layout, and the narrow book picker.
pub(super) fn controls(
    ui: &mut Ui,
    view: &NotesView,
    filter: &mut NotesFilter,
    cards_mode: &mut bool,
    t: &Tokens,
) {
    ui.spacing_mut().item_spacing.y = 8.0;
    header(ui, filter, t);
    let items = Kept::ALL.map(|k| (k, k.label(), view.counts[k as usize]));
    if ui.available_width() < 600.0 {
        ui.horizontal(|ui| {
            let options: Vec<_> = Kept::ALL
                .iter()
                .map(|&kept| {
                    (
                        kept,
                        format!("{} {}", kept.label(), view.counts[kept as usize]),
                    )
                })
                .collect();
            let selected = format!(
                "{} {}",
                filter.kept.label(),
                view.counts[filter.kept as usize]
            );
            let width = (ui.available_width() - 178.0).clamp(112.0, 250.0);
            let response = shared::select(
                ui,
                egui::Id::unique("space-notes-filter"),
                selected.clone(),
                width,
                &mut filter.kept,
                &options,
            );
            response.widget_info(|| {
                egui::WidgetInfo::selected(egui::Role::Button, true, false, &selected)
            });
            view_toggle(ui, cards_mode);
        });
    } else if ui.available_width() < 700.0 {
        ui.horizontal(|ui| {
            shared::underline_tabs(ui, &items, &mut filter.kept, t);
            view_toggle(ui, cards_mode);
        });
    } else {
        ui.horizontal(|ui| {
            shared::underline_tabs(ui, &items, &mut filter.kept, t);
            view_toggle(ui, cards_mode);
        });
    }
}

/// Scrollable saved material; the command area remains fixed above it.
pub(super) fn column(
    ui: &mut Ui,
    (view, filter): (&NotesView, &mut NotesFilter),
    (look, cards_mode): (&HighlightSettings, bool),
    selection: &mut Selection,
    reveal: &mut Option<(u128, bool, f64)>,
    t: &Tokens,
    out: &mut Commands,
) {
    if view.shown == 0 {
        let (title, hint) = if filter.kept == Kept::Ai && view.counts[Kept::Ai as usize] == 0 {
            (
                "No AI results yet",
                "Save an AI answer on a selection while reading.",
            )
        } else if filter.kept == Kept::Ai {
            ("No AI results match", NONE_MATCH)
        } else if view.total == 0 {
            ("No notes yet", NONE_YET)
        } else {
            ("No notes match", NONE_MATCH)
        };
        if view.total > 0 || view.counts[Kept::Ai as usize] > 0 {
            if look::empty_reset(ui, Icon::Note, title, hint, t) {
                *filter = NotesFilter::default();
            }
        } else {
            shared::panel_empty(ui, Some(Icon::Note), title, hint);
        }
        return;
    }
    selection.toolbar(ui, t);
    selection.begin();
    ui.spacing_mut().item_spacing.y = 10.0;
    for group in &view.groups {
        let ai = view.ai_groups.iter().find(|ai| ai.book == group.book);
        heading(ui, group, ai.map_or(0, |ai| ai.rows.len()), t);
        match (cards_mode, ai) {
            (true, Some(ai)) => combined(ui, group, ai, look, selection, reveal, t, out),
            _ => {
                cards(ui, group, (look, cards_mode), selection, reveal, t, out);
                if let Some(ai) = ai {
                    super::ai_notes::show(
                        ui,
                        std::slice::from_ref(ai),
                        false,
                        cards_mode,
                        selection,
                        reveal,
                        t,
                        out,
                    );
                }
            }
        }
        ui.add_space(8.0);
    }
    for ai in view
        .ai_groups
        .iter()
        .filter(|ai| !view.groups.iter().any(|group| group.book == ai.book))
    {
        super::ai_notes::show(
            ui,
            std::slice::from_ref(ai),
            true,
            cards_mode,
            selection,
            reveal,
            t,
            out,
        );
    }
    selection.finish();
}

/// Compact command area; omit the redundant page title and explanatory line.
fn header(ui: &mut Ui, filter: &mut NotesFilter, _t: &Tokens) {
    ui.horizontal(|ui| search(ui, filter));
}

fn view_toggle(ui: &mut Ui, cards: &mut bool) {
    ui.horizontal(|ui| {
        let spacer = (ui.available_width() - 170.0).max(0.0);
        ui.add_space(spacer);
        shared::segments_of(ui, 36.0, cards, &[false, true], 2, |cards| match cards {
            true => (Some(Icon::Grid), "Cards"),
            false => (Some(Icon::List), "List"),
        });
    });
}

fn search(ui: &mut Ui, filter: &mut NotesFilter) {
    let width = SEARCH_W.min(ui.available_width());
    shared::input(&mut filter.text)
        .id(egui::Id::unique("space-notes-search"))
        .icon(Icon::Search)
        .hint("Search quotes, notes and AI answers")
        .label("Search your notes")
        .clearable(true)
        .width(width)
        .show(ui);
}

/// A book's title and its count in a soft pill.
fn heading(ui: &mut Ui, group: &NoteGroup, extra: usize, t: &Tokens) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        let name =
            egui::RichText::new(look::title(&group.title)).font(theme::semibold(t.text + 2.0));
        ui.add(egui::Label::new(name.color(t.ink)).selectable(false));
        let n = (group.rows.len() + extra).to_string();
        look::tag(ui, &n, (t.muted, t.ink.gamma_multiply(0.07)), 10.0);
    });
}

/// A book's variable-height note cards packed into balanced columns.
fn cards(
    ui: &mut Ui,
    group: &NoteGroup,
    (look, cards_mode): (&HighlightSettings, bool),
    selection: &mut Selection,
    reveal: &mut Option<(u128, bool, f64)>,
    t: &Tokens,
    out: &mut Commands,
) {
    let width = ui.available_width();
    if !cards_mode {
        ui.spacing_mut().item_spacing.y = 4.0;
        for row in &group.rows {
            if super::notes_list::list_line(ui, row, look, selection, reveal, t, out) {
                selection.ask_open(Item::Mark(row.id), row.book);
            }
        }
        return;
    }
    ui.set_max_width(width);
    card_grid::show(
        ui,
        width,
        &group.rows,
        |ui, row, card_width| mark_height(ui, row, card_width, t),
        |column, row, card_width| {
            column.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                ui.add_space(GAP * 0.5);
                if line(ui, row, (look, card_width), selection, reveal, t, out) {
                    selection.ask_open(Item::Mark(row.id), row.book);
                }
                ui.add_space(GAP * 0.5);
            });
        },
    );
}

/// A book's marks and AI answers packed into one masonry.
#[allow(clippy::too_many_arguments)]
fn combined(
    ui: &mut Ui,
    group: &NoteGroup,
    ai: &space::AiNoteGroup,
    look: &HighlightSettings,
    selection: &mut Selection,
    reveal: &mut Option<(u128, bool, f64)>,
    t: &Tokens,
    out: &mut Commands,
) {
    enum Entry<'a> {
        Mark(&'a NoteRow),
        Ai(&'a mareader_library::AiSelection),
    }
    let entries: Vec<Entry> = group
        .rows
        .iter()
        .map(Entry::Mark)
        .chain(ai.rows.iter().map(Entry::Ai))
        .collect();
    let width = ui.available_width();
    ui.set_max_width(width);
    card_grid::show(
        ui,
        width,
        &entries,
        |ui, entry, card_width| match entry {
            Entry::Mark(row) => mark_height(ui, row, card_width, t),
            Entry::Ai(row) => super::ai_notes::height(ui, row, card_width, t),
        },
        |column, entry, card_width| match entry {
            Entry::Mark(row) => {
                column.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    ui.add_space(GAP * 0.5);
                    if line(ui, row, (look, card_width), selection, reveal, t, out) {
                        selection.ask_open(Item::Mark(row.id), row.book);
                    }
                    ui.add_space(GAP * 0.5);
                });
            }
            Entry::Ai(row) => {
                super::ai_notes::draw_card(
                    column, ai.book, row, card_width, selection, reveal, t, out,
                );
            }
        },
    );
}

fn mark_height(ui: &Ui, row: &NoteRow, width: f32, t: &Tokens) -> f32 {
    let text_x = PAD_X + RULE_W + 14.0;
    let text_w = (width - text_x - PAD_X).max(80.0);
    let quote = quote(ui, row, text_w, t);
    let note = row
        .note
        .as_deref()
        .map(|text| note(ui, text, text_w - 22.0, t));
    let note_h = note.as_ref().map_or(0.0, |galley| galley.size().y + 8.0);
    (PAD_Y * 2.0 + quote.size().y + note_h + META_H + 8.0).max(78.0)
}

/// One bookmark, highlight or note card; clicking it opens the mark's book.
fn line(
    ui: &mut Ui,
    row: &NoteRow,
    (look, width): (&HighlightSettings, f32),
    selection: &mut Selection,
    reveal: &mut Option<(u128, bool, f64)>,
    t: &Tokens,
    out: &mut Commands,
) -> bool {
    let text_x = PAD_X + RULE_W + 14.0;
    let text_w = (width - text_x - PAD_X).max(80.0);
    let quote = quote(ui, row, text_w, t);
    let note = row
        .note
        .as_deref()
        .map(|text| note(ui, text, text_w - 22.0, t));
    let note_h = note.as_ref().map_or(0.0, |galley| galley.size().y + 8.0);
    let tall = (PAD_Y * 2.0 + quote.size().y + note_h + META_H + 8.0).max(78.0);
    let (rect, r) = ui.allocate_exact_size(vec2(width, tall), Sense::click());
    let press = super::press::long_press(ui, &r, Item::Mark(row.id));
    if press.selected {
        selection.toggle(Item::Mark(row.id));
        ui.ctx().request_repaint();
    }
    let selected = selection.selected(Item::Mark(row.id));
    let round = CornerRadius::same(look::ROUND as u8);
    paint_mark_background(ui, rect, round, selected, r.hovered(), t);
    let painter = ui.painter();
    let ink = ink(row, look, t);
    let rule = Rect::from_min_size(rect.min + vec2(PAD_X, PAD_Y), vec2(RULE_W, quote.size().y));
    painter.rect_filled(rule, 2.0, ink);
    let mut y = rect.top() + PAD_Y;
    let quote_h = quote.size().y;
    painter.galley(pos2(rect.left() + text_x, y), quote, t.ink);
    y += quote_h + 8.0;
    if let Some(note) = note {
        let mark = Rect::from_min_size(pos2(rect.left() + text_x, y + 1.0), vec2(14.0, 14.0));
        Icon::Note.paint(ui, mark, t.muted);
        ui.painter()
            .galley(pos2(mark.right() + 8.0, y), note, t.ink);
    }
    meta(ui, rect, row, t);
    let label = format!("Open {}", row.quote);
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &label));
    if rect.intersect(ui.clip_rect()).is_positive() {
        selection.visible(Item::Mark(row.id));
    }
    if let Some((key, pending, _)) = reveal
        && *key == row.id.0
        && *pending
    {
        ui.scroll_to_rect(rect, Some(egui::Align::Center));
        *pending = false;
    }
    super::locateglow::draw(ui, rect, row.id.0, reveal, t);
    selection.menu(&r, Item::Mark(row.id), row.book, out);
    paint_mark_outline(ui, rect, round, selected, t);
    if r.clicked() && !press.consume_click && selection.active() {
        selection.toggle(Item::Mark(row.id));
        false
    } else {
        r.clicked() && !press.consume_click
    }
}

fn paint_mark_background(
    ui: &Ui,
    rect: Rect,
    round: CornerRadius,
    selected: bool,
    hovered: bool,
    t: &Tokens,
) {
    let fill = if selected {
        t.accent_soft
    } else if hovered {
        t.hover
    } else {
        t.card
    };
    ui.painter().rect_filled(rect, round, fill);
    ui.painter()
        .rect_stroke(rect, round, Stroke::new(1.0, t.line), StrokeKind::Inside);
    if hovered {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
}

fn paint_mark_outline(ui: &Ui, rect: Rect, round: CornerRadius, selected: bool, t: &Tokens) {
    if selected {
        ui.painter()
            .rect_stroke(rect, round, Stroke::new(2.5, t.accent), StrokeKind::Inside);
    }
}

/// The mark's colour as the reader paints it; a bookmark takes the accent.
fn ink(row: &NoteRow, look: &HighlightSettings, t: &Tokens) -> Color32 {
    match row.bookmark {
        true => t.accent,
        false => theme::color(crate::study::row_color(row, look)),
    }
}

/// The marked words in quotes, or a bookmark's name.
fn quote(ui: &Ui, row: &NoteRow, width: f32, t: &Tokens) -> Arc<Galley> {
    let (text, font) = match row.bookmark {
        true => (look::clean(&row.quote), theme::medium(t.text + 1.0)),
        false => (
            format!("“{}”", look::clean(&row.quote)),
            FontId::proportional(t.text + 1.5),
        ),
    };
    wrapped(ui, text, font, t.ink, (width, QUOTE_ROWS))
}

/// A note in the reader's ink, a little smaller than the words it is on.
fn note(ui: &Ui, text: &str, width: f32, t: &Tokens) -> Arc<Galley> {
    let font = FontId::proportional(t.text);
    wrapped(
        ui,
        look::clean(text),
        font,
        t.ink.gamma_multiply(0.82),
        (width, NOTE_ROWS),
    )
}

fn wrapped(
    ui: &Ui,
    text: String,
    font: FontId,
    ink: Color32,
    (w, rows): (f32, usize),
) -> Arc<Galley> {
    let mut job = LayoutJob::simple(text, font, ink, w);
    job.wrap.max_rows = rows;
    job.wrap.overflow_character = Some('…');
    ui.painter().layout_job(job)
}

/// The bookmark word, then page and date joined, at a card footer's left.
fn meta(ui: &Ui, rect: Rect, row: &NoteRow, t: &Tokens) {
    let painter = ui.painter();
    let y = rect.bottom() - PAD_Y - t.text_small;
    let mut x = rect.left() + PAD_X + RULE_W + 14.0;
    if row.bookmark {
        let mark = painter.text(
            pos2(x, y),
            Align2::LEFT_TOP,
            "BOOKMARK",
            theme::medium(t.text_small - 1.0),
            t.accent,
        );
        x = mark.right() + 10.0;
    }
    let mut meta = String::new();
    if let Some(page) = row.page {
        meta = format!("p. {}", page + 1);
    }
    if !meta.is_empty() {
        meta.push_str(" · ");
    }
    meta.push_str(&space::day(row.added));
    painter.text(
        pos2(x, y),
        Align2::LEFT_TOP,
        meta,
        theme::medium(t.text_small),
        t.ink,
    );
}
