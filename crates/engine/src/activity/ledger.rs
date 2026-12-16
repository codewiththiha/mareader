//! Tracks completed jobs after their owners drop them.
//!
//! Each frame reconciles active and landed jobs and chooses toasts. A landed
//! answer keeps its line five seconds, *View* beside it; a failure or a quick
//! *ready* keeps three. However a line ends — its time up, seen, dismissed,
//! stopped, quietly done, culled for the count — it fades out over `OUTRO`,
//! so the corner's ring never blinks away.

use std::collections::BTreeMap;

use super::{Activity, Ending, Key, Stage};

/// Seconds a failure, or a quick *ready*, stays in the stack.
pub const LINGER: f64 = 3.0;
/// Seconds a landed answer stays, long enough to press *View*.
pub const LANDED: f64 = 5.0;
/// The most landed jobs kept waiting to be seen; the oldest goes first.
const KEPT: usize = 3;
/// Seconds a line takes to fade out once it is let go.
///
/// Every way out is the same way out: seen, dismissed, stopped, quietly done,
/// or culled for the count. A line never blinks away.
pub const OUTRO: f64 = 0.4;

/// How a job in the stack stands: going on, or ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    Going,
    Done,
    Failed,
}

/// One line of the stack, and since when it stood so.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub activity: Activity,
    pub end: End,
    pub since: f64,
    /// When it was let go: it fades for `OUTRO` from there, then goes.
    pub leaving: Option<f64>,
}

impl Row {
    /// How long it stays once ended, or `None` while it goes on.
    pub fn life(&self) -> Option<f64> {
        match self.end {
            End::Going => None,
            End::Failed => Some(LINGER),
            End::Done if self.activity.keeps => Some(LANDED),
            End::Done => Some(LINGER),
        }
    }

    /// Whether it goes by itself once it has lingered, or is going now.
    pub fn lingers(&self) -> bool {
        self.life().is_some() || self.leaving.is_some()
    }

    /// Whether it is on its way out, fading.
    pub fn going(&self) -> bool {
        self.leaving.is_some()
    }

