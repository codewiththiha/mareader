//! The AI tasks as data: one row each, and the models each one asks.
//!
//! Plain data, like `ai_job.rs`, so it sits below the crate that runs the
//! work and the one that commands it.

use std::collections::BTreeMap;
use std::time::Duration;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer, Serialize};

use crate::ai::{AiSettings, AiTasks, ModelPreset, PresetId};

/// Every AI task. Its row is [`TaskId::spec`]; its models, [`AiTasks::models`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskId {
    Explain,
    Organize,
    /// Every skill, on a selection or a page; see [`crate::Skill`].
    SelectionAi,
    StudyCards,
    StudyJudge,
}

/// Who is waiting, which decides the order in the queue.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Class {
    /// The reader is looking at a spinner: Explain, a recall's verdict.
    Waited,
    /// Asked for and shown as it comes: a page rewrite.
    Asked,
    /// Made ahead or in bulk: decks ahead, the organizer.
    Ahead,
}

impl Class {
    pub const ALL: [Class; 3] = [Self::Waited, Self::Asked, Self::Ahead];

    /// Its name in Settings.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Waited => "Right away",
            Self::Asked => "Normal",
            Self::Ahead => "Background",
        }
    }

    /// How a task of this class asks again.
    pub const fn retry(self) -> Retry {
        match self {
            Self::Waited => Retry::WAITED,
            Self::Asked | Self::Ahead => Retry::AHEAD,
        }
    }
}

/// How often a task asks again, and how long it waits first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Retry {
    /// Times an unreadable answer is asked again.
    pub unreadable: u8,
    /// Pauses before asking again when a server is briefly away.
    pub waits: &'static [Duration],
}

impl Retry {
    /// Pauses a server is given to come back when no one watches a spinner.
    pub const WAITS: [Duration; 2] = [Duration::from_secs(3), Duration::from_secs(12)];

    /// The reader is waiting: one re-ask, one short pause.
    pub const WAITED: Retry = Retry {
        unreadable: 1,
        waits: &[Duration::from_secs(2)],
    };

    /// Work made ahead, or shown as it comes: one re-ask, then [`Self::WAITS`].
    pub const AHEAD: Retry = Retry {
        unreadable: 1,
        waits: &Self::WAITS,
    };
}

/// One task's row: its words, its place in the queue, its fallback.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TaskSpec {
    /// Its name in Settings, as "AI Dictionary".
    pub label: &'static str,
    /// Its name while one request carries a single card, as "Study card";
    /// none for a task whose requests carry no cards.
    pub one: Option<&'static str>,
    /// What it is busy with, as "organizing your library".
    pub doing: &'static str,
    /// Its class until the reader picks another; see [`AiSettings::class`].
    pub class: Class,
    /// Whose models it takes when it has none of its own.
    pub follows: Option<TaskId>,
}

const fn row(label: &'static str, doing: &'static str, class: Class) -> TaskSpec {
    TaskSpec {
        label,
        one: None,
        doing,
        class,
        follows: Some(TaskId::Explain),
    }
}

const EXPLAIN: TaskSpec = TaskSpec {
    follows: None,
    ..row("AI Dictionary", "explaining a word", Class::Waited)
};
const ORGANIZE: TaskSpec = row("Organize library", "organizing your library", Class::Ahead);
const SELECTION_AI: TaskSpec = row("Selection AI", "selections and pages", Class::Asked);
const STUDY_CARDS: TaskSpec = TaskSpec {
    one: Some("Study card"),
    ..row("Study cards", "writing study cards", Class::Ahead)
};
const STUDY_JUDGE: TaskSpec = row("Study judge", "judging a recall", Class::Waited);

impl TaskId {
    pub const ALL: [TaskId; 5] = [
        Self::Explain,
        Self::Organize,
        Self::SelectionAi,
        Self::StudyCards,
        Self::StudyJudge,
    ];

    /// Exhaustive: a task without a row doesn't compile.
    pub const fn spec(self) -> &'static TaskSpec {
        match self {
            Self::Explain => &EXPLAIN,
            Self::Organize => &ORGANIZE,
            Self::SelectionAi => &SELECTION_AI,
            Self::StudyCards => &STUDY_CARDS,
            Self::StudyJudge => &STUDY_JUDGE,
        }
    }
}

/// The reader's words when `task` has no model to ask.
pub fn no_model(task: TaskId) -> String {
    let doing = task.spec().doing;
    format!("No AI model is set for {doing}. Choose one in Settings › AI.")
}

/// Each task's models, first choice first.
pub type Routes = BTreeMap<TaskId, Vec<PresetId>>;

/// A per-task map from the file; an unknown task or bad value is skipped.
pub(crate) fn known<'de, D, V>(d: D) -> Result<BTreeMap<TaskId, V>, D::Error>
where
    D: Deserializer<'de>,
    V: DeserializeOwned,
{
    use serde_json::{Value, from_value};
    let raw = BTreeMap::<String, Value>::deserialize(d)?;
    let entry = |(k, v): (String, Value)| {
        let task = from_value(Value::String(k)).ok()?;
        Some((task, from_value(v).ok()?))
    };
    Ok(raw.into_iter().filter_map(entry).collect())
}

