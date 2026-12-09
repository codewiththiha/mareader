//! The ask-every-time chooser: two floating buttons, and a board on hover.
//!
//! The page menu's Study switch asks which mode when the settings say to, and
//! Proactive under *Cards from: Ask* asks who writes as well. Each choice is a
//! floating button that drifts like a satellite block; the pointer resting on
//! one opens a [`Callout`] board that says what it does.
//!
//! The page dims while the question stands, so the two choices are all there
//! is to look at, and a click anywhere off them lets the chooser go — there is
//! nothing to back out of or cancel.

use egui::{
    Align2, Color32, Context, CursorIcon, Id, Key, Rect, Response, Sense, Shadow, Stroke,
    StrokeKind, Ui, WidgetInfo, WidgetType, pos2, vec2,
};
use mareader_choreo::Reverse;
use mareader_engine::command::Command;
use mareader_engine::session::Session;
use mareader_engine::settings::Tab;
use mareader_engine::study_mode::{Action, writers};
use mareader_study::mode::{Mode, Source, check};
use mareader_workspace::PaneId;

use crate::shared::callout::{self, Callout};
use crate::shared::choreo::{self, DriftSpec, Frame, IntroSpec};
use crate::shared::motion;
use crate::theme::{self, Tokens};
use crate::ui_command::{Commands, Sent};
use crate::z_order::{self, Tier};

/// The buttons' labels, for screen readers and tests.
pub const PROACTIVE: &str = "Proactive";
pub const REACTIVE: &str = "Reactive";
pub const DICTIONARY: &str = "The dictionary";
pub const AI: &str = "The AI";
/// What a board says about each choice, once the pointer rests on it.
pub const PROACTIVE_DOES: &str =
    "The batch's words come first: recall each card, then the pages unlock.";
pub const REACTIVE_DOES: &str =
    "Read on. Words above your level are shaded, and a click asks you to recall one.";
pub const DICTIONARY_DOES: &str =
    "Your own packs write the meaning, class and examples, with no network.";
pub const AI_DOES: &str = "The model set up for study cards writes them, in your language.";
/// What a writer that is not set up turns into.
pub const GET_DICTIONARY: &str = "Get a dictionary…";
pub const SET_UP_AI: &str = "Set up AI…";

/// A choice's box: big enough to read as the question's answer.
const CHOICE: (f32, f32) = (216.0, 96.0);
/// Between the two choices, and under them.
const GAP: f32 = 18.0;
/// The board that says what a choice does.
const BOARD: (f32, f32) = (300.0, 108.0);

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
    let room = ctx.content_rect();
    let mut act = None;
    let id = Id::new("study-choose").with(pane);
    z_order::area(ctx, Tier::Modal, id)
        .fixed_pos(room.min)
        .constrain(false)
        .show(ctx, |ui| {
            ui.set_min_size(room.size());
            let (whole, _) = ui.allocate_exact_size(room.size(), Sense::hover());
            let leave = ui.interact(whole, ui.id().with("leave"), Sense::click());
            // The page recedes while the question stands: the two choices are
            // then all there is to look at, and the dim ground is what a click
            // on it goes to.
            veil(ui, room, clock, &t);
            let (asked, over) = match choosing {
                Choosing::Mode(_) => modes(ui, choosing, session, clock, &t),
                Choosing::Source(_) => sources(ui, choosing, session, clock, &t),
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
        for slot in 0..2 {
            d.remove::<Hover>(board_key(left, slot));
        }
    });
    kept
}

/// How far the page recedes: the same shade every modal lays down.
fn dim(t: &Tokens) -> Color32 {
    theme::dim(t)
}

/// Lays the dim ground under the choices, arriving with their own entrance.
fn veil(ui: &Ui, room: Rect, clock: Clock, t: &Tokens) {
    let drift = clock.frame(ui.ctx(), 0);
    let fade = drift.opacity.clamp(0.0, 1.0);
    ui.painter()
        .rect_filled(room, 0.0, dim(t).gamma_multiply(fade));
}

/// The mode's two buttons, both floating, and the board of the one hovered.
fn modes(
    ui: &mut Ui,
    choosing: Choosing,
    session: &Session,
    clock: Clock,
    t: &Tokens,
) -> (Option<Act>, bool) {
    let have = session.study_have(choosing.pane());
    let source = session.settings().study.mode.source;
    let boxes = pair(ui.ctx().content_rect());
    let (mut act, mut over) = (None, false);
    let mut lines = [("", ""), ("", "")];
    let mut spots = boxes;
    for (slot, mode) in [Mode::Proactive, Mode::Reactive].into_iter().enumerate() {
        let tried = check(mode, have);
        let ready = tried.is_ok();
        let (at, resp) = floating(ui, (slot, boxes[slot]), name(mode), clock, ready, t);
        spots[slot] = at;
        over |= resp.hovered();
        if resp.clicked() && ready {
            act = Some(match after_mode(mode, source) {
                Step::Ask => Act::Ask,
                Step::Start => Act::Start(mode, None),
            });
        }
        lines[slot] = match tried {
            Ok(()) => mode_words(mode),
            Err(why) => ("", why.reason()),
        };
    }
    board(ui, choosing, &spots, &lines, clock);
    (act, over)
}

