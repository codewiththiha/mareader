//! Shared egui popup frames, context menus, and cascading submenus.

use egui::{Rect, Response, Sense, Ui, Vec2, pos2, vec2};

use crate::icons::Icon;
use crate::icons::anim::{self, Act};
use crate::theme::Tokens;

use super::menus::{paint_menu_row_bg, paint_menu_row_lead};

/// A popup's own frame: clicks stay in it, but Tab skips it for its rows.
pub const POPUP_SENSE: Sense = Sense::CLICK;

/// Standard context-menu inner width (`212pt` card with `6pt` frame padding).
pub const MENU_W: f32 = 200.0;
/// Grouped menu inner width (`252pt` card with `6pt` frame padding).
pub const GROUPED_MENU_W: f32 = 240.0;

pub(super) const MENU_ROW_H: f32 = 30.0;
pub(super) const MENU_PAD_X: f32 = 8.0;
pub(super) const MENU_ICON: f32 = 15.0;
pub(super) const MENU_ICON_GAP: f32 = 9.0;
pub(super) const MENU_RADIUS: u8 = 8;

/// Applies the shared menu width and tight row spacing inside a popup body.
pub fn menu_style(ui: &mut Ui, width: f32) {
    ui.set_width(width);
    ui.spacing_mut().item_spacing.y = 2.0;
    ui.spacing_mut().button_padding = vec2(MENU_PAD_X, 4.0);
}

/// The pointer, unless a modal, card or menu other than `own` lies over it.
pub fn bare_pointer(ctx: &egui::Context, own: egui::LayerId) -> Option<egui::Pos2> {
    let at = ctx.pointer_hover_pos()?;
    let on = ctx.layer_id_at(at);
    on.is_none_or(|l| l == own || crate::z_order::is_canvas(l))
        .then_some(at)
}

/// Closes a menu when Enter or Space presses one of its rows.
pub fn close_on_key(ui: &Ui) {
    let ctx = ui.ctx();
    let pressed = ui.input(|i| i.key_pressed(egui::Key::Enter) || i.key_pressed(egui::Key::Space));
    let focused = ctx.memory(|m| m.focused());
    let layer =
        focused.and_then(|id| ctx.viewport(|v| v.this_pass.widgets.get(id).map(|w| w.layer_id)));
    let submenu = focused.is_some_and(|id| {
        ctx.data(|d| d.get_temp::<bool>(id.with("submenu-trigger")))
            .unwrap_or(false)
    });
    if pressed && !submenu && layer == Some(ui.layer_id()) {
        ui.close();
    }
}

/// A right-click menu that Shift+F10 also opens, under the focused widget.
pub fn context_menu(resp: &Response, add: impl FnOnce(&mut Ui)) {
    context_menu_inner(resp, MENU_W, egui::PopupCloseBehavior::CloseOnClick, add);
}

/// A right-click menu with an explicit width.
pub fn context_menu_sized(resp: &Response, width: f32, add: impl FnOnce(&mut Ui)) {
    let close = egui::PopupCloseBehavior::CloseOnClickOutside;
    context_menu_inner(resp, width, close, add);
}

fn context_menu_inner(
    resp: &Response,
    width: f32,
    close: egui::PopupCloseBehavior,
    add: impl FnOnce(&mut Ui),
) {
    let ctx = &resp.ctx;
    let id = egui::Popup::default_response_id(resp);
    let keyed = id.with("keyed");
    let shift_f10 = egui::KeyboardShortcut::new(egui::Modifiers::SHIFT, egui::Key::F10);
    if resp.has_focus() && ctx.input_mut(|i| i.consume_shortcut(&shift_f10)) {
        egui::Popup::open_id(ctx, id);
        ctx.data_mut(|d| d.insert_temp(keyed, true));
        ctx.memory_mut(|m| m.move_focus(egui::FocusDirection::Next));
    }
    let open = egui::Popup::is_id_open(ctx, id);
    let by_key = open && ctx.data(|d| d.get_temp::<bool>(keyed)).unwrap_or(false);
    if (resp.secondary_clicked() || !open) && by_key {
        ctx.data_mut(|d| d.remove_temp::<bool>(keyed));
    }
    let popup = egui::Popup::context_menu(resp)
        .sense(POPUP_SENSE)
        .close_behavior(close);
    let popup = match by_key && !resp.secondary_clicked() {
        true => popup.anchor(resp.rect),
        false => popup,
    };
    popup.show(|ui| {
        menu_style(ui, width);
        let _act = anim::announce(ui, Act::Hover);
        add(ui);
        close_on_key(ui);
    });
}

#[derive(Clone, Copy, Default)]
struct SubMenu {
    over: Option<f64>,
    pinned: bool,
    pass: u64,
}

