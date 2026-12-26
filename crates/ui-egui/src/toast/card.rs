//! One toast's card: measured first, so a stack can place it, then drawn.
//!
//! The surface is always the theme's frosted glass with a hairline edge;
//! the tone lives only in the small mark at the card's left.

use std::sync::Arc;

use egui::text::{LayoutJob, TextFormat};
use egui::{
    Button, Color32, Context, CornerRadius, CursorIcon, FontId, Galley, Painter, Pos2, Rect,
    Stroke, StrokeKind, Ui, Vec2, pos2,
};

use super::Live;
use crate::icons::Icon;
use crate::theme::{self, Tokens};
use crate::ui_command::{Commands, Sent, UiCommand};
use mareader_engine::toast::Tone;

const PAD_X: f32 = 12.0;
/// The words' inset from the card's top and bottom edges.
const PAD_Y: f32 = 11.0;
/// The shortest card: one line of words with air above and below.
const ONE_H: f32 = 38.0;
/// From the card's left edge to the mark, and from the mark to the words.
const ICON: f32 = 18.0;
const ICON_GAP: f32 = 8.0;
/// The countdown ring hugging the mark: its radius and stroke.
const RING_R: f32 = 12.5;
const RING_W: f32 = 1.5;
/// The words' right inset, with nothing after them.
const RIGHT_PAD: f32 = 12.0;
/// The action always keeps this much air from the words, wrapped or not.
const ACTION_GAP: f32 = 10.0;
/// The gentle corner of a two-line card between capsule and rectangle.
const WRAP_R: f32 = 18.0;
/// The player's tab: its height and its words' inset.
pub(super) const ISLAND_H: f32 = 28.0;
pub(super) const ISLAND_PAD: f32 = 16.0;
const ACTION_H: f32 = 26.0;
const ARROW_W: f32 = 32.0;

/// A card laid out for one width.
pub(super) struct Card {
    galley: Arc<Galley>,
    /// Hugging the words: the mark, the words and any action.
    pub width: f32,
    pub height: f32,
    /// The action button's width, nothing without one.
    action: f32,
}

impl Card {
    /// A capsule for one line, a gentle rectangle for two.
    pub(super) fn radius(&self) -> CornerRadius {
        match self.galley.rows.len() {
            1 => CornerRadius::from(self.height / 2.0),
            _ => CornerRadius::from(WRAP_R),
        }
    }
}

/// The medium face at `size`, the regular one where it is missing.
pub(crate) fn medium(ctx: &Context, size: f32) -> FontId {
    let med = theme::medium(size);
    match ctx.fonts_mut(|f| f.families().contains(&med.family)) {
        true => med,
        false => FontId::proportional(size),
    }
}

fn action_job(ctx: &Context, live: &Live, mark: Color32) -> LayoutJob {
    let mut job = LayoutJob::default();
    let label_font = medium(ctx, 11.5);
    job.append(live.toast.label, 0.0, TextFormat::simple(label_font, mark));
    job
}

/// The Undo shortcut as a quiet hover tip, never crammed beside the word.
fn undo_tip(ctx: &Context) -> &'static str {
    let platform = ctx
        .data(|d| d.get_temp::<crate::platform::Platform>(egui::Id::unique("toast-platform")))
        .unwrap_or_else(crate::platform::Platform::current);
    match platform == crate::platform::Platform::Mac {
        true => "⌘Z",
        false => "Ctrl+Z",
    }
}

/// The words of `live`, with its repeat count in the tone.
fn message_job(live: &Live, font: FontId, ink: Color32, small: FontId, mark: Color32) -> LayoutJob {
    let mut job = LayoutJob::default();
    job.append(&live.toast.message, 0.0, TextFormat::simple(font, ink));
    if live.times > 1 {
        let count = format!("  ×{}", live.times);
        job.append(&count, 0.0, TextFormat::simple(small, mark));
    }
    job
}

