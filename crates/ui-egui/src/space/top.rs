//! Space's head: the title, search and export, the tabs, the stat cards and
//! the toolbar.

use egui::{Align, Button, FontId, Id, Layout, Rect, RichText, Sense, Stroke, Ui};
use egui::{pos2, vec2};
use mareader_engine::space::{Filter, Group, Scope, Sort, Tab, View};

use super::{EXPORT, look};
use crate::icons::Icon;
use crate::theme::{self, Tokens};
use crate::widgets;

/// A merged row has many books, so it is never grouped by one.
const MERGED_GROUPS: [Group; 5] = [
    Group::None,
    Group::Level,
    Group::Day,
    Group::Month,
    Group::Status,
];
/// The toolbar's controls' height.
const TOOL_H: f32 = 34.0;
/// The toolbar keeps to one line from this width on, else takes two.
const TOOLS_ONE_LINE: f32 = 760.0;

/// The compact pinned search and export command row.
pub(super) fn compact_header(
    ui: &mut Ui,
    filter: &mut Filter,
    narrow: bool,
    t: &Tokens,
) -> bool {
    ui.spacing_mut().item_spacing.x = 8.0;
    let reserve = if narrow { 48.0 } else { 140.0 };
    let width = (ui.available_width() - reserve).clamp(120.0, 420.0);
    widgets::input(&mut filter.text)
        .id(Id::new("space-search"))
        .icon(Icon::Search)
        .hint("Search words, meanings, sentences")
        .label("Search your words")
        .clearable(true)
        .width(width)
        .show(ui);
    if narrow {
        widgets::small_icon_button(ui, Icon::Download, EXPORT).clicked()
    } else {
        export(ui, t)
    }
}

/// Narrow screens open filters and organization choices in a compact menu.
pub(super) fn compact_controls(
    ui: &mut Ui,
    view: &View,
    filter: &mut Filter,
    cards: &mut bool,
    t: &Tokens,
) {
    ui.horizontal(|ui| {
        ui.menu_button("Filters", |ui| super::rail::show(ui, view, filter, t));
        ui.menu_button("Controls", |ui| {
            for scope in Scope::ALL {
                ui.selectable_value(&mut filter.scope, scope, scope.label());
            }
            ui.separator();
            for sort in Sort::ALL {
                ui.selectable_value(&mut filter.sort, sort, Sort::label(sort));
            }
            if view.books.len() > 1 {
                ui.separator();
                for group in Group::ALL {
                    ui.selectable_value(&mut filter.group, group, Group::label(group));
                }
            }
            ui.separator();
            ui.selectable_value(cards, false, "List");
            ui.selectable_value(cards, true, "Cards");
        });
    });
}

/// Export CSV as a quiet outlined button.
fn export(ui: &mut Ui, t: &Tokens) -> bool {
    let mark = Icon::Download.image(ui, 16.0).tint(t.ink);
    let words = RichText::new(EXPORT).size(t.text + 1.0).color(t.ink);
    let button = Button::image_and_text(mark, words)
        .fill(t.card)
        .stroke(Stroke::new(1.0, t.line))
        .corner_radius(10.0)
        .min_size(vec2(0.0, 38.0));
    ui.add(button).clicked()
}

/// The statuses as tabs over a hairline, each with its count.
pub(super) fn tabs(ui: &mut Ui, view: &View, filter: &mut Filter, t: &Tokens) {
    let items = Tab::ALL.map(|tab| (tab, tab.label(), view.counts.of(tab)));
    tab_row(ui, &items, &mut filter.tab, t);
}

/// Tabs over a hairline, each a name and its count; a click picks one.
pub(super) fn tab_row<T: Copy + PartialEq>(
    ui: &mut Ui,
    items: &[(T, &str, usize)],
    picked: &mut T,
    t: &Tokens,
) {
    let mut under = None;
    let row = ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = if ui.available_width() < 600.0 {
            10.0
        } else {
            30.0
        };
        for &(item, name, n) in items {
            let on = *picked == item;
            let (rect, clicked) = tab_button(ui, name, n, on, t);
            if clicked {
                *picked = item;
            }
            if on {
                under = Some(rect);
            }
        }
    });
    let full = ui.max_rect().x_range();
    let y = row.response.rect.bottom();
    ui.painter().hline(full, y - 0.5, Stroke::new(1.0, t.line));
    if let Some(rect) = under {
        let under = Rect::from_x_y_ranges(rect.x_range(), y - 2.0..=y);
        ui.painter().rect_filled(under, 1.0, t.accent);
    }
}

