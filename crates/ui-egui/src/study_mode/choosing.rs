//! The ask-every-time chooser: two floating buttons, nothing else.
//!
//! Each choice is only its name — no hint over it, so a click is how its words
//! are found — over the theme's paper; a click off them lets it go.

use egui::{
    Align2, Context, CursorIcon, Id, Key, Rect, Response, Sense, Shadow, Stroke, StrokeKind, Ui,
    WidgetInfo, WidgetType, pos2, vec2,
};
use mareader_choreo::Reverse;
use mareader_engine::command::Command;
use mareader_engine::session::Session;
use mareader_engine::settings::Tab;
use mareader_engine::study_mode::{Action, writers};
use mareader_study::mode::{Mode, Source, check};
use mareader_workspace::PaneId;

use crate::shared::choreo::{self, DriftSpec, Frame, IntroSpec};
use crate::shared::motion;
use crate::shared::wash;
use crate::theme::{self, Tokens};
use crate::ui_command::{Commands, Sent};
use crate::z_order::{self, Tier};

/// The buttons' labels, for screen readers and tests.
pub const PROACTIVE: &str = "Proactive";
pub const REACTIVE: &str = "Reactive";
pub const DICTIONARY: &str = "The dictionary";
pub const AI: &str = "The AI";
/// What a writer that is not set up turns into.
pub const GET_DICTIONARY: &str = "Get a dictionary…";
pub const SET_UP_AI: &str = "Set up AI…";

/// A choice's box: big enough to read as the question's answer.
const CHOICE: (f32, f32) = (216.0, 96.0);
/// Between the two choices.
const GAP: f32 = 18.0;

/// How far the chooser has come.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choosing {
    /// Which mode: the page menu's switch asked.
    Mode(PaneId),
    /// Who writes: Proactive was picked and the settings say Ask.
    Source(PaneId),
}

impl Choosing {
    /// The pane the answer studies.
    pub fn pane(self) -> PaneId {
        match self {
            Self::Mode(pane) | Self::Source(pane) => pane,
        }
    }

    /// Whether the chooser is on its second card: who writes.
    fn on_source(self) -> bool {
        matches!(self, Self::Source(_))
    }
}

/// What the reader answered this frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Act {
    /// Start `mode`, its cards from `source` this run.
    Start(Mode, Option<Source>),
    /// Proactive, and the settings ask who writes: ask that too.
    Ask,
    /// A writer that is not set up: leave for the tab that sets it up.
    Link(Tab),
    /// Off the choices: the chooser goes.
    Cancel,
}

/// What picking `mode` does: ask who writes, or start the run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Ask,
    Start,
}

/// The next step after `mode` is picked, given the saved `source`.
///
/// Only Proactive has cards to source: Reactive asks the AI per word.
pub fn after_mode(mode: Mode, source: Source) -> Step {
    match (mode, source) {
        (Mode::Proactive, Source::Ask) => Step::Ask,
        _ => Step::Start,
    }
}

/// Shows `choosing`; the card it moves to, or none once answered or let go.
pub fn show(
    ctx: &Context,
    choosing: Choosing,
    session: &Session,
    panes: &[(PaneId, Rect)],
    out: &mut Commands,
) -> Option<Choosing> {
    let t = Tokens::get(ctx);
    let pane = choosing.pane();
    let now = ctx.input(|i| i.time);
    let clock = Clock {
        opened: since(ctx, open_key(choosing), now),
        leave: leaving_at(ctx, choosing),
        now,
    };
    // The wash stops at the pane; a click off the choices is caught anywhere.
    let whole = ctx.content_rect();
    let room = room_of(pane, panes, whole);
    let mut act = None;
    let id = Id::new("study-choose").with(pane);
    z_order::area(ctx, Tier::Modal, id)
        .fixed_pos(whole.min)
        .constrain(false)
        .show(ctx, |ui| {
            ui.set_min_size(whole.size());
            let (catch, _) = ui.allocate_exact_size(whole.size(), Sense::hover());
            let leave = ui.interact(catch, ui.id().with("leave"), Sense::click());
            veil(ui, room, clock);
            let (asked, over) = match choosing {
                Choosing::Mode(_) => modes(ui, choosing, session, room, clock, &t),
                Choosing::Source(_) => sources(ui, session, room, clock, &t),
            };
            act = asked;
            // A click anywhere else lets the chooser go.
            if act.is_none() && leave.clicked() && !over {
                act = Some(Act::Cancel);
            }
        });
    // On its way out a card answers to nothing.
    let mut act = match clock.leave {
        Some(_) => None,
        None => act,
    };
    if act.is_none() && clock.leave.is_none() && ctx.input(|i| i.key_pressed(Key::Escape)) {
        act = Some(Act::Cancel);
    }
    answer(ctx, choosing, act, out)
}

