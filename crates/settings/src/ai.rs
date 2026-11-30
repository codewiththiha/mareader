//! AI: named models, which task uses which, and each server's address.

use std::collections::BTreeMap;

use mareader_dict::LANGUAGES;
use mareader_study::mode::{PER_REQUEST, PER_REQUEST_MAX};
use serde::{Deserialize, Serialize};

use crate::ai_task::{Class, Routes, TaskId, known, prune};
use crate::study_mode::drop_unknown;

/// Who answers. Keys are not here: they live encrypted, apart.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Provider {
    /// Apple's on-device model, through the bundled helper.
    #[default]
    Apple,
    #[serde(rename = "openai")]
    OpenAi,
    Gemini,
    #[serde(rename = "openrouter")]
    OpenRouter,
    /// A local Ollama server; no key.
    Ollama,
    /// A local LM Studio server; no key.
    LmStudio,
    /// Any OpenAI-compatible server; a key only if it has some.
    Custom,
}

impl Provider {
    pub const ALL: [Provider; 7] = [
        Self::Apple,
        Self::OpenAi,
        Self::Gemini,
        Self::OpenRouter,
        Self::Ollama,
        Self::LmStudio,
        Self::Custom,
    ];

    /// The ones reached over HTTP, each with its own address and keys.
    pub const SERVERS: [Provider; 6] = [
        Self::OpenAi,
        Self::Gemini,
        Self::OpenRouter,
        Self::Ollama,
        Self::LmStudio,
        Self::Custom,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Apple => "Apple Intelligence",
            Self::OpenAi => "OpenAI",
            Self::Gemini => "Google Gemini",
            Self::OpenRouter => "OpenRouter",
            Self::Ollama => "Ollama",
            Self::LmStudio => "LM Studio",
            Self::Custom => "Custom server",
        }
    }

    pub fn detail(self) -> &'static str {
        match self {
            Self::Apple => "On this Mac, private and offline",
            Self::OpenAi => "Needs an API key",
            Self::Gemini => "Needs an API key",
            Self::OpenRouter => "Many models, one API key",
            Self::Ollama => "A model running on this computer",
            Self::LmStudio => "A model running on this computer",
            Self::Custom => "Any OpenAI-compatible address",
        }
    }

    /// The address when none is set; a custom server has none.
    pub fn default_url(self) -> &'static str {
        match self {
            Self::OpenAi => "https://api.openai.com/v1/",
            Self::Gemini => "https://generativelanguage.googleapis.com/v1beta/openai/",
            Self::OpenRouter => "https://openrouter.ai/api/v1/",
            Self::Ollama => "http://localhost:11434/v1/",
            Self::LmStudio => "http://localhost:1234/v1/",
            Self::Apple | Self::Custom => "",
        }
    }

    /// The model when none is set; empty asks the server for its first.
    pub fn default_model(self) -> &'static str {
        match self {
            Self::OpenAi => "gpt-4.1-mini",
            Self::Gemini => "gemini-2.5-flash",
            Self::OpenRouter => "openai/gpt-4.1-mini",
            _ => "",
        }
    }

    /// Whether requests need a key; a custom server needs one if it has one.
    pub fn needs_key(self) -> bool {
        matches!(self, Self::OpenAi | Self::Gemini | Self::OpenRouter)
    }

    /// Whether it may hold keys at all.
    pub fn takes_keys(self) -> bool {
        self.needs_key() || self == Self::Custom
    }

    /// Whether it is a server on this computer.
    pub fn local(self) -> bool {
        matches!(self, Self::Ollama | Self::LmStudio)
    }

    /// Whether it runs over HTTP, with an address.
    pub fn server(self) -> bool {
        self != Self::Apple
    }

    /// Its keys' scope in the key store; stable, never shown.
    pub fn scope(self) -> &'static str {
        match self {
            Self::Apple => "apple",
            Self::OpenAi => "openai",
            Self::Gemini => "gemini",
            Self::OpenRouter => "openrouter",
            Self::Ollama => "ollama",
            Self::LmStudio => "lm_studio",
            Self::Custom => "custom",
        }
    }
}

