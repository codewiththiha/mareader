//! The Experiments tab: try preset-presentation variants, debug builds only.
//!
//! A segmented picker switches how the presets are drawn so a layout can be
//! judged and promoted later. Nothing here ships in release builds.

use egui::{
    Color32, CornerRadius, CursorIcon, Id, Rect, Sense, Stroke, StrokeKind, Ui, WidgetInfo,
    WidgetType, vec2,
};
use mareader_appearance::{Appearance, Preset, builtin_presets};
use mareader_engine::command::Command;
use mareader_settings::Settings;

use crate::shared::segmented;
use crate::theme::{self, Tokens};
use crate::ui_command::{Commands, Sent};

use super::shared::{note, section};

const GAP: f32 = 8.0;
const PAD_Y: f32 = 8.0;
const MIN_SQUARE: f32 = 72.0;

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

/// A label's background: bare text, a rounded card, or a full pill.
#[derive(Clone, Copy)]
enum Skin {
    Bare,
    Card,
    Pill,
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
        Variant::Cards => flow(ui, &presets, current, &t, out, Skin::Pill),
        Variant::Square => square(ui, &presets, current, &t, out),
        Variant::List => flow(ui, &presets, current, &t, out, Skin::Bare),
        Variant::Masonry => flow(ui, &presets, current, &t, out, Skin::Card),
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

/// The subset of `items` summing closest to `capacity` without going over.
fn best_row(items: &[usize], widths: &[f32], capacity: f32) -> Vec<usize> {
    let cap = capacity.floor().max(0.0) as usize;
    let ws: Vec<usize> = items.iter().map(|&i| widths[i].ceil() as usize).collect();
    let mut reach = vec![false; cap + 1];
    let mut from = vec![usize::MAX; cap + 1];
    let mut prev = vec![0usize; cap + 1];
    reach[0] = true;
    for (k, &w) in ws.iter().enumerate() {
        if w == 0 || w > cap {
            continue;
        }
        for s in (w..=cap).rev() {
            if !reach[s] && reach[s - w] {
                reach[s] = true;
                from[s] = k;
                prev[s] = s - w;
            }
        }
    }
    let mut best = 0;
    for s in (0..=cap).rev() {
        if reach[s] {
            best = s;
            break;
        }
    }
    let mut chosen = Vec::new();
    let mut s = best;
    while s > 0 && from[s] != usize::MAX {
        chosen.push(items[from[s]]);
        s = prev[s];
    }
    if chosen.is_empty() {
        chosen.push(items[0]);
    }
    chosen
}

/// Fill each row as fully as possible, then repeat with what is left.
fn pack_rows(widths: &[f32], capacity: f32) -> Vec<Vec<usize>> {
    let mut remaining: Vec<usize> = (0..widths.len()).collect();
    let mut rows = Vec::new();
    while !remaining.is_empty() {
        let row = best_row(&remaining, widths, capacity);
        remaining.retain(|i| !row.contains(i));
        rows.push(row);
    }
    rows
}

/// A label's background fill and border, accent-ringed when selected.
fn draw_bg(ui: &Ui, rect: Rect, radius: f32, selected: bool, t: &Tokens) {
    let r = CornerRadius::same(radius as u8);
    ui.painter().rect_filled(rect, r, t.surface);
    let border = if selected {
        Stroke::new(2.0, t.accent)
    } else {
        Stroke::new(1.0, t.line)
    };
    ui.painter()
        .rect_stroke(rect, r, border, StrokeKind::Inside);
}

/// Content-sized labels packed into full rows, spread space-between.
fn flow(
    ui: &mut Ui,
    presets: &[Preset],
    current: Appearance,
    t: &Tokens,
    out: &mut Commands,
    skin: Skin,
) {
    let w = ui.available_width();
    let font = theme::medium(t.text);
    let pad_x = match skin {
        Skin::Bare => 8.0,
        Skin::Card => 12.0,
        Skin::Pill => 16.0,
    };
    let h = t.text + PAD_Y * 2.0;
    let widths: Vec<f32> = presets
        .iter()
        .map(|p| {
            ui.painter()
                .layout_no_wrap(p.name.clone(), font.clone(), t.ink)
                .size()
                .x
                + pad_x * 2.0
        })
        .collect();
    for row in pack_rows(&widths, w) {
        let sum: f32 = row.iter().map(|&i| widths[i]).sum();
        let n = row.len();
        let gap = if n > 1 {
            ((w - sum) / (n - 1) as f32).max(0.0)
        } else {
            0.0
        };
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            for (k, &i) in row.iter().enumerate() {
                if k > 0 {
                    ui.add_space(gap);
                }
                let p = &presets[i];
                let (rect, resp) =
                    ui.allocate_exact_size(vec2(widths[i].min(w), h), Sense::click());
                let selected = p.appearance == current;
                resp.widget_info(|| {
                    WidgetInfo::selected(WidgetType::Button, true, selected, p.name.clone())
                });
                match skin {
                    Skin::Bare => {}
                    Skin::Card => draw_bg(ui, rect, 8.0, selected, t),
                    Skin::Pill => draw_bg(ui, rect, h / 2.0, selected, t),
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

#[cfg(test)]
mod tests {
    use super::{GAP, grid_cols, pack_rows};

    fn sum(row: &[usize], w: &[f32]) -> f32 {
        row.iter().map(|&i| w[i]).sum()
    }

    #[test]
    fn a_row_fills_exactly_when_a_subset_hits_the_capacity() {
        let w = [3.0, 3.0, 3.0, 2.0, 2.0];
        let rows = pack_rows(&w, 10.0);
        assert_eq!(sum(&rows[0], &w), 10.0, "two 3s and two 2s fill 10");
        assert_eq!(rows.len(), 2);
    }

    #[test]
    fn a_nine_fill_beats_eight_when_no_ten_exists() {
        let w = [3.0, 3.0, 3.0, 3.0, 2.0];
        let rows = pack_rows(&w, 10.0);
        assert_eq!(sum(&rows[0], &w), 9.0, "three 3s");
        assert_eq!(sum(&rows[1], &w), 5.0, "a 3 and a 2");
    }

    #[test]
    fn every_label_lands_exactly_once() {
        let w = [40.0, 90.0, 60.0, 30.0, 75.0, 50.0];
        let rows = pack_rows(&w, 150.0);
        let mut seen: Vec<usize> = rows.concat();
        seen.sort_unstable();
        assert_eq!(seen, vec![0, 1, 2, 3, 4, 5]);
        assert!(rows.iter().all(|r| sum(r, &w) <= 150.0));
    }

    #[test]
    fn square_columns_justify_a_short_last_row() {
        assert_eq!(grid_cols(400.0, 72.0), 5);
        let cell = (400.0 - GAP * 2.0) / 3.0;
        assert!((cell * 3.0 + GAP * 2.0 - 400.0).abs() < 0.01);
    }
}
