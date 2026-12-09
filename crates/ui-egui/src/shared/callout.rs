//! Callouts: one board that opens from a dot into a card and grows a bead.
//!
//! The board points at its trigger: the dot starts where the bead will stand,
//! the card opens away from the trigger with its words already inside, and
//! once it has landed the bead grows in place of an arrow. The bead is
//! optional, so the same board can be a plain floating card.
//!
//! Shared by everything that answers "and what does this do?": the study
//! mode chooser's buttons today, and any menu or surface that wants a
//! background of its own.

use egui::{
    Align, Context, CornerRadius, FontId, Id, Layout, Painter, Pos2, Rect, Response, Sense, Ui,
    UiBuilder, Vec2, WidgetInfo, WidgetType, pos2, vec2,
};
use mareader_choreo::{Arrival, Curves, Ease, Exit, Fade, IntroSpec, intro_frame};

use super::motion;
use super::popup_tuning;
use crate::theme::{self, Tokens};
use crate::z_order::{self, Tier};

/// Points between the trigger and the board.
pub const GAP: f32 = 16.0;
/// Room kept between the board and the window's edge.
pub const MARGIN: f32 = 12.0;
/// The circle the board opens from.
pub const DOT: f32 = 24.0;
/// The bead's radius at rest: the dot's mark standing off the board's edge.
pub const BEAD: f32 = 11.0;
/// How long the bead takes to grow, once the card has landed.
pub const BEAD_TIME: f32 = 0.18;
/// How long the dot stands alone before it opens, so the circle is seen.
pub const DOT_HOLD: f32 = 0.10;
/// The card's own corners, at most.
const RADIUS: f32 = 12.0;
/// The words' room inside the card.
const PAD: f32 = 14.0;

/// The board's entrance: the dot opens out into the card.
pub const INTRO: IntroSpec = IntroSpec {
    duration: 0.30,
    stagger: 0.0,
    distance: 0.0,
    from_scale: 1.0,
    ease: Ease::OutPower(2.4),
    curves: Curves::INHERIT,
    fade_lead: 1.0,
    arrival: Arrival::Expand,
};

/// The board's exit: a short fade where it stands.
pub const EXIT: Exit = Exit::Fade(Fade {
    duration: 0.16,
    ease: Ease::Out,
});

/// Which side of its trigger a board opens on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Below,
    Above,
    Right,
    Left,
}

impl Side {
    /// Whether the board stands above or below its trigger.
    pub fn stacked(self) -> bool {
        matches!(self, Self::Below | Self::Above)
    }

    /// Every side, in the order the room is tried.
    pub const ALL: [Self; 4] = [Self::Below, Self::Above, Self::Right, Self::Left];
}

/// How the bead comes out of the board's edge.
///
/// Its own motion, not the card's: the card opens out of its dot, and the bead
/// is a separate event on a separate clock.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BeadMove {
    /// It swells in place, a circle growing where it will stand.
    Grow,
    /// It rises out of the edge — up from a board above the bead's line, down
    /// from one below it, out sideways from either end: the surface bulges.
    #[default]
    Rise,
    /// It swells past its size once, then settles into it.
    Pop,
}

impl BeadMove {
    /// Every move, in the order the Debug tab shows them.
    pub const ALL: [Self; 3] = [Self::Grow, Self::Rise, Self::Pop];

    /// The tab's name for this move.
    pub fn label(self) -> &'static str {
        match self {
            Self::Grow => "Grow",
            Self::Rise => "Rise",
            Self::Pop => "Pop",
        }
    }
}

/// When the bead starts, how long it takes, and how it comes out.
///
/// The card's entrance and the bead were one clock: the bead could only begin
/// once the card had landed. They are two now, so the point may be there while
/// the card is still opening, or wait a while after it has settled.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bead {
    /// Where in the card's entrance the bead starts; `1` is once it lands.
    pub at: f32,
    /// How long the bead takes to grow, in seconds.
    pub time: f32,
    /// How it comes out of the edge.
    pub how: BeadMove,
    /// The curve it travels on; `Smooth` is the shipped one.
    pub ease: Ease,
}

impl Default for Bead {
    fn default() -> Self {
        Self {
            at: 1.0,
            time: BEAD_TIME,
            how: BeadMove::Rise,
            ease: Ease::Smooth,
        }
    }
}

/// The direction from the bead's edge into the board.
fn into(side: Side) -> Vec2 {
    match side {
        Side::Below => vec2(0.0, 1.0),
        Side::Above => vec2(0.0, -1.0),
        Side::Right => vec2(1.0, 0.0),
        Side::Left => vec2(-1.0, 0.0),
    }
}

