//! Study mode in the frame: each studying pane's veil or deck, and the page
//! menu's Study section.

use super::*;
use crate::study_mode::{Pane, menu::Look, recall};
use egui::Context;
#[cfg(not(target_arch = "wasm32"))]
use mareader_assist::SampleCards;
use mareader_engine::activity::Key;
use mareader_engine::command::Command;
use mareader_engine::sounds::Heard;
use mareader_engine::study_mode::{Action, Ask, Recalling};
use mareader_settings::{Notation, Provider, TaskId};
use mareader_study::mode::{Mode, Phase, Practice};
use std::ops::Range;

impl MareaderApp {
    /// After the panes are drawn: veils and decks, and the menu's look.
    pub(super) fn show_study_mode(&mut self, ctx: &Context, out: &mut Commands) {
        let panes = self.tree().panes();
        self.ui.page_ai.study = Look::of(&self.session, &panes);
        let now = ctx.input(|i| i.time);
        let sounds = self.card_sounds(now);
        let heard = Heard {
            saying: self.session.read_aloud().saying(),
            sounds: &sounds,
        };
        let state = self.session.study_mode();
        let studying: Vec<PaneId> = panes.into_iter().filter(|&p| state.on(p)).collect();
        self.ui.study_mode.begin(&studying);
        let active = self.active();
        let lock = self.session.settings().study.mode.lock;
        let marks = self.ui.study_mode.marks(&self.session, active);
        self.ui.thumbs.set_study(marks);
        let docs = self.ui.documents.as_view(self.session.documents());
        for &(id, rect) in &self.ui.pane_rects {
            let (Some(run), Some(reading)) = (state.run(id), docs.reading(id)) else {
                continue;
            };
            let pane = Pane {
                id,
                rect,
                run,
                sheets: docs.sheets(id),
                mode: reading.mode,
                active: id == active,
                lock,
                now,
                current: reading.current,
                dict: self.session.study_have(id).dict,
                bar: !self.ui.chromeless && self.ui.page_bars.get(&id).is_some_and(|b| b.shown()),
                heard,
            };
            self.ui.study_mode.show(ctx, &pane, out);
            // A word in sight says so, its field open or parked: a verdict
            // the reader can read there is no news for the corner.
            let word_at = |recalling: &Recalling| {
                let word = [(recalling.word.page, recalling.word.chars.clone())];
                docs.spans_rect(id, &word)
            };
            for recalling in state.recalls(id) {
                let page = recalling.word.page;
                let at = recalling.word.chars.start;
                if let Some(spot) = word_at(recalling) {
                    let judge = Key::Judge { pane: id, page, at };
                    crate::activity::seen::watch(ctx, judge, (rect, spot));
                }
            }
            if let Some(recalling) = state.recalling(id)
                && let Some(at) = word_at(recalling)
            {
                let draft = &mut self.ui.study_mode.recall;
                recall::show(ctx, recalling, (at, rect), draft, out);
            }
        }
        self.recall_park_shot(out);
        self.recall_shot(out);
    }

    /// Shots: closes the field once the answer is out, so the word works alone.
    fn recall_park_shot(&mut self, out: &mut Commands) {
        if !self.ui.study_mode.park_shot {
            return;
        }
        let pane = self.active();
        let state = self.session.study_mode();
        let Some(recalling) = state.recalling(pane) else {
            return;
        };
        if recalling.recall.phase == Phase::Input {
            return;
        }
        self.ui.study_mode.park_shot = false;
        let ask = Ask::Close { secs: 0.0 };
        out.push(Sent::Engine(Command::StudyMode(Action::Recall {
            pane,
            ask,
        })));
    }

    /// A click on a shaded word: a recall in Reactive mode, else Explain.
    pub(super) fn shaded(&mut self, pane: PaneId, page: usize, chars: Range<usize>, at: Rect) {
        if self.session.study_mode().reactive(pane) {
            // A click asks for the keyboard however often the word opens.
            self.ui.study_mode.recall.refocus();
            let ask = Ask::Open { page, chars };
            self.queue(Sent::Engine(Command::StudyMode(Action::Recall {
                pane,
                ask,
            })));
        } else {
            self.explain_shaded(pane, page, chars, at);
        }
    }

    /// Shots: opens the recall asked for once the focused pane recalls.
    fn recall_shot(&mut self, out: &mut Commands) {
        let pane = self.active();
        let state = self.session.study_mode();
        if !state.reactive(pane) || state.recalling(pane).is_some() {
            return;
        }
        let Some(shot) = self.ui.study_mode.recall_shot.take() else {
            return;
        };
        let (needle, answer) = match shot.split_once(':') {
            Some((needle, answer)) => (needle, Some(answer)),
            None => (shot.as_str(), None),
        };
        let Some((page, chars)) = self.documents().find_word(pane, needle) else {
            self.ui.study_mode.recall_shot = Some(shot);
            return;
        };
        let open = Ask::Open { page, chars };
        out.push(Sent::Engine(Command::StudyMode(Action::Recall {
            pane,
            ask: open,
        })));
        if let Some(answer) = answer {
            let ask = Ask::Answer(answer.to_owned());
            out.push(Sent::Engine(Command::StudyMode(Action::Recall {
                pane,
                ask,
            })));
        }
    }
}

