//! Routes AI jobs through ordered models, shared queues, and retry policy.
//!
//! Unreadable answers retry on the same model; transient failures may advance
//! to backups, with wait behavior selected by the task's class.

use std::future::Future;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use mareader_settings::{
    AiSettings, Class, ModelPreset, PresetId, Provider, Retry, Skill, TaskId, no_model,
};
use mareader_study::{Failure, Why};
use serde_json::Value;
use tokio::runtime::Runtime;

use crate::backend::{Backend, BoxFuture, Nobody, Partial};
use crate::prompt::Prompt;
use crate::running::{Event, Running, Say, Waker, start};
use crate::slots::{Asker, Place, Slots, Ticket};

mod compatible;

/// A model in a route, and who answers for it.
#[derive(Clone)]
pub(crate) struct Seat {
    pub preset: ModelPreset,
    pub backend: Arc<dyn Backend>,
}

/// A job queued or running, as Settings lists it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JobInfo {
    pub task: TaskId,
    /// The request carries one card rather than a batch; it is named for one.
    pub one: bool,
    pub preset: PresetId,
    /// The model's name in the settings followed; blank once removed.
    pub model: String,
    pub running: bool,
    /// When it started, or joined the line.
    pub since: Instant,
}

impl JobInfo {
    /// What it is called: its task's name, or its one card's name.
    pub fn label(&self) -> &'static str {
        let spec = self.task.spec();
        match self.one {
            true => spec.one.unwrap_or(spec.label),
            false => spec.label,
        }
    }
}

/// The runtime, shut down without waiting, from wherever it drops.
struct Engine(Option<Runtime>);

impl Drop for Engine {
    fn drop(&mut self) {
        if let Some(rt) = self.0.take() {
            rt.shutdown_background();
        }
    }
}

/// The settings last followed, and every task's route under them.
#[derive(Clone, Default)]
pub(crate) struct Followed {
    pub ai: AiSettings,
    routes: Vec<(TaskId, Vec<Seat>)>,
    /// Each skill's route: its own model, then Selection AI's.
    skills: Vec<(Skill, Vec<Seat>)>,
}

impl Followed {
    /// The models `id` may ask, first choice first.
    pub fn route(&self, id: TaskId) -> Vec<Seat> {
        let mut routes = self.routes.iter();
        let route = routes.find(|(task, _)| *task == id);
        route.map(|(_, seats)| seats.clone()).unwrap_or_default()
    }

    /// `id`'s first model, without copying the route to look at it.
    pub fn first(&self, id: TaskId) -> Option<&Seat> {
        let route = self.routes.iter().find(|(task, _)| *task == id);
        route.and_then(|(_, seats)| seats.first())
    }

    /// The models `skill` may ask; a skill not known asks Selection AI's.
    pub fn skill_route(&self, skill: Skill) -> Vec<Seat> {
        let found = self.skills.iter().find(|(s, _)| *s == skill);
        let route = found.map(|(_, seats)| seats.clone());
        route.unwrap_or_else(|| self.route(TaskId::SelectionAi))
    }

    /// The name of `skill`'s first model; blank for none.
    pub fn skill_by(&self, skill: Skill) -> String {
        let seats = self.skills.iter().find(|(s, _)| *s == skill);
        let first = match seats {
            Some((_, seats)) => seats.first(),
            None => self.first(TaskId::SelectionAi),
        };
        first.map(|s| s.preset.title()).unwrap_or_default()
    }

    /// `id` at the class the reader gave it.
    pub fn asker(&self, id: TaskId) -> Asker {
        let class = self.ai.class(id);
        Asker {
            task: id,
            class,
            one: false,
        }
    }

    /// The name of `id`'s first model; blank for none.
    pub fn by(&self, id: TaskId) -> String {
        self.first(id).map(|s| s.preset.title()).unwrap_or_default()
    }
}

