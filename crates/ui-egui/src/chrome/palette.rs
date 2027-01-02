//! Command palette: fuzzy search over UI and engine commands (`Mod+K`).

use egui::{
    Align, Align2, Color32, Context, CornerRadius, CursorIcon, FontId, Frame, Id, Key,
    KeyboardShortcut, Layout, Margin, Modifiers, Pos2, Rect, RichText, ScrollArea, Sense, Stroke,
    TextEdit, Ui, UiBuilder, Vec2, pos2, vec2,
};
use mareader_engine::command_spec::{CommandSpec, SPECS};
use mareader_engine::session::Session;
use serde_json::{Map, Value};

use crate::icons::Icon;
use crate::keymap;
use crate::modal::Dialog;
use crate::platform::Platform;
use crate::shared;
use crate::theme::{self, Tokens};
use crate::ui_command::{Allows, Commands, Sent, UI_COMMANDS, UiCommandMeta, parse_ui_command};

const OPEN: &str = "command-palette-open";
const MODAL: &str = "command-palette";
const STATE: &str = "command-palette-state";
const RECENT: &str = "command-palette-recent";
const CARD_W: f32 = 540.0;
const STRIP_H: f32 = 48.0;
const ROW_H: f32 = 36.0;
const HEADER_H: f32 = 20.0;
const LIST_MAX_H: f32 = 304.0;
const RECENT_MAX: usize = 5;
/// Browse groups in display order; `Recent` leads while it has entries.
const GROUP_ORDER: [&str; 10] = [
    "Recent",
    "Reading",
    "View",
    "Study",
    "Navigation",
    "File",
    "Library",
    "App",
    "AI",
    "Pane",
];

#[derive(Clone, Default)]
struct State {
    query: String,
    selected: usize,
    scroll_to: bool,
    last_pointer: Option<Pos2>,
}

#[derive(Clone, Copy)]
enum Action {
    Ui(&'static UiCommandMeta),
    Engine(&'static CommandSpec),
}

#[derive(Clone)]
struct Entry {
    id: &'static str,
    title: &'static str,
    group: &'static str,
    icon: Icon,
    shortcut: Option<String>,
    disabled: Option<&'static str>,
    action: Action,
    score: i32,
}

/// Whether the command palette modal is currently open.
pub fn is_open(ctx: &Context) -> bool {
    ctx.data(|d| d.get_temp::<bool>(Id::unique(OPEN)))
        .unwrap_or(false)
}

/// Opens the command palette, or closes it when already open.
pub fn toggle(ctx: &Context) {
    if is_open(ctx) {
        close(ctx);
    } else {
        open(ctx);
    }
}

/// Opens the command palette and resets the filter query.
pub fn open(ctx: &Context) {
    ctx.data_mut(|d| {
        d.insert_temp(Id::unique(OPEN), true);
        d.insert_temp(Id::unique(STATE), State::default());
    });
}

/// Closes the command palette.
pub fn close(ctx: &Context) {
    ctx.data_mut(|d| {
        d.insert_temp(Id::unique(OPEN), false);
        d.remove::<State>(Id::unique(STATE));
    });
}

/// Draws the command palette modal while open and queues any chosen command.
pub fn show(ctx: &Context, session: &Session, platform: Platform, out: &mut Commands) {
    if !is_open(ctx) {
        return;
    }
    let state_id = Id::unique(STATE);
    let mut state: State = ctx
        .data(|d| d.get_temp::<State>(state_id))
        .unwrap_or_default();
    let recent = recent_ids(ctx);
    let query = state.query.trim().to_owned();
    let entries = matching_entries(ctx, session, platform, &query, &recent);
    if entries.is_empty() {
        state.selected = 0;
    } else if state.selected >= entries.len() {
        state.selected = entries.len() - 1;
    }

    let mut run_index = step_selection(ctx, &mut state, entries.len());
    let mut dismiss = ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape));
    let grouped = query.is_empty();
    let list_h = if entries.is_empty() {
        72.0
    } else {
        list_natural_height(&entries, grouped)
    };

