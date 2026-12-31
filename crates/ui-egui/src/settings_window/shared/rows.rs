//! Shared Settings sections, bordered groups, and row layouts.

use egui::{
    Align, Color32, Layout, Margin, Rect, RichText, Sense, Stroke, Ui, UiBuilder, Vec2, pos2, vec2,
};
use mareader_engine::scope::{Applies, Scope};

use super::super::search;
use crate::icons::Icon;
use crate::shared;
use crate::theme::{self, Tokens};

pub(in crate::settings_window) const ROW_H: f32 = 44.0;

pub(in crate::settings_window) fn rows(
    ui: &mut Ui,
    cx: &Scope,
    applies: Applies,
    title: &str,
    add: impl FnOnce(&mut Rows<'_>),
) {
    if !cx.applies(applies) {
        return;
    }
    section(ui, title);
    group(ui, |ui| {
        add(&mut Rows {
            ui,
            cx: *cx,
            drawn: 0,
        });
    });
}

pub(in crate::settings_window) struct Rows<'a> {
    pub(in crate::settings_window) ui: &'a mut Ui,
    pub(in crate::settings_window) cx: Scope,
    drawn: usize,
}

impl Rows<'_> {
    pub(in crate::settings_window) fn add(&mut self, applies: Applies, row: impl FnOnce(&mut Ui)) {
        if !self.cx.applies(applies) {
            return;
        }
        if self.drawn > 0 {
            divider(self.ui);
        }
        row(self.ui);
        self.drawn += 1;
    }

    pub(in crate::settings_window) fn always(&mut self, row: impl FnOnce(&mut Ui)) {
        self.add(Applies::Always, row);
    }
}

pub(in crate::settings_window) fn section(ui: &mut Ui, title: &str) {
    section_help(ui, title, &[]);
}

pub(in crate::settings_window) fn section_help(ui: &mut Ui, title: &str, help: &[(&str, &str)]) {
    let t = Tokens::get(ui.ctx());
    ui.add_space(14.0);
    let text = RichText::new(title)
        .font(theme::medium(t.text_small))
        .color(t.muted);
    let heading = if help.is_empty() {
        ui.label(text)
    } else {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            ui.label(text);
            crate::help_dot::show(ui, title, help);
        })
        .response
    };
    search::touch(ui, title, &heading, true);
    search::cue(ui, title, heading.rect);
    ui.add_space(6.0);
}

pub(in crate::settings_window) fn group(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    group_with_margin(ui, Margin::symmetric(14, 0), add);
}

/// A card with the same breathing room on every edge.
pub(in crate::settings_window) fn padded_group(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    group_with_margin(ui, Margin::same(15), add);
}

fn group_with_margin(ui: &mut Ui, margin: Margin, add: impl FnOnce(&mut Ui)) {
    let t = Tokens::get(ui.ctx());
    shared::card_frame(&t, t.radius_lg, margin).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 0.0;
        add(ui);
    });
}

pub(in crate::settings_window) fn divider(ui: &mut Ui) {
    let t = Tokens::get(ui.ctx());
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter()
        .hline(rect.x_range(), rect.center().y, Stroke::new(1.0, t.line));
}

pub(in crate::settings_window) fn row(
    ui: &mut Ui,
    label: &str,
    hint: &str,
    control: impl FnOnce(&mut Ui),
) {
    row_with_accessible_label(ui, label, label, hint, control);
}

fn row_with_accessible_label(
    ui: &mut Ui,
    label: &str,
    accessible_label: &str,
    hint: &str,
    control: impl FnOnce(&mut Ui),
) {
    let shown = ui.allocate_ui_with_layout(
        vec2(ui.available_width(), ROW_H),
        Layout::left_to_right(Align::Center),
        |ui| {
            ui.set_min_height(ROW_H);
            let r = ui.label(label);
            if !hint.is_empty() {
                shared::tip(&r, hint, None);
            }
            shared::labelled(ui, r.id, |ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), control);
            });
        },
    );
    search::touch(ui, accessible_label, &shown.response, false);
    search::cue(ui, accessible_label, shown.response.rect);
}

