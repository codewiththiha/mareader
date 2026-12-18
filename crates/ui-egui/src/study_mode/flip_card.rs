//! Draws the deck's 3D flip and swipe card animations.
//!
//! Tessellated face vertices rotate in perspective; upcoming cards peek below.

use crate::shared::drag_gate::DragGate;
use std::cell::Cell;
use std::f32::consts::PI;

use egui::emath::Rot2;
use egui::epaint::{Mesh, Tessellator};
use egui::{CursorIcon, Id, Painter, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Ui, Vec2, vec2};

use crate::motion;
use crate::shared;
use crate::theme::Tokens;

#[path = "card_face.rs"]
mod face;

pub(super) use face::need;

/// What the front says to a screen reader, after the word.
pub const TURN_HINT: &str = "turn to see its meaning";
/// Seconds to turn over, and to fly aside.
const TURN: f32 = 0.45;
const FLY: f32 = 0.28;
/// A swipe: past this share of the width, or faster than this flick.
const SWIPE: f32 = 0.28;
const FLICK: f32 = 600.0;
/// Degrees of tilt at a full width's drag.
const TILT: f32 = 12.0;
/// The eye's distance, in card widths.
const DEPTH: f32 = 3.0;
/// How much of a drag past either end the card follows.
const BAND: f32 = 0.25;
/// How far each card beneath shows past the bottom, and how it shrinks.
const PEEK: f32 = 6.0;
const SHRINK: f32 = 0.04;
/// Room under the card for the ones beneath.
pub const UNDER: f32 = 2.0 * PEEK + 4.0;

/// One card's two faces.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Faces {
    pub word: String,
    /// The band, in the front's top right corner.
    pub badge: String,
    pub meaning: String,
    /// The word class, in the back's top corner.
    pub class: String,
    pub synonyms: String,
    pub usage: String,
    /// How the word sounds, drawn under it on the front.
    pub sound: Vec<mareader_engine::sounds::Line>,
    /// The word is being said aloud now: the front's speaker answers it.
    pub saying: bool,
    /// The time left, in the top left corner, when the deck has no header.
    pub clock: String,
    /// Which card this is, top middle, when the deck has no header.
    pub count: String,
}

impl Faces {
    /// What a screen reader hears: the word, or the back once turned.
    pub fn label(&self, turned: bool) -> String {
        if !turned {
            return format!("{}, {TURN_HINT}", self.word);
        }
        let back = [&self.meaning, &self.class, &self.synonyms, &self.usage];
        let back = back.into_iter().filter(|s| !s.is_empty());
        back.map(String::as_str).collect::<Vec<_>>().join(" · ")
    }
}

/// What the reader did to the card this frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gesture {
    Turn,
    Step(isize),
    /// The front's speaker was pressed: say the word, not turn it.
    Say,
}

/// Where a card stands: its middle, its turn and tilt, its size.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub center: Pos2,
    /// Radians about the upright axis; 0 faces the reader.
    pub angle: f32,
    pub tilt: f32,
    pub scale: f32,
    /// The eye's distance, in points.
    pub depth: f32,
}

impl Pose {
    /// Where a point `p` of the flat card, from its middle, is seen.
    pub fn place(&self, p: Vec2) -> Pos2 {
        let (sin, cos) = self.angle.sin_cos();
        let near = self.depth / (self.depth + p.x * sin).max(1.0);
        let flat = vec2(p.x * cos * near, p.y * near) * self.scale;
        self.center + Rot2::from_angle(self.tilt) * flat
    }
}

/// What a click at `at` does: say the word on the speaker, else turn.
fn clicked(say: Option<Rect>, at: Option<Pos2>) -> Gesture {
    let on_say = say.zip(at).is_some_and(|(rect, at)| rect.contains(at));
    match on_say {
        true => Gesture::Say,
        false => Gesture::Turn,
    }
}

/// Where a drag past an end stops following the pointer.
pub fn band(dx: f32, at: usize, count: usize) -> f32 {
    let open = if dx < 0.0 { at + 1 < count } else { at > 0 };
    if open { dx } else { dx * BAND }
}