pub(super) fn measure(ctx: &Context, live: &Live, max_width: f32, t: &Tokens) -> Card {
    let swatch = look(live.toast.tone, t);
    let action = match live.toast.undo {
        Some(_) if live.toast.label == mareader_engine::study_mode::OPEN_CARDS => ARROW_W,
        Some(_) => {
            let job = action_job(ctx, live, swatch.mark);
            let galley = ctx.fonts_mut(|f| f.layout_job(job));
            galley.size().x + 20.0
        }
        None => 0.0,
    };
    let gap = match action > 0.0 {
        true => ACTION_GAP,
        false => 0.0,
    };
    let chrome = PAD_X + ICON + ICON_GAP + gap + action + RIGHT_PAD;
    let room = (max_width - chrome).max(80.0);
    let font = medium(ctx, 12.5);
    let small = medium(ctx, t.text_small);
    // One line laid out whole: if it fits the room, the card hugs it.
    let mut whole = message_job(live, font.clone(), t.ink, small.clone(), swatch.mark);
    whole.wrap.max_width = f32::INFINITY;
    let whole = ctx.fonts_mut(|f| f.layout_job(whole));
    let (galley, words) = match whole.size().x <= room {
        true => {
            let words = whole.size().x;
            (whole, words)
        }
        false => {
            let mut job = message_job(live, font, t.ink, small, swatch.mark);
            job.wrap.max_width = room;
            job.wrap.max_rows = 2;
            let galley = ctx.fonts_mut(|f| f.layout_job(job));
            let words = galley
                .rows
                .iter()
                .map(|row| row.rect().width())
                .fold(0.0f32, f32::max);
            (galley, words)
        }
    };
    let height = (galley.size().y + 2.0 * PAD_Y).max(ONE_H);
    Card {
        galley,
        width: chrome + words,
        height,
        action,
    }
}

/// The tone's theme-harmonised semantic colours: green, amber or red.
pub(super) struct Swatch {
    pub mark: Color32,
    pub soft: Color32,
}

pub(super) fn look(tone: Tone, t: &Tokens) -> Swatch {
    let raw = match tone {
        Tone::Info => t.toast.info,
        Tone::Warning => t.toast.warning,
        Tone::Error => t.toast.error,
    };
    Swatch {
        mark: theme::color(raw.mark),
        soft: theme::color(raw.soft),
    }
}

/// The mark's colour: accent for info with an action, tone otherwise.
fn icon_color(tone: Tone, has_action: bool, t: &Tokens) -> Color32 {
    match tone {
        Tone::Info if has_action => t.accent,
        _ => look(tone, t).mark,
    }
}

/// The action pill in the mark's own colour: the accent soft for info,
/// the tone's soft fill otherwise.
fn action_tints(tone: Tone, has_action: bool, t: &Tokens) -> (Color32, Color32) {
    match tone {
        Tone::Info if has_action => (t.accent, t.accent_soft),
        _ => {
            let s = look(tone, t);
            (s.mark, s.soft)
        }
    }
}

/// How a card's body is drawn where it sits.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Body {
    /// In front, floating over the page.
    Front,
    /// Peeking out behind: the same glass a shade toward the ink.
    Behind,
    /// In the opened list, flat on the panel with no edge of its own.
    Listed,
}

/// A body's fill and edge: glass in front, quieter behind, nothing listed.
fn paint_of(body: Body, t: &Tokens) -> (Color32, Color32) {
    match body {
        Body::Front => (t.glass, t.line),
        Body::Behind => (
            t.glass.lerp_to_gamma(t.ink, 0.05),
            t.line.gamma_multiply(0.6),
        ),
        Body::Listed => (Color32::TRANSPARENT, Color32::TRANSPARENT),
    }
}

/// Two shadows for one card: a wide ambient wash under a tight contact.
fn layered(t: &Tokens) -> [egui::epaint::Shadow; 2] {
    [
        egui::epaint::Shadow {
            offset: [0, 6],
            blur: 18,
            spread: 2,
            color: t.shadow.gamma_multiply(0.45),
        },
        egui::epaint::Shadow {
            offset: [0, 1],
            blur: 4,
            spread: 0,
            color: t.shadow.gamma_multiply(0.75),
        },
    ]
}