/// Where the bump stands and how big it is, `k` of the way through its move.
///
/// At `k` of 1 every move leaves it exactly where [`bead`] puts it, so the
/// board at rest is the same board whichever move was chosen.
pub fn bead_place(at: Pos2, side: Side, radius: f32, k: f32, how: BeadMove) -> (Pos2, f32) {
    // No ceiling: a spring or an elastic is allowed to travel past its rest.
    let k = k.max(0.0);
    match how {
        BeadMove::Grow => (at, radius * k),
        BeadMove::Rise => (
            at + into(side) * radius * (1.0 - k),
            radius * (0.25 + 0.75 * k),
        ),
        // Back dips before it arrives; a pop has to overshoot after, so it springs.
        BeadMove::Pop => (at, radius * Ease::Spring { zeta: 0.45 }.eval(k)),
    }
}

/// How far a board has opened, how solid it is, and how far its bead has grown.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Growth {
    /// The card's box: 0 is the dot, 1 the whole board.
    pub open: f32,
    /// How solid the card is, `0..=1`: 1 arrives with no fade at all.
    pub fade: f32,
    /// The bead's radius, as a share of [`BEAD`].
    pub bead: f32,
}

impl Growth {
    /// Nothing moving any more: the board as it rests.
    pub const SETTLED: Self = Self {
        open: 1.0,
        fade: 1.0,
        bead: 1.0,
    };
}

/// How long the dot stands before the card starts to open.
fn hold(intro: IntroSpec) -> f32 {
    DOT_HOLD.min(intro.total_span(1) * 0.35)
}

/// When the card has finished opening, and the bead may start.
pub fn lands(intro: IntroSpec) -> f32 {
    hold(intro) + intro.total_span(1)
}

/// How far a closing board has unwound, the share of it left, and whether it
/// has gone: the entrance sampled backwards, or only its fade carried down.
fn leaving(exit: Exit, elapsed: f32, from: f32, span: f32) -> (f32, f32, bool) {
    match exit {
        Exit::Fade(fade) => {
            let p = (elapsed / fade.duration.max(f32::EPSILON)).clamp(0.0, 1.0);
            (from, 1.0 - fade.ease.eval(p), elapsed >= fade.duration)
        }
        Exit::Reverse(rev) => {
            let dur = rev.duration.unwrap_or(span);
            (rev.source_time(elapsed, from, span), 1.0, elapsed >= dur)
        }
        Exit::Instant => (from, 0.0, true),
    }
}

/// Whether the board drawn under `id` has finished leaving.
///
/// A board records this itself as it draws, so its caller never has to guess
/// at the exit's length, and an exit of no length reads as gone at once.
pub fn gone(ctx: &Context, id: Id) -> bool {
    ctx.data(|d| d.get_temp::<bool>(gone_key(id)).unwrap_or(true))
}

fn gone_key(id: Id) -> Id {
    id.with("gone")
}

/// How long a board takes to leave under the settings in force.
pub fn exit_span(ctx: &Context) -> f32 {
    let span = intro(ctx).total_span(1);
    match popup_tuning::exit(ctx, popup_tuning::Group::Callout, EXIT) {
        Exit::Fade(fade) => fade.duration,
        Exit::Reverse(rev) => rev.duration.unwrap_or(span),
        Exit::Instant => 0.0,
    }
}

/// The board's growth `elapsed` seconds into its entrance.
///
/// A dot first, standing alone for [`DOT_HOLD`] so the circle is seen at all,
/// then the card opens on the entrance's own curve, and only once it has
/// landed does the bead grow out of its edge.
pub fn growth(elapsed: f32, intro: IntroSpec, solid: f32, bead: Bead) -> Growth {
    let moved = (elapsed - hold(intro)).max(0.0);
    let (frame, _) = intro_frame(moved, 0, intro);
    // The bead has its own clock, which may start before the card lands.
    let started = elapsed - lands(intro) * bead.at.clamp(0.0, 1.5);
    let grown = (started / bead.time.max(0.01)).clamp(0.0, 1.0);
    let bead = bead.ease.eval(grown);
    // `solid` lifts the first frame off nothing, so the fade can be left out.
    let solid = solid.clamp(0.0, 1.0);
    Growth {
        open: frame.sweep.clamp(0.0, 1.0),
        fade: solid + (1.0 - solid) * frame.opacity.clamp(0.0, 1.0),
        bead,
    }
}

