//! The page menu's Study section: study mode on or off, its mode, its batch.
//!
//! The app copies each pane's study state into a [`Look`] every frame,
//! before the page menu draws; the menu draws the section from it.

use egui::{Align, Layout, RichText, Ui};
use mareader_engine::command::Command;
use mareader_engine::session::Session;
use mareader_engine::settings::Tab;
use mareader_engine::study_mode::{Action, writers};
use mareader_study::mode::{Have, MAX_PAGES, Missing, Mode, Unit, check};
use mareader_workspace::PaneId;

use crate::icons::Icon;
use crate::shared;
use crate::theme::Tokens;
use crate::ui_command::{Commands, Sent, UiCommand};

/// Why the AI tasks are off while a pane studies, in their heading.
pub const KEEPS: &str = "Off while studying";

/// The row that opens the Study mode settings tab.
pub const SETTINGS: &str = "Study settings…";

/// Study mode as the page menu shows it, for every pane.
#[derive(Clone, Debug, Default)]
pub struct Look {
    /// The mode the switch turns on.
    pub mode: Mode,
    /// The settings ask which mode each time, instead of turning `mode` on.
    pub ask: bool,
    pub unit: Unit,
    pub pages: u8,
    /// Each pane's running mode, if any, and what it has.
    pub panes: Vec<(PaneId, Option<Mode>, Have)>,
    /// The settings have a Study tab: an AI or a dictionary could write.
    pub tab: bool,
}

impl Look {
    pub fn of(session: &Session, panes: &[PaneId]) -> Self {
        let settings = &session.settings().study.mode;
        let running = |pane| session.study_mode().run(pane).map(|r| r.mode);
        let pane = |&pane: &PaneId| (pane, running(pane), session.study_have(pane));
        let (ai, dict) = writers(session.settings(), session.dict());
        Self {
            mode: settings.mode,
            ask: settings.ask_mode,
            unit: settings.unit,
            pages: settings.pages,
            panes: panes.iter().map(pane).collect(),
            tab: ai || dict,
        }
    }
}

/// What the Study section did this frame.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Section {
    /// The pane studies.
    pub running: bool,
    /// Study mode starts or restarts, or asks which: the menu makes way.
    pub started: bool,
}

/// The Study section of `pane`'s page menu.
///
/// A pane missing from `look` gets no section.
pub fn show(ui: &mut Ui, look: &Look, pane: PaneId, out: &mut Commands) -> Section {
    let Some(&(_, running, have)) = look.panes.iter().find(|(p, ..)| *p == pane) else {
        return Section::default();
    };
    let mut started = false;
    shared::menu_section(ui, Some(Icon::Levels), "Study");
    // Asking answers for the mode, so the switch waits on neither.
    let missing = check(look.mode, have).err().filter(|_| !look.ask);
    let mut on = running.is_some();
    let can = on || missing.is_none();
    let switch = ui.add_enabled_ui(can, |ui| {
        shared::menu_switch(ui, Icon::Levels, "Study mode", &mut on)
    });
    let switch = match missing.filter(|_| running.is_none()) {
        Some(why) => switch.inner.on_disabled_hover_text(why.reason()),
        None => switch.inner,
    };
    if switch.changed() {
        started = on;
        // Asking keeps the mode for the chooser, which starts it.
        if on && look.ask {
            out.push(Sent::Ui(UiCommand::StudyChoose(pane)));
        } else {
            let action = match on {
                true => Action::Toggle {
                    pane,
                    mode: look.mode,
                    source: None,
                },
                false => Action::Off(pane),
            };
            out.push(Sent::Engine(Command::StudyMode(action)));
        }
    }
    if let (None, Some(missing)) = (running, missing) {
        unavailable(ui, missing, out);
    }
    // Its mode and batch only matter while it runs.
    if let Some(was) = running {
        let mut mode = was;
        let modes = [Mode::Proactive, Mode::Reactive];
        shared::segments(ui, &mut mode, &modes, 2, |m| (None, name(m)));
        if mode != was {
            started = true;
            set(out, "study.mode.mode", &mode);
            let action = Action::Toggle {
                pane,
                mode,
                source: None,
            };
            out.push(Sent::Engine(Command::StudyMode(action)));
        }
        if mode == Mode::Proactive && look.unit == Unit::Pages {
            batch(ui, look.pages, out);
        }
    }
    if look.tab && shared::menu_row(ui, Icon::Settings, SETTINGS, None, false).clicked() {
        out.push(Sent::Engine(Command::OpenSettings(Tab::Study)));
    }
    shared::menu_rule(ui);
    Section {
        running: running.is_some(),
        started,
    }
}

/// The way to what the switch needs; why it is off shows on hover.
fn unavailable(ui: &mut Ui, missing: Missing, out: &mut Commands) {
    let Some(fix) = missing.fix() else {
        return;
    };
    if shared::menu_row(ui, Icon::Settings, fix, None, false).clicked() {
        let tab = match missing {
            Missing::Levels => Tab::Vocabulary,
            Missing::English | Missing::Cards | Missing::Judge => Tab::Ai,
        };
        out.push(Sent::Engine(Command::OpenSettings(tab)));
    }
}

/// Pages per batch, as a stepper.
fn batch(ui: &mut Ui, pages: u8, out: &mut Commands) {
    let t = Tokens::get(ui.ctx());
    let most = MAX_PAGES as f32;
    ui.horizontal(|ui| {
        ui.add_space(ui.spacing().button_padding.x);
        let label = RichText::new("Batch · pages").size(t.text_small);
        ui.label(label.color(t.muted));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let mut n = f32::from(pages);
            let show = |v: f32| format!("{v:.0}");
            shared::stepper(ui, &mut n, 1.0..=most, 1.0, show, "pages per batch");
            let n = n.round().clamp(1.0, most) as u8;
            if n != pages {
                set(out, "study.mode.pages", &n);
            }
        });
    });
}

/// Saves one study mode setting.
fn set(out: &mut Commands, path: &str, value: &impl serde::Serialize) {
    let Ok(value) = serde_json::to_string(value) else {
        return;
    };
    let path = path.to_owned();
    out.push(Sent::Engine(Command::SetField { path, value }));
}

fn name(mode: Mode) -> &'static str {
    match mode {
        Mode::Proactive => "Proactive",
        Mode::Reactive => "Reactive",
    }
}
