//! Steady focus ring, study highlight reverse wipe-out, and close fade-out.
//!
//! Study-mode clicks wipe highlights out in reverse as the ring fades in;
//! normal note jumps skip wipe-out, and closing plays a smooth ring outro.

mod workers;

use std::sync::{Arc, Mutex};

use egui::{Context, Id, Rect, Ui};
use mareader_choreo::{Ease, Follow, Mode, ring_envelope, stroke_sweep};
use mareader_engine::study_mode::Recalling;
use mareader_library::MarkId;
use mareader_pdf::Bounds;
use mareader_study::mode::{MAX_TRIES, Verdict};
use mareader_workspace::PaneId;

use crate::glow::{self, Glow, RingLook};
use crate::motion;
use crate::selection::Sheet;
use crate::study::marks::Placed;
use crate::theme::Tokens;
use crate::vocab::Shading;
use workers::{AsyncBuffers, WipePlan};

const WIPE_OUT_SECS: f32 = 0.26;
const RING_IN_SECS: f32 = 0.20;
const RING_OUT_SECS: f32 = 0.50;
const DRAW_BACK_SECS: f32 = 0.46;
const PREWARM_SLOT: usize = usize::MAX / 2;
/// Seconds a recall ring takes to stop turning, change colour, or go.
const RECALL_SECS: f32 = 0.3;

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

/// The ring a reactive recall leaves on its word.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecallRing {
    /// The check still runs: its rainbow turns.
    Working,
    /// The result waits to be read: the rainbow holds still and opens on click.
    Ready,
    /// A miss cost hearts, and the reader has read the verdict.
    Wrong { left: u8 },
    /// The answer was right, read or not: the word is marked as kept.
    Right,
}

/// What a word's ring has to say, one state per word.
///
/// A `match` over these keeps the precedence visible: no branch can hide
/// behind another, and each state reads as what the reader sees.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ring {
    /// Nothing: the check failed, so the word stands as it was.
    Quiet,
    /// The check runs now: a turning rainbow.
    Checking,
    /// The open field owns the word: the focus ring draws instead.
    Focus,
    /// A result waits to be read: a still rainbow, opening on click.
    Unread,
    /// Read, and right.
    Right,
    /// Read, and missed with `left` hearts: red, brighter the more it cost.
    Miss { left: u8 },
}

impl Ring {
    /// The ring this state leaves on the word, or none where it says nothing.
    pub fn wheel(self) -> Option<RecallRing> {
        match self {
            Self::Quiet | Self::Focus => None,
            Self::Checking => Some(RecallRing::Working),
            Self::Unread => Some(RecallRing::Ready),
            Self::Right => Some(RecallRing::Right),
            Self::Miss { left } => Some(RecallRing::Wrong { left }),
        }
    }
}

/// How `recalling`'s ring stands, given where its word sits when open.
pub fn ring_of(recalling: &Recalling, open: Option<(usize, usize)>) -> Ring {
    let word = (recalling.word.page, recalling.word.chars.start);
    // The field's own states come first: while they hold, they own the word.
    match (
        recalling.failure.is_some(),
        recalling.judging().is_some(),
        open == Some(word),
    ) {
        (true, ..) => return Ring::Quiet,
        (_, true, _) => return Ring::Checking,
        (.., true) => return Ring::Focus,
        _ => {}
    }
    // Then what the reader has of it: unread, right, missed, or nothing said.
    match (
        recalling.read,
        recalling.verdict(),
        recalling.hearts_spent() > 0,
    ) {
        (false, ..) => Ring::Unread,
        (true, Some(Verdict::Correct), _) => Ring::Right,
        // A miss spent hearts: a wrong answer, or a word revealed after them.
        (true, _, true) => Ring::Miss {
            left: recalling.hearts_left(),
        },
        // Read with no heart spent: no verdict to wear, so the ring waits.
        (true, _, false) => Ring::Unread,
    }
}

/// The colour a word wears for what the judge said of it: green once right.
pub(crate) fn verdict_tint(verdict: Option<Verdict>, t: &Tokens) -> Option<egui::Color32> {
    match verdict {
        Some(Verdict::Correct) => Some(right_green(t)),
        // A near miss and a wrong answer wear the ring's own colours.
        Some(Verdict::Close | Verdict::Wrong) | None => None,
    }
}