/// What every job starts from; cheap to clone. A port reads the settings
/// when its job starts, so one swap reaches them all.
#[derive(Clone)]
pub(crate) struct Dispatcher {
    engine: Arc<Engine>,
    pub waker: Waker,
    pub slots: Slots,
    now: Arc<Mutex<Arc<Followed>>>,
    apple_languages: Arc<Mutex<Option<Vec<String>>>>,
}

impl Dispatcher {
    pub fn new(rt: Runtime, waker: Waker) -> Self {
        Self {
            engine: Arc::new(Engine(Some(rt))),
            waker,
            slots: Slots::default(),
            now: Arc::default(),
            apple_languages: Arc::default(),
        }
    }

    pub fn rt(&self) -> Option<&Runtime> {
        self.engine.0.as_ref()
    }

    /// New settings; jobs not yet started use them. `seat` makes a backend.
    pub fn follow(&self, ai: &AiSettings, seat: impl Fn(&ModelPreset) -> Seat) {
        let route = |id: TaskId| (id, ai.route(id).into_iter().map(&seat).collect::<Vec<_>>());
        let own = ai.tasks.skills.custom.iter().map(|s| Skill::Custom(s.id));
        let skill = |s: Skill| (s, ai.skill_route(s).into_iter().map(&seat).collect());
        let followed = Followed {
            ai: ai.clone(),
            routes: TaskId::ALL.iter().map(|id| route(*id)).collect(),
            skills: Skill::BUILTIN.into_iter().chain(own).map(skill).collect(),
        };
        if let Ok(mut now) = self.now.lock() {
            *now = Arc::new(followed);
        }
    }

    /// The most recently reported Apple capabilities, shared with queued jobs.
    pub fn apple_languages(&self, languages: Option<Vec<String>>) {
        if let Ok(mut current) = self.apple_languages.lock() {
            *current = languages;
        }
    }

    /// The settings followed now.
    pub fn followed(&self) -> Arc<Followed> {
        let now = self.now.lock().ok();
        now.map(|now| Arc::clone(&now)).unwrap_or_default()
    }

    /// Everything queued or running: those running first, then the line.
    pub fn jobs(&self) -> Vec<JobInfo> {
        let now = self.followed();
        let name = |id| now.ai.preset(id).map(ModelPreset::title);
        let info = |p: Place| JobInfo {
            task: p.task,
            one: p.one,
            preset: p.preset,
            model: name(p.preset).unwrap_or_default(),
            running: p.running,
            since: p.since,
        };
        self.slots.places().into_iter().map(info).collect()
    }

    pub fn dispatch(&self) -> Dispatch<'_> {
        Dispatch {
            rt: self.rt(),
            waker: &self.waker,
            slots: &self.slots,
            apple_languages: &self.apple_languages,
        }
    }
}

/// Starts jobs on the runtime, through the queue.
pub(crate) struct Dispatch<'a> {
    pub rt: Option<&'a Runtime>,
    pub waker: &'a Waker,
    pub slots: &'a Slots,
    pub apple_languages: &'a Arc<Mutex<Option<Vec<String>>>>,
}

