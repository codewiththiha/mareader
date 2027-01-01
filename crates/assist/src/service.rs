//! What the app holds: a runtime off the UI thread, clients, jobs.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use fm_bridge::Bridge;
use mareader_settings::{AiSettings, ModelPreset, Provider, TaskId, no_model};
use mareader_study::pending::Answerers;
use mareader_study::{Explainer, Failure, Why};
use serde_json::Value;
use tokio::runtime::Builder;

use crate::backend::{Backend, BoxFuture, Nobody, Partial};
use crate::board::{AppleState, Board, Job, Reply, Tried, lanes};
use crate::compat::{Compat, failure_with_keys};
use crate::dispatch::{Dispatcher, JobInfo, Seat};
use crate::keys::{Clients, pasted, row};
use crate::organize::{Checkpoint, Hooks, Plan, Progress, Request, organize_from};
use crate::page::{PageJob, rewrite};
use crate::prompt::Prompt;
use crate::running::{Event, Running, Say, Waker, start};
use crate::slots::{Queued, Slots};
use crate::task::Explain;
use mareader_study::page::Rewritten;
mod cards;
mod explainer;
mod skills;

/// The paused organizer run, and one set aside for Undo.
const CHECKPOINT: &str = "organize.json";
const SET_ASIDE: &str = "organize.old.json";

/// Writes `run` whole or not at all: a crash mid-write keeps the old one.
fn keep(file: &std::path::Path, run: &Checkpoint) {
    let Ok(text) = serde_json::to_string(run) else {
        return;
    };
    if let Some(dir) = file.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let draft = file.with_extension("json.part");
    if std::fs::write(&draft, text).is_ok() {
        let _ = std::fs::rename(&draft, file);
    }
}

/// The sample a trial explains.
const SAMPLE: Explain<'static> = Explain {
    word: "quick",
    context: "The quick brown fox jumps over the lazy dog.",
    language: None,
    hint: None,
};

/// AI for the app: answerers for the study tools, jobs for the settings.
pub struct Assist {
    root: PathBuf,
    /// The runtime, the queue and the settings every job starts from.
    jobs_on: Dispatcher,
    clients: Arc<Clients>,
    apple: Option<Arc<crate::Apple>>,
    ai: AiSettings,
    board: Board,
    /// Identifies trial jobs started before the last connection change.
    generation: u64,
    /// Identifies model-list jobs started before the last URL change.
    models_generation: u64,
    /// Settings jobs under way; their replies land on the board.
    jobs: Vec<Running<(u64, Reply)>>,
}

impl Assist {
    /// Keys are kept under `root`; `waker` runs as each job ends.
    pub fn new(root: PathBuf, waker: Waker) -> std::io::Result<Self> {
        let rt = Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("mareader-assist")
            .enable_all()
            .build()?;
        Ok(Self {
            jobs_on: Dispatcher::new(rt, waker),
            clients: Arc::new(Clients::new(root.clone())),
            root,
            apple: locate_apple(),
            ai: AiSettings::default(),
            board: Board::default(),
            generation: 0,
            models_generation: 0,
            jobs: Vec::new(),
        })
    }

    /// Keeps the master key in a file under the root, never the keychain.
    pub fn without_keychain(mut self) -> Self {
        let root = self.root.clone();
        self.clients = Arc::new(Clients::new(root).without_keychain());
        self
    }

    /// Uses the helper at `path` when the app bundle has none.
    pub fn with_helper(mut self, path: PathBuf) -> Self {
        if cfg!(target_os = "macos") && self.apple.is_none() && path.is_file() {
            self.apple = Some(Arc::new(crate::Apple::new(Bridge::new(path))));
        }
        self
    }

    /// Uses `apple` for Apple Intelligence, as tests do with a mock.
    pub fn with_apple(mut self, apple: crate::Apple) -> Self {
        self.apple = Some(Arc::new(apple));
        self
    }

    /// Follows `ai`: every job not yet started uses it, from any port.
    pub fn configure(&mut self, ai: &AiSettings) -> Arc<dyn Explainer> {
        let (trials, models) = self.board.settings_changed(&self.ai, ai);
        if trials {
            self.generation = self.generation.wrapping_add(1);
        }
        if models {
            self.models_generation = self.models_generation.wrapping_add(1);
        }
        self.ai = ai.clone();
        self.jobs_on.follow(ai, |p| self.seat(p));
        self.explainer()
    }

