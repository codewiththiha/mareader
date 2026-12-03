//! Minimalist AI-judged recall surface beside a shaded word.
//!
//! Shares [`shared::growing_input`] with Notes, flips `[CEFR] [POS]` and
//! hearts so the input hugs the word, retries inline, and morphs on finish.

use std::ops::Range;

use egui::{
    Color32, Context, CornerRadius, FontId, Id, Key, Margin, Modifiers, Rect, RichText, Sense,
    Shadow, Stroke, StrokeKind, TextFormat, Ui, Vec2, pos2, vec2,
};
use mareader_appearance::{Stage, Timeline};
use mareader_engine::study_mode::{Action, Ask, Recalling, Word};
use mareader_study::mode::{MAX_TRIES, Outcome, Phase, Pos, Recall, Verdict, Written};
use mareader_workspace::PaneId;

use super::deck::send;
use super::satellites::{self, Satellites};
use crate::bubble::{Bubble, Side};
use crate::icons::Icon;
use crate::shared;
use crate::theme::{self, Tokens};
use crate::ui_command::Commands;

/// Action labels exposed for accessibility and integration tests.
pub const CHECK: &str = "Check";
pub const UNSURE: &str = "I don’t know";
pub const SHOW: &str = "Show answer";
pub const AGAIN: &str = "Try again";
pub const KEEP: &str = "Keep practising";
pub const MEMORIZED: &str = "Memorized";
pub const GOT_IT: &str = "Got it";
pub const RETRY: &str = "Retry";
pub const CANCEL: &str = "Cancel";
pub const CLOSE: &str = "Close recall";
/// Placeholder inside the minimalist recall input.
pub const HINT: &str = "Meaning, in any language…";

const WIDTH: f32 = 324.0;
const SATELLITE_GAP: f32 = 7.0;
const INPUT: &str = "recall-input";

/// The recall's painted state, kept by the engine's absence so the outro can
/// still draw the surface it is closing. The jobs and tickets are gone with
/// the engine; their answers to the paint are frozen here.
#[derive(Clone)]
struct Snapshot {
    pane: PaneId,
    word: Word,
    recall: Recall,
    class: Option<Pos>,
    hint: Option<String>,
    writing_back: bool,
    answer: String,
    failure: Option<String>,
    back: Option<Written>,
}

impl Snapshot {
    fn of(recalling: &Recalling) -> Self {
        Self {
            pane: recalling.pane,
            word: recalling.word.clone(),
            recall: recalling.recall.clone(),
            class: recalling.class(),
            hint: recalling.hint(),
            writing_back: recalling.writing_back(),
            answer: recalling.answer.clone(),
            failure: recalling.failure.clone(),
            back: recalling.back.clone(),
        }
    }
}

#[derive(Clone)]
struct MissBanner {
    verdict: Option<Verdict>,
    feedback: String,
    hint: Option<String>,
}

/// Ephemeral recall UI state: draft text, focus tracking, and feedback cache.
#[derive(Default)]
pub struct Draft {
    text: String,
    word: Option<(PaneId, usize, Range<usize>)>,
    focused: Option<u8>,
    pos_seen_at: Option<f64>,
    last_rect: Option<Rect>,
    miss_cache: Option<MissBanner>,
    dismissed_try: Option<u8>,
}

impl Draft {
    /// Follows the recall being shown; true when a new subject arrived and
    /// the surfaces' stages should restart their intros.
    fn follow(&mut self, recalling: &Recalling, now: f64) -> bool {
        let word = &recalling.word;
        let current = Some((recalling.pane, word.page, word.chars.clone()));
        let changed = self.word != current;
        if changed {
            self.word = current;
            self.text.clear();
            self.focused = None;
            self.pos_seen_at = None;
            self.last_rect = None;
            self.miss_cache = None;
            self.dismissed_try = None;
        }
        if recalling.class().is_some() && self.pos_seen_at.is_none() {
            self.pos_seen_at = Some(now);
        }
        changed
    }
}

