//! Minimalist AI-judged recall surface beside a shaded word.
//!
//! Shares [`shared::growing_input`] with Notes, flips `[CEFR] [POS]` and
//! hearts so the input hugs the word, retries inline, and morphs on finish.

use std::ops::Range;

use egui::{
    Color32, Context, CornerRadius, FontId, Id, Key, Margin, Modifiers, Rect, RichText, Sense,
    Shadow, Stroke, StrokeKind, TextFormat, Ui, Vec2, pos2, vec2,
};
use mareader_choreo::{IntroSpec, intro_frame};
use mareader_engine::study_mode::{Action, Ask, Recalling};
use mareader_study::mode::{MAX_TRIES, Outcome, Phase, Verdict};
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
/// The `✕` satellite: stop the check and keep the field open.
pub const STOP: &str = "Stop checking";
pub const CLOSE: &str = "Close recall";
/// Placeholder inside the minimalist recall input.
pub const HINT: &str = "Meaning, in any language…";

const WIDTH: f32 = 324.0;
const SATELLITE_GAP: f32 = 7.0;
/// How long the recall takes to fade out when it is dismissed.
const CLOSING_SECS: f32 = 0.24;
/// How long the input takes to bounce up into place from below.
const INPUT_ENTER: f32 = 0.32;
/// How far the satellites lag the input on their way out.
const SATELLITE_LAG: f32 = 0.3;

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
    /// The try whose field wants the keyboard, till it holds it: a click can
    /// take the focus back on the very frame the field asks for it.
    focus_wanted: Option<u8>,
}

impl Draft {
    fn follow(&mut self, recalling: &Recalling, now: f64) {
        let word = &recalling.word;
        let current = Some((recalling.pane, word.page, word.chars.clone()));
        if self.word != current {
            self.word = current;
            // The word brings what was typed back with it.
            self.text.clone_from(&recalling.answer);
            self.pos_seen_at = None;
            self.last_rect = None;
            self.miss_cache = None;
            self.dismissed_try = None;
            // A word new to the draft asks for the keyboard.
            self.refocus();
        }
        if recalling.class().is_some() && self.pos_seen_at.is_none() {
            self.pos_seen_at = Some(now);
        }
    }

    /// Asks for the keyboard on the next pass: a new word, or a shade clicked.
    pub fn refocus(&mut self) {
        self.focused = None;
    }
}

/// How the recall surface is moving: its entrance, and its leaving.
#[derive(Clone, Copy, Debug)]
struct Motion {
    /// How solid the input paints, `0..=1`.
    input: f32,
    /// How solid the satellites paint, `0..=1`.
    satellites: f32,
    /// Whether the recall is on its way out.
    leaving: bool,
    /// How far below its resting place the input sits, bouncing up on entrance.
    lift: f32,
}

impl Motion {
    /// The motion at `now`; the entrance is held once the exit begins.
    fn of(recalling: &Recalling, opened: f64, now: f64, enter: f32) -> Self {
        // Held at close-start: a close fades down, never brightening back.
        let held = recalling.closing_start().unwrap_or(now);
        let spec = IntroSpec {
            duration: enter,
            ..IntroSpec::INPUT
        };
        let (entrance, _) = intro_frame((held - opened).max(0.0) as f32, 0, spec);
        let closing = recalling.closing_progress(now);
        let satellites = ((closing - SATELLITE_LAG) / (1.0 - SATELLITE_LAG)).clamp(0.0, 1.0);
        Self {
            input: entrance.opacity.clamp(0.0, 1.0) * (1.0 - closing),
            satellites: 1.0 - satellites,
            leaving: recalling.closing(),
            // The spring offsets up; flip it so the field rises from below.
            lift: -entrance.offset[1],
        }
    }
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
    draft.follow(recalling, now);
    let pane = recalling.pane;

