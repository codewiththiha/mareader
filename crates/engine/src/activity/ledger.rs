//! Tracks completed jobs after their owners drop them.
//!
//! Every frame reconciles active and landed jobs, choosing toasts. A line that
//! ends stays ten seconds — five behind the field — then fades over `OUTRO`.

use std::collections::{BTreeMap, BTreeSet};

use super::{Activity, Ending, Key, Stage};

/// Seconds every AI line stays once it ends, whatever it says.
pub const LANDED: f64 = 10.0;
/// Seconds a background line stays: long enough to read, then gone.
///
/// The work done behind the field has nothing to open, so its line carries no
/// *View*: it says what became of the work, then clears itself.
pub const BACKGROUND: f64 = 5.0;
/// The most landed jobs kept waiting to be seen; the oldest goes first.
const KEPT: usize = 3;
/// Seconds a line takes to fade out once it is let go.
///
/// Every way out is the same way out: seen, dismissed, stopped, quietly done,
/// or culled for the count. A line never blinks away.
pub const OUTRO: f64 = 0.4;

/// How a gone job ended, as its owner says.
type EndingFn<'a> = &'a dyn Fn(&Activity) -> Ending;
/// Whether a job's result is in view.
type InViewFn<'a> = &'a dyn Fn(Key) -> bool;

/// How a job in the stack stands: going on, or one of the ways it ends.
///
/// `Stopped` is the reader's own doing and says so; `Gone` ended with nothing
/// of its own to say, and fades as it stood.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    Going,
    Done,
    Failed,
    Stopped,
    Gone,
}

/// How far along a line is: one state, not a flag beside another.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Life {
    /// The job runs, and its line says what it does.
    Going,
    /// It ended as `end` at `at`, and keeps its line for that end's life.
    Ended { end: End, at: f64 },
    /// It is going: from `at` it fades for `OUTRO`, then it is not.
    Leaving { end: End, at: f64 },
}

/// One line of the stack, and how far along its life it is.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub activity: Activity,
    life: Life,
    /// When the job first showed, so going lines keep their start order.
    born: u64,
    /// Its own visual was in view at every update, so its line never showed.
    hidden: bool,
}

impl Row {
    /// A line for `activity`, ended as `end` at `now`, saying what it says.
    pub fn ended(activity: Activity, end: End, now: f64) -> Self {
        let life = Life::Ended { end, at: now };
        let mut row = Self {
            activity,
            life,
            born: 0,
            hidden: false,
        };
        row.say_it();
        row
    }

    /// What became of the job: `Going` while it runs.
    pub fn end(&self) -> End {
        match self.life {
            Life::Going => End::Going,
            Life::Ended { end, .. } | Life::Leaving { end, .. } => end,
        }
    }

    /// How long it stays once ended, or `None` while it goes on.
    pub fn life(&self) -> Option<f64> {
        match self.life {
            Life::Going => None,
            Life::Ended { end, .. } => self.stays(end),
            Life::Leaving { .. } => None,
        }
    }

    /// How long a line ending as `end` stays: a stop or a quiet go, not at all.
    fn stays(&self, end: End) -> Option<f64> {
        match end {
            End::Stopped | End::Gone => None,
            _ if self.background() => Some(BACKGROUND),
            _ => Some(LANDED),
        }
    }

    /// Whether it is a status line of the work done behind the field.
    pub fn background(&self) -> bool {
        self.activity.key.kind().helper()
    }

    /// Whether its line never showed: its own visual was in view throughout.
    pub fn hidden(&self) -> bool {
        self.hidden
    }

    /// Whether it goes by itself once it has lingered, or is going now.
    pub fn lingers(&self) -> bool {
        match self.life {
            Life::Going => false,
            Life::Ended { end, .. } => self.stays(end).is_some(),
            Life::Leaving { .. } => true,
        }
    }

    /// Whether it is on its way out, fading.
    pub fn going(&self) -> bool {
        matches!(self.life, Life::Leaving { .. })
    }

    /// Seconds before it goes, its own life or its fade, whichever is first.
    pub fn left(&self, now: f64) -> Option<f64> {
        let left = match self.life {
            Life::Going => None,
            Life::Ended { end, at } => self.stays(end).map(|stay| stay - (now - at)),
            Life::Leaving { at, .. } => Some(OUTRO - (now - at)),
        };
        left.map(|left| left.max(0.0))
    }

