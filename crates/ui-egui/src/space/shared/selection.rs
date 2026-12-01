//! Space selection menu, floating toolbar, and two-step delete dialog.

use egui::{Context, Response, RichText, Ui};

use crate::icons::Icon;
use crate::modal::ConfirmAlert;
use crate::shared;
use crate::theme::Tokens;

pub(in crate::space) use crate::shared::MultiSelect;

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
    let initial = if *sure { "Are you sure?" } else { "Delete" };
    let choice = ConfirmAlert::new(id, title, initial)
        .mark(Icon::Alert, t.danger)
        .destructive(true)
        .show_with(ctx, |ui, label| {
            body(ui, sure);
            *label = if *sure { "Are you sure?" } else { "Delete" }.to_owned();
        });
    match choice {
        Some(true) if *sure => (false, true),
        Some(true) => {
            *sure = true;
            (false, false)
        }
        Some(false) => (true, false),
        None => (false, false),
    }
}