/// A labelled control below its name, for wide choice grids.
pub(in crate::settings_window) fn stacked_row(
    ui: &mut Ui,
    label: &str,
    hint: &str,
    control: impl FnOnce(&mut Ui),
) {
    let t = Tokens::get(ui.ctx());
    let heading = ui.label(RichText::new(label).color(t.ink));
    if !hint.is_empty() {
        shared::tip(&heading, hint, None);
    }
    search::touch(ui, label, &heading, true);
    search::cue(ui, label, heading.rect);
    ui.add_space(4.0);
    shared::labelled(ui, heading.id, control);
    ui.add_space(4.0);
}

pub(in crate::settings_window) fn switch_row(ui: &mut Ui, label: &str, hint: &str, on: &mut bool) {
    row(ui, label, hint, |ui| {
        shared::switch(ui, on, label);
    });
}

pub(in crate::settings_window) fn switch_row_with_accessible_label(
    ui: &mut Ui,
    label: &str,
    accessible_label: &str,
    hint: &str,
    on: &mut bool,
) {
    row_with_accessible_label(ui, label, accessible_label, hint, |ui| {
        shared::switch(ui, on, accessible_label);
    });
}

pub(in crate::settings_window) fn choice_row(
    ui: &mut Ui,
    title: &str,
    detail: &str,
    on: bool,
) -> bool {
    let t = Tokens::get(ui.ctx());
    let size = vec2(ui.available_width(), 52.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, on, title));
    let painter = ui.painter();
    let left = rect.left();
    let font = egui::FontId::proportional(t.text);
    let top = pos2(left, rect.center().y - 9.0);
    painter.text(top, egui::Align2::LEFT_CENTER, title, font, t.ink);
    let small = egui::FontId::proportional(t.text_small);
    let below = pos2(left, rect.center().y + 9.0);
    painter.text(below, egui::Align2::LEFT_CENTER, detail, small, t.muted);
    let at = pos2(rect.right() - 9.0, rect.center().y);
    mark(painter, &t, at, on, resp.hovered());
    resp.clicked() && !on
}

fn mark(painter: &egui::Painter, t: &Tokens, at: egui::Pos2, on: bool, hot: bool) {
    let ring = if on || hot { t.accent } else { t.track };
    painter.circle_stroke(at, 8.0, Stroke::new(1.5, ring));
    if on {
        painter.circle_filled(at, 4.5, t.accent);
    }
}

pub(in crate::settings_window) fn choices<T: Copy + PartialEq>(
    ui: &mut Ui,
    value: &mut T,
    all: &[T],
    label: impl Fn(T) -> &'static str,
) {
    for &choice in all.iter().rev() {
        let button = egui::Button::selectable(*value == choice, label(choice));
        if ui.add(button).clicked() {
            *value = choice;
        }
    }
}

pub(in crate::settings_window) fn radio(ui: &mut Ui, on: bool, name: &str) -> bool {
    let t = Tokens::get(ui.ctx());
    let (rect, resp) = ui.allocate_exact_size(vec2(20.0, 20.0), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, on, name));
    mark(ui.painter(), &t, rect.center(), on, resp.hovered());
    resp.clicked() && !on
}

pub(in crate::settings_window) fn pick_row(
    ui: &mut Ui,
    lines: (&str, &str),
    tip: &str,
    on: Option<bool>,
    control: impl FnOnce(&mut Ui),
) -> bool {
    let rect = Rect::from_min_size(ui.cursor().min, vec2(ui.available_width(), 52.0));
    let id = ui.scope_id().with(("pick_row", lines.0));
    let whole = on.map(|_| ui.interact(rect, id, Sense::click()));
    let mut picked = whole.is_some_and(|w| w.clicked());
    flagged_row(ui, lines, tip, None, |ui| {
        if let Some(on) = on {
            picked |= radio(ui, on, lines.0);
        }
        control(ui);
    });
    picked && on == Some(false)
}