/// The step a drag let go of makes: on, back, or none.
pub fn settle(dx: f32, vx: f32, width: f32, at: usize, count: usize) -> isize {
    let far = dx.abs() > width * SWIPE;
    let flick = vx.abs() > FLICK && dx != 0.0 && vx.signum() == dx.signum();
    if !(far || flick) {
        return 0;
    }
    let step = if dx < 0.0 { 1 } else { -1 };
    let open = if step > 0 { at + 1 < count } else { at > 0 };
    if open { step } else { 0 }
}

fn ease(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// A card leaving: which, how turned, and where it heads.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Fly {
    from: usize,
    turn: f32,
    /// -1 leaves left, 1 right.
    dir: f32,
    dx: f32,
    t: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct State {
    /// 0 shows the front, 1 the back, linear in time.
    turn: f32,
    /// The drag so far, before any band.
    dx: f32,
    shown: Option<usize>,
    fly: Option<Fly>,
    /// How far a long back is scrolled, and how far it could be.
    scroll: f32,
    over: f32,
    /// Where the front's speaker shows, to be pressed again next frame.
    say: Option<Rect>,
}

/// The cards at `at` of `count`, `face` naming each; `size` is the top one's.
pub fn show(
    ui: &mut Ui,
    id: Id,
    size: Vec2,
    (at, count, turned): (usize, usize, bool),
    face: &dyn Fn(usize) -> Option<Faces>,
) -> Option<Gesture> {
    let ctx = ui.ctx().clone();
    let mut s: State = ctx.data(|d| d.get_temp(id)).unwrap_or_default();
    let dt = ui.input(|i| i.stable_dt).min(0.1);
    let (rect, resp) = ui.allocate_exact_size(size + vec2(0.0, UNDER), Sense::click_and_drag());
    let moving = motion::secs(&ctx, 1.0) > 0.0;
    s.follow(at, turned, moving);
    let target = f32::from(u8::from(turned));
    s.turn = match moving {
        true => toward(s.turn, target, dt / TURN),
        false => target,
    };
    let gesture = s.handle(ui, &resp, (at, count), dt, moving);
    if let Some(held) = ctx.data(|d| d.get_temp::<f32>(id.with("held"))) {
        s.dx = held;
    }
    s.wheel(ui, &resp, turned);
    if let Some(y) = ctx.data(|d| d.get_temp::<f32>(id.with("scrolled"))) {
        s.scroll = y.clamp(0.0, s.over);
    }
    s.fly = s.fly.and_then(|mut fly| {
        fly.t += dt / FLY;
        (fly.t < 1.0).then_some(fly)
    });
    let card = Rect::from_min_size(rect.min, size);
    let (over, say) = s.draw(ui, card, (at, count), face);
    (s.over, s.say) = (over, say);
    if s.turn != target || s.dx != 0.0 || s.fly.is_some() {
        ctx.request_repaint();
    }
    if resp.dragged_primary() {
        ctx.set_cursor_icon(CursorIcon::Grabbing);
    } else if resp.hovered() {
        ctx.set_cursor_icon(CursorIcon::PointingHand);
    }
    let label = face(at).map(|f| f.label(turned)).unwrap_or_default();
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &label));
    let spoken = matches!(gesture, Some(Gesture::Say));
    let used = (gesture.is_some() && !spoken) || turned || s.shown.is_some_and(|was| was != at);
    if !taught(&ctx, used) {
        shared::tip(&resp, "Click to turn, drag to move on", Some("Space · ← →"));
    }
    s.shown = Some(at);
    ctx.data_mut(|d| d.insert_temp(id, s));
    gesture
}

/// Whether the reader has turned or moved a card, in any run; `used`
/// says this frame they did.
pub(super) fn taught(ctx: &egui::Context, used: bool) -> bool {
    let id = Id::unique("study-card-taught");
    let was = ctx.data_mut(|d| d.get_persisted::<bool>(id));
    if used && was != Some(true) {
        ctx.data_mut(|d| d.insert_persisted(id, true));
    }
    used || was == Some(true)
}

/// Shots: holds the card `dx` aside, as a drag would.
pub fn hold(ctx: &egui::Context, id: Id, dx: f32) {
    ctx.data_mut(|d| d.insert_temp(id.with("held"), dx));
}

