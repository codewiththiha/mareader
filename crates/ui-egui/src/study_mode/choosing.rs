//! The ask-every-time chooser: two floating buttons, nothing else.
//!
//! Each choice is only its name — no hint over it, so a click is how its words
//! are found — over the theme's paper; a click off them lets it go.

use egui::{
    Align2, Context, CursorIcon, Id, Key, Rect, Response, Sense, Shadow, Stroke, StrokeKind, Ui,
    WidgetInfo, pos2, vec2,
};
use mareader_choreo::Reverse;
use mareader_engine::command::Command;
use mareader_engine::session::Session;
use mareader_engine::settings::Tab;
use mareader_engine::study_mode::{Action, writers};
use mareader_study::mode::{Have, Missing, Mode, Source, check};
use mareader_workspace::PaneId;

use super::ground_tier;
use crate::shared::choreo::{self, DriftSpec, IntroSpec};
use crate::shared::engine;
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
/// The paper the pair keeps off its pane's edge before it asks wider.
const FIT: f32 = 12.0;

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
    area: Option<Rect>,
    out: &mut Commands,
) -> Option<Choosing> {
    let t = Tokens::get(ctx);
    let pane = choosing.pane();
    // Each card's life is the engine's: it floats, and it leaves when told.
    for slot in 0..2 {
        let drift = (DriftSpec::SATELLITE, seed(slot));
        engine::enter_floating(ctx, card(choosing, slot), IntroSpec::SATELLITE, slot, drift);
    }
    // The ground leaves on the first card's clock, so the two agree.
    let (ground, moving) = engine::frame(ctx, card(choosing, 0));
    engine::wake_moving(ctx, card(choosing, 0), moving);
    let fading = ground.opacity.clamp(0.0, 1.0);
    // The ground keeps to the panes; a click off them is caught anywhere.
    let whole = ctx.content_rect();
    let room = room_of(pane, panes, whole);
    let wide = area.unwrap_or(whole);
    let space = match fits(room) {
        true => band(pane, room, panes, wide),
        false => wide,
    };
    let ground = Id::unique(("study-choose-ground", pane));
    let tier = ground_tier(space == wide);
    z_order::keep_under(ctx, tier, ground);
    z_order::area(ctx, tier, ground)
        .fixed_pos(whole.min)
        .constrain(false)
        .show(ctx, |ui| veil(ui, space, fading));
    let mut act = None;
    let id = Id::unique("study-choose").with(pane);
    let scoped = crate::surface::tokens(ctx, crate::surface::SurfaceKind::ModalScroll, t);
    let t = &scoped;
    crate::surface::with(ctx, crate::surface::SurfaceKind::ModalScroll, || {
        z_order::area(ctx, Tier::Modal, id)
            .fixed_pos(whole.min)
            .constrain(false)
            .show(ctx, |ui| {
                crate::surface::root(ui);
                ui.set_min_size(whole.size());
                let (catch, _) = ui.allocate_exact_size(whole.size(), Sense::hover());
                let leave = ui.interact(catch, ui.scope_id().with("leave"), Sense::click());
                let (asked, over) = match choosing {
                    Choosing::Mode(_) => modes(ui, choosing, session, space, t),
                    Choosing::Source(_) => sources(ui, choosing, session, space, t),
                };
                act = asked;
                // A click anywhere else lets the chooser go.
                if act.is_none() && leave.clicked() && !over {
                    act = Some(Act::Cancel);
                }
            });
    });
    // On its way out a card answers to nothing.
    let leaving = cards_leaving(ctx, choosing);
    let mut act = match leaving {
        true => None,
        false => act,
    };
    if act.is_none() && !leaving && ctx.input(|i| i.key_pressed(Key::Escape)) {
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
    if cards_leaving(ctx, choosing) {
        if !cards_gone(ctx, choosing) {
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
        // Both cards leave together, each unwinding its own entrance.
        for slot in 0..2 {
            engine::leave_reversed(ctx, card(choosing, slot), Reverse::new());
        }
        ctx.request_repaint();
    }
    // A card that changed arrives on its own clock; the one it left forgets.
    if kept != Some(choosing) {
        forget(ctx, choosing, kept)
    } else {
        kept
    }
}

/// Drops the lives of the cards being left, and hands back `kept`.
fn forget(ctx: &Context, left: Choosing, kept: Option<Choosing>) -> Option<Choosing> {
    for slot in 0..2 {
        engine::forget(ctx, card(left, slot));
    }
    kept
}

/// Lays the paper ground under the choices, arriving with their entrance.
/// The ground is the theme's own paper, as the deck's cards are read on, so
/// the two choices stand out by being lit rather than by the page going dark.
fn veil(ui: &Ui, space: Rect, fade: f32) {
    wash::paint(ui, space, wash::DEEP * fade);
}

/// The room `pane` reads in, else the whole window when it is not drawn.
fn room_of(pane: PaneId, panes: &[(PaneId, Rect)], whole: Rect) -> Rect {
    panes
        .iter()
        .find(|(id, _)| *id == pane)
        .map_or(whole, |(_, room)| *room)
}

/// Whether the chooser takes the whole reading area, its pair not fitting.
pub fn over_all(
    choice: Choosing,
    panes: &[(PaneId, Rect)],
    area: Option<Rect>,
    whole: Rect,
) -> bool {
    let room = room_of(choice.pane(), panes, whole);
    !fits(room) && area.unwrap_or(whole) != room
}

/// The part of the reading ground a pane calls its own: out to the window's
/// edge where nothing stands between, else halfway to the pane beside it.
/// A pane's rect is drawn a gutter inside its cell, so a ground that stopped
/// at the rect fell short of the bar above it.
fn band(pane: PaneId, room: Rect, panes: &[(PaneId, Rect)], area: Rect) -> Rect {
    if panes.len() <= 1 {
        return area;
    }
    let (mut top, mut bottom) = (area.top(), area.bottom());
    let (mut left, mut right) = (area.left(), area.right());
    for &(id, other) in panes {
        if id == pane {
            continue;
        }
        let shares_y = other.bottom() > room.top() && other.top() < room.bottom();
        let shares_x = other.right() > room.left() && other.left() < room.right();
        if shares_y && other.right() <= room.left() {
            left = left.max((room.left() + other.right()) / 2.0);
        }
        if shares_y && other.left() >= room.right() {
            right = right.min((room.right() + other.left()) / 2.0);
        }
        if shares_x && other.bottom() <= room.top() {
            top = top.max((room.top() + other.bottom()) / 2.0);
        }
        if shares_x && other.top() >= room.bottom() {
            bottom = bottom.min((room.bottom() + other.top()) / 2.0);
        }
    }
    Rect::from_min_max(pos2(left, top), pos2(right, bottom))
}

/// Whether the pair, with `FIT` of paper round it, sits inside `room`.
fn fits(room: Rect) -> bool {
    let wide = across() + FIT * 2.0;
    room.width() >= wide && room.height() >= CHOICE.1 + FIT * 2.0
}

/// The pair's width: both boxes and the gap between them.
fn across() -> f32 {
    CHOICE.0 * 2.0 + GAP
}

/// The mode's two buttons, both floating, each only its own name.
fn modes(
    ui: &mut Ui,
    choosing: Choosing,
    session: &Session,
    space: Rect,
    t: &Tokens,
) -> (Option<Act>, bool) {
    let have = session.study_have(choosing.pane());
    let source = session.settings().study.mode.source;
    let boxes = pair(space);
    let (mut act, mut over) = (None, false);
    for (slot, mode) in [Mode::Proactive, Mode::Reactive].into_iter().enumerate() {
        let (label, live, asked) = choice(mode, source, have);
        let resp = floating(ui, choosing, (slot, boxes[slot]), label, live, t);
        over |= resp.hovered();
        if resp.clicked() && live {
            act = asked;
        }
    }
    (act, over)
}

/// What a mode's button says, whether it answers a press, and what that press
/// does. The mode's name comes first: a reader must see the modes there are
/// before what one of them lacks. Only a mode with one writer to its name,
/// that writer missing, takes the fix's words and its tab in its place.
fn choice(mode: Mode, source: Source, have: Have) -> (&'static str, bool, Option<Act>) {
    match check(mode, have) {
        Ok(()) => (name(mode), true, Some(start(mode, source))),
        // Nothing writes at all: with no writer named, the ask names both.
        Err(Missing::Cards) => match writer_need(source, have) {
            Some((fix, tab)) => (fix, true, Some(Act::Link(tab))),
            None => (name(mode), true, Some(Act::Ask)),
        },
        // Reactive is the AI's alone: a dictionary cannot judge.
        Err(Missing::Judge) => (SET_UP_AI, true, Some(Act::Link(Tab::Ai))),
        Err(Missing::Levels | Missing::English) => (name(mode), false, None),
    }
}

/// The writer a mode is pinned to, and the fix's words and tab, while it is
/// not there. None while the reader has not picked who writes: the ask has
/// both to offer, and one of them may be there already.
fn writer_need(source: Source, have: Have) -> Option<(&'static str, Tab)> {
    match source {
        Source::Dictionary if !have.dict => Some((GET_DICTIONARY, Tab::Dictionary)),
        Source::Ai if !have.ai => Some((SET_UP_AI, Tab::Ai)),
        _ => None,
    }
}

/// Starting `mode`, or asking who writes before it can start.
fn start(mode: Mode, source: Source) -> Act {
    match after_mode(mode, source) {
        Step::Ask => Act::Ask,
        Step::Start => Act::Start(mode, None),
    }
}

/// Who writes, and a button that leads to its tab where one is not set up.
fn sources(
    ui: &mut Ui,
    choosing: Choosing,
    session: &Session,
    space: Rect,
    t: &Tokens,
) -> (Option<Act>, bool) {
    let (ai, dict) = writers(session.settings(), session.dict());
    let boxes = pair(space);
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
        let (label, asked) = match ready {
            true => (label, Act::Start(Mode::Proactive, Some(source))),
            false => (fix, Act::Link(tab)),
        };
        let resp = floating(ui, choosing, (slot, boxes[slot]), label, true, t);
        over |= resp.hovered();
        if resp.clicked() {
            act = Some(asked);
        }
    }
    (act, over)
}

/// The two choices' boxes, side by side in the middle of `space`.
fn pair(space: Rect) -> [Rect; 2] {
    let size = vec2(CHOICE.0, CHOICE.1);
    let first = Rect::from_min_size(
        pos2(
            space.center().x - across() / 2.0,
            space.center().y - size.y / 2.0,
        ),
        size,
    );
    [first, first.translate(vec2(size.x + GAP, 0.0))]
}

/// One floating choice: its box, its words, and whether the pointer is on it.
fn floating(
    ui: &mut Ui,
    choosing: Choosing,
    (slot, rect): (usize, Rect),
    label: &str,
    ready: bool,
    t: &Tokens,
) -> Response {
    let id = card(choosing, slot);
    let (drift, moving) = engine::frame(ui.ctx(), id);
    engine::wake_moving(ui.ctx(), id, moving);
    let mut at = choreo::pose_rect(rect, drift);
    let resp = ui.interact(at, ui.scope_id().with(label), Sense::click());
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
    resp.widget_info(|| WidgetInfo::labeled(egui::Role::Button, ready, label));
    resp
}

/// One card's life in the engine: per pane, per question, per slot.
fn card(choosing: Choosing, slot: usize) -> Id {
    Id::unique(("study-choose", choosing.pane(), choosing.on_source(), slot))
}

/// Whether either card is on its way out.
fn cards_leaving(ctx: &Context, choosing: Choosing) -> bool {
    (0..2).any(|slot| engine::leaving(ctx, card(choosing, slot)))
}

/// Whether both cards' exits have been spent.
fn cards_gone(ctx: &Context, choosing: Choosing) -> bool {
    (0..2).all(|slot| engine::finished(ctx, card(choosing, slot)))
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

    fn have(ai: bool, dict: bool) -> Have {
        Have {
            cefr: true,
            english: true,
            ai,
            dict,
        }
    }

    #[test]
    fn a_mode_says_its_own_name_before_what_it_lacks() {
        let bare = have(false, false);
        let (label, live, asked) = choice(Mode::Proactive, Source::Ask, bare);
        assert_eq!((label, live), (PROACTIVE, true), "the mode comes first");
        assert_eq!(asked, Some(Act::Ask), "and the ask names both writers");
    }

    #[test]
    fn one_writer_is_named_where_the_mode_was_pinned_to_it() {
        let bare = have(false, false);
        assert_eq!(
            choice(Mode::Proactive, Source::Dictionary, bare),
            (GET_DICTIONARY, true, Some(Act::Link(Tab::Dictionary)))
        );
        assert_eq!(
            choice(Mode::Proactive, Source::Ai, bare),
            (SET_UP_AI, true, Some(Act::Link(Tab::Ai)))
        );
        assert_eq!(
            choice(Mode::Reactive, Source::Ask, bare),
            (SET_UP_AI, true, Some(Act::Link(Tab::Ai))),
            "Reactive is the AI's alone"
        );
    }

    #[test]
    fn a_mode_that_can_run_starts_or_asks_and_never_dies() {
        let all = have(true, true);
        let (label, live, asked) = choice(Mode::Reactive, Source::Ask, all);
        assert_eq!((label, live), (REACTIVE, true));
        assert_eq!(asked, Some(Act::Start(Mode::Reactive, None)));
        assert_eq!(choice(Mode::Proactive, Source::Ask, all).2, Some(Act::Ask));
        let auto = choice(Mode::Proactive, Source::Auto, all);
        assert_eq!(auto.2, Some(Act::Start(Mode::Proactive, None)));
    }

    #[test]
    fn a_book_that_cannot_be_studied_offers_nothing_to_press() {
        let french = Have {
            english: false,
            ..have(true, true)
        };
        assert_eq!(
            choice(Mode::Proactive, Source::Ask, french),
            (PROACTIVE, false, None),
            "no tab fixes a book's language"
        );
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
    fn a_pane_holds_the_pair_until_it_is_a_finger_short() {
        let wide = Rect::from_min_max(pos2(0.0, 0.0), pos2(1200.0, 800.0));
        assert!(fits(wide), "a whole pane holds the pair");
        let tight = Rect::from_min_max(pos2(6.0, 8.0), pos2(across() / 2.0, 792.0));
        assert!(!fits(tight), "two cards cannot sit in it");
        // Room for the pair and no paper over is still too tight for it.
        let snug = Rect::from_min_max(pos2(6.0, 8.0), pos2(across() + FIT, 792.0));
        assert!(!fits(snug), "no paper to spare");
    }

    #[test]
    fn a_cell_reaches_the_bar_and_stops_at_the_seam() {
        let area = Rect::from_min_max(pos2(0.0, 0.0), pos2(1200.0, 800.0));
        let left = Rect::from_min_max(pos2(6.0, 8.0), pos2(594.0, 792.0));
        let right = Rect::from_min_max(pos2(606.0, 8.0), pos2(1194.0, 792.0));
        let panes = [(PaneId(1), left), (PaneId(2), right)];
        let mine = band(PaneId(1), left, &panes, area);
        assert_eq!(mine, Rect::from_min_max(pos2(0.0, 0.0), pos2(600.0, 800.0)));
        assert_eq!(band(PaneId(2), right, &panes, area).left(), 600.0);
    }

    #[test]
    fn a_pane_on_the_diagonal_bounds_nothing() {
        let area = Rect::from_min_max(pos2(0.0, 0.0), pos2(1200.0, 800.0));
        let at = Rect::from_min_max(pos2(6.0, 408.0), pos2(594.0, 792.0));
        let over = Rect::from_min_max(pos2(606.0, 8.0), pos2(1194.0, 392.0));
        let panes = [(PaneId(1), at), (PaneId(2), over)];
        assert_eq!(band(PaneId(1), at, &panes, area), area, "no neighbour");
    }

    #[test]
    fn each_card_keeps_its_own_life() {
        let pane = PaneId(1);
        let mode = card(Choosing::Mode(pane), 0);
        let source = card(Choosing::Source(pane), 0);
        assert_ne!(mode, source, "the second question arrives on its own");
        assert_ne!(card(Choosing::Mode(pane), 0), card(Choosing::Mode(pane), 1));
        assert_ne!(
            card(Choosing::Mode(PaneId(1)), 0),
            card(Choosing::Mode(PaneId(2)), 0),
            "two panes never share a card"
        );
    }

    #[test]
    fn a_card_leaves_by_the_engine_and_answers_nothing_meanwhile() {
        let ctx = Context::default();
        let choosing = Choosing::Mode(PaneId(1));
        let first = card(choosing, 0);
        engine::enter_floating(&ctx, first, IntroSpec::SATELLITE, 0, (DriftSpec::STILL, 1));
        assert!(!engine::leaving(&ctx, first), "it is here");
        engine::leave_reversed(&ctx, first, mareader_choreo::Reverse::new());
        assert!(engine::leaving(&ctx, first), "it is on its way out");
        assert!(!cards_gone(&ctx, choosing), "the second card has not gone");
    }

    #[test]
    fn the_chooser_takes_every_pane_only_when_its_pair_cannot_fit() {
        let whole = Rect::from_min_max(pos2(0.0, 0.0), pos2(800.0, 400.0));
        let narrow = Rect::from_min_max(pos2(0.0, 0.0), pos2(200.0, 400.0));
        let roomy = Rect::from_min_max(pos2(0.0, 0.0), pos2(600.0, 400.0));
        let beside = Rect::from_min_max(pos2(600.0, 0.0), pos2(800.0, 400.0));
        let choice = Choosing::Mode(PaneId(1));
        let split = [(PaneId(1), narrow), (PaneId(2), beside)];
        assert!(over_all(choice, &split, Some(whole), whole), "cramped");
        let split = [(PaneId(1), roomy), (PaneId(2), beside)];
        assert!(!over_all(choice, &split, Some(whole), whole), "roomy");
        let alone = [(PaneId(1), whole)];
        assert!(!over_all(choice, &alone, Some(whole), whole), "alone");
    }
}
