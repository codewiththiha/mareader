//! Shortcut rows, chips, and their actions.

use egui::{
    Align, Align2, CornerRadius, CursorIcon, Layout, Rect, Sense, Stroke, Ui, UiBuilder, pos2, vec2,
};
use mareader_engine::toast::Toast;
use mareader_settings::{ChromeSettings, ShortcutRow};

use super::super::search;
use super::{
    GO_SECS, GoTo, capture, mark_scrolled, model, notify, put, remove_add, snapshot, undo_command,
};
use crate::keymap::{self, Action, CaptureTarget};
use crate::platform::Platform;
use crate::shared;
use crate::theme::{self, Tokens};
use crate::ui_command::Commands;

const PAD_TOP: f32 = 9.0;
const LABEL_H: f32 = 18.0;
const PAD_BOT: f32 = 9.0;
const CHIP_H: f32 = 26.0;
const CHIP_GAP: f32 = 6.0;
const CLEAR_W: f32 = 24.0;

#[derive(Clone, Copy, PartialEq, Eq)]
enum ChipAct {
    Slot(usize),
    Add(usize),
    Temp,
}

struct ChipSpec {
    text: String,
    width: f32,
    bound: bool,
    live: bool,
    name: String,
    act: ChipAct,
    bare: bool,
}

