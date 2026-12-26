//! The rail down Space's left side: the books, levels, learner, who wrote
//! the meaning and word class that narrow the rows.

use egui::{
    Align2, Button, Color32, CursorIcon, FontId, Rect, RichText, Sense, Stroke, Ui, WidgetInfo,
    vec2,
};
use mareader_engine::space::{BANDS, Filter, Group, Scope, Shelf as Book, Sort, View};
use mareader_library::{BookId, LearnedBy, MeaningBy};

use super::{EXPORT, look};
use crate::icons::Icon;
use crate::shared;
use crate::theme::{self, Tokens};

const CARDS: Option<LearnedBy> = Some(LearnedBy::Proactive);
const RECALL: Option<LearnedBy> = Some(LearnedBy::Reactive);
const LEARNERS: [Option<LearnedBy>; 3] = [None, CARDS, RECALL];
const LOOKED_UP: Option<MeaningBy> = Some(MeaningBy::Dictionary);
const WRITERS: [Option<MeaningBy>; 3] = [None, LOOKED_UP, Some(MeaningBy::Ai)];
const ROW_H: f32 = 40.0;
/// A level chip's size.
const CHIP: egui::Vec2 = vec2(46.0, 32.0);
/// A book's title is cut to this many letters in the rail.
const TITLE_CHARS: usize = 22;

/// Draws the rail; each choice narrows `filter`.
pub(super) fn show(ui: &mut Ui, view: &View, filter: &mut Filter, t: &Tokens) {
    ui.spacing_mut().item_spacing.y = 10.0;
    look::caption(ui, "Books", t);
    books(ui, (&view.books, view.total), &mut filter.book, t);
    rule(ui, t);
    look::caption(ui, "View", t);
    look::quiet(ui, "Scope", t.text_small, t);
    shared::segments_of(ui, 30.0, &mut filter.scope, &Scope::ALL, 2, |s| {
        (None, s.label())
    });
    field_row(ui, "Group", t, |ui| group(ui, filter));
    field_row(ui, "Sort", t, |ui| sort(ui, filter));
    rule(ui, t);
    ui.horizontal(|ui| {
        look::caption(ui, "Filters", t);
        if filtered(filter) {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let reset = Button::new(RichText::new("Reset").size(t.text_small).color(t.muted))
                    .frame(false);
                if ui.add(reset).clicked() {
                    filter.levels.clear();
                    filter.by = None;
                    filter.meaning_by = None;
                    filter.pos = None;
                }
            });
        }
    });
    look::quiet(ui, "Level", t.text_small, t);
    levels(ui, &mut filter.levels, t);
    look::quiet(ui, "Learned by", t.text_small, t);
    let by = &mut filter.by;
    shared::segments_of(ui, 30.0, by, &LEARNERS, 3, |by| (None, learner(by)));
    look::quiet(ui, "Source", t.text_small, t);
    let wrote = &mut filter.meaning_by;
    shared::segments_of(ui, 30.0, wrote, &WRITERS, 3, |w| (None, writer(w)));
    field_row(ui, "Part of speech", t, |ui| {
        class(ui, &view.poses, &mut filter.pos)
    });
    ui.add_space(16.0);
}

/// Any non-default filter in the Filters group is set.
fn filtered(filter: &Filter) -> bool {
    !filter.levels.is_empty()
        || filter.by.is_some()
        || filter.meaning_by.is_some()
        || filter.pos.is_some()
}

/// A 1px hairline across the rail's padded width.
pub(super) fn rule(ui: &mut Ui, t: &Tokens) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 13.0), Sense::hover());
    ui.painter()
        .hline(rect.x_range(), rect.center().y, Stroke::new(1.0, t.line));
}

/// A label-left, control-right row.
pub(super) fn field_row(ui: &mut Ui, label: &str, t: &Tokens, add: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        let (rect, _) = ui.allocate_exact_size(vec2(96.0, 34.0), Sense::hover());
        ui.painter().text(
            rect.left_center(),
            Align2::LEFT_CENTER,
            label,
            FontId::proportional(t.text_small),
            t.muted,
        );
        add(ui);
    });
}