    /// Seconds before it goes, its own life or its fade, whichever ends first.
    pub fn left(&self, now: f64) -> Option<f64> {
        let life = self.life().map(|life| life - (now - self.since));
        let out = self.leaving.map(|at| OUTRO - (now - at));
        match (life, out) {
            (Some(life), Some(out)) => Some(life.min(out)),
            (life, out) => life.or(out),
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
}

impl Ledger {
    /// Takes this frame's jobs at `now`; `ending` says how a job gone ended,
    /// `seen` whether its result is in view.
    pub fn update(
        &mut self,
        jobs: Vec<Activity>,
        (ending, seen): (&dyn Fn(Key) -> Ending, &dyn Fn(Key) -> bool),
        now: f64,
    ) -> Vec<News> {
        let mut news = Vec::new();
        let mut live = BTreeMap::new();
        for activity in jobs {
            let was = self.live.remove(&activity.key);
            let failed = activity.stage == Stage::Failed;
            let end = if failed { End::Failed } else { End::Going };
            let since = match &was {
                Some(row) if row.end == end => row.since,
                _ => now,
            };
            let new = was.as_ref().is_none_or(|row| row.end != End::Failed);
            if failed && new && !activity.told {
                news.push(News::Failed(activity.clone()));
            }
            self.ended.retain(|row| row.activity.key != activity.key);
            live.insert(
                activity.key,
                Row {
                    activity,
                    end,
                    since,
                    leaving: None,
                },
            );
        }
        for (key, row) in std::mem::replace(&mut self.live, live) {
            if row.end != End::Failed {
                self.gone(row, (ending(key), seen(key)), (now, &mut news));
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
        let end = match ending {
            // Gone without a word of its own: it still fades out.
            Ending::Quiet => return self.leave(row, now),
            Ending::Stopped => {
                news.push(News::Stopped(row.activity.clone()));
                return self.leave(row, now);
            }
            // Read where it was written: no line to keep, but no blink either.
            Ending::Landed if row.activity.keeps && seen => return self.leave(row, now),
            Ending::Landed => End::Done,
            Ending::Failed => {
                row.activity.said = row.activity.failed_said();
                if !row.activity.told {
                    news.push(News::Failed(row.activity.clone()));
                }
                End::Failed
            }
        };
        self.ended.push(Row {
            end,
            since: now,
            ..row
        });
    }

    /// Lets `row` go: it fades for `OUTRO` and then goes.
    fn leave(&mut self, mut row: Row, now: f64) {
        row.leaving.get_or_insert(now);
        self.ended.push(row);
    }

    /// The stack's lines at `now`, oldest first: what goes on, then what
    /// ended; a failure its owner keeps shows only while it lingers.
    pub fn rows(&self, now: f64) -> Vec<&Row> {
        let up = |row: &&Row| row.left(now).is_none_or(|left| left > 0.0);
        self.live.values().chain(&self.ended).filter(up).collect()
    }

    /// The landed job's result was seen; its line fades out and goes.
    pub fn seen(&mut self, key: Key, now: f64) {
        let rows = self.ended.iter_mut().filter(|row| row.activity.key == key);
        for row in rows {
            row.leaving.get_or_insert(now);
        }
    }

    /// Whether a line is fading out this frame, so frames keep coming.
    pub fn fading(&self, now: f64) -> bool {
        self.rows(now)
            .iter()
            .any(|row| row.left(now).is_some_and(|left| left <= OUTRO))
    }

    /// A job that ended between frames, as its owner tells: its line at `now`.
    pub fn land(&mut self, activity: Activity, end: End, now: f64) {
        self.ended.retain(|row| row.activity.key != activity.key);
        let since = now;
        self.ended.push(Row {
            activity,
            end,
            since,
            leaving: None,
        });
        self.trim(now);
    }

    /// Dismisses an ended line; a failure still owned stays out of sight.
    pub fn dismiss(&mut self, key: Key, now: f64) {
        self.seen(key, now);
        if let Some(row) = self.live.get_mut(&key).filter(|r| r.end == End::Failed) {
            row.leaving.get_or_insert(now);
        }
    }

    /// Holds a lingering line where it stands, as while hovered.
    pub fn hold(&mut self, key: Key, now: f64) {
        let rows = self.live.values_mut().chain(self.ended.iter_mut());
        for row in rows.filter(|r| r.activity.key == key) {
            if let Some(life) = row.life() {
                row.since = row.since.max(now - life + 1.0);
            }
        }
    }

    /// Lets ended lines go once their time is up; keeps a few landed ones.
    ///
    /// One over the count fades out, as every line does; one that was never
    /// painted — it landed this same frame — goes at once, unseen.
    fn trim(&mut self, now: f64) {
        self.ended
            .retain(|row| row.left(now).is_none_or(|left| left > 0.0));
        let landed = |row: &&Row| row.end == End::Done && !row.going();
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
            if row.end != End::Done || row.going() {
                continue;
            }
            over -= 1;
            if row.since < now {
                row.leaving.get_or_insert(now);
            } else {
                gone.push(at);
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
            task: TaskId::StudyCards,
            said: String::new(),
            range: format!("page {from}"),
            page: from,
            keeps,
            told: false,
            asks: false,
            stage,
        }
    }

    const YES: &dyn Fn(Key) -> Ending = &|_| Ending::Landed;
    const QUIET: &dyn Fn(Key) -> Ending = &|_| Ending::Quiet;
    const STOPPED: &dyn Fn(Key) -> Ending = &|_| Ending::Stopped;
    const SEEN: &dyn Fn(Key) -> bool = &|_| true;
    const NO: &dyn Fn(Key) -> bool = &|_| false;

    fn ends(ledger: &Ledger, now: f64) -> Vec<End> {
        ledger.rows(now).iter().map(|row| row.end).collect()
    }

    fn pages(ledger: &Ledger, now: f64) -> Vec<usize> {
        ledger
            .rows(now)
            .iter()
            .map(|row| row.activity.page)
            .collect()
    }

    #[test]
    fn a_landed_answer_keeps_its_line_five_seconds() {
        let mut ledger = Ledger::default();
        let going = job(4, Stage::Running(Some(0.5)), true);
        assert!(ledger.update(vec![going], (YES, SEEN), 0.0).is_empty());
        assert_eq!(ends(&ledger, 0.0), [End::Going]);
        assert!(ledger.update(Vec::new(), (YES, NO), 1.0).is_empty());
        assert_eq!(ends(&ledger, 5.5), [End::Done], "long enough for View");
        assert!(ledger.rows(6.5).is_empty(), "then it goes unseen");
    }

    #[test]
    fn a_landed_line_seen_fades_out() {
        let mut ledger = Ledger::default();
        let waiting = job(4, Stage::Queued, true);
        ledger.update(vec![waiting.clone()], (YES, NO), 0.0);
        ledger.update(Vec::new(), (YES, NO), 1.0);
        assert_eq!(ends(&ledger, 1.0), [End::Done]);
        ledger.seen(waiting.key, 2.0);
        assert_eq!(ends(&ledger, 2.0), [End::Done], "nothing is left to view");
        let left = ledger.rows(2.2)[0].left(2.2).expect("on its way out");
        assert!(left > 0.0 && left < OUTRO, "fading, not blinking: {left}");
        assert!(ledger.fading(2.2), "and its frames come");
        assert!(ledger.rows(2.5).is_empty(), "gone once it has faded");
    }

    #[test]
    fn a_job_landing_in_view_fades_at_once() {
        let mut ledger = Ledger::default();
        ledger.update(vec![job(4, Stage::Queued, true)], (YES, SEEN), 0.0);
        ledger.update(Vec::new(), (YES, SEEN), 1.0);
        assert_eq!(ends(&ledger, 1.0), [End::Going], "no line, but no blink");
        assert!(ledger.rows(1.5).is_empty());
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
        assert_eq!(ends(&ledger, 1.1), [End::Going], "its ring fades out");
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
    fn a_quick_ready_and_a_failure_linger_then_go() {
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
        ledger.update(failed, (YES, NO), 4.5);
        assert!(ledger.rows(4.5).is_empty(), "both went after a moment");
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

    #[test]
    fn a_job_gone_unlanded_was_stopped() {
        let mut ledger = Ledger::default();
        ledger.update(vec![job(4, Stage::Queued, true)], (YES, NO), 0.0);
        let news = ledger.update(Vec::new(), (STOPPED, NO), 1.0);
        assert_eq!(news, [News::Stopped(job(4, Stage::Queued, true))]);
        assert_eq!(ends(&ledger, 1.1), [End::Going], "on its way out");
        assert!(ledger.rows(1.5).is_empty());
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
        let failed: &dyn Fn(Key) -> Ending = &|_| Ending::Failed;
        assert!(ledger.update(Vec::new(), (failed, NO), 1.0).is_empty());
        assert_eq!(ends(&ledger, 1.0), [End::Failed], "its line still says so");
        assert!(ledger.rows(4.5).is_empty());
    }
}