/// One recall's ring, keyed by where its word sits on the page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RecallMark {
    pub page: usize,
    pub start: usize,
    pub ring: RecallRing,
}

/// No recall rings, for panes painted without study mode.
pub const NO_RINGS: &[RecallMark] = &[];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FillMode {
    /// Study-mode click on an already-seen highlight: reverse draw (`1 -> 0`).
    WipeOut,
    /// Normal note focus or jump: steps aside at once without a wipe-out.
    Instant,
}

#[derive(Clone, Debug)]
struct Track {
    id: usize,
    key: TargetKey,
    mode: FillMode,
    opened_at: f64,
    start_ring: f32,
    start_progress: f32,
    /// `(released_at, ring_from, progress_from)` once dismissed.
    released_at: Option<(f64, f32, f32)>,
    /// The colour its ring wears instead of the accent, while its recall has
    /// one of its own: kept through the fade so the outro is the same colour.
    tint: Option<egui::Color32>,
    rects: Vec<Rect>,
    /// Page-space boxes `(page, bounds)` so a fading ring tracks scroll/zoom.
    page_boxes: Vec<(usize, Bounds)>,
}

impl Track {
    fn new(id: usize, key: TargetKey, mode: FillMode, now: f64) -> Self {
        let start_progress = match mode {
            FillMode::WipeOut => 1.0,
            FillMode::Instant => 0.0,
        };
        Self {
            id,
            key,
            mode,
            opened_at: now,
            start_ring: 0.0,
            start_progress,
            released_at: None,
            tint: None,
            rects: Vec::new(),
            page_boxes: Vec::new(),
        }
    }

    fn ring_strength(&self, now: f64, animated: bool) -> (f32, bool) {
        match self.released_at {
            None => {
                if !animated {
                    return (1.0, false);
                }
                let elapsed = (now - self.opened_at).max(0.0) as f32;
                ring_envelope(self.start_ring, true, elapsed, RING_IN_SECS)
            }
            Some((rel, from, _)) => {
                if !animated {
                    return (0.0, false);
                }
                let elapsed = (now - rel).max(0.0) as f32;
                ring_envelope(from, false, elapsed, RING_OUT_SECS)
            }
        }
    }

    /// Returns `(opacity_scale, left_to_right_progress, animating)`.
    fn fill_mod(&self, now: f64, animated: bool) -> (f32, f32, bool) {
        match self.released_at {
            None => match self.mode {
                FillMode::Instant => (0.0, 0.0, false),
                FillMode::WipeOut => {
                    if !animated {
                        return (0.0, 0.0, false);
                    }
                    let elapsed = (now - self.opened_at).max(0.0) as f32;
                    let (p, mov) = stroke_sweep(self.start_progress, 0.0, elapsed, WIPE_OUT_SECS);
                    let alpha = if p <= 0.002 { 0.0 } else { 1.0 };
                    (alpha, p, mov)
                }
            },
            Some((rel, _, from_p)) => {
                if !animated {
                    return (1.0, 1.0, false);
                }
                let elapsed = (now - rel).max(0.0) as f32;
                let (p, mov) = stroke_sweep(from_p, 1.0, elapsed, DRAW_BACK_SECS);
                (1.0, p, mov)
            }
        }
    }

    fn done(&self, now: f64, animated: bool) -> bool {
        if self.released_at.is_none() {
            return false;
        }
        let (_, ring_mov) = self.ring_strength(now, animated);
        let (_, _, fill_mov) = self.fill_mod(now, animated);
        !ring_mov && !fill_mov
    }
}

/// One recall's ring, eased: its light, its turning, and its colour.
struct RecallClock {
    /// Where its word sits on the page.
    key: (usize, usize),
    /// The state it last showed, for what the pass reports.
    mark: RecallMark,
    /// Whether its word still wants a ring this frame.
    wanted: bool,
    /// Where the word was last seen, so a fade can finish where it began.
    rects: Vec<Rect>,
    /// Seconds of turning so far: a stopped ring keeps the colours it had.
    travel: f64,
    /// `[strength, turn, mix, r, g, b]`, retargeted as the recall changes.
    ease: Follow<6>,
    /// How it is lit now.
    look: RingLook,
}