    let ring_at = crate::focus_ring::ring_rect(at);
    // Keep drawing on the dismiss pass so the open clock never resets.
    if !recalling.closing()
        && clicked_outside(ctx, draft.last_rect, ring_at)
        && dismissible_on_outside(recalling.recall.phase)
    {
        send(out, recall(pane, close(ctx)));
    }

    let id = Id::new(("study-recall", pane));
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
    let motion = Motion::of(
        recalling,
        opened,
        now,
        crate::motion::secs(ctx, INPUT_ENTER),
    );
    ctx.data_mut(|d| {
        d.insert_temp(Id::new(("study-recall-alpha", pane)), motion.input);
        d.insert_temp(
            Id::new(("study-recall-satellites", pane)),
            motion.satellites,
        );
        d.insert_temp(Id::new(("study-recall-lift", pane)), motion.lift);
        d.insert_temp(Id::new(("study-recall-text", pane)), draft.text.clone());
    });
    // Keep the bounce rising until it settles (the satellites drive the exit).
    if motion.lift != 0.0 {
        ctx.request_repaint();
    }
    let (rect, _) = bubble.show_floating_with_side(ctx, gap, |ui, cap, side| {
        ui.spacing_mut().item_spacing.y = 0.0;
        match side {
            Side::Above => {
                // Satellites ride above feedback so input hugs the word.
                satellite_bar(ui, id, recalling, draft, opened, false, &motion, &t, out);
                animated_miss_banner(ui, id, recalling, draft, true, &motion, &t);
                ui.add_space(SATELLITE_GAP);
                main_surface(ui, recalling, draft, cap, &motion, &t, out);
            }
            Side::Below => {
                // Input hugs the word on top; feedback sits before satellites.
                main_surface(ui, recalling, draft, cap, &motion, &t, out);
                ui.add_space(SATELLITE_GAP);
                animated_miss_banner(ui, id, recalling, draft, false, &motion, &t);
                satellite_bar(ui, id, recalling, draft, opened, true, &motion, &t, out);
            }
        }
    });
    draft.last_rect = Some(rect);
    ctx.data_mut(|d| d.insert_temp(Id::new(("study-recall-rect", pane)), rect));

    if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
        send(out, recall(pane, close(ctx)));
    }
}

fn clicked_outside(ctx: &Context, surface: Option<Rect>, word: Rect) -> bool {
    let Some(surface) = surface else {
        return false;
    };
    let press = ctx.input(|i| i.pointer.press_origin().filter(|_| i.pointer.any_pressed()));
    let Some(p) = press else {
        return false;
    };
    // A press on the corner's stack is the corner's: it stops the job alone.
    !surface.expand(4.0).contains(p)
        && !word.expand(4.0).contains(p)
        && !crate::activity::stack::over(ctx, p)
}

fn dismissible_on_outside(phase: Phase) -> bool {
    matches!(phase, Phase::Input | Phase::Result | Phase::Failed)
}

fn recall(pane: PaneId, ask: Ask) -> Action {
    Action::Recall { pane, ask }
}

pub fn surface(ctx: &Context, pane: PaneId) -> Option<Rect> {
    ctx.data(|d| d.get_temp::<Rect>(Id::new(("study-recall-rect", pane))))
}

/// How solid the recall painted its input in the latest pass, for tests.
pub fn painted_alpha(ctx: &Context, pane: PaneId) -> Option<f32> {
    ctx.data(|d| d.get_temp::<f32>(Id::new(("study-recall-alpha", pane))))
}

/// How solid the recall painted its satellites in the latest pass.
pub fn painted_satellites(ctx: &Context, pane: PaneId) -> Option<f32> {
    ctx.data(|d| d.get_temp::<f32>(Id::new(("study-recall-satellites", pane))))
}

/// The text the recall's input held in the latest pass, for tests.
pub fn painted_text(ctx: &Context, pane: PaneId) -> Option<String> {
    ctx.data(|d| d.get_temp::<String>(Id::new(("study-recall-text", pane))))
}