/// Where one server is; blank means its default.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Endpoint {
    pub url: String,
}

/// Longer text is cut; a pasted page can't bloat the settings file.
pub const TEXT_MAX: usize = 2_048;

pub(crate) fn cut(s: &mut String, max: usize) {
    if let Some((byte, _)) = s.char_indices().nth(max) {
        s.truncate(byte);
    }
}

/// A saved model's handle; tasks point at it.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize,
)]
#[serde(transparent)]
pub struct PresetId(pub u32);

/// A model the reader named, ready for any task.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ModelPreset {
    pub id: PresetId,
    pub name: String,
    pub provider: Provider,
    /// Blank means the provider's default, or the server's first.
    pub model: String,
    /// Tasks at once on each usable key; keyless, in all.
    pub at_once: u8,
    /// Study-card words one request asks this model; a deck with more is
    /// cut into several (`mareader_study::mode::chunks`).
    pub cards_per_request: u8,
}

impl Default for ModelPreset {
    fn default() -> Self {
        Self {
            id: PresetId::default(),
            name: String::new(),
            provider: Provider::default(),
            model: String::new(),
            at_once: 1,
            cards_per_request: PER_REQUEST,
        }
    }
}

impl ModelPreset {
    pub const AT_ONCE_MAX: u8 = 8;
    pub const NAME_MAX: usize = 60;

    /// Its name, or what it runs while the name is blank.
    pub fn title(&self) -> String {
        match self.name.trim() {
            "" => Self::suggested_name(self.provider, &self.model),
            name => name.to_owned(),
        }
    }

    /// Its model: the one set, else the provider's default.
    pub fn model(&self) -> &str {
        match self.model.trim() {
            "" => self.provider.default_model(),
            set => set,
        }
    }

    /// The name a new preset starts with, from what it runs.
    pub fn suggested_name(provider: Provider, model: &str) -> String {
        match model.trim() {
            "" => provider.label().to_owned(),
            model => format!("{} · {model}", provider.label()),
        }
    }

    fn sanitize(&mut self) {
        cut(&mut self.name, Self::NAME_MAX);
        cut(&mut self.model, TEXT_MAX);
        self.at_once = self.at_once.clamp(1, Self::AT_ONCE_MAX);
        self.cards_per_request = self.cards_per_request.clamp(1, PER_REQUEST_MAX);
    }
}

/// Explaining a word: the meaning's language.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ExplainTask {
    /// A catalog tag; none follows the dictionary default, or English.
    pub language: Option<String>,
}

/// Filing loose books onto shelves.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct OrganizeTask {
    /// Books the model reads per request.
    pub batch: u16,
}

impl OrganizeTask {
    pub const BATCH_MIN: u16 = 10;
    pub const BATCH_MAX: u16 = 200;
    pub const BATCH: u16 = 50;
}

impl Default for OrganizeTask {
    fn default() -> Self {
        Self {
            batch: OrganizeTask::BATCH,
        }
    }
}

/// How a page summary reads.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SummaryStyle {
    #[default]
    Paragraphs,
    Points,
}

/// Summarizing a page.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SummarizeTask {
    pub style: SummaryStyle,
}

/// What choosing Translate or Simplify does.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PageStart {
    /// A legacy setting; page actions now treat it as a single page.
    #[default]
    Ask,
    Page,
    Continuous,
}

/// Translating pages.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct TranslateTask {
    /// A tag of `mareader_dict::LANGUAGES`; none until one is picked.
    pub language: Option<String>,
    /// Tags picked before, latest first.
    pub recent: Vec<String>,
    pub start: PageStart,
}

impl TranslateTask {
    pub const RECENT_MAX: usize = 5;

    /// Picks `tag` and puts it first among the recent ones.
    pub fn pick(&mut self, tag: &str) {
        if language_name(tag).is_none() {
            return;
        }
        self.language = Some(tag.to_owned());
        self.recent.retain(|t| t != tag);
        self.recent.insert(0, tag.to_owned());
        self.recent.truncate(Self::RECENT_MAX);
    }
}