/// Answers what was picked, or keeps asking; none once the chooser is done.
fn answer(
    ctx: &Context,
    choosing: Choosing,
    act: Option<Act>,
    out: &mut Commands,
) -> Option<Choosing> {
    let pane = choosing.pane();
    // A card on its way out keeps drawing until its exit has played through.
    if let Some(closed) = leaving_at(ctx, choosing) {
        let elapsed = ctx.input(|i| i.time) - closed;
        if elapsed < f64::from(out_span(ctx)) {
            ctx.request_repaint();
            return Some(choosing);
        }
        return forget(ctx, choosing, None);
    }
    let (kept, leave) = match act {
        None => return Some(choosing),
        Some(Act::Start(mode, source)) => {
            let action = Action::Toggle { pane, mode, source };
            out.push(Sent::Engine(Command::StudyMode(action)));
            (Some(choosing), true)
        }
        Some(Act::Link(tab)) => {
            out.push(Sent::Engine(Command::OpenSettings(tab)));
            (Some(choosing), true)
        }
        Some(Act::Ask) => (Some(Choosing::Source(pane)), false),
        Some(Act::Cancel) => (Some(choosing), true),
    };
    if leave {
        let now = ctx.input(|i| i.time);
        ctx.data_mut(|d| d.insert_temp(leave_key(choosing), now));
        ctx.request_repaint();
    }
    // A card that changed arrives on its own clock; the one it left forgets.
    if kept != Some(choosing) {
        forget(ctx, choosing, kept)
    } else {
        kept
    }
}

/// Clears the clocks of the card being left, and hands back `kept`.
fn forget(ctx: &Context, left: Choosing, kept: Option<Choosing>) -> Option<Choosing> {
    let open = open_key(left);
    let leave = leave_key(left);
    ctx.data_mut(|d| {
        d.remove::<f64>(open);
        d.remove::<f64>(leave);
    });
    kept
}

/// Lays the paper ground under the choices, arriving with their entrance.
/// The ground is the theme's own paper, as the deck's cards are read on, so
/// the two choices stand out by being lit rather than by the page going dark.
/// It covers `room` — the pane's — so nothing else of the window is washed.
fn veil(ui: &Ui, room: Rect, clock: Clock) {
    let drift = clock.frame(ui.ctx(), 0);
    let fade = drift.opacity.clamp(0.0, 1.0);
    wash::paint(ui, room, wash::DEEP * fade);
}

/// The room `pane` reads in, else the whole window when it is not drawn.
fn room_of(pane: PaneId, panes: &[(PaneId, Rect)], whole: Rect) -> Rect {
    panes
        .iter()
        .find(|(id, _)| *id == pane)
        .map_or(whole, |(_, room)| *room)
}

/// The mode's two buttons, both floating, each only its own name.
fn modes(
    ui: &mut Ui,
    choosing: Choosing,
    session: &Session,
    room: Rect,
    clock: Clock,
    t: &Tokens,
) -> (Option<Act>, bool) {
    let have = session.study_have(choosing.pane());
    let source = session.settings().study.mode.source;
    let boxes = pair(room);
    let (mut act, mut over) = (None, false);
    for (slot, mode) in [Mode::Proactive, Mode::Reactive].into_iter().enumerate() {
        let ready = check(mode, have).is_ok();
        let resp = floating(ui, (slot, boxes[slot]), name(mode), clock, ready, t);
        over |= resp.hovered();
        if resp.clicked() && ready {
            act = Some(match after_mode(mode, source) {
                Step::Ask => Act::Ask,
                Step::Start => Act::Start(mode, None),
            });
        }
    }
    (act, over)
}

