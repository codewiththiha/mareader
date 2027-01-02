//! The keyboard shortcut cheat sheet: a modal in the middle of the window.

use egui::{Align, Color32, Context, FontId, Id, Label, Layout, RichText, ScrollArea, Ui, vec2};

use crate::icons::Icon;
use crate::keymap::{self, Entry, Section};
use crate::modal::Dialog;
use crate::platform::Platform;
use crate::shared;
use crate::theme::Tokens;
use crate::ui_command::{Sent, UiCommand};

const OPEN: &str = "shortcut-sheet-open";
const MODAL: &str = "shortcut-sheet";
const FILTER: &str = "shortcut-sheet-filter";
/// At least this wide, the groups stand in two columns.
const TWO_UP: f32 = 560.0;
/// At least this wide, the groups stand in three.
const THREE_UP: f32 = 1080.0;
const COLUMN_GAP: f32 = 32.0;
/// Kept clear above and below the sheet.
const EDGE: f32 = 32.0;
/// The sheet's margins, header and filter, above and around the list.
const CHROME: f32 = 124.0;
/// A key cap's padding either side of its text.
const CAP_PAD: f32 = 6.0;

/// What the filter holds, and whether it still wants focus.
#[derive(Clone, Default)]
struct Typed {
    text: String,
    focus: bool,
}

pub fn is_open(ctx: &Context) -> bool {
    ctx.data(|d| d.get_temp::<bool>(Id::unique(OPEN)))
        .unwrap_or(false)
}

/// Opens the sheet, or shuts it while it is up: its key toggles.
pub fn toggle(ctx: &Context) {
    let open = !is_open(ctx);
    ctx.data_mut(|d| {
        d.insert_temp(Id::unique(OPEN), open);
        let typed = Typed {
            text: String::new(),
            focus: open,
        };
        d.insert_temp(Id::unique(FILTER), typed);
    });
}

fn close(ctx: &Context) {
    ctx.data_mut(|d| {
        d.insert_temp(Id::unique(OPEN), false);
        d.remove::<Typed>(Id::unique(FILTER));
    });
}

/// Draws the sheet over everything while it is open.
pub fn show(ctx: &Context, platform: Platform) {
    if !is_open(ctx) {
        return;
    }
    let t = Tokens::get(ctx);
    let screen = ctx.content_rect();
    let body_height = (screen.height() - 2.0 * EDGE - CHROME).max(160.0);
    let id = Id::unique(FILTER);
    let mut typed = ctx.data(|d| d.get_temp::<Typed>(id)).unwrap_or_default();
    let mut shut = false;
    let modal = Dialog::new(MODAL).margin(20).show(ctx, |ui| {
        ui.spacing_mut().item_spacing.y = 12.0;
        shut = header(ui, platform);
        let field = shared::input(&mut typed.text)
            .id(Id::unique((MODAL, "filter")))
            .icon(Icon::Search)
            .hint("Filter shortcuts")
            .label("Filter shortcuts")
            .clearable(true)
            .show(ui)
            .response;
        if std::mem::take(&mut typed.focus) {
            field.request_focus();
        }
        let sections = matching(keymap::sheet(ui.ctx(), platform), &typed.text);
        let salt = "shortcut-rows";
        let scroll = ScrollArea::vertical()
            .id_salt(salt)
            .max_height(body_height)
            .auto_shrink([false, true]);
        let scroll = shared::apply_keyboard_scroll(ui, salt, scroll, true);
        let body = scroll.show(ui, |ui| {
            if sections.is_empty() {
                let none = format!("No shortcut matches “{}”.", typed.text.trim());
                ui.label(RichText::new(none).color(t.muted));
            } else {
                columns(ui, &sections, column_count(ui.available_width()));
            }
        });
        shared::sync_keyboard_scroll(ui, salt, &body);
        shared::scroll_fades(ui, &body, t.surface);
    });
    if shut || modal.should_close() {
        close(ctx);
    } else {
        ctx.data_mut(|d| d.insert_temp(id, typed));
    }
}

/// The title, its own key as a hint, and a close button.
fn header(ui: &mut Ui, platform: Platform) -> bool {
    let t = Tokens::get(ui.ctx());
    crate::modal::header_bar(
        ui,
        Some(Icon::Keyboard),
        "Keyboard shortcuts",
        "Close keyboard shortcuts",
        |ui| {
            if let Some(keys) =
                keymap::hint(ui.ctx(), platform, &Sent::Ui(UiCommand::ShowShortcuts))
            {
                let hint = format!("{keys} opens this anywhere");
                ui.label(RichText::new(hint).size(t.text_small).color(t.muted));
            }
        },
    )
}

/// The groups holding the query; a group named by it stays whole.
fn matching(sections: Vec<Section>, query: &str) -> Vec<Section> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return sections;
    }
    let hit = |e: &Entry| {
        e.label.to_lowercase().contains(&q) || e.keys.iter().any(|k| k.to_lowercase() == q)
    };
    sections
        .into_iter()
        .filter_map(|mut s| {
            if !s.name.to_lowercase().contains(&q) {
                s.entries.retain(hit);
            }
            (!s.entries.is_empty()).then_some(s)
        })
        .collect()
}