    /// The AI Dictionary's answerer, on the settings followed when asked.
    pub fn explainer(&self) -> Arc<dyn Explainer> {
        Arc::new(explainer::AiExplainer(self.jobs_on.clone(), None))
    }

    /// Everyone the engine asks; each reads the settings as a job starts.
    pub fn answerers(&self) -> Answerers {
        Answerers {
            explainer: self.explainer(),
            cards: self.cards(),
            judge: self.judge(),
            skills: self.skills(),
        }
    }

    fn seat(&self, preset: &ModelPreset) -> Seat {
        Seat {
            preset: preset.clone(),
            backend: self.backend(preset),
        }
    }

    /// Who answers for `preset`, as configured.
    pub fn backend(&self, preset: &ModelPreset) -> Arc<dyn Backend> {
        match (preset.provider, &self.apple) {
            (Provider::Apple, Some(apple)) => Arc::clone(apple) as Arc<dyn Backend>,
            (Provider::Apple, None) => Arc::new(Nobody(no_apple())),
            (server, _) => Arc::new(Server {
                clients: Arc::clone(&self.clients),
                provider: server,
                url: self.ai.url(server),
                model: preset.model().to_owned(),
            }),
        }
    }

    /// Every model's queue.
    pub fn slots(&self) -> &Slots {
        &self.jobs_on.slots
    }

    /// Everything queued or running, for Settings.
    pub fn jobs(&self) -> Vec<JobInfo> {
        self.jobs_on.jobs()
    }

    /// Tasks `preset` may run at once: the number the queue lets in.
    pub fn capacity(&self, preset: &ModelPreset) -> u32 {
        u32::try_from(self.slots().room(preset)).unwrap_or(u32::MAX)
    }

    /// Tasks that had to wait behind another since the last call.
    pub fn queued(&self) -> Vec<Queued> {
        self.slots().news()
    }

    /// Plans `req` afresh; once the model is free, it replaces a paused run.
    pub fn organize(&self, req: Request) -> Organizing {
        self.organize_from(req, None)
    }

    /// Carries on the paused run, fitted to `req`; starts one if none.
    pub fn resume(&self, req: Request) -> Organizing {
        let paused = self.paused();
        self.organize_from(req, paused)
    }

    /// The run a failure, a stop or quitting left; kept until forgotten.
    pub fn paused(&self) -> Option<Checkpoint> {
        let text = std::fs::read_to_string(self.root.join(CHECKPOINT)).ok()?;
        serde_json::from_str(&text).ok()
    }

    /// Sets the paused run aside, so [`Self::bring_back`] can undo it.
    pub fn set_aside(&self) -> bool {
        std::fs::rename(self.root.join(CHECKPOINT), self.root.join(SET_ASIDE)).is_ok()
    }

    /// Brings back the run last set aside.
    pub fn bring_back(&self) -> bool {
        std::fs::rename(self.root.join(SET_ASIDE), self.root.join(CHECKPOINT)).is_ok()
    }

    /// Drops the paused run for good, as when its plan is applied.
    pub fn forget(&self) {
        let _ = std::fs::remove_file(self.root.join(CHECKPOINT));
        let _ = std::fs::remove_file(self.root.join(SET_ASIDE));
    }

    fn organize_from(&self, req: Request, paused: Option<Checkpoint>) -> Organizing {
        let resumed = paused.is_some();
        let run = match paused {
            Some(run) => run.carry_on(&req),
            None => Checkpoint::new(&req),
        };
        let (id, now) = (TaskId::Organize, self.jobs_on.followed());
        let (route, who) = (now.route(id), now.asker(id));
        if route.is_empty() && !run.finished() {
            let none = Failure::detailed(Why::NotHere, no_model(id));
            let (rt, waker) = (self.jobs_on.rt(), &self.jobs_on.waker);
            return start(rt, waker, |_| async { Err(none) });
        }
        // A finished run only makes its plan; no model is asked.
        let route = if run.finished() { Vec::new() } else { route };
        let file = self.root.join(CHECKPOINT);
        let job = move |backend: Arc<dyn Backend>, say: Say<Plan, Progress>| async move {
            let save = |run: &Checkpoint| keep(&file, run);
            if !resumed {
                save(&run);
            }
            let hooks = Hooks {
                progress: &|p| say.partial(p),
                save: &save,
                retry: who.class.retry(),
            };
            organize_from(backend.as_ref(), &req, run, &hooks).await
        };
        self.jobs_on.dispatch().flow(who, route, job)
    }

