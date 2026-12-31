//! Sliding-pill segmented controls, card tab bars, and count-badged tabs.

use crate::shared::drag_gate::DragGate;
use egui::{
    Color32, CornerRadius, CursorIcon, FontId, Id, Rect, Response, Sense, Shadow, Shape, Stroke,
    StrokeKind, Ui, Vec2, WidgetInfo, pos2, vec2,
};

use crate::icons::Icon;
use crate::icons::anim::{self, Act};
use crate::motion;
use crate::theme::{self, Tokens};

const SEGMENT_H: f32 = 24.0;
const TAB_H: f32 = 28.0;
const INSET: f32 = 2.0;
const PAD: f32 = 14.0;
const ICON_W: f32 = 18.0;
const SLIDE_SECS: f32 = 0.16;

/// Choices as one segmented track, `cols` equal cells to a row.
pub fn segments<T: Copy + PartialEq>(
    ui: &mut Ui,
    value: &mut T,
    all: &[T],
    cols: usize,
    face: impl Fn(T) -> (Option<Icon>, &'static str),
) {
    segments_of(ui, SEGMENT_H, value, all, cols, face);
}

/// A segmented track with individually enabled choices.
pub fn segments_enabled<T: Copy + PartialEq>(
    ui: &mut Ui,
    value: &mut T,
    all: &[T],
    cols: usize,
    face: impl Fn(T) -> (Option<Icon>, &'static str),
    is_enabled: impl Fn(T) -> bool,
) {
    segments_of_enabled(ui, SEGMENT_H, value, all, cols, face, is_enabled);
}

/// The width a one-row track needs so its widest choice's words fit.
pub fn segments_width(ui: &Ui, labels: &[&str]) -> f32 {
    let t = Tokens::get(ui.ctx());
    let font = theme::medium(t.text);
    let widest = labels
        .iter()
        .map(|l| {
            ui.painter()
                .layout_no_wrap((*l).to_owned(), font.clone(), t.ink)
                .size()
                .x
        })
        .fold(0.0, f32::max);
    (widest + PAD * 2.0) * labels.len().max(1) as f32 + INSET * 2.0
}

/// Segments with rows `row` tall, to line up with taller controls.
pub fn segments_of<T: Copy + PartialEq>(
    ui: &mut Ui,
    row: f32,
    value: &mut T,
    all: &[T],
    cols: usize,
    face: impl Fn(T) -> (Option<Icon>, &'static str),
) {
    segments_of_enabled(ui, row, value, all, cols, face, |_| true);
}

/// Segments with rows `row` tall and per-choice enabling.
pub fn segments_of_enabled<T: Copy + PartialEq>(
    ui: &mut Ui,
    row: f32,
    value: &mut T,
    all: &[T],
    cols: usize,
    face: impl Fn(T) -> (Option<Icon>, &'static str),
    is_enabled: impl Fn(T) -> bool,
) {
    segments_of_enabled_impl(ui, row, value, all, cols, face, is_enabled, None);
}

/// Segments with format-qualified accessible names and unchanged visible labels.
#[allow(clippy::too_many_arguments)]
pub fn segments_of_enabled_named<T: Copy + PartialEq>(
    ui: &mut Ui,
    row: f32,
    value: &mut T,
    all: &[T],
    cols: usize,
    face: impl Fn(T) -> (Option<Icon>, &'static str),
    is_enabled: impl Fn(T) -> bool,
    accessible: impl Fn(T) -> String,
) {
    segments_of_enabled_impl(
        ui,
        row,
        value,
        all,
        cols,
        face,
        is_enabled,
        Some(&accessible),
    );
}

#[allow(clippy::too_many_arguments)]
fn segments_of_enabled_impl<T: Copy + PartialEq>(
    ui: &mut Ui,
    row: f32,
    value: &mut T,
    all: &[T],
    cols: usize,
    face: impl Fn(T) -> (Option<Icon>, &'static str),
    is_enabled: impl Fn(T) -> bool,
    accessible: Option<&dyn Fn(T) -> String>,
) {
    let t = Tokens::get(ui.ctx());
    let _act = anim::announce(ui, Act::Click);
    let cols = cols.max(1);
    let rows = all.len().div_ceil(cols);
    let size = vec2(ui.available_width(), row * rows as f32);
    let (track, track_resp) = ui.allocate_exact_size(size, Sense::hover());
    let grid = Grid {
        track,
        cols,
        row,
        n: all.len(),
    };
    let base = track_resp.id;
    ui.painter().rect_filled(track, grid.round(0.0), well(&t));
    let thumb = all.iter().position(|v| v == value).map(|i| {
        let ctx = ui.ctx();
        let x = motion::slide(ctx, base.with("thumb-x"), (i % cols) as f32, SLIDE_SECS);
        let y = motion::slide(ctx, base.with("thumb-y"), (i / cols) as f32, SLIDE_SECS);
        (x, y)
    });
    seams(ui, &grid, thumb, &t);
    if let Some((x, y)) = thumb {
        raised(ui, &grid, grid.cell(x, y), &t);
    }
    for (i, &v) in all.iter().enumerate() {
        let on = *value == v;
        let enabled = ui.is_enabled() && is_enabled(v);
        let (icon, label) = face(v);
        let accessible_label = accessible
            .map(|name| name(v))
            .unwrap_or_else(|| label.to_owned());
        if choice(
            ui,
            (&grid, base),
            i,
            (icon, label),
            on,
            enabled,
            &accessible_label,
        )
        .clicked()
        {
            *value = v;
        }
    }
}

/// Elevated sliding-pill tabs for card headers; true when the tab changed.
pub fn tab_bar<T: Copy + PartialEq>(
    ui: &mut Ui,
    id: Id,
    value: &mut T,
    all: &[T],
    face: impl Fn(T) -> (Option<Icon>, &'static str),
) -> bool {
    tab_bar_badged(ui, id, value, all, |v| {
        let (icon, label) = face(v);
        (icon, label, None)
    })
}

/// Elevated sliding-pill tabs with optional count badges per tab.
pub fn tab_bar_badged<T: Copy + PartialEq>(
    ui: &mut Ui,
    id: Id,
    value: &mut T,
    all: &[T],
    face: impl Fn(T) -> (Option<Icon>, &'static str, Option<usize>),
) -> bool {
    let ctx = ui.ctx().clone();
    let t = Tokens::get(&ctx);
    let enabled = ui.is_enabled();
    let _act = anim::announce(ui, Act::Click);
    let (track, _) = ui.allocate_exact_size(vec2(ui.available_width(), TAB_H), Sense::hover());
    let grid = Grid {
        track,
        cols: all.len().max(1),
        row: TAB_H,
        n: all.len(),
    };
    let well_fill = t.ink.gamma_multiply(if t.dark { 0.08 } else { 0.055 });
    ui.painter()
        .rect_filled(track, CornerRadius::same(7), well_fill);
    let bg = ui.painter().add(Shape::Noop);
    let mut changed = false;
    let mut cells = Vec::with_capacity(all.len());
    for (i, &v) in all.iter().enumerate() {
        let (icon, label, badge) = face(v);
        let rect = grid.cell(i as f32, 0.0);
        let resp = ui.interact(rect, id.with(("tab", label)), Sense::click());
        if enabled && resp.clicked() && *value != v {
            *value = v;
            changed = true;
        }
        cells.push((v, icon, label, badge, i as f32, rect, resp));
    }
    let tx = all.iter().position(|v| v == value).map(|i| {
        let x = motion::slide(&ctx, id.with("x"), i as f32, 0.18);
        let pill = grid.cell(x, 0.0);
        let fill = if t.dark { t.selected } else { t.surface };
        let edge = t.line.gamma_multiply(if t.dark { 0.8 } else { 0.9 });
        let shape = Shape::Vec(vec![
            Shape::rect_filled(pill, CornerRadius::same(5), edge),
            Shape::rect_filled(pill.shrink(1.0), CornerRadius::same(4), fill),
        ]);
        ui.painter().set(bg, shape);
        x
    });
    paint_tab_cells(ui, id, &cells, (tx, enabled), value, &t);
    changed
}

/// Count-badged underline tabs over a sliding accent bar.
pub fn underline_tabs<T: Copy + PartialEq>(
    ui: &mut Ui,
    items: &[(T, &str, usize)],
    picked: &mut T,
    t: &Tokens,
) {
    let mut under = None;
    let row = ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = if ui.available_width() < 960.0 {
            10.0
        } else {
            26.0
        };
        for &(item, name, count) in items {
            let on = *picked == item;
            let (rect, clicked) = underline_tab_button(ui, name, count, on, t);
            if clicked {
                *picked = item;
            }
            if on {
                under = Some(rect);
            }
        }
    });
    let base = row.response.id;
    let y = row.response.rect.bottom();
    if let Some(rect) = under {
        let ctx = ui.ctx();
        let x = motion::slide(ctx, base.with("line-x"), rect.left(), SLIDE_SECS);
        let w = motion::slide(ctx, base.with("line-w"), rect.width(), SLIDE_SECS);
        let bar = Rect::from_x_y_ranges(x..=(x + w), y - 2.0..=y);
        ui.painter().rect_filled(bar, 1.0, t.accent);
    }
}

fn underline_tab_button(
    ui: &mut Ui,
    name: &str,
    count: usize,
    on: bool,
    t: &Tokens,
) -> (Rect, bool) {
    let name_font = match on {
        true => theme::medium(t.text + 2.0),
        false => FontId::proportional(t.text + 2.0),
    };
    let painter = ui.painter();
    let label = format!("{name} {count}");
    let name_galley = painter.layout_no_wrap(name.to_owned(), name_font, t.ink);
    let count_galley = painter.layout_no_wrap(
        count.to_string(),
        FontId::proportional(t.text_small),
        t.muted,
    );
    let size = vec2(name_galley.size().x + 6.0 + count_galley.size().x, 40.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let ink = match (on, resp.hovered()) {
        (true, _) => t.accent,
        (false, true) => t.ink,
        (false, false) => t.ink.gamma_multiply(0.75),
    };
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let y = rect.center().y;
    let name_at = pos2(rect.left(), y - name_galley.size().y * 0.5);
    let count_x = rect.left() + name_galley.size().x + 6.0;
    let count_at = pos2(count_x, y - count_galley.size().y * 0.5 + 1.0);
    let painter = ui.painter();
    painter.galley(name_at, name_galley, ink);
    painter.galley(count_at, count_galley, t.muted);
    resp.widget_info(|| WidgetInfo::selected(egui::Role::Button, true, on, &label));
    (rect, resp.clicked())
}

struct Grid {
    track: Rect,
    cols: usize,
    row: f32,
    n: usize,
}

impl Grid {
    fn width(&self) -> f32 {
        self.track.width() / self.cols as f32
    }

    fn cell(&self, x: f32, y: f32) -> Rect {
        let min = self.track.min + vec2(x * self.width(), y * self.row);
        Rect::from_min_size(min, vec2(self.width(), self.row)).shrink(INSET)
    }

    fn round(&self, inset: f32) -> CornerRadius {
        let r = (self.row * 0.3).min(9.0) - inset;
        CornerRadius::same(r.max(2.0) as u8)
    }
}

fn well(t: &Tokens) -> Color32 {
    t.ink.gamma_multiply(if t.dark { 0.09 } else { 0.065 })
}

fn raised(ui: &Ui, grid: &Grid, cell: Rect, t: &Tokens) {
    let round = grid.round(INSET);
    let (fill, rim) = match t.dark {
        true => (t.ink.gamma_multiply(0.17), t.ink.gamma_multiply(0.1)),
        false => (
            t.surface.lerp_to_gamma(Color32::WHITE, 0.85),
            t.line.gamma_multiply(0.7),
        ),
    };
    let shadow = Shadow {
        offset: [0, 1],
        blur: 3,
        spread: 0,
        color: t.shadow.gamma_multiply(0.55),
    };
    let painter = ui.painter();
    painter.add(shadow.as_shape(cell, round));
    painter.rect_filled(cell, round, fill);
    painter.rect_stroke(cell, round, Stroke::new(1.0, rim), StrokeKind::Inside);
}

fn seams(ui: &Ui, grid: &Grid, thumb: Option<(f32, f32)>, t: &Tokens) {
    let half = grid.row * 0.26;
    for i in 1..grid.n {
        let (x, y) = ((i % grid.cols) as f32, (i / grid.cols) as f32);
        if x == 0.0 {
            continue;
        }
        let near = thumb
            .filter(|(_, ty)| (ty - y).abs() < 1.0)
            .map_or(1.0, |(tx, _)| {
                ((tx - x + 1.0).abs()).min((tx - x).abs()).clamp(0.0, 1.0)
            });
        let at = grid.track.left() + x * grid.width();
        let mid = grid.track.top() + (y + 0.5) * grid.row;
        let ink = t.line.gamma_multiply(near);
        ui.painter()
            .vline(at, (mid - half)..=(mid + half), Stroke::new(1.0, ink));
    }
}

fn choice(
    ui: &mut Ui,
    (grid, base): (&Grid, Id),
    i: usize,
    (icon, label): (Option<Icon>, &'static str),
    on: bool,
    enabled: bool,
    accessible_label: &str,
) -> Response {
    let t = Tokens::get(ui.ctx());
    let cell = grid.cell((i % grid.cols) as f32, (i / grid.cols) as f32);
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let resp = ui.interact(cell, base.with(("segment", i, label)), sense);
    if enabled && resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    if enabled && !on && (resp.hovered() || resp.pointer_down_primary()) {
        let wash = if resp.pointer_down_primary() {
            0.08
        } else {
            0.04
        };
        (ui.painter()).rect_filled(cell, grid.round(INSET), t.ink.gamma_multiply(wash));
    }
    let ink = if !enabled {
        t.muted.gamma_multiply(0.45)
    } else if on || resp.hovered() {
        t.ink
    } else {
        t.muted
    };
    let font = if on {
        theme::medium(t.text)
    } else {
        FontId::proportional(t.text)
    };
    let galley = ui.painter().layout_no_wrap(label.to_owned(), font, ink);
    let icon_w = if icon.is_some() { ICON_W } else { 0.0 };
    let mut x = cell.center().x - (icon_w + galley.size().x) * 0.5;
    let y = cell.center().y;
    if let Some(icon) = icon {
        let at = Rect::from_min_size(pos2(x, y - 7.0), Vec2::splat(14.0));
        ui.push_id(("segment-icon", base, label), |ui| {
            anim::paint(ui, at, icon, ink, label, &resp);
        });
        x += icon_w;
    }
    let top = y - galley.size().y * 0.5;
    ui.painter().galley(pos2(x, top), galley, ink);
    resp.widget_info(|| WidgetInfo::selected(egui::Role::Button, enabled, on, accessible_label));
    resp
}

#[allow(clippy::type_complexity)]
fn paint_tab_cells<T: Copy + PartialEq>(
    ui: &mut Ui,
    id: Id,
    cells: &[(
        T,
        Option<Icon>,
        &'static str,
        Option<usize>,
        f32,
        Rect,
        Response,
    )],
    (tx, enabled): (Option<f32>, bool),
    value: &T,
    t: &Tokens,
) {
    let font_on = theme::medium(t.text_small);
    let font_off = FontId::proportional(t.text_small);
    let badge_font = FontId::proportional(t.text_small - 1.0);
    for &(v, icon, label, badge, col, cell, ref resp) in cells {
        let on = *value == v;
        if enabled && resp.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            if !on {
                ui.painter()
                    .rect_filled(cell, CornerRadius::same(5), t.hover);
            }
        }
        let lit = match tx {
            Some(x) => (1.0 - (x - col).abs()).clamp(0.0, 1.0),
            None => f32::from(u8::from(on)),
        };
        let pick_ink = if t.dark { t.accent } else { t.ink };
        let ink = t.muted.lerp_to_gamma(pick_ink, lit);
        let font = if lit > 0.5 {
            font_on.clone()
        } else {
            font_off.clone()
        };
        let galley = ui.painter().layout_no_wrap(label.to_owned(), font, ink);
        let badge_galley = badge.map(|n| {
            ui.painter()
                .layout_no_wrap(n.to_string(), badge_font.clone(), t.muted)
        });
        let icon_w = if icon.is_some() { 16.0 } else { 0.0 };
        let badge_w = badge_galley.as_ref().map_or(0.0, |g| 5.0 + g.size().x);
        let mut x = cell.center().x - (icon_w + galley.size().x + badge_w) * 0.5;
        let y = cell.center().y;
        if let Some(icon) = icon {
            let at = Rect::from_min_size(pos2(x, y - 6.5), Vec2::splat(13.0));
            ui.push_id((id, "tab-icon", label), |ui| {
                anim::paint(ui, at, icon, ink, label, resp);
            });
            x += icon_w;
        }
        let label_w = galley.size().x;
        ui.painter()
            .galley(pos2(x, y - galley.size().y * 0.5), galley, ink);
        if let Some(bg) = badge_galley {
            ui.painter()
                .galley(pos2(x + label_w + 5.0, y - bg.size().y * 0.5), bg, t.muted);
        }
        resp.widget_info(|| WidgetInfo::selected(egui::Role::Button, enabled, on, label));
    }
}