    /// Lets it go: it fades for `OUTRO` from `now`, then it is not.
    fn leave(&mut self, now: f64) {
        self.life = match self.life {
            Life::Ended { end, .. } => Life::Leaving { end, at: now },
            _ => self.life,
        };
    }

    /// Says what its ending says, once, so no frame writes it again.
    fn say_it(&mut self) {
        let said = match self.life {
            Life::Ended { end: End::Done, .. } => self.activity.done_said(),
            Life::Leaving {
                end: End::Stopped, ..
            } => self.activity.stopped_said(),
            _ => return,
        };
        self.activity.said = said;
    }

    /// A hovered line keeps a second of its stay: its clock slides to suit.
    fn hold_at(&mut self, now: f64) {
        if let Life::Ended { end, at } = self.life
            && let Some(stay) = self.stays(end)
        {
            let at = at.max(now - stay + 1.0);
            self.life = Life::Ended { end, at };
        }
    }
}

/// What a frame brought that a toast says.
#[derive(Clone, Debug, PartialEq)]
pub enum News {
    Failed(Activity),
    Stopped(Activity),
}

/// The jobs seen last frame, and the ended ones still shown.
#[derive(Default)]
pub struct Ledger {
    live: BTreeMap<Key, Row>,
    ended: Vec<Row>,
    /// The next start number, so going lines keep first-seen order.
    next: u64,
}

impl Ledger {
    /// Takes this frame's jobs at `now`; `ending` says how a job gone ended,
    /// `in_view` whether its result is in view.
    pub fn update(
        &mut self,
        jobs: Vec<Activity>,
        (ending, in_view): (EndingFn<'_>, InViewFn<'_>),
        now: f64,
    ) -> Vec<News> {
        let mut news = Vec::new();
        let mut live = BTreeMap::new();
        for activity in jobs {
            let was = self.live.remove(&activity.key);
            let failed = activity.stage == Stage::Failed;
            let new = was.as_ref().is_none_or(|row| row.end() != End::Failed);
            if failed && new && !activity.told {
                news.push(News::Failed(activity.clone()));
            }
            let life = match (&was, failed) {
                (Some(row), true) if row.end() == End::Failed => row.life,
                (_, true) => Life::Ended {
                    end: End::Failed,
                    at: now,
                },
                (_, false) => Life::Going,
            };
            let born = match &was {
                Some(row) => row.born,
                None => {
                    let born = self.next;
                    self.next += 1;
                    born
                }
            };
            let hidden = match &was {
                Some(row) => row.hidden && in_view(activity.key),
                None => in_view(activity.key),
            };
            live.insert(
                activity.key,
                Row {
                    activity,
                    life,
                    born,
                    hidden,
                },
            );
        }
        // One pass, not one per job: a job back takes its line with it.
        let back: BTreeSet<&Key> = live.keys().collect();
        self.ended.retain(|row| !back.contains(&row.activity.key));
        for (key, row) in std::mem::replace(&mut self.live, live) {
            if row.end() != End::Failed {
                let gone = ending(&row.activity);
                self.gone(row, (gone, in_view(key)), (now, &mut news));
            }
        }
        self.trim(now);
        news
    }

    /// A job gone from the list: a line for how it ended, and its news.
    fn gone(
        &mut self,
        mut row: Row,
        (ending, seen): (Ending, bool),
        (now, news): (f64, &mut Vec<News>),
    ) {
        let life = match ending {
            // A background line says what became of the work, and goes.
            Ending::Quiet if row.background() => Life::Ended {
                end: End::Done,
                at: now,
            },
            // Gone without a word of its own: it fades as it stood.
            Ending::Quiet => Life::Leaving {
                end: End::Gone,
                at: now,
            },
            Ending::Stopped => {
                news.push(News::Stopped(row.activity.clone()));
                Life::Leaving {
                    end: End::Stopped,
                    at: now,
                }
            }
            // Read where it was written: no line to keep, but no blink either.
            Ending::Landed if row.activity.keeps && seen => Life::Leaving {
                end: End::Gone,
                at: now,
            },
            Ending::Landed => Life::Ended {
                end: End::Done,
                at: now,
            },
            Ending::Failed => {
                row.activity.said = row.activity.failed_said();
                // A helper's failure is its line: it was never asked to toast.
                if !row.activity.told && !row.background() {
                    news.push(News::Failed(row.activity.clone()));
                }
                Life::Ended {
                    end: End::Failed,
                    at: now,
                }
            }
        };
        // Never on screen, nothing to fade: its visual showed the whole run.
        let unseen = row.hidden
            && matches!(
                life,
                Life::Leaving {
                    end: End::Gone | End::Stopped,
                    ..
                }
            );
        if unseen {
            return;
        }
        row.life = life;
        row.say_it();
        self.ended.push(row);
    }