    /// Rewrites one page with its task's model; news comes by polling.
    pub fn rewrite(&self, job: PageJob) -> Rewriting {
        let skill = mareader_settings::Skill::Builtin(job.rewrite.task());
        let language = match &job.rewrite {
            crate::page::Rewrite::Translate(name) => Some(
                mareader_settings::language_tag(name)
                    .unwrap_or(name)
                    .to_owned(),
            ),
            _ => None,
        };
        let step = move |backend: Arc<dyn Backend>, retry, say: Say<Rewritten, Rewritten>| {
            let ask = job.clone().ask();
            async move { rewrite(backend.as_ref(), &ask, &|r| say.partial(r), retry).await }
        };
        let now = self.jobs_on.followed();
        let (route, who) = (now.skill_route(skill), now.asker(TaskId::SelectionAi));
        self.jobs_on.dispatch().ask_in(who, route, language, step)
    }

    pub fn board(&self) -> &Board {
        &self.board
    }

    /// Takes in finished jobs; true if any changed the board.
    pub fn poll(&mut self) -> bool {
        let mut changed = false;
        let (board, slots) = (&mut self.board, &self.jobs_on.slots);
        let jobs_on = self.jobs_on.clone();
        let generation = self.generation;
        let models_generation = self.models_generation;
        self.jobs.retain_mut(|job| {
            let Some(reply) = job.answer() else {
                return true;
            };
            if let Ok((at, reply)) = reply {
                // Only model lists and trials can be stale after an edit.
                let stale = match &reply {
                    Reply::Models(..) => at != models_generation,
                    Reply::Tried(..) => at != generation,
                    _ => false,
                };
                if !stale {
                    if let Some((provider, lanes)) = reply.lanes() {
                        slots.count(provider, lanes);
                    }
                    board.finish(reply);
                    let languages = match board.apple.ready() {
                        Some(AppleState::Ready(languages)) => Some(languages.clone()),
                        _ => None,
                    };
                    jobs_on.apple_languages(languages);
                }
            }
            changed = true;
            false
        });
        changed
    }

    /// Starts `job` in the background; [`Self::poll`] takes its reply.
    pub fn send(&mut self, job: Job) {
        let Some(rt) = self.jobs_on.rt() else {
            return;
        };
        self.board.start(&job);
        let generation = match &job {
            Job::Models(_) => self.models_generation,
            _ => self.generation,
        };
        let work = Work {
            clients: Arc::clone(&self.clients),
            apple: self.apple.clone(),
            ai: self.ai.clone(),
            trial: match &job {
                Job::Try(p) => Some(self.seat(p)),
                _ => None,
            },
            slots: self.jobs_on.slots.clone(),
        };
        let reply = async move { Ok((generation, work.run(job).await)) };
        let job = start(Some(rt), &self.jobs_on.waker, |_| reply);
        self.jobs.push(job);
    }
}

#[cfg(target_os = "macos")]
fn locate_apple() -> Option<Arc<crate::Apple>> {
    crate::Apple::locate().ok().map(Arc::new)
}

#[cfg(not(target_os = "macos"))]
fn locate_apple() -> Option<Arc<crate::Apple>> {
    None
}

fn no_apple() -> Failure {
    let why = match cfg!(target_os = "macos") {
        true => "the FMBridge helper wasn't found; see docs/packaging.md",
        false => "Apple Intelligence runs only on a Mac",
    };
    Failure::detailed(Why::NotHere, why)
}

/// One provider's server, its client built on first use.
struct Server {
    clients: Arc<Clients>,
    provider: Provider,
    url: String,
    model: String,
}

impl Backend for Server {
    fn ask<'a>(
        &'a self,
        prompt: &'a Prompt,
        partial: Partial<'a>,
    ) -> BoxFuture<'a, Result<Value, Failure>> {
        Box::pin(async move {
            let client = self.clients.asking(self.provider, &self.url).await?;
            let compat = Compat::new(client, self.model.as_str());
            compat.ask(prompt, partial).await
        })
    }

    fn lanes(&self) -> BoxFuture<'_, u32> {
        Box::pin(async move {
            if !self.provider.takes_keys() {
                return 1;
            }
            let Ok(client) = self.clients.client(self.provider, &self.url, true).await else {
                return 1;
            };
            match client.manager().list_keys().await {
                Ok(keys) => lanes(&keys.into_iter().map(row).collect::<Vec<_>>()),
                Err(_) => 1,
            }
        })
    }
}

