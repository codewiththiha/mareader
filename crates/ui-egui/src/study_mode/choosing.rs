//! The ask-every-time chooser: two floating buttons, and a board on hover.
//!
//! The page menu's Study switch asks which mode when the settings say to, and
//! Proactive under *Cards from: Ask* asks who writes as well. Each choice is a
//! floating button that drifts like a satellite block; the pointer resting on
//! one opens a [`Callout`] board that says what it does.

use egui::{
    Align2, Context, CursorIcon, Id, Key, Rect, Response, Sense, Shadow, Stroke, StrokeKind, Ui,
    WidgetInfo, WidgetType, pos2, vec2,
};
use mareader_engine::command::Command;
use mareader_engine::session::Session;
use mareader_engine::settings::Tab;
use mareader_engine::study_mode::{Action, writers};
use mareader_study::mode::{Mode, Source, check};
use mareader_workspace::PaneId;

use crate::shared::callout::{self, Callout};
use crate::shared::choreo::{self, DriftSpec, IntroSpec};
use crate::theme::{self, Tokens};
use crate::ui_command::{Commands, Sent};
use crate::z_order::{self, Tier};

/// The buttons' labels, for screen readers and tests.
pub const PROACTIVE: &str = "Proactive";
pub const REACTIVE: &str = "Reactive";
pub const DICTIONARY: &str = "The dictionary";
pub const AI: &str = "The AI";
pub const BACK: &str = "Back";
pub const CANCEL: &str = "Cancel";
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
/// The pills that back out or let the chooser go.
const PILL: (f32, f32) = (88.0, 30.0);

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
    /// Back to the modes.
    Back,
    /// A writer that is not set up: leave for the tab that sets it up.
    Link(Tab),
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
        opened: since(ctx, keys(choosing).0, now),
        hover: hovered_at(ctx, hover_key(choosing)),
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
    if act.is_none() && ctx.input(|i| i.key_pressed(Key::Escape)) {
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
    let kept = match act {
        None => return Some(choosing),
        Some(Act::Start(mode, source)) => {
            let action = Action::Toggle { pane, mode, source };
            out.push(Sent::Engine(Command::StudyMode(action)));
            None
        }
        Some(Act::Link(tab)) => {
            out.push(Sent::Engine(Command::OpenSettings(tab)));
            None
        }
        Some(Act::Ask) => Some(Choosing::Source(pane)),
        Some(Act::Back) => Some(Choosing::Mode(pane)),
        Some(Act::Cancel) => None,
    };
    // A card that changed arrives on its own clock; the one it left forgets.
    if kept != Some(choosing) {
        forget(ctx, choosing, kept)
    } else {
        kept
    }
}

