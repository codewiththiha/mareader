//! A fold: its head turns it, and its body eases open and shut. The head is
//! either the title row itself, or an independent row with a detail line.

use egui::{
    Color32, Context, CursorIcon, Id, Layout, Pos2, Rect, Sense, Stroke, Ui, UiBuilder, Vec2, pos2,
    vec2,
};

use crate::icons::Icon;
use crate::shared;
use crate::shared::engine;
use crate::theme::{self, Tokens};
use mareader_choreo::Ease;

/// The title row's height.
pub const TITLE_H: f32 = 22.0;
/// A sheet section header's height.
const SECTION_H: f32 = 26.0;
/// An independent head row's height.
const ROW_HEAD_H: f32 = 52.0;
/// The shut line of a fold that names its contents: a settings row high.
pub const SHUT_H: f32 = 44.0;
/// The body's height before it has been measured once.
const FALLBACK_H: f32 = 176.0;
/// Asks a fold to open, come into view, and glow once.
const REVEAL: &str = "settings-fold-reveal";
const GLOW: f64 = 1.6;

/// What a fold's head reads as.
#[derive(Clone, Copy, Debug)]
pub enum Head<'a> {
    /// The title row turns the fold, with a count pill, and a "?" when
    /// `help` is given.
    Title {
        count: Option<usize>,
        help: &'a [(&'a str, &'a str)],
    },
    /// An independent row: the title over `detail`, its own chevron.
    Row { detail: &'a str },
    /// A sheet's section header: stronger than the field labels in its body.
    Section,
}

/// How open a fold is: as last clicked, and its eased share, 0 to 1.
#[derive(Clone, Copy, Debug)]
pub struct Fold {
    pub open: bool,
    pub how: f32,
}

/// A fold's shut line: `names` in order, and what a click on it says.
#[derive(Clone, Copy, Debug)]
pub struct Shut<'a> {
    pub label: &'a str,
    pub names: &'a [String],
}

/// Whether the fold `id` is open, or `start_open` until it is first turned.
pub fn is_open(ctx: &Context, id: Id, start_open: bool) -> bool {
    ctx.data_mut(|d| d.get_persisted::<bool>(id))
        .unwrap_or(start_open)
}

fn set(ctx: &Context, id: Id, open: bool) {
    ctx.data_mut(|d| d.insert_persisted(id, open));
}

/// Asks the fold `id` to open, come into view, and glow once.
pub fn reveal(ctx: &Context, id: Id) {
    ctx.data_mut(|d| d.insert_temp(Id::unique(REVEAL), id));
}

/// Paints a `12pt` right chevron rotated toward `90°` by `how`.
pub fn paint_chevron_turn(ui: &mut Ui, center: Pos2, how: f32, tint: Color32) {
    paint_chevron_turn_sized(ui, center, 12.0, how, tint);
}

/// Paints a right chevron of `size`, rotated toward `90°` by `how`.
pub fn paint_chevron_turn_sized(ui: &mut Ui, center: Pos2, size: f32, how: f32, tint: Color32) {
    let turn = how * std::f32::consts::FRAC_PI_2;
    let chevron = Rect::from_center_size(center, Vec2::splat(size));
    let icon = Icon::ChevronRight.image(ui, size).tint(tint);
    icon.rotate(turn, Vec2::splat(0.5)).paint_at(ui, chevron);
}

/// A small count pill whose right edge is `right`, centred on `y`.
pub fn pill(ui: &Ui, count: usize, right: f32, y: f32) {
    shared::count_pill(ui, count, right, y);
}

/// The fold `id`'s state and eased share for an already-known `open` value.
pub fn state(ctx: &Context, id: Id, open: bool) -> Fold {
    let how = engine::follow_bool_with(
        ctx,
        id,
        open,
        ctx.global_style().animation_time,
        Ease::Out,
    );
    Fold { open, how }
}