    let response = Dialog::new(MODAL)
        .margin(0)
        .width(CARD_W)
        .anchored_top()
        .instant()
        .show(ctx, |ui| {
            let t = Tokens::get(ui.ctx());
            if search_strip(ui, &mut state, &t) {
                state.selected = 0;
                state.scroll_to = true;
            }
            hairline(ui, &t);
            if entries.is_empty() {
                let none = format!("No commands matching \u{201c}{query}\u{201d}");
                let (rect, _) =
                    ui.allocate_exact_size(vec2(ui.available_width(), list_h), Sense::hover());
                ui.painter().text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    none,
                    FontId::proportional(t.text),
                    t.muted,
                );
            } else {
                let budget = (ctx.content_rect().height() - 190.0).clamp(170.0, LIST_MAX_H);
                let max_list_h = list_height(&entries, grouped, budget);
                let framed = Frame::new()
                    .inner_margin(Margin::symmetric(8, 6))
                    .show(ui, |ui| {
                        let body = ScrollArea::vertical()
                            .id_salt((MODAL, "list"))
                            .max_height(max_list_h)
                            .min_scrolled_height(list_h.min(max_list_h))
                            .auto_shrink([false, true])
                            .show(ui, |ui| {
                                ui.spacing_mut().item_spacing.y = 1.0;
                                draw_list(ui, &entries, &mut state, grouped, &query)
                            });
                        body.inner
                    });
                if let Some(clicked) = framed.inner {
                    run_index = Some(clicked);
                }
            }
            state.scroll_to = false;
            footer(ui, &t, entries.len(), grouped);
        });

    if let Some(idx) = run_index
        && let Some(entry) = entries.get(idx)
        && entry.disabled.is_none()
        && let Some(sent) = build_command(session, &entry.action)
    {
        record_recent(ctx, entry.id);
        out.push(sent);
        dismiss = true;
    }

    if dismiss || response.should_close() {
        close(ctx);
    } else {
        ctx.data_mut(|d| d.insert_temp(state_id, state));
    }
}

fn step_selection(ctx: &Context, state: &mut State, count: usize) -> Option<usize> {
    if count == 0 {
        return None;
    }
    let down = ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::ArrowDown));
    let up = ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::ArrowUp));
    let enter = ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter));
    if down {
        state.selected = (state.selected + 1) % count;
        state.scroll_to = true;
    } else if up {
        state.selected = (state.selected + count - 1) % count;
        state.scroll_to = true;
    }
    enter.then_some(state.selected)
}

/// One full-width hairline across the card.
fn hairline(ui: &mut Ui, t: &Tokens) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter()
        .hline(rect.x_range(), rect.center().y, Stroke::new(1.0, t.line));
}

/// The borderless search strip at the card's top edge.
fn search_strip(ui: &mut Ui, state: &mut State, t: &Tokens) -> bool {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), STRIP_H), Sense::hover());
    let cy = rect.center().y;
    let icon_rect = Rect::from_min_size(pos2(rect.left() + 16.0, cy - 8.0), Vec2::splat(16.0));
    Icon::Search.paint(ui, icon_rect, t.muted);
    let room = Rect::from_min_max(
        pos2(rect.left() + 42.0, rect.top() + 3.0),
        pos2(rect.right() - 58.0, rect.bottom() - 3.0),
    );
    let builder = UiBuilder::new()
        .max_rect(room)
        .layout(Layout::left_to_right(Align::Center));
    let mut child = ui.new_child(builder);
    let edit = TextEdit::singleline(&mut state.query)
        .id(Id::unique((MODAL, "filter")))
        .hint_text(RichText::new("Type a command\u{2026}").color(t.muted.gamma_multiply(0.75)))
        .font(FontId::proportional(t.text + 0.5))
        .text_color(t.ink)
        .frame(Frame::NONE)
        .margin(Margin::ZERO)
        .align(Align2::LEFT_CENTER)
        .min_size(room.size())
        .desired_width(room.width());
    let response = child.add(edit);
    shared::name(&response, "Command palette filter");
    if !response.has_focus() {
        response.request_focus();
    }
    let mut cleared = false;
    if state.query.is_empty() {
        shared::paint_keycap(ui, rect.right() - 16.0, cy, "Esc", t);
    } else {
        let hit = Rect::from_min_size(pos2(rect.right() - 40.0, cy - 12.0), Vec2::splat(24.0));
        let resp = ui.interact(hit, Id::unique((MODAL, "clear")), Sense::click());
        if resp.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        let tint = if resp.hovered() { t.ink } else { t.muted };
        let glyph = Rect::from_center_size(hit.center(), Vec2::splat(14.0));
        Icon::Close.paint(ui, glyph, tint);
        shared::name(&resp, "Clear search");
        if resp.clicked() {
            state.query.clear();
            cleared = true;
            response.request_focus();
            ui.ctx().request_repaint();
        }
    }
    cleared || response.changed()
}