/// The card's body alone at `rect`, glass and hairline, layered shadow
/// only where it floats in front.
pub(super) fn shell(ui: &Ui, rect: Rect, radius: CornerRadius, body: Body, t: &Tokens) {
    let painter = ui.painter();
    let (fill, edge) = paint_of(body, t);
    if body == Body::Front {
        for shadow in layered(t) {
            painter.add(shadow.as_shape(rect, radius));
        }
    }
    painter.rect(
        rect,
        radius,
        fill,
        Stroke::new(1.0, edge),
        StrokeKind::Inside,
    );
}

/// The tone's small mark: all the colour a card ever shows lives here.
fn tone_icon(painter: &Painter, center: Pos2, tone: Tone, has_action: bool, t: &Tokens) {
    let r = ICON / 2.0;
    let white = Stroke::new(2.2, Color32::WHITE);
    let disc = |color: Color32| painter.circle_filled(center, r, color);
    let bang = |h: f32, drop: f32| {
        let bar = Rect::from_center_size(center + egui::vec2(0.0, -drop), egui::vec2(2.6, h));
        painter.rect_filled(bar, 0.0, Color32::WHITE);
        painter.circle_filled(
            center + egui::vec2(0.0, h / 2.0 - drop + 3.4),
            1.5,
            Color32::WHITE,
        );
    };
    let color = icon_color(tone, has_action, t);
    match tone {
        Tone::Error => {
            disc(color);
            bang(6.0, 1.2);
        }
        Tone::Warning => {
            let amber = color;
            let points = vec![
                center + egui::vec2(0.0, -9.0),
                center + egui::vec2(8.4, 6.8),
                center + egui::vec2(-8.4, 6.8),
            ];
            painter.add(egui::epaint::PathShape::convex_polygon(
                points,
                amber,
                Stroke::new(3.0, amber),
            ));
            bang(5.0, 0.4);
        }
        Tone::Info if has_action => {
            disc(color);
            painter.circle_filled(center + egui::vec2(0.0, -3.6), 1.5, Color32::WHITE);
            let stem = Rect::from_center_size(center + egui::vec2(0.0, 1.8), egui::vec2(2.6, 5.4));
            painter.rect_filled(stem, 0.0, Color32::WHITE);
        }
        Tone::Info => {
            disc(color);
            let at = |dx: f32, dy: f32| center + egui::vec2(dx, dy);
            for (a, b) in [
                (at(-4.4, 0.2), at(-1.4, 3.4)),
                (at(-1.4, 3.4), at(4.4, -3.4)),
            ] {
                painter.line_segment([a, b], white);
                painter.circle_filled(b, 1.1, Color32::WHITE);
            }
        }
    }
}

/// The clock as a whisper-thin arc around the mark, draining clockwise
/// from the top; a held clock stands still, so the arc does too.
fn countdown_ring(painter: &Painter, center: Pos2, tone: Tone, fraction: f32, color: Color32) {
    let points = drained(&ring_loop(center, tone), fraction);
    if points.len() < 2 {
        return;
    }
    painter.add(egui::epaint::PathShape::line(
        points,
        Stroke::new(RING_W, color),
    ));
}

/// The ring's full loop from its top: a circle, or for the warning
/// triangle a rounded copy of its own silhouette, apex first.
fn ring_loop(center: Pos2, tone: Tone) -> Vec<Pos2> {
    match tone {
        Tone::Warning => triangle_loop(center),
        _ => (0..72)
            .map(|i| {
                let a = -std::f32::consts::FRAC_PI_2 + std::f32::consts::TAU * i as f32 / 72.0;
                center + egui::vec2(a.cos(), a.sin()) * RING_R
            })
            .collect(),
    }
}

