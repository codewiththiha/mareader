//! Steady focus ring, highlight fade-out, and left-to-right draw-back.
//!
//! While a Note or Reactive input focuses a target, underlying marks fade out
//! beneath a steady ring; on close, surviving marks sweep back left-to-right.

use std::sync::{Arc, Mutex};

use egui::{Context, Id, Rect, Ui};
use mareader_library::MarkId;
use mareader_workspace::PaneId;

use crate::glow::{self, Glow};
use crate::motion;
use crate::study::marks::Placed;
use crate::theme::Tokens;
use crate::vocab::Shading;

const FADE_OUT_SECS: f32 = 0.20;
const RING_IN_SECS: f32 = 0.18;
const RING_OUT_SECS: f32 = 0.22;
const DRAW_BACK_SECS: f32 = 0.46;

/// Outset from raw text bounds to the outer visible rim of the focus ring.
pub const RING_OUTSET: f32 = crate::skill_outline::shape::PAD + 2.0;
/// Breathing gap between the focus ring's outer rim and an anchored surface.
pub const RING_GAP: f32 = 14.0;

/// Expands raw word bounds `at` to the outer visible rim of its focus ring.
pub fn ring_rect(at: Rect) -> Rect {
    at.expand(RING_OUTSET)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TargetKey {
    Mark(MarkId),
    Vocab { page: usize, start: usize },
}

#[derive(Clone, Debug)]
struct Track {
    key: TargetKey,
    /// True when the mark or shading existed before opening.
    had_fill: bool,
    opened_at: f64,
    released_at: Option<(f64, f32)>,
    rects: Vec<Rect>,
}

impl Track {
    fn new(key: TargetKey, had_fill: bool, now: f64) -> Self {
        Self {
            key,
            had_fill,
            opened_at: now,
            released_at: None,
            rects: Vec::new(),
        }
    }

    fn ring_strength(&self, now: f64, animated: bool) -> (f32, bool) {
        match self.released_at {
            None => {
                if !animated {
                    return (1.0, false);
                }
                let u = ((now - self.opened_at) as f32 / RING_IN_SECS).clamp(0.0, 1.0);
                (motion::ease_out(u), u < 1.0)
            }
            Some((rel, from)) => {
                if !animated {
                    return (0.0, false);
                }
                let u = ((now - rel) as f32 / RING_OUT_SECS).clamp(0.0, 1.0);
                (from * (1.0 - motion::ease_out(u)), u < 1.0)
            }
        }
    }

    /// Returns `(opacity_scale, left_to_right_progress, animating)`.
    fn fill_mod(&self, now: f64, animated: bool) -> (f32, f32, bool) {
        match self.released_at {
            None => {
                if !self.had_fill || !animated {
                    return (0.0, 1.0, false);
                }
                let u = ((now - self.opened_at) as f32 / FADE_OUT_SECS).clamp(0.0, 1.0);
                (1.0 - motion::ease_out(u), 1.0, u < 1.0)
            }
            Some((rel, _)) => {
                if !animated {
                    return (1.0, 1.0, false);
                }
                let u = ((now - rel) as f32 / DRAW_BACK_SECS).clamp(0.0, 1.0);
                (1.0, motion::ease_out(u), u < 1.0)
            }
        }
    }

    fn done(&self, now: f64, animated: bool) -> bool {
        let Some((rel, _)) = self.released_at else {
            return false;
        };
        if !animated {
            return true;
        }
        (now - rel) as f32 >= DRAW_BACK_SECS.max(RING_OUT_SECS)
    }
}

#[derive(Default)]
struct PaneState {
    tracks: Vec<Track>,
    caches: Vec<glow::outline::Cache>,
}

/// Active and releasing focus rings plus mark/vocab modifiers for one pane.
#[derive(Clone, Default)]
pub struct PaneFocus {
    now: f64,
    animated: bool,
    state: Option<Arc<Mutex<PaneState>>>,
    space_reveal: Option<(MarkId, f32)>,
}

impl PaneFocus {
    /// `(opacity_multiplier, width_progress)` for `mark`.
    pub fn mark_mod(&self, mark: MarkId) -> (f32, f32) {
        let mut alpha = 1.0_f32;
        let mut progress = self
            .space_reveal
            .filter(|(id, _)| *id == mark)
            .map_or(1.0, |(_, p)| p.clamp(0.0, 1.0));
        if let Some(lock) = &self.state
            && let Ok(guard) = lock.lock()
        {
            for track in &guard.tracks {
                if track.key == TargetKey::Mark(mark) {
                    let (a, p, _) = track.fill_mod(self.now, self.animated);
                    alpha = alpha.min(a);
                    progress = progress.min(p);
                }
            }
        }
        (alpha, progress)
    }

    /// `(opacity, width_progress)` for a shaded word at `(page, start)`.
    pub fn vocab_mod(&self, page: usize, start: usize) -> (f32, f32) {
        let target = TargetKey::Vocab { page, start };
        let mut alpha = 1.0_f32;
        let mut progress = 1.0_f32;
        if let Some(lock) = &self.state
            && let Ok(guard) = lock.lock()
        {
            for track in &guard.tracks {
                if track.key == target {
                    let (a, p, _) = track.fill_mod(self.now, self.animated);
                    alpha = alpha.min(a);
                    progress = progress.min(p);
                }
            }
        }
        (alpha, progress)
    }
}

/// Advances `pane`'s focus-ring state and schedules repaints while moving.
pub fn step_pane(
    ctx: &Context,
    pane: PaneId,
    active_note: Option<(MarkId, bool)>,
    active_recall: Option<(usize, usize)>,
    space_reveal: Option<(MarkId, f32)>,
) -> PaneFocus {
    let now = ctx.input(|i| i.time);
    let animated = motion::enabled(ctx);
    let store_id = Id::new(("pane-target-focus", pane));
    let shared: Arc<Mutex<PaneState>> = ctx.data_mut(|d| {
        d.get_temp_mut_or_insert_with(store_id, || Arc::new(Mutex::new(PaneState::default())))
            .clone()
    });
    let mut moving = false;
    if let Ok(mut guard) = shared.lock() {
        let desired_mark = active_note.map(|(id, placeholder)| (TargetKey::Mark(id), !placeholder));
        let desired_vocab =
            active_recall.map(|(page, start)| (TargetKey::Vocab { page, start }, true));
        sync_target(&mut guard.tracks, desired_mark, true, now, animated);
        sync_target(&mut guard.tracks, desired_vocab, false, now, animated);
        guard.tracks.retain(|t| !t.done(now, animated));
        if guard.tracks.is_empty() {
            guard.caches.clear();
        }
        for track in &guard.tracks {
            let (_, ring_mov) = track.ring_strength(now, animated);
            let (_, _, fill_mov) = track.fill_mod(now, animated);
            moving |= ring_mov || fill_mov;
        }
    }
    if moving {
        ctx.request_repaint();
    }
    PaneFocus {
        now,
        animated,
        state: Some(shared),
        space_reveal,
    }
}

fn sync_target(
    tracks: &mut Vec<Track>,
    desired: Option<(TargetKey, bool)>,
    is_mark_family: bool,
    now: f64,
    animated: bool,
) {
    let same_family = |k: TargetKey| matches!(k, TargetKey::Mark(_)) == is_mark_family;
    for track in tracks.iter_mut().filter(|t| same_family(t.key)) {
        let still_active = desired.is_some_and(|(k, _)| k == track.key);
        if !still_active && track.released_at.is_none() {
            let (strength, _) = track.ring_strength(now, animated);
            track.released_at = Some((now, strength));
        }
    }
    if let Some((key, had_fill)) = desired {
        if let Some(existing) = tracks
            .iter_mut()
            .find(|t| t.key == key && t.released_at.is_none())
        {
            existing.had_fill |= had_fill;
        } else {
            tracks.retain(|t| t.key != key);
            tracks.push(Track::new(key, had_fill, now));
        }
    }
}

/// Paints steady contour glow rings (`whole = 1.0`) for active targets.
pub fn paint(ui: &Ui, tokens: &Tokens, placed: &[Placed], shaded: &Shading, focus: &PaneFocus) {
    let Some(lock) = &focus.state else {
        return;
    };
    let Ok(mut guard) = lock.lock() else {
        return;
    };
    let PaneState { tracks, caches } = &mut *guard;
    let ctx = ui.ctx();
    let clip = ui.clip_rect();
    for (slot, track) in tracks.iter_mut().enumerate() {
        let live: Option<Vec<Rect>> = match track.key {
            TargetKey::Mark(id) => placed.iter().find(|m| m.id == id).map(|m| m.rects.clone()),
            TargetKey::Vocab { page, start } => shaded
                .iter()
                .find(|w| w.page == page && w.chars.start == start)
                .map(|w| shaded.rects_of(w).to_vec()),
        };
        if let Some(rects) = live.filter(|r| !r.is_empty()) {
            track.rects = rects;
        }
        let (strength, _) = track.ring_strength(focus.now, focus.animated);
        if strength <= 0.005 || track.rects.is_empty() {
            continue;
        }
        for (g_idx, group) in crate::skill_outline::shape::groups(&track.rects)
            .into_iter()
            .enumerate()
        {
            let Some(first) = group.first() else {
                continue;
            };
            if !group.iter().any(|r| clip.expand(24.0).intersects(*r)) {
                continue;
            }
            let pts = crate::skill_outline::shape::outline(group);
            let outline = glow::Outline::path(
                &pts,
                first.expand(0.5),
                caches,
                (slot * 64 + g_idx, pts.len()),
                0.0,
                1.0,
            );
            glow::paint_accent(
                ctx,
                ui.painter(),
                tokens,
                outline,
                0.0,
                Glow {
                    strength,
                    whole: 1.0,
                },
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placeholder_note_starts_hidden_then_sweeps_highlight_on_release() {
        let ctx = Context::default();
        let pane = PaneId(1);
        let mark = MarkId(42);
        let run = |t: f64, note: Option<(MarkId, bool)>| {
            let raw = egui::RawInput {
                time: Some(t),
                ..Default::default()
            };
            let mut out = PaneFocus::default();
            let mut full = ctx.run_ui(raw, |ui| {
                out = step_pane(ui.ctx(), pane, note, None, None);
            });
            full.textures_delta.clear();
            out
        };
        let f0 = run(1.0, Some((mark, true)));
        assert_eq!(
            f0.mark_mod(mark),
            (0.0, 1.0),
            "placeholder starts at 0 alpha"
        );
        let _ = run(1.3, Some((mark, true)));
        let f_rel = run(1.35, None);
        let (alpha, prog) = f_rel.mark_mod(mark);
        assert_eq!(alpha, 1.0);
        assert!(prog < 0.05, "starts left-to-right draw from 0: {prog}");
        let f_mid = run(1.55, None);
        let (_, prog_mid) = f_mid.mark_mod(mark);
        assert!(
            prog_mid > 0.35 && prog_mid < 0.99,
            "sweeping across: {prog_mid}"
        );
        let f_end = run(2.0, None);
        assert_eq!(f_end.mark_mod(mark), (1.0, 1.0));
    }

    #[test]
    fn existing_highlight_and_reactive_vocab_fade_out_then_draw_back() {
        let ctx = Context::default();
        let pane = PaneId(2);
        let mark = MarkId(7);
        let run = |t: f64, note: Option<(MarkId, bool)>, rec: Option<(usize, usize)>| {
            let raw = egui::RawInput {
                time: Some(t),
                ..Default::default()
            };
            let mut out = PaneFocus::default();
            let mut full = ctx.run_ui(raw, |ui| {
                out = step_pane(ui.ctx(), pane, note, rec, None);
            });
            full.textures_delta.clear();
            out
        };
        let _ = run(2.0, Some((mark, false)), Some((0, 12)));
        let f_mid = run(2.08, Some((mark, false)), Some((0, 12)));
        assert!(f_mid.mark_mod(mark).0 > 0.1 && f_mid.mark_mod(mark).0 < 0.9);
        assert!(f_mid.vocab_mod(0, 12).0 > 0.1 && f_mid.vocab_mod(0, 12).0 < 0.9);
        let f_held = run(2.35, Some((mark, false)), Some((0, 12)));
        assert_eq!(f_held.mark_mod(mark).0, 0.0);
        assert_eq!(f_held.vocab_mod(0, 12).0, 0.0);
        let f_unfocus = run(2.50, None, None);
        assert!(f_unfocus.mark_mod(mark).1 < 0.05);
        assert!(f_unfocus.vocab_mod(0, 12).1 < 0.05);
    }
}