fn list_natural_height(entries: &[Entry], grouped: bool) -> f32 {
    list_height(entries, grouped, f32::INFINITY)
}

/// List height snapped to whole rows within `budget`, never mid-row.
fn list_height(entries: &[Entry], grouped: bool, budget: f32) -> f32 {
    let mut total = 0.0;
    let mut blocks = 0usize;
    let mut last_group = "";
    for entry in entries {
        let mut trial = total;
        let mut trial_blocks = blocks;
        if grouped && entry.group != last_group {
            if !last_group.is_empty() {
                trial = add_block(trial, trial_blocks, 8.0);
                trial_blocks += 1;
            }
            trial = add_block(trial, trial_blocks, HEADER_H);
            trial_blocks += 1;
        }
        trial = add_block(trial, trial_blocks, ROW_H);
        trial_blocks += 1;
        if total > 0.0 && trial > budget {
            break;
        }
        total = trial;
        blocks = trial_blocks;
        last_group = entry.group;
    }
    total.max(ROW_H)
}

/// One more list block plus the item spacing above it.
fn add_block(total: f32, blocks: usize, height: f32) -> f32 {
    total + height + if blocks > 0 { 1.0 } else { 0.0 }
}

fn draw_list(
    ui: &mut Ui,
    entries: &[Entry],
    state: &mut State,
    grouped: bool,
    query: &str,
) -> Option<usize> {
    let t = Tokens::get(ui.ctx());
    let mut picked = None;
    let mut hovered: Option<usize> = None;
    let mut last_group = "";
    for (idx, entry) in entries.iter().enumerate() {
        if grouped && entry.group != last_group {
            if !last_group.is_empty() {
                ui.add_space(8.0);
            }
            group_header(ui, entry.group, &t);
            last_group = entry.group;
        }
        let active = idx == state.selected;
        let sense = if entry.disabled.is_none() {
            Sense::click()
        } else {
            Sense::hover()
        };
        let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), sense);
        let painter = ui.painter();
        let fill = if active {
            t.accent.gamma_multiply(0.14)
        } else if resp.hovered() && entry.disabled.is_none() {
            t.ink.gamma_multiply(0.05)
        } else {
            Color32::TRANSPARENT
        };
        if fill != Color32::TRANSPARENT {
            painter.rect_filled(rect, CornerRadius::same(8), fill);
        }
        if active && state.scroll_to {
            resp.scroll_to_me(None);
        }
        if entry.disabled.is_none() && resp.hovered() {
            hovered = Some(idx);
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            if resp.clicked() {
                picked = Some(idx);
            }
        }
        if let Some(reason) = entry.disabled {
            resp.on_hover_text(reason);
        }
        paint_row(ui, rect, entry, active, grouped, query, &t);
    }
    let pointer = ui.ctx().input(|i| i.pointer.hover_pos());
    if pointer != state.last_pointer {
        state.last_pointer = pointer;
        if let Some(idx) = hovered {
            state.selected = idx;
        }
    }
    picked
}

/// A tiny uppercase caption above one browse group.
fn group_header(ui: &mut Ui, group: &str, t: &Tokens) {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), HEADER_H), Sense::hover());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, group));
    ui.painter().text(
        pos2(rect.left() + 2.0, rect.center().y),
        Align2::LEFT_CENTER,
        group.to_uppercase(),
        theme::medium(10.5),
        t.muted.gamma_multiply(0.85),
    );
}