/// A merged row has many books, so it is never grouped by one.
const MERGED_GROUPS: [Group; 5] = [
    Group::None,
    Group::Level,
    Group::Day,
    Group::Month,
    Group::Status,
];

/// Group by, as a dropdown of the scope's choices.
fn group(ui: &mut Ui, filter: &mut Filter) {
    let groups: &[Group] = match filter.scope {
        Scope::Merged => &MERGED_GROUPS,
        Scope::Books => &Group::ALL,
    };
    let shown = match groups.contains(&filter.group) {
        true => filter.group.label(),
        false => groups.first().map_or("", |g| g.label()),
    };
    let items: Vec<_> = groups.iter().map(|g| (*g, g.label().to_owned())).collect();
    let width = ui.available_width();
    crate::dropdown::select(
        ui,
        egui::Id::unique("space-group"),
        shown,
        width,
        &mut filter.group,
        &items,
    )
    .accessible_name("Group by");
}

/// Sort by, as a dropdown of every sort.
fn sort(ui: &mut Ui, filter: &mut Filter) {
    let items: Vec<_> = Sort::ALL
        .iter()
        .map(|s| (*s, Sort::label(*s).to_owned()))
        .collect();
    let width = ui.available_width();
    crate::dropdown::select(
        ui,
        egui::Id::unique("space-sort"),
        Sort::label(filter.sort),
        width,
        &mut filter.sort,
        &items,
    )
    .accessible_name("Sort by");
}

/// Export CSV as a quiet outlined button; true when clicked.
pub(super) fn export(ui: &mut Ui, t: &Tokens) -> bool {
    let mark = Icon::Download.image(ui, 16.0).tint(t.ink);
    let words = RichText::new(EXPORT).size(t.text + 1.0).color(t.ink);
    let button = Button::image_and_text(mark, words)
        .fill(t.card)
        .stroke(Stroke::new(1.0, t.line))
        .corner_radius(10.0)
        .min_size(vec2(ui.available_width(), 38.0));
    ui.add(button).clicked()
}

/// All books, counting `total`, then each of `shelves`.
pub(super) fn books(
    ui: &mut Ui,
    (shelves, total): (&[Book], usize),
    book: &mut Option<BookId>,
    t: &Tokens,
) {
    ui.spacing_mut().item_spacing.y = 2.0;
    let all = Shelf {
        title: "All books",
        kind: "",
        count: total,
    };
    if shelf(ui, book.is_none(), all, t) {
        *book = None;
    }
    for s in shelves {
        let title = cut(&look::title(&s.title));
        let row = Shelf {
            title: &title,
            kind: s.format.label(),
            count: s.count,
        };
        if shelf(ui, *book == Some(s.id), row, t) {
            *book = Some(s.id);
        }
    }
    ui.spacing_mut().item_spacing.y = 10.0;
}

/// One rail row's words: a title, its format, and its words counted.
struct Shelf<'a> {
    title: &'a str,
    kind: &'a str,
    count: usize,
}