/// The side of `anchor` a `size` board fits on, inside `room`.
pub fn side(room: Rect, anchor: Rect, size: Vec2) -> Side {
    let room = room.shrink(MARGIN);
    let fit = |room: f32, need: f32| room >= need + GAP;
    let (below, above) = (room.bottom() - anchor.bottom(), anchor.top() - room.top());
    let (right, left) = (room.right() - anchor.right(), anchor.left() - room.left());
    if fit(below, size.y) {
        return Side::Below;
    }
    if fit(above, size.y) {
        return Side::Above;
    }
    if fit(right, size.x) {
        return Side::Right;
    }
    if fit(left, size.x) {
        return Side::Left;
    }
    // Nowhere holds it whole: the roomiest side, so most of it shows.
    let across = below.max(above);
    let down = right.max(left);
    match across >= down {
        true if below >= above => Side::Below,
        true => Side::Above,
        false if right >= left => Side::Right,
        false => Side::Left,
    }
}

/// Where a `size` board stands against `anchor`, kept inside `room`.
pub fn place(room: Rect, anchor: Rect, size: Vec2) -> (Side, Rect) {
    let side = side(room, anchor, size);
    let room = room.shrink(MARGIN);
    let across = anchor.center().x - size.x / 2.0;
    let down = anchor.center().y - size.y / 2.0;
    let keep = |at: f32, lo: f32, hi: f32| at.max(lo).min(hi.max(lo));
    let left = keep(across, room.left(), room.right() - size.x);
    let top = keep(down, room.top(), room.bottom() - size.y);
    let min = match side {
        Side::Below => pos2(left, anchor.bottom() + GAP),
        Side::Above => pos2(left, anchor.top() - GAP - size.y),
        Side::Right => pos2(anchor.right() + GAP, top),
        Side::Left => pos2(anchor.left() - GAP - size.x, top),
    };
    (side, Rect::from_min_size(min, size))
}

/// The bead's centre: on the board's edge that faces `anchor`.
///
/// The circle stands half in and half out of the board, so the board grows a
/// bump rather than sprouting a dot beside it; its slip along the edge follows
/// the trigger, kept clear of the corners so a board that had to slide along
/// the window still points home.
pub fn bead(board: Rect, anchor: Rect, side: Side, radius: f32) -> Pos2 {
    let slip = radius + RADIUS * 0.6;
    let mid = |from: f32, to: f32, at: f32| at.clamp(from + slip, (to - slip).max(from + slip));
    match side {
        Side::Below => {
            let x = mid(board.left(), board.right(), anchor.center().x);
            pos2(x, board.top())
        }
        Side::Above => {
            let x = mid(board.left(), board.right(), anchor.center().x);
            pos2(x, board.bottom())
        }
        Side::Right => {
            let y = mid(board.top(), board.bottom(), anchor.center().y);
            pos2(board.left(), y)
        }
        Side::Left => {
            let y = mid(board.top(), board.bottom(), anchor.center().y);
            pos2(board.right(), y)
        }
    }
}

/// Where the card's box opens from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Origin {
    /// Out of the card's own middle, both ways at once: the trigger is only
    /// pointed at once the bead grows.
    #[default]
    Middle,
    /// Out of the point the bead will stand on, at the edge facing the trigger.
    Trigger,
}

impl Origin {
    /// Both, in the order the Debug tab shows them.
    pub const ALL: [Self; 2] = [Self::Middle, Self::Trigger];

    /// The tab's name for this origin.
    pub fn label(self) -> &'static str {
        match self {
            Self::Middle => "Middle",
            Self::Trigger => "Trigger",
        }
    }
}

/// The board's box at `k`: a `dot`, opening out to the whole card from `origin`.
pub fn opening(full: Rect, at: Pos2, dot: f32, k: f32, origin: Origin) -> Rect {
    let k = k.clamp(0.0, 1.0);
    let size = vec2(dot, dot) + (full.size() - vec2(dot, dot)) * k;
    let centre = match origin {
        Origin::Middle => full.center(),
        Origin::Trigger => at + (full.center() - at) * k,
    };
    Rect::from_center_size(centre, size)
}

/// The opening box's corners: a `dot`'s circle, easing into the card's.
pub fn rounding(open: Rect, dot: f32, k: f32) -> u8 {
    let half = open.width().min(open.height()) / 2.0;
    let radius = dot / 2.0 + (RADIUS - dot / 2.0) * k.clamp(0.0, 1.0);
    radius.min(half).max(0.0).round() as u8
}

