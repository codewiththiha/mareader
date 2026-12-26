//! Jobs from each owner, projected into the one activity stack.
//!
//! Stable [`Key`]s and the [`Ledger`] track jobs through completion; `of_*`
//! readers gather owner state, while [`pages`] groups page-AI runs.

mod ledger;
mod pages;

pub mod place;

pub use ledger::{BACKGROUND, End, LANDED, Ledger, News, OUTRO, Row};
pub use pages::{key_of, of_pages};

use mareader_cefr::{DATASET, Part as CefrPart, State as CefrState, TAGGER};
use mareader_dict::{PACKS, State as DictState};
use mareader_settings::TaskId;
use mareader_speech::{Item as VoiceItem, Stage as VoiceStage};
use mareader_study::mode::{Batch, Via};
use mareader_workspace::PaneId;

use crate::dict::Service as DictService;
use crate::library::{self, Phase, RunEnd, RunId};
use crate::page_ai::ledger::Ledger as PageAi;
use crate::skills::{self, AskId};
use crate::sounds::Sounds;
use crate::study::state::{self as words, Key as Ask};
use crate::study_mode::{Ahead, DeckJob, DeckState, Doing, Recalling, Run, State};
use crate::updates::{State as UpdateState, Status as UpdateStatus};
use crate::vocab::Vocab;

/// Whose work it is: the whole app's, or one pane's.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Scope {
    Global,
    Pane(PaneId),
}

/// Declares [`Kind`] and [`Kind::ALL`] from one list, so every kind
/// [`Key::kind`] can name is in the list.
macro_rules! kinds {
    ($($kind:ident),+ $(,)?) => {
        /// Which job a [`Key`] names, without its ids.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum Kind {
            $($kind),+
        }

        impl Kind {
            /// Every kind, for the tests that walk them all.
            pub const ALL: &[Self] = &[$(Self::$kind),+];
        }
    };
}

kinds!(
    Cards, Organize, Explain, Skill, Page, Pages, Follow, Judge, Warm, Import, Book, Dict, Voice,
    Sounds, Vocab, Update
);

impl Kind {
    /// Whether it works behind the field, with no visual of its own to open:
    /// the word's card. Listed only when the reader asks.
    pub fn helper(self) -> bool {
        match self {
            Self::Cards
            | Self::Organize
            | Self::Explain
            | Self::Skill
            | Self::Page
            | Self::Pages
            | Self::Follow
            | Self::Judge
            | Self::Import
            | Self::Book
            | Self::Dict
            | Self::Voice
            | Self::Sounds
            | Self::Vocab
            | Self::Update => false,
            Self::Warm => true,
        }
    }

    /// Whether the AI made it, which the folded ring wears as rainbow.
    ///
    /// Downloads, imports and updates wear the theme colour instead.
    pub fn ai(self) -> bool {
        match self {
            Self::Cards
            | Self::Organize
            | Self::Explain
            | Self::Skill
            | Self::Page
            | Self::Pages
            | Self::Follow
            | Self::Judge
            | Self::Warm => true,
            Self::Import
            | Self::Book
            | Self::Dict
            | Self::Voice
            | Self::Sounds
            | Self::Vocab
            | Self::Update => false,
        }
    }
}

/// One job, the same across frames.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Key {
    /// A studying pane's deck, by its batch's first page.
    Cards { pane: PaneId, from: usize },
    /// The library's AI organizer, by its run.
    Organize { run: RunId },
    /// The AI Dictionary explaining a word `pane` asked.
    Explain { pane: PaneId, ask: Ask },
    /// A skill's card, asked of a selection or a page.
    Skill { pane: PaneId, ask: AskId },
    /// A page rewritten by the page AI, by its run.
    Page { pane: PaneId, run: u64 },
    /// A pane's picked pages, asked in groups.
    Pages { pane: PaneId, batch: u64 },
    /// A pane's continuous run, going on as the reader reads.
    Follow { pane: PaneId, run: u64 },
    /// The judge checking a recall's answer, by its word's page and start.
    Judge {
        pane: PaneId,
        page: usize,
        at: usize,
    },
    /// The word's card, written behind the field on the app's own account.
    Warm {
        pane: PaneId,
        page: usize,
        at: usize,
    },
    /// A library walk or import, by its run.
    Import { run: RunId },
    /// One catalogue book coming down, by its flight's number.
    Book { flight: u64 },
    /// One dictionary pack, by its id.
    Dict { pack: &'static str },
    /// One voice model, build or voice, by its shelf item.
    Voice { item: VoiceItem },
    /// The pronunciation pack.
    Sounds,
    /// The CEFR word data and its tagger, as one download.
    Vocab,
    /// The app update, while it downloads or waits to install.
    Update,
}