#[allow(clippy::too_many_arguments)]
fn paint_row(
    ui: &mut Ui,
    rect: Rect,
    entry: &Entry,
    active: bool,
    grouped: bool,
    query: &str,
    t: &Tokens,
) {
    let painter = ui.painter();
    let cy = rect.center().y;
    let icon_tint = match (entry.disabled.is_some(), active) {
        (true, _) => t.muted.gamma_multiply(0.55),
        (false, true) => t.ink,
        (false, false) => t.muted.gamma_multiply(0.85),
    };
    let icon_rect = Rect::from_min_size(pos2(rect.left() + 10.0, cy - 8.0), Vec2::splat(16.0));
    entry.icon.paint(ui, icon_rect, icon_tint);
    let text_x = icon_rect.right() + 8.0;
    let mut right_limit = rect.right() - 10.0;
    if let Some(keys) = &entry.shortcut {
        right_limit = shared::paint_keycap(ui, right_limit, cy, keys, t) - 8.0;
    }
    let hint = entry.disabled.or_else(|| (!grouped).then_some(entry.group));
    if let Some(hint) = hint {
        let galley = painter.layout_no_wrap(
            hint.to_owned(),
            FontId::proportional(t.text_small - 0.5),
            t.muted.gamma_multiply(0.8),
        );
        let x = right_limit - galley.size().x;
        painter.galley(
            pos2(x, cy - galley.size().y * 0.5),
            galley,
            t.muted.gamma_multiply(0.8),
        );
        right_limit = x - 8.0;
    }
    let base_color = if entry.disabled.is_some() {
        t.muted
    } else {
        t.ink
    };
    let mut runs = title_runs(entry.title, query);
    let avail = (right_limit - text_x).max(0.0);
    fit_runs(&mut runs, avail, ui);
    let mut x = text_x;
    for (text, hit) in &runs {
        let (font, color) = if *hit {
            (theme::medium(t.text), t.accent)
        } else {
            (FontId::proportional(t.text), base_color)
        };
        let galley = painter.layout_no_wrap(text.clone(), font, color);
        let w = galley.size().x;
        painter.galley(pos2(x, cy - galley.size().y * 0.5), galley, color);
        x += w;
    }
}

/// Title chunks split by whether each character matched the query.
fn title_runs(title: &str, query: &str) -> Vec<(String, bool)> {
    let flags = matched_flags(title, query);
    let mut runs: Vec<(String, bool)> = Vec::new();
    for (ch, hit) in title.chars().zip(flags) {
        match runs.last_mut() {
            Some((text, was)) if *was == hit => text.push(ch),
            _ => runs.push((ch.to_string(), hit)),
        }
    }
    runs
}

/// Drops trailing characters until the runs fit `avail` points.
fn fit_runs(runs: &mut Vec<(String, bool)>, avail: f32, ui: &Ui) {
    let t = Tokens::get(ui.ctx());
    let width = |runs: &Vec<(String, bool)>| {
        runs.iter()
            .map(|(text, hit)| {
                let font = if *hit {
                    theme::medium(t.text)
                } else {
                    FontId::proportional(t.text)
                };
                ui.painter()
                    .layout_no_wrap(text.clone(), font, t.ink)
                    .size()
                    .x
            })
            .sum::<f32>()
    };
    let mut guard = runs.iter().map(|(s, _)| s.chars().count()).sum::<usize>() + 1;
    while width(runs) > avail && guard > 0 {
        guard -= 1;
        match runs.last_mut() {
            Some((text, _)) => {
                text.pop();
                if text.is_empty() {
                    runs.pop();
                }
            }
            None => break,
        }
    }
}

/// Per-character subsequence match flags over `title` (case-insensitive).
fn matched_flags(title: &str, query: &str) -> Vec<bool> {
    let wanted: Vec<char> = query.chars().collect();
    let mut flags = vec![false; title.chars().count()];
    if wanted.is_empty() {
        return flags;
    }
    let mut next = 0;
    for (idx, ch) in title.chars().enumerate() {
        if next < wanted.len() && chars_eq(ch, wanted[next]) {
            flags[idx] = true;
            next += 1;
        }
    }
    flags
}

fn chars_eq(a: char, b: char) -> bool {
    a.eq_ignore_ascii_case(&b) || a.to_lowercase().eq(b.to_lowercase())
}

fn footer(ui: &mut Ui, t: &Tokens, count: usize, grouped: bool) {
    hairline(ui, t);
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 32.0), Sense::hover());
    let summary = if grouped {
        let noun = if count == 1 { "command" } else { "commands" };
        format!("{count} {noun}")
    } else {
        let noun = if count == 1 { "match" } else { "matches" };
        format!("{count} {noun}")
    };
    let painter = ui.painter();
    let cy = rect.center().y;
    painter.text(
        pos2(rect.left() + 16.0, cy),
        Align2::LEFT_CENTER,
        summary,
        FontId::proportional(t.text_small),
        t.muted,
    );
    painter.text(
        pos2(rect.right() - 16.0, cy),
        Align2::RIGHT_CENTER,
        "\u{2191}\u{2193} Navigate  \u{b7}  \u{21b5} Run  \u{b7}  Esc Close",
        FontId::proportional(t.text_small),
        t.muted.gamma_multiply(0.85),
    );
}