    /// Every line at `now`: what goes on in start order, then what ended
    /// in ending order; a failure its owner keeps shows while it lingers.
    pub fn each(&self, now: f64) -> Vec<&Row> {
        let up = |row: &Row| row.left(now).is_none_or(|left| left > 0.0);
        let mut going: Vec<&Row> = self.live.values().filter(|row| up(row)).collect();
        going.sort_by_key(|row| row.born);
        going.extend(self.ended.iter().filter(|row| up(row)));
        going
    }

    /// The stack's lines at `now`, oldest first: the same lines, gathered.
    pub fn rows(&self, now: f64) -> Vec<&Row> {
        self.each(now)
    }

    /// The landed job's result was seen: its line fades out and goes.
    pub fn saw(&mut self, key: Key, now: f64) {
        let rows = self.ended.iter_mut().filter(|row| row.activity.key == key);
        for row in rows {
            row.leave(now);
        }
    }

    /// Whether a line is fading out this frame, so frames keep coming.
    pub fn fading(&self, now: f64) -> bool {
        let fading = |row: &Row| row.left(now).is_some_and(|left| left <= OUTRO);
        self.live.values().chain(&self.ended).any(fading)
    }

    /// Whether any line goes by itself soon, so frames keep coming.
    pub fn waiting(&self) -> bool {
        self.live.values().chain(&self.ended).any(Row::lingers)
    }

    /// A job that ended between frames, as its owner tells: its line at `now`.
    pub fn land(&mut self, activity: Activity, end: End, now: f64) {
        self.ended.retain(|row| row.activity.key != activity.key);
        let mut row = Row::ended(activity, end, now);
        row.born = self.next;
        self.next += 1;
        self.ended.push(row);
        self.trim(now);
    }

    /// Dismisses an ended line; a failure still owned stays out of sight.
    ///
    /// Its `Leaving` rides across frames in `update`, as long as the job still
    /// fails: the line it dismissed does not come back.
    pub fn dismiss(&mut self, key: Key, now: f64) {
        self.saw(key, now);
        let live = self
            .live
            .values_mut()
            .filter(|row| row.end() == End::Failed);
        for row in live.filter(|row| row.activity.key == key) {
            row.leave(now);
        }
    }

    /// Holds a lingering line where it stands, as while hovered.
    pub fn hold(&mut self, key: Key, now: f64) {
        let rows = self.live.values_mut().chain(self.ended.iter_mut());
        for row in rows.filter(|r| r.activity.key == key) {
            row.hold_at(now);
        }
    }

    /// Lets ended lines go once their time is up; keeps a few landed ones.
    ///
    /// One over the count fades out, as every line does; one that was never
    /// painted — it landed this same frame — goes at once, unseen.
    fn trim(&mut self, now: f64) {
        self.ended
            .retain(|row| row.left(now).is_none_or(|left| left > 0.0));
        let landed = |row: &&Row| row.end() == End::Done && !row.going();
        let mut over = self
            .ended
            .iter()
            .filter(landed)
            .count()
            .saturating_sub(KEPT);
        let mut gone = Vec::new();
        for (at, row) in self.ended.iter_mut().enumerate() {
            if over == 0 {
                break;
            }
            if row.end() != End::Done || row.going() {
                continue;
            }
            over -= 1;
            match row.life {
                // It landed this same frame, unseen: it goes at once.
                Life::Ended { at: ended, .. } if ended >= now || row.hidden => gone.push(at),
                // It was on screen: it fades, as every line does.
                _ => row.leave(now),
            }
        }
        for at in gone.into_iter().rev() {
            self.ended.remove(at);
        }
    }
}

#[cfg(test)]
mod tests {
    use mareader_settings::TaskId;
    use mareader_workspace::PaneId;

    use super::*;