/// The board's own shape: the dot it opens from, its bead, and how it arrives.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sizes {
    pub dot: f32,
    pub bead: f32,
    /// Which end of the board its box opens out of.
    pub origin: Origin,
    /// How solid the board's first frame is: 1 arrives with no fade.
    pub solid: f32,
    /// The bead's own clock.
    pub clock: Bead,
}

impl Sizes {
    /// The shipped sizes, or a debug build's tuning of them.
    pub fn get(ctx: &Context) -> Self {
        Self {
            dot: popup_tuning::dot(ctx),
            bead: popup_tuning::bead(ctx),
            origin: popup_tuning::origin(ctx),
            solid: popup_tuning::solid(ctx),
            clock: popup_tuning::bead_clock(ctx),
        }
    }
}

/// A board that points at its trigger.
pub struct Callout {
    id: Id,
    anchor: Rect,
    room: Rect,
    size: Vec2,
    opened: f64,
    indicator: bool,
    always: bool,
    words: Option<(&'static str, &'static str)>,
    tier: Tier,
    close: Option<f64>,
}

impl Callout {
    /// A board pointing at `anchor`, kept inside `room`.
    pub fn new(id: impl Into<Id>, anchor: Rect, room: Rect) -> Self {
        Self {
            id: id.into(),
            anchor,
            room,
            size: vec2(280.0, 92.0),
            opened: 0.0,
            indicator: true,
            always: false,
            words: None,
            tier: Tier::Tooltip,
            close: None,
        }
    }

    pub fn size(mut self, size: Vec2) -> Self {
        self.size = size;
        self
    }

    /// When the board opened: the clock its entrance runs on.
    pub fn opened(mut self, at: f64) -> Self {
        self.opened = at;
        self
    }

    /// Whether it grows the bead that stands in for an arrow.
    pub fn indicator(mut self, on: bool) -> Self {
        self.indicator = on;
        self
    }

    /// A heading and a line to stand in the middle of the board.
    pub fn words(mut self, pair: (&'static str, &'static str)) -> Self {
        self.words = Some(pair);
        self
    }

    /// Whether it plays where the reader has asked for less motion: the
    /// settings' Play button, which exists to show the motion off.
    pub fn always(mut self, on: bool) -> Self {
        self.always = on;
        self
    }

    pub fn tier(mut self, tier: Tier) -> Self {
        self.tier = tier;
        self
    }

    /// When the board started leaving: it unwinds its entrance or fades, and
    /// the caller keeps drawing it until [`exit_span`] has passed.
    pub fn closing(mut self, at: f64) -> Self {
        self.close = Some(at);
        self
    }

    /// Draws it; `add` lays its words out at their resting size.
    pub fn show(self, ctx: &Context, add: impl FnOnce(&mut Ui)) -> Response {
        let (side, board) = place(self.room, self.anchor, self.size);
        let at = bead(board, self.anchor, side, Sizes::get(ctx).bead);
        self.draw(ctx, board, side, at, add)
    }

    /// Draws the board as `board`, opening from `at` on its `side`.
    fn draw(
        self,
        ctx: &Context,
        board: Rect,
        side: Side,
        at: Pos2,
        add: impl FnOnce(&mut Ui),
    ) -> Response {
        let now = ctx.input(|i| i.time);
        let sizes = Sizes::get(ctx);
        let moving = self.always || motion::enabled(ctx);
        let spec = intro(ctx);
        let entrance = (now - self.opened).max(0.0) as f32;
        let span = spec.total_span(1);
        let (sample, left, gone) = match (self.close, moving) {
            (Some(closed), true) => leaving(
                popup_tuning::exit(ctx, popup_tuning::Group::Callout, EXIT),
                (now - closed).max(0.0) as f32,
                // A board that stood a while has landed: its leave starts there.
                ((closed - self.opened).max(0.0) as f32).min(lands(spec)),
                span,
            ),
            // With motion off a board is simply gone, as it always arrived.
            (Some(_), false) => (entrance, 0.0, true),
            (None, _) => (entrance, 1.0, false),
        };
        if self.close.is_some() && !gone {
            ctx.request_repaint();
        }
        // The caller asks this rather than guessing at the exit's length.
        ctx.data_mut(|d| d.insert_temp(gone_key(self.id), gone));
        let grow = match moving {
            true => growth(sample, spec, sizes.solid, sizes.clock),
            false => Growth::SETTLED,
        };
        if grow != Growth::SETTLED {
            ctx.request_repaint();
        }
        let open = opening(board, at, sizes.dot, grow.open, sizes.origin);
        let card = Card {
            open,
            round: rounding(open, sizes.dot, grow.open),
            side,
            fade: grow.fade * left,
            bead: self
                .indicator
                .then(|| bead_place(at, side, sizes.bead, grow.bead, sizes.clock.how)),
        };
        let shown = z_order::area(ctx, self.tier, self.id)
            .fixed_pos(board.min)
            .constrain(false)
            .show(ctx, |ui| {
                ui.set_min_size(board.size());
                let reach = self.room.expand(GAP + BEAD + MARGIN);
                let mut painter = ui.painter().with_clip_rect(reach);
                paint(&mut painter, card);
                let inner = UiBuilder::new()
                    .max_rect(board.shrink(PAD))
                    .layout(Layout::top_down(Align::Min));
                // Words keep their place inside the card; the card reveals them.
                let clip = open.intersect(ui.clip_rect());
                let room = board.shrink(PAD);
                ui.scope_builder(inner, |ui| {
                    ui.set_clip_rect(clip);
                    if let Some(pair) = self.words {
                        words(ui, room, pair, card.fade);
                    }
                    add(ui);
                });
            });
        shown.response
    }
}