impl Dispatch<'_> {
    /// One request: `step` asks one model, and is called again per model.
    #[cfg(test)]
    pub fn ask<O, P, S, Fut>(
        &self,
        who: impl Into<Asker>,
        route: Vec<Seat>,
        step: S,
    ) -> Running<O, P>
    where
        O: Send + 'static,
        P: Send + 'static,
        S: Fn(Arc<dyn Backend>, Retry, Say<O, P>) -> Fut + Send + 'static,
        Fut: Future<Output = Result<O, Failure>> + Send + 'static,
    {
        self.ask_in(who, route, None, step)
    }

    /// A request with a fixed output language, checked against each model
    /// again after queueing and before every backend request.
    pub fn ask_in<O, P, S, Fut>(
        &self,
        who: impl Into<Asker>,
        route: Vec<Seat>,
        language: Option<String>,
        step: S,
    ) -> Running<O, P>
    where
        O: Send + 'static,
        P: Send + 'static,
        S: Fn(Arc<dyn Backend>, Retry, Say<O, P>) -> Fut + Send + 'static,
        Fut: Future<Output = Result<O, Failure>> + Send + 'static,
    {
        let (slots, who) = (self.slots.clone(), who.into());
        let languages = Arc::clone(self.apple_languages);
        let job = move |say| asked(slots, who, route, language, languages, step, say);
        start(self.rt, self.waker, job)
    }

    /// Runs multiple requests under one queued model seat.
    ///
    /// The lane yields between requests for waiting reader jobs and advances
    /// through `route` on model failure; an empty route asks no model.
    pub fn flow<O, P, F, Fut>(
        &self,
        who: impl Into<Asker>,
        route: Vec<Seat>,
        flow: F,
    ) -> Running<O, P>
    where
        O: Send + 'static,
        P: Send + 'static,
        F: FnOnce(Arc<dyn Backend>, Say<O, P>) -> Fut + Send + 'static,
        Fut: Future<Output = Result<O, Failure>> + Send + 'static,
    {
        let (slots, who) = (self.slots.clone(), who.into());
        start(self.rt, self.waker, move |say| async move {
            let Some(seat) = route.first() else {
                let none: Arc<dyn Backend> = Arc::new(Nobody(unrouted(who.task)));
                return flow(none, say).await;
            };
            counted(&slots, seat).await;
            let told = |n| say.send(queued(n));
            let ticket = slots.take(&seat.preset, who, None, &told).await;
            let ticket = ticket.ok_or(Why::InUse)?;
            say.send(Event::Started {
                by: seat.preset.title(),
            });
            let lane = Lane {
                route,
                slots,
                who,
                on: Mutex::new((0, Some(ticket))),
            };
            flow(Arc::new(lane), say).await
        })
    }
}

fn queued<O, P>(behind: usize) -> Event<O, P> {
    Event::Queued { behind }
}

/// What a task with no model fails with. Explain's card already says it.
fn unrouted(id: TaskId) -> Failure {
    match id {
        TaskId::Explain => Why::NotHere.into(),
        _ => Failure::detailed(Why::NotHere, no_model(id)),
    }
}

/// Counts the keys of `seat`'s provider the first time it is asked.
async fn counted(slots: &Slots, seat: &Seat) {
    let provider = seat.preset.provider;
    if provider.takes_keys() && slots.lanes(provider).is_none() {
        slots.count(provider, seat.backend.lanes().await);
    }
}

async fn asked<O, P, S, Fut>(
    slots: Slots,
    who: Asker,
    route: Vec<Seat>,
    language: Option<String>,
    languages: Arc<Mutex<Option<Vec<String>>>>,
    step: S,
    say: Say<O, P>,
) -> Result<O, Failure>
where
    O: Send + 'static,
    P: Send + 'static,
    S: Fn(Arc<dyn Backend>, Retry, Say<O, P>) -> Fut,
    Fut: Future<Output = Result<O, Failure>>,
{
    let retry = who.class.retry();
    let (count, mut tried) = (route.len(), Vec::new());
    let mut last = unrouted(who.task);
    for (i, seat) in route.into_iter().enumerate() {
        let more = i + 1 < count;
        let name = seat.preset.title();
        counted(&slots, &seat).await;
        // Only a job the reader waits on gives up on a model that's busy.
        let fuse = (more && who.class == Class::Waited).then_some(Slots::FUSE);
        let told = |n| say.send(queued(n));
        let Some(_ticket) = slots.take(&seat.preset, who, fuse, &told).await else {
            last = Failure::detailed(Why::InUse, format!("“{name}” stayed busy"));
            tried.push(name);
            continue;
        };
        say.send(Event::Started { by: name.clone() });
        let retry = match more {
            true => Retry {
                waits: &[],
                ..retry
            },
            false => retry,
        };
        let again = say.clone();
        let backend = Counting {
            inner: seat.backend,
            again: Box::new(move |why, attempt| again.send(Event::Again { why, attempt })),
            last: Mutex::new((0, None)),
            language: language.clone(),
            languages: Arc::clone(&languages),
            apple: seat.preset.provider == Provider::Apple,
        };
        tried.push(name);
        match step(Arc::new(backend), retry, say.clone()).await {
            Ok(out) => return Ok(out),
            Err(f) if more && moves_on(&f) => last = f,
            Err(f) => return Err(named(f, &tried)),
        }
    }
    Err(named(last, &tried))
}

