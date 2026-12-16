//! The AI tab: what the AI does, and which saved model does each.

use egui::{Align, FontId, Layout, Sense, Ui, pos2, vec2};
use mareader_assist::{Board, Job, Load};
use mareader_settings::{
    AiSettings, GlossDensity, GlossSettings, HighlightSettings, OrganizeTask, PageRun, Pen,
    Provider, SummaryStyle, TaskId,
};

use super::highlights::{ReservedKind, preview, reserved_rows};
use super::{
    ROW_H, cards_picker, choices, divider, group, note, preset_picker, row, section, section_help,
    switch_row,
};
use crate::icons::Icon;
use crate::shared;
use crate::theme::Tokens;
use crate::ui_command::{Commands, Sent};
use mareader_engine::command::Command;
use mareader_engine::settings::Tab;

mod busy;

const PICK_W: f32 = 240.0;
/// What the corner stack is for, said over its section.
const PROGRESS: &str = "The corner ring lists the AI's work; this decides which of it.";
/// The switch that keeps the stack to work whose own visual is away.
pub const OUT_OF_VIEW_ONLY: &str = "Show progress out of view only";
/// What turning it off does.
const OUT_OF_VIEW_HINT: &str = "Off lists every AI job, even one whose card is on the page";
/// The work done behind the field, explained under its section's `?`.
const BEHIND: &str = concat!(
    "A word is owed a card, and has a sense in its sentence, both written ",
    "before you answer. Neither has a card, bubble or view of its own to ",
    "open, and neither is listed by default. Shown, each is a line in the ",
    "corner with Cancel; stop one and the next answer or reveal asks again ",
    "for it, since the field needs it either way.",
);
/// The switch that lists that work.
pub const BEHIND_SWITCH: &str = "List background work in the corner";
/// What turning it on does.
const BEHIND_HINT: &str = "Cancel any of it there; the next answer asks for it again";
const DICTIONARY: &str = TaskId::Explain.spec().label;
/// Books per request Apple's small context holds.
const APPLE_BATCH: u16 = 20;

/// The highlight settings and word card the AI Dictionary draws with.
pub type Looks<'a> = (&'a mut HighlightSettings, &'a mut GlossSettings);

pub fn tab(
    ui: &mut Ui,
    ai: &mut AiSettings,
    looks: Looks<'_>,
    board: Option<&Board>,
    out: &mut Commands,
) {
    probe(board, out);
    if ai.presets.is_empty() {
        no_models(ui, out);
    }
    dictionary(ui, ai, looks, board, out);
    library(ui, ai);
    pages(ui, ai);
    busy::show(ui, ai);
    progress(ui, ai);
    behind(ui, ai);
}

/// The work done behind the field: a word's card, and its sense.
fn behind(ui: &mut Ui, ai: &mut AiSettings) {
    section_help(ui, "Background work", &[("", BEHIND)]);
    group(ui, |ui| {
        switch_row(ui, BEHIND_SWITCH, BEHIND_HINT, &mut ai.progress_helpers);
    });
}

/// Where the AI's work shows: the corner stack, and what it keeps to.
fn progress(ui: &mut Ui, ai: &mut AiSettings) {
    section_help(ui, "Progress", &[("", PROGRESS)]);
    group(ui, |ui| {
        switch_row(
            ui,
            OUT_OF_VIEW_ONLY,
            OUT_OF_VIEW_HINT,
            &mut ai.progress_out_of_view,
        );
    });
}

/// Asks once whether Apple Intelligence is on this Mac.
pub(super) fn probe(board: Option<&Board>, out: &mut Commands) {
    if cfg!(target_os = "macos") && board.is_some_and(|b| b.apple == Load::Idle) {
        out.push(Sent::Engine(Command::Ai(Job::Probe)));
    }
}

/// The part of Settings a task's model row sits in.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Home {
    /// The AI Dictionary's own row, which also folds open its look.
    Words,
    Library,
    Pages,
    /// The Study tab.
    Study,
}

/// Where each task's row sits, and its tip; a new task needs both.
fn place(task: TaskId) -> (Home, &'static str) {
    match task {
        TaskId::Explain => (Home::Words, "The model that explains a word"),
        TaskId::Organize => (
            Home::Library,
            "The model that sorts imported books on no shelf onto shelves",
        ),
        TaskId::SelectionAi => (
            Home::Pages,
            "The model every skill asks, on a selection or a page",
        ),
        TaskId::StudyCards => (Home::Study, "The model that writes the cards"),
        TaskId::StudyJudge => (Home::Study, "The model that judges recalls"),
    }
}

/// The tasks whose rows sit in `home`, in [`TaskId::ALL`]'s order.
pub(super) fn placed(home: Home) -> impl Iterator<Item = TaskId> {
    TaskId::ALL.into_iter().filter(move |t| place(*t).0 == home)
}

/// A task's row: its label, and the model it asks first.
pub(super) fn model_row(ui: &mut Ui, ai: &mut AiSettings, task: TaskId) {
    row(ui, task.spec().label, place(task).1, |ui| {
        task_picker(ui, ai, task);
    });
}

