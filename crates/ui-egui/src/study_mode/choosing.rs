//! The ask-every-time chooser: which mode the page menu turns on, and who
//! writes the cards when the settings say to ask that too.
//!
//! Both steps are one centred card: the mode, then the source. A writer that
//! is not set up is a link to where it is set up, in its button's place.

use egui::{Button, Context, RichText, Ui, Vec2};
use mareader_engine::command::Command;
use mareader_engine::session::Session;
use mareader_engine::settings::Tab;
use mareader_engine::study_mode::{Action, writers};
use mareader_study::mode::{Mode, Source, check};
use mareader_workspace::PaneId;

use crate::icons::Icon;
use crate::modal::{self, Dialog};
use crate::theme::Tokens;
use crate::ui_command::{Commands, Sent};

/// The buttons' labels, for screen readers and tests.
pub const PROACTIVE: &str = "Proactive";
pub const REACTIVE: &str = "Reactive";
pub const DICTIONARY: &str = "The dictionary";
pub const AI: &str = "The AI";
pub const BACK: &str = "Back";
pub const CANCEL: &str = "Cancel";
/// What a writer that is not set up turns into.
pub const GET_DICTIONARY: &str = "Get a dictionary…";
pub const SET_UP_AI: &str = "Set up AI…";

const MODE_TITLE: &str = "How do you want to study?";
const MODE_HELP: &str = "Proactive studies the words before each batch; Reactive shades \
                         them as you read, and a click recalls one.";
const SOURCE_TITLE: &str = "Who writes these cards?";
const SOURCE_ONLY: &str = "Just this run: Cards from stays as it is.";
/// A choice's size: two fill the card, one leaves room beside it.
const CHOICE: Vec2 = Vec2 { x: 190.0, y: 34.0 };
const WIDTH: f32 = 420.0;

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
}

/// What the reader answered on one card.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Act {
    /// Start `mode`, its cards from `source` this run.
    Start(PaneId, Mode, Option<Source>),
    /// Proactive, and the settings ask who writes: the source's card.
    Ask(PaneId),
    /// Back to the mode's card.
    Back(PaneId),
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
    let mut act = None;
    let id = egui::Id::new("study-choose").with(pane);
    let shown = Dialog::new(id).show(ctx, |ui| {
        ui.set_width(WIDTH);
        ui.spacing_mut().item_spacing.y = 10.0;
        act = match choosing {
            Choosing::Mode(pane) => mode_step(ui, pane, session, &t),
            Choosing::Source(pane) => source_step(ui, pane, session, &t, out),
        };
    });
    match act {
        Some(Act::Start(pane, mode, source)) => {
            let action = Action::Toggle { pane, mode, source };
            out.push(Sent::Engine(Command::StudyMode(action)));
            None
        }
        Some(Act::Ask(pane)) => Some(Choosing::Source(pane)),
        Some(Act::Back(pane)) => Some(Choosing::Mode(pane)),
        Some(Act::Cancel) => None,
        None if shown.should_close() => None,
        None => Some(choosing),
    }
}

/// The mode's card: both choices, greyed out with the reason they can't run.
fn mode_step(ui: &mut Ui, pane: PaneId, session: &Session, t: &Tokens) -> Option<Act> {
    let have = session.study_have(pane);
    let source = session.settings().study.mode.source;
    let mark = Some((Icon::Levels, t.accent));
    modal::heading(ui, mark, MODE_TITLE, Some(MODE_HELP), t);
    let mut picked = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        for mode in [Mode::Proactive, Mode::Reactive] {
            let ready = check(mode, have);
            let hit = choice(ui, name(mode), ready.is_ok(), t);
            if hit.clicked() {
                picked = Some(mode);
            }
            if let Err(why) = ready {
                let _ = hit.on_disabled_hover_text(why.reason());
            }
        }
    });
    if let Some(mode) = picked {
        return Some(match after_mode(mode, source) {
            Step::Ask => Act::Ask(pane),
            Step::Start => Act::Start(pane, mode, None),
        });
    }
    let mut cancel = false;
    modal::buttons(ui, |ui| {
        cancel = modal::quiet(ui, CANCEL, t).clicked();
    });
    cancel.then_some(Act::Cancel)
}

/// The source's card: the dictionary, the AI, and a link for either that is
/// not set up.
fn source_step(
    ui: &mut Ui,
    pane: PaneId,
    session: &Session,
    t: &Tokens,
    out: &mut Commands,
) -> Option<Act> {
    let (ai, dict) = writers(session.settings(), session.dict());
    let help = Some(SOURCE_ONLY);
    let mark = Some((Icon::Dictionary, t.accent));
    modal::heading(ui, mark, SOURCE_TITLE, help, t);
    let (mut picked, mut opened) = (None, None);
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
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        for (source, label, fix, ready, tab) in slots {
            if !ready {
                opened = link(ui, fix, t).clicked().then_some(tab);
            } else if choice(ui, label, true, t).clicked() {
                picked = Some(source);
            }
        }
    });
    // A writer that is not set up leaves for the tab that sets it up.
    if let Some(tab) = opened {
        out.push(Sent::Engine(Command::OpenSettings(tab)));
        return Some(Act::Cancel);
    }
    if let Some(source) = picked {
        return Some(Act::Start(pane, Mode::Proactive, Some(source)));
    }
    let mut act = None;
    modal::buttons(ui, |ui| {
        if modal::quiet(ui, CANCEL, t).clicked() {
            act = Some(Act::Cancel);
        }
        if modal::quiet(ui, BACK, t).clicked() {
            act = Some(Act::Back(pane));
        }
    });
    act
}

/// A choice's button, greyed out when nobody could write from it.
fn choice(ui: &mut Ui, label: &str, ready: bool, t: &Tokens) -> egui::Response {
    ui.add_enabled_ui(ready, |ui| {
        let text = RichText::new(label).color(t.ink);
        let button = Button::new(text).fill(t.card).corner_radius(t.radius);
        ui.add(button.min_size(CHOICE))
    })
    .inner
}

/// A writer that is not set up, as the way to set it up.
fn link(ui: &mut Ui, label: &str, t: &Tokens) -> egui::Response {
    let text = RichText::new(label).color(t.accent);
    let button = Button::new(text)
        .fill(t.accent_soft)
        .corner_radius(t.radius)
        .min_size(CHOICE);
    ui.add(button)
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
}