/// Failures the next model may not share.
fn moves_on(f: &Failure) -> bool {
    use Why::{Busy, KeysRejected, Offline, TimedOut};
    matches!(
        f.why,
        Busy | Offline | TimedOut | KeysRejected | Why::Language
    )
}

/// `f`, naming every model asked when there was more than one.
fn named(mut f: Failure, tried: &[String]) -> Failure {
    if tried.len() < 2 {
        return f;
    }
    let names: Vec<String> = tried.iter().map(|n| format!("“{n}”")).collect();
    let asked = format!("asked {}", names.join(", then "));
    f.detail = Some(match f.detail.take() {
        Some(detail) => format!("{detail}; {asked}"),
        None => asked,
    });
    f
}

/// A seat's backend that tells the job each time it is asked again.
struct Counting {
    inner: Arc<dyn Backend>,
    again: Box<dyn Fn(Why, u8) + Send + Sync>,
    /// Asks so far, and why the last one failed.
    last: Mutex<(u8, Option<Why>)>,
    language: Option<String>,
    languages: Arc<Mutex<Option<Vec<String>>>>,
    apple: bool,
}

impl Backend for Counting {
    fn ask<'a>(
        &'a self,
        prompt: &'a Prompt,
        partial: Partial<'a>,
    ) -> BoxFuture<'a, Result<Value, Failure>> {
        let seen = self.last.lock().ok().map(|mut last| {
            last.0 = last.0.saturating_add(1);
            *last
        });
        // An answer that came but couldn't be read is why it's asked again.
        if let Some((attempt @ 2.., why)) = seen {
            (self.again)(why.unwrap_or(Why::BadAnswer), attempt);
        }
        Box::pin(async move {
            let unsupported = self.apple
                && self.language.as_deref().is_some_and(|tag| {
                    self.languages
                        .lock()
                        .ok()
                        .and_then(|l| l.clone())
                        .is_some_and(|l| {
                            crate::board::AppleState::Ready(l).speaks(tag) == Some(false)
                        })
                });
            let got = if unsupported {
                Err(Failure::detailed(
                    Why::Language,
                    "Apple Intelligence does not support this language",
                ))
            } else {
                self.inner.ask(prompt, partial).await
            };
            if let Ok(mut last) = self.last.lock() {
                last.1 = got.as_ref().err().map(|f| f.why);
            }
            got
        })
    }

    fn lanes(&self) -> BoxFuture<'_, u32> {
        self.inner.lanes()
    }
}

/// A flow's line to its models: it holds a place on one, gives it back
/// between requests while a job the reader waits on is in line, and moves
/// to the next model when one fails.
struct Lane {
    route: Vec<Seat>,
    slots: Slots,
    who: Asker,
    /// The model asked now, and its place.
    on: Mutex<(usize, Option<Ticket>)>,
}

impl Lane {
    fn at(&self) -> usize {
        self.on.lock().map_or(0, |on| on.0)
    }

    /// Gives up the place held and takes one on the `at`th model.
    async fn sit(&self, at: usize) {
        let held = self.on.lock().ok().and_then(|mut on| on.1.take());
        drop(held);
        let Some(seat) = self.route.get(at) else {
            return;
        };
        counted(&self.slots, seat).await;
        let quiet = |_: usize| {};
        let back = self.slots.take(&seat.preset, self.who, None, &quiet).await;
        if let Ok(mut on) = self.on.lock() {
            *on = (at, back);
        }
    }
}

