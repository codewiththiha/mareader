//! Satellite blocks (`[CEFR]`, `[POS]`), `?` pill, and attempt hearts
//! accompanying the Reactive recall input.

use std::f32::consts::TAU;

use egui::{
    Color32, CornerRadius, CursorIcon, Id, Pos2, Rect, Sense, Shadow, Shape, Stroke, StrokeKind,
    Ui, Vec2, WidgetInfo, WidgetType, epaint::PathShape, pos2, vec2,
};
use mareader_study::mode::MAX_TRIES;

use crate::shared::engine;
use crate::shared::{
    self,
    choreo::{self, DriftSpec, Frame, IntroSpec},
};
use crate::theme::{self, Tokens};
use crate::vocab;

const ROW_H: f32 = 28.0;
const BLOCK_RADIUS: u8 = 8;
const BLOCK_GAP: f32 = 6.0;
const HEART_SLOT: f32 = 22.0;
const HEART_GAP: f32 = 4.0;

/// Metadata rendered in the satellite row beside the Reactive input.
pub(super) struct Satellites<'a> {
    pub id: Id,
    pub band: u8,
    pub pos: Option<&'a str>,
    pub attempts_used: u8,
    pub show_give_up: bool,
    pub give_up_label: &'a str,
    /// Whether an answer is being checked: the walk-away cross shows, and the
    /// `?` steps aside. The app's own card write is not a check.
    pub checking: bool,
    pub cancel_label: &'a str,
    pub opened: f64,
    pub pos_opened: f64,
    pub outward_down: bool,
    /// How solid the satellites paint, `0..=1`.
    pub exit: f32,
}

/// What a click on the satellite row asks the engine for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Asked {
    None,
    /// The `?` block: give the answer away.
    Reveal,
    /// The `✕` block: stop the check and keep the field open.
    Cancel,
}

/// Draws `[CEFR] [POS]`, `[?]`/`✕`, and `♥ ♥ ♥`.
pub(super) fn show(ui: &mut Ui, sat: &Satellites<'_>, t: &Tokens) -> Asked {
    let width = ui.available_width().max(160.0);
    let (row, _) = ui.allocate_exact_size(vec2(width, ROW_H), Sense::hover());
    let ctx = ui.ctx().clone();

    let mut left_x = row.left();
    let band_label = mareader_cefr::label(sat.band);
    if !band_label.is_empty() {
        let frame = choreo::satellite_frame(
            &ctx,
            sat.opened,
            (0, 0x11a7),
            (IntroSpec::SATELLITE, DriftSpec::SATELLITE),
            sat.outward_down,
        );
        left_x = paint_band_block(
            ui,
            pos2(left_x, row.center().y),
            band_label,
            sat.band,
            frame,
            sat.exit,
            t,
        ) + BLOCK_GAP;
    }
    if let Some(pos_name) = sat.pos {
        let frame = choreo::satellite_frame(
            &ctx,
            sat.pos_opened,
            (1, 0x29d3),
            (IntroSpec::SATELLITE, DriftSpec::SATELLITE),
            sat.outward_down,
        );
        paint_pos_block(
            ui,
            pos2(left_x, row.center().y),
            pos_name,
            frame,
            sat.exit,
            t,
        );
    }

    let hearts_w = f32::from(MAX_TRIES) * HEART_SLOT + f32::from(MAX_TRIES - 1) * HEART_GAP;
    let hearts_rect = Rect::from_min_size(
        pos2(row.right() - hearts_w, row.center().y - HEART_SLOT * 0.5),
        vec2(hearts_w, HEART_SLOT),
    );
    paint_hearts(ui, hearts_rect, sat, t);

    // The cross sits nearest the hearts; `?` steps aside while it shows.
    let mut room = hearts_rect.left() - 18.0;
    let mut asked = Asked::None;
    if sat.checking {
        if paint_stop(ui, pos2(room, row.center().y), sat, t) {
            asked = Asked::Cancel;
        }
        room -= 24.0;
    }
    if sat.show_give_up {
        let skip_centre = pos2(room, row.center().y);
        if paint_give_up(ui, skip_centre, sat, t) {
            asked = Asked::Reveal;
        }
    }
    asked
}

fn paint_band_block(
    ui: &Ui,
    left_mid: Pos2,
    text: &str,
    band: u8,
    frame: Frame,
    exit: f32,
    t: &Tokens,
) -> f32 {
    let base = theme::color(vocab::level_color(band));
    let fill = t
        .paper
        .lerp_to_gamma(base, if t.dark { 0.30 } else { 0.17 });
    let edge = base.gamma_multiply(if t.dark { 0.55 } else { 0.42 });
    let ink = base.lerp_to_gamma(t.ink, if t.dark { 0.32 } else { 0.22 });
    paint_pill_block(ui, left_mid, text, (fill, edge, ink), frame, exit, t)
}