/// Plays the board once inside `tile`, from `trigger` at its left edge.
///
/// The Debug tab's Play button: nothing on screen needs to be hovered, so the
/// three phases can be watched on their own.
pub fn preview(ui: &mut Ui, id: Id, trigger: Rect, tile: Rect, elapsed: f64, indicator: bool) {
    let now = ui.ctx().input(|i| i.time);
    // The board stands under its trigger, as it does in the chooser.
    let size = vec2((tile.width() - 32.0).min(300.0), tile.height() * 0.58);
    Callout::new(id, trigger, tile)
        .size(size)
        .opened(now - elapsed)
        .indicator(indicator)
        .always(true)
        .words(("Callout", "Its words arrive with the card."))
        .show(ui.ctx(), |_| {});
}

/// One drawing of the board: where its box is and how far its bead has grown.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Card {
    open: Rect,
    round: u8,
    side: Side,
    fade: f32,
    bead: Option<(Pos2, f32)>,
}

/// The card's shadow and fill, and the bead standing on it.
///
/// No outline anywhere: the board and its bump are one piece of paper, so the
/// edge is where the fill stops, not a line drawn round it.
fn paint(painter: &mut Painter, card: Card) {
    let round = CornerRadius::same(card.round);
    let fade = card.fade.clamp(0.0, 1.0);
    let style = painter.ctx().global_style();
    let mut shadow = style.visuals.window_shadow;
    shadow.color = shadow.color.gamma_multiply(fade);
    // The fill every menu draws with, so a board sits in the same paper as one.
    let paper = style.visuals.window_fill;
    painter.add(shadow.as_shape(card.open, round));
    painter.rect_filled(card.open, round, paper.gamma_multiply(fade));
    if let Some((at, radius)) = card.bead.filter(|(_, r)| *r > 0.25) {
        // The half that stands off the board casts its shadow there, not on it.
        let reach = GAP + BEAD + MARGIN;
        let disc = Rect::from_center_size(at, vec2(radius, radius) * 2.0);
        let under = painter.with_clip_rect(offside(card.open, card.side, reach));
        under.add(shadow.as_shape(disc, CornerRadius::same(radius.round() as u8)));
        // One circle: the half inside the board is the same paper.
        painter.circle_filled(at, radius, paper.gamma_multiply(fade));
    }
}

/// The ground off the board's `side`, where its bump's shadow may fall.
fn offside(open: Rect, side: Side, reach: f32) -> Rect {
    match side {
        Side::Below => Rect::from_min_max(
            pos2(open.left() - reach, open.top() - reach),
            pos2(open.right() + reach, open.top()),
        ),
        Side::Above => Rect::from_min_max(
            pos2(open.left() - reach, open.bottom()),
            pos2(open.right() + reach, open.bottom() + reach),
        ),
        Side::Right => Rect::from_min_max(
            pos2(open.left() - reach, open.top() - reach),
            pos2(open.left(), open.bottom() + reach),
        ),
        Side::Left => Rect::from_min_max(
            pos2(open.right(), open.top() - reach),
            pos2(open.right() + reach, open.bottom() + reach),
        ),
    }
}

/// The board's entrance: a debug build's tuning, else the shipped one.
fn intro(ctx: &Context) -> IntroSpec {
    popup_tuning::intro(ctx, popup_tuning::Group::Callout, INTRO)
}