impl Key {
    pub fn scope(self) -> Scope {
        match self {
            Self::Cards { pane, .. }
            | Self::Explain { pane, .. }
            | Self::Skill { pane, .. }
            | Self::Page { pane, .. }
            | Self::Pages { pane, .. }
            | Self::Follow { pane, .. }
            | Self::Judge { pane, .. }
            | Self::Warm { pane, .. } => Scope::Pane(pane),
            Self::Organize { .. }
            | Self::Import { .. }
            | Self::Book { .. }
            | Self::Dict { .. }
            | Self::Voice { .. }
            | Self::Sounds
            | Self::Vocab
            | Self::Update => Scope::Global,
        }
    }

    pub fn kind(self) -> Kind {
        match self {
            Self::Cards { .. } => Kind::Cards,
            Self::Organize { .. } => Kind::Organize,
            Self::Explain { .. } => Kind::Explain,
            Self::Skill { .. } => Kind::Skill,
            Self::Page { .. } => Kind::Page,
            Self::Pages { .. } => Kind::Pages,
            Self::Follow { .. } => Kind::Follow,
            Self::Judge { .. } => Kind::Judge,
            Self::Warm { .. } => Kind::Warm,
            Self::Import { .. } => Kind::Import,
            Self::Book { .. } => Kind::Book,
            Self::Dict { .. } => Kind::Dict,
            Self::Voice { .. } => Kind::Voice,
            Self::Sounds => Kind::Sounds,
            Self::Vocab => Kind::Vocab,
            Self::Update => Kind::Update,
        }
    }

    /// The word on its stop button: organizing pauses, keeping its work.
    pub fn stop_word(self) -> &'static str {
        match self {
            Self::Organize { .. } => "Pause",
            Self::Follow { .. } => "Stop",
            Self::Cards { .. }
            | Self::Explain { .. }
            | Self::Skill { .. }
            | Self::Page { .. }
            | Self::Pages { .. }
            | Self::Judge { .. }
            | Self::Warm { .. }
            | Self::Book { .. }
            | Self::Dict { .. }
            | Self::Voice { .. }
            | Self::Sounds
            | Self::Vocab => "Cancel",
            Self::Import { .. } | Self::Update => "Cancel",
        }
    }
}

/// How a job that left the list ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ending {
    /// Its result is in.
    Landed,
    /// The reader stopped it.
    Stopped,
    Failed,
    /// It ended with nothing to show, and its owner said so.
    Quiet,
}

/// Where a job stands.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Stage {
    /// Waiting in line for its model.
    Queued,
    /// At work, with the share done, 0 to 1, when it is known.
    Running(Option<f32>),
    /// Held partway, with the share in when it is known; it can carry on.
    Paused(Option<f32>),
    Failed,
}

/// Where a done job's *View* goes, for the jobs downloads make.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    /// A catalogue book, by catalog, entry and its last-change text.
    Book {
        catalog: String,
        entry: String,
        updated: String,
    },
    /// A dictionary pack, by its id.
    Dict(&'static str),
    /// A voice model, build or voice, by its shelf item.
    Voice(VoiceItem),
    /// The pronunciation pack.
    Sounds,
    /// The CEFR word data.
    Vocab,
    /// The app update.
    Update,
    /// The library page itself.
    Library,
}

/// A job, in the words the stack shows.
#[derive(Clone, Debug, PartialEq)]
pub struct Activity {
    pub key: Key,
    /// The AI task, when the AI made the job; downloads have none.
    pub task: Option<TaskId>,
    /// What it does now: "Writing cards 3 of 8 · pages 4–6".
    pub said: String,
    /// The pages it works on: "pages 4–6".
    pub range: String,
    /// The page View goes to.
    pub page: usize,
    /// Whether, once done, its line stays 5 s with *View*; else a moment.
    pub keeps: bool,
    /// Whether its owner toasts its failure itself; the stack then doesn't.
    pub told: bool,
    /// It asks whether to carry on; its line offers *Continue*.
    pub asks: bool,
    /// Whether its line may offer the stop: imports and landings may not.
    pub stoppable: bool,
    /// Where *View* goes once it lands; only downloads carry one.
    pub target: Option<Target>,
    pub stage: Stage,
}