/// The popup's stage: it blooms up from the word and tucks away into it.
fn surface_stage() -> Stage {
    Stage::new()
        .intro(Timeline::bloom_in(0.24, 0.96, 6.0))
        .outro(Timeline::tuck_out(0.18, 0.94, 9.0))
}

/// The input's stage: it settles toward the word behind the surface.
fn input_stage() -> Stage {
    Stage::new().intro(Timeline::rise_in(0.26, 9.0))
}

/// Anchors the minimalist recall input and satellites beside `at` in `room`.
pub fn show(
    ctx: &Context,
    recalling: &Recalling,
    (at, room): (Rect, Rect),
    draft: &mut Draft,
    out: &mut Commands,
) {
    let now = ctx.input(|i| i.time);
    let fresh = draft.follow(recalling, now);
    let pane = recalling.pane;

    let ring_at = crate::focus_ring::ring_rect(at);
    let id = Id::new(("study-recall", pane));
    let snap = Snapshot::of(recalling);
    let frame = shared::stage::open(ctx, id, &surface_stage(), now, fresh, snap.clone());
    let input = shared::stage::open(ctx, id.with(INPUT), &input_stage(), now, fresh, ());
    if clicked_outside(ctx, draft.last_rect, ring_at)
        && dismissible_on_outside(recalling.recall.phase)
    {
        send(out, recall(pane, Ask::Close));
        draft.last_rect = None;
    }

    let t = Tokens::get(ctx);
    let bubble = Bubble {
        id,
        at: ring_at,
        room,
        width: WIDTH.min(room.width() - 32.0).max(196.0),
        margin: Margin::ZERO,
        snug: false,
        prefer: Side::Above,
    };
    let opened = Bubble::opened_at(ctx, id).unwrap_or(now);
    let gap = crate::focus_ring::RING_GAP;
    let (rect, _) = bubble.show_bare_with_side(ctx, gap, |ui, cap, side| {
        ui.spacing_mut().item_spacing.y = 0.0;
        let mut pose = frame;
        if side == Side::Below {
            pose.offset[1] = -pose.offset[1];
        }
        shared::stage::apply(ui, &pose, ring_at.center());
        let rise = input.offset[1].max(0.0);
        let fade = input.alpha.clamp(0.0, 1.0);
        match side {
            Side::Above => {
                // Satellites ride above feedback so input hugs the word.
                satellite_bar(ui, id, &snap, draft, opened, false, &t, out);
                animated_miss_banner(ui, id, &snap, draft, true, &t);
                ui.add_space(SATELLITE_GAP);
                ui.scope(|ui| {
                    ui.multiply_opacity(fade);
                    main_surface(ui, &snap, draft, cap, &t, out);
                    ui.add_space(rise);
                });
            }
            Side::Below => {
                // Input hugs the word on top; feedback sits before satellites.
                ui.scope(|ui| {
                    ui.add_space(rise);
                    ui.multiply_opacity(fade);
                    main_surface(ui, &snap, draft, cap, &t, out);
                });
                ui.add_space(SATELLITE_GAP);
                animated_miss_banner(ui, id, &snap, draft, false, &t);
                satellite_bar(ui, id, &snap, draft, opened, true, &t, out);
            }
        }
    });
    draft.last_rect = Some(rect);

    if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
        send(out, recall(pane, Ask::Close));
    }
}