/// The fold `id`'s head, drawn; a click on it turns the fold. `start_open`
/// is its state until it is first turned.
pub fn head(ui: &mut Ui, id: Id, name: &str, head: Head, start_open: bool) -> Fold {
    let t = Tokens::get(ui.ctx());
    let mut open = is_open(ui.ctx(), id, start_open);
    let now = ui.input(|i| i.time);
    let asked = Id::unique(REVEAL);
    let revealed = ui.data(|d| d.get_temp::<Id>(asked)) == Some(id);
    if revealed {
        open = true;
        set(ui.ctx(), id, true);
        ui.data_mut(|d| {
            d.remove::<Id>(asked);
            d.insert_temp(id.with("glow"), now);
        });
    }
    let (rect, r) = match head {
        Head::Row { .. } => {
            ui.allocate_exact_size(vec2(ui.available_width(), ROW_HEAD_H), Sense::click())
        }
        Head::Title { .. } | Head::Section => {
            let (space, height) = match head {
                Head::Section => (10.0, SECTION_H),
                _ => (12.0, TITLE_H),
            };
            ui.add_space(space);
            let (rect, _) =
                ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
            let r = ui.interact(rect, id.with("title"), Sense::click());
            (rect, r)
        }
    };
    if revealed {
        r.scroll_to_me(None);
    }
    if r.clicked() {
        open = !open;
        set(ui.ctx(), id, open);
    }
    let kind = match head {
        Head::Title { .. } | Head::Section => egui::Role::DisclosureTriangle,
        Head::Row { .. } => egui::Role::Button,
    };
    r.widget_info(|| egui::WidgetInfo::selected(kind, true, open, name));
    let hot = r.hovered();
    if hot {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let fold = state(ui.ctx(), id, open);
    let how = fold.how;
    match head {
        Head::Title { count, help } => {
            let ink = if hot { t.ink } else { t.muted };
            let y = rect.center().y;
            let font = theme::medium(t.text_small);
            let galley = ui.painter().layout_no_wrap(name.to_owned(), font, ink);
            let words = galley.size().x;
            ui.painter()
                .galley(pos2(rect.left(), y - galley.size().y / 2.0), galley, ink);
            if !help.is_empty() {
                let dot = Rect::from_min_size(
                    pos2(rect.left() + words + 6.0, y - 8.0),
                    Vec2::splat(16.0),
                );
                ui.scope_builder(UiBuilder::new().max_rect(dot), |ui| {
                    crate::help_dot::show(ui, name, help);
                });
            }
            paint_chevron_turn(ui, pos2(rect.right() - 12.0, y), how, ink);
            if let Some(count) = count {
                pill(ui, count, rect.right() - 24.0, y);
            }
            ui.add_space(6.0);
        }
        Head::Section => {
            let ink = if hot { t.accent } else { t.ink };
            let y = rect.center().y;
            let font = theme::semibold(t.text + 1.0);
            let galley = ui.painter().layout_no_wrap(name.to_owned(), font, ink);
            ui.painter()
                .galley(pos2(rect.left(), y - galley.size().y / 2.0), galley, ink);
            paint_chevron_turn_sized(
                ui,
                pos2(rect.right() - 15.0, y),
                14.0,
                how,
                t.muted.lerp_to_gamma(t.ink, 0.4),
            );
            ui.add_space(4.0);
        }
        Head::Row { detail } => {
            glow(ui, id, rect, now);
            let mid = rect.center().y;
            let ink = if hot { t.accent } else { t.ink };
            let text = Rect::from_min_max(rect.min, pos2(rect.right() - 26.0, rect.bottom()));
            let painter = ui.painter().with_clip_rect(text);
            let font = egui::FontId::proportional(t.text);
            let top = pos2(rect.left(), mid - 9.0);
            painter.text(top, egui::Align2::LEFT_CENTER, name, font, ink);
            let small = egui::FontId::proportional(t.text_small);
            let below = pos2(rect.left(), mid + 9.0);
            painter.text(below, egui::Align2::LEFT_CENTER, detail, small, t.muted);
            paint_chevron_turn(ui, pos2(rect.right() - 12.0, mid), how, t.muted);
        }
    }
    fold
}

/// The fold's body: `whole` while open, and between shut and open the two
/// cross-fade as it grows. With `shut`, the shut line names the body.
pub fn body(ui: &mut Ui, id: Id, fold: Fold, shut: Option<Shut>, whole: impl FnOnce(&mut Ui)) {
    let shut_h = match shut {
        Some(_) => SHUT_H,
        None => 0.0,
    };
    let mut opened = false;
    crossfade_body(
        ui,
        id.with("tall"),
        fold.how,
        (shut_h, FALLBACK_H),
        whole,
        |ui, line| {
            if let Some(shut) = shut {
                opened = summary(ui, line, id, shut);
            }
        },
    );
    if opened {
        set(ui.ctx(), id, true);
    }
}

/// The shut line: its names in order; true when clicked, to open the fold.
fn summary(ui: &mut Ui, rect: Rect, id: Id, shut: Shut) -> bool {
    let t = Tokens::get(ui.ctx());
    let r = ui.interact(rect, id.with("summary"), Sense::click());
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, shut.label));
    let ink = if r.hovered() { t.ink } else { t.muted };
    if r.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let words = match shut.names {
        [] => "None".to_owned(),
        names => names.join("  ›  "),
    };
    let font = egui::FontId::proportional(t.text);
    let room = rect.width() - 8.0;
    let mut job = egui::text::LayoutJob::simple_singleline(words, font, ink);
    job.wrap = egui::text::TextWrapping::truncate_at_width(room);
    let galley = ui.fonts_mut(|f| f.layout_job(job));
    let at = pos2(rect.left() + 4.0, rect.center().y - galley.size().y / 2.0);
    ui.painter().galley(at, galley, ink);
    r.clicked()
}