pub(super) fn action_row(
    ui: &mut Ui,
    chrome: &mut ChromeSettings,
    platform: Platform,
    action: &Action,
    go: Option<&GoTo>,
    out: &mut Commands,
) {
    let t = Tokens::get(ui.ctx());
    let ctx = ui.ctx().clone();
    let taking = keymap::capturing(&ctx);
    let table = keymap::rows(platform, &chrome.shortcuts);
    let mut specs: Vec<ChipSpec> = Vec::new();
    for (n, &slot) in action.slots.iter().enumerate() {
        let Some(Some(b)) = table.get(slot) else {
            continue;
        };
        let live = taking == Some(CaptureTarget::Slot(slot));
        let text = if live {
            "Press keys…".to_owned()
        } else {
            keymap::text(platform, &b.shortcut)
        };
        specs.push(ChipSpec {
            width: chip_width(ui, &text, !live, live),
            text,
            bound: !live,
            live,
            name: if action.slots.len() > 1 {
                format!("{} shortcut {}", action.label, n + 1)
            } else {
                format!("{} shortcut", action.label)
            },
            act: ChipAct::Slot(slot),
            bare: model::bare_only(&b.shortcut),
        });
    }
    let mut added = 0;
    for (j, add) in chrome.shortcut_adds.iter().enumerate() {
        if add.action != action.label {
            continue;
        }
        let Some(shortcut) = keymap::shortcut_of(&add.combo) else {
            continue;
        };
        let live = taking == Some(CaptureTarget::AddChip(j));
        let text = if live {
            "Press keys…".to_owned()
        } else {
            keymap::text(platform, &shortcut)
        };
        specs.push(ChipSpec {
            width: chip_width(ui, &text, !live, live),
            text,
            bound: !live,
            live,
            name: format!(
                "{} shortcut {}",
                action.label,
                action.slots.len() + added + 1
            ),
            act: ChipAct::Add(j),
            bare: model::bare_only(&shortcut),
        });
        added += 1;
    }
    if taking == Some(CaptureTarget::NewAdd(action.label)) {
        specs.push(ChipSpec {
            width: chip_width(ui, "Press keys…", false, true),
            text: "Press keys…".to_owned(),
            bound: false,
            live: true,
            name: format!("{} shortcut {}", action.label, specs.len() + 1),
            act: ChipAct::Temp,
            bare: false,
        });
    }
    let modified = model::action_modified(platform, chrome, action);
    let bare = specs.iter().any(|s| s.bare);
    let (reset_w, add_w) = button_widths(ui);
    let buttons_w = reset_w + CHIP_GAP + add_w;
    let width = ui.available_width();
    let right_edge = width - 2.0;
    let divider_x = right_edge - buttons_w - 10.0;
    let chips_w = (divider_x - 10.0 - 2.0).max(40.0);
    let groups = wrap_groups(&specs, chips_w);
    let chips_h = if specs.is_empty() {
        16.0
    } else {
        groups.len() as f32 * CHIP_H + (groups.len() - 1) as f32 * CHIP_GAP
    };
    let height = PAD_TOP + LABEL_H + 5.0 + chips_h + PAD_BOT;
    let (rect, resp) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    if let Some(go) = go {
        let now = ctx.input(|i| i.time);
        let frac = ((go.until - now) / GO_SECS).clamp(0.0, 1.0) as f32;
        ui.painter().rect_filled(
            rect.shrink(1.0),
            CornerRadius::same(8),
            t.accent_soft.gamma_multiply(frac),
        );
        if !go.scrolled {
            ui.scroll_to_rect(rect, Some(Align::Center));
            mark_scrolled(&ctx, &go.label);
        }
    }
    let label_y = rect.top() + PAD_TOP + LABEL_H / 2.0;
    let font = egui::FontId::proportional(t.text);
    ui.painter().text(
        pos2(rect.left() + 2.0, label_y),
        Align2::LEFT_CENTER,
        action.label,
        font.clone(),
        t.ink,
    );
    if bare {
        let w = ui
            .painter()
            .layout_no_wrap(action.label.to_owned(), font, t.ink)
            .size()
            .x;
        ui.painter().text(
            pos2(rect.left() + 2.0 + w + 7.0, label_y),
            Align2::LEFT_CENTER,
            "when not typing",
            egui::FontId::proportional(10.0),
            t.muted.gamma_multiply(0.72),
        );
    }
    let chips_top = rect.top() + PAD_TOP + LABEL_H + 5.0;
    if specs.is_empty() {
        ui.painter().text(
            pos2(rect.left() + 2.0, chips_top + 8.0),
            Align2::LEFT_CENTER,
            "No shortcut",
            egui::FontId::proportional(t.text_small),
            t.muted.gamma_multiply(0.85),
        );
    } else {
        let area = Rect::from_min_size(pos2(rect.left() + 2.0, chips_top), vec2(chips_w, chips_h));
        for (li, group) in groups.iter().enumerate() {
            let line_rect = Rect::from_min_size(
                pos2(area.left(), area.top() + li as f32 * (CHIP_H + CHIP_GAP)),
                vec2(chips_w, CHIP_H),
            );
            let builder = UiBuilder::new()
                .max_rect(line_rect)
                .layout(Layout::left_to_right(Align::Min));
            let mut line = ui.new_child(builder);
            line.spacing_mut().item_spacing.x = CHIP_GAP;
            for &idx in group {
                let spec = &specs[idx];
                let (main, clear) = chip(&mut line, &spec.text, spec.bound, spec.live, &spec.name);
                match spec.act {
                    ChipAct::Slot(slot) => {
                        if clear.as_ref().is_some_and(|c| c.clicked()) {
                            put(chrome, slot, Some(ShortcutRow::Cleared));
                        } else if main.clicked() {
                            capture::toggle_capture(&ctx, CaptureTarget::Slot(slot));
                        }
                    }
                    ChipAct::Add(j) => {
                        if clear.as_ref().is_some_and(|c| c.clicked()) {
                            remove_add(chrome, j);
                        } else if main.clicked() {
                            capture::toggle_capture(&ctx, CaptureTarget::AddChip(j));
                        }
                    }
                    ChipAct::Temp => {
                        if main.clicked() {
                            keymap::end_capture(&ctx);
                        }
                    }
                }
            }
        }
    }
    ui.painter().vline(
        rect.left() + divider_x,
        (rect.top() + 7.0)..=(rect.bottom() - 7.0),
        Stroke::new(1.0, t.line),
    );
    let col = Rect::from_min_max(
        pos2(rect.left() + divider_x + 10.0, rect.top()),
        pos2(rect.right() - 2.0, rect.bottom()),
    );
    let builder = UiBuilder::new()
        .max_rect(col)
        .layout(Layout::right_to_left(Align::Center));
    let mut buttons = ui.new_child(builder);
    buttons.spacing_mut().item_spacing.x = CHIP_GAP;
    if framed_button(
        &mut buttons,
        "Add",
        &format!("Add shortcut to {}", action.label),
    )
    .clicked()
    {
        capture::toggle_capture(&ctx, CaptureTarget::NewAdd(action.label));
    }
    if modified
        && framed_button(&mut buttons, "Reset", &format!("Reset {}", action.label)).clicked()
    {
        let previous = snapshot(chrome);
        for &slot in &action.slots {
            put(chrome, slot, None);
        }
        let label = action.label.to_owned();
        chrome.shortcut_adds.retain(|a| a.action != label);
        notify(
            out,
            Toast::info(format!("Reset “{}”", action.label)).undo(undo_command(previous)),
        );
    }
    drop(buttons);
    search::touch(ui, action.label, &resp, false);
    search::cue(ui, action.label, rect);
}