/// Paints the recall's outro from the frozen snapshot once the engine's own
/// recall is gone; nothing at all when no presence is playing.
pub fn closing(
    ctx: &Context,
    pane: PaneId,
    room: Rect,
    spans: impl FnOnce(&[(usize, Range<usize>)]) -> Option<Rect>,
    draft: &mut Draft,
) {
    let now = ctx.input(|i| i.time);
    let id = Id::new(("study-recall", pane));
    let Some((frame, snap)) = shared::stage::ending::<Snapshot>(ctx, id, now) else {
        return;
    };
    let _ = shared::stage::ending::<()>(ctx, id.with(INPUT), now);
    let _ = ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape));
    let _ = ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter));
    let _ = ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::Enter));
    let span = [(snap.word.page, snap.word.chars.clone())];
    let Some(at) = spans(&span) else {
        return;
    };
    let ring_at = crate::focus_ring::ring_rect(at);
    let t = Tokens::get(ctx);
    let opened = Bubble::opened_at(ctx, id).unwrap_or(now);
    let gap = crate::focus_ring::RING_GAP;
    let bubble = Bubble {
        id,
        at: ring_at,
        room,
        width: WIDTH.min(room.width() - 32.0).max(196.0),
        margin: Margin::ZERO,
        snug: false,
        prefer: Side::Above,
    };
    let mut scratch: Commands = Vec::new();
    let (rect, _) = bubble.show_bare_with_side(ctx, gap, |ui, cap, side| {
        ui.disable();
        ui.spacing_mut().item_spacing.y = 0.0;
        let mut pose = frame;
        if side == Side::Below {
            pose.offset[1] = -pose.offset[1];
        }
        shared::stage::apply(ui, &pose, ring_at.center());
        match side {
            Side::Above => {
                satellite_bar(ui, id, &snap, draft, opened, false, &t, &mut scratch);
                animated_miss_banner(ui, id, &snap, draft, true, &t);
                ui.add_space(SATELLITE_GAP);
                main_surface(ui, &snap, draft, cap, &t, &mut scratch);
            }
            Side::Below => {
                main_surface(ui, &snap, draft, cap, &t, &mut scratch);
                ui.add_space(SATELLITE_GAP);
                animated_miss_banner(ui, id, &snap, draft, false, &t);
                satellite_bar(ui, id, &snap, draft, opened, true, &t, &mut scratch);
            }
        }
    });
    draft.last_rect = Some(rect);
}

fn clicked_outside(ctx: &Context, surface: Option<Rect>, word: Rect) -> bool {
    let Some(surface) = surface else {
        return false;
    };
    ctx.input(|i| {
        i.pointer
            .press_origin()
            .filter(|_| i.pointer.any_pressed())
            .is_some_and(|p| !surface.expand(4.0).contains(p) && !word.expand(4.0).contains(p))
    })
}

fn dismissible_on_outside(phase: Phase) -> bool {
    matches!(phase, Phase::Input | Phase::Result | Phase::Failed)
}

fn recall(pane: PaneId, ask: Ask) -> Action {
    Action::Recall { pane, ask }
}

#[allow(clippy::too_many_arguments)]
fn satellite_bar(
    ui: &mut Ui,
    id: Id,
    snap: &Snapshot,
    draft: &Draft,
    opened: f64,
    outward_down: bool,
    t: &Tokens,
    out: &mut Commands,
) {
    let phase = snap.recall.phase;
    let can_skip =
        matches!(phase, Phase::Input) || (phase == Phase::Result && snap.recall.can_try());
    let pos_name = snap.class.map(|c| c.name());
    let attempts_used = if phase == Phase::Revealed {
        MAX_TRIES
    } else {
        snap.recall.attempts
    };
    let sat = Satellites {
        id,
        band: snap.word.band,
        pos: pos_name,
        attempts_used,
        show_give_up: can_skip,
        give_up_label: UNSURE,
        opened,
        pos_opened: draft.pos_seen_at.unwrap_or(opened),
        outward_down,
    };
    if satellites::show(ui, &sat, t) {
        send(out, recall(snap.pane, Ask::Reveal));
    }
}