#[derive(Default)]
struct PaneState {
    next_id: usize,
    tracks: Vec<Track>,
    buffers: AsyncBuffers,
    last_painted_strength: f32,
    /// The colour the focus ring wore in place of the accent, if it did.
    last_tint: Option<egui::Color32>,
    /// Recall rings painted in the latest pass, and how each was lit.
    last_recalls: Vec<(RecallMark, RingLook)>,
    /// Every recall ring on the page, easing between its states.
    rings: Vec<RecallClock>,
}

fn store_id(pane: PaneId) -> Id {
    Id::new(("pane-target-focus", pane))
}

fn pane_state(ctx: &Context, pane: PaneId) -> Arc<Mutex<PaneState>> {
    ctx.data_mut(|d| {
        d.get_temp_mut_or_insert_with(store_id(pane), || {
            Arc::new(Mutex::new(PaneState::default()))
        })
        .clone()
    })
}

/// Active and releasing focus rings plus mark/vocab modifiers for one pane.
#[derive(Clone, Default)]
pub struct PaneFocus {
    pane: Option<PaneId>,
    now: f64,
    animated: bool,
    state: Option<Arc<Mutex<PaneState>>>,
    space_reveal: Option<(MarkId, f32)>,
}

impl PaneFocus {
    pub fn pane(&self) -> Option<PaneId> {
        self.pane
    }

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

    /// True while `(page, start)` is focused or animating its wipe/draw-back.
    pub fn is_vocab_tracked(&self, page: usize, start: usize) -> bool {
        let target = TargetKey::Vocab { page, start };
        self.state
            .as_ref()
            .and_then(|l| l.lock().ok())
            .is_some_and(|g| g.tracks.iter().any(|t| t.key == target))
    }

    /// Slices `rects` for `(page, start)` using cached wipe metrics if ready.
    pub fn slice_vocab(
        &self,
        page: usize,
        start: usize,
        rects: &[Rect],
        progress: f32,
    ) -> Vec<Rect> {
        self.slice_key(TargetKey::Vocab { page, start }, rects, progress)
    }

    /// Slices `rects` for `mark` using background wipe metrics when ready.
    pub fn slice_mark(&self, mark: MarkId, rects: &[Rect], progress: f32) -> Vec<Rect> {
        self.slice_key(TargetKey::Mark(mark), rects, progress)
    }

    fn slice_key(&self, key: TargetKey, rects: &[Rect], progress: f32) -> Vec<Rect> {
        let plan: Option<WipePlan> = self.state.as_ref().and_then(|lock| {
            let guard = lock.lock().ok()?;
            let id = guard.tracks.iter().find(|t| t.key == key)?.id;
            let sig = workers::rects_signature(rects);
            let wipes = guard.buffers.wipes.lock().ok()?;
            wipes
                .iter()
                .find(|p| p.track_id == id && p.signature == sig)
                .cloned()
        });
        workers::slice_rects(rects, progress, plan.as_ref())
    }
}

/// Strongest focus ring painted in `pane` during the latest pass, for tests.
pub fn painted_ring_strength(ctx: &Context, pane: PaneId) -> f32 {
    pane_state(ctx, pane)
        .lock()
        .map_or(0.0, |g| g.last_painted_strength)
}

/// The colour `pane`'s focus ring wore in place of the accent, if it did.
pub fn painted_tint(ctx: &Context, pane: PaneId) -> Option<egui::Color32> {
    pane_state(ctx, pane).lock().ok().and_then(|g| g.last_tint)
}

/// Recall rings `pane` painted in the latest pass, and how each was lit.
pub fn painted_recalls(ctx: &Context, pane: PaneId) -> Vec<(RecallMark, RingLook)> {
    pane_state(ctx, pane)
        .lock()
        .map(|g| g.last_recalls.clone())
        .unwrap_or_default()
}

/// Current `(opacity, width_progress)` for `(page, start)` in `pane`.
pub fn pane_vocab_mod(ctx: &Context, pane: PaneId, page: usize, start: usize) -> (f32, f32) {
    let now = ctx.input(|i| i.time);
    let animated = motion::enabled(ctx);
    let focus = PaneFocus {
        pane: Some(pane),
        now,
        animated,
        state: Some(pane_state(ctx, pane)),
        space_reveal: None,
    };
    focus.vocab_mod(page, start)
}

