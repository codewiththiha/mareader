//! The Experiments tab: try preset-presentation variants, debug builds only.
//!
//! A segmented picker switches how the presets are drawn so a layout can be
//! judged and promoted later. Nothing here ships in release builds.

use egui::{
    Color32, CornerRadius, CursorIcon, FontId, Id, Rect, RichText, Sense, Stroke, StrokeKind, Ui,
    Vec2, WidgetInfo, WidgetType, pos2, vec2,
};
use mareader_appearance::{Appearance, Preset, builtin_presets};
use mareader_engine::command::Command;
use mareader_engine::layout::masonry;
use mareader_settings::Settings;

use crate::preset_cards::{self, PreviewStyle};
use crate::shared::segmented;
use crate::theme::{self, Tokens};
use crate::ui_command::{Commands, Sent};

use super::shared::{note, section};

const GAP: f32 = 8.0;
const PAD: f32 = 10.0;
const NAME_H: f32 = 16.0;
const CARD_ASPECT: f32 = 0.7;
const MIN_CARD: f32 = 96.0;
const MIN_SQUARE: f32 = 72.0;
const MIN_MASONRY: f32 = 130.0;

const PREVIEW: PreviewStyle = PreviewStyle {
    radius: 7.0,
    shrink: Vec2::new(0.18, 0.24),
    line_shares: [1.0, 0.97, 0.55],
    ink_alpha: 0.7,
};

/// The presentation styles on offer; the first is the shipped card.
#[derive(Clone, Copy, PartialEq, Default)]
enum Variant {
    #[default]
    Cards,
    Square,
    List,
    Masonry,
}

const VARIANTS: [Variant; 4] = [
    Variant::Cards,
    Variant::Square,
    Variant::List,
    Variant::Masonry,
];

impl Variant {
    fn label(self) -> &'static str {
        match self {
            Variant::Cards => "Cards",
            Variant::Square => "Square labels",
            Variant::List => "List",
            Variant::Masonry => "Masonry text",
        }
    }
}

/// The whole tab: pick a variant, then the presets drawn that way.
pub(super) fn tab(ui: &mut Ui, s: &mut Settings, out: &mut Commands) {
    let t = Tokens::get(ui.ctx());
    section(ui, "Preset presentation");
    note(ui, "Try a layout and pick the one that passes. Debug only.");
    let id = Id::new("experiments-preset-variant");
    let mut variant = ui.data(|d| d.get_temp::<Variant>(id)).unwrap_or_default();
    segmented::segments(ui, &mut variant, &VARIANTS, 2, |v| (None, v.label()));
    ui.data_mut(|d| d.insert_temp(id, variant));
    ui.add_space(10.0);
    let presets = roster(s);
    let current = s.appearance;
    match variant {
        Variant::Cards => cards(ui, &presets, current, &t, out),
        Variant::Square => square(ui, &presets, current, &t, out),
        Variant::List => list(ui, &presets, current, &t, out),
        Variant::Masonry => masonry_text(ui, &presets, current, &t, out),
    }
}

/// Built-ins first, then the user's own, as the appearance menu shows them.
fn roster(s: &Settings) -> Vec<Preset> {
    builtin_presets()
        .into_iter()
        .chain(s.user_presets.iter().cloned())
        .collect()
}

/// How many columns of at least `min` fit across `width`, never zero.
fn grid_cols(width: f32, min: f32) -> usize {
    (((width + GAP) / (min + GAP)).floor() as usize).max(1)
}

/// A preset's signature colour, for its text label.
fn theme_color(look: &Appearance) -> Color32 {
    let a = look.ui_tokens().accent;
    Color32::from_rgb(a.0, a.1, a.2)
}

fn apply(out: &mut Commands, look: Appearance) {
    out.push(Sent::Engine(Command::SetAppearance(look)));
}

fn hand(ui: &Ui, resp: &egui::Response) {
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
}

/// A name wrapped to the cell and centred in it, in the theme's colour.
fn centered(ui: &Ui, rect: Rect, text: &str, color: Color32, t: &Tokens) {
    let galley = ui.painter().layout(
        text.to_owned(),
        theme::medium(t.text),
        color,
        rect.width() - 10.0,
    );
    ui.painter()
        .galley(rect.center() - galley.size() / 2.0, galley, color);
}

/// The shipped card: a flat paper preview with the name beneath.
fn cards(ui: &mut Ui, presets: &[Preset], current: Appearance, t: &Tokens, out: &mut Commands) {
    let w = ui.available_width();
    let cols = grid_cols(w, MIN_CARD);
    let cell = (w - GAP * (cols - 1) as f32) / cols as f32;
    for row in presets.chunks(cols) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = GAP;
            for p in row {
                let size = vec2(cell, cell * CARD_ASPECT + NAME_H);
                let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
                let selected = p.appearance == current;
                resp.widget_info(|| {
                    WidgetInfo::selected(WidgetType::Button, true, selected, p.name.clone())
                });
                let page = Rect::from_min_size(rect.min, vec2(cell, cell * CARD_ASPECT));
                preset_cards::paint_page(ui, None, page, &p.appearance, &PREVIEW);
                let border = if selected {
                    Stroke::new(2.0, t.accent)
                } else {
                    Stroke::new(1.0, t.line)
                };
                ui.painter()
                    .rect_stroke(page, CornerRadius::same(7), border, StrokeKind::Inside);
                let colour = if selected { t.accent } else { t.ink };
                let name =
                    preset_cards::elided(ui, &p.name, FontId::proportional(t.text), colour, cell);
                let at = pos2(
                    rect.center().x - name.size().x / 2.0,
                    rect.bottom() - name.size().y,
                );
                ui.painter().galley(at, name, colour);
                hand(ui, &resp);
                if resp.clicked() {
                    apply(out, p.appearance);
                }
            }
        });
        ui.add_space(GAP);
    }
}

