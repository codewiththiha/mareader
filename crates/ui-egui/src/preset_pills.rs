//! Preset pills packed into rows that fill the width as fully as possible.

use egui::{
    Color32, CornerRadius, FontId, Rect, Sense, Stroke, StrokeKind, Ui, UiBuilder, WidgetInfo,
    pos2, vec2,
};
use mareader_appearance::{Appearance, Preset};
use mareader_engine::command::Command;

use crate::preset_cards::{self, DeleteStyle};
use crate::shared;
use crate::theme::Tokens;
use crate::ui_command::{Commands, Sent};

/// One gap for both directions, so rows and columns breathe alike.
const GAP: f32 = 6.0;

/// Room left under the last row, so the next control is not glued to it.
const BOTTOM: f32 = 8.0;

/// Packing works in quarter pixels so fractional text widths still fit exactly.
const UNIT: f32 = 4.0;

/// How each surface draws its pills.
pub(crate) struct PillStyle {
    pub font: f32,
    pub pad_x: f32,
    pub height: f32,
    pub radius: u8,
    pub delete: DeleteStyle,
    pub delete_always: bool,
    pub justify: bool,
}

/// The built-ins are a fixed set, so they may share a row out evenly.
pub(crate) fn fixed_group(user: &[Preset], presets: &[&Preset]) -> bool {
    presets.iter().all(|p| !user.iter().any(|u| u.id == p.id))
}

/// Draws a group's presets as packed pills; clicking one applies its look.
pub(crate) fn rows(
    ui: &mut Ui,
    presets: &[&Preset],
    user: &[Preset],
    a: &mut Appearance,
    out: &mut Commands,
    t: &Tokens,
    style: &PillStyle,
) {
    let font = FontId::proportional(style.font);
    let room = ui.available_width().max(1.0);
    let cap = ((room + GAP) * UNIT).floor() as usize;
    let widest = (cap as f32 / UNIT - GAP).max(1.0);
    let widths: Vec<f32> = presets
        .iter()
        .map(|p| {
            let text = ui
                .painter()
                .layout_no_wrap(p.name.clone(), font.clone(), t.ink)
                .size()
                .x;
            (text + style.pad_x * 2.0).min(widest)
        })
        .collect();
    let costs: Vec<usize> = widths
        .iter()
        .map(|w| ((w + GAP) * UNIT).ceil() as usize)
        .collect();
    let packed = pack(&costs, cap);
    let even = style.justify && packed.len() == 1;
    let spacing = ui.spacing().item_spacing.y;
    ui.spacing_mut().item_spacing.y = 0.0;
    for (idx, row) in packed.iter().enumerate() {
        if idx > 0 {
            ui.add_space(GAP);
        }
        let gap = if even && row.len() > 1 {
            let used: f32 = row.iter().map(|&i| widths[i]).sum();
            ((room - used) / (row.len() - 1) as f32).max(GAP)
        } else {
            GAP
        };
        let (band, _) = ui.allocate_exact_size(vec2(room, style.height), Sense::hover());
        let mut x = band.left();
        for &i in row {
            let cell = Rect::from_min_size(pos2(x, band.top()), vec2(widths[i], style.height));
            let mut child = ui.new_child(UiBuilder::new().max_rect(cell));
            pill(&mut child, presets[i], user, a, out, t, style);
            x += widths[i] + gap;
        }
    }
    ui.add_space(BOTTOM);
    ui.spacing_mut().item_spacing.y = spacing;
}

/// One pill: its name centred, the current look accent-filled.
fn pill(
    ui: &mut Ui,
    p: &Preset,
    user: &[Preset],
    a: &mut Appearance,
    out: &mut Commands,
    t: &Tokens,
    style: &PillStyle,
) {
    let selected = p.appearance == *a;
    let size = vec2(ui.available_width(), style.height);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let hot = ui.rect_contains_pointer(rect);
    let look = p.appearance.ui_tokens();
    let rgb = |c: mareader_appearance::Rgb| Color32::from_rgb(c.0, c.1, c.2);
    let accent = rgb(look.accent);
    let fill = rgb(look.accent_soft);
    let weight = if selected {
        2.0
    } else if hot {
        1.5
    } else {
        1.0
    };
    ui.painter().rect(
        rect,
        CornerRadius::same(style.radius),
        fill,
        Stroke::new(weight, accent),
        StrokeKind::Inside,
    );
    let colour = accent;
    let font = FontId::proportional(style.font);
    let room = rect.width() - style.pad_x * 2.0;
    let name = shared::elided(ui, &p.name, font, colour, room);
    let at = pos2(
        rect.center().x - name.size().x * 0.5,
        rect.center().y - name.size().y * 0.5,
    );
    ui.painter().galley(at, name, colour);
    let label = p.name.clone();
    resp.widget_info(|| WidgetInfo::selected(egui::Role::Button, true, selected, &label));
    let own = user.iter().any(|u| u.id == p.id);
    if own && (style.delete_always || hot) {
        let del = preset_cards::delete_badge(ui, rect, p, hot, &style.delete, t);
        if del.clicked() {
            out.push(Sent::Engine(Command::DeletePreset(p.id.clone())));
            return;
        }
    }
    if resp.clicked() {
        // Built-ins retain Theme; user presets may fix dim.
        let keep_theme = a.backdrop_dim_follow_theme && !own;
        *a = p.appearance;
        if keep_theme {
            let surface = a.ui_tokens().surface;
            a.select_theme_backdrop_dim(surface);
        }
    }
    shared::tip(&resp, &p.name, None);
}

