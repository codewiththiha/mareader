use super::{CHEVRON_W, Line, PAD_X, PaneTab, ROW_H, badge_rect, indent, text};
use crate::icons::Icon;
use crate::theme::{self, Tokens};
use crate::ui_command::{Commands, Sent};
use egui::{Align2, Color32, CornerRadius, FontId, Id, Key, Rect, Sense, Ui, pos2, vec2};
use mareader_engine::command::Command;
use mareader_engine::documents::Placement;
use mareader_library::Item;
use mareader_settings::LibraryClick;

pub(super) fn heading(ui: &mut Ui, title: &str, count: usize, t: &Tokens) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::hover());
    let painter = ui.painter();
    let font = theme::medium(12.0);
    let y = rect.bottom() - 9.0;
    let left = pos2(rect.left() + PAD_X + 4.0, y);
    painter.text(left, Align2::LEFT_CENTER, title, font, t.muted);
    let right = pos2(rect.right() - PAD_X - 4.0, y);
    let small = FontId::proportional(11.0);
    painter.text(
        right,
        Align2::RIGHT_CENTER,
        count.to_string(),
        small,
        t.muted,
    );
}

pub(super) fn tab_row(ui: &mut Ui, tab: &PaneTab, active: bool, t: &Tokens, out: &mut Commands) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::hover());
    let row = rect.shrink2(vec2(6.0, 1.0));
    let id = Id::unique(("library-panel-tab", tab.pane));
    let resp = ui.interact(row, id, Sense::click());
    let name = &tab.name;
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, active, name));
    let painter = ui.painter();
    if active {
        painter.rect_filled(row, CornerRadius::same(6), t.hover);
    } else if resp.hovered() {
        painter.rect_filled(row, CornerRadius::same(6), t.hover.gamma_multiply(0.6));
    }
    let close = Rect::from_center_size(pos2(row.right() - 14.0, row.center().y), vec2(20.0, 20.0));
    let room = row.width() - 46.0;
    let colour = if active { t.ink } else { t.muted };
    let font = if active {
        theme::medium(13.0)
    } else {
        FontId::proportional(13.0)
    };
    let at = pos2(row.left() + 10.0, row.center().y);
    text(ui, at, name, font, colour, room);
    let x = ui.interact(close, id.with("close"), Sense::click());
    let label = format!("Close {name}");
    x.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &label));
    if x.hovered() {
        ui.painter()
            .rect_filled(close, CornerRadius::same(5), t.pressed);
    }
    if x.hovered() || resp.hovered() || active {
        Icon::Close.paint(ui, close.shrink(5.0), t.muted);
    }
    if x.clicked() {
        out.push(Sent::Engine(Command::ClosePane(tab.pane)));
    } else if resp.clicked() {
        out.push(Sent::Engine(Command::FocusPane(tab.pane)));
    }
}

/// A shelf row and its fold: `Some(None)` toggles, `Some(Some(open))` sets.
pub(super) fn shelf_row(
    ui: &Ui,
    rect: Rect,
    line: &Line,
    dragged: Option<Item>,
    t: &Tokens,
) -> (egui::Response, Option<Option<bool>>) {
    let Line::Shelf {
        id,
        name,
        depth,
        open,
        count,
    } = line
    else {
        return (
            ui.interact(rect, Id::unique("library-panel-none"), Sense::hover()),
            None,
        );
    };
    let row = rect.shrink2(vec2(6.0, 1.0));
    let key = Id::unique(("library-panel-shelf", id));
    let resp = ui.interact(row, key, Sense::click_and_drag());
    let ink = match dragged == Some(Item::Shelf(*id)) {
        true => t.ink.gamma_multiply(0.4),
        false => t.ink,
    };
    resp.widget_info(|| {
        let mut info = egui::WidgetInfo::labeled(egui::Role::Button, true, name);
        info.selected = Some(*open);
        info
    });
    if resp.hovered() || resp.has_focus() {
        ui.painter()
            .rect_filled(row, CornerRadius::same(6), t.hover.gamma_multiply(0.6));
    }
    let mut x = row.left() + indent(*depth);
    let chevron = if *open {
        Icon::ChevronDown
    } else {
        Icon::ChevronRight
    };
    let icon = |x: f32, size: f32| {
        Rect::from_center_size(pos2(x + size / 2.0, row.center().y), vec2(size, size))
    };
    chevron.paint(ui, icon(x, 12.0), t.muted);
    x += CHEVRON_W;
    Icon::Shelf.paint(ui, icon(x, 14.0), t.muted);
    x += 20.0;
    let number = count.to_string();
    let small = FontId::proportional(11.0);
    let right = pos2(row.right() - 8.0, row.center().y);
    ui.painter()
        .text(right, Align2::RIGHT_CENTER, number, small, t.muted);
    let room = row.right() - 36.0 - x;
    text(
        ui,
        pos2(x, row.center().y),
        name,
        FontId::proportional(13.0),
        ink,
        room,
    );
    if resp.has_focus() {
        // Left and Right fold the shelf instead of moving focus away.
        let filter = egui::EventFilter {
            horizontal_arrows: true,
            ..Default::default()
        };
        ui.memory_mut(|m| m.set_focus_lock_filter(resp.id, filter));
        let keys = ui.input(|i| {
            (
                i.key_pressed(Key::ArrowRight),
                i.key_pressed(Key::ArrowLeft),
            )
        });
        match keys {
            (true, _) => return (resp, Some(Some(true))),
            (_, true) => return (resp, Some(Some(false))),
            _ => {}
        }
    }
    let toggle = resp.clicked().then_some(None);
    (resp, toggle)
}

