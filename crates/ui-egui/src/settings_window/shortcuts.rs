//! The Shortcuts tab: retake or remove every shortcut by hand.

use egui::{Align, CornerRadius, Event, Key, Layout, RichText, Sense, Stroke, Ui, vec2};
use mareader_engine::scope::{Applies, Scope};
use mareader_settings::{ChromeSettings, KeyCombo, ShortcutRow};

use super::{row, rows};
use crate::icons::Icon;
use crate::keymap::{self, Action};
use crate::platform::Platform;
use crate::shared;
use crate::theme::{self, Tokens};

pub(super) fn tab(ui: &mut Ui, chrome: &mut ChromeSettings, cx: &Scope, platform: Platform) {
    capture(ui, chrome, platform);
    intro(ui, chrome, platform);
    for (name, list) in keymap::actions(platform) {
        rows(ui, cx, Applies::Always, name, |r| {
            for action in &list {
                r.always(|ui| action_row(ui, chrome, platform, action));
            }
        });
    }
}

fn intro(ui: &mut Ui, chrome: &mut ChromeSettings, platform: Platform) {
    let t = Tokens::get(ui.ctx());
    let taking = keymap::capturing(ui.ctx()).is_some();
    let text = if taking {
        "Press the new keys. Esc cancels; Backspace removes the shortcut."
    } else {
        "Click a shortcut, then press the new keys. Esc cancels; Backspace removes."
    };
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        ui.label(RichText::new(text).size(t.text_small).color(t.muted));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if shared::small_icon_button(ui, Icon::Restore, "Reset all shortcuts").clicked()
                && keymap::customized(platform, &chrome.shortcuts)
            {
                chrome.shortcuts.clear();
                keymap::end_capture(ui.ctx());
            }
        });
    });
    ui.add_space(4.0);
}

fn action_row(ui: &mut Ui, chrome: &mut ChromeSettings, platform: Platform, action: &Action) {
    let ctx = ui.ctx();
    let table = keymap::rows(platform, &chrome.shortcuts);
    let taking = keymap::capturing(ctx);
    let many = action.slots.len() > 1;
    row(ui, action.label, "", |ui| {
        for (n, &slot) in action.slots.iter().enumerate().rev() {
            let name = if many {
                format!("{} shortcut {}", action.label, n + 1)
            } else {
                format!("{} shortcut", action.label)
            };
            if chrome
                .shortcuts
                .get(slot)
                .and_then(|r| r.as_ref())
                .is_some()
                && shared::small_icon_button(ui, Icon::Restore, &format!("Reset {name}")).clicked()
            {
                put(chrome, slot, None);
            }
            let taken = table.get(slot).and_then(|r| r.as_ref());
            if taken.is_some()
                && shared::small_icon_button(ui, Icon::Close, &format!("Clear {name}")).clicked()
            {
                put(chrome, slot, Some(ShortcutRow::Cleared));
            }
            let live = taking == Some(slot);
            let (text, dim) = if live {
                ("Press keys…".to_owned(), false)
            } else {
                match taken {
                    Some(b) => (keymap::text(platform, &b.shortcut), false),
                    None => ("Not set".to_owned(), true),
                }
            };
            if chip(ui, &text, live, dim, &name).clicked() {
                if live {
                    keymap::end_capture(ui.ctx());
                } else {
                    keymap::begin_capture(ui.ctx(), slot);
                }
            }
        }
    });
}

fn chip(ui: &mut Ui, text: &str, taking: bool, dim: bool, name: &str) -> egui::Response {
    let t = Tokens::get(ui.ctx());
    let font = theme::medium(t.text_small);
    let wide = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font.clone(), t.ink)
        .size()
        .x;
    let (rect, r) = ui.allocate_exact_size(vec2(wide + 18.0, 26.0), Sense::click());
    let r = r.on_hover_cursor(egui::CursorIcon::PointingHand);
    r.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, taking, name));
    let fill = if taking {
        t.selected
    } else if r.hovered() {
        t.hover
    } else {
        t.surface
    };
    let edge = if taking { t.accent } else { t.line };
    ui.painter().rect(
        rect,
        CornerRadius::same(6),
        fill,
        Stroke::new(1.0, edge),
        egui::StrokeKind::Inside,
    );
    let ink = if taking {
        t.accent
    } else if dim {
        t.muted
    } else {
        t.ink
    };
    ui.painter()
        .text(rect.center(), egui::Align2::CENTER_CENTER, text, font, ink);
    r
}

fn put(chrome: &mut ChromeSettings, row: usize, value: Option<ShortcutRow>) {
    if chrome.shortcuts.len() <= row {
        chrome.shortcuts.resize(row + 1, None);
    }
    chrome.shortcuts[row] = value;
}

fn retake(chrome: &mut ChromeSettings, platform: Platform, row: usize, combo: KeyCombo) {
    if let Some(want) = keymap::shortcut_of(&combo) {
        let before = keymap::rows(platform, &chrome.shortcuts);
        for (j, taken) in before.iter().enumerate() {
            if j != row
                && taken
                    .as_ref()
                    .is_some_and(|b| keymap::same_key(&b.shortcut, &want))
            {
                put(chrome, j, Some(ShortcutRow::Cleared));
            }
        }
    }
    put(chrome, row, Some(ShortcutRow::Set(combo)));
}

fn capture(ui: &mut Ui, chrome: &mut ChromeSettings, platform: Platform) {
    let ctx = ui.ctx();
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
            retake(chrome, platform, row, keymap::combo_from(modifiers, key));
            keymap::end_capture(ctx);
        }
    }
}
