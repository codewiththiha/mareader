//! The shared expanded vocabulary card, whatever opened it.

use egui::{Align, Frame, Label, Layout, Margin, Pos2, Rect, RichText, Ui, UiBuilder, vec2};
use mareader_engine::space::{self, History};
use mareader_library::{LearnedBy, RecallAnswer};

use super::Detail;
use crate::icons::Icon;
use crate::space::{look, sentence};
use crate::theme::{self, Tokens};
use crate::ui_command::{Commands, Sent, UiCommand};
use crate::{modal, widgets};

mod flow;

pub(super) struct Shown {
    pub close: bool,
    pub height: f32,
}

pub(super) fn show(
    ui: &mut Ui,
    detail: &Detail,
    t: &Tokens,
    height: f32,
    height_limit: f32,
    out: &mut Commands,
) -> Shown {
    ui.set_width(ui.available_width());
    let top = ui.cursor().top();
    let mut close = header(ui, detail, t);
    ui.add_space(16.0);
    let used = ui.cursor().top() - top;
    let compact = height_limit < 460.0;
    let maxed = height >= height_limit - 1.0;
    let button_row = ui.spacing().interact_size.y.max(30.0);
    let hint_reserve = if compact && maxed {
        t.text_small + ui.spacing().item_spacing.y + 3.0
    } else {
        0.0
    };
    let footer = button_row + 6.0 + hint_reserve + 8.0;
    let scrolled = egui::ScrollArea::vertical()
        .id_salt("word-detail-scroll")
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded)
        .auto_shrink([false, true])
        .max_height((height - used - footer).max(0.0))
        .show(ui, |ui| body(ui, detail, t, height));
    widgets::scroll_fades(ui, &scrolled, t.card);
    let body_overflows = scrolled.content_size.y > scrolled.inner_rect.height() + 8.0;
    let show_scroll_hint = compact && maxed && body_overflows;
    let mut hint_height = 0.0;
    if show_scroll_hint {
        let hint = look::quiet(ui, "Scroll to browse details", t.text_small, t);
        hint_height = hint.rect.height() + ui.spacing().item_spacing.y;
    }
    ui.add_space(6.0);
    modal::buttons(ui, |ui| {
        let book = detail
            .row
            .met_at
            .as_ref()
            .map(|at| at.book)
            .or_else(|| detail.row.book_ids.first().copied());
        let show = modal::primary(ui, "Show in book", t.accent, t);
        if show.clicked()
            && let Some(book) = book
        {
            out.push(Sent::Ui(UiCommand::FindVocabInBook {
                book,
                word: detail.row.word,
                row: detail.row.key,
            }));
            close = true;
        }
        if modal::quiet(ui, "Cancel", t).clicked() {
            close = true;
        }
    });
    let body_height = scrolled.content_size.y;
    Shown {
        close,
        height: (used + body_height + hint_height + 6.0 + button_row).max(0.0),
    }
}

fn header(ui: &mut Ui, detail: &Detail, t: &Tokens) -> bool {
    let mut close = false;
    ui.horizontal(|ui| {
        let width = (ui.available_width() - 38.0).max(0.0);
        ui.allocate_ui_with_layout(
            vec2(width, 24.0),
            Layout::left_to_right(Align::Center),
            |ui| {
                let books = detail.row.books.join(", ");
                let label = RichText::new(&books)
                    .font(theme::medium(t.text_small + 1.0))
                    .color(t.muted);
                egui::ScrollArea::horizontal()
                    .id_salt(("word-detail-books", detail.row.key))
                    .max_width(width)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        ui.add(Label::new(label).extend().selectable(false));
                    });
            },
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            close = widgets::small_icon_button(ui, Icon::Close, "Close word details").clicked();
        });
    });
    close
}

