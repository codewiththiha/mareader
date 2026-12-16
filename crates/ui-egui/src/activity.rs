//! Draws activity stacks from engine jobs and completion history.
//!
//! [`seen`] hides jobs whose own visuals are visible; [`place`] selects stack
//! locations, and [`Ledger`] retains completion state.

pub mod ring;
pub mod seen;
pub mod stack;

use std::collections::BTreeSet;

use egui::Context;
use mareader_engine::activity::place::{self, Spot};
use mareader_engine::activity::{Activity, End, Ending, Key, Ledger, News};
use mareader_workspace::PaneId;

use stack::Line;

/// The window's half of the stack: how each job ended, across frames.
#[derive(Default)]
pub struct ActivityUi {
    ledger: Ledger,
    /// Jobs the reader stopped from the corner, until their line goes.
    stopped: BTreeSet<Key>,
}

impl ActivityUi {
    /// Takes this frame's `jobs`; says what a toast should tell.
    ///
    /// A landed line whose visual comes into view goes at once; a check is the
    /// field's own work, listed once the field is gone, word in sight or not.
    pub fn update(
        &mut self,
        ctx: &Context,
        jobs: Vec<Activity>,
        ending: &dyn Fn(Key) -> Ending,
    ) -> Vec<News> {
        let now = ctx.input(|i| i.time);
        let shown = |key| seen::shown(ctx, key);
        let asked: BTreeSet<Key> = jobs.iter().map(|job| job.key).collect();
        let stopped = &self.stopped;
        // A job the reader stopped from the corner ends so, not as it would.
        let ending = |key: Key| match stopped.contains(&key) {
            true => Ending::Stopped,
            false => ending(key),
        };
        let news = self.ledger.update(jobs, (&ending, &shown), now);
        let seen: Vec<Key> = self
            .ledger
            .rows(now)
            .into_iter()
            .filter(|row| row.end == End::Done && shown(row.activity.key))
            .map(|row| row.activity.key)
            .collect();
        for key in seen {
            self.ledger.seen(key, now);
        }
        let showing: BTreeSet<Key> = self
            .ledger
            .rows(now)
            .iter()
            .map(|row| row.activity.key)
            .collect();
        self.stopped
            .retain(|key| asked.contains(key) || showing.contains(key));
        news
    }

    /// The reader stopped `key` from the corner: its line ends saying so.
    pub fn stop(&mut self, key: Key) {
        self.stopped.insert(key);
    }

    /// The stacks and their lines, oldest first, over `panes`: every job the
    /// corner keeps, which with `out_of_view_only` is the ones whose own
    /// visual is away and without it is all of them.
    pub fn stacks(
        &self,
        ctx: &Context,
        panes: &[PaneId],
        out_of_view_only: bool,
    ) -> Vec<(Spot, Vec<Line>)> {
        let now = ctx.input(|i| i.time);
        let rows = self.ledger.rows(now);
        // A line on its way out fades where it stands: the filter picks shows.
        let kept = rows
            .iter()
            .filter(|row| row.going() || !out_of_view_only || !seen::shown(ctx, row.activity.key));
        let items: Vec<_> = kept
            .map(|r| (r.activity.key, r.activity.key.scope()))
            .collect();
        let line = |key: Key| {
            let row = rows.iter().find(|row| row.activity.key == key);
            row.map(|row| Line::of(row, now))
        };
        let lines = |keys: Vec<Key>| keys.into_iter().filter_map(line).collect();
        let stacks = place::place(panes, &items).into_iter();
        stacks.map(|(spot, keys)| (spot, lines(keys))).collect()
    }

    /// Says the jobs `which` picks show their own work on this page.
    pub fn in_view_where(&self, ctx: &Context, now: f64, which: &dyn Fn(Key) -> bool) {
        let rows = self.ledger.rows(now);
        let keys = rows
            .iter()
            .map(|row| row.activity.key)
            .filter(|&key| which(key));
        keys.for_each(|key| seen::in_view(ctx, key));
    }

    /// Whether any line goes by itself soon, so frames keep coming.
    pub fn lingering(&self, now: f64) -> bool {
        self.ledger.rows(now).iter().any(|row| row.lingers())
    }

    /// Whether a line is fading out this frame: its frames come at full rate.
    pub fn fading(&self, now: f64) -> bool {
        self.ledger.fading(now)
    }

    /// The page View goes to for `key`, and drops its waiting line.
    pub fn view(&mut self, key: Key, now: f64) -> Option<usize> {
        let page = self
            .ledger
            .rows(now)
            .iter()
            .find(|r| r.activity.key == key)
            .map(|r| r.activity.page);
        self.ledger.seen(key, now);
        page
    }

    /// A job that ended between frames, out of view: its line, as `end`.
    pub fn land(&mut self, activity: Activity, end: End, now: f64) {
        self.ledger.land(activity, end, now);
    }

    pub fn dismiss(&mut self, key: Key, now: f64) {
        self.ledger.dismiss(key, now);
    }

    /// Holds `pane`'s lingering lines while its stack is hovered.
    pub fn hold(&mut self, keys: &[Key], now: f64) {
        for &key in keys {
            self.ledger.hold(key, now);
        }
    }
}
