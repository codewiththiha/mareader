//! Per-model task slots and prioritized waiting queues.
//!
//! Each usable key has a concurrency cap; queued jobs order by priority then
//! arrival, and dropping a ticket admits the next job.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use mareader_settings::{Class, ModelPreset, PresetId, Provider, TaskId};
use tokio::sync::Notify;

/// A task that had to wait behind another, as its toast tells it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Queued {
    pub task: TaskId,
    /// The model's name.
    pub model: String,
    /// Tasks the model runs at once.
    pub room: usize,
    /// The other task holding the model.
    pub behind: TaskId,
}

impl Queued {
    /// What the reader is told: who holds the model, and what waits.
    pub fn said(&self) -> String {
        let runs = match self.room {
            1 => "1 task".to_owned(),
            n => format!("{n} tasks"),
        };
        let (model, holding) = (&self.model, self.behind.spec().doing);
        let doing = self.task.spec().doing;
        let mut next = doing.chars();
        let first = next.next().map(|c| c.to_uppercase().collect::<String>());
        let next = format!("{}{}", first.unwrap_or_default(), next.as_str());
        let held = format!("“{model}” is {holding} and runs {runs} at a time.");
        format!("{held} {next} starts when it's free.")
    }
}

/// A task, and the class it queues as.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Asker {
    pub task: TaskId,
    pub class: Class,
    /// The request carries one card rather than a batch, as a recall's back
    /// does; it is named for one card while it runs.
    pub one: bool,
}

impl From<TaskId> for Asker {
    /// `task` at its row's class, as the Try button and tests ask.
    fn from(task: TaskId) -> Self {
        let class = task.spec().class;
        Self {
            task,
            class,
            one: false,
        }
    }
}

/// One task in line, since it joined.
struct Wait {
    id: u64,
    preset: PresetId,
    task: TaskId,
    class: Class,
    one: bool,
    since: Instant,
}

/// A task holding a model, and what its request carries.
struct Held {
    id: u64,
    task: TaskId,
    /// The request carries one card rather than a batch.
    one: bool,
    since: Instant,
}

/// A task on a model now: running, or in line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Place {
    pub preset: PresetId,
    pub task: TaskId,
    /// The request carries one card rather than a batch.
    pub one: bool,
    pub running: bool,
    /// When it took its place, or joined the line.
    pub since: Instant,
}

#[derive(Default)]
struct State {
    /// Who runs on each model now, and since when.
    held: HashMap<PresetId, Vec<Held>>,
    /// Who waits, oldest first.
    queued: Vec<Wait>,
    /// Usable keys per provider, once counted.
    lanes: HashMap<Provider, u32>,
    /// Tasks that had to wait, until the app takes them.
    news: Vec<Queued>,
    next: u64,
}

impl State {
    fn id(&mut self) -> u64 {
        self.next += 1;
        self.next
    }

    /// Whether a `class` task may start on `preset` beside those running.
    fn fits(&self, preset: PresetId, class: Class, room: usize) -> bool {
        let held = self.held.get(&preset).map_or(0, Vec::len);
        // Work made ahead leaves the last place for someone waiting.
        let limit = match class {
            Class::Ahead if room >= 2 => room - 1,
            _ => room,
        };
        held < limit
    }

    /// Whether `id` is next in line for `preset`.
    fn first(&self, preset: PresetId, id: u64) -> bool {
        let line = self.queued.iter().filter(|w| w.preset == preset);
        let first = line.min_by_key(|w| (w.class, w.id));
        first.is_some_and(|w| w.id == id)
    }

    /// Whether anyone of `class` or before waits for `preset`.
    fn waiting(&self, preset: PresetId, class: Class) -> bool {
        let mut line = self.queued.iter();
        line.any(|w| w.preset == preset && w.class <= class)
    }
}

/// Where a task stands after a look at the line.
enum Turn {
    In(Ticket),
    /// Joined the line as this id, behind this many.
    Joined(u64, usize),
    Waits,
}

#[derive(Default)]
struct Inner {
    state: Mutex<State>,
    freed: Notify,
}

/// Every model's queue; cheap to clone.
#[derive(Clone, Default)]
pub struct Slots(Arc<Inner>);

/// A place held; dropping it frees the place.
pub struct Ticket {
    slots: Arc<Inner>,
    preset: PresetId,
    id: u64,
}

impl Drop for Ticket {
    fn drop(&mut self) {
        if let Ok(mut state) = self.slots.state.lock()
            && let Some(list) = state.held.get_mut(&self.preset)
        {
            list.retain(|h| h.id != self.id);
        }
        self.slots.freed.notify_waiters();
    }
}

