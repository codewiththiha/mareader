//! Draws activity stacks from engine jobs and completion history.
//!
//! [`seen`] hides jobs whose own visuals are visible; [`place`] selects stack
//! locations, and [`Ledger`] retains completion state.

pub mod ring;
pub mod seen;
pub mod stack;

use std::collections::{BTreeMap, BTreeSet};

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
        let ending = |activity: &Activity| match stopped.contains(&activity.key) {
            true => Ending::Stopped,
            false => ending(activity.key),
        };
        let news = self.ledger.update(jobs, (&ending, &shown), now);
        let seen: Vec<Key> = self
            .ledger
            .each(now)
            .into_iter()
            .filter(|row| row.end() == End::Done && shown(row.activity.key) && !row.hidden())
            .map(|row| row.activity.key)
            .collect();
        for key in seen {
            self.ledger.saw(key, now);
        }
        // The stops a line still shows are kept: the rest are forgotten.
        if !self.stopped.is_empty() {
            let showing: BTreeSet<Key> = self
                .ledger
                .each(now)
                .into_iter()
                .map(|row| row.activity.key)
                .collect();
            self.stopped
                .retain(|key| asked.contains(key) || showing.contains(key));
        }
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
        let mut kept = BTreeMap::new();
        let mut items = Vec::new();
        for row in self.ledger.each(now) {
            let key = row.activity.key;
            // Only a line whose own visual is away shows; one going does.
            if !row.going() && out_of_view_only && seen::shown(ctx, key) {
                continue;
            }
            items.push((key, key.scope()));
            kept.insert(key, Line::of(row, now));
        }
        // Each key is placed once, so a line is drawn once: no scan per key.
        let stacks = place::place(panes, &items).into_iter();
        let draw = |(spot, keys): (Spot, Vec<Key>)| {
            let lines = keys.into_iter().filter_map(|key| kept.remove(&key));
            (spot, lines.collect())
        };
        stacks.map(draw).collect()
    }

    /// Says the jobs `which` picks show their own work on this page.
    pub fn in_view_where(&self, ctx: &Context, now: f64, which: &dyn Fn(Key) -> bool) {
        let keys = self
            .ledger
            .each(now)
            .into_iter()
            .map(|row| row.activity.key)
            .filter(|&key| which(key));
        keys.for_each(|key| seen::in_view(ctx, key));
    }

    /// Whether any line goes by itself soon, so frames keep coming.
    pub fn lingering(&self) -> bool {
        self.ledger.waiting()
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
        self.ledger.saw(key, now);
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