#[derive(Clone, Copy)]
pub(super) struct BookLook {
    /// The focused pane reads it.
    pub(super) active: bool,
    /// Some pane reads it.
    pub(super) open: bool,
    pub(super) dragged: bool,
    /// The AI is organizing it.
    pub(super) held: bool,
}

pub(super) fn book_row(
    ui: &Ui,
    rect: Rect,
    line: &Line,
    look: BookLook,
    click: LibraryClick,
    t: &Tokens,
    out: &mut Commands,
) -> egui::Response {
    let Line::Book {
        id,
        title,
        format,
        depth,
        missing,
        level,
        link,
    } = line
    else {
        return ui.interact(rect, Id::unique("library-panel-none"), Sense::hover());
    };
    let row = rect.shrink2(vec2(6.0, 1.0));
    // A missing book is shown, never opened or carried.
    let sense = match missing {
        true => Sense::hover(),
        false => Sense::click_and_drag(),
    };
    let key = Id::unique(("library-panel-book", id, level, link));
    let resp = ui.interact(row, key, sense);
    resp.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::Button, !missing, look.active, title)
    });
    let fade = if *missing || look.dragged { 0.4 } else { 1.0 };
    let painter = ui.painter();
    if look.active {
        painter.rect_filled(row, CornerRadius::same(6), t.hover);
    } else if resp.hovered() || resp.has_focus() {
        painter.rect_filled(row, CornerRadius::same(6), t.hover.gamma_multiply(0.6));
    }
    let ink = |c: Color32| c.gamma_multiply(fade);
    // The format badge tells books apart; no icon repeats on every row.
    let x = row.left() + indent(*depth) + CHEVRON_W + 4.0;
    let badge = badge_rect(ui, row, format.label(), t, fade);
    let dot = look.open && !look.active;
    let mut room = badge.left() - x - if dot { 14.0 } else { 6.0 };
    // The AI is finding it a shelf: the cards' breathing dots.
    if look.held {
        let w = crate::library::view::DOTS_W;
        let at = pos2(badge.left() - w - 4.0, row.center().y);
        crate::library::view::dots(ui, at, t.accent);
        room -= w + 8.0;
    }
    let (font, colour) = match (look.active, look.open || resp.hovered()) {
        (true, _) => (theme::medium(13.0), t.ink),
        (false, true) => (FontId::proportional(13.0), t.ink),
        (false, false) => (FontId::proportional(13.0), t.muted),
    };
    let elided = text(ui, pos2(x, row.center().y), title, font, ink(colour), room);
    if dot {
        let c = pos2(badge.left() - 9.0, row.center().y);
        ui.painter()
            .circle_filled(c, 3.0, t.accent.gamma_multiply(0.7));
    }
    let tip = match missing {
        true => Some(format!("{title} — missing; relink it on the Library page")),
        false if look.held => Some(format!(
            "{title} — the AI is organizing it; it opens as usual but stays put"
        )),
        false => elided.then(|| title.clone()),
    };
    let clicked = resp.clicked();
    let resp = match tip {
        Some(tip) => resp.on_hover_text(tip),
        None => resp,
    };
    if !clicked {
        return resp;
    }
    // A key press has no pointer click; Do nothing still lets keys open.
    let keyboard = !ui.input(|i| i.pointer.any_click());
    let placement = match click {
        _ if *missing => return resp,
        LibraryClick::Replace => Placement::Into,
        LibraryClick::Split => Placement::Beside,
        LibraryClick::DragOnly if keyboard => Placement::Beside,
        LibraryClick::DragOnly => return resp,
    };
    out.push(Sent::Engine(Command::PlaceBook {
        book: *id,
        pane: None,
        placement,
    }));
    resp
}