impl Backend for Lane {
    fn ask<'a>(
        &'a self,
        prompt: &'a Prompt,
        partial: Partial<'a>,
    ) -> BoxFuture<'a, Result<Value, Failure>> {
        Box::pin(async move {
            let mut at = self.at();
            let preset = self.route.get(at).map(|s| s.preset.id);
            if preset.is_some_and(|id| self.slots.waited_for(id)) {
                self.sit(at).await;
            }
            loop {
                let seat = self.route.get(at).ok_or(Why::NotHere)?;
                match seat.backend.ask(prompt, partial).await {
                    Err(f) if at + 1 < self.route.len() && moves_on(&f) => {
                        at += 1;
                        self.sit(at).await;
                    }
                    got => return got,
                }
            }
        })
    }

    fn lanes(&self) -> BoxFuture<'_, u32> {
        match self.route.get(self.at()) {
            Some(seat) => seat.backend.lanes(),
            None => Box::pin(async { 1 }),
        }
    }
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    use std::time::Duration;

    use mareader_settings::{PresetId, Provider};
    use serde_json::json;

    use super::*;

    fn runtime() -> Runtime {
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build();
        rt.expect("a runtime")
    }

    fn quiet() -> Waker {
        Arc::new(|| {})
    }

    fn prompt() -> Prompt {
        Prompt {
            name: "t",
            system: String::new(),
            user: String::new(),
            schema: json!({}),
        }
    }

    /// Answers in turn, repeating the last; logs `name` per ask.
    struct Turns {
        name: &'static str,
        turns: Mutex<Vec<Result<Value, Failure>>>,
        log: Arc<Mutex<Vec<&'static str>>>,
    }

    impl Backend for Turns {
        fn ask<'a>(
            &'a self,
            _: &'a Prompt,
            _: Partial<'a>,
        ) -> BoxFuture<'a, Result<Value, Failure>> {
            self.log.lock().unwrap().push(self.name);
            let mut turns = self.turns.lock().unwrap();
            let next = match turns.len() {
                0 | 1 => turns.first().cloned(),
                _ => Some(turns.remove(0)),
            };
            Box::pin(async move { next.unwrap_or(Err(Why::NotHere.into())) })
        }
    }

    type Log = Arc<Mutex<Vec<&'static str>>>;

    fn seat(id: u32, name: &'static str, turns: Vec<Result<Value, Failure>>, log: &Log) -> Seat {
        let preset = ModelPreset {
            id: PresetId(id),
            name: name.into(),
            provider: Provider::Ollama,
            ..ModelPreset::default()
        };
        let backend = Turns {
            name,
            turns: Mutex::new(turns),
            log: Arc::clone(log),
        };
        Seat {
            preset,
            backend: Arc::new(backend),
        }
    }

    /// Asks `route` for `id` once per model, as a task's one request.
    fn ask(rt: &Runtime, slots: &Slots, id: impl Into<Asker>, route: Vec<Seat>) -> Running<Value> {
        let d = Dispatch {
            rt: Some(rt),
            waker: &quiet(),
            slots,
            apple_languages: &Arc::default(),
        };
        d.ask(id, route, |backend: Arc<dyn Backend>, _, _| async move {
            backend.ask(&prompt(), &|_| {}).await
        })
    }

    #[test]
    fn a_waited_job_falls_through_its_route_and_names_every_model() {
        let (rt, slots, log) = (runtime(), Slots::default(), Log::default());
        let busy = seat(1, "A", vec![Err(Why::Busy.into())], &log);
        let away = seat(2, "B", vec![Err(Why::Offline.into())], &log);
        let failed = ask(&rt, &slots, TaskId::StudyJudge, vec![busy, away]).wait();
        let f = failed.expect_err("both fail");
        assert_eq!(f.why, Why::Offline, "the last model's failure");
        assert_eq!(f.detail.as_deref(), Some("asked “A”, then “B”"));
        let ok = seat(3, "C", vec![Ok(json!(1))], &log);
        let busy = seat(1, "A", vec![Err(Why::Busy.into())], &log);
        let got = ask(&rt, &slots, TaskId::Explain, vec![busy, ok]).wait();
        assert_eq!(got, Ok(json!(1)));
        // A refusal is the model's answer; the next isn't asked.
        let no = seat(1, "A", vec![Err(Why::Refused.into())], &log);
        let ok = seat(3, "C", vec![Ok(json!(1))], &log);
        let got = ask(&rt, &slots, TaskId::Explain, vec![no, ok]).wait();
        assert_eq!(got.map_err(|f| f.why), Err(Why::Refused));
    }

    #[test]
    fn every_class_moves_on_when_a_model_fails() {
        let (rt, slots, log) = (runtime(), Slots::default(), Log::default());
        let busy = seat(1, "A", vec![Err(Why::Busy.into())], &log);
        let ok = seat(2, "B", vec![Ok(json!(1))], &log);
        let got = ask(&rt, &slots, TaskId::StudyCards, vec![busy, ok]).wait();
        assert_eq!(got, Ok(json!(1)));
        assert_eq!(*log.lock().unwrap(), ["A", "B"]);
        let none = ask(&rt, &slots, TaskId::Organize, Vec::new()).wait();
        let said = none.expect_err("no model").said();
        assert!(said.contains("organizing your library"), "{said}");
    }

    #[test]
    fn a_job_of_one_card_is_named_for_one() {
        let job = |task, one| JobInfo {
            task,
            one,
            preset: PresetId(1),
            model: "Fast".to_owned(),
            running: true,
            since: std::time::Instant::now(),
        };
        assert_eq!(job(TaskId::StudyCards, true).label(), "Study card");
        assert_eq!(job(TaskId::StudyCards, false).label(), "Study cards");
        assert_eq!(job(TaskId::Explain, false).label(), "AI Dictionary");
        assert_eq!(job(TaskId::StudyJudge, true).label(), "Study judge");
    }

    #[test]
    fn a_background_job_waits_for_a_busy_model() {
        let (rt, slots, log) = (runtime(), Slots::default(), Log::default());
        let a = seat(1, "A", vec![Ok(json!("a"))], &log);
        let ticket = slots.try_take(&a.preset, TaskId::Organize);
        let route = vec![a, seat(2, "B", vec![Ok(json!("b"))], &log)];
        // Explain, which the reader moved to Background, has no fuse.
        let later = Asker {
            task: TaskId::Explain,
            class: Class::Ahead,
            one: false,
        };
        let job = ask(&rt, &slots, later, route);
        let started = std::time::Instant::now();
        while slots.queued(PresetId(1)) == 0 {
            assert!(
                started.elapsed() < Duration::from_secs(10),
                "it joins A's line"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
        drop(ticket);
        assert_eq!(job.wait(), Ok(json!("a")));
        assert_eq!(*log.lock().unwrap(), ["A"]);
    }

    #[test]
    fn a_flow_moves_to_the_next_model_when_one_fails() {
        let (rt, slots, log) = (runtime(), Slots::default(), Log::default());
        let away = seat(1, "A", vec![Err(Why::Offline.into())], &log);
        let ok = seat(2, "B", vec![Ok(json!(1))], &log);
        let d = Dispatch {
            rt: Some(&rt),
            waker: &quiet(),
            slots: &slots,
            apple_languages: &Arc::default(),
        };
        let job: Running<Value> = d.flow(TaskId::Organize, vec![away, ok], |b, _| async move {
            let first = b.ask(&prompt(), &|_| {}).await;
            assert_eq!(first, Ok(json!(1)));
            b.ask(&prompt(), &|_| {}).await
        });
        assert_eq!(job.wait(), Ok(json!(1)));
        assert_eq!(*log.lock().unwrap(), ["A", "B", "B"], "B keeps the flow");
        assert_eq!(slots.in_use(PresetId(1)), 0, "A's place is given back");
    }

    #[test]
    fn the_job_hears_where_it_runs_and_each_ask_again() {
        let (rt, slots, log) = (runtime(), Slots::default(), Log::default());
        let turns = vec![Err(Why::Busy.into()), Ok(json!(2))];
        let route = vec![seat(1, "A", turns, &log)];
        let d = Dispatch {
            rt: Some(&rt),
            waker: &quiet(),
            slots: &slots,
            apple_languages: &Arc::default(),
        };
        let mut job: Running<Value> = d.ask(TaskId::Organize, route, |b, _, _| async move {
            let _ = b.ask(&prompt(), &|_| {}).await;
            b.ask(&prompt(), &|_| {}).await
        });
        let mut seen = Vec::new();
        let started = std::time::Instant::now();
        while !matches!(seen.last(), Some(Event::Done(_))) {
            assert!(started.elapsed() < Duration::from_secs(10), "{seen:?}");
            seen.extend(job.poll());
            std::thread::sleep(Duration::from_millis(5));
        }
        let by = Event::Started { by: "A".into() };
        let again = Event::Again {
            why: Why::Busy,
            attempt: 2,
        };
        assert_eq!(seen, [by, again, Event::Done(Ok(json!(2)))]);
    }

    #[test]
    fn a_flow_steps_aside_between_requests_for_a_waited_job() {
        let (rt, slots, log) = (runtime(), Slots::default(), Log::default());
        let organizer = seat(1, "flow", vec![Ok(json!(1))], &log);
        let preset = organizer.preset.clone();
        let d = Dispatch {
            rt: Some(&rt),
            waker: &quiet(),
            slots: &slots,
            apple_languages: &Arc::default(),
        };
        let watch = slots.clone();
        let job: Running<Value> =
            d.flow(TaskId::Organize, vec![organizer], move |b, _| async move {
                let _ = b.ask(&prompt(), &|_| {}).await;
                while !watch.waited_for(PresetId(1)) {
                    tokio::time::sleep(Duration::from_millis(5)).await;
                }
                b.ask(&prompt(), &|_| {}).await
            });
        let started = std::time::Instant::now();
        while log.lock().unwrap().is_empty() {
            assert!(started.elapsed() < Duration::from_secs(10), "the flow asks");
            std::thread::sleep(Duration::from_millis(5));
        }
        let (explain, log2) = (slots.clone(), Arc::clone(&log));
        let waited = rt.spawn(async move {
            let ticket = explain.take(&preset, TaskId::Explain, None, &|_| {}).await;
            log2.lock().unwrap().push("explain");
            drop(ticket);
        });
        assert_eq!(job.wait(), Ok(json!(1)));
        rt.block_on(waited).unwrap();
        assert_eq!(*log.lock().unwrap(), ["flow", "explain", "flow"]);
    }

    #[test]
    fn a_late_apple_probe_guards_queued_jobs_and_backups() {
        let (rt, slots, log) = (runtime(), Slots::default(), Log::default());
        let mut apple = seat(1, "Apple", vec![Ok(json!("wrong"))], &log);
        apple.preset.provider = Provider::Apple;
        let held = slots.try_take(&apple.preset, TaskId::StudyCards).unwrap();
        let backup = seat(2, "Backup", vec![Ok(json!("right"))], &log);
        let languages = Arc::new(Mutex::new(None));
        let d = Dispatch {
            rt: Some(&rt),
            waker: &quiet(),
            slots: &slots,
            apple_languages: &languages,
        };
        let job: Running<Value> = d.ask_in(
            TaskId::StudyCards,
            vec![apple, backup],
            Some("my".into()),
            |backend: Arc<dyn Backend>, _, _| async move { backend.ask(&prompt(), &|_| {}).await },
        );
        *languages.lock().unwrap() = Some(vec!["en-US".into()]);
        drop(held);
        assert_eq!(job.wait(), Ok(json!("right")));
        assert_eq!(*log.lock().unwrap(), ["Backup"]);

        let mut apple = seat(3, "Apple", vec![Ok(json!("english"))], &log);
        apple.preset.provider = Provider::Apple;
        let job: Running<Value> = d.ask_in(
            TaskId::StudyCards,
            vec![apple],
            Some("en".into()),
            |backend: Arc<dyn Backend>, _, _| async move { backend.ask(&prompt(), &|_| {}).await },
        );
        assert_eq!(job.wait(), Ok(json!("english")));
    }
}
