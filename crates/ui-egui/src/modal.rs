//! The one modal: a centred card over a dimmed window, and its parts.

use egui::{
    Align, Button, Color32, Context, Frame, Id, Key, Label, Layout, Margin, Modal, ModalResponse,
    Rect, RichText, ScrollArea, Stroke, Ui, pos2, vec2,
};

use crate::icons::Icon;
use crate::shared;
use crate::theme::{self, Tokens};

/// Room for the switch beside a switch card's words.
const SWITCH_ROOM: f32 = 48.0;

/// What a card's frame, heading and buttons need; the body scrolls in the rest.
const CHROME_ROOM: f32 = 150.0;

/// Floor for the body, so a very short window still shows a row or two.
const MIN_BODY_ROOM: f32 = 96.0;

/// A modal card, always in the middle of the window.
pub struct Dialog {
    id: Id,
    margin: i8,
}

impl Dialog {
    pub fn new(id: impl egui::AsId) -> Self {
        Self {
            id: Id::new(id),
            margin: 16,
        }
    }

    /// The card's inner margin; panels that draw to their edges pass 0.
    pub fn margin(mut self, margin: i8) -> Self {
        self.margin = margin;
        self
    }

    /// Draws the card; a click outside or Escape asks it to close.
    pub fn show<R>(self, ctx: &Context, add: impl FnOnce(&mut Ui) -> R) -> ModalResponse<R> {
        let t = Tokens::get(ctx);
        let frame = Frame::new()
            .fill(t.surface)
            .stroke(Stroke::new(1.0, t.line))
            .corner_radius(t.radius_lg)
            .inner_margin(Margin::same(self.margin))
            .shadow(ctx.global_style().visuals.window_shadow);
        // egui's own area: centred, keyed by the dialog, so focus stays in.
        crate::z_order::register(
            ctx,
            crate::z_order::Tier::Modal,
            crate::z_order::layer(crate::z_order::Tier::Modal, self.id),
        );
        Modal::new(self.id)
            .frame(frame)
            .backdrop_color(backdrop(&t))
            .show(ctx, add)
    }
}

/// Shared confirmation alert builder over [`Dialog`].
pub struct ConfirmAlert<'a> {
    id: Id,
    width: f32,
    mark: Option<(Icon, Color32)>,
    title: &'a str,
    message: Option<&'a str>,
    confirm_label: &'a str,
    cancel_label: &'a str,
    destructive: bool,
    enter_confirms: bool,
}

impl<'a> ConfirmAlert<'a> {
    pub fn new(id: impl egui::AsId, title: &'a str, confirm_label: &'a str) -> Self {
        Self {
            id: Id::new(id),
            width: 390.0,
            mark: None,
            title,
            message: None,
            confirm_label,
            cancel_label: "Cancel",
            destructive: false,
            enter_confirms: false,
        }
    }

    pub fn width(mut self, width: f32) -> Self {
        self.width = width;
        self
    }

    pub fn mark(mut self, icon: Icon, tint: Color32) -> Self {
        self.mark = Some((icon, tint));
        self
    }

    pub fn message(mut self, message: &'a str) -> Self {
        self.message = Some(message);
        self
    }

    pub fn cancel_label(mut self, label: &'a str) -> Self {
        self.cancel_label = label;
        self
    }

    pub fn destructive(mut self, destructive: bool) -> Self {
        self.destructive = destructive;
        self
    }

    pub fn enter_confirms(mut self, enter_confirms: bool) -> Self {
        self.enter_confirms = enter_confirms;
        self
    }

    /// Shows the alert; `Some(true)` confirms and `Some(false)` cancels.
    pub fn show(self, ctx: &Context) -> Option<bool> {
        self.show_with(ctx, |_, _| {})
    }