impl Activity {
    /// The words once it landed: "Cards ready · pages 4–6".
    pub fn done_said(&self) -> String {
        match (self.key, self.keeps) {
            (Key::Cards { .. }, true) => format!("Cards ready · {}", self.range),
            (Key::Cards { .. }, false) => "Next cards ready".to_owned(),
            (Key::Organize { .. }, _) => format!("Shelf plan ready · {}", self.range),
            (Key::Explain { .. }, _) => format!("Explained {}", self.range),
            (Key::Skill { .. }, _) => format!("{} ready", self.range),
            (Key::Page { .. } | Key::Pages { .. } | Key::Follow { .. }, _) => {
                format!("Finished {}", self.range)
            }
            (Key::Judge { .. }, _) => format!("Answer checked · {}", self.range),
            (Key::Warm { .. }, _) => format!("Card written · {}", self.range),
            (Key::Import { .. }, _) => format!("Imported · {}", self.range),
            (Key::Book { .. }, _) => format!("Downloaded {}", self.range),
            (Key::Dict { .. }, _) => format!("Downloaded {} dictionary", self.range),
            (Key::Voice { .. } | Key::Sounds | Key::Vocab, _) => {
                format!("Downloaded {}", self.range)
            }
            (Key::Update, _) => format!("{} downloaded", self.range),
        }
    }

    /// The words once it failed, on its line and in its toast.
    pub fn failed_said(&self) -> String {
        match self.key {
            Key::Cards { .. } => format!("Couldn’t write the cards for {}", self.range),
            Key::Organize { .. } => format!("Couldn’t organize {}", self.range),
            Key::Explain { .. } => format!("Couldn’t explain {}", self.range),
            Key::Skill { .. } => format!("{} didn’t finish", self.range),
            Key::Page { .. } | Key::Pages { .. } | Key::Follow { .. } => {
                format!("Couldn’t finish {}", self.range)
            }
            Key::Judge { .. } => format!("Couldn’t check your answer · {}", self.range),
            Key::Warm { .. } => format!("Couldn’t write the card for {}", self.range),
            Key::Import { .. } => format!("Couldn’t import · {}", self.range),
            Key::Book { .. } => format!("Couldn’t download {}", self.range),
            Key::Dict { .. } => format!("Couldn’t download {} dictionary", self.range),
            Key::Voice { .. } | Key::Sounds | Key::Vocab => {
                format!("Couldn’t download {}", self.range)
            }
            Key::Update => format!("Couldn’t download {}", self.range),
        }
    }

    /// The toast once it was stopped.
    pub fn stopped_said(&self) -> String {
        match self.key {
            Key::Cards { .. } => format!("Stopped writing the cards for {}", self.range),
            Key::Organize { .. } => "Organizing paused. The library can resume it.".to_owned(),
            Key::Explain { .. } => format!("Stopped explaining {}", self.range),
            Key::Skill { .. } => format!("Stopped {}", self.range),
            Key::Page { .. } | Key::Pages { .. } | Key::Follow { .. } => {
                format!("Stopped {}", self.range)
            }
            Key::Judge { .. } => format!("Stopped checking {}", self.range),
            Key::Warm { .. } => format!("Stopped writing the card for {}", self.range),
            Key::Import { .. } => format!("Stopped importing · {}", self.range),
            Key::Book { .. } => format!("Stopped downloading {}", self.range),
            Key::Dict { .. } => format!("Stopped downloading {} dictionary", self.range),
            Key::Voice { .. } | Key::Sounds | Key::Vocab => {
                format!("Stopped downloading {}", self.range)
            }
            Key::Update => format!("Stopped {}", self.range),
        }
    }

    /// A bare line for `key`, for asking how its job ended.
    pub fn bare(key: Key) -> Activity {
        Activity {
            key,
            task: None,
            said: String::new(),
            range: String::new(),
            page: 0,
            keeps: false,
            told: false,
            asks: false,
            stoppable: false,
            target: None,
            stage: Stage::Running(None),
        }
    }
}

