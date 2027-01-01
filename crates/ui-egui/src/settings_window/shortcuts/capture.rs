//! Key capture, shortcut conflicts, and capture event handling.

use egui::{Event, Key, KeyboardShortcut};
use mareader_engine::toast::Toast;
use mareader_settings::{ChromeSettings, KeyCombo, ShortcutAdd, ShortcutRow};

use super::{Snapshot, notify, put, remove_add, snapshot, undo_command};
use crate::keymap::{self, CaptureTarget};
use crate::platform::Platform;
use crate::ui_command::{Commands, Sent, UiCommand};

pub(super) fn toggle_capture(ctx: &egui::Context, target: CaptureTarget) {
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
    chrome: &mut ChromeSettings,
    platform: Platform,
    want: &KeyboardShortcut,
    target: CaptureTarget,
    own_label: &str,
    previous: Snapshot,
    out: &mut Commands,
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
        out.push(Sent::Ui(UiCommand::NotifyJump(
            Toast::info(format!(
                "Moved {} from {}",
                keymap::text(platform, want),
                from
            ))
            .undo(undo_command(previous)),
            Box::new(UiCommand::RevealShortcut(stolen[0].clone())),
        )));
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
    chrome: &mut ChromeSettings,
    platform: Platform,
    target: CaptureTarget,
    combo: KeyCombo,
    out: &mut Commands,
) {
    let Some(want) = keymap::shortcut_of(&combo) else {
        return;
    };
    let own_label = target_label(platform, chrome, target);
    let previous = snapshot(chrome);
    match target {
        CaptureTarget::NewAdd(label) => {
            if action_has(platform, chrome, label, &want) {
                notify(
                    out,
                    Toast::info(format!(
                        "“{label}” already has {}",
                        keymap::text(platform, &want)
                    )),
                );
                return;
            }
            steal(chrome, platform, &want, target, &own_label, previous, out);
            chrome.shortcut_adds.push(ShortcutAdd {
                action: label.to_owned(),
                combo,
            });
        }
        CaptureTarget::Slot(slot) => {
            steal(chrome, platform, &want, target, &own_label, previous, out);
            put(chrome, slot, Some(ShortcutRow::Set(combo)));
        }
        CaptureTarget::AddChip(j) => {
            steal(chrome, platform, &want, target, &own_label, previous, out);
            if let Some(add) = chrome.shortcut_adds.get_mut(j) {
                add.combo = combo;
            }
        }
    }
}

pub(super) fn capture(
    ctx: &egui::Context,
    chrome: &mut ChromeSettings,
    platform: Platform,
    out: &mut Commands,
) {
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
                chrome,
                platform,
                target,
                keymap::combo_from(modifiers, key),
                out,
            );
            keymap::end_capture(ctx);
        }
    }
}