/// Animated miss feedback slot expanding between the satellites and the input.
fn animated_miss_banner(
    ui: &mut Ui,
    id: Id,
    snap: &Snapshot,
    draft: &mut Draft,
    above_input: bool,
    t: &Tokens,
) {
    let raw_miss = snap.recall.phase == Phase::Result && snap.recall.can_try();
    let active = raw_miss && draft.dismissed_try != Some(snap.recall.attempts);
    if active {
        draft.miss_cache = Some(MissBanner {
            verdict: snap.recall.verdict,
            feedback: snap.recall.feedback.clone(),
            hint: snap.hint.clone(),
        });
    }
    let target = if active { 1.0 } else { 0.0 };
    let presence = shared::choreo::grow(ui.ctx(), id.with("miss-slot"), target, 0.22);
    if presence <= 0.005 {
        if !active {
            draft.miss_cache = None;
        }
        return;
    }
    let Some(miss) = draft.miss_cache.clone() else {
        return;
    };
    paint_miss_slot(
        ui,
        id,
        &miss,
        presence,
        (above_input, active),
        snap.recall.attempts,
        draft,
        t,
    );
}

#[allow(clippy::too_many_arguments)]
fn paint_miss_slot(
    ui: &mut Ui,
    id: Id,
    miss: &MissBanner,
    presence: f32,
    (above_input, active): (bool, bool),
    attempts: u8,
    draft: &mut Draft,
    t: &Tokens,
) {
    let alpha = presence.clamp(0.0, 1.0);
    let avail_w = ui.available_width().max(120.0);
    let (title, tone) = verdict_label(miss.verdict, t);
    let mut job1 = egui::text::LayoutJob::default();
    job1.wrap.max_width = (avail_w - 44.0).max(60.0);
    job1.append(
        title,
        0.0,
        TextFormat::simple(theme::medium(t.text_small), tone.gamma_multiply(alpha)),
    );
    if !miss.feedback.is_empty() {
        let body_fmt = TextFormat::simple(
            FontId::proportional(t.text_small),
            t.ink.gamma_multiply(alpha),
        );
        job1.append(&miss.feedback, 6.0, body_fmt);
    }
    let g1 = ui.fonts_mut(|f| f.layout_job(job1));
    let g1_h = g1.size().y;
    let g2 = miss.hint.as_ref().map(|h| {
        let mut j = egui::text::LayoutJob::simple(
            h.clone(),
            FontId::proportional(t.text_small),
            t.muted.gamma_multiply(alpha),
            (avail_w - 22.0).max(60.0),
        );
        j.wrap.max_width = (avail_w - 22.0).max(60.0);
        ui.fonts_mut(|f| f.layout_job(j))
    });
    let full_h = 16.0 + g1_h + g2.as_ref().map_or(0.0, |g| 4.0 + g.size().y);

    if above_input {
        ui.add_space(SATELLITE_GAP * presence);
    }
    let (slot, slot_resp) =
        ui.allocate_exact_size(vec2(avail_w, full_h * presence), Sense::hover());
    slot_resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, true, title));
    if !above_input {
        ui.add_space(SATELLITE_GAP * presence);
    }

    let card_y = if above_input {
        slot.max.y - full_h
    } else {
        slot.min.y
    };
    let card = Rect::from_min_size(pos2(slot.min.x, card_y), vec2(avail_w, full_h));
    let clip = ui.painter().with_clip_rect(slot.expand2(vec2(14.0, 2.0)));
    let shade = Shadow {
        offset: [0, 3],
        blur: 10,
        spread: 0,
        color: t.shadow.gamma_multiply(0.55 * alpha),
    };
    clip.add(shade.as_shape(card, CornerRadius::same(10)));
    clip.rect_filled(card, CornerRadius::same(10), t.paper.gamma_multiply(alpha));
    clip.rect_stroke(
        card,
        CornerRadius::same(10),
        Stroke::new(1.0, tone.gamma_multiply(0.38 * alpha)),
        StrokeKind::Inside,
    );
    clip.galley(card.min + vec2(11.0, 8.0), g1, Color32::WHITE);
    if let (Some(g2), Some(hint_text)) = (g2, &miss.hint) {
        let hint_pos = pos2(card.min.x + 11.0, card.min.y + 12.0 + g1_h);
        let hint_rect = Rect::from_min_size(hint_pos, g2.size());
        let mut sub = ui.new_child(egui::UiBuilder::new().max_rect(slot));
        sub.allocate_rect(hint_rect, Sense::hover())
            .widget_info(|| {
                egui::WidgetInfo::labeled(egui::WidgetType::Label, true, hint_text.clone())
            });
        clip.galley(hint_pos, g2, Color32::WHITE);
    }
    let x_rect = Rect::from_min_size(pos2(card.max.x - 24.0, card.min.y + 6.0), Vec2::splat(18.0));
    let mut x_ink = t.muted;
    if active {
        let resp = ui
            .interact(x_rect, id.with("dismiss-miss"), Sense::click())
            .on_hover_text("Hide feedback");
        resp.widget_info(|| {
            egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "Hide feedback")
        });
        if resp.hovered() {
            x_ink = t.ink;
        }
        if resp.clicked() {
            draft.dismissed_try = Some(attempts);
        }
    }
    let c = x_rect.center();
    let d = 3.5;
    let stroke = Stroke::new(1.3, x_ink.gamma_multiply(0.75 * alpha));
    clip.line_segment([pos2(c.x - d, c.y - d), pos2(c.x + d, c.y + d)], stroke);
    clip.line_segment([pos2(c.x + d, c.y - d), pos2(c.x - d, c.y + d)], stroke);
}

