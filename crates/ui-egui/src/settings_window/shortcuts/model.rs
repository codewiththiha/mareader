//! Shortcut search and customization predicates.

use egui::{Key, KeyboardShortcut, Modifiers};
use mareader_settings::{ChromeSettings, ShortcutAdd, ShortcutRow};

use crate::keymap::{self, Action, Binding};
use crate::platform::Platform;

pub(super) fn matches(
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

pub(super) fn section_of_label(platform: Platform, label: &str) -> Option<&'static str> {
    keymap::actions(platform)
        .into_iter()
        .find(|(_, acts)| acts.iter().any(|a| a.label == label))
        .map(|(name, _)| name)
}

pub(super) fn action_modified(
    platform: Platform,
    chrome: &ChromeSettings,
    action: &Action,
) -> bool {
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

pub(super) fn bare_only(shortcut: &KeyboardShortcut) -> bool {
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