/// A heading and a line inside a board, centred in the room it is given.
///
/// Laid out and painted here, so the words keep their place while the card
/// opens over them; the block still answers to a screen reader.
pub fn words(ui: &mut Ui, room: Rect, (heading, body): (&str, &str), alpha: f32) {
    let t = Tokens::get(ui.ctx());
    let alpha = alpha.clamp(0.0, 1.0);
    let (ink, quiet) = (t.ink.gamma_multiply(alpha), t.muted.gamma_multiply(alpha));
    let width = room.width().max(40.0);
    let head_font = theme::medium(t.text);
    let line_font = FontId::proportional(t.text_small);
    let gap = 4.0;
    let (head, line) = {
        let painter = ui.painter();
        let head = (!heading.is_empty())
            .then(|| painter.layout(heading.to_owned(), head_font.clone(), ink, width));
        let line = painter.layout(body.to_owned(), line_font.clone(), quiet, width);
        (head, line)
    };
    let head_h = head.as_ref().map_or(0.0, |g| g.size().y + gap);
    let block = vec2(width, head_h + line.size().y);
    let top = room.top() + ((room.height() - block.y) / 2.0).max(0.0);
    let at = Rect::from_min_size(pos2(room.left(), top), block);
    let resp = ui.interact(at, ui.id().with("words"), Sense::hover());
    let spoken = match heading.is_empty() {
        true => body.to_owned(),
        false => format!("{heading}: {body}"),
    };
    let info = WidgetInfo::labeled(WidgetType::Label, true, spoken);
    resp.widget_info(|| info.clone());
    let painter = ui.painter();
    let mut y = at.top();
    if let Some(head) = head {
        let h = head.size().y;
        painter.galley(pos2(at.left(), y), head, ink);
        y += h + gap;
    }
    painter.galley(pos2(at.left(), y), line, quiet);
}

#[cfg(test)]
mod tests {
    use super::*;

    const WINDOW: Rect = Rect::from_min_max(pos2(0.0, 0.0), pos2(1000.0, 700.0));

    fn trigger(at: Pos2) -> Rect {
        Rect::from_center_size(at, vec2(200.0, 88.0))
    }

    #[test]
    fn a_board_fits_below_then_above_then_beside() {
        let size = vec2(300.0, 120.0);
        let mid = trigger(pos2(500.0, 300.0));
        assert_eq!(side(WINDOW, mid, size), Side::Below);
        let low = trigger(pos2(500.0, 640.0));
        assert_eq!(side(WINDOW, low, size), Side::Above);
        // Cramped above and below, room to the right.
        let squeeze = Rect::from_min_max(pos2(0.0, 0.0), pos2(1000.0, 130.0));
        let flat = trigger(pos2(200.0, 65.0));
        assert_eq!(side(squeeze, flat, size), Side::Right);
    }

    #[test]
    fn a_board_stands_off_its_trigger_and_inside_the_window() {
        let size = vec2(300.0, 120.0);
        let (on, rect) = place(WINDOW, trigger(pos2(500.0, 300.0)), size);
        assert_eq!(on, Side::Below);
        assert_eq!(rect.top(), 300.0 + 44.0 + GAP);
        assert_eq!(rect.center().x, 500.0);
        let (_, edge) = place(WINDOW, trigger(pos2(40.0, 300.0)), size);
        assert!(edge.left() >= WINDOW.left() + MARGIN, "kept off the edge");
    }

    #[test]
    fn the_bead_faces_the_trigger_and_keeps_off_the_corners() {
        let board = Rect::from_min_size(pos2(200.0, 400.0), vec2(300.0, 120.0));
        let under = trigger(pos2(350.0, 300.0));
        let at = bead(board, under, Side::Below, BEAD);
        assert_eq!(at.x, 350.0, "straight under the trigger");
        assert_eq!(at.y, board.top(), "standing on the edge, half out");
        // A trigger past the corner: the bead slips along, but not into it.
        let far = bead(board, trigger(pos2(600.0, 300.0)), Side::Below, BEAD);
        assert!(far.x < board.right() - BEAD, "clear of the corner");
        assert!(far.x > board.center().x, "still toward the trigger");
    }