/// Picks `task`'s first model; fallbacks set in the file stay behind it.
fn task_picker(ui: &mut Ui, ai: &mut AiSettings, task: TaskId) {
    let none = match task.spec().follows {
        Some(parent) if ai.model(parent).is_some() => format!("Same as {}", parent.spec().label),
        _ => "None".to_owned(),
    };
    let was = ai.tasks.choice(task);
    let mut chosen = was;
    let salt = format!("ai-{}-model", task.spec().label);
    if task == TaskId::StudyCards {
        cards_picker(ui, &salt, &mut ai.presets, &mut chosen, &none);
    } else {
        preset_picker(ui, &salt, &ai.presets, &mut chosen, &none);
    }
    if chosen != was {
        ai.tasks.choose(task, chosen);
    }
}

/// With no model saved yet: one step to the models tab.
pub(super) fn no_models(ui: &mut Ui, out: &mut Commands) {
    let t = Tokens::get(ui.ctx());
    section(ui, "Get started");
    group(ui, |ui| {
        let hint = "Every task below asks a model you save there";
        row(ui, "No AI models yet", hint, |ui| {
            let button = shared::primary_button(ui, Some(Icon::Chip), "Add a model", t.accent, &t);
            if ui.add(button).clicked() {
                out.push(Sent::Engine(Command::OpenSettings(Tab::Models)));
            }
        });
    });
}

/// The AI Dictionary: its model, how its words look, its language.
fn dictionary(
    ui: &mut Ui,
    ai: &mut AiSettings,
    (h, gloss): Looks<'_>,
    board: Option<&Board>,
    out: &mut Commands,
) {
    // The row below carries the name; the heading says what it's for.
    section(ui, "Words");
    let apple = ai
        .model(TaskId::Explain)
        .is_some_and(|p| p.provider == Provider::Apple);
    let state = board.and_then(|b| b.apple.ready()).filter(|_| apple);
    let speaks = |tag: &str| state.and_then(|s| s.speaks(tag));
    let id = egui::Id::new("ai-dictionary-look");
    let mut open = ui.data(|d| d.get_temp::<bool>(id)).unwrap_or(false);
    group(ui, |ui| {
        let look = (h.ai.pen, h.ai.color, h.opacity);
        dictionary_row(ui, &mut open, look, |ui| {
            task_picker(ui, ai, TaskId::Explain);
        });
        if open {
            look_rows(ui, h, gloss);
        }
        divider(ui);
        super::languages::meaning(ui, ai, &speaks, None, out);
    });
    ui.data_mut(|d| d.insert_temp(id, open));
    if open {
        let kept = "Highlights can't take this look, so none passes for an AI mark.";
        note(ui, kept);
    }
    let chosen = ai.tasks.explain.language.as_deref();
    let name = chosen.and_then(mareader_settings::language_name);
    if let (Some(tag), Some(name)) = (chosen, name)
        && speaks(tag) == Some(false)
    {
        note(
            ui,
            &format!(
                "Apple Intelligence doesn't write {name}; a supported language is used instead. Your choice is kept."
            ),
        );
    }
}

/// The model row; its name, a chevron and the mark fold the look open.
fn dictionary_row(
    ui: &mut Ui,
    open: &mut bool,
    (pen, color, opacity): (Pen, mareader_appearance::Rgb, f32),
    picker: impl FnOnce(&mut Ui),
) {
    let t = Tokens::get(ui.ctx());
    let size = vec2(ui.available_width(), ROW_H);
    ui.allocate_ui_with_layout(size, Layout::left_to_right(Align::Center), |ui| {
        ui.set_min_height(ROW_H);
        let font = FontId::proportional(t.text);
        let text = ui
            .painter()
            .layout_no_wrap(DICTIONARY.into(), font.clone(), t.ink);
        let wide = text.size().x + 6.0 + 16.0 + 8.0 + 34.0;
        let (rect, r) = ui.allocate_exact_size(vec2(wide, ROW_H), Sense::click());
        r.widget_info(|| {
            egui::WidgetInfo::selected(egui::WidgetType::Button, true, *open, DICTIONARY)
        });
        let tip = if *open {
            "Hide its look"
        } else {
            "How its words are marked"
        };
        shared::tip(&r, tip, None);
        if r.clicked() {
            *open = !*open;
        }
        let ink = if r.hovered() { t.accent } else { t.ink };
        let left = pos2(rect.left(), rect.center().y);
        let painter = ui.painter();
        painter.text(left, egui::Align2::LEFT_CENTER, DICTIONARY, font, ink);
        let chevron = if *open {
            Icon::ChevronDown
        } else {
            Icon::ChevronRight
        };
        let at = pos2(rect.left() + text.size().x + 14.0, rect.center().y);
        let mark = egui::Rect::from_center_size(at, vec2(16.0, 16.0));
        let muted = if r.hovered() { t.accent } else { t.muted };
        chevron.image(ui, 16.0).tint(muted).paint_at(ui, mark);
        // The mark itself, as a page draws it, says what opens.
        let chip = egui::Rect::from_min_size(pos2(rect.right() - 34.0, rect.top()), size);
        ui.scope_builder(egui::UiBuilder::new().max_rect(chip), |ui| {
            ui.set_min_height(ROW_H);
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                preview(ui, pen, color, opacity);
            });
        });
        shared::labelled(ui, r.id, |ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), picker);
        });
    });
}