/// Who writes, and a button that leads to its tab where one is not set up.
fn sources(
    ui: &mut Ui,
    choosing: Choosing,
    session: &Session,
    clock: Clock,
    t: &Tokens,
) -> (Option<Act>, bool) {
    let (ai, dict) = writers(session.settings(), session.dict());
    let boxes = pair(ui.ctx().content_rect());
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
    let mut spots = boxes;
    for (slot, (source, label, fix, ready, tab)) in slots.into_iter().enumerate() {
        let label = match ready {
            true => label,
            false => fix,
        };
        let (at, resp) = floating(ui, (slot, boxes[slot]), label, clock, ready, t);
        spots[slot] = at;
        over |= resp.hovered();
        if resp.clicked() {
            act = Some(match ready {
                true => Act::Start(Mode::Proactive, Some(source)),
                false => Act::Link(tab),
            });
        }
    }
    board(ui, choosing, &spots, &source_words((ai, dict)), clock);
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
) -> (Rect, Response) {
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
    (at, resp)
}

/// Opens the board of whichever choice the pointer rests on.
///
/// Each choice keeps its own board, so one can be on its way out while the
/// other opens: the pointer leaving a card is not the same event as the board
/// being told to go.
fn board(
    ui: &Ui,
    choosing: Choosing,
    boxes: &[Rect; 2],
    lines: &[(&'static str, &'static str)],
    clock: Clock,
) {
    let over = under_pointer(ui, boxes);
    for (slot, anchor) in boxes.iter().enumerate() {
        board_one(ui, choosing, slot, over == Some(slot), anchor, lines, clock);
    }
}

/// One choice's board: standing while its card is under the pointer, leaving
/// once it is not, and gone when it says so itself.
fn board_one(
    ui: &Ui,
    choosing: Choosing,
    slot: usize,
    over: bool,
    anchor: &Rect,
    lines: &[(&'static str, &'static str)],
    clock: Clock,
) {
    let key = board_key(choosing, slot);
    let kept = ui.ctx().data(|d| d.get_temp::<Hover>(key));
    let now = clock.now;
    let next = match (over, kept) {
        // Still on it: the board keeps the clock it opened on.
        (true, Some(h)) => Hover {
            opened: match h.closed {
                Some(_) => now,
                None => h.opened,
            },
            closed: None,
        },
        (true, None) => Hover {
            opened: now,
            closed: None,
        },
        // Left alone: it leaves where it stands rather than vanishing.
        (false, Some(h)) => Hover {
            closed: h.closed.or(Some(now)),
            ..h
        },
        (false, None) => return,
    };
    // The cards leaving take their boards with them.
    let next = match clock.leave {
        Some(_) => Hover {
            closed: next.closed.or(Some(now)),
            ..next
        },
        None => next,
    };
    let id = Id::new("study-choose-board").with((choosing.pane(), choosing.on_source(), slot));
    if next.closed.is_some() && callout::gone(ui.ctx(), id) {
        ui.ctx().data_mut(|d| d.remove::<Hover>(key));
        return;
    }
    ui.ctx().data_mut(|d| d.insert_temp(key, next));
    let Some(&(heading, body)) = lines.get(slot) else {
        return;
    };
    let room = ui.ctx().content_rect();
    let board = Callout::new(id, *anchor, room)
        .size(vec2(BOARD.0, BOARD.1))
        .opened(next.opened);
    let board = match next.closed {
        Some(closed) => board.closing(closed),
        None => board,
    };
    board.words((heading, body)).show(ui.ctx(), |_| {});
}

/// Which choice the pointer is over, if any.
fn under_pointer(ui: &Ui, boxes: &[Rect; 2]) -> Option<usize> {
    let at = ui.ctx().pointer_hover_pos()?;
    boxes.iter().position(|b| b.contains(at))
}

/// The board's words for a mode; the button already says its name.
fn mode_words(mode: Mode) -> (&'static str, &'static str) {
    match mode {
        Mode::Proactive => ("", PROACTIVE_DOES),
        Mode::Reactive => ("", REACTIVE_DOES),
    }
}

/// The board's words for each writer, and for the one that is missing.
fn source_words((ai, dict): (bool, bool)) -> [(&'static str, &'static str); 2] {
    const NO_DICTIONARY: (&str, &str) = (
        "No dictionary yet",
        "Open the Dictionary tab and add a pack.",
    );
    const NO_AI: (&str, &str) = ("No AI model yet", "Open the AI tab and pick a study model.");
    [
        match dict {
            true => ("", DICTIONARY_DOES),
            false => NO_DICTIONARY,
        },
        match ai {
            true => ("", AI_DOES),
            false => NO_AI,
        },
    ]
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

/// What one card's board is doing: standing, or on its way out.
#[derive(Clone, Copy, Debug)]
struct Hover {
    opened: f64,
    closed: Option<f64>,
}

fn board_key(choosing: Choosing, slot: usize) -> Id {
    Id::new((
        "study-choose-board-state",
        choosing.pane(),
        choosing.on_source(),
        slot,
    ))
}

/// How long the cards' leave takes: the longer of their own unwind and any
/// board still fading under them.
fn out_span(ctx: &Context) -> f32 {
    if !motion::enabled(ctx) {
        return 0.0;
    }
    IntroSpec::SATELLITE
        .total_span(1)
        .max(callout::exit_span(ctx))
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
    fn a_missing_writer_says_where_to_set_it_up() {
        let [dict, ai] = source_words((false, false));
        assert_eq!(dict.0, "No dictionary yet");
        assert_eq!(ai.0, "No AI model yet");
        // A writer that is there needs no heading: its button says its name.
        let [dict, ai] = source_words((true, true));
        assert_eq!((dict.0, ai.0), ("", ""), "no words twice over");
        assert!(dict.1.contains("packs") && ai.1.contains("model"));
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