pub(in crate::settings_window) fn detail_row(
    ui: &mut Ui,
    title: &str,
    detail: &str,
    control: impl FnOnce(&mut Ui),
) {
    detail_row_tip(ui, (title, detail), "", control);
}

pub(in crate::settings_window) fn detail_row_tip(
    ui: &mut Ui,
    (title, detail): (&str, &str),
    tip: &str,
    control: impl FnOnce(&mut Ui),
) {
    flagged_row(ui, (title, detail), tip, None, control);
}

pub(in crate::settings_window) fn flagged_row(
    ui: &mut Ui,
    (title, detail): (&str, &str),
    tip: &str,
    flag: Option<(Icon, Color32)>,
    control: impl FnOnce(&mut Ui),
) {
    let t = Tokens::get(ui.ctx());
    let size = vec2(ui.available_width(), 52.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    search::touch(ui, title, &response, false);
    search::cue(ui, title, rect);
    let name = ui.scope_id().with(("detail_row", title));
    let builder = UiBuilder::new()
        .max_rect(rect)
        .layout(Layout::right_to_left(Align::Center));
    let mut right = ui.new_child(builder);
    shared::labelled(&mut right, name, control);
    let room = (rect.width() - right.min_rect().width() - 16.0).max(40.0);
    let fit = |text: RichText, room: f32| {
        let wrap = Some(egui::TextWrapMode::Truncate);
        egui::WidgetText::from(text).into_galley(ui, wrap, room, egui::TextStyle::Body)
    };
    const MARK: f32 = 13.0;
    let indent = if flag.is_some() { MARK + 5.0 } else { 0.0 };
    let tone = flag.map_or(t.muted, |(_, c)| c);
    let top = fit(RichText::new(title).size(t.text).color(t.ink), room);
    let low = RichText::new(detail).size(t.text_small).color(tone);
    let low = fit(low, room - indent);
    let gap = 2.0;
    let y = rect.center().y - (top.size().y + gap + low.size().y) / 2.0;
    let at = pos2(rect.left(), y);
    let top_rect = Rect::from_min_size(at, top.size());
    let low_at = pos2(rect.left() + indent, top_rect.bottom() + gap);
    let cut = top.elided || low.elided;
    if let Some((icon, color)) = flag {
        let mid = pos2(rect.left() + MARK / 2.0, low_at.y + low.size().y / 2.0);
        let mark = Rect::from_center_size(mid, Vec2::splat(MARK));
        icon.image(ui, MARK).tint(color).paint_at(ui, mark);
    }
    let painter = ui.painter();
    painter.galley(at, top, t.ink);
    painter.galley(low_at, low, tone);
    let named = ui.interact(top_rect, name, Sense::hover());
    named.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, title));
    let told = match (cut, tip.is_empty()) {
        (_, false) => tip.to_owned(),
        (true, true) => format!("{title}\n{detail}"),
        (false, true) => return,
    };
    let lines = Rect::from_min_max(at, pos2(rect.left() + room, rect.bottom()));
    let whole = ui.interact(lines, name.with("whole"), Sense::hover());
    whole.on_hover_text(told);
}

#[cfg(target_arch = "wasm32")]
pub(in crate::settings_window) fn pending(ui: &mut Ui, text: &str) {
    let t = Tokens::get(ui.ctx());
    ui.add_space(8.0);
    ui.horizontal_wrapped(|ui| {
        ui.add(Icon::Clock.image(ui, 13.0).tint(t.muted));
        ui.label(RichText::new(text).size(t.text_small).color(t.muted));
    });
}

pub(in crate::settings_window) fn note(ui: &mut Ui, text: &str) {
    let t = Tokens::get(ui.ctx());
    ui.add_space(8.0);
    ui.label(RichText::new(text).size(t.text_small).color(t.muted));
}
