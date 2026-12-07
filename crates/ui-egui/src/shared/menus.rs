//! Shared egui popup menu rows, switches, captions, notes, and dividers.

use egui::{
    Color32, CornerRadius, Frame, Margin, Rect, Response, RichText, Sense, Stroke, Ui, Vec2, pos2,
    vec2,
};

use crate::icons::Icon;
use crate::icons::anim::{self, Act};
use crate::theme::Tokens;

use super::buttons::{is_shortcut_hint, paint_keycap, tip};
use super::forms::{SWITCH, paint_switch};
use super::popovers::{
    MENU_ICON, MENU_ICON_GAP, MENU_PAD_X, MENU_RADIUS, MENU_ROW_H, submenu_chosen,
};

pub(super) fn paint_menu_row_bg(ui: &Ui, rect: Rect, resp: &Response, on: bool, t: &Tokens) {
    let fill = if resp.is_pointer_button_down_on() && resp.ctx.input(|i| i.pointer.primary_down()) {
        Some(t.pressed)
    } else if resp.hovered() || resp.has_focus() {
        Some(t.hover)
    } else if on {
        Some(t.selected)
    } else {
        None
    };
    if let Some(fill) = fill {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(MENU_RADIUS), fill);
    }
    if resp.hovered() && ui.is_enabled() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if resp.clicked() {
        submenu_chosen(ui.ctx());
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn paint_menu_row_lead(
    ui: &Ui,
    rect: Rect,
    icon: Option<Icon>,
    label: &str,
    right_limit: f32,
    icon_tint: Color32,
    text_color: Color32,
    resp: &Response,
) {
    let y = rect.center().y;
    if let Some(icon) = icon {
        let _act = anim::announce(ui, Act::Hover);
        let at = Rect::from_min_size(
            pos2(rect.left() + MENU_PAD_X, y - MENU_ICON * 0.5),
            Vec2::splat(MENU_ICON),
        );
        anim::paint(ui, at, icon, icon_tint, label, resp);
    }
    let x = rect.left() + MENU_PAD_X + MENU_ICON + MENU_ICON_GAP;
    if right_limit <= x + 8.0 {
        return;
    }
    let galley = ui.painter().layout_no_wrap(
        label.to_owned(),
        egui::FontId::proportional(13.5),
        text_color,
    );
    let clip = Rect::from_min_max(pos2(x, rect.top()), pos2(right_limit, rect.bottom()));
    ui.painter().with_clip_rect(clip).galley(
        pos2(x, y - galley.size().y * 0.5),
        galley,
        text_color,
    );
}

fn menu_inks(ui: &Ui, resp: &Response, on: bool, t: &Tokens) -> (Color32, Color32) {
    if !ui.is_enabled() {
        let dim = t.muted.gamma_multiply(0.48);
        return (dim, dim);
    }
    if let Some(custom) = ui.visuals().override_text_color {
        return (custom, custom);
    }
    if on {
        return (t.accent, t.accent);
    }
    let icon = if resp.hovered() || resp.has_focus() {
        t.ink
    } else {
        t.muted
    };
    (icon, t.ink)
}

fn menu_row_shell(
    ui: &mut Ui,
    icon: Option<Icon>,
    label: &str,
    on: bool,
    selected: Option<bool>,
    custom_inks: Option<(Color32, Color32)>,
    trailing: impl FnOnce(&Ui, Rect, &Tokens) -> f32,
) -> Response {
    let t = Tokens::get(ui.ctx());
    let enabled = ui.is_enabled();
    let (rect, resp) =
        ui.allocate_exact_size(vec2(ui.available_width(), MENU_ROW_H), Sense::click());
    resp.widget_info(|| match selected {
        Some(sel) => egui::WidgetInfo::selected(egui::WidgetType::Button, enabled, sel, label),
        None => egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, label),
    });
    paint_menu_row_bg(ui, rect, &resp, on, &t);
    let right_limit = trailing(ui, rect, &t);
    let (icon_tint, text_color) = custom_inks.unwrap_or_else(|| menu_inks(ui, &resp, on, &t));
    paint_menu_row_lead(
        ui,
        rect,
        icon,
        label,
        right_limit,
        icon_tint,
        text_color,
        &resp,
    );
    resp
}

/// One menu row with an optional trailing shortcut or status.
pub fn menu_row(ui: &mut Ui, icon: Icon, label: &str, keys: Option<&str>, on: bool) -> Response {
    menu_row_shell(
        ui,
        Some(icon),
        label,
        on,
        Some(on),
        None,
        |ui, rect, t| match keys.filter(|k| !k.is_empty()) {
            Some(k) if is_shortcut_hint(k) => {
                paint_keycap(ui, rect.right() - MENU_PAD_X, rect.center().y, k, t) - 6.0
            }
            Some(k) => {
                let galley = ui.painter().layout_no_wrap(
                    k.to_owned(),
                    egui::FontId::proportional(11.5),
                    t.muted,
                );
                let x = rect.right() - MENU_PAD_X - galley.size().x;
                let y = rect.center().y - galley.size().y * 0.5;
                ui.painter().galley(pos2(x, y), galley, t.muted);
                x - 6.0
            }
            None => rect.right() - MENU_PAD_X,
        },
    )
}

/// Destructive menu row painted in the danger ink.
pub fn menu_row_danger(ui: &mut Ui, icon: Icon, label: &str) -> Response {
    let danger = Tokens::get(ui.ctx()).danger;
    ui.scope(|ui| {
        ui.visuals_mut().override_text_color = Some(danger);
        menu_row(ui, icon, label, None, false)
    })
    .inner
}