/// Pre-warms contour triangulation on the ring worker while hovering.
pub fn prewarm_vocab(ctx: &Context, pane: PaneId, rects: &[Rect]) {
    if rects.is_empty() {
        return;
    }
    let shared = pane_state(ctx, pane);
    let Ok(guard) = shared.lock() else {
        return;
    };
    for (g_idx, group) in crate::skill_outline::shape::groups(rects)
        .into_iter()
        .enumerate()
    {
        let Some(first) = group.first() else {
            continue;
        };
        let pts = crate::skill_outline::shape::outline(group);
        let reach = glow::outline::reach_for(first.expand(0.5), 1.0);
        let key = (PREWARM_SLOT, g_idx);
        let _ = workers::ensure_ring_cached(ctx, &guard.buffers, key, &pts, reach);
    }
}

/// Steps `pane`'s focus-ring state and schedules 60 Hz repaints while moving.
///
/// `tint` is the colour the focused recall's ring wears in place of the
/// accent, for as long as its state has one of its own.
pub fn step_pane(
    ctx: &Context,
    pane: PaneId,
    active_note: Option<(MarkId, bool)>,
    active_recall: Option<(usize, usize)>,
    tint: Option<egui::Color32>,
    recalls: &[RecallMark],
    space_reveal: Option<(MarkId, f32)>,
) -> PaneFocus {
    let now = ctx.input(|i| i.time);
    let animated = motion::enabled(ctx);
    let shared = pane_state(ctx, pane);
    let mut moving = false;
    if let Ok(mut guard) = shared.lock() {
        let desired_mark = active_note.map(|(id, _)| (TargetKey::Mark(id), FillMode::Instant));
        let vocab_target = |(page, start)| (TargetKey::Vocab { page, start }, FillMode::WipeOut);
        let desired_vocab = active_recall.map(vocab_target);
        let PaneState {
            next_id, tracks, ..
        } = &mut *guard;
        sync_target(tracks, next_id, desired_mark, true, now, animated);
        sync_target(tracks, next_id, desired_vocab, false, now, animated);
        let tinted = match (active_recall, tint) {
            (Some((page, start)), Some(colour)) => Some((TargetKey::Vocab { page, start }, colour)),
            _ => None,
        };
        for track in tracks.iter_mut().filter(|t| t.released_at.is_none()) {
            track.tint = tinted
                .filter(|(key, _)| *key == track.key)
                .map(|(_, colour)| colour);
        }
        guard.tracks.retain(|t| !t.done(now, animated));
        if guard.tracks.is_empty() {
            guard.buffers.clear();
            guard.last_painted_strength = 0.0;
            guard.last_tint = None;
        }
        for track in &guard.tracks {
            let (_, ring_mov) = track.ring_strength(now, animated);
            let (_, _, fill_mov) = track.fill_mod(now, animated);
            moving |= ring_mov || fill_mov;
        }
        // A ring that is turning, stopping, or blending still moves.
        moving |= step_recalls(&mut guard.rings, recalls, ctx, now);
    }
    if moving {
        ctx.request_repaint_after_secs(1.0 / 60.0);
    }
    PaneFocus {
        pane: Some(pane),
        now,
        animated,
        state: Some(shared),
        space_reveal,
    }
}

fn sync_target(
    tracks: &mut Vec<Track>,
    next_id: &mut usize,
    desired: Option<(TargetKey, FillMode)>,
    is_mark_family: bool,
    now: f64,
    animated: bool,
) {
    let same_family = |k: TargetKey| matches!(k, TargetKey::Mark(_)) == is_mark_family;
    for track in tracks.iter_mut().filter(|t| same_family(t.key)) {
        let still_active = desired.is_some_and(|(k, _)| k == track.key);
        if !still_active && track.released_at.is_none() {
            let (strength, _) = track.ring_strength(now, animated);
            let (_, progress, _) = track.fill_mod(now, animated);
            track.released_at = Some((now, strength, progress));
        }
    }
    let Some((key, mode)) = desired else {
        return;
    };
    if tracks
        .iter()
        .any(|t| t.key == key && t.released_at.is_none())
    {
        return;
    }
    if let Some(reopened) = tracks.iter_mut().find(|t| t.key == key) {
        let (cur_ring, _) = reopened.ring_strength(now, animated);
        let (_, cur_prog, _) = reopened.fill_mod(now, animated);
        reopened.mode = mode;
        reopened.opened_at = now;
        reopened.start_ring = cur_ring;
        reopened.start_progress = match mode {
            FillMode::WipeOut => cur_prog,
            FillMode::Instant => 0.0,
        };
        reopened.released_at = None;
        return;
    }
    *next_id = next_id.wrapping_add(1).max(1);
    tracks.push(Track::new(*next_id, key, mode, now));
}

