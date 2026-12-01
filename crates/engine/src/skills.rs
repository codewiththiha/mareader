//! AI skills for page or selection asks, their jobs and saved answers.
//!
//! Each ask retains its source for anchored cards; selection answers persist
//! in the session after a card closes.

use std::ops::Range;
use std::path::PathBuf;
use std::sync::{Arc, Weak};

use mareader_library::{AiSelectionId, BookId, NewAiSelection, Spot};
use mareader_session::Document;
use mareader_settings::Skill;
use mareader_study::Failure;
use mareader_study::pending::News;
use mareader_study::skill::{Scripted, SkillAsk, SkillJob, Skiller};
use mareader_workspace::PaneId;

pub(crate) mod restore;

/// Resolve a saved text span against the current book layout and source text.
pub use restore::resolve;

/// Page-menu asks kept at once; selections are retained for the session.
pub const MOST: usize = 8;

/// An ask's handle, unique for the session.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct AskId(pub u64);

/// What an ask's card points at.
#[derive(Clone, Debug, PartialEq)]
pub enum Anchor {
    /// Characters on pages, as the selection held them.
    Text(Vec<(usize, Range<usize>)>),
    /// A spot on a page, in page points: where the page menu opened. `near`
    /// is the character closest to it, which a reveal brings into view.
    Spot {
        page: usize,
        x: f32,
        y: f32,
        near: usize,
    },
}

impl Anchor {
    /// The page it starts on.
    pub fn page(&self) -> usize {
        self.reveal().0
    }

    /// The page and characters a reveal brings into view.
    pub fn reveal(&self) -> (usize, Range<usize>) {
        match self {
            Self::Text(spans) => spans.first().cloned().unwrap_or((0, 0..0)),
            Self::Spot { page, near, .. } => (*page, *near..near.saturating_add(1)),
        }
    }
}

/// Where an ask's answer is.
#[derive(Clone, Debug, PartialEq)]
pub enum Answer {
    Waiting,
    /// What has come so far.
    Partial(String),
    Ready(String),
    Failed(Failure),
    /// The app closed before the answer arrived.
    Interrupted,
}

impl Answer {
    /// Done, well or not.
    pub fn landed(&self) -> bool {
        matches!(self, Self::Ready(_) | Self::Failed(_) | Self::Interrupted)
    }

    /// The text so far; blank while none has come.
    pub fn text(&self) -> &str {
        match self {
            Self::Partial(text) | Self::Ready(text) => text,
            Self::Waiting | Self::Failed(_) | Self::Interrupted => "",
        }
    }
}

/// One skill asked of some text.
pub struct Ask {
    pub id: AskId,
    pub pane: PaneId,
    /// The document it was asked in, by number.
    pub doc: u64,
    pub skill: Skill,
    /// What the card calls it, as when asked.
    pub name: String,
    pub anchor: Anchor,
    /// The library book and durable selection spot, if available.
    pub book: Option<BookId>,
    pub spot: Option<Spot>,
    /// Whether the answer card is open.
    pub open: bool,
    /// The saved record, if pinning was requested.
    pub pinned: Option<AiSelectionId>,
    pub pin_status: crate::library::SaveStatus,
    pub(crate) auto_pin: bool,
    pub answer: Answer,
    /// Who answers, as the card's small print names them.
    pub by: String,
    text: String,
    language: Option<String>,
    path: Option<PathBuf>,
    layout: Option<Weak<Document>>,
    job: Option<Box<SkillJob>>,
}

impl Ask {
    /// A snapshot for the library, preserving a waiting request honestly.
    pub(crate) fn record(&self) -> Option<NewAiSelection> {
        let spot = self.spot?;
        let result = match &self.answer {
            Answer::Ready(text) => text.clone(),
            _ => String::new(),
        };
        Some(NewAiSelection {
            skill: self.skill.key(),
            name: self.name.clone(),
            spot,
            source: self.text.clone(),
            language: self.language.clone(),
            result,
            pending: !matches!(self.answer, Answer::Ready(_)),
            by: self.by.clone(),
        })
    }

    /// The selected text originally sent to the skill.
    pub fn source(&self) -> &str {
        &self.text
    }

