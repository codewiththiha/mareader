//! The Shortcuts tab: retake or remove every shortcut by hand.

use std::time::Duration;

use egui::epaint::tessellator::path::rounded_rectangle;
use egui::epaint::{CornerRadiusF32, RoundedRect};
use egui::{
    Align, Align2, Button, CornerRadius, CursorIcon, Event, Frame, Id, Key, KeyboardShortcut,
    Layout, Margin, Modifiers, Rect, RichText, Sense, Shape, Stroke, Ui, UiBuilder, pos2, vec2,
};
use mareader_engine::scope::Scope;
use mareader_settings::{ChromeSettings, KeyCombo, ShortcutRow};

use super::search;
use crate::icons::Icon;
use crate::keymap::{self, Action, Binding};
use crate::platform::Platform;
use crate::shared;
use crate::theme::{self, Tokens};
use crate::z_order::Tier;

const ROW_H: f32 = 36.0;
const CHIP_H: f32 = 26.0;
const CLEAR_W: f32 = 24.0;
const GUTTER: f32 = 18.0;
const NOTICE_SECS: f64 = 6.0;

pub(super) fn tab(ui: &mut Ui, chrome: &mut ChromeSettings, _cx: &Scope, platform: Platform) {
    capture(ui.ctx(), chrome, platform);
    let needle = stored_query(ui.ctx()).trim().to_lowercase();
    let table = keymap::rows(platform, &chrome.shortcuts);
    let mut any = false;
    for (name, list) in keymap::actions(platform) {
        let shown: Vec<&Action> = list
            .iter()
            .filter(|a| matches(a, platform, name, &table, &needle))
            .collect();
        if shown.is_empty() {
            continue;
        }
        any = true;
        section_header(ui, name);
        super::group(ui, |ui| {
            for (i, action) in shown.iter().enumerate() {
                if i > 0 {
                    super::divider(ui);
                }
                action_row(ui, chrome, platform, action);
            }
        });
    }
    if any {
        super::note(
            ui,
            "Bare keys work only when nothing is being typed; arrows and Space steer a focused control.",
        );
    } else {
        let t = Tokens::get(ui.ctx());
        ui.add_space(28.0);
        ui.horizontal(|ui| {
            ui.add_space((ui.available_width() / 2.0 - 90.0).max(0.0));
            ui.label(
                RichText::new(format!(
                    "No shortcuts match “{}”",
                    stored_query(ui.ctx()).trim()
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
                    let enabled = keymap::customized(platform, &chrome.shortcuts);
                    if restore_button(ui, enabled).clicked() {
                        let previous = chrome.shortcuts.clone();
                        chrome.shortcuts.clear();
                        keymap::end_capture(ui.ctx());
                        set_notice(ui.ctx(), "Restored defaults".to_owned(), previous);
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

fn section_header(ui: &mut Ui, title: &str) {
    let t = Tokens::get(ui.ctx());
    ui.add_space(16.0);
    let resp = ui.label(
        RichText::new(title)
            .font(theme::semibold(t.text_small))
            .color(t.ink),
    );
    search::touch(ui, title, &resp, true);
    search::cue(ui, title, resp.rect);
    ui.add_space(7.0);
}

fn matches(
    action: &Action,
    platform: Platform,
    section: &str,
    table: &[Option<Binding>],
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
    action.slots.iter().any(|&slot| {
        let mut texts = vec![flat(&keymap::text(platform, &defaults[slot].shortcut))];
        if let Some(Some(b)) = table.get(slot) {
            texts.push(flat(&keymap::text(platform, &b.shortcut)));
        }
        texts.iter().any(|t| t.contains(&want))
    })
}

fn action_row(ui: &mut Ui, chrome: &mut ChromeSettings, platform: Platform, action: &Action) {
    let t = Tokens::get(ui.ctx());
    let ctx = ui.ctx().clone();
    let table = keymap::rows(platform, &chrome.shortcuts);
    let taking = keymap::capturing(&ctx);
    let modified = action
        .slots
        .iter()
        .any(|&s| slot_changed(platform, chrome, s));
    let hint = action.slots.iter().any(|&s| {
        table
            .get(s)
            .and_then(|r| r.as_ref())
            .is_some_and(|b| bare_only(&b.shortcut))
    });
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::hover());
    let p = ui.painter();
    let x = rect.left() + 2.0;
    if modified {
        p.circle_filled(pos2(rect.left() - 6.0, rect.center().y), 2.5, t.accent);
    }
    let font = egui::FontId::proportional(t.text);
    p.text(
        pos2(x, rect.center().y),
        Align2::LEFT_CENTER,
        action.label,
        font.clone(),
        t.ink,
    );
    if hint {
        let w = p
            .layout_no_wrap(action.label.to_owned(), font, t.ink)
            .size()
            .x;
        p.text(
            pos2(x + w + 8.0, rect.center().y),
            Align2::LEFT_CENTER,
            "when not typing",
            egui::FontId::proportional(10.0),
            t.muted.gamma_multiply(0.72),
        );
    }
    let zone = Rect::from_min_max(
        pos2(rect.left(), rect.top()),
        pos2(rect.right() - 2.0, rect.bottom()),
    );
    let builder = UiBuilder::new()
        .max_rect(zone)
        .layout(Layout::right_to_left(Align::Center));
    let mut right = ui.new_child(builder);
    right.spacing_mut().item_spacing.x = 6.0;
    if modified {
        if gutter_reset(&mut right, action.label) {
            let previous = chrome.shortcuts.clone();
            for &slot in &action.slots {
                put(chrome, slot, None);
            }
            set_notice(&ctx, format!("Reset “{}”", action.label), previous);
        }
    } else {
        right.allocate_exact_size(vec2(GUTTER, GUTTER), Sense::hover());
    }
    for (n, &slot) in action.slots.iter().enumerate().rev() {
        let name = if action.slots.len() > 1 {
            format!("{} shortcut {}", action.label, n + 1)
        } else {
            format!("{} shortcut", action.label)
        };
        let taken = table.get(slot).and_then(|r| r.as_ref());
        let live = taking == Some(slot);
        let (main, clear) = slot_chip(&mut right, slot, taken, live, platform, &name);
        if clear.as_ref().is_some_and(|c| c.clicked()) {
            put(chrome, slot, Some(ShortcutRow::Cleared));
        } else if main.clicked() {
            if live {
                keymap::end_capture(&ctx);
            } else {
                ctx.memory_mut(|m| {
                    let id = m.focused();
                    if let Some(id) = id {
                        m.surrender_focus(id);
                    }
                });
                keymap::begin_capture(&ctx, slot);
            }
        }
    }
    drop(right);
    search::touch(ui, action.label, &resp, false);
    search::cue(ui, action.label, rect);
}

fn slot_chip(
    ui: &mut Ui,
    slot: usize,
    taken: Option<&Binding>,
    live: bool,
    platform: Platform,
    name: &str,
) -> (egui::Response, Option<egui::Response>) {
    let t = Tokens::get(ui.ctx());
    let font = theme::medium(t.text_small);
    let (text, bound) = if live {
        ("Press keys…".to_owned(), false)
    } else {
        match taken {
            Some(b) => (keymap::text(platform, &b.shortcut), true),
            None => ("+ Add".to_owned(), false),
        }
    };
    let tw = ui
        .painter()
        .layout_no_wrap(text.clone(), font.clone(), t.ink)
        .size()
        .x;
    let want = if live {
        (tw + 24.0).max(96.0)
    } else if bound {
        (tw + 34.0).max(48.0)
    } else {
        (tw + 24.0).max(56.0)
    };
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
    } else if taken.is_none() {
        if main.hovered() {
            p.rect_filled(rect, CornerRadius::same(6), t.hover.gamma_multiply(0.6));
        }
        let mut edge = Vec::new();
        rounded_rectangle(
            &mut edge,
            RoundedRect::new(rect.shrink(0.5), CornerRadiusF32::same(6.0)),
        );
        if let Some(&start) = edge.first() {
            edge.push(start);
        }
        let dash = t
            .muted
            .gamma_multiply(if main.hovered() { 1.0 } else { 0.55 });
        p.extend(Shape::dashed_line(&edge, Stroke::new(1.25, dash), 5.0, 4.0));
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
    let ink = if live {
        t.warn
    } else if bound {
        t.ink
    } else {
        t.muted
    };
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
        let r = ui.interact(
            zone,
            ui.next_auto_id().with(("clear", slot)),
            Sense::click(),
        );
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

fn gutter_reset(ui: &mut Ui, label: &str) -> bool {
    let t = Tokens::get(ui.ctx());
    let name = format!("Reset {label}");
    let (rect, resp) = ui.allocate_exact_size(vec2(GUTTER, GUTTER), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &name));
    shared::tip(&resp, &name, None);
    if resp.hovered() {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(5), t.hover.gamma_multiply(0.6));
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let ink = if resp.hovered() { t.ink } else { t.muted };
    Icon::Restore.paint(
        ui,
        Rect::from_center_size(rect.center(), vec2(13.0, 13.0)),
        ink,
    );
    resp.clicked()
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

fn retake(
    ctx: &egui::Context,
    chrome: &mut ChromeSettings,
    platform: Platform,
    row: usize,
    combo: KeyCombo,
) {
    let previous = chrome.shortcuts.clone();
    let mut stolen: Vec<&'static str> = Vec::new();
    if let Some(want) = keymap::shortcut_of(&combo) {
        let before = keymap::rows(platform, &chrome.shortcuts);
        let table = keymap::bindings(platform);
        for (j, taken) in before.iter().enumerate() {
            if j != row
                && taken
                    .as_ref()
                    .is_some_and(|b| keymap::same_key(&b.shortcut, &want))
            {
                if !stolen.contains(&table[j].label) {
                    stolen.push(table[j].label);
                }
                put(chrome, j, Some(ShortcutRow::Cleared));
            }
        }
        if !stolen.is_empty() {
            let label = keymap::actions(platform)
                .iter()
                .flat_map(|(_, acts)| acts.iter())
                .find(|a| a.slots.contains(&row))
                .map_or(table[row].label, |a| a.label);
            let from = stolen
                .iter()
                .map(|l| format!("“{l}”"))
                .collect::<Vec<_>>()
                .join(", ");
            set_notice(
                ctx,
                format!(
                    "Reassigned {} from {} to “{}”",
                    keymap::text(platform, &want),
                    from,
                    label
                ),
                previous,
            );
        }
    }
    put(chrome, row, Some(ShortcutRow::Set(combo)));
}

fn capture(ctx: &egui::Context, chrome: &mut ChromeSettings, platform: Platform) {
    let Some(row) = keymap::capturing(ctx) else {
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
            put(chrome, row, Some(ShortcutRow::Cleared));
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
            retake(
                ctx,
                chrome,
                platform,
                row,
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

#[derive(Clone)]
struct Notice {
    text: String,
    previous: Vec<Option<ShortcutRow>>,
    until: f64,
}

fn notice_id() -> Id {
    Id::unique("shortcuts-notice")
}

fn set_notice(ctx: &egui::Context, text: String, previous: Vec<Option<ShortcutRow>>) {
    let until = ctx.input(|i| i.time) + NOTICE_SECS;
    ctx.data_mut(|d| {
        d.insert_temp(
            notice_id(),
            Some(Notice {
                text,
                previous,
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
    let width = tw + 120.0;
    let room = ui.max_rect();
    let pos = pos2(room.center().x - width / 2.0, room.bottom() - 42.0);
    let mut undo = false;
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
                });
            });
    });
    if undo {
        chrome.shortcuts = current.previous.clone();
        ctx.data_mut(|d| d.insert_temp(notice_id(), None::<Notice>));
        ctx.request_repaint();
    }
}