fn body(ui: &mut Ui, detail: &Detail, t: &Tokens, height: f32) {
    ui.spacing_mut().item_spacing.y = 7.0;
    ui.add_space(11.0);
    let word = RichText::new(&detail.row.lemma)
        .font(theme::semibold(t.text + 12.0))
        .color(t.ink);
    ui.add(Label::new(word).wrap().selectable(false));
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 7.0;
        if let Some(pos) = &detail.row.pos {
            ui.label(RichText::new(pos).italics().color(t.muted));
        }
        look::level(ui, detail.row.band, t);
        look::tag(
            ui,
            space::status_label(detail.row.status),
            look::status(detail.row.status, t),
            6.0,
        );
        let by = match detail.row.by {
            LearnedBy::Proactive => "Card".to_owned(),
            LearnedBy::Reactive if detail.row.tries == 1 => "Recall · 1 try".to_owned(),
            LearnedBy::Reactive => format!("Recall · {} tries", detail.row.tries),
        };
        ui.add(Label::new(RichText::new(&by).size(t.text_small).color(t.muted)).extend());
    });
    look::quiet(
        ui,
        &format!("Last met {}", space::date(detail.row.seen)),
        t.text_small,
        t,
    );
    ui.add_space(9.0);

    let width = ui.available_width();
    if let Some(plan) = flow::recall_plan(ui, detail, t, width, height) {
        let top = ui.cursor().min;
        let recall_rect = Rect::from_min_size(
            Pos2::new(top.x + width - plan.recall_width, top.y),
            vec2(plan.recall_width, plan.recall_height),
        );
        let mut recall_ui = ui.new_child(
            UiBuilder::new()
                .max_rect(recall_rect)
                .layout(Layout::top_down(Align::Min)),
        );
        recall_ui.set_width(plan.recall_width);
        recall(&mut recall_ui, detail, t, height);
        let recall_height = recall_ui.min_rect().height();
        let core = ui.allocate_ui_with_layout(
            vec2(plan.core_width, 0.0),
            Layout::top_down(Align::Min),
            |ui| {
                ui.set_width(plan.core_width);
                core(ui, detail, t, height);
            },
        );
        ui.add_space((recall_height - core.response.rect.height()).max(0.0));
    } else {
        core(ui, detail, t, height);
        if has_recall(detail) {
            ui.add_space(14.0);
            recall(ui, detail, t, height);
        }
    }
    extra(ui, detail, t);
    ui.add_space(6.0);
}

fn core(ui: &mut Ui, detail: &Detail, t: &Tokens, height: f32) {
    look::caption(ui, "Meaning", t);
    let meaning = if detail.row.meaning.is_empty() {
        "No saved meaning."
    } else {
        &detail.row.meaning
    };
    ui.add(Label::new(RichText::new(meaning).size(t.text + 3.0).color(t.ink)).wrap());
    if !detail.row.context.is_empty() {
        ui.add_space(12.0);
        Frame::new()
            .fill(t.paper)
            .stroke(egui::Stroke::new(1.0, t.line))
            .corner_radius(12)
            .inner_margin(Margin::same(12))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                look::caption(ui, "In context", t);
                ui.add_space(3.0);
                let limit = (height * 0.22).clamp(56.0, 104.0);
                let scrolled = egui::ScrollArea::vertical()
                    .id_salt(("word-detail-context", detail.row.key))
                    .auto_shrink([false, true])
                    .max_height(limit)
                    .show(ui, |ui| {
                        ui.add(
                            Label::new(sentence::highlight(
                                &detail.row.context,
                                &detail.row.form,
                                t,
                            ))
                            .wrap(),
                        );
                    });
                widgets::scroll_fades(ui, &scrolled, t.paper);
                keep_wheel_inside(ui, &scrolled);
                if scrolled.content_size.y > scrolled.inner_rect.height() + 1.0 {
                    look::quiet(ui, "Scroll to read", t.text_small, t);
                }
            });
    }
}

fn extra(ui: &mut Ui, detail: &Detail, t: &Tokens) {
    let mut synonyms = detail.row.synonyms.clone();
    let mut examples = detail.row.usages.clone();
    let mut definitions = Vec::new();
    if let Some(entries) = &detail.entries {
        for entry in entries {
            if !entry.definition.is_empty()
                && entry.definition != detail.row.meaning
                && !definitions.contains(&entry.definition)
            {
                definitions.push(entry.definition.clone());
            }
            if let Some(ai) = &entry.ai {
                for value in &ai.synonyms {
                    if !synonyms.contains(value) {
                        synonyms.push(value.clone());
                    }
                }
                for value in &ai.usages {
                    if !examples.contains(value) {
                        examples.push(value.clone());
                    }
                }
            }
        }
    }
    if !synonyms.is_empty() {
        look::caption(ui, "Synonyms", t);
        synonym_rows(ui, &synonyms, t);
    }
    if !examples.is_empty() {
        if !synonyms.is_empty() {
            ui.add_space(10.0);
        }
        look::caption(ui, "Examples", t);
        for value in &examples {
            ui.add(
                Label::new(
                    RichText::new(value)
                        .font(theme::serif(t.text))
                        .italics()
                        .color(t.ink),
                )
                .wrap(),
            );
        }
    }
    let has_definitions = !definitions.is_empty();
    if has_definitions {
        if !synonyms.is_empty() || !examples.is_empty() {
            ui.add_space(10.0);
        }
        look::caption(ui, "Other meanings", t);
        for value in definitions {
            ui.add(Label::new(value).wrap());
        }
    }
    if detail.entries.is_none() {
        look::quiet(ui, "Checking dictionaries…", t.text_small, t);
    } else if let Some(why) = &detail.failure {
        look::quiet(ui, &format!("Dictionary lookup: {why}"), t.text_small, t);
    }
}