/// Paints steady contour glow rings for active and fading targets.
pub fn paint(
    ui: &Ui,
    tokens: &Tokens,
    placed: &[Placed],
    shaded: &Shading,
    sheets: &[Sheet],
    focus: &PaneFocus,
) {
    let Some(lock) = &focus.state else {
        return;
    };
    let Ok(mut guard) = lock.lock() else {
        return;
    };
    let PaneState {
        tracks,
        buffers,
        last_painted_strength,
        last_tint,
        last_recalls,
        rings,
        ..
    } = &mut *guard;
    *last_tint = None;
    let ctx = ui.ctx();
    let clip = ui.clip_rect();
    let mut strongest = 0.0_f32;
    for track in tracks.iter_mut() {
        let mut mark_live = Vec::new();
        let live: &[Rect] = match track.key {
            TargetKey::Mark(id) => {
                let rects = placed
                    .iter()
                    .filter(|m| m.id == id)
                    .flat_map(|m| m.rects.iter().copied());
                mark_live.extend(rects);
                &mark_live
            }
            TargetKey::Vocab { page, start } => {
                recall_fit(shaded, (page, start)).unwrap_or_default()
            }
        };
        if !live.is_empty() {
            track.page_boxes = to_page_boxes(live, sheets);
            // Its boxes change only when the page moves: copy them only then.
            if track.rects.as_slice() != live {
                track.rects = live.to_vec();
            }
            if track.mode == FillMode::WipeOut {
                workers::ensure_wipe_plan(ctx, buffers, track.id, &track.rects);
            }
        } else if !track.page_boxes.is_empty() && !sheets.is_empty() {
            track.rects = from_page_boxes(&track.page_boxes, sheets);
        }
        let (strength, _) = track.ring_strength(focus.now, focus.animated);
        if strength <= 0.005 || track.rects.is_empty() {
            continue;
        }
        // A recall whose state has a colour of its own keeps it in focus.
        let own = track.tint;
        let tint = own.unwrap_or(tokens.accent);
        for group in crate::skill_outline::shape::groups(&track.rects) {
            if !group.iter().any(|r| clip.expand(24.0).intersects(*r)) {
                continue;
            }
            // Snug per-line ring, hugging the highlight like the AI lookup.
            let glow = Glow {
                strength,
                whole: 1.0,
            };
            let mut painted = false;
            for line in group {
                let rect = line.expand(0.5);
                painted |= glow::paint_accent_in(ctx, ui.painter(), tokens, rect, 2.5, glow, tint);
            }
            if painted {
                strongest = strongest.max(strength);
                *last_tint = own;
            }
        }
    }
    last_recalls.clear();
    paint_recalls(ui, tokens, shaded, rings, &mut strongest, last_recalls);
    *last_painted_strength = strongest;
}

/// Steps every recall ring towards its state: turning, colour, and light.
///
/// Returns whether any of them is still on its way, so the pass repaints.
fn step_recalls(
    rings: &mut Vec<RecallClock>,
    marks: &[RecallMark],
    ctx: &Context,
    now: f64,
) -> bool {
    let tokens = Tokens::get(ctx);
    let dt = ctx.input(|i| i.stable_dt).clamp(0.0, 0.1);
    let mode = Mode::Tween {
        secs: f64::from(motion::secs(ctx, RECALL_SECS)),
        ease: Ease::Out,
    };
    for mark in marks {
        let key = (mark.page, mark.start);
        if rings.iter().any(|ring| ring.key == key) {
            continue;
        }
        // A new ring fades up where it is, already in its own colours.
        let to = ring_target(&tokens, mark.ring);
        let from = [0.0, to[1], to[2], to[3], to[4], to[5]];
        rings.push(RecallClock {
            key,
            mark: *mark,
            wanted: true,
            rects: Vec::new(),
            travel: held_travel(mark),
            ease: Follow::starting(from, to, mode, now),
            look: ring_look(from, held_travel(mark)),
        });
    }
    let mut moving = false;
    for ring in rings.iter_mut() {
        let want = marks
            .iter()
            .find(|mark| (mark.page, mark.start) == ring.key)
            .copied();
        ring.wanted = want.is_some();
        if let Some(mark) = want {
            ring.mark = mark;
        }
        let to = want.map_or_else(|| [0.0; 6], |mark| ring_target(&tokens, mark.ring));
        ring.ease.set_mode(mode);
        if ring.ease.target() != to {
            ring.ease.retarget(to, now);
        }
        let (value, easing) = ring.ease.sample(now);
        // The clock turns only as fast as it has: a stop keeps its colours.
        ring.travel += f64::from(value[1]) * f64::from(dt);
        ring.look = ring_look(value, ring.travel);
        moving |= easing || value[1] > 0.001;
    }
    rings.retain(|ring| ring.wanted || ring.look.strength > 0.005);
    moving
}

