//! The Shortcuts tab: retake or remove every shortcut by hand.

use std::time::Duration;

use egui::{
    Align, Align2, Button, CornerRadius, CursorIcon, Event, Frame, Id, Key, KeyboardShortcut,
    Layout, Margin, Modifiers, Rect, RichText, Sense, Stroke, Ui, UiBuilder, pos2, vec2,
};
use mareader_engine::scope::Scope;
use mareader_settings::{ChromeSettings, KeyCombo, ShortcutAdd, ShortcutRow};

use super::search;
use crate::icons::Icon;
use crate::keymap::{self, Action, Binding, CaptureTarget};
use crate::platform::Platform;
use crate::shared;
use crate::theme::{self, Tokens};
use crate::z_order::Tier;

const PAD_TOP: f32 = 9.0;
const LABEL_H: f32 = 18.0;
const PAD_BOT: f32 = 9.0;
const CHIP_H: f32 = 26.0;
const CHIP_GAP: f32 = 6.0;
const CLEAR_W: f32 = 24.0;
const HEADER_H: f32 = 36.0;
const NOTICE_SECS: f64 = 6.0;
const GO_SECS: f64 = 1.5;

pub(super) fn tab(ui: &mut Ui, chrome: &mut ChromeSettings, _cx: &Scope, platform: Platform) {
    capture(ui.ctx(), chrome, platform);
    let ctx = ui.ctx().clone();
    let go = live_go(&ctx);
    if let Some(go) = &go {
        if let Some(section) = section_of_label(platform, &go.label) {
            unfold(&ctx, section);
        }
        ctx.request_repaint_after(Duration::from_millis(100));
    }
    let needle = stored_query(&ctx).trim().to_lowercase();
    let searching = !needle.is_empty();
    let folded = stored_folded(&ctx);
    let table = keymap::rows(platform, &chrome.shortcuts);
    let mut any = false;
    for (name, list) in keymap::actions(platform) {
        let shown: Vec<&Action> = list
            .iter()
            .filter(|a| matches(a, platform, name, &table, &chrome.shortcut_adds, &needle))
            .collect();
        if shown.is_empty() {
            continue;
        }
        any = true;
        let open = searching || !folded.iter().any(|f| f == name);
        let customized = list
            .iter()
            .filter(|a| action_modified(platform, chrome, a))
            .count();
        super::group(ui, |ui| {
            header(ui, name, shown.len(), open, customized, searching);
            if open {
                super::divider(ui);
                for (i, action) in shown.iter().enumerate() {
                    if i > 0 {
                        super::divider(ui);
                    }
                    let row_go = go.as_ref().filter(|g| g.label == action.label);
                    action_row(ui, chrome, platform, action, row_go);
                }
            }
        });
        ui.add_space(10.0);
    }
    if any {
        super::note(
            ui,
            "Typing-guard keys and Home, End, PageUp and PageDown steering follow standard editor safety rules.",
        );
    } else {
        let t = Tokens::get(&ctx);
        ui.add_space(28.0);
        ui.horizontal(|ui| {
            ui.add_space((ui.available_width() / 2.0 - 90.0).max(0.0));
            ui.label(
                RichText::new(format!(
                    "No shortcuts match “{}”",
                    stored_query(&ctx).trim()
                ))
                .size(t.text_small)
                .color(t.muted),
            );
        });
    }
}

