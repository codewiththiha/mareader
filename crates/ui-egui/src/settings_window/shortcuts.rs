//! The Shortcuts tab: retake or remove every shortcut by hand.

use std::time::Duration;

use egui::{
    Align, Align2, CornerRadius, CursorIcon, Frame, Id, Layout, Margin, Rect, RichText, Sense,
    Stroke, Ui, pos2, vec2,
};
use mareader_engine::command::Command;
use mareader_engine::scope::Scope;
use mareader_engine::toast::Toast;
use mareader_settings::{ChromeSettings, ShortcutAdd, ShortcutRow};

use super::search;
use crate::fold::{self, Fold};
use crate::icons::Icon;
use crate::keymap::{self, Action};
use crate::platform::Platform;
use crate::shared;
use crate::theme::{self, Tokens};
use crate::ui_command::{Commands, Sent, UiCommand};

mod capture;
mod model;
mod rows;

const HEADER_H: f32 = 36.0;
const GO_SECS: f64 = 1.5;

pub(super) fn tab(
    ui: &mut Ui,
    chrome: &mut ChromeSettings,
    _cx: &Scope,
    platform: Platform,
    out: &mut Commands,
) {
    capture::capture(ui.ctx(), chrome, platform, out);
    let ctx = ui.ctx().clone();
    let go = live_go(&ctx);
    if let Some(go) = &go {
        if let Some(section) = model::section_of_label(platform, &go.label) {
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
            .filter(|a| model::matches(a, platform, name, &table, &chrome.shortcut_adds, &needle))
            .collect();
        if shown.is_empty() {
            continue;
        }
        any = true;
        let open = searching || !folded.iter().any(|f| f == name);
        let customized = list
            .iter()
            .filter(|a| model::action_modified(platform, chrome, a))
            .count();
        super::group(ui, |ui| {
            let fold = header(ui, name, shown.len(), open, customized, searching);
            fold::body(ui, fold_id(name), fold, None, |ui| {
                super::divider(ui);
                for (i, action) in shown.iter().enumerate() {
                    if i > 0 {
                        super::divider(ui);
                    }
                    let row_go = go.as_ref().filter(|g| g.label == action.label);
                    rows::action_row(ui, chrome, platform, action, row_go, out);
                }
            });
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

pub(super) fn controls(
    ui: &mut Ui,
    chrome: &mut ChromeSettings,
    platform: Platform,
    out: &mut Commands,
) {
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
                let typed = shared::input(&mut value)
                    .id(Id::unique("shortcuts-search"))
                    .icon(Icon::Search)
                    .hint("Search shortcuts…")
                    .label("Search shortcuts")
                    .clearable(true)
                    .compact()
                    .width(250.0)
                    .show(ui);
                if typed.changed() {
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
                        notify(
                            out,
                            Toast::info("Restored defaults").undo(undo_command(previous)),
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

fn fold_id(name: &str) -> Id {
    Id::unique(("shortcuts-fold", name))
}

fn header(
    ui: &mut Ui,
    name: &str,
    count: usize,
    mut open: bool,
    customized: usize,
    searching: bool,
) -> Fold {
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
    if resp.clicked() && !searching {
        toggle_folded(ui.ctx(), name);
        open = !open;
        ui.ctx().request_repaint();
    }
    let fold = fold::state(ui.ctx(), fold_id(name), open);
    let y = rect.center().y;
    fold::paint_chevron_turn(ui, pos2(rect.left() + 14.0, y), fold.how, t.muted);
    let p = ui.painter();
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
    fold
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

/// What a toast's Undo sends to put rows and adds back.
fn undo_command(previous: Snapshot) -> Command {
    Command::RestoreShortcuts {
        slots: previous.slots,
        adds: previous.adds,
    }
}

/// Shows `toast` over everything, like any other note.
fn notify(out: &mut Commands, toast: Toast) {
    out.push(Sent::Ui(UiCommand::Notify(toast)));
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

/// A toast's tap asks: open the section and light `label`'s row.
pub(crate) fn reveal_row(ctx: &egui::Context, label: &str) {
    set_go(ctx, label);
}
