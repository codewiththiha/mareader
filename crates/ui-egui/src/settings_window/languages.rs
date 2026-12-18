//! The Languages tab: every job that asks for a language, each row the
//! setting its home tab draws, so a pick here and a pick there are one value.

use egui::{RichText, Ui};
use mareader_engine::command::Command;
use mareader_engine::dict::Service as DictService;
use mareader_engine::settings::Tab;
use mareader_settings::{DictionarySettings, Settings};

#[cfg(not(target_arch = "wasm32"))]
use super::divider;
use super::{group, row, section_help};
use crate::theme::Tokens;
use crate::ui_command::{Commands, Sent};

/// What both AI rows say while nothing is picked.
#[cfg(not(target_arch = "wasm32"))]
pub(super) const SAME: &str = "Same as Dictionary";
/// The card's own: whatever is downloaded or kept on this computer.
pub(super) const AUTOMATIC: &str = "Automatic";
/// The translation's own: the menus ask whenever a page is asked for.
#[cfg(not(target_arch = "wasm32"))]
const ASK: &str = "Ask each time";
/// What Explain's meaning row says, on AI and here.
#[cfg(not(target_arch = "wasm32"))]
pub(super) const MEANING_HINT: &str =
    "Explain's meanings, in the AI dictionary; synonyms stay in the word's own language";
/// What AI decks' row says, on Study mode and here.
#[cfg(not(target_arch = "wasm32"))]
pub(super) const CARDS_HINT: &str =
    "AI decks' meanings and feedback; synonyms and examples stay in English";
/// What the card's row says, on Dictionary and here.
pub(super) const CARD_HINT: &str = "Lookup cards, word lists and dictionary decks answer in it";

/// The tab: the AI's jobs, then the card's language.
pub fn tab(
    ui: &mut Ui,
    s: &mut Settings,
    dict: &DictService,
    #[cfg(not(target_arch = "wasm32"))] board: Option<&mareader_assist::Board>,
    out: &mut Commands,
) {
    let unset = "Unset, the AI rows follow the card's language; with none, English.";
    section_help(ui, "AI writes", &[("", unset)]);
    group(ui, |ui| {
        #[cfg(not(target_arch = "wasm32"))]
        ai_rows(ui, s, board, out);
        #[cfg(target_arch = "wasm32")]
        ai_rows(ui, s, out);
    });
    let offered = dict.languages();
    let why = "A language is offered once its pack is here, or the AI keeps a meaning in it.";
    section_help(ui, "Reading", &[("", why)]);
    group(ui, |ui| {
        card_language(ui, &mut s.dictionary, &offered, Some(Tab::Dictionary), out);
    });
}

/// Meaning in, Cards in and Translate into, each leaving for its home tab.
#[cfg(not(target_arch = "wasm32"))]
fn ai_rows(
    ui: &mut Ui,
    s: &mut Settings,
    board: Option<&mareader_assist::Board>,
    out: &mut Commands,
) {
    use mareader_settings::{PageTask, Provider, Skill, TaskId};
    let explained = on_apple(&s.ai, TaskId::Explain);
    let decked = on_apple(&s.ai, TaskId::StudyCards);
    let skill = Skill::Builtin(PageTask::Translate);
    let translating =
        s.ai.skill_model(skill)
            .is_some_and(|p| p.provider == Provider::Apple);
    let speaks = apple(board, explained);
    meaning(ui, &mut s.ai, &speaks, Some(Tab::Ai), out);
    divider(ui);
    let speaks = apple(board, decked);
    cards(ui, &mut s.ai, &speaks, Some(Tab::Study), out);
    divider(ui);
    let speaks = apple(board, translating);
    translate(ui, &mut s.ai, &speaks, out);
}

/// Whether a task's model is Apple's, which is the one that reports languages.
#[cfg(not(target_arch = "wasm32"))]
fn on_apple(ai: &mareader_settings::AiSettings, task: mareader_settings::TaskId) -> bool {
    use mareader_settings::Provider;
    ai.model(task)
        .is_some_and(|p| p.provider == Provider::Apple)
}