    /// Shows the alert with extra body content and a mutable confirm label.
    pub fn show_with(self, ctx: &Context, body: impl FnOnce(&mut Ui, &mut String)) -> Option<bool> {
        let t = Tokens::get(ctx);
        let mut choice = None;
        let mut label = self.confirm_label.to_owned();
        let shown = Dialog::new(self.id).show(ctx, |ui| {
            let max_w = (ctx.content_rect().width() - 64.0).clamp(180.0, self.width);
            ui.set_width(max_w);
            ui.spacing_mut().item_spacing.y = 10.0;
            heading(ui, self.mark, self.title, self.message, &t);
            let room = (ctx.content_rect().height() - CHROME_ROOM).max(MIN_BODY_ROOM);
            ScrollArea::vertical()
                .id_salt(self.id.with("body"))
                .auto_shrink([false, true])
                .max_height(room)
                .show(ui, |ui| body(ui, &mut label));
            ui.add_space(2.0);
            let fill = if self.destructive { t.danger } else { t.accent };
            let enter = self.enter_confirms
                && ui.ctx().memory(|m| m.focused().is_none())
                && ui.input(|i| i.key_pressed(Key::Enter));
            buttons(ui, |ui| {
                if primary(ui, &label, fill, &t).clicked() || enter {
                    choice = Some(true);
                }
                if quiet(ui, self.cancel_label, &t).clicked() {
                    choice = Some(false);
                }
            });
        });
        if choice.is_none() && shown.should_close() {
            choice = Some(false);
        }
        choice
    }
}

/// Modal header with optional icon, strong title, trailing UI, and Close.
pub fn header_bar(
    ui: &mut Ui,
    icon: Option<Icon>,
    title_text: &str,
    close_label: &str,
    trailing: impl FnOnce(&mut Ui),
) -> bool {
    let t = Tokens::get(ui.ctx());
    ui.horizontal(|ui| {
        if let Some(icon) = icon {
            ui.add(icon.image(ui, 18.0).tint(t.ink));
        }
        let head = RichText::new(title_text).size(t.text + 2.5);
        ui.label(head.color(t.ink).strong());
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let shut = shared::small_icon_button(ui, Icon::Close, close_label).clicked();
            trailing(ui);
            shut
        })
        .inner
    })
    .inner
}

/// Dim enough to set the card apart, light enough to keep the place.
fn backdrop(t: &Tokens) -> Color32 {
    Color32::from_black_alpha(if t.dark { 90 } else { 48 })
}

/// A card's heading alone.
pub fn title(ui: &mut Ui, text: &str, t: &Tokens) {
    heading(ui, None, text, None, t);
}

/// An optional mark, the question, and a quieter line under it.
pub fn heading(
    ui: &mut Ui,
    mark: Option<(Icon, Color32)>,
    title: &str,
    message: Option<&str>,
    t: &Tokens,
) {
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        if let Some((icon, tint)) = mark {
            ui.add(icon.image(ui, 18.0).tint(tint));
        }
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            let text = RichText::new(title).font(theme::medium(15.0)).color(t.ink);
            ui.add(Label::new(text).wrap());
            if let Some(message) = message {
                ui.add(Label::new(RichText::new(message).color(t.muted)).wrap());
            }
        });
    });
}

/// A right-aligned row: the first button added sits rightmost.
/// Cross-aligns `Min`: `Center` fills the row to the available height, and
/// the card adopts that height, keeping the tallest size it ever had.
pub fn buttons(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    ui.with_layout(Layout::right_to_left(Align::Min), add);
}

/// The filled button that does the thing.
pub fn primary(ui: &mut Ui, label: &str, fill: Color32, t: &Tokens) -> egui::Response {
    let button = shared::primary_button(ui, None, label, fill, t).min_size(vec2(84.0, 30.0));
    ui.add(button)
}

/// A quiet button beside it.
pub fn quiet(ui: &mut Ui, label: &str, t: &Tokens) -> egui::Response {
    let button = Button::new(RichText::new(label).color(t.ink))
        .corner_radius(t.radius)
        .min_size(vec2(72.0, 30.0));
    ui.add(button)
}