fn synonym_rows(ui: &mut Ui, words: &[String], t: &Tokens) {
    let width = ui.available_width();
    let gap = ui.spacing().item_spacing.x;
    let mut lines: Vec<Vec<&str>> = vec![Vec::new()];
    let mut used = 0.0;
    for word in words {
        let chip = synonym_width(ui, word, t);
        let needed = if lines.last().is_some_and(|line| !line.is_empty()) {
            gap + chip
        } else {
            chip
        };
        if used + needed > width && lines.last().is_some_and(|line| !line.is_empty()) {
            lines.push(Vec::new());
            used = 0.0;
        }
        if let Some(line) = lines.last_mut() {
            line.push(word);
        }
        used += if used == 0.0 { chip } else { gap + chip };
    }
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = gap;
        for line in lines.into_iter().filter(|line| !line.is_empty()) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for word in line {
                    synonym(ui, word, t);
                }
            });
        }
    });
}

fn synonym_width(ui: &Ui, word: &str, t: &Tokens) -> f32 {
    let font = theme::medium(t.text_small + 1.0);
    ui.painter()
        .layout_no_wrap(word.to_owned(), font, t.accent)
        .size()
        .x
        + 18.0
}

fn synonym(ui: &mut Ui, word: &str, t: &Tokens) {
    let font = theme::medium(t.text_small + 1.0);
    let width = synonym_width(ui, word, t) - 18.0;
    Frame::new()
        .fill(t.accent_soft)
        .corner_radius(7)
        .inner_margin(Margin::symmetric(9, 5))
        .show(ui, |ui| {
            ui.set_width(width);
            let text = RichText::new(word).font(font).color(t.accent);
            ui.add(
                Label::new(text)
                    .wrap_mode(egui::TextWrapMode::Extend)
                    .selectable(false),
            );
        });
}

pub(super) fn has_recall(detail: &Detail) -> bool {
    !detail.history.is_empty() || detail.row.by == LearnedBy::Reactive
}

fn recall(ui: &mut Ui, detail: &Detail, t: &Tokens, height: f32) {
    if !has_recall(detail) {
        return;
    }
    look::caption(ui, "Your recall", t);
    Frame::new()
        .fill(t.paper)
        .stroke(egui::Stroke::new(1.0, t.line))
        .corner_radius(12)
        .inner_margin(Margin::same(12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            if detail.history.is_empty() {
                look::quiet(
                    ui,
                    "Answer text wasn't saved for earlier recalls.",
                    t.text_small + 1.0,
                    t,
                );
                return;
            }
            let limit = (height * 0.42).clamp(80.0, 200.0);
            let attempts = detail
                .history
                .iter()
                .map(|run| run.answers.len())
                .sum::<usize>();
            let minimum = (ui.spacing().interact_size.y * attempts as f32 * 3.0).min(limit);
            let scrolled = egui::ScrollArea::vertical()
                .id_salt(("word-detail-recall", detail.row.key))
                .auto_shrink([false, true])
                .max_height(limit)
                .min_scrolled_height(minimum)
                .show(ui, |ui| {
                    for run in &detail.history {
                        let title = session_title(detail, run);
                        if !title.is_empty() {
                            look::quiet(ui, &title, t.text_small, t);
                        }
                        for answer in &run.answers {
                            attempt(ui, answer, t);
                        }
                        ui.add_space(4.0);
                    }
                });
            widgets::scroll_fades(ui, &scrolled, t.paper);
            keep_wheel_inside(ui, &scrolled);
            if scrolled.content_size.y > scrolled.inner_rect.height() + 1.0 {
                look::quiet(ui, "Scroll to browse attempts", t.text_small, t);
            }
        });
}

// Keep wheel momentum from scrolling the card at a section's edge.
fn keep_wheel_inside<R>(ui: &Ui, scrolled: &egui::scroll_area::ScrollAreaOutput<R>) {
    let rect = scrolled.inner_rect.intersect(ui.clip_rect());
    if scrolled.content_size.y > scrolled.inner_rect.height() + 1.0
        && ui.rect_contains_pointer(rect)
    {
        ui.input_mut(|input| input.smooth_scroll_delta.y = 0.0);
    }
}

pub(super) fn session_title(detail: &Detail, run: &History) -> String {
    let date = space::date(run.when);
    let many_books = detail.row.books.len() > 1;
    let show_date = detail.history.len() > 1 || date != space::date(detail.row.seen);
    match (many_books, show_date) {
        (true, true) => format!("{} · {date}", run.book),
        (true, false) => run.book.clone(),
        (false, true) => date,
        (false, false) => String::new(),
    }
}

fn attempt(ui: &mut Ui, answer: &RecallAnswer, t: &Tokens) {
    let color = match answer.verdict.as_str() {
        "Correct" => look::swatch(t.toast.info).0,
        "Close" => look::swatch(t.toast.warning).0,
        "Wrong" => look::swatch(t.toast.error).0,
        _ => t.muted,
    };
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        ui.label(
            RichText::new(&answer.verdict)
                .font(theme::medium(t.text_small + 1.0))
                .color(color),
        );
        ui.add(Label::new(RichText::new(&answer.text).color(t.ink)).wrap());
    });
    if !answer.feedback.is_empty() {
        look::quiet(ui, &answer.feedback, t.text_small, t);
    }
}