/// Packs costs into rows of at most `cap`, reordering to fill each row fullest.
fn pack(costs: &[usize], cap: usize) -> Vec<Vec<usize>> {
    let mut left: Vec<usize> = (0..costs.len()).collect();
    let mut rows = Vec::new();
    while !left.is_empty() {
        let row = fullest(costs, &left, cap);
        left.retain(|i| !row.contains(i));
        rows.push(row);
    }
    rows
}

/// The subset of `left` summing closest to `cap` without ever going over it.
fn fullest(costs: &[usize], left: &[usize], cap: usize) -> Vec<usize> {
    let mut from: Vec<Option<(usize, usize)>> = vec![None; cap + 1];
    let mut hit = vec![false; cap + 1];
    hit[0] = true;
    for &i in left {
        let c = costs[i];
        if c == 0 || c > cap {
            continue;
        }
        for s in (c..=cap).rev() {
            if !hit[s] && hit[s - c] {
                hit[s] = true;
                from[s] = Some((s - c, i));
            }
        }
    }
    let mut best = (0..=cap).rev().find(|&s| hit[s]).unwrap_or(0);
    let mut row = Vec::new();
    while best > 0 {
        match from[best] {
            Some((prev, i)) => {
                row.push(i);
                best = prev;
            }
            None => break,
        }
    }
    if row.is_empty()
        && let Some(&i) = left.first()
    {
        row.push(i);
    }
    row
}

#[cfg(test)]
mod tests {
    use super::{fullest, pack};

    fn sum(row: &[usize], costs: &[usize]) -> usize {
        row.iter().map(|&i| costs[i]).sum()
    }

    #[test]
    fn two_threes_and_two_twos_fill_ten_exactly() {
        let costs = [3, 3, 3, 2, 2];
        let rows = pack(&costs, 10);
        assert_eq!(sum(&rows[0], &costs), 10, "3+3+2+2 fills the row");
        assert_eq!(rows[0].len(), 4, "two of each");
        assert_eq!(sum(&rows[1], &costs), 3, "the spare three follows");
    }

    #[test]
    fn three_threes_beat_eight_when_no_ten_exists() {
        let costs = [3, 3, 3, 3, 2];
        let rows = pack(&costs, 10);
        assert_eq!(sum(&rows[0], &costs), 9, "3+3+3 is the fullest row");
        assert_eq!(rows[0].len(), 3);
        assert_eq!(sum(&rows[1], &costs), 5, "then the last three and the two");
    }

    #[test]
    fn every_preset_lands_exactly_once_and_no_row_overflows() {
        let costs = [7, 4, 9, 2, 6, 3, 8, 5];
        let rows = pack(&costs, 10);
        let mut seen: Vec<usize> = rows.concat();
        seen.sort_unstable();
        assert_eq!(seen, (0..costs.len()).collect::<Vec<_>>());
        for row in &rows {
            assert!(sum(row, &costs) <= 10, "row fits");
        }
    }

    #[test]
    fn a_preset_wider_than_the_row_still_gets_placed() {
        let costs = [40, 3];
        assert_eq!(fullest(&costs, &[0, 1], 10), vec![1], "the small one fits");
        let mut seen = pack(&costs, 10).concat();
        seen.sort_unstable();
        assert_eq!(seen, vec![0, 1], "the oversized one is never dropped");
    }

    #[test]
    fn rows_are_ordered_by_fullness_not_by_input_order() {
        let costs = [2, 8, 3, 7];
        let rows = pack(&costs, 10);
        assert_eq!(sum(&rows[0], &costs), 10, "8+2 beats taking 2 then 8 alone");
        assert_eq!(sum(&rows[1], &costs), 10, "7+3 fills the second row too");
    }
}