/// A menu row with a trailing accent badge.
pub fn menu_row_tag(ui: &mut Ui, icon: Icon, label: &str, tag: Option<&str>, on: bool) -> Response {
    menu_row_shell(ui, Some(icon), label, on, Some(on), None, |ui, rect, t| {
        let Some(tag) = tag.filter(|s| !s.is_empty()) else {
            return rect.right() - MENU_PAD_X;
        };
        let galley =
            ui.painter()
                .layout_no_wrap(tag.to_owned(), crate::theme::medium(10.5), t.accent);
        let size = galley.size() + vec2(12.0, 4.0);
        let pill = Rect::from_min_size(
            pos2(
                rect.right() - MENU_PAD_X - size.x,
                rect.center().y - size.y * 0.5,
            ),
            size,
        );
        ui.painter()
            .rect_filled(pill, CornerRadius::same(99), t.accent_soft);
        ui.painter()
            .galley(pill.min + vec2(6.0, 2.0), galley, t.accent);
        pill.left() - 6.0
    })
}

/// Menu row that drills into another step, ending with a right chevron.
pub fn menu_row_chevron(ui: &mut Ui, icon: Icon, label: &str, hint: Option<&str>) -> Response {
    menu_row_shell(ui, Some(icon), label, false, None, None, |ui, rect, t| {
        let y = rect.center().y;
        let chev = Rect::from_min_size(
            pos2(rect.right() - MENU_PAD_X - 14.0, y - 7.0),
            Vec2::splat(14.0),
        );
        Icon::ChevronRight.paint(ui, chev, t.muted);
        let mut right_limit = chev.left() - 4.0;
        if let Some(hint) = hint.filter(|s| !s.is_empty()) {
            let galley = ui.painter().layout_no_wrap(
                hint.to_owned(),
                egui::FontId::proportional(11.5),
                t.muted,
            );
            let x = right_limit - galley.size().x;
            ui.painter()
                .galley(pos2(x, y - galley.size().y * 0.5), galley, t.muted);
            right_limit = x - 6.0;
        }
        right_limit
    })
}

/// Choice row inside a submenu: checkmark in the leading icon slot when on.
pub fn menu_check_row(ui: &mut Ui, label: &str, checked: bool) -> Response {
    let t = Tokens::get(ui.ctx());
    menu_row_shell(
        ui,
        checked.then_some(Icon::Check),
        label,
        false,
        Some(checked),
        Some((t.accent, t.ink)),
        |_, rect, _| rect.right() - MENU_PAD_X,
    )
}

/// An uppercase muted section caption with an optional icon.
pub fn menu_section(ui: &mut Ui, icon: Option<Icon>, title: &str) {
    let t = Tokens::get(ui.ctx());
    if ui.cursor().min.y > ui.min_rect().min.y + 1.0 {
        ui.add_space(4.0);
    }
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 20.0), Sense::hover());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, true, title));
    let y = rect.center().y;
    let mut x = rect.left() + MENU_PAD_X;
    if let Some(icon) = icon {
        icon.paint(
            ui,
            Rect::from_min_size(pos2(x, y - 5.5), Vec2::splat(11.0)),
            t.muted,
        );
        x += 15.0;
    }
    ui.painter().text(
        pos2(x, y),
        egui::Align2::LEFT_CENTER,
        title.to_uppercase(),
        crate::theme::medium(10.5),
        t.muted,
    );
}

/// Subtle horizontal hairline divider inside a popup menu.
pub fn menu_rule(ui: &mut Ui) {
    let t = Tokens::get(ui.ctx());
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 7.0), Sense::hover());
    let y = rect.center().y.round() + 0.5;
    ui.painter().hline(
        rect.left() + 4.0..=rect.right() - 4.0,
        y,
        Stroke::new(1.0, t.line),
    );
}

/// A small muted line in a menu, lined up with the rows' icons.
pub fn menu_note(ui: &mut Ui, text: &str) {
    let t = Tokens::get(ui.ctx());
    let pad = ui.spacing().button_padding.x as i8;
    Frame::new()
        .inner_margin(Margin::symmetric(pad, 2))
        .show(ui, |ui| {
            ui.add(egui::Label::new(RichText::new(text).size(t.text_small).color(t.muted)).wrap());
        });
}

/// A menu row that flips a setting: icon and name, its switch at the end.
pub fn menu_switch(ui: &mut Ui, icon: Icon, label: &str, on: &mut bool) -> Response {
    menu_switch_keyed(ui, icon, label, on, None)
}

/// A switch row with an optional shortcut, kept out of its accessible name.
pub fn menu_switch_keyed(
    ui: &mut Ui,
    icon: Icon,
    label: &str,
    on: &mut bool,
    keys: Option<&str>,
) -> Response {
    let t = Tokens::get(ui.ctx());
    let enabled = ui.is_enabled();
    let size = vec2(ui.available_width(), MENU_ROW_H);
    let (rect, mut resp) = ui.allocate_exact_size(size, Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let value = *on;
    resp.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::Checkbox, enabled, value, label)
    });
    paint_menu_row_bg(ui, rect, &resp, false, &t);
    let y = rect.center().y;
    let knob = Rect::from_min_size(
        pos2(rect.right() - MENU_PAD_X - SWITCH.x, y - SWITCH.y * 0.5),
        SWITCH,
    );
    let mut right_limit = knob.left() - 6.0;
    if let Some(keys) = keys {
        let cap_left = paint_keycap(ui, knob.left() - 6.0, y, keys, &t);
        right_limit = cap_left - 6.0;
        tip(&resp, label, Some(keys));
    }
    let (icon_tint, text_color) = menu_inks(ui, &resp, false, &t);
    paint_menu_row_lead(
        ui,
        rect,
        Some(icon),
        label,
        right_limit,
        icon_tint,
        text_color,
        &resp,
    );
    paint_switch(ui, knob, &resp, value);
    resp
}