/// Shot/test keys for study mode, gate navigation, deck state, and recall.
///
/// Options configure mode/focus, card reveal/drag/scroll, scripted writers,
/// and a recall word with an optional answer.
pub(super) fn own_key(app: &mut MareaderApp, key: &str, value: &str) -> Option<Result<(), String>> {
    if key == "study_cards" {
        return Some(practice(app, value));
    }
    if key == "study_judge" {
        return Some(judge(app, value));
    }
    if key == "study_ai" {
        return Some(study_ai(app, value));
    }
    if key == "study_notation" {
        return Some(notation(app, value));
    }
    if key == "recall" {
        app.ui.study_mode.recall_shot = Some(value.to_owned());
        return Some(Ok(()));
    }
    if key == "recall_park" {
        app.ui.study_mode.park_shot = value.trim() == "1";
        return Some(Ok(()));
    }
    if key == "study_focus" {
        let nth = value.parse::<usize>().ok().and_then(|n| n.checked_sub(1));
        let pane = nth.and_then(|i| app.tree().panes().get(i).copied());
        app.ui.study_mode.shot_pane = pane;
        let hint = "study_focus: a pane number";
        return Some(pane.map(drop).ok_or_else(|| hint.into()));
    }
    let pane = app.ui.study_mode.shot_pane.unwrap_or_else(|| app.active());
    let action = match (key, value) {
        ("study_mode", "ask") => {
            app.ui.study_mode.choose(pane);
            return Some(Ok(()));
        }
        ("study_mode", "ask_source") => {
            app.ui.study_mode.choose_source(pane);
            return Some(Ok(()));
        }
        ("study_mode", "proactive") | ("study_mode", "reactive") => {
            let proactive = value == "proactive";
            let mode = if proactive {
                Mode::Proactive
            } else {
                Mode::Reactive
            };
            Action::Toggle {
                pane,
                mode,
                source: None,
            }
        }
        ("study_mode", "off") => Action::Off(pane),
        ("study_gate", "on") => Action::NextBatch(pane),
        ("study_deck", "reveal") => {
            app.ui.study_mode.reveal_shot = true;
            return Some(Ok(()));
        }
        ("study_deck", held) if held.starts_with("drag:") => {
            let Ok(dx) = held.trim_start_matches("drag:").parse() else {
                return Some(Err("study_deck: drag:points".into()));
            };
            app.ui.study_mode.drag_shot = Some(dx);
            return Some(Ok(()));
        }
        ("study_deck", held) if held.starts_with("scroll:") => {
            let Ok(y) = held.trim_start_matches("scroll:").parse() else {
                return Some(Err("study_deck: scroll:points".into()));
            };
            app.ui.study_mode.scroll_shot = Some(y);
            return Some(Ok(()));
        }
        ("study_mode", _) => return Some(Err("study_mode: proactive, reactive or off".into())),
        ("study_gate", _) => return Some(Err("study_gate: on".into())),
        ("study_deck", _) => return Some(Err("study_deck: reveal, drag:dx or scroll:dy".into())),
        _ => return None,
    };
    app.queue(Sent::Engine(Command::StudyMode(action)));
    Some(Ok(()))
}

/// How a card writes its sound, for shots: `ipa`, `easy` or `raw`.
fn notation(app: &mut MareaderApp, value: &str) -> Result<(), String> {
    let notation = match value {
        "ipa" => Notation::Ipa,
        "easy" => Notation::Easy,
        "raw" => Notation::Raw,
        _ => return Err("study_notation: ipa, easy or raw".into()),
    };
    let mut settings = app.session.settings().clone();
    settings.study.pronunciation.notation = notation;
    app.set_settings(settings);
    Ok(())
}

/// The Mac's own model for the cards and the judge, as `study_ai=apple`.
///
/// A shot then shows the real request in the queue, not a scripted answer.
fn study_ai(app: &mut MareaderApp, value: &str) -> Result<(), String> {
    if value != "apple" {
        return Err("study_ai: apple".into());
    }
    let mut settings = app.session.settings().clone();
    let found = settings
        .ai
        .presets
        .iter()
        .find(|p| p.provider == Provider::Apple)
        .map(|p| p.id);
    let id = found.unwrap_or_else(|| settings.ai.add_preset(Provider::Apple, ""));
    for task in [TaskId::StudyCards, TaskId::StudyJudge] {
        settings.ai.tasks.choose(task, Some(id));
    }
    app.set_settings(settings);
    Ok(())
}

/// A scripted judge for the recalls, leaving the card writer as it is.
fn judge(app: &mut MareaderApp, value: &str) -> Result<(), String> {
    let hint = "study_judge: ready, bare, slow, silent, failing or keyless";
    let practice = Practice::parse(value).ok_or(hint)?;
    app.session.study_set_judge(Arc::new(practice));
    Ok(())
}

/// A scripted writer for the cards, with a model chosen so the AI writes them.
fn practice(app: &mut MareaderApp, value: &str) -> Result<(), String> {
    let hint = "study_cards: ready, bare, ai, slow, silent, failing or keyless";
    let practice = match value {
        "ai" => Practice::Ready,
        _ => Practice::parse(value).ok_or(hint)?,
    };
    match value {
        // A browser has no assist crate; there `ai` writes as `ready` does.
        #[cfg(not(target_arch = "wasm32"))]
        "ai" => app.session.study_set_cards(Arc::new(SampleCards)),
        _ => app.session.study_set_cards(Arc::new(practice)),
    }
    app.session.study_set_judge(Arc::new(practice));
    let ai = &app.session.settings().ai;
    if ai.model(TaskId::StudyCards).is_none() {
        let mut settings = app.session.settings().clone();
        let id = settings.ai.add_preset(Provider::Ollama, "practice");
        for task in [TaskId::StudyCards, TaskId::StudyJudge] {
            settings.ai.tasks.choose(task, Some(id));
        }
        app.set_settings(settings);
    }
    Ok(())
}