    #[test]
    fn the_bumps_shadow_falls_off_the_board_and_only_there() {
        let board = Rect::from_min_size(pos2(200.0, 400.0), vec2(300.0, 120.0));
        let up = offside(board, Side::Below, 40.0);
        assert_eq!(up.bottom(), board.top());
        assert_eq!(up.center().x, board.center().x);
        assert!(up.top() < board.top());
        let left = offside(board, Side::Right, 40.0);
        assert_eq!(left.right(), board.left());
        assert!(left.left() < board.left() && left.top() < board.top());
        for side in Side::ALL {
            assert!(!offside(board, side, 40.0).intersects(board.shrink(1.0)));
        }
    }

    #[test]
    fn the_dot_opens_out_to_the_whole_card() {
        let board = Rect::from_min_size(pos2(200.0, 400.0), vec2(300.0, 120.0));
        let at = bead(board, trigger(pos2(500.0, 300.0)), Side::Below, BEAD);
        let dot = opening(board, at, DOT, 0.0, Origin::Trigger);
        assert_eq!(dot.size(), vec2(DOT, DOT));
        assert_eq!(dot.center(), at);
        assert_eq!(rounding(dot, DOT, 0.0), (DOT / 2.0) as u8, "a circle first");
        assert_eq!(opening(board, at, DOT, 1.0, Origin::Trigger), board);
        assert_eq!(rounding(board, DOT, 1.0), RADIUS as u8);
    }

    #[test]
    fn from_the_middle_the_box_grows_both_ways_at_once() {
        let board = Rect::from_min_size(pos2(200.0, 400.0), vec2(300.0, 120.0));
        let at = board.center();
        let dot = opening(board, at, DOT, 0.0, Origin::Middle);
        assert_eq!(dot.center(), board.center(), "a dot in the middle");
        let half = opening(board, at, DOT, 0.5, Origin::Middle);
        assert_eq!(half.center(), board.center(), "both ways together");
        assert_eq!(
            (board.left() - half.left()) - (half.right() - board.right()),
            0.0,
            "as much to the left as to the right"
        );
        assert!(half.top() > board.top() && half.bottom() < board.bottom());
        assert_eq!(opening(board, at, DOT, 1.0, Origin::Middle), board);
    }

    #[test]
    fn the_bead_grows_only_after_the_card_lands() {
        let intro = INTRO;
        assert_eq!(
            growth(0.0, intro, 0.0, Bead::default()).open,
            0.0,
            "a dot first"
        );
        assert_eq!(
            growth(DOT_HOLD - 0.01, intro, 0.0, Bead::default()).open,
            0.0,
            "it stands alone"
        );
        let span = lands(intro);
        let early = growth(span - 0.01, intro, 0.0, Bead::default());
        assert!(early.open < 1.0 && early.bead == 0.0, "still opening");
        let landed = growth(span, intro, 0.0, Bead::default());
        assert_eq!(landed.open, 1.0, "the card is whole");
        assert_eq!(landed.bead, 0.0, "and the bead has not begun");
        let done = growth(span + BEAD_TIME, intro, 0.0, Bead::default());
        assert_eq!(done, Growth::SETTLED, "then it grows in");
        assert!(lands(intro) > intro.total_span(1), "the hold comes first");
    }

    #[test]
    fn every_bead_move_ends_where_the_bead_stands() {
        let board = Rect::from_min_size(pos2(200.0, 400.0), vec2(300.0, 120.0));
        let at = bead(board, trigger(pos2(500.0, 300.0)), Side::Below, BEAD);
        for how in BeadMove::ALL {
            let (rest, radius) = bead_place(at, Side::Below, BEAD, 1.0, how);
            assert_eq!((rest, radius), (at, BEAD), "{how:?} at rest");
            let (_, start) = bead_place(at, Side::Below, BEAD, 0.0, how);
            assert!(start < BEAD, "{how:?} begins smaller than it ends");
        }
    }

    #[test]
    fn a_rising_bead_comes_out_of_the_edge_it_stands_on() {
        let board = Rect::from_min_size(pos2(200.0, 400.0), vec2(300.0, 120.0));
        let at = bead(board, trigger(pos2(500.0, 300.0)), Side::Below, BEAD);
        // Under a board, the bump stands on its top edge and rises upward.
        let (start, _) = bead_place(at, Side::Below, BEAD, 0.0, BeadMove::Rise);
        assert!(start.y > at.y, "it starts inside the board, below the edge");
        let (half, _) = bead_place(at, Side::Below, BEAD, 0.5, BeadMove::Rise);
        assert!(half.y < start.y && half.y > at.y, "on its way up");
        // Above one, the same move comes down out of the bottom edge.
        let under = bead(board, trigger(pos2(500.0, 600.0)), Side::Above, BEAD);
        let (start, _) = bead_place(under, Side::Above, BEAD, 0.0, BeadMove::Rise);
        assert!(start.y < under.y, "inside a board that stands above");
    }