/// Shots: scrolls a long back `y` down, as the wheel would.
pub fn scroll(ctx: &egui::Context, id: Id, y: f32) {
    ctx.data_mut(|d| d.insert_temp(id.with("scrolled"), y));
}

impl State {
    /// The wheel over a turned card scrolls a back too long for it.
    fn wheel(&mut self, ui: &Ui, resp: &egui::Response, turned: bool) {
        if !turned {
            self.scroll = 0.0;
            return;
        }
        let dy = ui.input(|i| i.smooth_scroll_delta.y);
        if self.over > 0.0 && resp.hovered() && dy != 0.0 {
            self.scroll = (self.scroll - dy).clamp(0.0, self.over);
            ui.ctx().input_mut(|i| i.smooth_scroll_delta.y = 0.0);
        }
    }

    /// A new card shown sends the last one flying, toward where it left.
    fn follow(&mut self, at: usize, turned: bool, moving: bool) {
        let Some(from) = self.shown.filter(|&from| from != at) else {
            return;
        };
        let fly = Fly {
            from,
            turn: self.turn,
            dir: if at > from { -1.0 } else { 1.0 },
            dx: self.dx,
            t: 0.0,
        };
        self.fly = moving.then_some(fly);
        (self.dx, self.scroll) = (0.0, 0.0);
        self.turn = f32::from(u8::from(turned));
    }

    /// A click turns the card, a drag let go of far enough moves on.
    fn handle(
        &mut self,
        ui: &Ui,
        resp: &egui::Response,
        (at, count): (usize, usize),
        dt: f32,
        moving: bool,
    ) -> Option<Gesture> {
        let say = self.say;
        let mut gesture = None;
        if resp.dragged_primary() {
            self.dx += resp.drag_delta().x;
        }
        if resp.drag_stopped_primary() {
            let vx = ui.input(|i| i.pointer.velocity().x);
            let step = settle(self.dx, vx, resp.rect.width(), at, count);
            if step != 0 {
                gesture = Some(Gesture::Step(step));
            }
        }
        if resp.clicked() {
            gesture = Some(clicked(say, resp.interact_pointer_pos()));
        }
        if !resp.dragged_primary() && !matches!(gesture, Some(Gesture::Step(_))) {
            self.dx = spring(self.dx, dt, moving);
        }
        gesture
    }

    /// The cards beneath, the top one, and the one flying off over it;
    /// gives how far the top one's back can scroll.
    fn draw(
        &self,
        ui: &Ui,
        card: Rect,
        (at, count): (usize, usize),
        face: &dyn Fn(usize) -> Option<Faces>,
    ) -> (f32, Option<Rect>) {
        let size = card.size();
        let mut cards = Cards {
            painter: ui.painter().clone(),
            tess: tessellator(ui.ctx()),
            size,
            depth: size.x * DEPTH,
            t: Tokens::get(ui.ctx()),
            say: Cell::new(None),
        };
        let rise = self.fly.map_or(1.0, |fly| ease(fly.t));
        let under = count.saturating_sub(at.saturating_add(1)).min(2);
        for i in (1..=under).rev() {
            cards.blank(card, i as f32 + 1.0 - rise);
        }
        let dx = band(self.dx, at, count);
        let (mut over, mut say) = (0.0, None);
        if let Some(faces) = face(at) {
            let lift = 1.0 + 0.02 * (dx.abs() / 40.0).min(1.0);
            let level = 1.0 - rise;
            let pose = Pose {
                center: card.center() + vec2(dx, level * peek_drop(size.y, 1.0)),
                angle: ease(self.turn) * PI,
                tilt: dx / size.x * TILT.to_radians(),
                scale: (1.0 - SHRINK * level) * lift,
                depth: cards.depth,
            };
            over = cards.card(&faces, pose, 1.0, self.scroll);
            say = cards.say.take().map(|local| {
                let at = pose.place(local.center().to_vec2());
                Rect::from_center_size(at, local.size() * pose.scale)
            });
        }
        if let Some(fly) = self.fly
            && let Some(faces) = face(fly.from)
        {
            let e = ease(fly.t);
            let off = fly.dx + (fly.dir * size.x * 1.3 - fly.dx) * e;
            let pose = Pose {
                center: card.center() + vec2(off, 0.0),
                angle: ease(fly.turn) * PI,
                tilt: off / size.x * TILT.to_radians(),
                scale: 1.0,
                depth: cards.depth,
            };
            cards.card(&faces, pose, 1.0 - e, 0.0);
        }
        (over, say)
    }
}