/// The AI's work on every studying pane's cards, each pane's gate first.
///
/// `helpers` adds the work behind the field — the word's card — which has no
/// visual of its own and is a helper, not a job: it goes on after the field.
pub fn of_study(state: &State, helpers: bool) -> Vec<Activity> {
    // A check lists while it runs and five seconds after, field open or not.
    let jobs = |(pane, run)| {
        let live = state.recalls(pane);
        let judging: Vec<Activity> = live.iter().copied().filter_map(judge).collect();
        let helping = match helpers {
            true => live
                .iter()
                .filter_map(|recalling| behind(recalling))
                .collect(),
            false => Vec::new(),
        };
        of_run(pane, run)
            .into_iter()
            .chain(judging)
            .chain(helping)
            .collect::<Vec<_>>()
    };
    let mut all: Vec<Activity> = state.runs().flat_map(jobs).collect();
    // A field left unanswered keeps its card going, listed like any other.
    if helpers {
        all.extend(state.writes().filter_map(behind));
    }
    all
}

/// The work `recalling`'s word has behind its field: its card being written.
/// It shows nothing of its own.
fn behind(recalling: &Recalling) -> Option<Activity> {
    let word = &recalling.word;
    let range = format!("“{}”", word.form);
    // One card, no visual of its own: a line while it is written.
    recalling.writing_back().then(|| Activity {
        key: Key::Warm {
            pane: recalling.pane,
            page: word.page,
            at: word.chars.start,
        },
        task: Some(TaskId::StudyCards),
        said: format!("Writing the card · {range}"),
        page: word.page,
        range,
        keeps: false,
        told: false,
        asks: false,
        stoppable: true,
        target: None,
        stage: Stage::Running(None),
    })
}

/// The judge checking `recalling`'s answer, while it does.
fn judge(recalling: &Recalling) -> Option<Activity> {
    let queued = recalling.judging()?;
    let word = &recalling.word;
    let range = format!("“{}”", word.form);
    let (said, stage) = match queued {
        true => (format!("Waiting for the model · {range}"), Stage::Queued),
        false => (
            format!("Checking your answer · {range}"),
            Stage::Running(None),
        ),
    };
    Some(Activity {
        key: Key::Judge {
            pane: recalling.pane,
            page: word.page,
            at: word.chars.start,
        },
        task: Some(TaskId::StudyJudge),
        said,
        range,
        page: word.page,
        keeps: true,
        told: false,
        asks: false,
        stoppable: true,
        target: None,
        stage,
    })
}

/// The library's AI organizer, while it plans or files.
pub fn of_library(library: &library::State) -> Vec<Activity> {
    let going = library.runs.list().iter().filter(|run| run.stoppable());
    let activity = |run: &library::Run| Activity {
        key: Key::Organize { run: run.id },
        task: Some(TaskId::Organize),
        said: format!("{} · {}", run.headline().trim_end_matches('…'), run.label),
        range: run.label.clone(),
        page: 0,
        keeps: true,
        told: true,
        asks: false,
        stoppable: true,
        target: None,
        stage: Stage::Running(run.fraction()),
    };
    going.map(activity).collect()
}

/// A download's line, before its own words are set.
fn download(
    key: Key,
    said: String,
    range: String,
    stage: Stage,
    target: Target,
    stoppable: bool,
    told: bool,
) -> Activity {
    let asks = matches!(stage, Stage::Paused(_));
    Activity {
        key,
        task: None,
        said,
        range,
        page: 0,
        keeps: true,
        told,
        asks,
        stoppable,
        target: Some(target),
        stage,
    }
}

/// The share `got` of `total` is, 0 to 1, when the total is known.
fn share(got: u64, total: Option<u64>) -> Option<f32> {
    let total = total.filter(|t| *t > 0)?;
    Some((got as f32 / total as f32).clamp(0.0, 1.0))
}

/// A walk or import's line, once its card would show.
pub fn of_imports(library: &library::State, now: f64) -> Vec<Activity> {
    let runs = library.runs.list().iter().filter(|run| {
        matches!(run.phase, Phase::Scanning | Phase::Reading | Phase::Copying) && run.due_at(now)
    });
    runs.map(|run| {
        download(
            Key::Import { run: run.id },
            format!(
                "{} · {}",
                run.headline().trim_end_matches('\u{2026}'),
                run.detail()
            ),
            run.label.clone(),
            Stage::Running(run.fraction()),
            Target::Library,
            false,
            true,
        )
    })
    .collect()
}