/// Cross-fades an expandable body against a compact `shut` summary line.
pub fn crossfade_body(
    ui: &mut Ui,
    tall_key: Id,
    how: f32,
    (shut_h, fallback_h): (f32, f32),
    whole: impl FnOnce(&mut Ui),
    shut: impl FnOnce(&mut Ui, Rect),
) {
    if how >= 1.0 {
        let top = ui.cursor().top();
        whole(ui);
        let tall = ui.cursor().top() - top;
        ui.data_mut(|d| d.insert_temp(tall_key, tall));
        return;
    }
    let tall = ui
        .data(|d| d.get_temp::<f32>(tall_key))
        .unwrap_or(fallback_h);
    let high = shut_h + (tall - shut_h) * how;
    let (slot, _) = ui.allocate_exact_size(vec2(ui.available_width(), high), Sense::hover());
    let clip = slot.intersect(ui.clip_rect());
    let layout = Layout::top_down(egui::Align::Min);
    if how > 0.0 {
        let room = Rect::from_min_size(slot.min, vec2(slot.width(), tall));
        let mut inner = ui.new_child(UiBuilder::new().max_rect(room).layout(layout));
        inner.set_clip_rect(clip);
        inner.multiply_opacity(how);
        whole(&mut inner);
    }
    let line = Rect::from_min_size(slot.min, vec2(slot.width(), shut_h));
    let mut compact = ui.new_child(UiBuilder::new().max_rect(line).layout(layout));
    compact.set_clip_rect(clip);
    compact.multiply_opacity(1.0 - how);
    shut(&mut compact, line);
}

/// Glow once around a fold's head, fading, for a moment after a reveal.
pub fn glow(ui: &Ui, id: Id, rect: Rect, now: f64) {
    glow_in(ui, id, rect, now, glow_slot(ui));
}

/// Reserves a paint slot behind the next container's fill.
pub fn glow_slot(ui: &Ui) -> egui::layers::ShapeIdx {
    ui.painter().add(egui::Shape::Noop)
}

/// Glows with its fill parked at a slot behind later content; edge on top.
pub fn glow_in(ui: &Ui, id: Id, rect: Rect, now: f64, slot: egui::layers::ShapeIdx) {
    let Some(from) = ui.data(|d| d.get_temp::<f64>(id.with("glow"))) else {
        return;
    };
    let age = now - from;
    if !(0.0..GLOW).contains(&age) {
        return;
    }
    let t = Tokens::get(ui.ctx());
    let fade = 1.0 - (age / GLOW) as f32;
    let pulse = 0.6 + 0.4 * (age * std::f64::consts::TAU * 1.25).cos() as f32;
    let strength = (fade * pulse).clamp(0.0, 1.0);
    let spot = rect.expand2(vec2(6.0, 0.0));
    let fill = t.accent_soft.gamma_multiply(strength);
    let edge = Stroke::new(1.5, t.accent.gamma_multiply(strength));
    ui.painter()
        .set(slot, egui::Shape::rect_filled(spot, t.radius, fill));
    ui.painter()
        .rect_stroke(spot, t.radius, edge, egui::StrokeKind::Inside);
    ui.ctx().request_repaint();
}

/// The fold's rows: kept rows always show; others grow in with the fold.
pub fn rows<T>(
    ui: &mut Ui,
    fold: Fold,
    (row_h, indent): (f32, f32),
    items: impl IntoIterator<Item = (T, bool)>,
    mut draw: impl FnMut(&mut Ui, T, bool),
) {
    let gap = ui.spacing().item_spacing.y;
    let room = ui.available_rect_before_wrap();
    let inner = room.with_min_x(room.left() + indent);
    let layout = Layout::top_down(egui::Align::Min);
    ui.scope_builder(UiBuilder::new().max_rect(inner).layout(layout), |ui| {
        for (item, kept) in items {
            let f = if kept { 1.0 } else { fold.how };
            if f >= 1.0 {
                draw(ui, item, true);
                continue;
            }
            // Partway, a row grows in, clipped and fading.
            let height = ((row_h + gap) * f - gap).max(0.0);
            if height <= 0.0 {
                continue;
            }
            let size = vec2(ui.available_width(), height);
            let (slot, _) = ui.allocate_exact_size(size, Sense::hover());
            let whole = Rect::from_min_size(slot.min, vec2(slot.width(), row_h));
            let mut row = ui.new_child(UiBuilder::new().max_rect(whole).layout(layout));
            row.set_clip_rect(slot.intersect(ui.clip_rect()));
            row.multiply_opacity(f);
            draw(&mut row, item, false);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn state_eases_after_its_first_frame() {
        let ctx = Context::default();
        ctx.global_style_mut(|style| style.animation_time = 0.2);
        let id = Id::unique("fold-state-test");
        let mut step = |time: f64, open: bool| {
            let mut shown = None;
            let _ = ctx.run_ui(
                egui::RawInput {
                    time: Some(time),
                    ..Default::default()
                },
                |ui| {
                    shown = Some(state(ui.ctx(), id, open));
                },
            );
            shown.expect("the fold state is drawn")
        };
        assert_eq!(step(0.0, true).how, 1.0);
        let closing = step(1.0 / 60.0, false);
        assert!(!closing.open);
        assert!(closing.how < 1.0 && closing.how > 0.0);
        for frame in 2..=60 {
            let _ = step(f64::from(frame) / 60.0, false);
        }
        assert_eq!(step(2.0, false).how, 0.0);
    }
}