    /// The translation target fixed when this ask began, if any.
    pub fn language(&self) -> Option<&str> {
        self.language.as_deref()
    }

    /// How long the asked text is, in characters.
    pub fn asked_chars(&self) -> usize {
        self.text.chars().count()
    }
}

/// What a skill card or menu asks of the engine.
#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    /// Runs a skill on the pane's selection.
    Run { pane: PaneId, skill: Skill },
    /// Translates the selection into a request-specific language.
    Translate { pane: PaneId, tag: String },
    /// Runs a skill on a page; its card points at a spot on it.
    RunPage {
        pane: PaneId,
        page: usize,
        x: f32,
        y: f32,
        skill: Skill,
    },
    /// Asks the same again.
    Retry(AskId),
    /// Hides a selection card; page-menu cards still close their run.
    Close(AskId),
    /// Cancels a running request.
    Cancel(AskId),
    /// Removes a selection answer.
    Remove(AskId),
    /// Toggles whether a selection answer is saved.
    Pin(AskId),
    /// Goes back to a card's place, and shows it.
    Show(AskId),
}

/// Every ask, and who answers them.
pub struct State {
    asks: Vec<Ask>,
    next: u64,
    runner: Arc<dyn Skiller>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            asks: Vec::new(),
            next: 1,
            runner: Arc::new(Scripted::Nobody),
        }
    }
}

/// A new ask, before it has an id.
pub(crate) struct Asked {
    pub pane: PaneId,
    pub doc: u64,
    pub skill: Skill,
    pub name: String,
    pub anchor: Anchor,
    pub book: Option<BookId>,
    pub spot: Option<Spot>,
    pub text: String,
    pub language: Option<String>,
    pub path: Option<PathBuf>,
    pub layout: Option<Weak<Document>>,
    pub auto_pin: bool,
}

impl State {
    pub fn asks(&self) -> &[Ask] {
        &self.asks
    }

    pub fn get(&self, id: AskId) -> Option<&Ask> {
        self.asks.iter().find(|a| a.id == id)
    }

    pub(crate) fn pin_statuses(
        &mut self,
        status: impl Fn(AiSelectionId) -> crate::library::SaveStatus,
    ) {
        for ask in &mut self.asks {
            if let Some(id) = ask.pinned {
                ask.pin_status = status(id);
            }
        }
    }

    pub(crate) fn get_mut(&mut self, id: AskId) -> Option<&mut Ask> {
        self.asks.iter_mut().find(|a| a.id == id)
    }

    /// Who answers from now on; runs under way keep theirs.
    pub(crate) fn set_runner(&mut self, runner: Arc<dyn Skiller>) {
        self.runner = runner;
    }

    /// Starts `asked`; excess page-menu asks go oldest first.
    pub(crate) fn start(&mut self, asked: Asked) -> AskId {
        let id = AskId(self.next);
        self.next += 1;
        let key = asked.skill.key();
        let job = self.runner.run(SkillAsk {
            skill: key.clone(),
            text: asked.text.clone(),
            language: asked.language.clone(),
        });
        self.asks.push(Ask {
            id,
            pane: asked.pane,
            doc: asked.doc,
            skill: asked.skill,
            name: asked.name,
            anchor: asked.anchor,
            book: asked.book,
            spot: asked.spot,
            open: true,
            pinned: None,
            pin_status: crate::library::SaveStatus::Saved,
            auto_pin: asked.auto_pin,
            answer: Answer::Waiting,
            by: self.runner.by(&key),
            text: asked.text,
            language: asked.language,
            path: asked.path,
            layout: asked.layout,
            job: Some(job),
        });
        while self
            .asks
            .iter()
            .filter(|a| matches!(a.anchor, Anchor::Spot { .. }))
            .count()
            > MOST
        {
            if let Some(i) = self
                .asks
                .iter()
                .position(|a| matches!(a.anchor, Anchor::Spot { .. }))
            {
                self.asks.remove(i);
            }
        }
        id
    }