/// The catalogue books queued, streaming or landing.
pub fn of_books(opds: &crate::opds::state::OpdsState) -> Vec<Activity> {
    opds.downloads()
        .iter()
        .map(|down| {
            let range = format!("“{}” · {}", down.title, down.catalog_name);
            let (said, stage) = match (down.queued, down.landing) {
                (true, _) => (format!("Waiting to download {range}"), Stage::Queued),
                (_, true) => (format!("Landing {range}"), Stage::Running(down.fraction)),
                _ => (
                    format!("Downloading {range}"),
                    Stage::Running(down.fraction),
                ),
            };
            download(
                Key::Book { flight: down.seq },
                said,
                range,
                stage,
                Target::Book {
                    catalog: down.catalog_id.clone(),
                    entry: down.entry.clone(),
                    updated: down.updated.clone(),
                },
                !down.landing,
                true,
            )
        })
        .collect()
}

/// The dictionary packs on their way, held or failed.
pub fn of_dict(dict: &DictService) -> Vec<Activity> {
    let mut all = Vec::new();
    for pack in PACKS {
        let label = pack.label();
        let range = label.clone();
        let done = format!("Downloaded {label} dictionary");
        let activity = match dict.state(&pack) {
            DictState::Absent | DictState::Ready => continue,
            DictState::Fetching { got, total } => download(
                Key::Dict { pack: pack.id },
                format!("Downloading {label} dictionary"),
                range,
                Stage::Running(share(*got, *total)),
                Target::Dict(pack.id),
                true,
                false,
            ),
            DictState::Paused { got, total } => download(
                Key::Dict { pack: pack.id },
                format!("Paused downloading {label} dictionary"),
                range,
                Stage::Paused(share(*got, *total)),
                Target::Dict(pack.id),
                true,
                false,
            ),
            DictState::Converting => download(
                Key::Dict { pack: pack.id },
                format!("Preparing {label} dictionary"),
                range,
                Stage::Running(None),
                Target::Dict(pack.id),
                false,
                false,
            ),
            DictState::Failed(_) => download(
                Key::Dict { pack: pack.id },
                done.replace("Downloaded", "Couldn’t download"),
                range,
                Stage::Failed,
                Target::Dict(pack.id),
                false,
                false,
            ),
        };
        all.push(activity);
    }
    all
}

/// What a voice shelf item is called, model first.
fn voice_label(shelf: &mareader_speech::Shelf, item: VoiceItem) -> String {
    let model = shelf.model(item.model());
    let name = model.map_or(item.model(), |m| m.name);
    match item {
        VoiceItem::Model(_) => name.to_owned(),
        VoiceItem::Build(_, b) => {
            let build = model.and_then(|m| m.build(b)).map_or(b, |b| b.name);
            format!("{name} · {build}")
        }
        VoiceItem::Voice(_, v) => {
            let voice = model.and_then(|m| m.voice(v)).map_or(v, |v| v.name);
            format!("{name} · {voice}")
        }
    }
}

/// The voice models, builds and voices on their way, held or failed.
pub fn of_voices(shelf: &mareader_speech::Shelf) -> Vec<Activity> {
    let mut all = Vec::new();
    for (item, stage) in shelf.downloads() {
        let label = voice_label(shelf, item);
        let activity = match stage {
            VoiceStage::Waiting => download(
                Key::Voice { item },
                format!("Waiting to download {label}"),
                label,
                Stage::Queued,
                Target::Voice(item),
                true,
                false,
            ),
            VoiceStage::Fetching { got, total } => download(
                Key::Voice { item },
                format!("Downloading {label}"),
                label,
                Stage::Running(share(got, Some(total))),
                Target::Voice(item),
                true,
                false,
            ),
            VoiceStage::Paused { got, total } => download(
                Key::Voice { item },
                format!("Paused downloading {label}"),
                label,
                Stage::Paused(share(got, Some(total))),
                Target::Voice(item),
                true,
                false,
            ),
            VoiceStage::Checking => download(
                Key::Voice { item },
                format!("Checking {label}"),
                label,
                Stage::Running(None),
                Target::Voice(item),
                false,
                false,
            ),
            VoiceStage::Failed(_) => download(
                Key::Voice { item },
                format!("Couldn’t download {label}"),
                label,
                Stage::Failed,
                Target::Voice(item),
                false,
                false,
            ),
            VoiceStage::Absent | VoiceStage::Ready => continue,
        };
        all.push(activity);
    }
    all
}