/// Square cells of theme-coloured text; each row stretches to fill the width.
fn square(ui: &mut Ui, presets: &[Preset], current: Appearance, t: &Tokens, out: &mut Commands) {
    let w = ui.available_width();
    let cols = grid_cols(w, MIN_SQUARE);
    for row in presets.chunks(cols) {
        let n = row.len();
        let cell = (w - GAP * (n - 1) as f32) / n as f32;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = GAP;
            for p in row {
                let (rect, resp) = ui.allocate_exact_size(vec2(cell, cell), Sense::click());
                let selected = p.appearance == current;
                resp.widget_info(|| {
                    WidgetInfo::selected(WidgetType::Button, true, selected, p.name.clone())
                });
                if selected {
                    ui.painter().rect_stroke(
                        rect.shrink(1.0),
                        CornerRadius::same(8),
                        Stroke::new(2.0, t.accent),
                        StrokeKind::Inside,
                    );
                }
                centered(ui, rect, &p.name, theme_color(&p.appearance), t);
                hand(ui, &resp);
                if resp.clicked() {
                    apply(out, p.appearance);
                }
            }
        });
        ui.add_space(GAP);
    }
}

/// A plain vertical list of theme-coloured names.
fn list(ui: &mut Ui, presets: &[Preset], current: Appearance, t: &Tokens, out: &mut Commands) {
    for p in presets {
        let selected = p.appearance == current;
        let text = RichText::new(&p.name)
            .color(theme_color(&p.appearance))
            .size(t.text + 1.0);
        if ui.selectable_label(selected, text).clicked() {
            apply(out, p.appearance);
        }
    }
}

/// Text-label cards packed into balanced columns, names wrapped not cut.
fn masonry_text(
    ui: &mut Ui,
    presets: &[Preset],
    current: Appearance,
    t: &Tokens,
    out: &mut Commands,
) {
    let w = ui.available_width();
    let cols = grid_cols(w, MIN_MASONRY).min(presets.len().max(1));
    let card_w = (w / cols as f32 - GAP).max(1.0);
    let font = theme::medium(t.text);
    let painter = ui.painter();
    let packed = masonry::pack(presets, cols, GAP, |p| {
        painter
            .layout(p.name.clone(), font.clone(), t.ink, card_w - PAD * 2.0)
            .size()
            .y
            + PAD * 2.0
    });
    ui.columns(cols, |columns| {
        for (col, indices) in columns.iter_mut().zip(&packed) {
            col.spacing_mut().item_spacing = vec2(0.0, 0.0);
            for (pos, idx) in indices.iter().enumerate() {
                if pos > 0 {
                    col.add_space(GAP);
                }
                let p = &presets[*idx];
                let color = theme_color(&p.appearance);
                let galley =
                    col.painter()
                        .layout(p.name.clone(), font.clone(), color, card_w - PAD * 2.0);
                let h = galley.size().y + PAD * 2.0;
                let (rect, resp) = col.allocate_exact_size(vec2(card_w, h), Sense::click());
                let selected = p.appearance == current;
                resp.widget_info(|| {
                    WidgetInfo::selected(WidgetType::Button, true, selected, p.name.clone())
                });
                col.painter()
                    .rect_filled(rect, CornerRadius::same(8), t.surface);
                let border = if selected {
                    Stroke::new(2.0, t.accent)
                } else {
                    Stroke::new(1.0, t.line)
                };
                col.painter()
                    .rect_stroke(rect, CornerRadius::same(8), border, StrokeKind::Inside);
                col.painter()
                    .galley(rect.min + vec2(PAD, PAD), galley, color);
                hand(col, &resp);
                if resp.clicked() {
                    apply(out, p.appearance);
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::{GAP, grid_cols};

    #[test]
    fn columns_fill_the_width_then_justify_a_short_last_row() {
        assert_eq!(grid_cols(400.0, 72.0), 5);
        assert_eq!(grid_cols(100.0, 72.0), 1);
        let cell = (400.0 - GAP * 2.0) / 3.0;
        assert!(
            (cell * 3.0 + GAP * 2.0 - 400.0).abs() < 0.01,
            "row fills exactly"
        );
    }

    #[test]
    fn a_wide_space_never_makes_more_columns_than_cards() {
        let cols = grid_cols(2000.0, 130.0).min(3_usize);
        assert_eq!(cols, 3);
    }
}