pub(super) fn controls(ui: &mut Ui, chrome: &mut ChromeSettings, platform: Platform) {
    Frame::new()
        .inner_margin(Margin {
            left: 24,
            right: 24,
            top: 2,
            bottom: 10,
        })
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let mut value = stored_query(ui.ctx());
                let out = shared::input(&mut value)
                    .id(Id::unique("shortcuts-search"))
                    .icon(Icon::Search)
                    .hint("Search shortcuts…")
                    .label("Search shortcuts")
                    .clearable(true)
                    .compact()
                    .width(250.0)
                    .show(ui);
                if out.changed() {
                    store_query(ui.ctx(), &value);
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let enabled =
                        keymap::customized(platform, &chrome.shortcuts, &chrome.shortcut_adds);
                    if restore_button(ui, enabled).clicked() {
                        let previous = snapshot(chrome);
                        chrome.shortcuts.clear();
                        chrome.shortcut_adds.clear();
                        keymap::end_capture(ui.ctx());
                        set_notice(
                            ui.ctx(),
                            "Restored defaults".to_owned(),
                            Some(previous),
                            None,
                        );
                    }
                });
            });
            if keymap::capturing(ui.ctx()).is_some() {
                let t = Tokens::get(ui.ctx());
                ui.add_space(5.0);
                ui.horizontal(|ui| {
                    let (dot, _) = ui.allocate_exact_size(vec2(8.0, 8.0), Sense::hover());
                    ui.painter().circle_filled(dot.center(), 3.0, t.warn);
                    ui.label(
                        RichText::new("Press new keys · Esc cancels · Backspace clears")
                            .size(t.text_small)
                            .color(t.muted),
                    );
                });
            }
        });
    notice(ui, chrome);
}

fn restore_button(ui: &mut Ui, enabled: bool) -> egui::Response {
    let t = Tokens::get(ui.ctx());
    let font = theme::medium(t.text_small);
    let label = "Restore defaults";
    let tw = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font.clone(), t.ink)
        .size()
        .x;
    let size = vec2(tw + 40.0, 32.0);
    let (rect, resp) = ui.allocate_exact_size(
        size,
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, label));
    let ink = if enabled {
        t.ink
    } else {
        t.muted.gamma_multiply(0.65)
    };
    let fill = if enabled && resp.hovered() {
        t.hover
    } else {
        t.surface.gamma_multiply(if enabled { 1.0 } else { 0.45 })
    };
    ui.painter().rect(
        rect,
        CornerRadius::same(8),
        fill,
        Stroke::new(1.0, t.line),
        egui::StrokeKind::Inside,
    );
    let spot = Rect::from_center_size(pos2(rect.left() + 18.0, rect.center().y), vec2(14.0, 14.0));
    Icon::Restore.paint(ui, spot, ink);
    ui.painter().text(
        pos2(rect.left() + 28.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        font,
        ink,
    );
    if enabled && resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    resp
}

fn header(ui: &mut Ui, name: &str, count: usize, open: bool, customized: usize, searching: bool) {
    let t = Tokens::get(ui.ctx());
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), HEADER_H), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
    let resp = if searching {
        resp
    } else {
        resp.on_hover_cursor(CursorIcon::PointingHand)
    };
    if resp.hovered() && !searching {
        let r = t.radius_lg as u8;
        let corners = if open {
            egui::CornerRadius {
                nw: r,
                ne: r,
                sw: 0,
                se: 0,
            }
        } else {
            egui::CornerRadius::same(r)
        };
        ui.painter()
            .rect_filled(rect, corners, t.hover.gamma_multiply(0.5));
    }
    let p = ui.painter();
    let y = rect.center().y;
    let chevron = if open { "▾" } else { "▸" };
    p.text(
        pos2(rect.left() + 8.0, y),
        Align2::LEFT_CENTER,
        chevron,
        egui::FontId::proportional(t.text_small),
        t.muted,
    );
    let font = theme::semibold(t.text_small);
    p.text(
        pos2(rect.left() + 24.0, y),
        Align2::LEFT_CENTER,
        name,
        font.clone(),
        t.ink,
    );
    let mut x = rect.left()
        + 24.0
        + ui.painter()
            .layout_no_wrap(name.to_owned(), font, t.ink)
            .size()
            .x
        + 7.0;
    let small = egui::FontId::proportional(t.text_small);
    let count_text = count.to_string();
    p.text(
        pos2(x, y),
        Align2::LEFT_CENTER,
        &count_text,
        small.clone(),
        t.muted,
    );
    x += ui
        .painter()
        .layout_no_wrap(count_text, small.clone(), t.muted)
        .size()
        .x
        + 6.0;
    if !open && customized > 0 {
        let text = format!("{customized} customized");
        p.text(pos2(x, y), Align2::LEFT_CENTER, text, small, t.muted);
    }
    search::touch(ui, name, &resp, true);
    search::cue(ui, name, rect);
    if resp.clicked() && !searching {
        toggle_folded(ui.ctx(), name);
        ui.ctx().request_repaint();
    }
}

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