    fn job(from: usize, stage: Stage, keeps: bool) -> Activity {
        Activity {
            key: Key::Cards {
                pane: PaneId(1),
                from,
            },
            task: Some(TaskId::StudyCards),
            said: String::new(),
            range: format!("page {from}"),
            page: from,
            keeps,
            told: false,
            asks: false,
            stoppable: true,
            target: None,
            stage,
        }
    }

    /// The work done behind a recall's field: a background line.
    fn warm(from: usize) -> Activity {
        Activity {
            key: Key::Warm {
                pane: PaneId(1),
                page: from,
                at: 0,
            },
            ..job(from, Stage::Running(None), false)
        }
    }

    const YES: &dyn Fn(&Activity) -> Ending = &|_| Ending::Landed;
    const QUIET: &dyn Fn(&Activity) -> Ending = &|_| Ending::Quiet;
    const STOPPED: &dyn Fn(&Activity) -> Ending = &|_| Ending::Stopped;
    const SEEN: &dyn Fn(Key) -> bool = &|_| true;
    const NO: &dyn Fn(Key) -> bool = &|_| false;

    fn ends(ledger: &Ledger, now: f64) -> Vec<End> {
        ledger.rows(now).iter().map(|row| row.end()).collect()
    }

    fn pages(ledger: &Ledger, now: f64) -> Vec<usize> {
        ledger
            .rows(now)
            .iter()
            .map(|row| row.activity.page)
            .collect()
    }

    #[test]
    fn going_lines_keep_the_order_they_first_showed() {
        let mut ledger = Ledger::default();
        let first = job(1, Stage::Queued, true);
        let second = job(2, Stage::Queued, true);
        ledger.update(vec![first.clone(), second.clone()], (YES, NO), 0.0);
        ledger.update(vec![second, first], (YES, NO), 1.0);
        assert_eq!(pages(&ledger, 1.0), [1, 2], "start order, not list order");
    }

    #[test]
    fn a_landed_answer_keeps_its_line_ten_seconds() {
        let mut ledger = Ledger::default();
        let going = job(4, Stage::Running(Some(0.5)), true);
        assert!(ledger.update(vec![going], (YES, SEEN), 0.0).is_empty());
        assert_eq!(ends(&ledger, 0.0), [End::Going]);
        assert!(ledger.update(Vec::new(), (YES, NO), 1.0).is_empty());
        assert_eq!(ends(&ledger, 10.5), [End::Done], "long enough for View");
        assert!(ledger.rows(11.5).is_empty(), "then it goes unseen");
    }

    /// One rule for every indicator: ten seconds once it ends, whether it
    /// landed, failed or had nothing to keep.
    #[test]
    fn every_line_that_ends_keeps_ten_seconds() {
        let failed: &dyn Fn(&Activity) -> Ending = &|_| Ending::Failed;
        for (keeps, ending) in [(true, YES), (false, YES), (true, failed), (false, failed)] {
            let mut ledger = Ledger::default();
            let going = job(4, Stage::Queued, keeps);
            ledger.update(vec![going], (YES, NO), 0.0);
            ledger.update(Vec::new(), (ending, NO), 1.0);
            assert!(
                !ledger.rows(10.5).is_empty(),
                "keeps: {keeps} — gone before its ten seconds"
            );
            assert!(ledger.rows(11.5).is_empty(), "keeps: {keeps} — still there");
        }
    }

    /// A background line is a status, not a job: five seconds, then gone.
    #[test]
    fn a_background_line_says_its_status_for_five_seconds() {
        let mut ledger = Ledger::default();
        let quiet = (QUIET, NO);
        ledger.update(vec![warm(4)], quiet, 0.0);
        assert!(ledger.update(Vec::new(), quiet, 1.0).is_empty());
        assert_eq!(ends(&ledger, 1.1), [End::Done], "it says what became of it");
        assert_eq!(
            ledger.rows(1.1)[0].life(),
            Some(BACKGROUND),
            "five seconds of status, and no View"
        );
        assert!(
            !ledger.rows(5.5).is_empty(),
            "there four and a half seconds on"
        );
        assert!(ledger.rows(6.5).is_empty(), "then it clears itself");
        // Stopped from the corner, it says so and goes without a line.
        let mut ledger = Ledger::default();
        ledger.update(vec![warm(4)], (STOPPED, NO), 0.0);
        assert!(ledger.rows(0.1)[0].background(), "a helper, plainly so");
        ledger.update(Vec::new(), (STOPPED, NO), 0.1);
        assert!(ledger.rows(0.6).is_empty(), "and stopped, it simply goes");
    }