fn paint_pos_block(
    ui: &Ui,
    left_mid: Pos2,
    text: &str,
    frame: Frame,
    exit: f32,
    t: &Tokens,
) -> f32 {
    paint_pill_block(ui, left_mid, text, (t.paper, t.line, t.ink), frame, exit, t)
}

fn paint_pill_block(
    ui: &Ui,
    left_mid: Pos2,
    text: &str,
    (fill, edge, ink): (Color32, Color32, Color32),
    frame: Frame,
    exit: f32,
    t: &Tokens,
) -> f32 {
    let font = theme::medium(13.0);
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font, Color32::PLACEHOLDER);
    let w = (galley.size().x + 18.0).max(36.0);
    let base_rect = Rect::from_min_size(pos2(left_mid.x, left_mid.y - ROW_H * 0.5), vec2(w, ROW_H));
    let rect = choreo::pose_rect(base_rect, frame);
    let alpha = frame.opacity.clamp(0.0, 1.0) * exit.clamp(0.0, 1.0);
    if alpha <= 0.01 {
        return base_rect.right();
    }
    let radius = CornerRadius::same(BLOCK_RADIUS);
    let shade = Shadow {
        offset: [0, 3],
        blur: 10,
        spread: 0,
        color: t.shadow.gamma_multiply(0.58 * alpha),
    };
    let painter = ui.painter();
    painter.add(shade.as_shape(rect, radius));
    painter.rect(
        rect,
        radius,
        fill.gamma_multiply(alpha),
        Stroke::new(1.0, edge.gamma_multiply(alpha)),
        StrokeKind::Inside,
    );
    let text_pos = rect.center() - galley.size() * 0.5;
    painter.galley(text_pos, galley, ink.gamma_multiply(alpha));
    base_rect.right()
}

fn paint_give_up(ui: &mut Ui, centre: Pos2, sat: &Satellites<'_>, t: &Tokens) -> bool {
    let frame = choreo::satellite_frame(
        ui.ctx(),
        sat.opened,
        (2, 0x43b1),
        (IntroSpec::SATELLITE, DriftSpec::SATELLITE),
        sat.outward_down,
    );
    let base = Rect::from_center_size(centre, Vec2::splat(24.0));
    let rect = choreo::pose_rect(base, frame);
    let resp = ui.interact(base, sat.id.with("give-up"), Sense::click());
    let alpha = frame.opacity.clamp(0.0, 1.0) * sat.exit.clamp(0.0, 1.0);
    if alpha > 0.01 {
        let hot = resp.hovered();
        let fill = if hot { t.hover } else { t.paper };
        let edge = if hot { t.muted } else { t.line };
        let ink = if hot { t.ink } else { t.muted };
        let r = (rect.height() * 0.5).max(1.0);
        let shade = Shadow {
            offset: [0, 2],
            blur: 8,
            spread: 0,
            color: t.shadow.gamma_multiply(0.55 * alpha),
        };
        ui.painter()
            .add(shade.as_shape(rect, CornerRadius::same(12)));
        let stroke = Stroke::new(1.0, edge.gamma_multiply(alpha));
        ui.painter()
            .circle(rect.center(), r, fill.gamma_multiply(alpha), stroke);
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            "?",
            theme::medium(12.0),
            ink.gamma_multiply(alpha),
        );
        if hot {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
    }
    resp.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, sat.give_up_label));
    shared::tip(&resp, sat.give_up_label, None);
    resp.clicked()
}

/// The `✕` block that stops a check: red, and only while one runs.
fn paint_stop(ui: &mut Ui, centre: Pos2, sat: &Satellites<'_>, t: &Tokens) -> bool {
    let frame = choreo::satellite_frame(
        ui.ctx(),
        sat.opened,
        (3, 0x5c1d),
        (IntroSpec::SATELLITE, DriftSpec::SATELLITE),
        sat.outward_down,
    );
    let base = Rect::from_center_size(centre, Vec2::splat(24.0));
    let rect = choreo::pose_rect(base, frame);
    let resp = ui.interact(base, sat.id.with("stop"), Sense::click());
    let alpha = frame.opacity.clamp(0.0, 1.0) * sat.exit.clamp(0.0, 1.0);
    if alpha > 0.01 {
        let hot = resp.hovered();
        let rose = stop_tint(t);
        let fill = if hot {
            rose.gamma_multiply(0.20)
        } else {
            t.paper
        };
        let edge = if hot { rose } else { rose.gamma_multiply(0.55) };
        let ink = rose.lerp_to_gamma(t.paper, if hot { 0.0 } else { 0.18 });
        let r = (rect.height() * 0.5).max(1.0);
        let shade = Shadow {
            offset: [0, 2],
            blur: 8,
            spread: 0,
            color: t.shadow.gamma_multiply(0.55 * alpha),
        };
        ui.painter()
            .add(shade.as_shape(rect, CornerRadius::same(12)));
        let stroke = Stroke::new(1.0, edge.gamma_multiply(alpha));
        ui.painter()
            .circle(rect.center(), r, fill.gamma_multiply(alpha), stroke);
        let arm = r * 0.36;
        let ink = ink.gamma_multiply(alpha);
        let width = 1.7;
        let c = rect.center();
        let down = [c + vec2(-arm, -arm), c + vec2(arm, arm)];
        let up = [c + vec2(arm, -arm), c + vec2(-arm, arm)];
        let stroke = Stroke::new(width, ink);
        ui.painter().line_segment(down, stroke);
        ui.painter().line_segment(up, stroke);
        if hot {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
    }
    resp.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, sat.cancel_label));
    shared::tip(&resp, sat.cancel_label, None);
    resp.clicked()
}