fn matching_entries(
    ctx: &Context,
    session: &Session,
    platform: Platform,
    query: &str,
    recent: &[String],
) -> Vec<Entry> {
    let q = query.trim().to_lowercase();
    let route = session.route();
    let mut entries = Vec::new();

    for meta in UI_COMMANDS {
        if meta.id == "ui.palette" {
            continue;
        }
        if !matches_query(&q, meta.title, meta.id, meta.menu, meta.label) {
            continue;
        }
        let disabled = match parse_ui_command(meta.id) {
            Ok(cmd) => (!route.allows(&Sent::Ui(cmd))).then_some("Unavailable on this view"),
            Err(_) => Some("Unavailable"),
        };
        let shortcut = parse_ui_command(meta.id)
            .ok()
            .and_then(|cmd| keymap::hint(ctx, platform, &Sent::Ui(cmd)))
            .or_else(|| meta.shortcut.and_then(|s| shortcut_text(platform, s)));
        entries.push(Entry {
            id: meta.id,
            title: meta.title,
            group: group_for(meta.id, meta.menu),
            icon: icon_for(meta.id, meta.menu),
            shortcut,
            disabled,
            action: Action::Ui(meta),
            score: 0,
        });
    }

    for spec in SPECS {
        if !spec.params.is_empty() && !spec.params.iter().all(|(_, k)| k.ends_with('?')) {
            continue;
        }
        if !matches_query(&q, spec.title, spec.id, spec.menu, spec.label) {
            continue;
        }
        let disabled = (spec.can_run)(session).err();
        let shortcut = spec
            .params
            .is_empty()
            .then(|| (spec.parse)(session, &Value::Object(Map::new())).ok())
            .flatten()
            .and_then(|cmd| keymap::hint(ctx, platform, &Sent::Engine(cmd)))
            .or_else(|| spec.shortcut.and_then(|s| shortcut_text(platform, s)));
        entries.push(Entry {
            id: spec.id,
            title: spec.title,
            group: group_for(spec.id, spec.menu),
            icon: icon_for(spec.id, spec.menu),
            shortcut,
            disabled,
            action: Action::Engine(spec),
            score: 0,
        });
    }

    if q.is_empty() {
        order_grouped(&mut entries, recent);
    } else {
        for entry in &mut entries {
            entry.score = fuzzy_score(&q, &entry.title.to_lowercase()).unwrap_or(1);
        }
        entries.sort_by(|a, b| {
            b.score
                .cmp(&a.score)
                .then_with(|| a.disabled.is_some().cmp(&b.disabled.is_some()))
                .then_with(|| a.title.to_lowercase().cmp(&b.title.to_lowercase()))
        });
    }
    entries
}

/// Browse order: recent picks first, then groups, enabled before disabled.
fn order_grouped(entries: &mut Vec<Entry>, recent: &[String]) {
    let mut front: Vec<Entry> = Vec::new();
    for id in recent {
        if let Some(pos) = entries.iter().position(|e| e.id == id.as_str()) {
            let mut entry = entries.remove(pos);
            entry.group = "Recent";
            front.push(entry);
        }
    }
    entries.sort_by(|a, b| {
        group_rank(a.group)
            .cmp(&group_rank(b.group))
            .then_with(|| a.disabled.is_some().cmp(&b.disabled.is_some()))
            .then_with(|| a.title.to_lowercase().cmp(&b.title.to_lowercase()))
    });
    front.append(entries);
    *entries = front;
}

fn group_rank(group: &str) -> usize {
    GROUP_ORDER.iter().position(|g| *g == group).unwrap_or(99)
}

fn matches_query(q: &str, title: &str, id: &str, menu: Option<&str>, label: &str) -> bool {
    if q.is_empty() {
        return true;
    }
    title.to_lowercase().contains(q)
        || id.to_lowercase().contains(q)
        || menu.is_some_and(|m| m.to_lowercase().contains(q))
        || label.to_lowercase().contains(q)
}