/// News from an organizing run: progress, then the plan.
pub type Organized = Event<Plan, Progress>;

/// A run under way; dropping it cancels the run and frees its model.
pub type Organizing = Running<Plan, Progress>;

/// News from a page rewrite: what came so far, then the result.
pub type Rewrote = Event<Rewritten>;

/// A rewrite under way; dropping it cancels it and frees its model.
pub type Rewriting = Running<Rewritten>;

/// What a job needs, moved onto the runtime.
struct Work {
    clients: Arc<Clients>,
    apple: Option<Arc<crate::Apple>>,
    ai: AiSettings,
    trial: Option<Seat>,
    slots: Slots,
}

impl Work {
    async fn run(self, job: Job) -> Reply {
        match job {
            Job::Probe => Reply::Apple(match &self.apple {
                Some(apple) => apple.probe().await,
                None => AppleState::Missing(no_apple().detail.unwrap_or_default()),
            }),
            Job::Keys(p) => self.keys(p, None).await,
            Job::AddKey(p, key) => {
                let problem = match pasted(&key) {
                    Ok(key) => self.change(p, Change::Add(key)).await,
                    Err(f) => Some(f),
                };
                self.keys(p, problem).await
            }
            Job::RemoveKey(p, id) => self.changed(p, Change::Remove(&id)).await,
            Job::BanKey(p, id) => self.changed(p, Change::Ban(&id)).await,
            Job::RecoverKey(p, id) => self.changed(p, Change::Recover(&id)).await,
            Job::Models(p) => Reply::Models(p, self.models(p).await),
            Job::Try(p) => Reply::Tried(p.id, self.trial(&p).await),
        }
    }

    async fn changed(&self, p: Provider, change: Change<'_>) -> Reply {
        let problem = self.change(p, change).await;
        self.keys(p, problem).await
    }

    /// Makes `change`; the failure, if any.
    async fn change(&self, p: Provider, change: Change<'_>) -> Option<Failure> {
        let client = match self.clients.client(p, &self.ai.url(p), true).await {
            Ok(c) => c,
            Err(f) => return Some(f),
        };
        let keys = client.manager();
        let done = match change {
            Change::Add(key) => keys.add_key(key).await.map(drop),
            Change::Remove(id) => keys.remove_key(id).await,
            Change::Ban(id) => keys.ban_key(id).await,
            Change::Recover(id) => keys.recover_key(id).await,
        };
        done.err().map(|e| crate::compat::failure(&e))
    }

    async fn keys(&self, p: Provider, problem: Option<Failure>) -> Reply {
        let keys = match self.clients.client(p, &self.ai.url(p), true).await {
            Ok(client) => client
                .manager()
                .list_keys()
                .await
                .map_err(|e| crate::compat::failure(&e)),
            Err(f) => Err(f),
        };
        Reply::Keys {
            provider: p,
            keys: keys.map(|k| k.into_iter().map(row).collect()),
            problem,
        }
    }

    async fn models(&self, p: Provider) -> Result<Vec<String>, Failure> {
        let client = self.clients.asking(p, &self.ai.url(p)).await?;
        match client.models().await {
            Ok(models) => Ok(models.into_iter().map(|m| m.id).collect()),
            Err(e) => Err(failure_with_keys(&client, e).await),
        }
    }

    async fn trial(&self, preset: &ModelPreset) -> Result<Tried, Failure> {
        let seat = self.trial.as_ref().ok_or(Why::NotHere)?;
        let quiet = |_: usize| {};
        let slot = self.slots.take(preset, TaskId::Explain, None, &quiet).await;
        let _slot = slot.ok_or(Why::InUse)?;
        let start = Instant::now();
        let info = crate::backend::run(seat.backend.as_ref(), &SAMPLE, &|_| {}).await?;
        Ok(Tried {
            millis: u64::try_from(start.elapsed().as_millis()).unwrap_or(u64::MAX),
            meaning: info.meaning,
        })
    }
}

enum Change<'a> {
    Add(&'a str),
    Remove(&'a str),
    Ban(&'a str),
    Recover(&'a str),
}
