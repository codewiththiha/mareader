//! Space's small pieces: captions over groups, tags to read, raised paper,
//! and the plain text buttons rows act with.

use egui::text::{LayoutJob, TextFormat};
use egui::{Color32, CursorIcon, FontId, Rect, Response, Sense, Stroke, Ui, vec2};
use mareader_appearance::ToastSwatch;
use mareader_library::WordStatus;

use crate::icons::Icon;
use crate::theme::{self, Tokens};

/// Raised paper's corners: the stat cards and the rows' sheet.
pub(super) const ROUND: f32 = 16.0;

/// A small spaced caption in capitals, over a group of choices.
pub(super) fn caption(ui: &mut Ui, text: &str, t: &Tokens) {
    let format = TextFormat {
        font_id: theme::medium(11.5),
        color: t.muted,
        extra_letter_spacing: 0.9,
        ..TextFormat::default()
    };
    let job = LayoutJob::single_section(text.to_uppercase(), format);
    ui.add(egui::Label::new(job).selectable(false));
}

/// Muted words at `size`.
pub(super) fn quiet(ui: &mut Ui, text: &str, size: f32, t: &Tokens) -> Response {
    let words = egui::RichText::new(text).size(size).color(t.muted);
    ui.add(egui::Label::new(words).selectable(false))
}

/// A tag: `text` in `ink` on a rounded `fill`, `round` at the corners.
pub(super) fn tag(ui: &mut Ui, text: &str, colors: (Color32, Color32), round: f32) -> Response {
    crate::shared::pill_tag(ui, text, colors, round)
}

/// A book title as readers see it: escapes undone, stray stars gone.
pub(super) fn title(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut chars = raw.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => {
                if let Some(next) = chars.next() {
                    out.push(next);
                }
            }
            '*' => {}
            _ => out.push(c),
        }
    }
    out.replace("( ", "(").replace(" )", ")").trim().to_owned()
}

/// Quoted matter with stray stars dropped; multiplication stars stay.
pub(super) fn clean(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    for (i, c) in chars.iter().enumerate() {
        let star = *c == '*'
            && !(i > 0
                && chars[i - 1].is_alphanumeric()
                && chars.get(i + 1).is_some_and(|n| n.is_alphanumeric()));
        if !star {
            out.push(*c);
        }
    }
    out
}

/// A calm empty panel with a Clear filters button under it; true on click.
pub(super) fn empty_reset(ui: &mut Ui, icon: Icon, title: &str, hint: &str, t: &Tokens) -> bool {
    let area = ui.available_rect_before_wrap();
    let top = Rect::from_min_max(
        area.min,
        egui::pos2(area.max.x, area.min.y + area.height() * 0.62),
    );
    ui.scope_builder(
        egui::UiBuilder::new()
            .max_rect(top)
            .layout(egui::Layout::top_down(egui::Align::Min)),
        |ui| {
            crate::shared::panel_empty(ui, Some(icon), title, hint);
        },
    );
    let mut clicked = false;
    ui.vertical_centered(|ui| {
        let button = egui::Button::new(egui::RichText::new("Clear filters").color(t.ink))
            .fill(t.card)
            .stroke(Stroke::new(1.0, t.line))
            .corner_radius(10.0);
        clicked = ui.add(button).clicked();
    });
    clicked
}

/// A word's level, in a quiet square tag.
pub(super) fn level(ui: &mut Ui, band: u8, t: &Tokens) -> Response {
    let colors = (t.ink.gamma_multiply(0.8), t.ink.gamma_multiply(0.07));
    tag(ui, mareader_cefr::label(band), colors, 6.0)
}

/// The ink and fill a status reads in: green, amber or red.
pub(super) fn status(status: WordStatus, t: &Tokens) -> (Color32, Color32) {
    match status {
        WordStatus::Memorized => swatch(t.toast.info),
        WordStatus::Learning => swatch(t.toast.warning),
        WordStatus::Missed => swatch(t.toast.error),
    }
}

/// A swatch's mark on its soft fill.
pub(super) fn swatch(s: ToastSwatch) -> (Color32, Color32) {
    (theme::color(s.mark), theme::color(s.soft))
}

/// A plain button: a mark and words, `label` naming it in full.
pub(super) fn text_button(
    ui: &mut Ui,
    (icon, words): (Icon, &str),
    label: &str,
    ink: Color32,
) -> Response {
    let t = Tokens::get(ui.ctx());
    let font = FontId::proportional(t.text_small + 1.0);
    let galley = ui.painter().layout_no_wrap(words.to_owned(), font, ink);
    let size = vec2(16.0 + 6.0 + galley.size().x + 12.0, 26.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(rect, 6.0, t.hover);
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let mark = Rect::from_center_size(rect.left_center() + vec2(14.0, 0.0), vec2(15.0, 15.0));
    icon.paint(ui, mark, ink);
    let at = egui::pos2(mark.right() + 6.0, rect.center().y - galley.size().y / 2.0);
    ui.painter().galley(at, galley, ink);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
    resp
}

/// Words that open what they name: `ink`, then the accent and underlined
/// under the pointer; wrapped to the room left when `wrap`.
pub(super) fn link(ui: &mut Ui, words: egui::RichText, wrap: bool, label: &str) -> Response {
    let t = Tokens::get(ui.ctx());
    let mode = match wrap {
        true => egui::TextWrapMode::Wrap,
        false => egui::TextWrapMode::Extend,
    };
    let text = egui::WidgetText::from(words);
    let font = egui::FontSelection::Default;
    let galley = text.into_galley(ui, Some(mode), ui.available_width(), font);
    let (rect, resp) = ui.allocate_exact_size(galley.size(), Sense::click());
    let ink = match resp.hovered() {
        true => t.accent,
        false => t.ink,
    };
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        for row in &galley.rows {
            let r = row.rect().translate(rect.min.to_vec2());
            let under = Stroke::new(1.0, ink.gamma_multiply(0.6));
            ui.painter().hline(r.x_range(), r.bottom() - 1.0, under);
        }
    }
    ui.painter()
        .galley_with_override_text_color(rect.min, galley, ink);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Link, true, label));
    resp
}