/// The pronunciation pack, on its way, held or failed.
pub fn of_sounds(sounds: &Sounds) -> Vec<Activity> {
    let label = "pronunciation";
    let made = |said: String, stage: Stage, stoppable: bool| {
        download(
            Key::Sounds,
            said,
            label.to_owned(),
            stage,
            Target::Sounds,
            stoppable,
            false,
        )
    };
    let activity = match sounds.stage() {
        VoiceStage::Waiting => made(format!("Waiting to download {label}"), Stage::Queued, true),
        VoiceStage::Fetching { got, total } => made(
            format!("Downloading {label}"),
            Stage::Running(share(*got, Some(*total))),
            true,
        ),
        VoiceStage::Paused { got, total } => made(
            format!("Paused downloading {label}"),
            Stage::Paused(share(*got, Some(*total))),
            true,
        ),
        VoiceStage::Checking => made(format!("Checking {label}"), Stage::Running(None), false),
        VoiceStage::Failed(_) => made(format!("Couldn’t download {label}"), Stage::Failed, false),
        VoiceStage::Absent | VoiceStage::Ready => return Vec::new(),
    };
    vec![activity]
}

/// The CEFR word data, both files as the one download they are.
pub fn of_vocab(vocab: &Vocab) -> Vec<Activity> {
    let parts = [
        (vocab.state(CefrPart::Dataset), DATASET.bytes),
        (vocab.state(CefrPart::Tagger), TAGGER.bytes),
    ];
    let size = |state: &CefrState, guess: u64| match state {
        CefrState::Fetching { got, total } | CefrState::Paused { got, total } => {
            (*got, total.unwrap_or(guess))
        }
        CefrState::Ready | CefrState::Converting => (guess, guess),
        CefrState::Absent | CefrState::Failed(_) => (0, guess),
    };
    let (got, total) = parts.iter().fold((0, 0), |(g, t), (s, guess)| {
        let (a, b) = size(s, *guess);
        (g + a, t + b)
    });
    let any = |f: fn(&CefrState) -> bool| parts.iter().any(|(s, _)| f(s));
    let made = |said: String, stage: Stage, stoppable: bool| {
        download(
            Key::Vocab,
            said,
            "word data".to_owned(),
            stage,
            Target::Vocab,
            stoppable,
            false,
        )
    };
    let activity = if any(|s| matches!(s, CefrState::Failed(_))) {
        made(
            "Couldn’t download word data".to_owned(),
            Stage::Failed,
            false,
        )
    } else if any(|s| matches!(s, CefrState::Fetching { .. })) {
        made(
            "Downloading word data".to_owned(),
            Stage::Running(share(got, Some(total))),
            true,
        )
    } else if any(|s| matches!(s, CefrState::Paused { .. })) {
        made(
            "Paused downloading word data".to_owned(),
            Stage::Paused(share(got, Some(total))),
            true,
        )
    } else if any(|s| *s == CefrState::Converting) {
        made(
            "Preparing word data".to_owned(),
            Stage::Running(None),
            false,
        )
    } else {
        return Vec::new();
    };
    vec![activity]
}

/// The app update, while it downloads or waits to install.
pub fn of_update(updates: &UpdateState) -> Vec<Activity> {
    let version = updates
        .release()
        .map_or_else(|| "update".to_owned(), |r| r.version.clone());
    let range = format!("Mareader {version}");
    let (said, stage) = match updates.status() {
        UpdateStatus::Downloading { received, total } => (
            format!("Downloading {range}"),
            Stage::Running(share(*received, *total)),
        ),
        UpdateStatus::ReadyToRestart { .. } => (
            format!("{range} ready to install"),
            Stage::Running(Some(1.0)),
        ),
        UpdateStatus::Failed(_) => (format!("Couldn’t download {range}"), Stage::Failed),
        _ => return Vec::new(),
    };
    vec![download(
        Key::Update,
        said,
        range,
        stage,
        Target::Update,
        false,
        false,
    )]
}

/// The AI Dictionary explaining `word` for `pane`; `page` is its mark's,
/// which View goes back to. A word kept by nothing has none to go to.
pub fn explain(pane: PaneId, ask: Ask, word: &str, page: Option<usize>) -> Activity {
    let range = format!("“{word}”");
    Activity {
        key: Key::Explain { pane, ask },
        task: Some(TaskId::Explain),
        said: format!("Explaining {range}"),
        range,
        page: page.unwrap_or(0),
        keeps: page.is_some(),
        told: false,
        asks: false,
        stoppable: true,
        target: None,
        stage: Stage::Running(None),
    }
}