/// The six eased values as the light they paint.
fn ring_look(value: [f32; 6], travel: f64) -> RingLook {
    let [strength, _, mix, r, g, b] = value;
    let at = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    RingLook {
        strength,
        travel,
        mix,
        colour: egui::Color32::from_rgb(at(r), at(g), at(b)),
    }
}

/// What a recall's ring wears at `ring`, as `[light, turn, mix, r, g, b]`.
fn ring_target(tokens: &Tokens, ring: RecallRing) -> [f32; 6] {
    let colour = |c: egui::Color32| [c.r(), c.g(), c.b()].map(|v| f32::from(v) / 255.0);
    let (strength, mix, tint) = match ring {
        RecallRing::Working => (1.0, 0.0, tokens.accent),
        RecallRing::Ready => (0.85, 0.0, tokens.accent),
        RecallRing::Wrong { left } => {
            let spent = f32::from(MAX_TRIES.saturating_sub(left)) / f32::from(MAX_TRIES);
            (0.55 + 0.45 * spent, 1.0, miss_red(tokens, spent))
        }
        RecallRing::Right => (0.9, 1.0, right_green(tokens)),
    };
    let turn = if ring == RecallRing::Working {
        1.0
    } else {
        0.0
    };
    let [r, g, b] = colour(tint);
    [strength, turn, mix, r, g, b]
}

/// Paints the rainbow and miss rings of recalls that are not focused now.
fn paint_recalls(
    ui: &Ui,
    tokens: &Tokens,
    shaded: &Shading,
    rings: &mut [RecallClock],
    strongest: &mut f32,
    painted: &mut Vec<(RecallMark, RingLook)>,
) {
    let ctx = ui.ctx();
    let clip = ui.clip_rect();
    for ring in rings.iter_mut() {
        let Some(rects) = recall_fit(shaded, ring.key) else {
            ring.rects.clear();
            continue;
        };
        if ring.rects.as_slice() != rects {
            ring.rects = rects.to_vec();
        }
        painted.push((ring.mark, ring.look));
        for group in crate::skill_outline::shape::groups(&ring.rects) {
            for line in group {
                // The pane's edge is the ring's edge, as it is the page's.
                if !clip.intersects(*line) {
                    continue;
                }
                if glow::paint_ring(ctx, ui.painter(), tokens, line.expand(0.5), 2.5, ring.look) {
                    *strongest = strongest.max(ring.look.strength);
                }
            }
        }
    }
}

/// Where a recall's ring sits: its word's boxes, if shaded now.
pub fn recall_fit(shaded: &Shading, key: (usize, usize)) -> Option<&[Rect]> {
    let word = shaded
        .iter()
        .find(|w| w.page == key.0 && w.chars.start == key.1)?;
    let rects = shaded.rects_of(word);
    (!rects.is_empty()).then_some(rects)
}

/// A travel value that never moves, so a finished word keeps its colours.
fn held_travel(mark: &RecallMark) -> f64 {
    (mark.page.wrapping_mul(31).wrapping_add(mark.start) % 97) as f64
}

/// The green a word wears once its right answer has been read.
pub(crate) fn right_green(t: &Tokens) -> egui::Color32 {
    if t.dark {
        egui::Color32::from_rgb(0x63, 0xc9, 0x8b)
    } else {
        egui::Color32::from_rgb(0x2e, 0x9e, 0x63)
    }
}

