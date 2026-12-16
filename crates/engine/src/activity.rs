//! AI jobs from each owner, projected into the activity stack.
//!
//! Stable [`Key`]s and the [`Ledger`] track jobs through completion; `of_*`
//! readers gather owner state, while [`pages`] groups page-AI runs.

mod ledger;
mod pages;

pub mod place;

pub use ledger::{End, LINGER, Ledger, News, OUTRO, Row};
pub use pages::{key_of, of_pages};

use mareader_settings::TaskId;
use mareader_study::mode::{Batch, Via};
use mareader_workspace::PaneId;

use crate::library::{self, RunEnd, RunId};
use crate::page_ai::ledger::Ledger as PageAi;
use crate::skills::{self, AskId};
use crate::study::state::{self as words, Key as Ask};
use crate::study_mode::{Ahead, DeckJob, DeckState, Doing, Recalling, Run, State};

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
    Cards, Organize, Explain, Skill, Page, Pages, Follow, Judge, Warm, Sense
);

impl Kind {
    /// Whether it works behind the field, with no visual of its own to open:
    /// the word's card, and its sense. Listed only when the reader asks.
    pub fn helper(self) -> bool {
        matches!(self, Self::Warm | Self::Sense)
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
    /// The word's sense, named before any answer is read.
    Sense {
        pane: PaneId,
        page: usize,
        at: usize,
    },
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
            | Self::Warm { pane, .. }
            | Self::Sense { pane, .. } => Scope::Pane(pane),
            Self::Organize { .. } => Scope::Global,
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
            Self::Sense { .. } => Kind::Sense,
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
            | Self::Sense { .. } => "Cancel",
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
    Failed,
}

/// A job, in the words the stack shows.
#[derive(Clone, Debug, PartialEq)]
pub struct Activity {
    pub key: Key,
    pub task: TaskId,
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
            (Key::Sense { .. }, _) => format!("Sense named · {}", self.range),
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
            Key::Sense { .. } => format!("Couldn’t name the sense of {}", self.range),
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
            Key::Sense { .. } => format!("Stopped naming the sense of {}", self.range),
        }
    }
}

/// The AI's work on every studying pane's cards, each pane's gate first.
///
/// `helpers` adds the work done behind the field — the word's card and its
/// sense — which has no visual of its own and is a helper, not a job. It goes
/// on after the field: a word left unanswered keeps the card it was owed.
pub fn of_study(state: &State, helpers: bool) -> Vec<Activity> {
    // A check lists while it runs and for its five seconds after, whether its
    // field stands open or not: *View* opens the field on the verdict again,
    // and a verdict read where it was written still says it was checked. The
    // card and the sense behind the word are the app's own work on it, owed
    // whether a field was ever opened at all.
    let jobs = |(pane, run)| {
        let live = state.recalls(pane);
        let judging: Vec<Activity> = live.iter().copied().filter_map(judge).collect();
        let helping = live
            .iter()
            .flat_map(|recalling| behind(recalling))
            .filter(|_| helpers)
            .collect::<Vec<_>>();
        of_run(pane, run)
            .into_iter()
            .chain(judging)
            .chain(helping)
            .collect::<Vec<_>>()
    };
    let mut all: Vec<Activity> = state.runs().flat_map(jobs).collect();
    // A field that went before it was answered leaves its card behind: the
    // work goes on with nothing to show for it, so it lists like any other.
    if helpers {
        all.extend(state.writes().flat_map(behind));
    }
    all
}

/// The work `recalling`'s word has behind its field: its card being written,
/// its sense being named. Neither shows anything of its own.
fn behind(recalling: &Recalling) -> Vec<Activity> {
    let word = &recalling.word;
    let range = format!("“{}”", word.form);
    let (page, at) = (word.page, word.chars.start);
    let mut all = Vec::new();
    let job = |key: Key, task: TaskId, said: String| Activity {
        key,
        task,
        said,
        range: range.clone(),
        page,
        keeps: false,
        told: false,
        asks: false,
        stage: Stage::Running(None),
    };
    if recalling.naming_sense() {
        let key = Key::Sense {
            pane: recalling.pane,
            page,
            at,
        };
        let task = TaskId::StudyJudge;
        all.push(job(key, task, format!("Naming the sense · {range}")));
    }
    if recalling.writing_back() {
        let key = Key::Warm {
            pane: recalling.pane,
            page,
            at,
        };
        let task = TaskId::StudyCards;
        all.push(job(key, task, format!("Writing the card · {range}")));
    }
    all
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
        task: TaskId::StudyJudge,
        said,
        range,
        page: word.page,
        keeps: true,
        told: false,
        asks: false,
        stage,
    })
}

/// The library's AI organizer, while it plans or files.
pub fn of_library(library: &library::State) -> Vec<Activity> {
    let going = library.runs.list().iter().filter(|run| run.stoppable());
    let activity = |run: &library::Run| Activity {
        key: Key::Organize { run: run.id },
        task: TaskId::Organize,
        said: format!("{} · {}", run.headline().trim_end_matches('…'), run.label),
        range: run.label.clone(),
        page: 0,
        keeps: true,
        told: true,
        asks: false,
        stage: Stage::Running(run.fraction()),
    };
    going.map(activity).collect()
}

/// The AI Dictionary explaining `word` for `pane`; `page` is its mark's,
/// which View goes back to. A word kept by nothing has none to go to.
pub fn explain(pane: PaneId, ask: Ask, word: &str, page: Option<usize>) -> Activity {
    let range = format!("“{word}”");
    Activity {
        key: Key::Explain { pane, ask },
        task: TaskId::Explain,
        said: format!("Explaining {range}"),
        range,
        page: page.unwrap_or(0),
        keeps: page.is_some(),
        told: false,
        asks: false,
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
        task: TaskId::SelectionAi,
        said: format!("{} · page {}", ask.name, page + 1),
        range: ask.name.clone(),
        page,
        keeps: true,
        told: false,
        asks: false,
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
}

/// How the job `key` names, gone from the list, ended.
pub fn ending(owners: Owners<'_>, key: Key) -> Ending {
    let Owners {
        study,
        library,
        words,
        skills,
        pages,
    } = owners;
    match key {
        Key::Cards { pane, .. } => cards_ending(study, pane),
        Key::Organize { run } => organize_ending(library, run),
        Key::Explain { ask, .. } => explain_ending(words, ask),
        Key::Skill { ask, .. } => skill_ending(skills, ask),
        Key::Page { .. } | Key::Pages { .. } | Key::Follow { .. } => pages::ending(pages, key),
        Key::Judge { pane, page, at } => judge_ending(study, (pane, page, at)),
        // A helper has nothing to show: it ends without a line or a toast.
        Key::Warm { .. } | Key::Sense { .. } => Ending::Quiet,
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
    // A parked recall keeps its verdict too: a closed field may be reopened.
    match study.recalls(pane).into_iter().find(same) {
        Some(r) if r.failure.is_some() => Ending::Failed,
        Some(r) if r.checked() => Ending::Landed,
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
        task: TaskId::StudyCards,
        said: String::new(),
        range,
        page: batch.from,
        keeps: false,
        told: false,
        asks: false,
        stage: Stage::Failed,
    }
}