/// Who writes, and a button that leads to its tab where one is not set up.
fn sources(
    ui: &mut Ui,
    session: &Session,
    room: Rect,
    clock: Clock,
    t: &Tokens,
) -> (Option<Act>, bool) {
    let (ai, dict) = writers(session.settings(), session.dict());
    let boxes = pair(room);
    let slots = [
        (
            Source::Dictionary,
            DICTIONARY,
            GET_DICTIONARY,
            dict,
            Tab::Dictionary,
        ),
        (Source::Ai, AI, SET_UP_AI, ai, Tab::Ai),
    ];
    let (mut act, mut over) = (None, false);
    for (slot, (source, label, fix, ready, tab)) in slots.into_iter().enumerate() {
        let label = match ready {
            true => label,
            false => fix,
        };
        let resp = floating(ui, (slot, boxes[slot]), label, clock, ready, t);
        over |= resp.hovered();
        if resp.clicked() {
            act = Some(match ready {
                true => Act::Start(Mode::Proactive, Some(source)),
                false => Act::Link(tab),
            });
        }
    }
    (act, over)
}

/// The two choices' boxes, side by side in the middle of `room`.
fn pair(room: Rect) -> [Rect; 2] {
    let size = vec2(CHOICE.0, CHOICE.1);
    let across = size.x * 2.0 + GAP;
    let first = Rect::from_min_size(
        pos2(
            room.center().x - across / 2.0,
            room.center().y - size.y / 2.0,
        ),
        size,
    );
    [first, first.translate(vec2(size.x + GAP, 0.0))]
}

/// One floating choice: its box, its words, and whether the pointer is on it.
fn floating(
    ui: &mut Ui,
    (slot, rect): (usize, Rect),
    label: &str,
    clock: Clock,
    ready: bool,
    t: &Tokens,
) -> Response {
    let drift = clock.frame(ui.ctx(), slot);
    let mut at = choreo::pose_rect(rect, drift);
    let resp = ui.interact(at, ui.id().with(label), Sense::click());
    // A press answers where the finger already is: the card gives under it.
    let down = ready && resp.is_pointer_button_down_on();
    if down {
        at = at.shrink2(vec2(at.width() * 0.02, at.height() * 0.03));
        ui.ctx().request_repaint();
    }
    let live = ready && (resp.hovered() || down);
    let fill = match (down, live) {
        (true, _) => t.pressed,
        (false, true) => t.hover,
        (false, false) => t.card,
    };
    let edge = match (ready, live) {
        (true, true) => Stroke::new(1.5, t.accent),
        (true, false) => Stroke::new(1.0, t.line),
        (false, _) => Stroke::new(1.0, t.line.gamma_multiply(0.7)),
    };
    let ink = match ready {
        true => t.ink,
        false => t.muted,
    };
    let round = t.radius_lg;
    let alpha = drift.opacity.clamp(0.0, 1.0);
    let shade = Shadow {
        offset: [0, 5],
        blur: 18,
        spread: 0,
        color: t.shadow.gamma_multiply(0.62 * alpha),
    };
    let painter = ui.painter();
    painter.add(shade.as_shape(at, round));
    let edge = Stroke::new(edge.width, edge.color.gamma_multiply(alpha));
    painter.rect(
        at,
        round,
        fill.gamma_multiply(alpha),
        edge,
        StrokeKind::Inside,
    );
    let font = theme::semibold(t.text + 2.0);
    painter.text(
        at.center(),
        Align2::CENTER_CENTER,
        label,
        font,
        ink.gamma_multiply(alpha),
    );
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    resp.widget_info(|| WidgetInfo::labeled(WidgetType::Button, ready, label));
    resp
}

/// When the chooser's buttons arrived, and when they began to leave.
#[derive(Clone, Copy, Debug)]
struct Clock {
    opened: f64,
    /// When the cards started leaving; none while they stand.
    leave: Option<f64>,
    now: f64,
}

impl Clock {
    /// The frame `slot`'s card stands in: its entrance forward while it is
    /// there, the same entrance sampled backward once it is leaving.
    fn frame(self, ctx: &Context, slot: usize) -> Frame {
        let spec = (IntroSpec::SATELLITE, DriftSpec::SATELLITE);
        let at = self.now - f64::from(self.shown());
        choreo::satellite_frame(ctx, at, (slot, seed(slot)), spec, true)
    }