/// Subsequence score: word starts and consecutive runs score higher.
fn fuzzy_score(query: &str, text: &str) -> Option<i32> {
    let wanted: Vec<char> = query.chars().collect();
    if wanted.is_empty() {
        return Some(0);
    }
    let mut score: i32 = 0;
    let mut next = 0;
    let mut word_start = true;
    let mut consecutive = false;
    for ch in text.chars() {
        if next < wanted.len() && chars_eq(ch, wanted[next]) {
            score += 10;
            if word_start {
                score += 8;
            }
            if consecutive {
                score += 4;
            }
            next += 1;
            consecutive = true;
        } else {
            consecutive = false;
        }
        word_start = !ch.is_alphanumeric();
    }
    if next < wanted.len() {
        return None;
    }
    if text.contains(query) {
        score += 25;
    }
    let slack = (text.chars().count() as i32 - wanted.len() as i32).max(0);
    Some(score - slack / 8)
}

/// The browse group a command id belongs to.
fn group_for(id: &str, menu: Option<&str>) -> &'static str {
    match menu {
        Some("Reading") => "Reading",
        Some("View") => "View",
        Some("Study") => "Study",
        Some("Find") | Some("Page") | Some("Search") => "Navigation",
        Some("Pane") => "Pane",
        Some("Library") => "Library",
        Some("File") => "File",
        Some("AI") => "AI",
        Some("App") if id.starts_with("route.") => "Navigation",
        _ => match id.split('.').next() {
            Some("mark" | "read" | "voice") => "Reading",
            Some("word" | "dict" | "study" | "space" | "vocab") => "Study",
            Some("page" | "route") => "Navigation",
            Some("pane") => "Pane",
            Some("library" | "session" | "reader" | "opds") => "Library",
            Some("export") => "File",
            Some("ai") => "AI",
            _ => "App",
        },
    }
}

/// The leading rail icon for a command id.
fn icon_for(id: &str, menu: Option<&str>) -> Icon {
    match id {
        "ui.open-dialog" | "reader.open" => Icon::Open,
        "ui.sidebar-toggle" => Icon::Sidebar,
        "ui.sidebar-close" => Icon::SidebarClose,
        "ui.sidebar-thumbnails" => Icon::Thumbnails,
        "ui.sidebar-outline" => Icon::Outline,
        "ui.sidebar-notes" | "mark.note" => Icon::Note,
        "ui.sidebar-library" | "library.act" | "library.view" | "opds.act" => Icon::Library,
        "ui.chromeless" => Icon::Chromeless,
        "ui.fullscreen" => Icon::Fullscreen,
        "ui.find" | "page.search" => Icon::Search,
        "ui.find-next" => Icon::ChevronDown,
        "ui.find-prev" => Icon::ChevronUp,
        "ui.search" => Icon::SearchFolder,
        "ui.dictionary" => Icon::Dictionary,
        "ui.reading" | "reader.open-book" => Icon::Book,
        "ui.appearance" | "settings.appearance" => Icon::Appearance,
        "ui.view-menu" => Icon::Menu,
        "ui.settings" | "settings.open" => Icon::Settings,
        "ui.settings-close" | "pane.close" => Icon::Close,
        "ui.shortcuts" => Icon::Keyboard,
        "ui.clear-toasts" | "mark.clear" | "library.forget" | "session.remove-recent" => {
            Icon::Remove
        }
        "route.back" => Icon::ChevronLeft,
        "route.forward" | "page.turn" | "page.arrow" => Icon::ChevronRight,
        "route.show" | "pane.swap" => Icon::Swap,
        "mark.bookmark" => Icon::Bookmark,
        "mark.highlight" => Icon::Highlight,
        "mark.select" => Icon::SelectSeveral,
        "page.autoscroll" => Icon::AutoScroll,
        "page.first" => Icon::SkipBack,
        "page.last" => Icon::SkipForward,
        "page.step" => Icon::ScrollVertical,
        "page.go" => Icon::PageNumber,
        "page.copy" => Icon::Copy,
        "pane.split" => Icon::SplitRight,
        "pane.cycle" => Icon::Repeat,
        "pane.focus" => Icon::Follow,
        "pane.move" => Icon::MoveUp,
        "pane.view" => Icon::Layout,
        "pane.zoom" => Icon::ZoomIn,
        "pane.ratio" => Icon::Minus,
        "read.start" | "read.toggle" | "read.act" | "read.marker" => Icon::ReadAloud,
        "read.stop" | "word.stop" | "voice.stop-try" => Icon::Stop,
        "reader.open-mark" => Icon::BookDetails,
        "reader.place-book" => Icon::Import,
        "session.open-recent" => Icon::Clock,
        "export.write" => Icon::Download,
        "update.act" => Icon::Restore,
        "settings.ink" => Icon::Levels,
        "settings.quick-text" => Icon::Type,
        "voice.model" => Icon::VoiceModel,
        "voice.reveal" => Icon::Folder,
        "voice.try" | "voice.try-of" | "word.say" | "word.say-with" => Icon::Speak,
        "word.explain" | "word.lookup" => Icon::LookUp,
        "word.list" | "word.list-window" => Icon::List,
        _ => match id.split('.').next() {
            Some("word") => Icon::Vocabulary,
            Some("dict") => Icon::Dictionary,
            Some("study") => Icon::Study,
            Some("space") => Icon::Space,
            Some("vocab") => Icon::Levels,
            Some("ai") => Icon::Ai,
            Some("voice") => Icon::Speak,
            Some("settings") => Icon::Settings,
            Some("pane") => Icon::SplitRight,
            Some("page") => Icon::ScrollVertical,
            Some("read") => Icon::ReadAloud,
            Some("mark") => Icon::Highlight,
            Some("session") => Icon::Clock,
            Some("library" | "reader" | "opds") => Icon::Library,
            Some("route") => Icon::Swap,
            Some("export") => Icon::Download,
            _ => match menu {
                Some("Reading") => Icon::Book,
                Some("View") => Icon::Layout,
                Some("Study") => Icon::Study,
                Some("Library") => Icon::Library,
                Some("AI") => Icon::Ai,
                Some("File") => Icon::Folder,
                Some("Find") | Some("Search") => Icon::Search,
                _ => Icon::Grid,
            },
        },
    }
}