/// How far below its resting place the recall input painted in the latest pass.
pub fn painted_lift(ctx: &Context, pane: PaneId) -> Option<f32> {
    ctx.data(|d| d.get_temp::<f32>(Id::new(("study-recall-lift", pane))))
}

/// The ask that closes the recall, with the closing the motion allows.
///
/// With motion off there is no closing: the recall goes at once.
fn close(ctx: &Context) -> Ask {
    Ask::Close {
        secs: f64::from(crate::motion::secs(ctx, CLOSING_SECS)),
    }
}

#[allow(clippy::too_many_arguments)]
fn satellite_bar(
    ui: &mut Ui,
    id: Id,
    recalling: &Recalling,
    draft: &Draft,
    opened: f64,
    outward_down: bool,
    motion: &Motion,
    t: &Tokens,
    out: &mut Commands,
) {
    let phase = recalling.recall.phase;
    let can_skip =
        matches!(phase, Phase::Input) || (phase == Phase::Result && recalling.recall.can_try());
    let pos_name = recalling.class().map(|c| c.name());
    let attempts_used = if phase == Phase::Revealed {
        MAX_TRIES
    } else {
        recalling.recall.attempts
    };
    let sat = Satellites {
        id,
        band: recalling.word.band,
        pos: pos_name,
        attempts_used,
        show_give_up: can_skip,
        give_up_label: UNSURE,
        checking: recalling.judging().is_some(),
        cancel_label: STOP,
        opened,
        pos_opened: draft.pos_seen_at.unwrap_or(opened),
        outward_down,
        exit: motion.satellites,
    };
    match satellites::show(ui, &sat, t) {
        satellites::Asked::Reveal => send(out, recall(recalling.pane, Ask::Reveal)),
        satellites::Asked::Cancel => send(out, recall(recalling.pane, Ask::Cancel)),
        satellites::Asked::None => {}
    }
}