/// Forgets ids no saved model has, repeats, and tasks left with none.
pub(crate) fn prune(routes: &mut Routes, presets: &[ModelPreset]) {
    for ids in routes.values_mut() {
        let mut seen = Vec::new();
        ids.retain(|id| {
            let keep = presets.iter().any(|p| p.id == *id) && !seen.contains(id);
            seen.push(*id);
            keep
        });
    }
    routes.retain(|_, ids| !ids.is_empty());
}

impl AiTasks {
    /// The model chosen for `task` itself, not one it follows.
    pub fn choice(&self, task: TaskId) -> Option<PresetId> {
        self.models.get(&task).and_then(|ids| ids.first().copied())
    }

    /// Makes `id` the first choice, keeping the fallbacks; none clears all.
    pub fn choose(&mut self, task: TaskId, id: Option<PresetId>) {
        let Some(id) = id else {
            self.models.remove(&task);
            return;
        };
        let ids = self.models.entry(task).or_default();
        ids.retain(|i| *i != id);
        ids.insert(0, id);
    }
}

impl AiSettings {
    /// The models `task` may ask, in order: its own, those it follows, then
    /// the backups, each once. A task with no model of its own gets none.
    pub fn route(&self, task: TaskId) -> Vec<&ModelPreset> {
        let mut out = self.chosen(task);
        if !out.is_empty() {
            for p in self.backups() {
                if !out.iter().any(|q| q.id == p.id) {
                    out.push(p);
                }
            }
        }
        out
    }

    /// `task`'s own models, then those of the task it follows.
    fn chosen(&self, task: TaskId) -> Vec<&ModelPreset> {
        let own = self.tasks.models.get(&task).into_iter().flatten();
        let mut out: Vec<&ModelPreset> = own.filter_map(|id| self.preset(*id)).collect();
        if let Some(parent) = task.spec().follows {
            for p in self.chosen(parent) {
                if !out.iter().any(|q| q.id == p.id) {
                    out.push(p);
                }
            }
        }
        out
    }

    /// `task`'s class: the reader's pick, else its row's.
    pub fn class(&self, task: TaskId) -> Class {
        let picked = self.tasks.priority.get(&task).copied();
        picked.unwrap_or(task.spec().class)
    }

    /// Picks `task`'s class; its row's own class is kept as no pick.
    pub fn set_class(&mut self, task: TaskId, class: Class) {
        match class == task.spec().class {
            true => self.tasks.priority.remove(&task),
            false => self.tasks.priority.insert(task, class),
        };
    }