    /// Asks `id` again, from the start.
    pub(crate) fn retry(&mut self, id: AskId) -> bool {
        let runner = Arc::clone(&self.runner);
        let Some(ask) = self.asks.iter_mut().find(|a| a.id == id) else {
            return false;
        };
        let key = ask.skill.key();
        ask.job = Some(runner.run(SkillAsk {
            skill: key.clone(),
            text: ask.text.clone(),
            language: ask.language.clone(),
        }));
        ask.by = runner.by(&key);
        ask.answer = Answer::Waiting;
        true
    }

    /// Hides a selection card, leaving its run and answer intact.
    pub(crate) fn close(&mut self, id: AskId) -> bool {
        let Some(ask) = self.asks.iter_mut().find(|a| a.id == id) else {
            return false;
        };
        if matches!(ask.anchor, Anchor::Spot { .. }) {
            return self.remove(id);
        }
        std::mem::replace(&mut ask.open, false)
    }

    pub(crate) fn show(&mut self, id: AskId) -> bool {
        let Some(ask) = self.asks.iter_mut().find(|a| a.id == id) else {
            return false;
        };
        ask.open = true;
        true
    }

    /// Stops a retry and returns to the last saved answer.
    pub(crate) fn cancel_to(&mut self, id: AskId, text: String, by: String) -> bool {
        let Some(ask) = self.get_mut(id) else {
            return false;
        };
        ask.job = None;
        ask.answer = Answer::Ready(text);
        ask.by = by;
        true
    }

    /// Drops an ask and its job.
    pub(crate) fn remove(&mut self, id: AskId) -> bool {
        let before = self.asks.len();
        self.asks.retain(|a| a.id != id);
        self.asks.len() != before
    }

    /// Drops the asks of `pane` not about `doc`; none drops them all.
    pub(crate) fn keep_pane(&mut self, pane: PaneId, doc: Option<u64>) {
        self.asks.retain(|a| {
            matches!(a.anchor, Anchor::Text(_)) || a.pane != pane || Some(a.doc) == doc
        });
    }

    /// Keeps the asks whose pane still reads their document; true if any went.
    pub(crate) fn keep_read(&mut self, reads: impl Fn(PaneId) -> Option<u64>) -> bool {
        let before = self.asks.len();
        self.asks
            .retain(|a| matches!(a.anchor, Anchor::Text(_)) || reads(a.pane) == Some(a.doc));
        self.asks.len() != before
    }

    /// Takes in news; the asks that landed, and whether any changed.
    pub(crate) fn receive(&mut self) -> (Vec<AskId>, bool) {
        let (mut landed, mut changed) = (Vec::new(), false);
        for ask in &mut self.asks {
            let Some(job) = ask.job.as_mut() else {
                continue;
            };
            for news in job.news() {
                changed = true;
                ask.answer = match news {
                    News::Partial(text) => Answer::Partial(text),
                    News::Done(Ok(text)) => Answer::Ready(text),
                    News::Done(Err(failure)) => Answer::Failed(failure),
                };
            }
            if ask.answer.landed() {
                ask.job = None;
                landed.push(ask.id);
            }
        }
        (landed, changed)
    }