fn toward(from: f32, to: f32, by: f32) -> f32 {
    if from < to {
        (from + by).min(to)
    } else {
        (from - by).max(to)
    }
}

/// A drag let go of eases back to rest.
fn spring(dx: f32, dt: f32, moving: bool) -> f32 {
    let dx = dx * (1.0 - (dt * 14.0).min(1.0));
    if !moving || dx.abs() < 0.5 { 0.0 } else { dx }
}

/// How far a card `level` deep sits below the top one's middle.
fn peek_drop(height: f32, level: f32) -> f32 {
    height * SHRINK * level / 2.0 + PEEK * level
}

pub(super) fn tessellator(ctx: &egui::Context) -> Tessellator {
    let options = ctx.tessellation_options(|o| *o);
    let atlas = ctx.fonts(|f| f.font_image_resolution());
    Tessellator::new(ctx.pixels_per_point(), options, atlas, Vec::new())
}

/// What a frame's cards are painted with.
struct Cards {
    painter: Painter,
    tess: Tessellator,
    size: Vec2,
    depth: f32,
    t: Tokens,
    /// Where the front's speaker was painted, from the card's middle.
    say: Cell<Option<Rect>>,
}

impl Cards {
    /// A card beneath, `level` deep, its face hidden.
    fn blank(&mut self, top: Rect, level: f32) {
        let pose = Pose {
            center: top.center() + vec2(0.0, peek_drop(self.size.y, level)),
            angle: 0.0,
            tilt: 0.0,
            scale: 1.0 - SHRINK * level,
            depth: self.depth,
        };
        let shapes = self.sheet(0.5);
        self.paint(shapes, pose, 1.0, None);
    }

    /// One card, its back scrolled by `scroll`; gives how far it can scroll.
    fn card(&mut self, faces: &Faces, pose: Pose, alpha: f32, scroll: f32) -> f32 {
        let back = pose.angle > PI / 2.0;
        let mut shapes = self.sheet(1.0);
        let scrolled = match back {
            true => self.back(faces, &mut shapes, scroll),
            false => {
                self.front(faces, &mut shapes);
                None
            }
        };
        let angle = if back { pose.angle - PI } else { pose.angle };
        let pose = Pose { angle, ..pose };
        self.paint(shapes, pose, alpha, None);
        let Some(long) = scrolled else {
            return 0.0;
        };
        self.paint(long.text, pose, alpha, Some(long.window));
        self.paint(long.fade, pose, alpha, None);
        long.over
    }

    fn local(&self) -> Rect {
        Rect::from_center_size(Pos2::ZERO, self.size)
    }

    /// The card itself: its shadow, paper and edge.
    fn sheet(&self, shadow: f32) -> Vec<Shape> {
        let r = self.local();
        let radius = self.t.radius_lg * 1.5;
        let shade = egui::Shadow {
            offset: [0, 10],
            blur: 28,
            spread: 0,
            color: self.t.shadow.gamma_multiply(shadow),
        };
        vec![
            Shape::Rect(shade.as_shape(r, radius)),
            Shape::rect_filled(r, radius, self.t.surface),
            Shape::rect_stroke(r, radius, Stroke::new(1.0, self.t.line), StrokeKind::Inside),
        ]
    }

    /// Tessellates `shapes`, then places every vertex as `pose` sees it,
    /// clipped to where `window`, on the flat card, is seen.
    fn paint(&mut self, shapes: Vec<Shape>, pose: Pose, alpha: f32, window: Option<Rect>) {
        if alpha <= 0.0 {
            return;
        }
        let mut mesh = Mesh::default();
        for shape in shapes {
            self.tess.tessellate_shape(shape, &mut mesh);
        }
        for v in &mut mesh.vertices {
            v.pos = pose.place(v.pos.to_vec2());
            if alpha < 1.0 {
                v.color = v.color.gamma_multiply(alpha);
            }
        }
        let painter = match window {
            Some(w) => {
                let (low, high) = (w.left_bottom(), w.right_bottom());
                let corners = [w.left_top(), w.right_top(), low, high];
                let seen = corners.map(|p| pose.place(p.to_vec2()));
                let clip = Rect::from_points(&seen).intersect(self.painter.clip_rect());
                self.painter.with_clip_rect(clip)
            }
            None => self.painter.clone(),
        };
        painter.add(Shape::mesh(mesh));
    }
}