/// The cross's rose, deeper in the dark theme than the paper.
fn stop_tint(t: &Tokens) -> Color32 {
    if t.dark {
        Color32::from_rgb(0xef, 0x6b, 0x7a)
    } else {
        Color32::from_rgb(0xd8, 0x3a, 0x4b)
    }
}

fn paint_hearts(ui: &mut Ui, cluster: Rect, sat: &Satellites<'_>, t: &Tokens) {
    let available = MAX_TRIES.saturating_sub(sat.attempts_used);
    let seeds = [0x61f3_u32, 0x7fa9, 0x9dc5];
    let ctx = ui.ctx().clone();
    for (idx, &seed) in seeds.iter().enumerate() {
        let i = idx as u8;
        let x = cluster.left() + HEART_SLOT * 0.5 + f32::from(i) * (HEART_SLOT + HEART_GAP);
        let base = Rect::from_center_size(pos2(x, cluster.center().y), Vec2::splat(HEART_SLOT));
        let mut frame = choreo::satellite_frame(
            &ctx,
            sat.opened,
            (2 + idx, seed),
            (IntroSpec::HEART, DriftSpec::HEART),
            sat.outward_down,
        );
        let alive = i < available;
        let life = engine::follow_bool(
            &ctx,
            sat.id.with(("heart-life", i)),
            alive,
            crate::motion::secs(&ctx, 0.28),
        );
        let recoil = if life > 0.01 && life < 0.99 {
            1.0 + 0.22 * (std::f32::consts::PI * life).sin()
        } else {
            0.90 + 0.10 * life
        };
        let scale = frame.scale.first().copied().unwrap_or(1.0) * recoil;
        frame.scale = [scale, scale];
        let rect = choreo::pose_rect(base, frame);
        paint_heart_glyph(
            ui.painter(),
            rect.center(),
            16.8 * scale,
            life,
            frame.opacity * sat.exit.clamp(0.0, 1.0),
            t,
        );
    }
    let hover = ui.interact(cluster, sat.id.with("hearts-tip"), Sense::hover());
    hover.on_hover_text(format!("{available} of {MAX_TRIES} attempts left"));
}

/// Parametric heart (`life = 1` rose fill, `life = 0` spent outline).
fn paint_heart_glyph(
    painter: &egui::Painter,
    centre: Pos2,
    size: f32,
    life: f32,
    alpha: f32,
    t: &Tokens,
) {
    let a = alpha.clamp(0.0, 1.0);
    if a <= 0.01 || size <= 1.0 {
        return;
    }
    let scale = size / 32.0;
    let steps = 28;
    let mut pts = Vec::with_capacity(steps);
    for step in 0..steps {
        let u = TAU * (step as f32 / steps as f32);
        let s = u.sin();
        let hx = 16.0 * s * s * s;
        let hy = 13.0 * u.cos() - 5.0 * (2.0 * u).cos() - 2.0 * (3.0 * u).cos() - (4.0 * u).cos();
        pts.push(pos2(centre.x + hx * scale, centre.y - (hy + 1.4) * scale));
    }
    let rose = if t.dark {
        Color32::from_rgb(0xf2, 0x5c, 0x70)
    } else {
        Color32::from_rgb(0xe0, 0x43, 0x58)
    };
    let spent_fill = t.paper;
    let spent_edge = t.muted.gamma_multiply(0.58);
    let fill = spent_fill.lerp_to_gamma(rose, life).gamma_multiply(a);
    let inner_fill = fill.lerp_to_gamma(Color32::WHITE.gamma_multiply(a), 0.12 * life);
    let edge_base = rose.lerp_to_gamma(Color32::BLACK, if t.dark { 0.12 } else { 0.22 });
    let edge = spent_edge.lerp_to_gamma(edge_base, life).gamma_multiply(a);

    // Paper halo knocks out underlying book glyphs cleanly.
    painter.add(Shape::Path(PathShape::closed_line(
        pts.clone(),
        Stroke::new(3.4, t.paper.gamma_multiply(0.94 * a)),
    )));
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(centre, inner_fill);
    for &p in &pts {
        mesh.colored_vertex(p, fill);
    }
    let ring = pts.len() as u32;
    for i in 0..ring {
        mesh.add_triangle(0, 1 + i, 1 + (i + 1) % ring);
    }
    painter.add(Shape::mesh(mesh));
    painter.add(Shape::Path(PathShape::closed_line(
        pts,
        Stroke::new(1.35, edge),
    )));
}