/// The AI's pen, colour and card room; highlights then can't take them.
fn look_rows(ui: &mut Ui, h: &mut HighlightSettings, gloss: &mut GlossSettings) {
    divider(ui);
    reserved_rows(
        ui,
        h,
        ReservedKind::Ai,
        "How its words are marked on the page",
        false,
    );
    divider(ui);
    row(ui, "Card spacing", "How roomy the word card is", |ui| {
        let all = [GlossDensity::Compact, GlossDensity::Comfortable];
        choices(ui, &mut gloss.density, &all, GlossDensity::label);
    });
}

/// Sorting books onto shelves: its model and batch size.
fn library(ui: &mut Ui, ai: &mut AiSettings) {
    section(ui, "Library");
    group(ui, |ui| {
        for task in placed(Home::Library) {
            model_row(ui, ai, task);
            divider(ui);
        }
        let tip = "Books each request reads: more is quicker, fewer suits small models";
        row(ui, "Books per request", tip, |ui| {
            let task = &mut ai.tasks.organize;
            let mut n = f32::from(task.batch);
            let lo = f32::from(OrganizeTask::BATCH_MIN);
            let hi = f32::from(OrganizeTask::BATCH_MAX);
            shared::stepper(ui, &mut n, lo..=hi, 10.0, |v| format!("{v:.0}"), "books");
            let n = n.round().clamp(lo, hi) as u16;
            task.batch = n;
        });
    });
    let organizer = ai.model(TaskId::Organize).map(|p| p.provider);
    let big = ai.tasks.organize.batch > APPLE_BATCH;
    if organizer == Some(Provider::Apple) && big {
        note(
            ui,
            &format!(
                "Apple Intelligence reads little at once; \
                 {APPLE_BATCH} books per request or fewer suits it."
            ),
        );
    }
}

/// Selection AI's model, the built-ins' options, and how pages go on.
fn pages(ui: &mut Ui, ai: &mut AiSettings) {
    section_help(
        ui,
        "Selections and pages",
        &[("", "A skill can ask a model of its own; see Skills.")],
    );
    group(ui, |ui| {
        for task in placed(Home::Pages) {
            model_row(ui, ai, task);
        }
        divider(ui);
        row(ui, "Summary style", "Paragraphs, or a short list", |ui| {
            let style = &mut ai.tasks.summarize.style;
            let label = |s| match s {
                SummaryStyle::Paragraphs => "Paragraphs",
                SummaryStyle::Points => "Key points",
            };
            let items =
                [SummaryStyle::Paragraphs, SummaryStyle::Points].map(|s| (s, label(s).to_owned()));
            crate::dropdown::select(
                ui,
                egui::Id::new("ai-summary-style"),
                label(*style),
                PICK_W,
                style,
                &items,
            );
        });
    });
    section_help(
        ui,
        "More than one page",
        &[(
            "",
            "Pages at once never passes what the model allows; see AI models.",
        )],
    );
    group(ui, |ui| {
        let tip = "Continuous mode: time on a page, its result shown, before more are asked";
        row(ui, "Time on a page", tip, |ui| {
            let run = &mut ai.tasks.pages;
            let mut n = f32::from(run.dwell);
            let (lo, hi) = (f32::from(PageRun::DWELL_MIN), f32::from(PageRun::DWELL_MAX));
            shared::stepper(ui, &mut n, lo..=hi, 5.0, |v| format!("{v:.0} s"), "seconds");
            run.dwell = n.round().clamp(lo, hi) as u16;
        });
        divider(ui);
        let tip = "Continuous mode: pages written together, at most";
        row(ui, "Pages at once", tip, |ui| {
            let run = &mut ai.tasks.pages;
            let mut n = f32::from(run.at_once);
            let hi = f32::from(PageRun::AT_ONCE_MAX);
            shared::stepper(ui, &mut n, 1.0..=hi, 1.0, |v| format!("{v:.0}"), "pages");
            run.at_once = n.round().clamp(1.0, hi) as u8;
        });
        divider(ui);
        let tip = "Pages picked in the thumbnails: how many go in one request";
        row(ui, "Pages per request", tip, |ui| {
            let run = &mut ai.tasks.pages;
            let mut n = f32::from(run.per_request);
            let hi = f32::from(PageRun::PER_REQUEST_MAX);
            shared::stepper(ui, &mut n, 1.0..=hi, 1.0, |v| format!("{v:.0}"), "pages");
            run.per_request = n.round().clamp(1.0, hi) as u8;
        });
    });
}
