//! Tracks jobs whose own visuals are currently on screen.
//!
//! Page visuals use [`watch`] to stamp only when in sight; persistent cards use
//! [`in_view`]. The stack hides jobs stamped this pass or the previous one.

use std::collections::HashMap;

use egui::{Context, Id, Rect};
use mareader_engine::activity::{Key, key_of};
use mareader_engine::page_ai::Slot;
use mareader_engine::page_ai::ledger::Ledger as PageAi;
use mareader_engine::study::state::Key as Ask;
use mareader_engine::study_mode::{DeckState, Run};
use mareader_library::MarkId;
use mareader_study::mode::Batch;
use mareader_workspace::PaneId;

use crate::selection::Sheet;

type Stamps<K> = HashMap<K, u64>;

fn stamps_id() -> Id {
    Id::unique("activity-in-view")
}

fn glows_id() -> Id {
    Id::unique("activity-glowing")
}

fn stamp<K: std::hash::Hash + Eq + Send + Sync + Clone + 'static>(ctx: &Context, id: Id, key: K) {
    let pass = ctx.cumulative_pass_nr();
    ctx.data_mut(|d| {
        let stamps = d.get_temp_mut_or_default::<Stamps<K>>(id);
        stamps.retain(|_, at| *at + 1 >= pass);
        stamps.insert(key, pass);
    });
}

fn stamped<K: std::hash::Hash + Eq + Send + Sync + Clone + 'static>(
    ctx: &Context,
    id: Id,
    key: &K,
) -> bool {
    let pass = ctx.cumulative_pass_nr();
    // Read in place: a copy of every stamp per line per frame adds up.
    let at = ctx.data_mut(|d| d.get_temp_mut_or_default::<Stamps<K>>(id).get(key).copied());
    at.is_some_and(|at| at + 1 >= pass)
}

/// Says `key`'s own visual painted on screen this pass.
pub fn in_view(ctx: &Context, key: Key) {
    stamp(ctx, stamps_id(), key);
}

/// Says `key`'s visual drew at `rect` this pass; it is in view while that
/// shows in `room`, its pane. True when it is.
pub fn watch(ctx: &Context, key: Key, (room, rect): (Rect, Rect)) -> bool {
    let shows = crate::sight::visible(room, rect);
    if shows {
        in_view(ctx, key);
    }
    shows
}

/// As [`watch`], for `mark`'s words glowing at `rects` while the AI
/// explains them; every pane's explain of the mark shares the glow.
pub fn watch_glow(ctx: &Context, mark: MarkId, (room, rects): (Rect, &[Rect])) -> bool {
    let shows = rects.iter().any(|r| crate::sight::visible(room, *r));
    if shows {
        stamp(ctx, glows_id(), mark);
    }
    shows
}

/// Whether `key`'s own visual painted this pass or the last.
pub fn shown(ctx: &Context, key: Key) -> bool {
    let glows = match key {
        Key::Explain {
            ask: Ask::Mark(mark),
            ..
        } => stamped(ctx, glows_id(), &mark),
        _ => false,
    };
    glows || stamped(ctx, stamps_id(), &key)
}

/// The deck drew at `rect` in `pane`: its job is in view while that is in
/// sight there, and the stack keeps clear of it.
pub fn deck(ctx: &Context, pane: &crate::study_mode::Pane<'_>, rect: Rect) {
    let id = pane.id;
    if let Some(from) = shown_batch(pane.run) {
        watch(ctx, Key::Cards { pane: id, from }, (pane.rect, rect));
    }
    let pass = ctx.cumulative_pass_nr();
    ctx.data_mut(|d| d.insert_temp(taken_id(id), (pass, rect)));
}

/// Where `pane`'s deck drew this pass or the last; none once it is gone.
pub fn taken(ctx: &Context, pane: PaneId) -> Option<Rect> {
    let pass = ctx.cumulative_pass_nr();
    let kept: Option<(u64, Rect)> = ctx.data(|d| d.get_temp(taken_id(pane)));
    kept.filter(|(at, _)| at + 1 >= pass).map(|(_, rect)| rect)
}

fn taken_id(pane: PaneId) -> Id {
    Id::unique(("activity-taken", pane))
}

/// The first page of the batch whose deck shows: open, waiting or failed.
fn shown_batch(run: &Run) -> Option<usize> {
    if let Some(open) = run.shown_deck() {
        return Some(open.batch.from);
    }
    match &run.deck {
        DeckState::Making { batch, .. } | DeckState::Failed { batch, .. } => Some(batch.from),
        DeckState::None | DeckState::Open(_) => run.gate_batch().map(|b: &Batch| b.from),
    }
}

/// Says which of `pane`'s page runs show their bubble or words: those on
/// each page last drawn whose sheet is in sight in `room`. A run asking a
/// kept result again shows on it.
pub fn page_runs(ctx: &Context, ledger: &PageAi, (pane, room): (PaneId, Rect), sheets: &[Sheet]) {
    let Some((_, drawn)) = ledger.drawn.get(&pane) else {
        return;
    };
    let run = |slot: &Slot| match *slot {
        Slot::Run(id) => Some(id),
        Slot::Saved(id) => ledger
            .runs
            .iter()
            .find(|r| r.redo_of == Some(id))
            .map(|r| r.id),
    };
    for (page, slots) in drawn {
        let Some(sheet) = sheets.iter().find(|s| s.page == *page) else {
            continue;
        };
        let keys = slots.iter().filter_map(|(slot, _)| run(slot));
        for key in keys.map(|id| key_of(ledger, pane, id)) {
            watch(ctx, key, (room, sheet.shown));
        }
    }
}
