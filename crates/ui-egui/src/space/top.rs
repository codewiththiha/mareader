//! Space's head: the title, search and export, the tabs, the stat cards and
//! the toolbar.

use egui::{Align, Button, Id, Layout, RichText, Stroke, Ui, vec2};
use mareader_engine::space::{Filter, Group, Scope, Sort, Tab, View};

use super::{EXPORT, look};
use crate::icons::Icon;
use crate::shared;
use crate::theme::Tokens;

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

/// The compact pinned search and export command row.
pub(super) fn compact_header(ui: &mut Ui, filter: &mut Filter, narrow: bool, t: &Tokens) -> bool {
    ui.spacing_mut().item_spacing.x = 8.0;
    let reserve = if narrow { 48.0 } else { 140.0 };
    let width = (ui.available_width() - reserve).clamp(120.0, 420.0);
    shared::input(&mut filter.text)
        .id(Id::unique("space-search"))
        .icon(Icon::Search)
        .hint("Search words, meanings, sentences")
        .label("Search your words")
        .clearable(true)
        .width(width)
        .show(ui);
    if narrow {
        shared::small_icon_button(ui, Icon::Download, EXPORT).clicked()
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
    shared::underline_tabs(ui, &items, &mut filter.tab, t);
}

/// Status tabs, scope switch, group/sort, and right-aligned view toggle.
pub(super) fn tabs_and_toolbar(
    ui: &mut Ui,
    view: &View,
    filter: &mut Filter,
    cards: &mut bool,
    t: &Tokens,
) {
    let groups: &[Group] = match filter.scope {
        Scope::Merged => &MERGED_GROUPS,
        Scope::Books => &Group::ALL,
    };
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        tabs(ui, view, filter, t);
        ui.allocate_ui(vec2(164.0, TOOL_H), |ui| {
            let scope = &mut filter.scope;
            shared::segments_of(ui, TOOL_H, scope, &Scope::ALL, 2, |s| (None, s.label()));
        });
        sorting(ui, filter, groups, t);
        view_switch(ui, cards);
    });
}

fn view_switch(ui: &mut Ui, cards: &mut bool) {
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        ui.allocate_ui(vec2(132.0, TOOL_H), |ui| {
            shared::segments_of(ui, TOOL_H, cards, &[false, true], 2, view_face);
        });
    });
}

/// The group and sort dropdowns, side by side.
fn sorting(ui: &mut Ui, filter: &mut Filter, groups: &[Group], t: &Tokens) {
    ui.spacing_mut().item_spacing.x = 5.0;
    pick(ui, ("Group", t), &mut filter.group, groups, Group::label);
    ui.add_space(2.0);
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
    shared::select(
        ui,
        egui::Id::unique(("space", name)),
        label(shown),
        74.0,
        value,
        &items,
    )
    .accessible_name(name);
}

fn view_face(cards: bool) -> (Option<Icon>, &'static str) {
    match cards {
        true => (Some(Icon::Grid), "Cards"),
        false => (Some(Icon::List), "List"),
    }
}