/// Clears the clocks of the card being left, and hands back `kept`.
fn forget(ctx: &Context, left: Choosing, kept: Option<Choosing>) -> Option<Choosing> {
    let (open, hover) = keys(left);
    ctx.data_mut(|d| {
        let _ = d.remove::<f64>(open);
        let _ = d.remove::<(usize, f64)>(hover);
    });
    kept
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
    for (slot, mode) in [Mode::Proactive, Mode::Reactive].into_iter().enumerate() {
        let tried = check(mode, have);
        let ready = tried.is_ok();
        let (_, resp) = floating(ui, (slot, boxes[slot]), name(mode), clock, ready, t);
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
    board(ui, choosing, &boxes, &lines, clock);
    act = act.or_else(|| under(ui, &boxes, t, false));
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
    for (slot, (source, label, fix, ready, tab)) in slots.into_iter().enumerate() {
        let label = match ready {
            true => label,
            false => fix,
        };
        let (_, resp) = floating(ui, (slot, boxes[slot]), label, clock, ready, t);
        over |= resp.hovered();
        if resp.clicked() {
            act = Some(match ready {
                true => Act::Start(Mode::Proactive, Some(source)),
                false => Act::Link(tab),
            });
        }
    }
    board(ui, choosing, &boxes, &source_words((ai, dict)), clock);
    act = act.or_else(|| under(ui, &boxes, t, true));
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
    let spec = (IntroSpec::SATELLITE, DriftSpec::SATELLITE);
    let drift = choreo::satellite_frame(ui.ctx(), clock.opened, (slot, seed(slot)), spec, true);
    let at = choreo::pose_rect(rect, drift);
    let resp = ui.interact(at, ui.id().with(label), Sense::click());
    let live = ready && resp.hovered();
    let fill = match live {
        true => t.hover,
        false => t.card,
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

/// The pills under the choices: back out, or let the chooser go.
fn under(ui: &mut Ui, boxes: &[Rect; 2], t: &Tokens, with_back: bool) -> Option<Act> {
    let size = vec2(PILL.0, PILL.1);
    let y = boxes[0].bottom() + GAP + 16.0;
    let cancel = Rect::from_min_size(pos2(boxes[1].right() - size.x, y), size);
    let back = cancel.translate(vec2(-size.x - 10.0, 0.0));
    let mut act = None;
    let mut pills = vec![(cancel, CANCEL, Act::Cancel)];
    if with_back {
        pills.push((back, BACK, Act::Back));
    }
    for (rect, label, then) in pills {
        let resp = ui.interact(rect, ui.id().with(label), Sense::click());
        let live = resp.hovered();
        let fill = match live {
            true => t.hover,
            false => t.card,
        };
        let edge = match live {
            true => Stroke::new(1.0, t.accent),
            false => Stroke::new(1.0, t.line),
        };
        let ink = match live {
            true => t.accent,
            false => t.muted,
        };
        let shade = Shadow {
            offset: [0, 2],
            blur: 8,
            spread: 0,
            color: t.shadow.gamma_multiply(0.5),
        };
        let painter = ui.painter();
        painter.add(shade.as_shape(rect, t.radius));
        painter.rect(rect, t.radius, fill, edge, StrokeKind::Inside);
        let font = theme::medium(t.text_small);
        painter.text(rect.center(), Align2::CENTER_CENTER, label, font, ink);
        if resp.clicked() {
            act = Some(then);
        }
        resp.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, label));
    }
    act
}

/// Opens the board of whichever choice the pointer rests on.
fn board(
    ui: &Ui,
    choosing: Choosing,
    boxes: &[Rect; 2],
    lines: &[(&'static str, &'static str)],
    clock: Clock,
) {
    let key = hover_key(choosing);
    let Some(slot) = under_pointer(ui, boxes) else {
        // Left alone: the next hover starts its board over.
        let _ = ui.ctx().data_mut(|d| d.remove::<(usize, f64)>(key));
        return;
    };
    let opened = match clock.hover {
        Some((was, at)) if was == slot => at,
        _ => clock.now,
    };
    ui.ctx().data_mut(|d| d.insert_temp(key, (slot, opened)));
    let Some(&(heading, body)) = lines.get(slot) else {
        return;
    };
    let room = ui.ctx().content_rect();
    let id = Id::new("study-choose-board").with((choosing.pane(), choosing.on_source()));
    Callout::new(id, boxes[slot], room)
        .size(vec2(BOARD.0, BOARD.1))
        .opened(opened)
        .show(ui.ctx(), |ui| callout::words(ui, (heading, body)));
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

/// When the chooser's buttons arrived and when the hovered one's board opened.
#[derive(Clone, Copy, Debug)]
struct Clock {
    opened: f64,
    hover: Option<(usize, f64)>,
    now: f64,
}

/// The two clocks of one card: its entrance, and its hovered board's.
fn keys(choosing: Choosing) -> (Id, Id) {
    (
        Id::new(("study-choose-opened", choosing.pane(), choosing.on_source())),
        hover_key(choosing),
    )
}

fn hover_key(choosing: Choosing) -> Id {
    Id::new(("study-choose-hover", choosing.pane(), choosing.on_source()))
}

/// The frame this card first appeared, kept across frames.
fn since(ctx: &Context, key: Id, now: f64) -> f64 {
    ctx.data_mut(|d| *d.get_temp_mut_or_insert_with(key, || now))
}

/// The hovered slot and when its board opened, kept across frames.
fn hovered_at(ctx: &Context, key: Id) -> Option<(usize, f64)> {
    ctx.data(|d| d.get_temp::<(usize, f64)>(key))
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
    fn the_two_cards_keep_their_own_clocks() {
        let pane = PaneId(1);
        let (mode, _) = keys(Choosing::Mode(pane));
        let (source, _) = keys(Choosing::Source(pane));
        assert_ne!(mode, source, "each card arrives on its own");
    }
}
