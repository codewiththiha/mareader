//! Multi-select state, toolbar, context menu, and two-step delete dialog.

use std::collections::BTreeMap;

use egui::{Context, Response, RichText, Ui};

use crate::icons::Icon;
use crate::modal::{self, Dialog};
use crate::shared;
use crate::theme::Tokens;

/// Generic ordered multi-select map keyed by `K` storing `V`.
pub(in crate::space) struct MultiSelect<K, V> {
    picked: BTreeMap<K, V>,
    visible: Vec<(K, V)>,
    all: bool,
}

impl<K, V> Default for MultiSelect<K, V> {
    fn default() -> Self {
        Self {
            picked: BTreeMap::new(),
            visible: Vec::new(),
            all: false,
        }
    }
}

impl<K: Ord + Clone, V: Clone> MultiSelect<K, V> {
    pub fn begin(&mut self) {
        self.visible.clear();
        self.all = false;
    }

    pub fn see(&mut self, key: K, value: V) {
        self.visible.push((key, value));
    }

    pub fn finish(&mut self) {
        if self.all {
            for (k, v) in &self.visible {
                self.picked.insert(k.clone(), v.clone());
            }
        }
    }

    pub fn select_all_visible(&mut self) {
        self.all = true;
    }

    pub fn contains(&self, key: &K) -> bool {
        self.picked.contains_key(key)
    }

    pub fn active(&self) -> bool {
        !self.picked.is_empty()
    }

    pub fn len(&self) -> usize {
        self.picked.len()
    }

    pub fn toggle(&mut self, key: K, value: V) {
        if self.picked.remove(&key).is_none() {
            self.picked.insert(key, value);
        }
    }

    pub fn clear(&mut self) -> bool {
        if self.picked.is_empty() {
            return false;
        }
        self.picked.clear();
        true
    }

    pub fn values(&self) -> Vec<V> {
        self.picked.values().cloned().collect()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::space) enum MenuPick {
    ShowInBook,
    Toggle,
    SelectAll,
    Clear,
    Delete,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::space) enum BarPick {
    Clear,
    Delete,
}

/// Shared right-click selection menu for Space vocabulary and note items.
pub(in crate::space) fn selection_menu(
    hit: &Response,
    selected: bool,
    active: bool,
    can_open: bool,
) -> Option<MenuPick> {
    let mut pick = None;
    shared::context_menu(hit, |ui| {
        ui.add_enabled_ui(can_open, |ui| {
            if shared::menu_row(ui, Icon::Book, "Show in book", None, false).clicked() {
                pick = Some(MenuPick::ShowInBook);
            }
        });
        let label = if selected { "Deselect" } else { "Select" };
        if shared::menu_row(ui, Icon::Check, label, None, false).clicked() {
            pick = Some(MenuPick::Toggle);
        }
        if shared::menu_row(ui, Icon::List, "Select all visible", None, false).clicked() {
            pick = Some(MenuPick::SelectAll);
        }
        if active && shared::menu_row(ui, Icon::Close, "Clear selection", None, false).clicked() {
            pick = Some(MenuPick::Clear);
        }
        shared::menu_rule(ui);
        if shared::menu_row_danger(ui, Icon::Remove, "Delete…").clicked() {
            pick = Some(MenuPick::Delete);
        }
    });
    pick
}

/// Shared `accent_soft` floating selection bar above Space rooms.
pub(in crate::space) fn selection_toolbar(
    ui: &mut Ui,
    count: usize,
    t: &Tokens,
) -> Option<BarPick> {
    if count == 0 {
        return None;
    }
    let mut pick = None;
    egui::Frame::new()
        .fill(t.accent_soft)
        .corner_radius(t.radius)
        .inner_margin(egui::Margin::symmetric(12, 6))
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(format!("{count} selected")).color(t.ink));
                if super::super::look::text_button(
                    ui,
                    (Icon::Close, "Clear"),
                    "Clear selection",
                    t.ink,
                )
                .clicked()
                {
                    pick = Some(BarPick::Clear);
                }
                if super::super::look::text_button(
                    ui,
                    (Icon::Remove, "Delete selected"),
                    "Delete selected…",
                    t.danger,
                )
                .clicked()
                {
                    pick = Some(BarPick::Delete);
                }
            });
        });
    pick
}

/// Two-step destructive confirmation modal shared across Space rooms.
pub(in crate::space) fn two_step_delete_dialog(
    ctx: &Context,
    id: &'static str,
    title: &str,
    sure: &mut bool,
    t: &Tokens,
    body: impl FnOnce(&mut Ui, &mut bool),
) -> (bool, bool) {
    let mut cancel = false;
    let mut confirm = false;
    let shown = Dialog::new(id).show(ctx, |ui| {
        ui.set_width((ctx.content_rect().width() - 64.0).clamp(180.0, 390.0));
        modal::heading(ui, Some((Icon::Alert, t.danger)), title, None, t);
        ui.add_space(10.0);
        body(ui, sure);
        ui.add_space(12.0);
        modal::buttons(ui, |ui| {
            let label = if *sure { "Are you sure?" } else { "Delete" };
            if modal::primary(ui, label, t.danger, t).clicked() {
                if *sure {
                    confirm = true;
                } else {
                    *sure = true;
                }
            }
            if modal::quiet(ui, "Cancel", t).clicked() {
                cancel = true;
            }
        });
    });
    if shown.should_close() {
        cancel = true;
    }
    (cancel, confirm)
}

#[cfg(test)]
mod tests {
    use super::MultiSelect;

    #[test]
    fn toggle_finish_and_clear_manage_visible_picks() {
        let mut s = MultiSelect::<u32, &'static str>::default();
        s.begin();
        s.see(1, "alpha");
        s.see(2, "beta");
        s.toggle(1, "alpha");
        assert!(s.contains(&1));
        assert_eq!(s.len(), 1);
        s.select_all_visible();
        s.finish();
        assert_eq!(s.len(), 2);
        assert!(s.clear());
        assert!(!s.active());
        assert!(!s.clear());
    }
}