fn action_row(
    ui: &mut Ui,
    chrome: &mut ChromeSettings,
    platform: Platform,
    action: &Action,
    go: Option<&GoTo>,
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
            bare: bare_only(&b.shortcut),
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
            bare: bare_only(&shortcut),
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
    let modified = action_modified(platform, chrome, action);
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
                            toggle_capture(&ctx, CaptureTarget::Slot(slot));
                        }
                    }
                    ChipAct::Add(j) => {
                        if clear.as_ref().is_some_and(|c| c.clicked()) {
                            remove_add(chrome, j);
                        } else if main.clicked() {
                            toggle_capture(&ctx, CaptureTarget::AddChip(j));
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
        toggle_capture(&ctx, CaptureTarget::NewAdd(action.label));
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
        set_notice(
            &ctx,
            format!("Reset “{}”", action.label),
            Some(previous),
            None,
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

fn toggle_capture(ctx: &egui::Context, target: CaptureTarget) {
    if keymap::capturing(ctx) == Some(target) {
        keymap::end_capture(ctx);
    } else {
        ctx.memory_mut(|m| {
            let id = m.focused();
            if let Some(id) = id {
                m.surrender_focus(id);
            }
        });
        keymap::begin_capture(ctx, target);
    }
}

fn matches(
    action: &Action,
    platform: Platform,
    section: &str,
    table: &[Option<Binding>],
    adds: &[ShortcutAdd],
    needle: &str,
) -> bool {
    if needle.is_empty() {
        return true;
    }
    let flat = |s: &str| {
        s.chars()
            .filter(|c| !c.is_whitespace())
            .collect::<String>()
            .to_lowercase()
    };
    let want = flat(needle);
    if flat(action.label).contains(&want) || flat(section).contains(&want) {
        return true;
    }
    let defaults = keymap::bindings(platform);
    let mut texts: Vec<String> = Vec::new();
    for &slot in &action.slots {
        texts.push(flat(&keymap::text(platform, &defaults[slot].shortcut)));
        if let Some(Some(b)) = table.get(slot) {
            texts.push(flat(&keymap::text(platform, &b.shortcut)));
        }
    }
    for add in adds.iter().filter(|a| a.action == action.label) {
        if let Some(s) = keymap::shortcut_of(&add.combo) {
            texts.push(flat(&keymap::text(platform, &s)));
        }
    }
    texts.iter().any(|t| t.contains(&want))
}

fn section_of_label(platform: Platform, label: &str) -> Option<&'static str> {
    keymap::actions(platform)
        .into_iter()
        .find(|(_, acts)| acts.iter().any(|a| a.label == label))
        .map(|(name, _)| name)
}

fn action_modified(platform: Platform, chrome: &ChromeSettings, action: &Action) -> bool {
    action
        .slots
        .iter()
        .any(|&s| slot_changed(platform, chrome, s))
        || chrome
            .shortcut_adds
            .iter()
            .any(|a| a.action == action.label && keymap::shortcut_of(&a.combo).is_some())
}

fn slot_changed(platform: Platform, chrome: &ChromeSettings, slot: usize) -> bool {
    match chrome.shortcuts.get(slot) {
        Some(Some(ShortcutRow::Cleared)) => true,
        Some(Some(ShortcutRow::Set(combo))) => keymap::shortcut_of(combo)
            .is_some_and(|s| !keymap::same_key(&s, &keymap::bindings(platform)[slot].shortcut)),
        _ => false,
    }
}

fn bare_only(shortcut: &KeyboardShortcut) -> bool {
    let m = shortcut.modifiers;
    let bare = m.is_none() || m == Modifiers::SHIFT;
    bare && matches!(
        shortcut.logical_key,
        Key::Plus
            | Key::Equals
            | Key::Minus
            | Key::H
            | Key::J
            | Key::K
            | Key::L
            | Key::A
            | Key::Space
    )
}

fn put(chrome: &mut ChromeSettings, row: usize, value: Option<ShortcutRow>) {
    if chrome.shortcuts.len() <= row {
        chrome.shortcuts.resize(row + 1, None);
    }
    chrome.shortcuts[row] = value;
}

fn remove_add(chrome: &mut ChromeSettings, index: usize) {
    if index < chrome.shortcut_adds.len() {
        chrome.shortcut_adds.remove(index);
    }
}

#[derive(Clone)]
struct Snapshot {
    slots: Vec<Option<ShortcutRow>>,
    adds: Vec<ShortcutAdd>,
}

fn snapshot(chrome: &ChromeSettings) -> Snapshot {
    Snapshot {
        slots: chrome.shortcuts.clone(),
        adds: chrome.shortcut_adds.clone(),
    }
}

fn target_label(platform: Platform, chrome: &ChromeSettings, target: CaptureTarget) -> String {
    match target {
        CaptureTarget::Slot(slot) => keymap::bindings(platform)[slot].label.to_owned(),
        CaptureTarget::AddChip(j) => chrome
            .shortcut_adds
            .get(j)
            .map_or_else(String::new, |a| a.action.clone()),
        CaptureTarget::NewAdd(label) => label.to_owned(),
    }
}

fn steal(
    ctx: &egui::Context,
    chrome: &mut ChromeSettings,
    platform: Platform,
    want: &KeyboardShortcut,
    target: CaptureTarget,
    own_label: &str,
    previous: Snapshot,
) {
    let mut stolen: Vec<String> = Vec::new();
    let table = keymap::bindings(platform);
    let rows_now = keymap::rows(platform, &chrome.shortcuts);
    for (j, taken) in rows_now.iter().enumerate() {
        if target == CaptureTarget::Slot(j) {
            continue;
        }
        if taken
            .as_ref()
            .is_some_and(|b| keymap::same_key(&b.shortcut, want))
        {
            put(chrome, j, Some(ShortcutRow::Cleared));
            let label = table[j].label.to_owned();
            if label != own_label && !stolen.contains(&label) {
                stolen.push(label);
            }
        }
    }
    let mut drop: Vec<usize> = Vec::new();
    for (j, add) in chrome.shortcut_adds.iter().enumerate() {
        if target == CaptureTarget::AddChip(j) {
            continue;
        }
        if keymap::shortcut_of(&add.combo).is_some_and(|s| keymap::same_key(&s, want)) {
            drop.push(j);
            if add.action != own_label && !stolen.contains(&add.action) {
                stolen.push(add.action.clone());
            }
        }
    }
    for j in drop.into_iter().rev() {
        chrome.shortcut_adds.remove(j);
    }
    if !stolen.is_empty() {
        let from = stolen
            .iter()
            .map(|l| format!("“{l}”"))
            .collect::<Vec<_>>()
            .join(", ");
        set_notice(
            ctx,
            format!("Moved {} from {}", keymap::text(platform, want), from),
            Some(previous),
            Some(stolen[0].clone()),
        );
    }
}

fn action_has(
    platform: Platform,
    chrome: &ChromeSettings,
    label: &str,
    want: &KeyboardShortcut,
) -> bool {
    let rows_now = keymap::rows(platform, &chrome.shortcuts);
    let defaults = keymap::bindings(platform);
    for (i, b) in defaults.iter().enumerate() {
        if b.label == label
            && rows_now
                .get(i)
                .and_then(|r| r.as_ref())
                .is_some_and(|x| keymap::same_key(&x.shortcut, want))
        {
            return true;
        }
    }
    chrome.shortcut_adds.iter().any(|a| {
        a.action == label
            && keymap::shortcut_of(&a.combo).is_some_and(|s| keymap::same_key(&s, want))
    })
}

fn apply_capture(
    ctx: &egui::Context,
    chrome: &mut ChromeSettings,
    platform: Platform,
    target: CaptureTarget,
    combo: KeyCombo,
) {
    let Some(want) = keymap::shortcut_of(&combo) else {
        return;
    };
    let own_label = target_label(platform, chrome, target);
    let previous = snapshot(chrome);
    match target {
        CaptureTarget::NewAdd(label) => {
            if action_has(platform, chrome, label, &want) {
                set_notice(
                    ctx,
                    format!("“{label}” already has {}", keymap::text(platform, &want)),
                    None,
                    None,
                );
                return;
            }
            steal(ctx, chrome, platform, &want, target, &own_label, previous);
            chrome.shortcut_adds.push(ShortcutAdd {
                action: label.to_owned(),
                combo,
            });
        }
        CaptureTarget::Slot(slot) => {
            steal(ctx, chrome, platform, &want, target, &own_label, previous);
            put(chrome, slot, Some(ShortcutRow::Set(combo)));
        }
        CaptureTarget::AddChip(j) => {
            steal(ctx, chrome, platform, &want, target, &own_label, previous);
            if let Some(add) = chrome.shortcut_adds.get_mut(j) {
                add.combo = combo;
            }
        }
    }
}

fn capture(ctx: &egui::Context, chrome: &mut ChromeSettings, platform: Platform) {
    let Some(target) = keymap::capturing(ctx) else {
        return;
    };
    keymap::touch_capture(ctx);
    ctx.request_repaint();
    let hit = ctx.input_mut(|i| {
        let at = i.events.iter().position(|e| {
            matches!(
                e,
                Event::Key {
                    pressed: true,
                    repeat: false,
                    ..
                }
            )
        });
        at.and_then(|p| match i.events.remove(p) {
            Event::Key { key, modifiers, .. } => Some((key, modifiers)),
            _ => None,
        })
    });
    let Some((key, modifiers)) = hit else {
        return;
    };
    match key {
        Key::Escape => keymap::end_capture(ctx),
        Key::Backspace | Key::Delete if modifiers.is_none() => {
            match target {
                CaptureTarget::Slot(slot) => put(chrome, slot, Some(ShortcutRow::Cleared)),
                CaptureTarget::AddChip(j) => remove_add(chrome, j),
                CaptureTarget::NewAdd(_) => {}
            }
            keymap::end_capture(ctx);
        }
        Key::AltLeft
        | Key::AltRight
        | Key::ControlLeft
        | Key::ControlRight
        | Key::ShiftLeft
        | Key::ShiftRight
        | Key::SuperLeft
        | Key::SuperRight
        | Key::CapsLock
        | Key::Fn => {}
        _ => {
            apply_capture(
                ctx,
                chrome,
                platform,
                target,
                keymap::combo_from(modifiers, key),
            );
            keymap::end_capture(ctx);
        }
    }
}

fn query_id() -> Id {
    Id::unique("shortcuts-query")
}

fn stored_query(ctx: &egui::Context) -> String {
    ctx.data(|d| d.get_temp(query_id())).unwrap_or_default()
}

fn store_query(ctx: &egui::Context, value: &str) {
    ctx.data_mut(|d| d.insert_temp(query_id(), value.to_owned()));
}

fn folded_id() -> Id {
    Id::unique("shortcuts-folded")
}

fn stored_folded(ctx: &egui::Context) -> Vec<String> {
    ctx.data(|d| d.get_temp(folded_id())).unwrap_or_default()
}

fn store_folded(ctx: &egui::Context, folded: &[String]) {
    ctx.data_mut(|d| d.insert_temp(folded_id(), folded.to_vec()));
}

fn toggle_folded(ctx: &egui::Context, section: &str) {
    let mut folded = stored_folded(ctx);
    if let Some(at) = folded.iter().position(|f| f == section) {
        folded.remove(at);
    } else {
        folded.push(section.to_owned());
    }
    store_folded(ctx, &folded);
}

fn unfold(ctx: &egui::Context, section: &str) {
    let mut folded = stored_folded(ctx);
    if let Some(at) = folded.iter().position(|f| f == section) {
        folded.remove(at);
        store_folded(ctx, &folded);
    }
}

#[derive(Clone)]
struct GoTo {
    label: String,
    until: f64,
    scrolled: bool,
}

fn go_id() -> Id {
    Id::unique("shortcuts-go-to")
}

fn live_go(ctx: &egui::Context) -> Option<GoTo> {
    let go = ctx
        .data(|d| d.get_temp::<Option<GoTo>>(go_id()))
        .flatten()?;
    if ctx.input(|i| i.time) >= go.until {
        ctx.data_mut(|d| d.insert_temp(go_id(), None::<GoTo>));
        return None;
    }
    Some(go)
}

fn set_go(ctx: &egui::Context, label: &str) {
    let until = ctx.input(|i| i.time) + GO_SECS;
    ctx.data_mut(|d| {
        d.insert_temp(
            go_id(),
            Some(GoTo {
                label: label.to_owned(),
                until,
                scrolled: false,
            }),
        )
    });
    ctx.request_repaint();
}

fn mark_scrolled(ctx: &egui::Context, label: &str) {
    if let Some(mut go) = ctx.data(|d| d.get_temp::<Option<GoTo>>(go_id())).flatten()
        && go.label == label
    {
        go.scrolled = true;
        ctx.data_mut(|d| d.insert_temp(go_id(), Some(go)));
    }
}

#[derive(Clone)]
struct Notice {
    text: String,
    previous: Option<Snapshot>,
    go_to: Option<String>,
    until: f64,
}

fn notice_id() -> Id {
    Id::unique("shortcuts-notice")
}

fn set_notice(
    ctx: &egui::Context,
    text: String,
    previous: Option<Snapshot>,
    go_to: Option<String>,
) {
    let until = ctx.input(|i| i.time) + NOTICE_SECS;
    ctx.data_mut(|d| {
        d.insert_temp(
            notice_id(),
            Some(Notice {
                text,
                previous,
                go_to,
                until,
            }),
        )
    });
    ctx.request_repaint_after(Duration::from_secs(1));
}

fn notice(ui: &mut Ui, chrome: &mut ChromeSettings) {
    let ctx = ui.ctx().clone();
    let Some(current) = ctx
        .data(|d| d.get_temp::<Option<Notice>>(notice_id()))
        .flatten()
    else {
        return;
    };
    if ctx.input(|i| i.time) >= current.until {
        ctx.data_mut(|d| d.insert_temp(notice_id(), None::<Notice>));
        return;
    }
    ctx.request_repaint_after(Duration::from_secs(1));
    let t = Tokens::get(&ctx);
    let tw = ui
        .painter()
        .layout_no_wrap(current.text.clone(), theme::medium(t.text_small), t.ink)
        .size()
        .x;
    let extra = match (&current.previous, &current.go_to) {
        (Some(_), Some(_)) => 118.0,
        (Some(_), None) | (None, Some(_)) => 62.0,
        (None, None) => 24.0,
    };
    let width = tw + extra;
    let room = ui.max_rect();
    let pos = pos2(room.center().x - width / 2.0, room.bottom() - 42.0);
    let mut undo = false;
    let mut go = false;
    crate::z_order::area(
        &ctx,
        Tier::Notification,
        Id::unique("shortcuts-notice-area"),
    )
    .fixed_pos(pos)
    .show(&ctx, |ui| {
        Frame::new()
            .fill(t.surface)
            .stroke(Stroke::new(1.0, t.line))
            .corner_radius(8)
            .inner_margin(Margin::symmetric(12, 7))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(current.text.as_str())
                            .size(t.text_small)
                            .color(t.ink),
                    );
                    if current.go_to.is_some() {
                        ui.add_space(10.0);
                        let button = Button::new(
                            RichText::new("Go to")
                                .font(theme::semibold(t.text_small))
                                .color(t.accent),
                        )
                        .frame(false);
                        if ui.add(button).clicked() {
                            go = true;
                        }
                    }
                    if current.previous.is_some() {
                        ui.add_space(10.0);
                        let button = Button::new(
                            RichText::new("Undo")
                                .font(theme::semibold(t.text_small))
                                .color(t.accent),
                        )
                        .frame(false);
                        if ui.add(button).clicked() {
                            undo = true;
                        }
                    }
                });
            });
    });
    if undo {
        if let Some(previous) = &current.previous {
            chrome.shortcuts = previous.slots.clone();
            chrome.shortcut_adds = previous.adds.clone();
        }
        ctx.data_mut(|d| d.insert_temp(notice_id(), None::<Notice>));
        ctx.request_repaint();
    }
    if go {
        if let Some(label) = &current.go_to {
            set_go(&ctx, label);
        }
        ctx.data_mut(|d| d.insert_temp(notice_id(), None::<Notice>));
        ctx.request_repaint();
    }
}