/// A place in line; a cancelled job leaves the line with it.
struct InLine<'a> {
    of: &'a Inner,
    id: u64,
}

impl Drop for InLine<'_> {
    fn drop(&mut self) {
        if let Ok(mut state) = self.of.state.lock() {
            state.queued.retain(|w| w.id != self.id);
        }
        self.of.freed.notify_waiters();
    }
}

impl Slots {
    /// How long a waited task queues for a model before trying the next.
    pub const FUSE: Duration = Duration::from_secs(15);

    fn state(&self) -> Option<MutexGuard<'_, State>> {
        self.0.state.lock().ok()
    }

    /// Tasks `preset` runs now.
    pub fn in_use(&self, preset: PresetId) -> usize {
        let state = self.state();
        state.map_or(0, |s| s.held.get(&preset).map_or(0, Vec::len))
    }

    /// Tasks waiting for `preset`.
    pub fn queued(&self, preset: PresetId) -> usize {
        let Some(state) = self.state() else {
            return 0;
        };
        state.queued.iter().filter(|w| w.preset == preset).count()
    }

    /// Usable keys of `p`, if counted.
    pub fn lanes(&self, p: Provider) -> Option<u32> {
        self.state().and_then(|s| s.lanes.get(&p).copied())
    }

    /// Takes `p`'s count of usable keys; tasks in line see the new room.
    pub fn count(&self, p: Provider, lanes: u32) {
        if let Some(mut state) = self.state() {
            state.lanes.insert(p, lanes.max(1));
        }
        self.0.freed.notify_waiters();
    }

    /// Tasks `p` may run at once: At once per usable key, once counted.
    pub fn room(&self, p: &ModelPreset) -> usize {
        let lanes = match p.provider.takes_keys() {
            true => self.lanes(p.provider).unwrap_or(1),
            false => 1,
        };
        let room = u32::from(p.at_once).saturating_mul(lanes).max(1);
        usize::try_from(room).unwrap_or(usize::MAX)
    }

    /// Whether a task the reader waits on is in line for `preset`.
    pub fn waited_for(&self, preset: PresetId) -> bool {
        let state = self.state();
        state.is_some_and(|s| s.waiting(preset, Class::Waited))
    }

    /// Tasks that waited behind another since the last call.
    pub fn news(&self) -> Vec<Queued> {
        self.state()
            .map(|mut s| std::mem::take(&mut s.news))
            .unwrap_or_default()
    }

    /// Every task on every model: those running, then the line in order.
    pub(crate) fn places(&self) -> Vec<Place> {
        let Some(state) = self.state() else {
            return Vec::new();
        };
        let mut places = Vec::new();
        for (preset, list) in &state.held {
            for held in list {
                places.push(Place {
                    preset: *preset,
                    task: held.task,
                    one: held.one,
                    running: true,
                    since: held.since,
                });
            }
        }
        places.sort_by_key(|p| p.since);
        let mut line: Vec<&Wait> = state.queued.iter().collect();
        line.sort_by_key(|w| (w.class, w.id));
        for w in line {
            places.push(Place {
                preset: w.preset,
                task: w.task,
                one: w.one,
                running: false,
                since: w.since,
            });
        }
        places
    }

    fn admit(
        &self,
        state: &mut State,
        preset: PresetId,
        id: u64,
        (task, one): (TaskId, bool),
    ) -> Ticket {
        let since = Instant::now();
        state.held.entry(preset).or_default().push(Held {
            id,
            task,
            one,
            since,
        });
        Ticket {
            slots: Arc::clone(&self.0),
            preset,
            id,
        }
    }

    /// A place now, if `p` has room and no one is in line before `who`.
    pub fn try_take(&self, p: &ModelPreset, who: impl Into<Asker>) -> Option<Ticket> {
        let Asker { task, class, one } = who.into();
        let room = self.room(p);
        let mut state = self.state()?;
        if state.waiting(p.id, class) || !state.fits(p.id, class, room) {
            return None;
        }
        let id = state.id();
        Some(self.admit(&mut state, p.id, id, (task, one)))
    }

    /// A place on `p` at `who`'s turn; none if `fuse` runs out first.
    ///
    /// `queued` hears how many are ahead when the task joins the line.
    pub async fn take(
        &self,
        p: &ModelPreset,
        who: impl Into<Asker>,
        fuse: Option<Duration>,
        queued: &(dyn Fn(usize) + Sync),
    ) -> Option<Ticket> {
        let who = who.into();
        let deadline = fuse.map(|f| tokio::time::Instant::now() + f);
        let mut line: Option<InLine<'_>> = None;
        loop {
            let freed = self.0.freed.notified();
            tokio::pin!(freed);
            freed.as_mut().enable();
            match self.look(p, who, line.as_ref().map(|l| l.id))? {
                Turn::In(ticket) => return Some(ticket),
                Turn::Joined(id, ahead) => {
                    line = Some(InLine { of: &self.0, id });
                    queued(ahead);
                }
                Turn::Waits => {}
            }
            match deadline {
                Some(at) => tokio::time::timeout_at(at, freed).await.ok()?,
                None => freed.await,
            }
        }
    }

    /// One look at `p`'s line for `who`, in line as `id` if it is.
    fn look(&self, p: &ModelPreset, who: Asker, id: Option<u64>) -> Option<Turn> {
        let (room, Asker { task, class, one }) = (self.room(p), who);
        let mut state = self.state()?;
        let turn = match id {
            Some(id) => state.first(p.id, id),
            None => !state.waiting(p.id, class),
        };
        if turn && state.fits(p.id, class, room) {
            let id = id.unwrap_or_else(|| state.id());
            state.queued.retain(|w| w.id != id);
            return Some(Turn::In(self.admit(&mut state, p.id, id, (task, one))));
        }
        if id.is_some() {
            return Some(Turn::Waits);
        }
        let (id, ahead) = self.join(&mut state, p, who, room);
        Some(Turn::Joined(id, ahead))
    }

    /// Puts `who` in line; its id, and how many run or wait before it.
    fn join(&self, state: &mut State, p: &ModelPreset, who: Asker, room: usize) -> (u64, usize) {
        let (id, Asker { task, class, one }) = (state.id(), who);
        let none = Vec::new();
        let held = state.held.get(&p.id).unwrap_or(&none);
        let other = held.iter().map(|h| h.task).find(|t| *t != task);
        let before = state.queued.iter();
        let before = before.filter(|w| w.preset == p.id && w.class <= class);
        let ahead = held.len() + before.count();
        state.queued.push(Wait {
            id,
            preset: p.id,
            task,
            class,
            one,
            since: Instant::now(),
        });
        // A task behind its own kind is no news; another task's is.
        if let Some(behind) = other {
            let model = p.title();
            let news = Queued {
                task,
                model,
                room,
                behind,
            };
            if !state.news.contains(&news) {
                state.news.push(news);
            }
        }
        (id, ahead)
    }
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    use std::sync::Mutex;

    use super::*;
    use crate::backend::block;

    fn model(at_once: u8) -> ModelPreset {
        ModelPreset {
            id: PresetId(1),
            name: "Fast".into(),
            provider: Provider::Ollama,
            at_once,
            ..ModelPreset::default()
        }
    }

    #[test]
    fn a_full_model_turns_try_away_and_a_dropped_ticket_frees_it() {
        let (slots, p) = (Slots::default(), model(1));
        let first = slots.try_take(&p, TaskId::Explain);
        assert!(first.is_some());
        assert!(slots.try_take(&p, TaskId::Explain).is_none());
        let other = ModelPreset {
            id: PresetId(2),
            ..model(1)
        };
        assert!(slots.try_take(&other, TaskId::Explain).is_some());
        assert_eq!(slots.in_use(p.id), 1);
        drop(first);
        assert_eq!(slots.in_use(p.id), 0);
        let two = model(2);
        let held: Vec<_> = (0..3)
            .filter_map(|_| slots.try_take(&two, TaskId::Explain))
            .collect();
        assert_eq!(held.len(), 2, "room for two holds two");
    }

    #[test]
    fn a_place_says_whether_its_request_carries_one_card() {
        let (slots, p) = (Slots::default(), model(3));
        let one = Asker {
            task: TaskId::StudyCards,
            class: Class::Ahead,
            one: true,
        };
        let back = slots.try_take(&p, one);
        let deck = slots.try_take(&p, TaskId::StudyCards);
        assert!(back.is_some() && deck.is_some());
        let places = slots.places();
        assert_eq!(places.len(), 2);
        assert_eq!(places.iter().filter(|p| p.one).count(), 1, "one of two");
    }

    #[test]
    fn work_made_ahead_leaves_the_last_place_free() {
        let (slots, p) = (Slots::default(), model(2));
        let deck = slots.try_take(&p, TaskId::StudyCards);
        assert!(deck.is_some());
        assert!(slots.try_take(&p, TaskId::Organize).is_none());
        assert!(slots.try_take(&p, TaskId::Explain).is_some());
        // With room for one, it takes the only place.
        let one = ModelPreset {
            id: PresetId(3),
            ..model(1)
        };
        assert!(slots.try_take(&one, TaskId::StudyCards).is_some());
    }

    #[test]
    fn the_reader_s_task_goes_first_then_arrival() {
        let (slots, p) = (Slots::default(), model(1));
        let held = slots.try_take(&p, TaskId::Organize);
        let order = std::sync::Arc::new(Mutex::new(Vec::new()));
        block(async {
            let mut jobs = Vec::new();
            for task in [TaskId::StudyCards, TaskId::Organize, TaskId::Explain] {
                let (slots, p, order) = (slots.clone(), p.clone(), order.clone());
                jobs.push(tokio::spawn(async move {
                    let ticket = slots.take(&p, task, None, &|_| {}).await;
                    order.lock().unwrap().push(task);
                    drop(ticket);
                }));
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
            assert_eq!(slots.queued(p.id), 3, "all three wait");
            assert!(slots.waited_for(p.id), "Explain is in line");
            drop(held);
            for job in jobs {
                job.await.unwrap();
            }
        });
        let order = order.lock().unwrap().clone();
        let first = [TaskId::Explain, TaskId::StudyCards, TaskId::Organize];
        assert_eq!(order, first);
    }

    #[test]
    fn a_class_the_reader_picked_decides_the_order() {
        let (slots, p) = (Slots::default(), model(1));
        let held = slots.try_take(&p, TaskId::Explain);
        let order = std::sync::Arc::new(Mutex::new(Vec::new()));
        let soon = Asker {
            task: TaskId::Organize,
            class: Class::Waited,
            one: false,
        };
        let later = Asker {
            task: TaskId::Explain,
            class: Class::Ahead,
            one: false,
        };
        block(async {
            let mut jobs = Vec::new();
            for who in [later, soon] {
                let (slots, p, order) = (slots.clone(), p.clone(), order.clone());
                jobs.push(tokio::spawn(async move {
                    let ticket = slots.take(&p, who, None, &|_| {}).await;
                    order.lock().unwrap().push(who.task);
                    drop(ticket);
                }));
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
            assert!(
                slots.waited_for(p.id),
                "the organizer, picked Right away, waits"
            );
            drop(held);
            for job in jobs {
                job.await.unwrap();
            }
        });
        let order = order.lock().unwrap().clone();
        assert_eq!(order, [TaskId::Organize, TaskId::Explain]);
    }

    #[test]
    fn a_fuse_gives_up_and_leaves_the_line() {
        let (slots, p) = (Slots::default(), model(1));
        let _held = slots.try_take(&p, TaskId::Explain);
        let ahead = Mutex::new(None);
        let fuse = Some(Duration::from_millis(50));
        let say = |n| *ahead.lock().unwrap() = Some(n);
        let got = block(slots.take(&p, TaskId::StudyJudge, fuse, &say));
        assert!(got.is_none());
        assert_eq!(*ahead.lock().unwrap(), Some(1), "one runs before it");
        assert_eq!(slots.queued(p.id), 0, "it left the line");
    }

    #[test]
    fn waiting_behind_another_task_is_news_and_behind_its_own_is_not() {
        let (slots, p) = (Slots::default(), model(1));
        let held = slots.try_take(&p, TaskId::StudyCards);
        let fuse = Some(Duration::from_millis(10));
        let _ = block(slots.take(&p, TaskId::StudyCards, fuse, &|_| {}));
        assert!(slots.news().is_empty(), "a deck behind a deck");
        let _ = block(slots.take(&p, TaskId::Explain, fuse, &|_| {}));
        let news = slots.news();
        assert_eq!(news.len(), 1);
        let said = news[0].said();
        let told = "“Fast” is writing study cards and runs 1 task at a time. \
            Explaining a word starts when it's free.";
        assert_eq!(said, told);
        assert!(slots.news().is_empty(), "taken once");
        drop(held);
    }

    #[test]
    fn room_is_at_once_per_usable_key_once_counted() {
        let slots = Slots::default();
        let keyed = ModelPreset {
            provider: Provider::Custom,
            ..model(2)
        };
        assert_eq!(slots.room(&keyed), 2, "one lane until counted");
        slots.count(Provider::Custom, 3);
        assert_eq!(slots.room(&keyed), 6);
        slots.count(Provider::Ollama, 3);
        assert_eq!(slots.room(&model(2)), 2, "a keyless server has one lane");
    }
}