/// One tab: its name, then its count, smaller; its rect, and if clicked.
fn tab_button(ui: &mut Ui, name: &str, n: usize, on: bool, t: &Tokens) -> (Rect, bool) {
    let name_font = match on {
        true => theme::medium(t.text + 2.0),
        false => FontId::proportional(t.text + 2.0),
    };
    let painter = ui.painter();
    let label = format!("{name} {n}");
    let name = painter.layout_no_wrap(name.to_owned(), name_font, t.ink);
    let count = painter.layout_no_wrap(n.to_string(), FontId::proportional(t.text_small), t.muted);
    let size = vec2(name.size().x + 6.0 + count.size().x, 40.0);
    let (rect, r) = ui.allocate_exact_size(size, Sense::click());
    let ink = match (on, r.hovered()) {
        (true, _) => t.accent,
        (false, true) => t.ink,
        (false, false) => t.ink.gamma_multiply(0.75),
    };
    if r.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let y = rect.center().y;
    let name_at = pos2(rect.left(), y - name.size().y / 2.0);
    let count_x = rect.left() + name.size().x + 6.0;
    let count_at = pos2(count_x, y - count.size().y / 2.0 + 1.0);
    let painter = ui.painter();
    painter.galley(name_at, name, ink);
    painter.galley(count_at, count, t.muted);
    r.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Button, true, on, &label));
    (rect, r.clicked())
}

/// Rows with books or merged, group and sort, then list or cards right.
pub(super) fn toolbar(ui: &mut Ui, filter: &mut Filter, cards: &mut bool, t: &Tokens) {
    let groups: &[Group] = match filter.scope {
        Scope::Merged => &MERGED_GROUPS,
        Scope::Books => &Group::ALL,
    };
    let one_line = ui.available_width() >= TOOLS_ONE_LINE;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        ui.allocate_ui(vec2(220.0, TOOL_H), |ui| {
            let scope = &mut filter.scope;
            widgets::segments_of(ui, TOOL_H, scope, &Scope::ALL, 2, |s| (None, s.label()));
        });
        if one_line {
            ui.add_space(8.0);
            sorting(ui, filter, groups, t);
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.allocate_ui(vec2(170.0, TOOL_H), |ui| {
                widgets::segments_of(ui, TOOL_H, cards, &[false, true], 2, view_face);
            });
        });
    });
    if !one_line {
        ui.horizontal(|ui| sorting(ui, filter, groups, t));
    }
}

/// The group and sort dropdowns, side by side.
fn sorting(ui: &mut Ui, filter: &mut Filter, groups: &[Group], t: &Tokens) {
    ui.spacing_mut().item_spacing.x = 10.0;
    pick(ui, ("Group", t), &mut filter.group, groups, Group::label);
    ui.add_space(4.0);
    pick(ui, ("Sort", t), &mut filter.sort, &Sort::ALL, Sort::label);
}

/// A dropdown of `all`, named `name`; a value not offered shows the first.
fn pick<T: Copy + PartialEq>(
    ui: &mut Ui,
    (name, t): (&'static str, &Tokens),
    value: &mut T,
    all: &[T],
    label: fn(T) -> &'static str,
) {
    let shown = match all.contains(value) {
        true => *value,
        false => all.first().copied().unwrap_or(*value),
    };
    look::quiet(ui, name, t.text + 1.0, t);
    let items: Vec<_> = all.iter().map(|&v| (v, label(v).to_owned())).collect();
    crate::dropdown::select(
        ui,
        egui::Id::new(("space", name)),
        label(shown),
        120.0,
        value,
        &items,
    );
}

fn view_face(cards: bool) -> (Option<Icon>, &'static str) {
    match cards {
        true => (Some(Icon::Grid), "Cards"),
        false => (Some(Icon::List), "List"),
    }
}