    #[test]
    fn a_leaving_board_fades_or_unwinds_then_goes() {
        let span = INTRO.total_span(1);
        let fade = Exit::Fade(Fade {
            duration: 0.2,
            ease: Ease::Linear,
        });
        let (sample, left, gone) = leaving(fade, 0.1, span, span);
        assert_eq!(sample, span, "a fade holds the pose it reached");
        assert!((left - 0.5).abs() < 1e-3, "half gone: {left}");
        assert!(!gone);
        assert!(leaving(fade, 0.2, span, span).2, "then it is gone");
        let rev = Exit::Reverse(mareader_choreo::Reverse::new());
        let (sample, left, gone) = leaving(rev, 0.0, span, span);
        assert_eq!(sample, span, "a reverse starts where it stood");
        assert_eq!(left, 1.0, "whole; only the entrance is unwound");
        assert!(!gone);
        let (sample, _, gone) = leaving(rev, span, span, span);
        assert_eq!(sample, 0.0, "and ends at the entrance's start");
        assert!(gone);
        assert!(leaving(Exit::Instant, 0.0, span, span).2, "instant is gone");
    }

    #[test]
    fn the_bead_travels_on_its_own_curve() {
        let intro = INTRO;
        let span = lands(intro);
        let at = |ease| Bead {
            at: 1.0,
            time: BEAD_TIME,
            ease,
            ..Bead::default()
        };
        let quarter = span + BEAD_TIME * 0.25;
        let linear = growth(quarter, intro, 0.0, at(Ease::Linear)).bead;
        assert!((linear - 0.25).abs() < 1e-3, "a straight bead: {linear}");
        let smooth = growth(quarter, intro, 0.0, at(Ease::Smooth)).bead;
        assert!(smooth < linear, "the shipped curve leads in gently");
        let bouncy = Ease::Spring { zeta: 0.45 };
        let past: f32 = (0..=20)
            .map(|k| growth(span + BEAD_TIME * k as f32 / 20.0, intro, 0.0, at(bouncy)).bead)
            .fold(0.0, f32::max);
        assert!(past > 1.0, "and a spring may pass its rest: {past}");
    }

    #[test]
    fn a_popping_bead_overshoots_its_size_on_the_way() {
        let at = pos2(100.0, 100.0);
        let biggest = (1..=20)
            .map(|k| bead_place(at, Side::Below, BEAD, k as f32 / 20.0, BeadMove::Pop).1)
            .fold(0.0_f32, f32::max);
        assert!(biggest > BEAD, "it swells past its size: {biggest}");
        let (gone, _) = bead_place(at, Side::Below, BEAD, 0.0, BeadMove::Pop);
        assert_eq!(gone, at, "and it starts where it stands");
    }

    #[test]
    fn the_bead_may_start_before_the_card_lands() {
        let intro = INTRO;
        let span = lands(intro);
        let early = Bead {
            at: 0.5,
            time: BEAD_TIME,
            ..Bead::default()
        };
        assert_eq!(growth(0.0, intro, 0.0, early).bead, 0.0, "not at the dot");
        let mid = span * 0.5 + BEAD_TIME;
        assert!(
            growth(mid, intro, 0.0, early).bead > 0.9,
            "it grows while the card opens"
        );
        let late = Bead {
            at: 1.4,
            time: BEAD_TIME,
            ..Bead::default()
        };
        assert_eq!(growth(span, intro, 0.0, late).bead, 0.0, "and it can wait");
        let after = span * 1.4 + BEAD_TIME;
        assert!(growth(after, intro, 0.0, late).bead > 0.9, "then it grows");
    }

    #[test]
    fn the_fade_can_be_dialled_out_of_the_entrance() {
        let intro = INTRO;
        let middling = lands(intro) / 2.0;
        assert_eq!(
            growth(0.0, intro, 0.0, Bead::default()).fade,
            0.0,
            "out of nothing"
        );
        assert!(
            growth(middling, intro, 0.0, Bead::default()).fade < 1.0,
            "still coming"
        );
        assert_eq!(
            growth(0.0, intro, 1.0, Bead::default()).fade,
            1.0,
            "solid from the first"
        );
        let lifted = growth(middling, intro, 0.5, Bead::default()).fade;
        assert!(
            lifted > 0.5 && lifted < 1.0,
            "half-lifted stays halfway: {lifted}"
        );
    }
}