/// A rounded triangle outside the warning mark's, its loop starting
/// at the apex and running clockwise: apex, lower right, lower left.
fn triangle_loop(center: Pos2) -> Vec<Pos2> {
    let raw = [
        egui::vec2(0.0, -9.0),
        egui::vec2(8.4, 6.8),
        egui::vec2(-8.4, 6.8),
    ];
    let centroid = egui::vec2(0.0, 1.6);
    let verts: Vec<egui::Vec2> = raw
        .iter()
        .map(|v| *v + (*v - centroid).normalized() * 6.5)
        .collect();
    let mut pts = Vec::new();
    for i in 0..3 {
        let prev = verts[(i + 2) % 3];
        let curr = verts[i];
        let next = verts[(i + 1) % 3];
        let p_in = curr - (curr - prev).normalized() * 3.4;
        let p_out = curr + (next - curr).normalized() * 3.4;
        for s in 0..6 {
            let t = s as f32 / 6.0;
            let q = (1.0 - t) * (1.0 - t) * p_in + 2.0 * (1.0 - t) * t * curr + t * t * p_out;
            pts.push(center + q);
        }
    }
    let apex = center + verts[0];
    let at = pts
        .iter()
        .enumerate()
        .min_by(|a, b| {
            (*a.1 - apex)
                .length_sq()
                .total_cmp(&(*b.1 - apex).length_sq())
        })
        .map_or(0, |(i, _)| i);
    pts.rotate_left(at);
    pts
}

/// The first `fraction` of a loop, measured along it; 1 closes it.
fn drained(loop_pts: &[Pos2], fraction: f32) -> Vec<Pos2> {
    let span = fraction.clamp(0.0, 1.0);
    if span <= 0.0 || loop_pts.is_empty() {
        return Vec::new();
    }
    if span >= 1.0 {
        let mut out = loop_pts.to_vec();
        out.push(loop_pts[0]);
        return out;
    }
    let total: f32 = (0..loop_pts.len())
        .map(|i| loop_pts[i].distance(loop_pts[(i + 1) % loop_pts.len()]))
        .sum();
    let mut left = total * span;
    let mut out = vec![loop_pts[0]];
    for i in 0..loop_pts.len() {
        let (a, b) = (loop_pts[i], loop_pts[(i + 1) % loop_pts.len()]);
        let len = a.distance(b);
        if left < len {
            if left > 0.0 {
                out.push(a + (b - a) * (left / len));
            }
            break;
        }
        left -= len;
        out.push(b);
    }
    out
}

/// The action button's place: right inset, centred on the words' row.
fn action_at(rect: Rect, card: &Card) -> Rect {
    let row = rect.center().y;
    Rect::from_min_max(
        pos2(rect.right() - RIGHT_PAD - card.action, row - ACTION_H / 2.0),
        pos2(rect.right() - RIGHT_PAD, row + ACTION_H / 2.0),
    )
}

/// Where a card's buttons sit: presses there never drag the card.
pub(super) fn controls(rect: Rect, card: &Card) -> Rect {
    match card.action > 0.0 {
        true => action_at(rect, card),
        false => Rect::NOTHING,
    }
}

/// The mark, the words and the button. Nothing closes a card but time,
/// a swipe, or the button's own answer.
pub(super) fn content(ui: &mut Ui, rect: Rect, live: &Live, card: &Card, out: &mut Commands) {
    let t = Tokens::get(ui.ctx());
    let painter = ui.painter().clone();
    let icon = pos2(rect.left() + PAD_X + ICON / 2.0, rect.center().y);
    if !live.listed && !live.going() {
        let tint = icon_color(live.toast.tone, live.toast.undo.is_some(), &t);
        countdown_ring(
            &painter,
            icon,
            live.toast.tone,
            live.remaining().unwrap_or(1.0),
            tint.gamma_multiply(0.5),
        );
    }
    tone_icon(
        &painter,
        icon,
        live.toast.tone,
        live.toast.undo.is_some(),
        &t,
    );
    let middle = rect.center().y;
    let words = card.galley.size().y;
    let text = pos2(
        rect.left() + PAD_X + ICON + ICON_GAP,
        (middle - words / 2.0).round(),
    );
    painter.galley(text, card.galley.clone(), t.ink);
    if live.going() {
        return;
    }
    let Some(command) = &live.toast.undo else {
        return;
    };
    let at = action_at(rect, card);
    let pressed = action_button(ui, at, live);
    pressed.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, live.toast.label));
    let tip = match live.toast.label == "Undo" {
        true => undo_tip(ui.ctx()),
        false => live.toast.label,
    };
    let pressed = pressed.on_hover_text(tip);
    if pressed.clicked() {
        out.push(Sent::Engine((**command).clone()));
        out.push(Sent::Ui(UiCommand::CloseToast(live.id)));
    }
}