    /// How far into its entrance the card is, unwound while it leaves.
    ///
    /// Held to the entrance's span: past it the card has landed, and a leave
    /// has to start from there rather than from however long it stood.
    fn shown(self) -> f32 {
        let span = IntroSpec::SATELLITE.total_span(1);
        let since = ((self.now - self.opened).max(0.0) as f32).min(span);
        let Some(closed) = self.leave else {
            return since;
        };
        let left = (self.now - closed).max(0.0) as f32;
        Reverse::new().source_time(left, since, span)
    }
}

/// How long the cards' leave takes: their own entrance, unwound.
fn out_span(ctx: &Context) -> f32 {
    if !motion::enabled(ctx) {
        return 0.0;
    }
    IntroSpec::SATELLITE.total_span(1)
}

/// When the chooser's cards began to leave, kept across frames.
fn leaving_at(ctx: &Context, choosing: Choosing) -> Option<f64> {
    ctx.data(|d| d.get_temp::<f64>(leave_key(choosing)))
}

fn leave_key(choosing: Choosing) -> Id {
    Id::new(("study-choose-leave", choosing.pane(), choosing.on_source()))
}

/// One card's own clock: when it arrived.
fn open_key(choosing: Choosing) -> Id {
    Id::new(("study-choose-opened", choosing.pane(), choosing.on_source()))
}

/// The frame this card first appeared, kept across frames.
fn since(ctx: &Context, key: Id, now: f64) -> f64 {
    ctx.data_mut(|d| *d.get_temp_mut_or_insert_with(key, || now))
}

/// A per-slot seed, so the two buttons never drift in step.
fn seed(slot: usize) -> u32 {
    0x51d3 + slot as u32 * 0x1f
}

fn name(mode: Mode) -> &'static str {
    match mode {
        Mode::Proactive => PROACTIVE,
        Mode::Reactive => REACTIVE,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asking_who_writes_is_proactive_only() {
        let ask = Source::Ask;
        assert_eq!(after_mode(Mode::Proactive, ask), Step::Ask);
        assert_eq!(after_mode(Mode::Reactive, ask), Step::Start);
        assert_eq!(after_mode(Mode::Proactive, Source::Auto), Step::Start);
        assert_eq!(after_mode(Mode::Proactive, Source::Dictionary), Step::Start);
    }

    #[test]
    fn the_two_choices_stand_side_by_side_in_the_middle() {
        let room = Rect::from_min_max(pos2(0.0, 0.0), pos2(1000.0, 700.0));
        let [left, right] = pair(room);
        assert_eq!(left.center().y, right.center().y);
        assert_eq!(right.left() - left.right(), GAP);
        let middle = (left.left() + right.right()) / 2.0;
        assert!((middle - room.center().x).abs() < 0.01);
        assert!((left.center().y - room.center().y).abs() < 0.01);
    }

    #[test]
    fn the_question_keeps_to_the_room_of_its_pane() {
        let whole = Rect::from_min_max(pos2(0.0, 0.0), pos2(1200.0, 800.0));
        let pane = Rect::from_min_max(pos2(280.0, 40.0), pos2(1200.0, 800.0));
        let panes = [(PaneId(1), pane), (PaneId(2), whole)];
        assert_eq!(room_of(PaneId(1), &panes, whole), pane, "its own room");
        assert_eq!(room_of(PaneId(2), &panes, whole), whole, "another pane");
        assert_eq!(
            room_of(PaneId(9), &panes, whole),
            whole,
            "a pane not drawn, the whole window"
        );
    }

    #[test]
    fn a_leaving_card_unwinds_from_where_it_stood() {
        let span = IntroSpec::SATELLITE.total_span(1);
        let stood = Clock {
            opened: 100.0,
            leave: None,
            now: 101.0,
        };
        assert_eq!(stood.shown(), span, "landed long ago; held at its span");
        let half = Clock {
            leave: Some(101.0),
            now: 101.0 + f64::from(span) / 2.0,
            ..stood
        };
        let out = half.shown();
        assert!(
            (out - span / 2.0).abs() < 1e-4,
            "half unwound, not stuck at the top: {out}"
        );
        let gone = Clock {
            now: 101.0 + f64::from(span) * 2.0,
            ..half
        };
        assert_eq!(gone.shown(), 0.0, "back at the entrance's start");
    }

    #[test]
    fn the_two_cards_keep_their_own_clocks() {
        let pane = PaneId(1);
        let mode = open_key(Choosing::Mode(pane));
        let source = open_key(Choosing::Source(pane));
        assert_ne!(mode, source, "each card arrives on its own");
    }
}