/// How many balanced columns the room holds.
fn column_count(avail: f32) -> usize {
    if avail >= THREE_UP {
        3
    } else if avail >= TWO_UP {
        2
    } else {
        1
    }
}

/// Balanced columns of groups, kept whole and in order.
fn columns(ui: &mut Ui, sections: &[Section], cols: usize) {
    if cols <= 1 {
        for s in sections {
            section(ui, s);
        }
        return;
    }
    let mut parts: Vec<&[Section]> = Vec::new();
    let mut from = 0;
    for cut in breaks(sections, cols)
        .iter()
        .chain(std::iter::once(&sections.len()))
    {
        parts.push(&sections[from..*cut]);
        from = *cut;
    }
    ui.spacing_mut().item_spacing.x = COLUMN_GAP;
    ui.columns(cols, |coluis| {
        for (col, part) in coluis.iter_mut().zip(parts) {
            col.spacing_mut().item_spacing = vec2(8.0, 6.0);
            for s in part {
                section(col, s);
            }
        }
    });
}

/// Where to break the groups so the columns run closest in rows.
fn breaks(sections: &[Section], cols: usize) -> Vec<usize> {
    if sections.is_empty() || cols <= 1 {
        return Vec::new();
    }
    // A heading weighs about two rows.
    let mut cum = vec![0usize];
    for s in sections {
        let last = cum.last().copied().unwrap_or(0);
        cum.push(last + s.entries.len() + 2);
    }
    let total = cum.last().copied().unwrap_or(0);
    let mut cuts = Vec::new();
    let mut from = 0usize;
    for k in 1..cols {
        if from >= sections.len() {
            break;
        }
        let last = (sections.len().saturating_sub(cols - k))
            .max(from + 1)
            .min(sections.len());
        let (mut best, mut at) = (usize::MAX, from + 1);
        for (i, run) in cum.iter().enumerate().take(last + 1).skip(from + 1) {
            let gap = (*run * cols).abs_diff(total * k);
            if gap < best {
                best = gap;
                at = i;
            }
        }
        cuts.push(at);
        from = at;
    }
    cuts
}

fn section(ui: &mut Ui, s: &Section) {
    let t = Tokens::get(ui.ctx());
    let name = RichText::new(s.name.to_uppercase()).size(t.text_small - 1.0);
    ui.label(name.color(t.muted).strong());
    for e in &s.entries {
        row(ui, e);
    }
    ui.add_space(10.0);
}

/// The action on the left, wrapping if long; its keys on the right.
fn row(ui: &mut Ui, e: &Entry) {
    let t = Tokens::get(ui.ctx());
    let font = FontId::proportional(t.text_small);
    let gap = 4.0;
    let caps: f32 = e.keys.iter().map(|k| cap_width(ui, k, &font) + gap).sum();
    ui.horizontal(|ui| {
        let room = (ui.available_width() - caps - 8.0).max(60.0);
        let layout = Layout::left_to_right(Align::Center);
        ui.allocate_ui_with_layout(vec2(room, 20.0), layout, |ui| {
            ui.set_width(room);
            ui.add(Label::new(RichText::new(e.label).color(t.ink)).wrap());
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for k in e.keys.iter().rev() {
                keycap(ui, k);
            }
        });
    });
}

fn cap_width(ui: &Ui, keys: &str, font: &FontId) -> f32 {
    let galley = ui
        .painter()
        .layout_no_wrap(keys.to_owned(), font.clone(), Color32::WHITE);
    galley.size().x + 2.0 * CAP_PAD + 2.0
}

/// One shortcut as a key cap, a heavier edge along its foot.
fn keycap(ui: &mut Ui, keys: &str) {
    shared::keycap_pill(ui, keys, true);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_filter_keeps_matching_actions_and_named_groups() {
        let ctx = Context::default();
        let all = keymap::sheet(&ctx, Platform::Gnome);
        let count = |s: &[Section]| s.iter().map(|s| s.entries.len()).sum::<usize>();
        let full = count(&all);
        let panes = matching(keymap::sheet(&ctx, Platform::Gnome), "pane");
        assert!(panes.iter().all(|s| s.name == "Panes"), "only pane actions");
        let find = matching(keymap::sheet(&ctx, Platform::Gnome), "find");
        assert!(
            find.iter()
                .any(|s| s.name == "Find" && s.entries.len() == 3)
        );
        let f11 = matching(keymap::sheet(&ctx, Platform::Gnome), "f11");
        assert_eq!(count(&f11), 1, "a key finds its action");
        assert_eq!(count(&matching(all, "  ")), full);
    }

    #[test]
    fn the_columns_split_where_their_rows_run_closest() {
        let ctx = Context::default();
        let sheet = keymap::sheet(&ctx, Platform::Gnome);
        let cuts = breaks(&sheet, 2);
        let names: Vec<_> = sheet[..cuts[0]].iter().map(|s| s.name).collect();
        assert_eq!(names, ["Moving around", "View"]);
        let cuts = breaks(&sheet, 3);
        assert_eq!(cuts.len(), 2);
        assert!(cuts[0] < cuts[1] && cuts[1] < sheet.len(), "{cuts:?}");
    }
}