/// A switch with its meaning; `warn` tints the card while it's on.
pub fn switch_card(
    ui: &mut Ui,
    on: &mut bool,
    label: &str,
    note: &str,
    warn: Option<Color32>,
    t: &Tokens,
) {
    let hot = warn.filter(|_| *on);
    let fill = hot.map_or(Color32::TRANSPARENT, |c| c.gamma_multiply(0.1));
    let line = hot.map_or(t.line, |c| c.gamma_multiply(0.5));
    Frame::new()
        .fill(fill)
        .stroke(Stroke::new(1.0, line))
        .corner_radius(t.radius)
        .inner_margin(Margin::symmetric(12, 10))
        .show(ui, |ui| {
            // Words in the flow beside the switch; a row would centre them low.
            ui.set_width(ui.available_width());
            let room = (ui.available_width() - SWITCH_ROOM).max(0.0);
            let layout = Layout::top_down(Align::Min);
            let words = ui.allocate_ui_with_layout(vec2(room, 0.0), layout, |ui| {
                ui.set_width(room);
                ui.spacing_mut().item_spacing.y = 2.0;
                let ink = hot.unwrap_or(t.ink);
                ui.add(Label::new(RichText::new(label).color(ink)).wrap());
                let small = RichText::new(note).size(t.text_small).color(t.muted);
                ui.add(Label::new(small).wrap());
            });
            let mid = pos2(ui.max_rect().right() - 18.0, words.response.rect.center().y);
            let at = Rect::from_center_size(mid, vec2(36.0, 20.0));
            ui.put(at, |ui: &mut Ui| shared::switch(ui, on, label));
        });
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    /// Rust files under `dir`, with their text.
    fn sources(dir: &Path, out: &mut Vec<(String, String)>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for path in entries.flatten().map(|e| e.path()) {
            if path.is_dir() {
                sources(&path, out);
            } else if path.extension().is_some_and(|e| e == "rs") {
                let text = std::fs::read_to_string(&path).unwrap_or_default();
                out.push((path.display().to_string(), text));
            }
        }
    }

    /// The alert card's rect once it settles, drawing `first` rows then `then`.
    fn probe(size: egui::Vec2, first: usize, then: usize) -> egui::Rect {
        let mut h = crate::testing::ui_harness(size, 0u32, move |ui, frame| {
            let rows = if *frame < 12 { first } else { then };
            *frame += 1;
            let _ = ConfirmAlert::new("probe", "Remove the shelf “Poetry”?", "Remove")
                .width(440.0)
                .show_with(ui.ctx(), |ui, _| {
                    let mut on = false;
                    for _ in 0..rows {
                        switch_card(
                            ui,
                            &mut on,
                            "Remove everything inside",
                            "Off, its books stay in the library.",
                            None,
                            &Tokens::get(ui.ctx()),
                        );
                    }
                });
        });
        h.run_steps(12);
        h.run_steps(12);
        let screen = h.ctx.content_rect();
        let ids: Vec<egui::LayerId> = h.ctx.memory(|m| m.layer_ids().collect());
        let mut card = egui::Rect::NOTHING;
        for id in ids {
            if let Some(rect) = h.ctx.memory(|m| m.area_rect(id.id)) {
                let smaller = rect.width() < screen.width() - 1.0;
                if smaller && rect.width() > card.width() {
                    card = rect;
                }
            }
        }
        card
    }

    #[test]
    fn the_card_hugs_its_rows() {
        let size = egui::vec2(900.0, 700.0);
        let one = probe(size, 1, 1).height();
        let two = probe(size, 2, 2).height();
        let back = probe(size, 2, 1).height();
        assert!(two > one + 40.0, "a row adds its height: {one} -> {two}");
        assert!(
            (back - one).abs() < 1.0,
            "the card keeps the size of a row that went: {one} snug, {back} after"
        );
    }

    #[test]
    fn a_tall_alert_stays_inside_a_short_window() {
        let size = egui::vec2(900.0, 320.0);
        let card = probe(size, 5, 5);
        assert!(
            card.height() <= size.y - 16.0,
            "card {} in a {} window",
            card.height(),
            size.y
        );
    }

    #[test]
    fn the_card_ignores_the_window_height() {
        let short = probe(egui::vec2(900.0, 700.0), 1, 1).height();
        let tall = probe(egui::vec2(900.0, 1100.0), 1, 1).height();
        assert!((short - tall).abs() < 1.0, "{short} at 700, {tall} at 1100");
    }

    #[test]
    fn every_modal_goes_through_the_dialog() {
        let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut files = Vec::new();
        sources(&src, &mut files);
        assert!(files.len() > 10, "found the sources");
        let own = |p: &str| p.ends_with("modal.rs");
        let needle = ["Modal", "::new("].concat();
        let stray: Vec<&str> = (files.iter())
            .filter(|(p, text)| !own(p) && text.contains(&needle))
            .map(|(p, _)| p.as_str())
            .collect();
        assert!(stray.is_empty(), "use modal::Dialog in {stray:?}");
    }
}