/// Formats a stored shortcut string the way Settings > Shortcuts does.
fn shortcut_text(platform: Platform, raw: &str) -> Option<String> {
    let mut modifiers = Modifiers::NONE;
    let mut key: Option<Key> = None;
    for part in raw.split('+') {
        let p = part.trim();
        if p.is_empty() {
            return None;
        }
        match p {
            "Mod" | "Command" | "Cmd" => modifiers.command = true,
            "Ctrl" | "Control" => modifiers.ctrl = true,
            "Alt" | "Option" => modifiers.alt = true,
            "Shift" => modifiers.shift = true,
            _ => {
                if key.is_some() {
                    return None;
                }
                key = key_of(p);
            }
        }
    }
    key.map(|k| keymap::text(platform, &KeyboardShortcut::new(modifiers, k)))
}

fn key_of(name: &str) -> Option<Key> {
    let named = match name {
        "Left" => "ArrowLeft",
        "Right" => "ArrowRight",
        "Up" => "ArrowUp",
        "Down" => "ArrowDown",
        "Esc" | "Escape" => "Escape",
        "Enter" | "Return" => "Enter",
        "Space" => "Space",
        other => other,
    };
    Key::from_name(named).or_else(|| {
        if named.chars().count() == 1 {
            Key::from_name(&named.to_uppercase())
        } else {
            None
        }
    })
}

fn recent_ids(ctx: &Context) -> Vec<String> {
    ctx.data(|d| d.get_temp::<Vec<String>>(Id::unique(RECENT)))
        .unwrap_or_default()
}

fn record_recent(ctx: &Context, id: &str) {
    let mut recent = recent_ids(ctx);
    recent.retain(|r| r != id);
    recent.insert(0, id.to_owned());
    recent.truncate(RECENT_MAX);
    ctx.data_mut(|d| d.insert_temp(Id::unique(RECENT), recent));
}