    /// Whether a run is still under way.
    pub fn running(&self) -> bool {
        self.asks.iter().any(|a| a.job.is_some())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mareader_settings::PageTask;
    use mareader_study::Why;

    fn asked(pane: u64, text: &str) -> Asked {
        Asked {
            pane: PaneId(pane),
            doc: 1,
            skill: Skill::Builtin(PageTask::Translate),
            name: "Translate".to_owned(),
            anchor: Anchor::Text(vec![(2, 4..9)]),
            book: None,
            spot: None,
            path: None,
            layout: None,
            auto_pin: false,
            text: text.to_owned(),
            language: None,
        }
    }

    fn scripted(script: Scripted) -> State {
        let mut state = State::default();
        state.set_runner(Arc::new(script));
        state
    }

    #[test]
    fn an_answer_lands_once_and_says_who_gave_it() {
        let mut state = scripted(Scripted::Echo);
        let id = state.start(asked(1, " Bonjour "));
        assert_eq!(state.get(id).map(|a| a.by.as_str()), Some("Sample answers"));
        assert!(state.running());
        let (landed, changed) = state.receive();
        assert_eq!((landed, changed), (vec![id], true));
        let answer = state.get(id).map(|a| a.answer.clone());
        assert_eq!(answer, Some(Answer::Ready("Bonjour".into())));
        assert_eq!(state.receive(), (Vec::new(), false), "it lands once");
        assert!(!state.running());
    }

    #[test]
    fn closing_a_selection_hides_it_without_stopping_the_run() {
        let mut state = scripted(Scripted::Silent);
        let id = state.start(asked(1, "x"));
        assert!(state.close(id));
        assert!(!state.get(id).unwrap().open);
        assert!(state.running());
        assert!(!state.close(id));
        assert!(state.show(id));
        assert!(state.get(id).unwrap().open);
        assert!(state.remove(id));
        assert!(!state.running());
    }

    #[test]
    fn a_failure_lands_and_retrying_asks_again() {
        let mut state = scripted(Scripted::Failing);
        let id = state.start(asked(1, "x"));
        let _ = state.receive();
        let failed = state.get(id).map(|a| &a.answer);
        assert!(matches!(failed, Some(Answer::Failed(f)) if f.why == Why::Offline));
        state.set_runner(Arc::new(Scripted::Echo));
        assert!(state.retry(id));
        assert_eq!(state.get(id).map(|a| &a.answer), Some(&Answer::Waiting));
        let _ = state.receive();
        let text = state.get(id).map(|a| a.answer.text().to_owned());
        assert_eq!(text.as_deref(), Some("x"));
    }

    #[test]
    fn selection_answers_are_not_evicted_or_lost_when_panes_change() {
        let mut state = scripted(Scripted::Silent);
        let first = state.start(asked(1, "first"));
        for _ in 0..MOST {
            state.start(asked(2, "more"));
        }
        assert_eq!(state.asks().len(), MOST + 1);
        state.keep_pane(PaneId(1), None);
        state.keep_read(|_| None);
        assert!(state.get(first).is_some());
        assert!(state.running());
    }

    #[test]
    fn page_menu_asks_remain_transient_and_bounded() {
        let mut state = scripted(Scripted::Silent);
        let page = || Asked {
            anchor: Anchor::Spot {
                page: 0,
                x: 0.0,
                y: 0.0,
                near: 0,
            },
            ..asked(1, "page")
        };
        let first = state.start(page());
        for _ in 0..MOST {
            state.start(page());
        }
        assert!(state.get(first).is_none());
        let last = state.asks().last().unwrap().id;
        assert!(state.close(last));
        assert!(state.get(last).is_none());
        state.keep_pane(PaneId(1), None);
        assert!(state.asks().is_empty());
    }

    #[test]
    fn an_anchor_starts_on_its_first_page() {
        let spot = Anchor::Spot {
            page: 4,
            x: 1.0,
            y: 2.0,
            near: 30,
        };
        assert_eq!((spot.page(), Anchor::Text(Vec::new()).page()), (4, 0));
        assert_eq!(spot.reveal(), (4, 30..31));
        assert_eq!(asked(1, "x").anchor.reveal(), (2, 4..9));
    }

    #[test]
    fn translations_keep_their_targets_across_concurrent_runs_and_retry() {
        use std::sync::Mutex;
        struct Recorder(Mutex<Vec<SkillAsk>>);
        impl Skiller for Recorder {
            fn by(&self, _: &str) -> String {
                String::new()
            }
            fn run(&self, ask: SkillAsk) -> Box<SkillJob> {
                self.0.lock().unwrap().push(ask.clone());
                Scripted::Silent.run(ask)
            }
        }
        let recorder = Arc::new(Recorder(Mutex::new(Vec::new())));
        let mut state = State::default();
        state.set_runner(recorder.clone());
        let mut first = asked(1, "one");
        first.language = Some("my".into());
        let id = state.start(first);
        let mut second = asked(1, "two");
        second.language = Some("ja".into());
        state.start(second);
        assert!(state.retry(id));
        let calls = recorder.0.lock().unwrap();
        assert_eq!(
            calls
                .iter()
                .map(|a| a.language.as_deref())
                .collect::<Vec<_>>(),
            vec![Some("my"), Some("ja"), Some("my")]
        );
    }
}