    #[test]
    fn a_landed_line_seen_fades_out() {
        let mut ledger = Ledger::default();
        let waiting = job(4, Stage::Queued, true);
        ledger.update(vec![waiting.clone()], (YES, NO), 0.0);
        ledger.update(Vec::new(), (YES, NO), 1.0);
        assert_eq!(ends(&ledger, 1.0), [End::Done]);
        ledger.saw(waiting.key, 2.0);
        assert_eq!(ends(&ledger, 2.0), [End::Done], "nothing is left to view");
        let left = ledger.rows(2.2)[0].left(2.2).expect("on its way out");
        assert!(left > 0.0 && left < OUTRO, "fading, not blinking: {left}");
        assert!(ledger.fading(2.2), "and its frames come");
        assert!(ledger.rows(2.5).is_empty(), "gone once it has faded");
    }

    #[test]
    fn a_job_landing_in_view_never_shows() {
        let mut ledger = Ledger::default();
        ledger.update(vec![job(4, Stage::Queued, true)], (YES, SEEN), 0.0);
        ledger.update(Vec::new(), (YES, SEEN), 1.0);
        assert!(ledger.rows(1.0).is_empty(), "never on screen, never a fade");
        assert!(ledger.rows(1.1).is_empty(), "and no ghost ring after it");
    }

    /// On screen while it ran, landing in view still fades: no blink.
    #[test]
    fn a_line_on_screen_landing_in_view_fades() {
        let mut ledger = Ledger::default();
        ledger.update(vec![job(4, Stage::Queued, true)], (YES, NO), 0.0);
        ledger.update(Vec::new(), (YES, SEEN), 1.0);
        assert_eq!(ends(&ledger, 1.1), [End::Gone], "its ring fades out");
        assert!(ledger.rows(1.5).is_empty(), "then goes");
    }

    /// A quiet job its own visual showed throughout leaves nothing behind.
    #[test]
    fn a_quiet_job_seen_throughout_leaves_nothing() {
        let mut ledger = Ledger::default();
        let quiet = (QUIET, SEEN);
        ledger.update(vec![job(4, Stage::Running(None), false)], quiet, 0.0);
        ledger.update(Vec::new(), quiet, 1.0);
        assert!(ledger.rows(1.1).is_empty(), "no fade of a line never shown");
    }

    #[test]
    fn a_job_gone_quietly_still_fades() {
        let mut ledger = Ledger::default();
        let helper = job(4, Stage::Running(None), false);
        ledger.update(vec![helper], (QUIET, NO), 0.0);
        assert!(
            ledger.update(Vec::new(), (QUIET, NO), 1.0).is_empty(),
            "no line of its own, and no toast"
        );
        assert_eq!(ends(&ledger, 1.1), [End::Gone], "its ring fades out");
        assert!(ledger.rows(1.5).is_empty(), "then goes");
    }

    #[test]
    fn a_landed_line_over_the_count_fades_out() {
        let mut ledger = Ledger::default();
        let muted = (0..3).map(|n| job(n, Stage::Queued, true)).collect();
        ledger.update(muted, (YES, NO), 0.0);
        ledger.update(Vec::new(), (YES, NO), 1.0);
        assert_eq!(pages(&ledger, 1.0), [0, 1, 2], "three show");
        // A fourth lands later: the oldest was on screen, so it fades.
        ledger.update(vec![job(9, Stage::Queued, true)], (YES, NO), 2.0);
        ledger.update(Vec::new(), (YES, NO), 3.0);
        assert_eq!(
            pages(&ledger, 3.0),
            [0, 1, 2, 9],
            "all four, the oldest out"
        );
        assert!(ledger.rows(3.0)[0].going(), "and nothing left to press");
        assert_eq!(pages(&ledger, 3.5), [1, 2, 9], "then it goes");
    }