fn build_command(session: &Session, action: &Action) -> Option<Sent> {
    match action {
        Action::Ui(meta) => parse_ui_command(meta.id).ok().map(Sent::Ui),
        Action::Engine(spec) => (spec.parse)(session, &Value::Object(Map::new()))
            .ok()
            .map(Sent::Engine),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stored_shortcuts_format_like_the_shortcuts_sheet() {
        assert_eq!(
            shortcut_text(Platform::Mac, "Mod+D").as_deref(),
            Some("\u{2318}D")
        );
        assert_eq!(
            shortcut_text(Platform::Windows, "Mod+D").as_deref(),
            Some("Ctrl+D")
        );
        assert_eq!(
            shortcut_text(Platform::Mac, "Home").as_deref(),
            Some("Home")
        );
        assert_eq!(shortcut_text(Platform::Mac, "F6").as_deref(), Some("F6"));
    }

    #[test]
    fn raw_mod_tokens_never_reach_the_row() {
        for raw in ["Mod+K", "Mod+Shift+F", "Shift+A", "Alt+Left", "Space"] {
            let text = shortcut_text(Platform::Mac, raw);
            assert!(text.as_deref().is_none_or(|s| !s.contains("Mod+")), "{raw}");
            let text = shortcut_text(Platform::Windows, raw);
            assert!(text.as_deref().is_none_or(|s| !s.contains("Mod+")), "{raw}");
        }
        assert!(shortcut_text(Platform::Mac, "Mod+").is_none());
        assert!(shortcut_text(Platform::Mac, "BogusKeyXYZ").is_none());
    }

    #[test]
    fn word_starts_outrank_scattered_letters() {
        let near = fuzzy_score("add", "add note").expect("subsequence");
        let far = fuzzy_score("add", "read aloud").expect("subsequence");
        assert!(near > far, "{near} !> {far}");
        assert!(fuzzy_score("zz", "bookmark page").is_none());
        assert_eq!(fuzzy_score("", "anything"), Some(0));
    }

    #[test]
    fn matched_flags_mark_only_the_query_chars() {
        assert_eq!(
            matched_flags("Add Note", "note"),
            vec![false, false, false, false, true, true, true, true]
        );
        assert_eq!(matched_flags("Add Note", ""), vec![false; 8]);
    }

    #[test]
    fn matched_flags_are_char_boundary_safe() {
        let flags = matched_flags("Caf\u{e9} Note", "\u{e9}");
        assert_eq!(flags.len(), "Caf\u{e9} Note".chars().count());
        assert!(flags[3]);
        assert_eq!(title_runs("Add Note", "add").len(), 2);
    }

    #[test]
    fn icons_and_groups_follow_the_command() {
        assert_eq!(icon_for("mark.note", Some("Reading")), Icon::Note);
        assert_eq!(icon_for("page.autoscroll", None), Icon::AutoScroll);
        assert_eq!(icon_for("route.back", Some("App")), Icon::ChevronLeft);
        assert_eq!(group_for("mark.note", Some("Reading")), "Reading");
        assert_eq!(group_for("route.back", Some("App")), "Navigation");
        assert_eq!(group_for("page.search", Some("Search")), "Navigation");
    }

    #[test]
    fn list_height_snaps_to_whole_rows() {
        let entry = Entry {
            id: "mark.note",
            title: "Add Note",
            group: "Reading",
            icon: Icon::Note,
            shortcut: None,
            disabled: None,
            action: Action::Ui(&UI_COMMANDS[0]),
            score: 0,
        };
        let entries: Vec<Entry> = (0..20).map(|_| entry.clone()).collect();
        assert_eq!(list_natural_height(&entries, false), 739.0);
        assert_eq!(list_height(&entries, false, 100.0), 73.0);
        assert_eq!(list_height(&entries, true, 100.0), 94.0);
    }

    #[test]
    fn recent_picks_lead_the_browse_order() {
        let mut entries = vec![
            Entry {
                id: "mark.note",
                title: "Add Note",
                group: "Reading",
                icon: Icon::Note,
                shortcut: None,
                disabled: None,
                action: Action::Ui(&UI_COMMANDS[0]),
                score: 0,
            },
            Entry {
                id: "page.first",
                title: "First Page",
                group: "Navigation",
                icon: Icon::SkipBack,
                shortcut: None,
                disabled: None,
                action: Action::Ui(&UI_COMMANDS[0]),
                score: 0,
            },
        ];
        order_grouped(&mut entries, &["page.first".to_owned()]);
        assert_eq!(entries[0].id, "page.first");
        assert_eq!(entries[0].group, "Recent");
        assert_eq!(entries[1].id, "mark.note");
        assert_eq!(group_rank("Recent"), 0);
    }
}