/// The skills' cards still being answered.
pub fn of_skills(skills: &skills::State) -> Vec<Activity> {
    let going = skills.asks().iter().filter(|ask| !ask.answer.landed());
    going.map(skill).collect()
}

/// A skill's card as a line; once landed, its owner tells how it went.
pub fn skill(ask: &skills::Ask) -> Activity {
    let page = ask.anchor.page();
    Activity {
        key: Key::Skill {
            pane: ask.pane,
            ask: ask.id,
        },
        task: Some(TaskId::SelectionAi),
        said: format!("{} · page {}", ask.name, page + 1),
        range: ask.name.clone(),
        page,
        keeps: true,
        told: false,
        asks: false,
        stoppable: true,
        target: None,
        stage: Stage::Running(None),
    }
}

/// The owners `ending` asks how a job ended.
pub struct Owners<'a> {
    pub study: &'a State,
    pub library: &'a library::State,
    pub words: &'a words::State,
    pub skills: &'a skills::State,
    pub pages: &'a PageAi,
    pub opds: &'a crate::opds::state::OpdsState,
    pub dict: &'a DictService,
    pub voices: &'a mareader_speech::Shelf,
    pub sounds: &'a Sounds,
    pub vocab: &'a Vocab,
    pub updates: &'a UpdateState,
}

/// How the job `activity` names, gone from the list, ended.
pub fn ending(owners: Owners<'_>, activity: &Activity) -> Ending {
    let Owners {
        study,
        library,
        words,
        skills,
        pages,
        opds,
        dict,
        voices,
        sounds,
        vocab,
        updates,
    } = owners;
    match activity.key {
        Key::Cards { pane, .. } => cards_ending(study, pane),
        Key::Organize { run } => organize_ending(library, run),
        Key::Explain { ask, .. } => explain_ending(words, ask),
        Key::Skill { ask, .. } => skill_ending(skills, ask),
        Key::Page { .. } | Key::Pages { .. } | Key::Follow { .. } => {
            pages::ending(pages, activity.key)
        }
        Key::Judge { pane, page, at } => judge_ending(study, (pane, page, at)),
        // A card that could not be written ends saying so; one written quietly.
        Key::Warm { pane, page, at } => match study.write_failure(pane, page, at) {
            true => Ending::Failed,
            false => Ending::Quiet,
        },
        Key::Import { .. } => Ending::Landed,
        Key::Book { flight } => book_ending(opds, activity, flight),
        Key::Dict { pack } => match PACKS.iter().find(|p| p.id == pack) {
            Some(p) => match dict.state(p) {
                DictState::Ready => Ending::Landed,
                DictState::Failed(_) => Ending::Failed,
                _ => Ending::Stopped,
            },
            None => Ending::Stopped,
        },
        Key::Voice { item } => match voices.stage(item) {
            VoiceStage::Ready => Ending::Landed,
            VoiceStage::Failed(_) => Ending::Failed,
            _ => Ending::Stopped,
        },
        Key::Sounds => match sounds.stage() {
            VoiceStage::Ready => Ending::Landed,
            VoiceStage::Failed(_) => Ending::Failed,
            _ => Ending::Stopped,
        },
        Key::Vocab => {
            let dataset = vocab.state(CefrPart::Dataset);
            let tagger = vocab.state(CefrPart::Tagger);
            if *dataset == CefrState::Ready && *tagger == CefrState::Ready {
                Ending::Landed
            } else if matches!(dataset, CefrState::Failed(_))
                || matches!(tagger, CefrState::Failed(_))
            {
                Ending::Failed
            } else {
                Ending::Stopped
            }
        }
        Key::Update => match updates.status() {
            UpdateStatus::ReadyToRestart { .. } => Ending::Landed,
            UpdateStatus::Failed(_) => Ending::Failed,
            _ => Ending::Stopped,
        },
    }
}

/// A book download ends as its flight settled, else as its records say.
fn book_ending(opds: &crate::opds::state::OpdsState, activity: &Activity, flight: u64) -> Ending {
    if let Some(outcome) = opds.outcome(flight) {
        return match outcome {
            crate::opds::state::DownloadOutcome::Landed => Ending::Landed,
            crate::opds::state::DownloadOutcome::Failed => Ending::Failed,
            crate::opds::state::DownloadOutcome::Stopped => Ending::Stopped,
        };
    }
    let Some(Target::Book {
        catalog,
        entry,
        updated,
    }) = &activity.target
    else {
        return Ending::Stopped;
    };
    if opds.placed_book(catalog, entry).is_some() || opds.taken(catalog, entry, updated) {
        Ending::Landed
    } else if opds
        .record(catalog)
        .and_then(|r| r.failed.get(entry))
        .is_some_and(|f| f.updated == *updated)
    {
        Ending::Failed
    } else {
        Ending::Stopped
    }
}