/// Rewriting pages in simple English.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SimplifyTask {
    pub start: PageStart,
}

/// How a continuous run reads ahead.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PageRun {
    /// Seconds on a page with its result before the next pages are asked.
    pub dwell: u16,
    /// Pages asked at once, at most; the model's room may allow fewer.
    pub at_once: u8,
    /// Picked pages sent in one request, at most.
    pub per_request: u8,
}

impl PageRun {
    pub const DWELL_MIN: u16 = 5;
    pub const DWELL_MAX: u16 = 120;
    pub const DWELL: u16 = 25;
    pub const AT_ONCE_MAX: u8 = 16;
    pub const AT_ONCE: u8 = 5;
    pub const PER_REQUEST_MAX: u8 = 20;
    pub const PER_REQUEST: u8 = 5;
}

impl Default for PageRun {
    fn default() -> Self {
        Self {
            dwell: Self::DWELL,
            at_once: Self::AT_ONCE,
            per_request: Self::PER_REQUEST,
        }
    }
}

/// Which models each AI task asks, and each one's own options.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AiTasks {
    /// Each task's models, first choice first; see [`AiSettings::route`].
    #[serde(deserialize_with = "known")]
    pub models: Routes,
    /// The reader's class per task; a task not here keeps its row's.
    #[serde(deserialize_with = "known")]
    pub priority: BTreeMap<TaskId, Class>,
    /// Models every task tries after its own; see [`AiSettings::backups`].
    pub backups: crate::Backups,
    pub explain: ExplainTask,
    pub organize: OrganizeTask,
    pub summarize: SummarizeTask,
    pub translate: TranslateTask,
    pub simplify: SimplifyTask,
    pub pages: PageRun,
    pub study: crate::StudyTask,
    /// The skills' own models, and the reader's skills.
    pub skills: crate::Skills,
}

/// The AI tasks that rewrite a page.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PageTask {
    Summarize,
    Translate,
    Simplify,
}

impl PageTask {
    pub const ALL: [PageTask; 3] = [Self::Summarize, Self::Translate, Self::Simplify];

    pub fn label(self) -> &'static str {
        match self {
            Self::Summarize => "Summarize",
            Self::Translate => "Translate",
            Self::Simplify => "Simplify",
        }
    }

    /// Its name in commands and the settings file.
    pub fn key(self) -> &'static str {
        match self {
            Self::Summarize => "summarize",
            Self::Translate => "translate",
            Self::Simplify => "simplify",
        }
    }
}

/// The English name of a language tag, if listed.
pub fn language_name(tag: &str) -> Option<&'static str> {
    LANGUAGES.iter().find(|l| l.tag == tag).map(|l| l.name)
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AiSettings {
    pub presets: Vec<ModelPreset>,
    pub tasks: AiTasks,
    pub openai: Endpoint,
    pub gemini: Endpoint,
    pub openrouter: Endpoint,
    pub ollama: Endpoint,
    pub lm_studio: Endpoint,
    pub custom: Endpoint,
}

impl Default for AiSettings {
    /// A Mac starts with Apple Intelligence explaining; others with none.
    fn default() -> Self {
        let mut ai = Self {
            presets: Vec::new(),
            tasks: AiTasks::default(),
            openai: Endpoint::default(),
            gemini: Endpoint::default(),
            openrouter: Endpoint::default(),
            ollama: Endpoint::default(),
            lm_studio: Endpoint::default(),
            custom: Endpoint::default(),
        };
        if cfg!(target_os = "macos") {
            let id = ai.add_preset(Provider::Apple, "");
            ai.tasks.choose(TaskId::Explain, Some(id));
        }
        ai
    }
}

impl AiSettings {
    pub const PRESETS_MAX: usize = 32;

    pub fn endpoint(&self, p: Provider) -> Option<&Endpoint> {
        match p {
            Provider::OpenAi => Some(&self.openai),
            Provider::Gemini => Some(&self.gemini),
            Provider::OpenRouter => Some(&self.openrouter),
            Provider::Ollama => Some(&self.ollama),
            Provider::LmStudio => Some(&self.lm_studio),
            Provider::Custom => Some(&self.custom),
            Provider::Apple => None,
        }
    }