fn main_surface(
    ui: &mut Ui,
    snap: &Snapshot,
    draft: &mut Draft,
    cap: f32,
    t: &Tokens,
    out: &mut Commands,
) {
    match snap.recall.phase {
        Phase::Input | Phase::Judging => input_box(ui, snap, draft, cap, out),
        Phase::Result if snap.recall.can_try() => input_box(ui, snap, draft, cap, out),
        Phase::Result => {
            // Zero hearts left: auto-reveal and morph into the meaning card.
            send(out, recall(snap.pane, Ask::Reveal));
            revealed(ui, snap, t, out);
        }
        Phase::Ask => ask(ui, snap, t, out),
        Phase::Revealed => revealed(ui, snap, t, out),
        Phase::Failed => failed(ui, snap, t, out),
    }
}

fn input_box(ui: &mut Ui, snap: &Snapshot, draft: &mut Draft, cap: f32, out: &mut Commands) {
    let pane = snap.pane;
    let judging = snap.recall.phase == Phase::Judging;
    let ready = !draft.text.trim().is_empty();
    let max_h = (cap - 72.0).clamp(58.0, 180.0);
    let shown = shared::growing_input(&mut draft.text, Id::new(("study-recall-field", pane)))
        .hint(HINT)
        .send_label(CHECK)
        .send_enabled(ready)
        .enter_sends(true)
        .busy(judging)
        .max_height(max_h)
        .show(ui);

    if !judging && ui.is_enabled() {
        let tries = snap.recall.attempts;
        if draft.focused != Some(tries) {
            if draft.focused.replace(tries).is_some() {
                draft.text.clear();
            }
            shown.response.request_focus();
        }
    }
    if shown.submitted && !draft.text.trim().is_empty() {
        let answer = draft.text.clone();
        if snap.recall.phase == Phase::Result {
            send(out, recall(pane, Ask::Again));
        }
        send(out, recall(pane, Ask::Answer(answer)));
    }
}

fn ask(ui: &mut Ui, snap: &Snapshot, t: &Tokens, out: &mut Commands) {
    let pane = snap.pane;
    let id = Id::new(("study-recall-ask", pane));
    shared::minimal_surface(ui, id, t, |ui| {
        ui.spacing_mut().item_spacing.y = 6.0;
        let title = if snap.recall.attempts == 1 {
            "Correct, first try"
        } else {
            "Correct"
        };
        ui.label(
            RichText::new(title)
                .font(theme::medium(t.text))
                .color(t.accent),
        );
        feedback(ui, &snap.recall.feedback, t);
        let add = format!("Add “{}” to memorized?", snap.word.key.lemma);
        ui.label(
            RichText::new(add)
                .font(theme::medium(t.text_small))
                .color(t.ink),
        );
        ui.horizontal(|ui| {
            if ui.button(KEEP).clicked() {
                send(out, recall(pane, Ask::Finish(Outcome::Learning)));
            }
            let memorized = shared::primary_button(ui, Some(Icon::Check), MEMORIZED, t.accent, t);
            let enter = ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter));
            if ui.add(memorized).clicked() || enter {
                send(out, recall(pane, Ask::Finish(Outcome::Memorized)));
            }
        });
    });
}