/// Worth asking Apple only when the task runs on it.
#[cfg(not(target_arch = "wasm32"))]
fn apple(board: Option<&mareader_assist::Board>, on: bool) -> impl Fn(&str) -> Option<bool> {
    let state = board.and_then(|b| b.apple.ready()).filter(|_| on);
    move |tag: &str| state.and_then(|s| s.speaks(tag))
}

/// A build with no AI names why the rows are not here.
#[cfg(target_arch = "wasm32")]
fn ai_rows(ui: &mut Ui, _s: &mut Settings, _out: &mut Commands) {
    super::note(ui, "AI answers need the desktop app.");
}

/// A row's control, then the tab its setting also shows on.
fn linked(
    ui: &mut Ui,
    label: &str,
    hint: &str,
    home: Option<Tab>,
    out: &mut Commands,
    control: impl FnOnce(&mut Ui),
) {
    row(ui, label, hint, |ui| {
        control(ui);
        if let Some(tab) = home {
            ui.add_space(10.0);
            let t = Tokens::get(ui.ctx());
            let text = RichText::new(format!("{} ›", tab.label())).color(t.accent);
            if ui.link(text).clicked() {
                out.push(Sent::Engine(Command::OpenSettings(tab)));
            }
        }
    });
}

/// Explain's language; the AI tab draws this row too.
#[cfg(not(target_arch = "wasm32"))]
pub(super) fn meaning(
    ui: &mut Ui,
    ai: &mut mareader_settings::AiSettings,
    speaks: &dyn Fn(&str) -> Option<bool>,
    home: Option<Tab>,
    out: &mut Commands,
) {
    let language = &mut ai.tasks.explain.language;
    linked(ui, "Meaning in", MEANING_HINT, home, out, |ui| {
        super::language_picker(ui, ("ai-meaning-language", SAME), language, speaks);
    });
}

/// AI decks' language; the Study mode tab draws this row too.
#[cfg(not(target_arch = "wasm32"))]
pub(super) fn cards(
    ui: &mut Ui,
    ai: &mut mareader_settings::AiSettings,
    speaks: &dyn Fn(&str) -> Option<bool>,
    home: Option<Tab>,
    out: &mut Commands,
) {
    let language = &mut ai.tasks.study.language;
    linked(ui, "Cards in", CARDS_HINT, home, out, |ui| {
        super::language_picker(ui, ("study-language", SAME), language, speaks);
    });
}

/// The card's language; the Dictionary tab draws this row too.
pub(super) fn card_language(
    ui: &mut Ui,
    s: &mut DictionarySettings,
    offered: &[String],
    home: Option<Tab>,
    out: &mut Commands,
) {
    let chosen: Option<&str> = s
        .default_lang
        .as_deref()
        .and_then(|l| offered.iter().map(String::as_str).find(|o| *o == l));
    let shown = chosen.map_or_else(|| AUTOMATIC.to_owned(), mareader_dict::language);
    linked(ui, "Default language", CARD_HINT, home, out, |ui| {
        ui.add_enabled_ui(!offered.is_empty(), |ui| {
            let mut selected = chosen.map(str::to_owned);
            let before = selected.clone();
            let mut items = vec![(None, AUTOMATIC.to_owned())];
            let names = offered
                .iter()
                .map(|tag| (Some(tag.clone()), mareader_dict::language(tag)));
            items.extend(names);
            let id = egui::Id::unique("dict-default-lang");
            crate::dropdown::select(ui, id, shown, 180.0, &mut selected, &items);
            if selected != before {
                s.default_lang = selected;
            }
        });
    });
}

/// What pages and selections are translated into, asked until it is set.
#[cfg(not(target_arch = "wasm32"))]
fn translate(
    ui: &mut Ui,
    ai: &mut mareader_settings::AiSettings,
    speaks: &dyn Fn(&str) -> Option<bool>,
    out: &mut Commands,
) {
    let hint = "Pages and selections are translated into it; the menus ask until set";
    let mut chosen = ai.tasks.translate.language.clone();
    linked(ui, "Translate into", hint, None, out, |ui| {
        super::language_picker(ui, ("translate-language", ASK), &mut chosen, speaks);
    });
    if chosen == ai.tasks.translate.language {
        return;
    }
    match chosen {
        Some(tag) => ai.tasks.translate.pick(&tag),
        None => ai.tasks.translate.language = None,
    }
}