/// A compact action, confined to the toast's control rectangle.
fn action_button(ui: &mut Ui, at: Rect, live: &Live) -> egui::Response {
    let t = Tokens::get(ui.ctx());
    let (mark, soft) = action_tints(live.toast.tone, live.toast.undo.is_some(), &t);
    let button = if live.toast.label == mareader_engine::study_mode::OPEN_CARDS {
        Button::image(Icon::ChevronRight.image(ui, 14.0).tint(mark))
    } else {
        Button::new(action_job(ui.ctx(), live, mark)).wrap_mode(egui::TextWrapMode::Extend)
    };
    let button = button
        .fill(soft)
        .stroke(Stroke::new(1.0, mark.gamma_multiply(0.3)))
        .corner_radius(ACTION_H / 2.0);
    ui.scope(|ui| {
        ui.spacing_mut().button_padding = Vec2::new(8.0, 2.0);
        ui.spacing_mut().interact_size.y = 0.0;
        ui.put(at, button)
    })
    .inner
    .on_hover_cursor(CursorIcon::PointingHand)
}

#[cfg(test)]
mod tests {
    use super::*;
    use mareader_appearance::{Appearance, BaseMode};

    #[test]
    fn compact_cards_hug_short_messages() {
        let ctx = Context::default();
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            let t = Tokens::new(&Appearance::default());
            let mut toasts = super::super::Toasts::default();
            for message in [
                "Highlights saved",
                "Moved a book to the selected shelf",
                "The library is ready to use again",
                "Copied the text to the clipboard",
            ] {
                for undo in [false, true] {
                    let toast = mareader_engine::toast::Toast::info(message);
                    let toast = if undo {
                        let action = mareader_engine::study::Action::Restore(Vec::new());
                        toast.undo(mareader_engine::command::Command::Study(action))
                    } else {
                        toast
                    };
                    toasts.push(toast);
                    let live = toasts.live.last().unwrap();
                    let card = measure(ui.ctx(), live, super::super::WIDTH, &t);
                    assert_eq!(card.galley.rows.len(), 1, "{message}, undo={undo}");
                    assert!(card.height < 44.0, "{message}: sleek, not tall");
                    assert!(card.width <= super::super::WIDTH, "{message}: hugs");
                }
            }
            // A short note hugs tight; a long one wraps and grows taller.
            toasts.push(mareader_engine::toast::Toast::info("Copied"));
            let short = measure(
                ui.ctx(),
                toasts.live.last().unwrap(),
                super::super::WIDTH,
                &t,
            );
            assert!(short.width < 200.0, "Copied hugs: {}", short.width);
            toasts.push(mareader_engine::toast::Toast::info(
                "Removed the highlight from the second paragraph of chapter four of the book",
            ));
            let long = measure(
                ui.ctx(),
                toasts.live.last().unwrap(),
                super::super::WIDTH,
                &t,
            );
            assert_eq!(long.galley.rows.len(), 2);
            assert!(long.height > short.height, "two lines stand taller");
            assert!(long.width <= super::super::WIDTH);
        });
        output.textures_delta.clear();
    }

    #[test]
    fn action_buttons_fit_the_compact_card() {
        let ctx = Context::default();
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            let t = Tokens::new(&Appearance::default());
            let mut toasts = super::super::Toasts::default();
            for label in ["Open cards", "Resume", "Undo"] {
                let action = mareader_engine::study::Action::Restore(Vec::new());
                let command = mareader_engine::command::Command::Study(action);
                toasts
                    .push(mareader_engine::toast::Toast::info("A message").action(label, command));
                let live = toasts.live.last().unwrap();
                let card = measure(ui.ctx(), live, super::super::WIDTH, &t);
                let rect = Rect::from_min_size(pos2(0.0, 0.0), Vec2::new(card.width, card.height));
                let target = action_at(rect, &card);
                if label == mareader_engine::study_mode::OPEN_CARDS {
                    assert_eq!(card.action, ARROW_W);
                } else {
                    assert!(card.action > ARROW_W, "{label} should keep its text");
                }
                let shown = action_button(ui, target, live).rect;
                assert!(
                    target.contains_rect(shown),
                    "{label}: {shown:?} exceeds {target:?}"
                );
                assert!(
                    rect.contains_rect(shown),
                    "{label}: {shown:?} outside {rect:?}"
                );
                assert!(shown.height() <= ACTION_H + 0.1, "{label}: {shown:?}");
            }
        });
        output.textures_delta.clear();
    }

    #[test]
    fn the_warning_ring_traces_the_triangle_and_the_rest_stay_round() {
        let c = pos2(100.0, 100.0);
        let tri = triangle_loop(c);
        assert!(tri.len() > 12, "rounded corners sampled: {}", tri.len());
        // The loop starts at the apex, above where the mark's tip sits.
        assert!(tri[0].y < c.y - 9.0, "{:?}", tri[0]);
        assert!(drained(&tri, 0.0).is_empty());
        let full = drained(&tri, 1.0);
        assert_eq!(full.first(), full.last(), "a spent clock closes the loop");
        let half = drained(&tri, 0.5);
        assert!(half.len() > 2 && half.len() < full.len(), "halfway round");
        // Halfway round is along the bottom edge, not back up the left.
        let end = half.last().expect("half drawn");
        assert!(end.y > c.y, "bottom edge by half time: {end:?}");
        assert!((end.x - c.x).abs() < 9.0, "near the base's middle: {end:?}");
        // The other tones keep the circle.
        for tone in [Tone::Info, Tone::Error] {
            let circ = ring_loop(c, tone);
            assert!(
                circ.iter()
                    .all(|pt| ((*pt - c).length() - RING_R).abs() < 0.05),
                "{tone:?} stays round"
            );
        }
    }

    #[test]
    fn tones_keep_distinct_marks_on_one_neutral_paper() {
        let light = Tokens::new(&Appearance::default());
        let sepia = Tokens::new(&Appearance {
            tint_hue: 34,
            tint_strength: 25,
            ..Appearance::default()
        });
        let dark = Tokens::new(&Appearance {
            base: BaseMode::Dark,
            ..Appearance::default()
        });
        let info = look(Tone::Info, &light);
        let warn = look(Tone::Warning, &light);
        let err = look(Tone::Error, &light);
        assert_ne!(info.mark, warn.mark);
        assert_ne!(warn.mark, err.mark);
        assert_ne!(info.mark, err.mark);
        assert_ne!(info.mark, light.accent);
        assert_ne!(info.mark, look(Tone::Info, &sepia).mark);
        let mid = light.toward(&dark, 0.5);
        assert_ne!(mid.toast, light.toast);
        assert_ne!(mid.toast, dark.toast);
        // The action pill wears the mark's colour, softly filled.
        assert_eq!(icon_color(Tone::Info, true, &light), light.accent);
        assert_eq!(icon_color(Tone::Info, false, &light), info.mark);
        assert_eq!(
            action_tints(Tone::Info, true, &light),
            (light.accent, light.accent_soft)
        );
        assert_eq!(
            action_tints(Tone::Warning, true, &light),
            (warn.mark, warn.soft)
        );
        assert_eq!(
            action_tints(Tone::Error, true, &dark).1,
            look(Tone::Error, &dark).soft
        );
        // The paper never takes the tone: glass in front, clear in the list.
        assert_eq!(paint_of(Body::Front, &light), (light.glass, light.line));
        assert_eq!(
            paint_of(Body::Front, &dark),
            (dark.glass, dark.line),
            "and on a dark theme"
        );
        assert_eq!(
            paint_of(Body::Listed, &light),
            (Color32::TRANSPARENT, Color32::TRANSPARENT)
        );
    }
}