fn revealed(ui: &mut Ui, snap: &Snapshot, t: &Tokens, out: &mut Commands) {
    let pane = snap.pane;
    let id = Id::new(("study-recall-revealed", pane));
    shared::minimal_surface(ui, id, t, |ui| {
        ui.spacing_mut().item_spacing.y = 6.0;
        if snap.recall.attempts >= MAX_TRIES && snap.recall.verdict.is_some() {
            let (title, tone) = verdict_label(snap.recall.verdict, t);
            ui.label(
                RichText::new(title)
                    .font(theme::medium(t.text_small))
                    .color(tone),
            );
            feedback(ui, &snap.recall.feedback, t);
        }
        ui.label(RichText::new("Meaning").size(t.text_small).color(t.muted));
        match &snap.back {
            Some(back) => {
                ui.label(RichText::new(&back.meaning).size(t.text).color(t.ink));
                if !back.synonyms.is_empty() {
                    ui.horizontal_wrapped(|ui| {
                        for synonym in &back.synonyms {
                            let chip = RichText::new(synonym).size(t.text_small);
                            ui.add(egui::Button::new(chip).sense(Sense::hover()));
                        }
                    });
                }
            }
            None if snap.writing_back => {
                ui.horizontal(|ui| {
                    ui.add(egui::Spinner::new().size(12.0));
                    ui.label(RichText::new("Writing the meaning…").color(t.muted));
                });
            }
            None => {
                let none = "The meaning couldn’t be written. Look it up after.";
                ui.label(RichText::new(none).size(t.text_small).color(t.muted));
            }
        }
        let saved = "Saved as missed. It will come back in Space.";
        ui.label(RichText::new(saved).size(t.text_small).color(t.muted));
        let done = shared::primary_button(ui, None, GOT_IT, t.accent, t);
        let enter = ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter));
        if ui.add(done).clicked() || enter {
            send(out, recall(pane, Ask::Finish(Outcome::Missed)));
        }
    });
}

fn failed(ui: &mut Ui, snap: &Snapshot, t: &Tokens, out: &mut Commands) {
    let pane = snap.pane;
    let id = Id::new(("study-recall-failed", pane));
    shared::minimal_surface(ui, id, t, |ui| {
        ui.spacing_mut().item_spacing.y = 6.0;
        let why = snap.failure.as_deref().unwrap_or_default();
        ui.label(RichText::new(why).size(t.text_small).color(t.danger));
        let kept = "Your answer is kept. Nothing was counted as an attempt.";
        ui.label(RichText::new(kept).size(t.text_small).color(t.muted));
        ui.horizontal(|ui| {
            if ui.button(CANCEL).clicked() {
                send(out, recall(pane, Ask::Close));
            }
            let retry = shared::primary_button(ui, Some(Icon::Rescan), RETRY, t.accent, t);
            if ui.add(retry).clicked() {
                send(out, recall(pane, Ask::Again));
                send(out, recall(pane, Ask::Answer(snap.answer.clone())));
            }
        });
    });
}

fn verdict_label(verdict: Option<Verdict>, t: &Tokens) -> (&'static str, egui::Color32) {
    match verdict {
        Some(Verdict::Close) => ("Almost", t.accent),
        _ => ("Not quite", t.danger),
    }
}

fn feedback(ui: &mut Ui, said: &str, t: &Tokens) {
    if !said.is_empty() {
        ui.label(RichText::new(said).size(t.text_small).color(t.ink));
    }
}