/// One book's row; true when clicked.
fn shelf(ui: &mut Ui, on: bool, row: Shelf<'_>, t: &Tokens) -> bool {
    let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::click());
    let fill = match (on, r.hovered()) {
        (true, _) => t.selected,
        (false, true) => t.hover,
        (false, false) => Color32::TRANSPARENT,
    };
    ui.painter().rect_filled(rect, 8.0, fill);
    if r.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let (left, right) = (rect.left_center(), rect.right_center());
    let mut x = left.x + 14.0;
    if !row.kind.is_empty() {
        let mark = Rect::from_center_size(egui::pos2(x + 8.0, left.y), vec2(16.0, 16.0));
        Icon::Book.paint(ui, mark, t.muted);
        x += 26.0;
    }
    let font = match on {
        true => theme::medium(t.text + 1.0),
        false => FontId::proportional(t.text + 1.0),
    };
    let painter = ui.painter();
    let small = FontId::proportional(t.text_small);
    let count = right - vec2(14.0, 0.0);
    let n = row.count.to_string();
    let drawn = painter.text(count, Align2::RIGHT_CENTER, n, small, t.muted);
    let mut end = drawn.left();
    if !row.kind.is_empty() {
        let at = egui::pos2(end - 14.0, right.y);
        let font = theme::medium(10.5);
        let drawn = painter.text(at, Align2::RIGHT_CENTER, row.kind, font, t.muted);
        end = drawn.left();
    }
    let galley = painter.layout_job(shared::one_line(row.title, font, t.ink, end - 10.0 - x));
    let top = egui::pos2(x, left.y - galley.size().y / 2.0);
    painter.galley(top, galley, t.ink);
    let title = row.title;
    r.widget_info(|| WidgetInfo::selected(egui::Role::Button, true, on, title));
    r.clicked()
}

/// `title`, cut to fit the rail.
fn cut(title: &str) -> String {
    match title.char_indices().nth(TITLE_CHARS) {
        Some((at, _)) => format!("{}…", title.get(..at).unwrap_or(title).trim_end()),
        None => title.to_owned(),
    }
}

/// B1 to C2 as equal chips across the rail; none picked shows every level.
fn levels(ui: &mut Ui, levels: &mut Vec<u8>, t: &Tokens) {
    let gap = 5.0;
    let width = ui.available_width();
    let chip_w =
        ((width - gap * BANDS.len().saturating_sub(1) as f32) / BANDS.len() as f32).max(0.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        for band in BANDS {
            let on = levels.contains(&band);
            if chip(ui, on, mareader_cefr::label(band), chip_w, t) {
                match on {
                    true => levels.retain(|b| *b != band),
                    false => levels.push(band),
                }
            }
        }
    });
}

/// A chip that picks or drops a level; true when clicked.
fn chip(ui: &mut Ui, on: bool, text: &str, width: f32, t: &Tokens) -> bool {
    let (rect, r) = ui.allocate_exact_size(vec2(width, CHIP.y), Sense::click());
    let fill = match (on, r.hovered()) {
        (true, _) => t.selected,
        (false, true) => t.hover,
        (false, false) => Color32::TRANSPARENT,
    };
    let edge = match on {
        true => t.accent.gamma_multiply(0.5),
        false => t.line,
    };
    let painter = ui.painter();
    painter.rect_filled(rect, 9.0, fill);
    let stroke = egui::Stroke::new(1.0, edge);
    painter.rect_stroke(rect, 9.0, stroke, egui::StrokeKind::Inside);
    let ink = if on { t.accent } else { t.ink };
    let font = theme::medium(t.text);
    painter.text(rect.center(), Align2::CENTER_CENTER, text, font, ink);
    if r.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    r.widget_info(|| WidgetInfo::selected(egui::Role::Button, true, on, text));
    r.clicked()
}

fn learner(by: Option<LearnedBy>) -> &'static str {
    match by {
        None => "Any",
        Some(LearnedBy::Proactive) => "Cards",
        Some(LearnedBy::Reactive) => "Recall",
    }
}

fn writer(by: Option<MeaningBy>) -> &'static str {
    match by {
        None => "Any",
        Some(MeaningBy::Dictionary) => "Dictionary",
        Some(MeaningBy::Ai) => "AI",
    }
}

/// The word classes met, or any.
fn class(ui: &mut Ui, poses: &[String], pos: &mut Option<String>) {
    let shown = pos.as_deref().unwrap_or("Any");
    let mut items = vec![(None, "Any".to_owned())];
    items.extend(poses.iter().map(|p| (Some(p.clone()), p.clone())));
    let width = ui.available_width();
    crate::dropdown::select(
        ui,
        egui::Id::unique("space-class"),
        shown.to_owned(),
        width,
        pos,
        &items,
    )
    .accessible_name("Word class");
}
