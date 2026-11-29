//! Measuring the flow that a short recall card can share.

use egui::Ui;

use super::{Detail, has_recall, session_title};
use crate::theme::{self, Tokens};

const PARK_FROM: f32 = 640.0;
const PROSE_MIN: f32 = 340.0;
const PARK_GAP: f32 = 18.0;

pub(super) struct ParkPlan {
    pub core_width: f32,
    pub recall_width: f32,
    pub recall_height: f32,
}

pub(super) fn recall_plan(
    ui: &Ui,
    detail: &Detail,
    t: &Tokens,
    width: f32,
    height: f32,
) -> Option<ParkPlan> {
    if !has_recall(detail) || width < PARK_FROM {
        return None;
    }
    let max_box = (width * 0.4).min(width - PARK_GAP - PROSE_MIN);
    if max_box < 220.0 {
        return None;
    }
    let box_width = recall_width(ui, detail, t, max_box).clamp(220.0, max_box);
    let core_width = width - box_width - PARK_GAP;
    let core_height = core_height(ui, detail, t, core_width, height);
    let recall_height = recall_height(ui, detail, t, box_width);
    (recall_height <= core_height).then_some(ParkPlan {
        core_width,
        recall_width: box_width,
        recall_height,
    })
}

fn recall_width(ui: &Ui, detail: &Detail, t: &Tokens, max_width: f32) -> f32 {
    let mut widest = text_width(ui, "YOUR RECALL", theme::medium(11.5), t.muted);
    if detail.history.is_empty() {
        widest = widest.max(text_width(
            ui,
            "Answer text wasn't saved for earlier recalls.",
            egui::FontId::proportional(t.text_small + 1.0),
            t.muted,
        ));
    }
    for run in &detail.history {
        let title = session_title(detail, run);
        widest = widest.max(text_width(
            ui,
            &title,
            egui::FontId::proportional(t.text_small),
            t.muted,
        ));
        for answer in &run.answers {
            let verdict = text_width(
                ui,
                &answer.verdict,
                theme::medium(t.text_small + 1.0),
                t.ink,
            );
            let answer_width = text_width(ui, &answer.text, body_font(ui, t), t.ink);
            widest = widest.max(verdict + ui.spacing().item_spacing.x + answer_width);
            widest = widest.max(text_width(
                ui,
                &answer.feedback,
                egui::FontId::proportional(t.text_small),
                t.muted,
            ));
        }
    }
    (widest + 24.0).min(max_width)
}

fn recall_height(ui: &Ui, detail: &Detail, t: &Tokens, width: f32) -> f32 {
    let spacing = ui.spacing().item_spacing.y;
    let caption = text_height(ui, "YOUR RECALL", theme::medium(11.5), t.muted, width);
    let inner_width = (width - 26.0).max(1.0);
    let content = if detail.history.is_empty() {
        text_height(
            ui,
            "Answer text wasn't saved for earlier recalls.",
            egui::FontId::proportional(t.text_small + 1.0),
            t.muted,
            inner_width,
        )
    } else {
        detail
            .history
            .iter()
            .map(|run| {
                let title = session_title(detail, run);
                let mut run_height = if title.is_empty() {
                    0.0
                } else {
                    text_height(
                        ui,
                        &title,
                        egui::FontId::proportional(t.text_small),
                        t.muted,
                        inner_width,
                    ) + spacing
                };
                for answer in &run.answers {
                    let verdict_font = theme::medium(t.text_small + 1.0);
                    let verdict_width =
                        text_width(ui, &answer.verdict, verdict_font.clone(), t.ink);
                    let answer_width = (inner_width - verdict_width - 8.0).max(1.0);
                    let line =
                        text_height(ui, &answer.text, body_font(ui, t), t.ink, answer_width).max(
                            text_height(ui, &answer.verdict, verdict_font, t.ink, inner_width),
                        );
                    run_height += line + spacing;
                    if !answer.feedback.is_empty() {
                        run_height += text_height(
                            ui,
                            &answer.feedback,
                            egui::FontId::proportional(t.text_small),
                            t.muted,
                            inner_width,
                        ) + spacing;
                    }
                }
                run_height + 4.0
            })
            .sum()
    };
    caption + spacing + content + 26.0
}

fn core_height(ui: &Ui, detail: &Detail, t: &Tokens, width: f32, height: f32) -> f32 {
    let spacing = ui.spacing().item_spacing.y;
    let caption = text_height(ui, "MEANING", theme::medium(11.5), t.muted, width);
    let meaning = if detail.row.meaning.is_empty() {
        "No saved meaning."
    } else {
        &detail.row.meaning
    };
    let mut total = caption
        + spacing
        + text_height(
            ui,
            meaning,
            egui::FontId::proportional(t.text + 3.0),
            t.ink,
            width,
        );
    if !detail.row.context.is_empty() {
        let inner_width = (width - 26.0).max(1.0);
        let context = text_height(
            ui,
            &detail.row.context,
            theme::serif(t.text),
            t.ink,
            inner_width,
        );
        let limit = (height * 0.22).clamp(56.0, 104.0);
        let content = text_height(ui, "IN CONTEXT", theme::medium(11.5), t.muted, inner_width)
            + 3.0
            + context.min(limit)
            + if context > limit {
                spacing
                    + text_height(
                        ui,
                        "Scroll to read",
                        egui::FontId::proportional(t.text_small),
                        t.muted,
                        inner_width,
                    )
            } else {
                0.0
            };
        total += 12.0 + content + 26.0;
    }
    total
}

fn body_font(ui: &Ui, t: &Tokens) -> egui::FontId {
    ui.style()
        .text_styles
        .get(&egui::TextStyle::Body)
        .cloned()
        .unwrap_or_else(|| theme::medium(t.text))
}

fn text_width(ui: &Ui, text: &str, font: egui::FontId, color: egui::Color32) -> f32 {
    ui.painter()
        .layout_no_wrap(text.to_owned(), font, color)
        .size()
        .x
}

fn text_height(ui: &Ui, text: &str, font: egui::FontId, color: egui::Color32, width: f32) -> f32 {
    ui.painter()
        .layout(text.to_owned(), font, color, width.max(1.0))
        .size()
        .y
}