/// Animated miss feedback slot expanding between the satellites and the input.
fn animated_miss_banner(
    ui: &mut Ui,
    id: Id,
    recalling: &Recalling,
    draft: &mut Draft,
    above_input: bool,
    motion: &Motion,
    t: &Tokens,
) {
    let raw_miss = recalling.recall.phase == Phase::Result && recalling.recall.can_try();
    let active = raw_miss && draft.dismissed_try != Some(recalling.recall.attempts);
    if active {
        draft.miss_cache = Some(MissBanner {
            verdict: recalling.recall.verdict,
            feedback: recalling.recall.feedback.clone(),
            hint: recalling.hint(),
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
        presence * motion.input,
        (above_input, active),
        recalling.recall.attempts,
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
    recalling: &Recalling,
    draft: &mut Draft,
    cap: f32,
    motion: &Motion,
    t: &Tokens,
    out: &mut Commands,
) {
    match recalling.recall.phase {
        Phase::Input | Phase::Judging => input_box(ui, recalling, draft, cap, motion, out),
        Phase::Result if recalling.recall.can_try() => {
            input_box(ui, recalling, draft, cap, motion, out)
        }
        Phase::Result => {
            // Zero hearts left: auto-reveal and morph into the meaning card.
            send(out, recall(recalling.pane, Ask::Reveal));
            revealed(ui, recalling, t, out);
        }
        Phase::Ask => ask(ui, recalling, t, out),
        Phase::Revealed => revealed(ui, recalling, t, out),
        Phase::Failed => failed(ui, recalling, t, out),
    }
}

fn input_box(
    ui: &mut Ui,
    recalling: &Recalling,
    draft: &mut Draft,
    cap: f32,
    motion: &Motion,
    out: &mut Commands,
) {
    let pane = recalling.pane;
    let judging = recalling.recall.phase == Phase::Judging;
    let ready = !draft.text.trim().is_empty();
    let max_h = (cap - 72.0).clamp(58.0, 180.0);
    let shown = shared::growing_input(&mut draft.text, Id::new(("study-recall-field", pane)))
        .hint(HINT)
        .send_label(CHECK)
        .send_enabled(ready)
        .enter_sends(true)
        .busy(judging)
        .max_height(max_h)
        .alpha(motion.input)
        .inert(motion.leaving)
        .rise(motion.lift)
        .show(ui);

    if !judging && !motion.leaving {
        let tries = recalling.recall.attempts;
        // A retry starts empty; the same try keeps what it was answered with.
        if draft.focused.is_some_and(|had| had < tries) {
            draft.text.clear();
        }
        if draft.focused != Some(tries) {
            draft.focus_wanted = Some(tries);
        }
        if draft.focus_wanted == Some(tries) {
            if shown.response.has_focus() {
                draft.focus_wanted = None;
            } else {
                shown.response.request_focus();
            }
        }
        draft.focused = Some(tries);
    }
    if shown.submitted && !draft.text.trim().is_empty() {
        let answer = draft.text.clone();
        if recalling.recall.phase == Phase::Result {
            send(out, recall(pane, Ask::Again));
        }
        send(out, recall(pane, Ask::Answer(answer)));
    }
}

fn ask(ui: &mut Ui, recalling: &Recalling, t: &Tokens, out: &mut Commands) {
    let pane = recalling.pane;
    let id = Id::new(("study-recall-ask", pane));
    shared::minimal_surface(ui, id, t, |ui| {
        ui.spacing_mut().item_spacing.y = 6.0;
        let title = if recalling.recall.attempts == 1 {
            "Correct, first try"
        } else {
            "Correct"
        };
        ui.label(
            RichText::new(title)
                .font(theme::medium(t.text))
                .color(t.accent),
        );
        feedback(ui, &recalling.recall.feedback, t);
        let add = format!("Add “{}” to memorized?", recalling.word.key.lemma);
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

fn revealed(ui: &mut Ui, recalling: &Recalling, t: &Tokens, out: &mut Commands) {
    let pane = recalling.pane;
    let id = Id::new(("study-recall-revealed", pane));
    shared::minimal_surface(ui, id, t, |ui| {
        ui.spacing_mut().item_spacing.y = 6.0;
        if recalling.recall.attempts >= MAX_TRIES && recalling.recall.verdict.is_some() {
            let (title, tone) = verdict_label(recalling.recall.verdict, t);
            ui.label(
                RichText::new(title)
                    .font(theme::medium(t.text_small))
                    .color(tone),
            );
            feedback(ui, &recalling.recall.feedback, t);
        }
        ui.label(RichText::new("Meaning").size(t.text_small).color(t.muted));
        match &recalling.back {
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
            None if recalling.writing_back() => {
                ui.horizontal(|ui| {
                    ui.add(egui::Spinner::new().size(12.0));
                    ui.label(RichText::new("Writing the meaning…").color(t.muted));
                });
            }
            None => {
                let none = match recalling.card_stopped() {
                    true => "You stopped writing the meaning. It comes back at your next answer.",
                    false => "The meaning couldn’t be written. Look it up after.",
                };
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

fn failed(ui: &mut Ui, recalling: &Recalling, t: &Tokens, out: &mut Commands) {
    let pane = recalling.pane;
    let id = Id::new(("study-recall-failed", pane));
    shared::minimal_surface(ui, id, t, |ui| {
        ui.spacing_mut().item_spacing.y = 6.0;
        let why = recalling.failure.as_deref().unwrap_or_default();
        ui.label(RichText::new(why).size(t.text_small).color(t.danger));
        let kept = "Your answer is kept. Nothing was counted as an attempt.";
        ui.label(RichText::new(kept).size(t.text_small).color(t.muted));
        ui.horizontal(|ui| {
            if ui.button(CANCEL).clicked() {
                send(out, recall(pane, close(ui.ctx())));
            }
            let retry = shared::primary_button(ui, Some(Icon::Rescan), RETRY, t.accent, t);
            if ui.add(retry).clicked() {
                send(out, recall(pane, Ask::Again));
                send(out, recall(pane, Ask::Answer(recalling.answer.clone())));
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
