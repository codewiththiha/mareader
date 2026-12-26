//! Space's head: the search, the tabs, and the list/card switch.
//!
//! Everything else lives in the rail the title bar folds.

use egui::{Align, Id, Layout, Ui, vec2};
use mareader_engine::space::{Filter, Tab, View};

use crate::icons::Icon;
use crate::shared;
use crate::theme::Tokens;

/// The toolbar's controls' height.
const TOOL_H: f32 = 34.0;

/// The search input, flexible beside the view switch.
pub(super) fn search(ui: &mut Ui, filter: &mut Filter) {
    ui.spacing_mut().item_spacing.x = 8.0;
    let width = (ui.available_width() - 148.0).clamp(120.0, 460.0);
    shared::input(&mut filter.text)
        .id(Id::unique("space-search"))
        .icon(Icon::Search)
        .hint("Search words, meanings, sentences")
        .label("Search your words")
        .clearable(true)
        .width(width)
        .show(ui);
}

/// The statuses as tabs over a hairline, each with its count.
pub(super) fn tabs(ui: &mut Ui, view: &View, filter: &mut Filter, t: &Tokens) {
    let items = Tab::ALL.map(|tab| (tab, tab.label(), view.counts.of(tab)));
    shared::underline_tabs(ui, &items, &mut filter.tab, t);
}

/// List or cards, at the row's right end.
pub(super) fn view_switch(ui: &mut Ui, cards: &mut bool) {
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        ui.allocate_ui(vec2(132.0, TOOL_H), |ui| {
            shared::segments_of(ui, TOOL_H, cards, &[false, true], 2, view_face);
        });
    });
}

fn view_face(cards: bool) -> (Option<Icon>, &'static str) {
    match cards {
        true => (Some(Icon::Grid), "Cards"),
        false => (Some(Icon::List), "List"),
    }
}