    pub fn endpoint_mut(&mut self, p: Provider) -> Option<&mut Endpoint> {
        match p {
            Provider::OpenAi => Some(&mut self.openai),
            Provider::Gemini => Some(&mut self.gemini),
            Provider::OpenRouter => Some(&mut self.openrouter),
            Provider::Ollama => Some(&mut self.ollama),
            Provider::LmStudio => Some(&mut self.lm_studio),
            Provider::Custom => Some(&mut self.custom),
            Provider::Apple => None,
        }
    }

    /// `p`'s address: the one set, else its default; empty if neither.
    pub fn url(&self, p: Provider) -> String {
        let set = self.endpoint(p).map_or("", |e| e.url.trim());
        let url = if set.is_empty() { p.default_url() } else { set };
        url.to_owned()
    }

    pub fn preset(&self, id: PresetId) -> Option<&ModelPreset> {
        self.presets.iter().find(|p| p.id == id)
    }

    pub fn preset_mut(&mut self, id: PresetId) -> Option<&mut ModelPreset> {
        self.presets.iter_mut().find(|p| p.id == id)
    }

    /// The meaning's language as a name, for the prompt.
    pub fn explain_language(&self) -> Option<&'static str> {
        self.tasks
            .explain
            .language
            .as_deref()
            .and_then(language_name)
    }

    /// Saves a new model, named after what it runs; its id.
    pub fn add_preset(&mut self, provider: Provider, model: &str) -> PresetId {
        let next = self.presets.iter().map(|p| p.id.0).max().unwrap_or(0);
        let id = PresetId(next.saturating_add(1));
        self.presets.push(ModelPreset {
            id,
            name: ModelPreset::suggested_name(provider, model),
            provider,
            model: model.trim().to_owned(),
            ..ModelPreset::default()
        });
        id
    }

    /// Forgets a model; tasks that used it are left without one.
    pub fn remove_preset(&mut self, id: PresetId) {
        self.presets.retain(|p| p.id != id);
        self.unassign_missing();
    }

    fn unassign_missing(&mut self) {
        prune(&mut self.tasks.models, &self.presets);
        self.tasks.backups.prune(&self.presets);
        self.tasks.skills.prune(&self.presets);
    }

    /// Runs on every edit, so text being typed is never rewritten.
    pub fn sanitize(&mut self) {
        for p in Provider::SERVERS {
            if let Some(e) = self.endpoint_mut(p) {
                cut(&mut e.url, TEXT_MAX);
            }
        }
        let mut seen = std::collections::HashSet::new();
        self.presets.retain(|p| p.id.0 > 0 && seen.insert(p.id));
        self.presets.truncate(Self::PRESETS_MAX);
        for p in &mut self.presets {
            p.sanitize();
        }
        self.unassign_missing();
        self.tasks.skills.sanitize(&self.presets);
        drop_unknown(&mut self.tasks.explain.language);
        drop_unknown(&mut self.tasks.study.language);
        let batch = &mut self.tasks.organize.batch;
        *batch = (*batch).clamp(OrganizeTask::BATCH_MIN, OrganizeTask::BATCH_MAX);
        let translate = &mut self.tasks.translate;
        drop_unknown(&mut translate.language);
        let mut seen = std::collections::HashSet::new();
        translate
            .recent
            .retain(|t| language_name(t).is_some() && seen.insert(t.clone()));
        translate.recent.truncate(TranslateTask::RECENT_MAX);
        let pages = &mut self.tasks.pages;
        pages.dwell = pages.dwell.clamp(PageRun::DWELL_MIN, PageRun::DWELL_MAX);
        pages.at_once = pages.at_once.clamp(1, PageRun::AT_ONCE_MAX);
        pages.per_request = pages.per_request.clamp(1, PageRun::PER_REQUEST_MAX);
    }
}

#[cfg(test)]
mod tests;