/// Submenu trigger painted on the shared menu grid with a right chevron.
pub fn submenu_row(
    ui: &mut Ui,
    icon: Icon,
    label: &str,
    hint: Option<&str>,
    sub_width: f32,
    add: impl FnOnce(&mut Ui),
) -> Response {
    let paint = |ui: &mut Ui, resp: &Response, active: bool| {
        let t = Tokens::get(ui.ctx());
        paint_menu_row_bg(ui, resp.rect, resp, active, &t);
        let y = resp.rect.center().y;
        let chev = Rect::from_min_size(
            pos2(resp.rect.right() - MENU_PAD_X - 14.0, y - 7.0),
            Vec2::splat(14.0),
        );
        Icon::ChevronRight.paint(ui, chev, if active { t.ink } else { t.muted });
        let mut right_limit = chev.left() - 4.0;
        if let Some(hint) = hint.filter(|s| !s.is_empty()) {
            let painter = ui.painter();
            let font = egui::FontId::proportional(11.5);
            let galley = painter.layout_no_wrap(hint.to_owned(), font, t.muted);
            let x = right_limit - galley.size().x;
            let at = pos2(x, y - galley.size().y * 0.5);
            painter.galley(at, galley, t.muted);
            right_limit = x - 6.0;
        }
        let icon_tint = if active || resp.hovered() || resp.has_focus() {
            t.ink
        } else {
            t.muted
        };
        paint_menu_row_lead(
            ui,
            resp.rect,
            Some(icon),
            label,
            right_limit,
            icon_tint,
            t.ink,
            resp,
        );
    };
    submenu_with(ui, (label, MENU_ROW_H), sub_width, add, paint)
}

pub(super) fn submenu_chosen(ctx: &egui::Context) {
    let scope_id = egui::Id::new("active-submenu-click");
    let active = ctx
        .data(|d| d.get_temp::<Option<egui::Id>>(scope_id))
        .flatten();
    if let Some(id) = active {
        ctx.data_mut(|d| d.insert_temp(id, true));
    }
}

fn submenu_side(ui: &mut Ui, sub_id: egui::Id, width: f32, add: impl FnOnce(&mut Ui)) -> bool {
    crate::z_order::register_popup(ui.ctx(), ui.layer_id());
    let click_id = sub_id.with("child-clicked");
    let scope_id = egui::Id::new("active-submenu-click");
    ui.data_mut(|d| {
        d.insert_temp(click_id, false);
        d.insert_temp(scope_id, Some(click_id));
    });
    menu_style(ui, width);
    add(ui);
    close_on_key(ui);
    ui.data_mut(|d| d.insert_temp(scope_id, None::<egui::Id>));
    ui.data(|d| d.get_temp::<bool>(click_id)).unwrap_or(false)
}

fn submenu_with(
    ui: &mut Ui,
    (label, height): (&str, f32),
    sub_width: f32,
    add: impl FnOnce(&mut Ui),
    paint: impl FnOnce(&mut Ui, &Response, bool),
) -> Response {
    const GRACE: f64 = 0.24;
    let (now, pass) = (ui.input(|i| i.time), ui.ctx().cumulative_pass_nr());
    let (_rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::click());
    ui.data_mut(|d| d.insert_temp(resp.id.with("submenu-trigger"), true));
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label));
    let sub_id = resp.id.with("submenu-popup");
    let mut state = ui
        .data_mut(|d| d.get_temp::<SubMenu>(sub_id))
        .unwrap_or_default();
    let fresh = SubMenu {
        pass,
        ..SubMenu::default()
    };
    if state.pass == 0 || state.pass + 1 < pass {
        state = fresh;
    } else {
        state.pass = pass;
    }
    if resp.contains_pointer() {
        state.over = Some(now);
    }
    let open_key = resp.has_focus()
        && ui.input(|i| {
            i.key_pressed(egui::Key::ArrowRight)
                || i.key_pressed(egui::Key::Enter)
                || i.key_pressed(egui::Key::Space)
        });
    if resp.clicked() || open_key {
        state.pinned = !state.pinned || open_key;
    }
    let open = state.pinned || state.over.is_some_and(|t0| now - t0 < GRACE);
    let shown = egui::Popup::from_response(&resp)
        .id(sub_id)
        .open(open)
        .sense(POPUP_SENSE)
        .align(egui::RectAlign::RIGHT_START)
        .gap(4.0)
        .width(sub_width)
        .show(|ui| submenu_side(ui, sub_id, sub_width, add));
    let (pos, any_pressed) = ui.input(|i| (i.pointer.interact_pos(), i.pointer.any_pressed()));
    let inside = shown.as_ref().is_some_and(|s| {
        s.response.contains_pointer() || pos.is_some_and(|p| s.response.rect.contains(p))
    });
    if inside {
        state.over = Some(now);
    }
    let chosen = shown.as_ref().is_some_and(|s| s.inner);
    let pressed_away = any_pressed && !inside && !resp.contains_pointer();
    let escape = open && ui.input(|i| i.key_pressed(egui::Key::Escape));
    if chosen || pressed_away || escape {
        state = fresh;
        if chosen {
            ui.close();
        }
    }
    if let Some(t0) = state.over {
        let left = GRACE - (now - t0);
        if !state.pinned && left > 0.0 {
            ui.ctx().request_repaint_after_secs(left as f32);
        }
    }
    ui.data_mut(|d| d.insert_temp(sub_id, state));
    paint(ui, &resp, open && shown.is_some());
    resp
}