    /// The first model `task` asks, if any.
    pub fn model(&self, task: TaskId) -> Option<&ModelPreset> {
        self.route(task).into_iter().next()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Provider;

    #[test]
    fn every_task_but_explain_follows_explain() {
        for task in TaskId::ALL {
            let want = (task != TaskId::Explain).then_some(TaskId::Explain);
            assert_eq!(task.spec().follows, want, "{task:?}");
        }
        let labels: std::collections::HashSet<_> =
            TaskId::ALL.iter().map(|t| t.spec().label).collect();
        assert_eq!(labels.len(), TaskId::ALL.len(), "labels are unique");
    }

    #[test]
    fn a_missing_model_is_named_by_what_it_would_do() {
        let none = no_model(TaskId::StudyJudge);
        assert_eq!(
            none,
            "No AI model is set for judging a recall. Choose one in Settings › AI."
        );
    }

    #[test]
    fn the_spinner_tasks_wait_once_and_the_rest_twice() {
        let waits = |t: TaskId| t.spec().class.retry().waits.len();
        assert_eq!(TaskId::Explain.spec().class, Class::Waited);
        assert_eq!(TaskId::StudyJudge.spec().class, Class::Waited);
        assert_eq!(TaskId::SelectionAi.spec().class, Class::Asked);
        assert_eq!(TaskId::StudyCards.spec().class, Class::Ahead);
        assert_eq!((waits(TaskId::Explain), waits(TaskId::Organize)), (1, 2));
    }

    #[test]
    fn a_route_is_its_own_models_then_explain_s_once_each() {
        let mut ai = AiSettings::bare();
        let a = ai.add_preset(Provider::Ollama, "a");
        let b = ai.add_preset(Provider::Ollama, "b");
        let c = ai.add_preset(Provider::Ollama, "c");
        assert!(ai.route(TaskId::Organize).is_empty());
        ai.tasks.models.insert(TaskId::Explain, vec![a, b]);
        ai.tasks.models.insert(TaskId::Organize, vec![c, a]);
        let ids = |t| ai.route(t).iter().map(|p| p.id).collect::<Vec<_>>();
        assert_eq!(ids(TaskId::Organize), [c, a, b]);
        // The automatic backups add the one model left.
        assert_eq!(ids(TaskId::StudyJudge), [a, b, c]);
        assert_eq!(ai.model(TaskId::Organize).map(|p| p.id), Some(c));
    }

    #[test]
    fn duplicate_labels_keep_routes_on_distinct_ids() {
        let mut ai = AiSettings::bare();
        let first = ai.add_preset(Provider::Ollama, "first");
        let second = ai.add_preset(Provider::Ollama, "second");
        for id in [first, second] {
            if let Some(p) = ai.preset_mut(id) {
                p.name = "Same label".into();
            }
        }
        ai.tasks.backups.arrange(Vec::new());
        ai.tasks.models.insert(TaskId::Explain, vec![first, second]);
        ai.tasks.models.insert(TaskId::StudyJudge, vec![second]);
        assert_eq!(ai.model(TaskId::Explain).map(|p| p.id), Some(first));
        assert_eq!(ai.model(TaskId::StudyJudge).map(|p| p.id), Some(second));
        assert_eq!(ai.preset(first).map(|p| p.model.as_str()), Some("first"));
        assert_eq!(ai.preset(second).map(|p| p.model.as_str()), Some("second"));
        let route: Vec<PresetId> = ai.route(TaskId::Explain).iter().map(|p| p.id).collect();
        assert_eq!(route, [first, second]);
    }

    #[test]
    fn a_picked_class_wins_and_the_row_s_own_is_no_pick() {
        let mut ai = AiSettings::bare();
        assert_eq!(ai.class(TaskId::Organize), Class::Ahead);
        ai.set_class(TaskId::Organize, Class::Waited);
        assert_eq!(ai.class(TaskId::Organize), Class::Waited);
        ai.set_class(TaskId::Organize, Class::Ahead);
        assert!(ai.tasks.priority.is_empty(), "the default isn't stored");
        let file = r#"{"version":9,"ai":{"tasks":{"priority":{"organize":"waited","gone":"asked",
            "selection_ai":"soon"}}}}"#;
        let ai = crate::load(file).settings.ai;
        assert_eq!(ai.class(TaskId::Organize), Class::Waited);
        assert_eq!(
            ai.tasks.priority.len(),
            1,
            "unknown tasks and values are skipped"
        );
    }

    #[test]
    fn choosing_keeps_the_fallbacks_and_none_clears_them() {
        let mut tasks = AiTasks::default();
        let (a, b) = (PresetId(1), PresetId(2));
        tasks.models.insert(TaskId::SelectionAi, vec![a, b]);
        tasks.choose(TaskId::SelectionAi, Some(b));
        assert_eq!(tasks.models.get(&TaskId::SelectionAi), Some(&vec![b, a]));
        assert_eq!(tasks.choice(TaskId::SelectionAi), Some(b));
        tasks.choose(TaskId::SelectionAi, None);
        assert_eq!(tasks.choice(TaskId::SelectionAi), None);
        assert!(tasks.models.is_empty());
    }

    #[test]
    fn v7_s_tasks_keep_the_models_they_had() {
        let v7 = r#"{"version":7,"ai":{
            "presets":[{"id":1,"provider":"ollama"},{"id":2,"provider":"openai"},
                {"id":3,"provider":"gemini"}],
            "tasks":{"explain":{"preset":1,"language":"my"},"organize":{"preset":2,"batch":20},
                "summarize":{"preset":null},"translate":{"preset":9,"language":"fr"},
                "simplify":{"preset":3},"study":{"preset":2,"language":"ja"}}}}"#;
        let got = crate::load(v7);
        assert!(got.notes.is_empty(), "{:?}", got.notes);
        let (ai, version) = (got.settings.ai, got.settings.version);
        let model = |t| ai.model(t).map(|p| p.id.0);
        let all = TaskId::ALL.map(model);
        let want: [Option<u32>; 5] = [1, 2, 1, 2, 2].map(Some);
        assert_eq!(all, want);
        assert_eq!(ai.tasks.models.len(), 4, "{:?}", ai.tasks.models);
        // Summarize and translate use Selection AI's; simplify keeps its own.
        let page = |t| ai.page_model(t).map(|p| p.id.0);
        let pages = crate::PageTask::ALL.map(page);
        assert_eq!(pages, [1, 1, 3].map(Some));
        assert_eq!(ai.tasks.skills.simplify, Some(PresetId(3)));
        assert_eq!(ai.tasks.organize.batch, 20);
        let languages = [&ai.tasks.explain.language, &ai.tasks.study.language];
        assert_eq!(languages.map(Option::as_deref), [Some("my"), Some("ja")]);
        assert_eq!(ai.tasks.translate.language.as_deref(), Some("fr"));
        assert_eq!(version, crate::SCHEMA_VERSION);
    }

    #[test]
    fn a_task_a_newer_build_added_is_skipped_not_fatal() {
        let file = r#"{"models":{"explain":[1],"read_aloud":[2]},"organize":{"batch":20}}"#;
        let tasks: AiTasks = serde_json::from_str(file).unwrap_or_default();
        assert_eq!(tasks.choice(TaskId::Explain), Some(PresetId(1)));
        assert_eq!(tasks.models.len(), 1);
        assert_eq!(tasks.organize.batch, 20);
    }
}