    #[test]
    fn a_quick_ready_and_a_failure_keep_their_ten_then_go() {
        let mut ledger = Ledger::default();
        let jobs = vec![job(4, Stage::Queued, false), job(7, Stage::Queued, false)];
        ledger.update(jobs, (YES, NO), 0.0);
        let failed = vec![job(7, Stage::Failed, false)];
        let news = ledger.update(failed.clone(), (YES, NO), 1.0);
        assert_eq!(news, [News::Failed(job(7, Stage::Failed, false))]);
        assert_eq!(ends(&ledger, 1.0), [End::Failed, End::Done]);
        assert!(
            ledger.update(failed.clone(), (YES, NO), 2.0).is_empty(),
            "said once"
        );
        ledger.update(failed, (YES, NO), 10.5);
        assert!(ledger.rows(11.6).is_empty(), "both went after their ten");
    }

    #[test]
    fn a_hover_holds_a_lingering_line() {
        let mut ledger = Ledger::default();
        let failed = vec![job(7, Stage::Failed, false)];
        ledger.update(failed.clone(), (YES, NO), 0.0);
        ledger.hold(failed[0].key, 2.8);
        ledger.update(failed, (YES, NO), 3.5);
        assert_eq!(ends(&ledger, 3.5), [End::Failed]);
    }

    /// Cancelled from its own view: told once, but nothing fades.
    #[test]
    fn a_cancel_seen_throughout_never_fades() {
        let mut ledger = Ledger::default();
        ledger.update(
            vec![job(4, Stage::Running(Some(0.5)), true)],
            (STOPPED, SEEN),
            0.0,
        );
        let news = ledger.update(Vec::new(), (STOPPED, SEEN), 1.0);
        assert_eq!(
            news,
            [News::Stopped(job(4, Stage::Running(Some(0.5)), true))],
            "the stop is still told"
        );
        assert!(ledger.rows(1.1).is_empty(), "never on screen, never a fade");
    }

    #[test]
    fn a_job_gone_unlanded_was_stopped() {
        let mut ledger = Ledger::default();
        ledger.update(vec![job(4, Stage::Queued, true)], (YES, NO), 0.0);
        let news = ledger.update(Vec::new(), (STOPPED, NO), 1.0);
        assert_eq!(news, [News::Stopped(job(4, Stage::Queued, true))]);
        assert_eq!(ends(&ledger, 1.1), [End::Stopped], "on its way out");
        assert_eq!(
            ledger.rows(1.1)[0].life(),
            None,
            "a stop has no ten seconds: it fades and goes"
        );
        assert!(ledger.rows(1.5).is_empty());
    }

    /// A failure the owner still holds stays out of sight once dismissed.
    #[test]
    fn a_dismissed_failure_stays_hidden_while_it_still_fails() {
        let mut ledger = Ledger::default();
        let failed = vec![job(7, Stage::Failed, false)];
        ledger.update(failed.clone(), (YES, NO), 0.0);
        assert_eq!(ends(&ledger, 0.1), [End::Failed], "red while it stands");
        ledger.dismiss(failed[0].key, 0.2);
        assert!(
            ledger.update(failed.clone(), (YES, NO), 0.3).is_empty(),
            "nothing said twice"
        );
        assert!(ledger.rows(0.7).is_empty(), "it fades and is gone");
        assert!(
            ledger.update(failed, (YES, NO), 4.0).is_empty(),
            "the owner still holds it"
        );
        assert!(
            ledger.rows(4.0).is_empty(),
            "and it stays out of sight, not back on the stack"
        );
    }

    #[test]
    fn only_a_few_landed_lines_show() {
        let mut ledger = Ledger::default();
        let jobs = (0..5).map(|n| job(n, Stage::Queued, true)).collect();
        ledger.update(jobs, (YES, NO), 0.0);
        ledger.update(Vec::new(), (YES, NO), 1.0);
        let pages: Vec<_> = ledger.rows(1.0).iter().map(|r| r.activity.page).collect();
        assert_eq!(pages, [2, 3, 4], "the oldest went first");
    }

    #[test]
    fn an_owner_that_tells_its_failure_gets_no_second_toast() {
        let mut ledger = Ledger::default();
        let told = Activity {
            told: true,
            asks: false,
            ..job(4, Stage::Running(None), true)
        };
        ledger.update(vec![told], (YES, NO), 0.0);
        let failed: &dyn Fn(&Activity) -> Ending = &|_| Ending::Failed;
        assert!(ledger.update(Vec::new(), (failed, NO), 1.0).is_empty());
        assert_eq!(ends(&ledger, 1.0), [End::Failed], "its line still says so");
        assert!(ledger.rows(11.6).is_empty());
    }
}