/// Rose for a first miss, near crimson as the hearts run out.
fn miss_red(t: &Tokens, spent: f32) -> egui::Color32 {
    let (soft, deep) = if t.dark {
        (
            egui::Color32::from_rgb(0xf0, 0x76, 0x84),
            egui::Color32::from_rgb(0xd8, 0x18, 0x2c),
        )
    } else {
        (
            egui::Color32::from_rgb(0xdd, 0x5a, 0x6a),
            egui::Color32::from_rgb(0xb2, 0x0e, 0x24),
        )
    };
    soft.lerp_to_gamma(deep, spent.clamp(0.0, 1.0))
}

fn to_page_boxes(rects: &[Rect], sheets: &[Sheet]) -> Vec<(usize, Bounds)> {
    let mut out = Vec::with_capacity(rects.len());
    for r in rects {
        let Some(sheet) = sheets.iter().find(|s| s.rect.intersects(r.expand(1.0))) else {
            return Vec::new();
        };
        let (x0, y0) = sheet.to_page(r.min);
        let (x1, y1) = sheet.to_page(r.max);
        out.push((sheet.page, Bounds { x0, y0, x1, y1 }));
    }
    out
}

fn from_page_boxes(boxes: &[(usize, Bounds)], sheets: &[Sheet]) -> Vec<Rect> {
    boxes
        .iter()
        .filter_map(|(page, b)| {
            let sheet = sheets.iter().find(|s| s.page == *page)?;
            Some(sheet.to_screen(*b))
        })
        .collect()
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use egui::{Pos2, pos2};
    use mareader_appearance::Appearance;

    fn sample_sheet(offset_y: f32) -> Sheet {
        let rect = Rect::from_min_max(pos2(20.0, 40.0 + offset_y), pos2(620.0, 840.0 + offset_y));
        Sheet {
            page: 0,
            rect,
            shown: rect,
            scale: 1.0,
        }
    }

    #[test]
    fn a_recall_ring_only_fits_where_its_word_is() {
        let mut shaded = Shading::default();
        let boxes = [Rect::from_min_size(
            pos2(10.0, 10.0),
            egui::vec2(40.0, 16.0),
        )];
        shaded.push_for_test(2, 30..36, &boxes);
        assert_eq!(recall_fit(&shaded, (2, 30)), Some(&boxes[..]));
        // Another page, or the same place on one: nothing to sit on.
        assert_eq!(recall_fit(&shaded, (3, 30)), None);
        assert_eq!(recall_fit(&shaded, (2, 36)), None);
    }

    #[test]
    fn reactive_vocab_wipes_in_reverse_concurrently_with_ring_intro() {
        let ctx = Context::default();
        let pane = PaneId(1);
        let step = |t: f64, rec: Option<(usize, usize)>| {
            let raw = egui::RawInput {
                time: Some(t),
                ..Default::default()
            };
            let mut focus = PaneFocus::default();
            let mut full = ctx.run_ui(raw, |ui| {
                focus = step_pane(ui.ctx(), pane, None, rec, None, NO_RINGS, None);
            });
            full.textures_delta.clear();
            let ring = focus
                .state
                .as_ref()
                .unwrap()
                .lock()
                .unwrap()
                .tracks
                .first()
                .map_or(0.0, |tr| tr.ring_strength(t, true).0);
            (focus.vocab_mod(0, 12), ring)
        };

        let ((a0, p0), r0) = step(1.0, Some((0, 12)));
        assert_eq!((a0, p0), (1.0, 1.0), "starts full width at click frame");
        assert_eq!(r0, 0.0);

        let ((a_mid, p_mid), r_mid) = step(1.08, Some((0, 12)));
        assert_eq!(a_mid, 1.0, "opacity stays solid while width wipes");
        assert!(p_mid > 0.15 && p_mid < 0.85, "wiping in reverse: {p_mid}");
        assert!(
            r_mid > 0.45 && r_mid < 0.99,
            "ring intro concurrent: {r_mid}"
        );

        let ((a_done, p_done), r_full) = step(1.35, Some((0, 12)));
        assert_eq!((a_done, p_done), (0.0, 0.0));
        assert!((r_full - 1.0).abs() < 1e-5);
    }

    #[test]
    fn normal_note_skips_wipe_out_and_sweeps_highlight_on_release() {
        let ctx = Context::default();
        let pane = PaneId(2);
        let mark = MarkId(42);
        let run = |t: f64, note: Option<(MarkId, bool)>| {
            let raw = egui::RawInput {
                time: Some(t),
                ..Default::default()
            };
            let mut out = PaneFocus::default();
            let mut full = ctx.run_ui(raw, |ui| {
                out = step_pane(ui.ctx(), pane, note, None, None, NO_RINGS, None);
            });
            full.textures_delta.clear();
            out
        };

        for placeholder in [false, true] {
            let f0 = run(1.0, Some((mark, placeholder)));
            assert_eq!(
                f0.mark_mod(mark),
                (0.0, 0.0),
                "note focus skips wipe-out ({placeholder})"
            );
            let f_mid = run(1.08, Some((mark, placeholder)));
            assert_eq!(f_mid.mark_mod(mark), (0.0, 0.0));
            let f_rel = run(1.35, None);
            let (alpha, prog) = f_rel.mark_mod(mark);
            assert_eq!(alpha, 1.0);
            assert!(prog < 0.05, "starts left-to-right draw from 0: {prog}");
            let f_sweep = run(1.55, None);
            let (_, prog_mid) = f_sweep.mark_mod(mark);
            assert!(prog_mid > 0.35 && prog_mid < 0.99);
            let f_end = run(2.0, None);
            assert_eq!(f_end.mark_mod(mark), (1.0, 1.0));
        }
    }

    #[test]
    fn settled_or_closed_focus_ring_plays_smooth_fade_out_outro_across_scroll() {
        let ctx = Context::default();
        let tokens = Tokens::new(&Appearance::default());
        let pane = PaneId(3);
        let word_rect = Rect::from_min_max(pos2(120.0, 160.0), pos2(200.0, 182.0));

        let paint_frame = |t: f64, rec: Option<(usize, usize)>, has_word: bool, scroll: f32| {
            let raw = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(800.0, 900.0))),
                time: Some(t),
                ..Default::default()
            };
            let mut full = ctx.run_ui(raw, |ui| {
                let focus = step_pane(ui.ctx(), pane, None, rec, None, NO_RINGS, None);
                let sheet = sample_sheet(scroll);
                let mut shaded = Shading::default();
                if has_word {
                    let moved = word_rect.translate(egui::vec2(0.0, scroll));
                    shaded.push_for_test(0, 10..15, &[moved]);
                }
                paint(ui, &tokens, &[], &shaded, &[sheet], &focus);
            });
            full.textures_delta.clear();
            painted_ring_strength(&ctx, pane)
        };

        let _ = paint_frame(1.0, Some((0, 10)), true, 0.0);
        let open_s = paint_frame(1.30, Some((0, 10)), true, 0.0);
        assert!((open_s - 1.0).abs() < 1e-4, "fully open: {open_s}");

        // Close and settle word (`has_word = false`) while scrolling `-24pt`.
        let out_early = paint_frame(1.40, None, false, -24.0);
        let out_mid = paint_frame(1.55, None, false, -24.0);
        let out_late = paint_frame(1.75, None, false, -24.0);
        let out_done = paint_frame(1.95, None, false, -24.0);
        assert!(
            out_early > 0.85,
            "ring does not vanish on close: {out_early}"
        );
        assert!(
            out_mid > 0.30 && out_mid < out_early,
            "fading smoothly: {out_mid}"
        );
        assert!(
            out_late > 0.02 && out_late < out_mid,
            "soft outro tail: {out_late}"
        );
        assert_eq!(out_done, 0.0, "cleanly gone once outro completes");
    }

    /// Every ring state names the light it leaves, and two leave none.
    #[test]
    fn each_ring_state_names_the_light_it_leaves() {
        assert_eq!(Ring::Quiet.wheel(), None, "a failed check says nothing");
        assert_eq!(Ring::Focus.wheel(), None, "the field's own ring has it");
        assert_eq!(Ring::Checking.wheel(), Some(RecallRing::Working));
        assert_eq!(Ring::Unread.wheel(), Some(RecallRing::Ready));
        assert_eq!(Ring::Right.wheel(), Some(RecallRing::Right));
        let missed = Some(RecallRing::Wrong { left: 1 });
        assert_eq!(Ring::Miss { left: 1 }.wheel(), missed, "red while owed");
    }
}