/// A deck's job ends in its cards, unless study mode went off.
fn cards_ending(study: &State, pane: PaneId) -> Ending {
    match study.on(pane) {
        true => Ending::Landed,
        false => Ending::Stopped,
    }
}

fn organize_ending(library: &library::State, run: RunId) -> Ending {
    match library.runs.ended(run) {
        Some(RunEnd::Planned) => Ending::Landed,
        Some(RunEnd::Empty) => Ending::Quiet,
        Some(RunEnd::Failed) => Ending::Failed,
        None => Ending::Stopped,
    }
}

fn explain_ending(words: &words::State, ask: Ask) -> Ending {
    if words.answer(ask).is_some() {
        Ending::Landed
    } else if words.failure(ask).is_some() {
        Ending::Failed
    } else {
        Ending::Stopped
    }
}

/// A landed card tells by `Event::SkillLanded`; a closed one stopped.
fn skill_ending(skills: &skills::State, ask: AskId) -> Ending {
    match skills.get(ask) {
        Some(_) => Ending::Quiet,
        None => Ending::Stopped,
    }
}

/// Closing the recall, or study mode going off, drops its judge.
///
/// Gone while its pane still studies, it landed: its word was kept, or its
/// field closed with the verdict read. Saying it stopped would be a lie.
fn judge_ending(study: &State, (pane, page, at): (PaneId, usize, usize)) -> Ending {
    let same = |r: &&Recalling| r.word.page == page && r.word.chars.start == at;
    let open = study.recalling(pane).is_some_and(|r| same(&r));
    // A parked recall keeps its verdict too: a closed field may be reopened.
    match study.recalls(pane).into_iter().find(same) {
        Some(r) if r.failure.is_some() => Ending::Failed,
        // Read where it was written: the field has it, so no line to keep.
        Some(r) if r.checked() && !open => Ending::Landed,
        Some(_) => Ending::Quiet,
        None if study.on(pane) => Ending::Quiet,
        None => Ending::Stopped,
    }
}

fn of_run(pane: PaneId, run: &Run) -> Vec<Activity> {
    let mut all = Vec::new();
    match &run.deck {
        DeckState::Making { batch, job } => all.extend(making(pane, batch, job, true)),
        DeckState::Failed { batch, .. } => all.push(failed(pane, batch)),
        DeckState::None | DeckState::Open(_) => {}
    }
    for ahead in &run.ahead {
        match ahead {
            Ahead::Making { batch, job } => all.extend(making(pane, batch, job, false)),
            Ahead::Failed { batch, .. } => all.push(failed(pane, batch)),
            Ahead::Ready { .. } => {}
        }
    }
    all
}

/// A deck the AI writes, the gate's when `keeps`; a dictionary's come at
/// once and aren't listed.
fn making(pane: PaneId, batch: &Batch, job: &DeckJob, keeps: bool) -> Option<Activity> {
    if job.via() != Via::Ai {
        return None;
    }
    let range = batch.label();
    let made = Some(job.made());
    let (said, stage) = match (job.doing(), job.progress()) {
        _ if job.queued() => (format!("Waiting for the model · {range}"), Stage::Queued),
        (Doing::Writing, Some((done, of))) => (
            format!("Writing cards {done} of {of} · {range}"),
            Stage::Running(made),
        ),
        _ => (format!("Finding new words · {range}"), Stage::Running(made)),
    };
    let card = cards(pane, batch, range);
    Some(Activity {
        said,
        keeps,
        stage,
        ..card
    })
}

fn failed(pane: PaneId, batch: &Batch) -> Activity {
    let card = cards(pane, batch, batch.label());
    Activity {
        said: format!("Couldn’t write cards · {}", card.range),
        ..card
    }
}

fn cards(pane: PaneId, batch: &Batch, range: String) -> Activity {
    Activity {
        key: Key::Cards {
            pane,
            from: batch.from,
        },
        task: Some(TaskId::StudyCards),
        said: String::new(),
        range,
        page: batch.from,
        keeps: false,
        told: false,
        asks: false,
        stoppable: true,
        target: None,
        stage: Stage::Failed,
    }
}