#[cfg(test)]
mod tests {
    use std::f32::consts::PI;

    use egui::{Rect, pos2, vec2};

    use super::{Faces, Gesture, Pose, TURN_HINT, band, clicked, settle, taught};

    fn pose(angle: f32) -> Pose {
        Pose {
            center: pos2(100.0, 100.0),
            angle,
            tilt: 0.0,
            scale: 1.0,
            depth: 1200.0,
        }
    }

    #[test]
    fn a_card_facing_the_reader_keeps_its_size() {
        assert_eq!(pose(0.0).place(vec2(50.0, -30.0)), pos2(150.0, 70.0));
    }

    #[test]
    fn a_card_on_its_edge_has_no_width() {
        let edge = pose(PI / 2.0);
        let left = edge.place(vec2(-200.0, 0.0));
        let right = edge.place(vec2(200.0, 0.0));
        assert!((right.x - left.x).abs() < 0.01, "{left:?} {right:?}");
    }

    #[test]
    fn a_turning_card_shrinks_its_far_edge() {
        let turned = pose(0.4);
        let far = turned.place(vec2(200.0, 100.0)).y - 100.0;
        let near = turned.place(vec2(-200.0, 100.0)).y - 100.0;
        assert!(far < near, "far {far} near {near}");
    }

    #[test]
    fn a_swipe_steps_past_the_threshold_or_on_a_flick() {
        assert_eq!(settle(-150.0, 0.0, 400.0, 0, 3), 1);
        assert_eq!(settle(150.0, 0.0, 400.0, 1, 3), -1);
        assert_eq!(settle(-40.0, 0.0, 400.0, 0, 3), 0);
        assert_eq!(settle(-40.0, -900.0, 400.0, 0, 3), 1);
        assert_eq!(settle(-40.0, 900.0, 400.0, 0, 3), 0, "a flick back");
    }

    #[test]
    fn a_swipe_never_wraps_past_either_end() {
        assert_eq!(settle(150.0, 0.0, 400.0, 0, 3), 0);
        assert_eq!(settle(-150.0, 0.0, 400.0, 2, 3), 0);
        assert_eq!(band(100.0, 0, 3), 25.0);
        assert_eq!(band(-100.0, 0, 3), -100.0);
        assert_eq!(band(-100.0, 2, 3), -25.0);
    }

    #[test]
    fn the_back_is_heard_once_turned() {
        let faces = Faces {
            word: "gaunt".into(),
            meaning: "very thin".into(),
            class: "adjective".into(),
            ..Faces::default()
        };
        assert_eq!(faces.label(false), format!("gaunt, {TURN_HINT}"));
        assert_eq!(faces.label(true), "very thin · adjective");
    }

    #[test]
    fn a_click_on_the_speaker_says_the_word_instead_of_turning() {
        let speaker = Rect::from_min_size(pos2(40.0, 40.0), vec2(24.0, 24.0));
        assert_eq!(clicked(Some(speaker), Some(pos2(50.0, 50.0))), Gesture::Say);
        assert_eq!(
            clicked(Some(speaker), Some(pos2(90.0, 50.0))),
            Gesture::Turn
        );
        assert_eq!(clicked(None, Some(pos2(50.0, 50.0))), Gesture::Turn);
        assert_eq!(clicked(Some(speaker), None), Gesture::Turn);
    }

    #[test]
    fn the_hint_stops_once_a_card_was_turned_or_moved() {
        let ctx = egui::Context::default();
        assert!(!taught(&ctx, false), "a new reader sees it");
        assert!(taught(&ctx, true));
        assert!(taught(&ctx, false), "and never again after");
    }
}