fn wrap_groups(specs: &[ChipSpec], width: f32) -> Vec<Vec<usize>> {
    let mut groups = Vec::new();
    let mut line = Vec::new();
    let mut x = 0.0f32;
    for (i, spec) in specs.iter().enumerate() {
        if x > 0.0 && x + CHIP_GAP + spec.width > width {
            groups.push(std::mem::take(&mut line));
            x = 0.0;
        }
        line.push(i);
        x += CHIP_GAP + spec.width;
    }
    groups.push(line);
    groups
}

fn chip_width(ui: &Ui, text: &str, bound: bool, live: bool) -> f32 {
    let t = Tokens::get(ui.ctx());
    let font = theme::medium(t.text_small);
    let tw = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font, t.ink)
        .size()
        .x;
    if live {
        (tw + 24.0).max(96.0)
    } else if bound {
        (tw + 34.0).max(48.0)
    } else {
        (tw + 24.0).max(56.0)
    }
}

fn chip(
    ui: &mut Ui,
    text: &str,
    bound: bool,
    live: bool,
    name: &str,
) -> (egui::Response, Option<egui::Response>) {
    let t = Tokens::get(ui.ctx());
    let font = theme::medium(t.text_small);
    let want = chip_width(ui, text, bound, live);
    let (rect, main) = ui.allocate_exact_size(vec2(want, CHIP_H), Sense::click());
    let main = main.on_hover_cursor(CursorIcon::PointingHand);
    main.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, live, name));
    let p = ui.painter();
    if live {
        p.rect(
            rect.expand(2.0),
            CornerRadius::same(8),
            egui::Color32::TRANSPARENT,
            Stroke::new(2.0, t.warn.gamma_multiply(0.35)),
            egui::StrokeKind::Inside,
        );
        p.rect(
            rect,
            CornerRadius::same(6),
            t.surface.lerp_to_gamma(t.warn, 0.16),
            Stroke::new(1.5, t.warn),
            egui::StrokeKind::Inside,
        );
    } else {
        let fill = if main.hovered() { t.hover } else { t.surface };
        p.rect(
            rect,
            CornerRadius::same(6),
            fill,
            Stroke::new(1.0, t.line),
            egui::StrokeKind::Inside,
        );
    }
    let ink = if live { t.warn } else { t.ink };
    let text_zone = if bound {
        Rect::from_min_max(
            pos2(rect.left() + 4.0, rect.top()),
            pos2(rect.right() - CLEAR_W, rect.bottom()),
        )
    } else {
        rect
    };
    p.text(text_zone.center(), Align2::CENTER_CENTER, text, font, ink);
    let mut clear = None;
    if bound {
        let zone = Rect::from_min_max(
            pos2(rect.right() - CLEAR_W, rect.top() + 2.0),
            pos2(rect.right() - 2.0, rect.bottom() - 2.0),
        );
        let r = ui.interact(zone, ui.next_auto_id().with("clear"), Sense::click());
        let r = r.on_hover_cursor(CursorIcon::PointingHand);
        let label = format!("Clear {name}");
        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &label));
        shared::tip(&r, &label, None);
        let col = if r.hovered() {
            t.danger
        } else if main.hovered() {
            t.muted
        } else {
            t.muted.gamma_multiply(0.7)
        };
        p.text(
            r.rect.center(),
            Align2::CENTER_CENTER,
            "×",
            theme::medium(13.0),
            col,
        );
        clear = Some(r);
    }
    (main, clear)
}

fn button_widths(ui: &Ui) -> (f32, f32) {
    let t = Tokens::get(ui.ctx());
    let font = theme::medium(t.text_small);
    let measure = |label: &str| {
        ui.painter()
            .layout_no_wrap(label.to_owned(), font.clone(), t.ink)
            .size()
            .x
            + 20.0
    };
    (measure("Reset"), measure("Add"))
}

fn framed_button(ui: &mut Ui, text: &str, name: &str) -> egui::Response {
    let t = Tokens::get(ui.ctx());
    let font = theme::medium(t.text_small);
    let tw = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font.clone(), t.ink)
        .size()
        .x;
    let (rect, resp) = ui.allocate_exact_size(vec2(tw + 20.0, CHIP_H), Sense::click());
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
    let fill = if resp.hovered() { t.hover } else { t.surface };
    ui.painter().rect(
        rect,
        CornerRadius::same(6),
        fill,
        Stroke::new(1.0, t.line),
        egui::StrokeKind::Inside,
    );
    ui.painter()
        .text(rect.center(), Align2::CENTER_CENTER, text, font, t.ink);
    resp
}
