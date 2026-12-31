//! Shared keycap pills, CEFR/status/count badges, and colour swatch dots.

use std::sync::Arc;

use egui::{
    Align2, Color32, CornerRadius, CursorIcon, FontId, Frame, Label, Margin, Rect, Response,
    RichText, Sense, Stroke, StrokeKind, Ui, Vec2, WidgetInfo, pos2, vec2,
};
use mareader_appearance::Rgb;

use crate::theme::{self, Tokens};
use crate::vocab;

use super::buttons::tip;

/// Paints a right-aligned keycap pill at `y` and returns its left edge.
pub fn paint_keycap(ui: &Ui, right: f32, y: f32, keys: &str, t: &Tokens) -> f32 {
    let painter = ui.painter();
    let font = FontId::proportional(11.0);
    let galley = painter.layout_no_wrap(keys.to_owned(), font, t.muted);
    let pad_x = 5.0;
    let pad_y = 2.0;
    let w = galley.size().x + pad_x * 2.0;
    let h = (galley.size().y + pad_y * 2.0).max(17.0);
    let rect = Rect::from_min_size(pos2(right - w, y - h * 0.5), vec2(w, h));
    let fill = t.ink.gamma_multiply(if t.dark { 0.08 } else { 0.045 });
    let border = t.line.gamma_multiply(0.9);
    painter.rect(
        rect,
        CornerRadius::same(4),
        fill,
        Stroke::new(1.0, border),
        StrokeKind::Inside,
    );
    let text_pos = pos2(rect.left() + pad_x, y - galley.size().y * 0.5);
    painter.galley(text_pos, galley, t.muted);
    rect.left()
}

/// Renders a keycap widget; `prominent` adds a raised keyboard lip.
pub fn keycap_pill(ui: &mut Ui, keys: &str, prominent: bool) {
    let t = Tokens::get(ui.ctx());
    let (fill, stroke, size, ink) = match prominent {
        true => (t.paper, Stroke::new(1.0, t.line), t.text_small, t.ink),
        false => (
            t.surface,
            Stroke::new(0.5, t.line),
            t.text_small - 0.5,
            t.muted,
        ),
    };
    let cap = Frame::new()
        .fill(fill)
        .stroke(stroke)
        .corner_radius(CornerRadius::same(5))
        .inner_margin(Margin::symmetric(6, 2))
        .show(ui, |ui| {
            let text = RichText::new(keys).size(size).color(ink);
            ui.add(Label::new(text).selectable(false).extend());
        });
    if prominent {
        let r = cap.response.rect;
        let foot = Stroke::new(1.5, t.line);
        ui.painter()
            .hline(r.x_range().shrink(3.0), r.bottom() - 0.75, foot);
    }
}

/// Centred single-line shortcut legend (`↑ ↓ choose · Esc clear`).
pub fn keycap_legend(ui: &mut Ui, all: &[(&[&str], &str)], t: &Tokens) {
    let font = FontId::proportional(t.text_small);
    let cap_font = theme::medium(t.text_small - 1.0);
    let lay = |s: &str, f: &FontId, c| ui.painter().layout_no_wrap(s.to_owned(), f.clone(), c);
    let mut pieces = Vec::new();
    let mut width = 0.0;
    for (i, (caps, what)) in all.iter().enumerate() {
        for (k, cap) in caps.iter().enumerate() {
            let g = lay(cap, &cap_font, t.ink);
            let w = (g.size().x + 10.0).max(20.0);
            let gap = match (i, k) {
                (0, 0) => 0.0,
                (_, 0) => 14.0,
                _ => 3.0,
            };
            width += gap + w;
            pieces.push((true, g, w, gap));
        }
        let g = lay(what, &font, t.muted);
        let w = g.size().x;
        width += 5.0 + w;
        pieces.push((false, g, w, 5.0));
    }
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 20.0), Sense::hover());
    let mut x = rect.center().x - width.min(rect.width()) * 0.5;
    let y = rect.center().y;
    let painter = ui.painter_at(rect);
    for (cap, g, w, gap) in pieces {
        x += gap;
        if cap {
            let r = Rect::from_min_size(pos2(x, y - 9.0), vec2(w, 18.0));
            painter.rect(
                r,
                5.0,
                t.surface,
                Stroke::new(1.0, t.line),
                StrokeKind::Inside,
            );
            let lip = Rect::from_min_max(
                pos2(r.left() + 1.0, r.bottom() - 2.0),
                r.max - vec2(1.0, 1.0),
            );
            painter.rect_filled(lip, 2.0, t.line.gamma_multiply(0.6));
            let at = pos2(r.center().x - g.size().x * 0.5, y - g.size().y * 0.5 - 0.5);
            painter.galley(at, g, t.ink);
        } else {
            painter.galley(pos2(x, y - g.size().y * 0.5), g, t.muted);
        }
        x += w;
    }
    let text: Vec<String> = all
        .iter()
        .map(|(caps, what)| format!("{} {what}", caps.join(" ")))
        .collect();
    let label = text.join(" · ");
    let r = ui.interact(rect, ui.scope_id().with("keys"), Sense::hover());
    r.widget_info(|| WidgetInfo::labeled(egui::Role::Label, true, &label));
}

/// Medium-weight rounded status or level badge (`ink` over `fill`).
pub fn pill_tag(ui: &mut Ui, text: &str, colors: (Color32, Color32), round: f32) -> Response {
    let (ink, fill) = colors;
    let font = theme::medium(12.0);
    let galley = ui.painter().layout_no_wrap(text.to_owned(), font, ink);
    let size = galley.size() + vec2(14.0, 6.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::hover());
    ui.painter().rect_filled(rect, round, fill);
    let at = rect.center() - galley.size() * 0.5;
    ui.painter().galley(at, galley, ink);
    resp
}

/// Soft accent capsule chip.
pub fn accent_chip(ui: &mut Ui, text: &str, t: &Tokens) -> Response {
    let label = RichText::new(text).size(t.text_small).color(t.accent);
    Frame::new()
        .fill(t.accent_soft)
        .corner_radius(CornerRadius::same(255))
        .inner_margin(Margin::symmetric(8, 1))
        .show(ui, |ui| ui.add(Label::new(label).selectable(false)))
        .inner
}

/// Quiet muted capsule chip.
pub fn muted_chip(ui: &mut Ui, text: &str, t: &Tokens) -> Response {
    let label = RichText::new(text).size(t.text_small).color(t.muted);
    Frame::new()
        .fill(t.ink.gamma_multiply(0.05))
        .corner_radius(CornerRadius::same(255))
        .inner_margin(Margin::symmetric(8, 1))
        .show(ui, |ui| ui.add(Label::new(label).selectable(false)))
        .inner
}

/// Right-aligned compact count pill centred vertically at `y`.
pub fn count_pill(ui: &Ui, count: usize, right: f32, y: f32) {
    let t = Tokens::get(ui.ctx());
    let painter = ui.painter();
    let small = FontId::proportional(t.text_small - 1.0);
    let galley = painter.layout_no_wrap(count.to_string(), small, t.muted);
    let size = vec2(galley.size().x + 10.0, galley.size().y + 2.0);
    let pill = Rect::from_center_size(pos2(right - size.x * 0.5, y), size);
    painter.rect_filled(pill, CornerRadius::same(255), t.line.gamma_multiply(0.7));
    painter.galley(pill.center() - galley.size() * 0.5, galley, t.muted);
}

/// Fill colour for a CEFR level chip matching the page's band palette.
pub fn cefr_chip_fill(level: &str, dark: bool) -> Color32 {
    let band = vocab::cefr_band(level).unwrap_or(3);
    let base = theme::color(vocab::level_color(band));
    if dark {
        base.lerp_to_gamma(Color32::WHITE, 0.14)
    } else {
        base
    }
}

/// Measured width of a [`cefr_chip`] for layout reservation.
pub fn cefr_chip_width(ui: &Ui, level: &str, t: &Tokens) -> f32 {
    let font = theme::medium(t.text_small * 0.92);
    ui.painter()
        .layout_no_wrap(level.to_owned(), font, t.ink)
        .size()
        .x
        + 12.0
}

/// Renders a coloured CEFR level chip with accessible label and tooltip.
pub fn cefr_chip(ui: &mut Ui, level: &str, t: &Tokens) {
    let fill = cefr_chip_fill(level, t.dark);
    let ink = theme::ink_on(fill);
    let font = theme::medium(t.text_small * 0.92);
    let galley = ui.painter().layout_no_wrap(level.to_owned(), font, ink);
    let size = vec2(galley.size().x + 12.0, (galley.size().y + 4.0).max(18.0));
    let (rect, resp) = ui.allocate_exact_size(size, Sense::hover());
    ui.painter().rect_filled(rect, CornerRadius::same(4), fill);
    let at = pos2(
        rect.center().x - galley.size().x * 0.5,
        rect.center().y - galley.size().y * 0.5,
    );
    ui.painter().galley(at, galley, ink);
    resp.widget_info(|| WidgetInfo::labeled(egui::Role::Label, true, level));
    tip(&resp, "This sense's CEFR level", None);
}

const CUSTOM_COLOR_POPUPS: &str = "custom-color-popups-open";
const CUSTOM_COLOR_STATE: &str = "custom-color-picker-state";
const COLOR_POPUP_CONTENT_W: f32 = 194.0;
const COLOR_POPUP_FIELD_H: f32 = 92.0;
const COLOR_POPUP_ALIGNS: &[egui::RectAlign] = &[
    egui::RectAlign::LEFT,
    egui::RectAlign::RIGHT_START,
    egui::RectAlign::LEFT_START,
    egui::RectAlign::BOTTOM_START,
    egui::RectAlign::TOP_START,
];

#[derive(Clone, Copy)]
struct CustomColorPopup {
    id: egui::Id,
    owner: egui::Id,
}

/// The picker keeps its own HSV and text draft while it is open. `input` is
/// the last colour supplied by the host; comparing it with both that and the
/// emitted colour avoids resetting a draft on the host's command round-trip.
#[derive(Clone)]
struct CustomColorState {
    hsva: egui::ecolor::HsvaGamma,
    hex: String,
    input: Color32,
    copied_at: Option<f64>,
}

#[derive(Clone)]
struct ColorFieldPixels {
    hue: u32,
    image: Arc<egui::ColorImage>,
}

impl CustomColorState {
    fn new(color: Color32) -> Self {
        Self {
            hsva: egui::ecolor::HsvaGamma::from(color),
            hex: color_hex(color),
            input: color,
            copied_at: None,
        }
    }
}

fn custom_color_state_key(popup_id: egui::Id) -> egui::Id {
    popup_id.with(CUSTOM_COLOR_STATE)
}

fn color_field_pixels_key(popup_id: egui::Id) -> egui::Id {
    popup_id.with("saturation-brightness-pixels")
}

fn load_custom_color_state(
    ctx: &egui::Context,
    popup_id: egui::Id,
    color: Color32,
) -> CustomColorState {
    let key = custom_color_state_key(popup_id);
    let mut state = ctx
        .data(|data| data.get_temp::<CustomColorState>(key))
        .unwrap_or_else(|| CustomColorState::new(color));
    let emitted = Color32::from(state.hsva);
    if color != state.input && color != emitted {
        state = CustomColorState::new(color);
    }
    state.input = color;
    state
}

fn store_custom_color_state(ctx: &egui::Context, popup_id: egui::Id, state: &CustomColorState) {
    ctx.data_mut(|data| {
        data.insert_temp(custom_color_state_key(popup_id), state.clone());
    });
}

fn remove_custom_color_state(ctx: &egui::Context, popup_id: egui::Id) {
    ctx.data_mut(|data| {
        data.remove::<CustomColorState>(custom_color_state_key(popup_id));
        data.remove::<ColorFieldPixels>(color_field_pixels_key(popup_id));
    });
}

fn color_hex(color: Color32) -> String {
    format!("#{:02x}{:02x}{:02x}", color.r(), color.g(), color.b())
}

/// Accepts the usual short and long hex forms. The chooser is opaque, so an
/// optional alpha suffix is accepted but does not change the backdrop RGB.
fn parse_hex_color(input: &str) -> Option<Color32> {
    let input = input.trim();
    let digits = input.strip_prefix('#').unwrap_or(input);
    if !digits.is_ascii() || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let six = match digits.len() {
        3 => {
            let mut expanded = String::with_capacity(6);
            for digit in digits.chars() {
                expanded.push(digit);
                expanded.push(digit);
            }
            expanded
        }
        6 => digits.to_owned(),
        8 => digits[..6].to_owned(),
        _ => return None,
    };
    let channel = |at| u8::from_str_radix(&six[at..at + 2], 16).ok();
    Some(Color32::from_rgb(channel(0)?, channel(2)?, channel(4)?))
}

/// A complete pasted hex value replaces the draft, rather than being truncated
/// at the field's character limit when the cursor is inside the old value.
fn take_hex_paste(ui: &Ui, hex_id: egui::Id) -> Option<String> {
    if ui.ctx().memory(|memory| memory.focused()) != Some(hex_id) {
        return None;
    }
    ui.input_mut(|input| {
        let mut pasted = None;
        input.events.retain(|event| {
            let egui::Event::Paste(text) = event else {
                return true;
            };
            if parse_hex_color(text).is_none() {
                return true;
            }
            pasted = Some(text.clone());
            false
        });
        pasted
    })
}

fn custom_color_tier(ctx: &egui::Context) -> crate::z_order::Tier {
    if crate::z_order::modal_open(ctx) {
        crate::z_order::Tier::ModalPopover
    } else {
        crate::z_order::Tier::NestedPopover
    }
}

fn custom_color_layer(ctx: &egui::Context, id: egui::Id) -> egui::LayerId {
    crate::z_order::layer(custom_color_tier(ctx), id)
}

fn custom_color_popups(ctx: &egui::Context) -> Vec<CustomColorPopup> {
    ctx.data(|data| data.get_temp::<Vec<CustomColorPopup>>(egui::Id::unique(CUSTOM_COLOR_POPUPS)))
        .unwrap_or_default()
}

fn custom_color_popup_rect_for(ctx: &egui::Context, id: egui::Id) -> Option<Rect> {
    let open = ctx.data(|data| data.get_temp::<bool>(id)).unwrap_or(false);
    if !open {
        return None;
    }
    let layer = custom_color_layer(ctx, id);
    ctx.memory(|memory| {
        if !memory.areas().is_visible(&layer) {
            return None;
        }
        memory
            .area_rect(id)
            .filter(|rect| rect.width() > 0.0 && rect.height() > 0.0)
    })
}

/// The rectangle of the topmost visible, explicitly hosted
/// custom-colour popup.
pub fn custom_color_popup_rect(ctx: &egui::Context) -> Option<Rect> {
    custom_color_popups(ctx)
        .into_iter()
        .rev()
        .find_map(|popup| custom_color_popup_rect_for(ctx, popup.id))
}

/// Whether a labelled, explicitly hosted custom-colour popup is visible.
pub fn custom_color_popup_open(ctx: &egui::Context) -> bool {
    custom_color_popup_rect(ctx).is_some()
}

/// Whether the visible chooser is showing its brief copy confirmation.
/// Kept beside the popup state so interaction tests can observe the same
/// timestamp that controls the painted checkmark.
#[doc(hidden)]
pub fn custom_color_copy_mark_visible(ctx: &egui::Context) -> bool {
    let now = ctx.input(|input| input.time);
    custom_color_popups(ctx)
        .into_iter()
        .rev()
        .filter(|popup| custom_color_popup_rect_for(ctx, popup.id).is_some())
        .find_map(|popup| {
            let state = ctx
                .data(|data| data.get_temp::<CustomColorState>(custom_color_state_key(popup.id)))?;
            Some(state.copied_at.is_some_and(|at| (now - at).max(0.0) < 1.2))
        })
        .unwrap_or(false)
}

fn close_custom_color_popup(ctx: &egui::Context, id: egui::Id) {
    crate::shared::ghost::skip(ctx, custom_color_layer(ctx, id));
    remove_custom_color_state(ctx, id);
    let key = egui::Id::unique(CUSTOM_COLOR_POPUPS);
    ctx.data_mut(|data| {
        let mut popups = data
            .get_temp::<Vec<CustomColorPopup>>(key)
            .unwrap_or_default();
        popups.retain(|popup| popup.id != id);
        data.insert_temp(key, popups);
        data.insert_temp(id, false);
    });
    egui::Popup::close_id(ctx, id);
    ctx.request_repaint();
}

/// Close the topmost custom-colour popup and consume its dismissal key.
/// `open_bool` is absent from `Popup::is_any_open`; handle Escape and
/// Enter here so parent surfaces stay inactive until it closes.
pub fn dismiss_custom_color_popup(ctx: &egui::Context) -> bool {
    let id = custom_color_popups(ctx)
        .into_iter()
        .rev()
        .find(|popup| custom_color_popup_rect_for(ctx, popup.id).is_some())
        .map(|popup| popup.id);
    let Some(id) = id else {
        return false;
    };
    let dismissed = ctx.input_mut(|input| {
        let escape = input.consume_key(egui::Modifiers::NONE, egui::Key::Escape);
        let enter = input.consume_key(egui::Modifiers::NONE, egui::Key::Enter);
        escape || enter
    });
    if !dismissed {
        return false;
    }
    close_custom_color_popup(ctx, id);
    true
}

/// Closes and forgets every custom-colour popup owned by one parent surface.
pub fn reset_custom_color_popups(ctx: &egui::Context, owner: egui::Id) {
    let ids: Vec<egui::Id> = custom_color_popups(ctx)
        .into_iter()
        .filter(|popup| popup.owner == owner)
        .map(|popup| popup.id)
        .collect();
    if ids.is_empty() {
        return;
    }
    let key = egui::Id::unique(CUSTOM_COLOR_POPUPS);
    ctx.data_mut(|data| {
        let mut popups = data
            .get_temp::<Vec<CustomColorPopup>>(key)
            .unwrap_or_default();
        popups.retain(|popup| popup.owner != owner);
        data.insert_temp(key, popups);
        for id in &ids {
            data.insert_temp(*id, false);
        }
    });
    for id in ids {
        remove_custom_color_state(ctx, id);
        crate::shared::ghost::skip(ctx, custom_color_layer(ctx, id));
        egui::Popup::close_id(ctx, id);
    }
    ctx.request_repaint();
}

fn note_custom_color_popup(ui: &Ui, popup_id: egui::Id, open: bool, owner: egui::Id) {
    let key = egui::Id::unique(CUSTOM_COLOR_POPUPS);
    let mut popups = ui
        .ctx()
        .data(|data| data.get_temp::<Vec<CustomColorPopup>>(key))
        .unwrap_or_default();
    popups.retain(|popup| popup.id != popup_id);
    if open {
        popups.push(CustomColorPopup {
            id: popup_id,
            owner,
        });
    }
    ui.ctx().data_mut(|data| {
        data.insert_temp(key, popups);
        data.insert_temp(popup_id, open);
        if !open {
            data.remove::<CustomColorState>(custom_color_state_key(popup_id));
            data.remove::<ColorFieldPixels>(color_field_pixels_key(popup_id));
        }
    });
}

/// A labelled popup with an owner for dismissal and cleanup.
pub fn custom_color_button_labeled_in(
    ui: &mut Ui,
    custom: &mut Rgb,
    label: &str,
    owner: egui::Id,
) -> bool {
    let ctx = ui.ctx().clone();
    crate::surface::with(&ctx, crate::surface::SurfaceKind::Menu, || {
        custom_color_button_labeled_in_scoped(ui, custom, label, owner)
    })
}

fn custom_color_button_labeled_in_scoped(
    ui: &mut Ui,
    custom: &mut Rgb,
    label: &str,
    owner: egui::Id,
) -> bool {
    let mut srgb = [custom.0, custom.1, custom.2];
    ui.spacing_mut().interact_size = Vec2::splat(20.0);
    let size = ui.spacing().interact_size;
    let popup_id = owner.with(ui.make_persistent_id((label, "custom-color-popup")));
    let (rect, picker) = ui.allocate_exact_size(size, Sense::click());
    let mut open = ui
        .ctx()
        .data(|data| data.get_temp::<bool>(popup_id))
        .unwrap_or(false);
    let open_before = open;
    if picker.clicked() {
        open = !open;
    }

    let input_color = Color32::from_rgb(srgb[0], srgb[1], srgb[2]);
    let mut state = if open_before && open {
        load_custom_color_state(ui.ctx(), popup_id, input_color)
    } else {
        CustomColorState::new(input_color)
    };
    let shown_color = Color32::from(state.hsva);

    if ui.is_rect_visible(rect) {
        let visuals = if open {
            &ui.visuals().widgets.open
        } else {
            ui.style().interact(&picker)
        };
        let rect = rect.expand(visuals.expansion);
        ui.painter()
            .rect_filled(rect, visuals.corner_radius, shown_color);
        ui.painter().rect_stroke(
            rect,
            visuals.corner_radius,
            (1.0, visuals.bg_fill),
            StrokeKind::Inside,
        );
    }
    picker.widget_info(|| {
        let mut info = WidgetInfo::labeled(egui::Role::ColorWell, ui.is_enabled(), label);
        info.current_text_value = Some(color_hex(shown_color));
        info
    });

    let t = Tokens::get(ui.ctx());
    let frame = Frame::new()
        .fill(t.glass)
        .stroke(Stroke::new(1.0, t.line))
        .corner_radius(12)
        .inner_margin(Margin::same(10))
        .shadow(egui::Shadow {
            offset: [0, 7],
            blur: 20,
            spread: 1,
            color: t.shadow.gamma_multiply(0.65),
        });
    crate::shared::ghost::skip(ui.ctx(), custom_color_layer(ui.ctx(), popup_id));
    let shown = egui::Popup::menu(&picker)
        .id(popup_id)
        .accessible_name(label)
        .open_bool(&mut open)
        .close_behavior(egui::PopupCloseBehavior::IgnoreClicks)
        .align(egui::RectAlign::RIGHT)
        .align_alternatives(COLOR_POPUP_ALIGNS)
        .gap(8.0)
        .width(216.0)
        .frame(frame)
        .show(|ui| {
            crate::surface::root(ui);
            ui.set_width(COLOR_POPUP_CONTENT_W);
            ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
            ui.spacing_mut().interact_size = vec2(24.0, 24.0);
            let mut changed = false;
            let mut close_requested = false;

            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let (swatch, swatch_response) =
                    ui.allocate_exact_size(vec2(26.0, 26.0), Sense::hover());
                let swatch_color = Color32::from(state.hsva);
                if ui.is_rect_visible(swatch) {
                    ui.painter().rect_filled(swatch, 7, swatch_color);
                    ui.painter().rect_stroke(
                        swatch,
                        7,
                        Stroke::new(1.0, t.line),
                        StrokeKind::Inside,
                    );
                }
                swatch_response.widget_info(|| {
                    WidgetInfo::labeled(egui::Role::ColorWell, true, "Live colour swatch")
                });

                let hex_id = popup_id.with("hex");
                if let Some(text) = take_hex_paste(ui, hex_id)
                    && let Some(color) = parse_hex_color(&text)
                {
                    state.hex = text;
                    state.hsva = egui::ecolor::HsvaGamma::from(color);
                    changed = true;
                }
                let (hex_rect, _) = ui.allocate_exact_size(vec2(132.0, 26.0), Sense::hover());
                ui.painter().rect(
                    hex_rect,
                    6,
                    theme::inset(&t),
                    Stroke::new(1.0, t.line),
                    StrokeKind::Inside,
                );
                let text_rect = Rect::from_min_size(hex_rect.min, vec2(106.0, 26.0));
                let mut field_ui = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(text_rect)
                        .layout(egui::Layout::left_to_right(egui::Align::Center)),
                );
                field_ui.spacing_mut().interact_size.y = text_rect.height();
                let hex_output = egui::TextEdit::singleline(&mut state.hex)
                    .id(hex_id)
                    .font(FontId::monospace(12.0))
                    .desired_width(text_rect.width())
                    .min_size(text_rect.size())
                    .align(Align2::LEFT_CENTER)
                    .char_limit(9)
                    .margin(Margin::symmetric(6, 0))
                    .frame(Frame::NONE)
                    .show(&mut field_ui);
                let hex_response = hex_output.response;
                super::buttons::name(&hex_response, "HEX");
                if hex_response.changed()
                    && let Some(color) = parse_hex_color(&state.hex)
                {
                    state.hsva = egui::ecolor::HsvaGamma::from(color);
                    changed = true;
                }

                let copy_rect = Rect::from_center_size(
                    pos2(hex_rect.right() - 13.0, hex_rect.center().y),
                    Vec2::splat(22.0),
                );
                let copy_response =
                    ui.interact(copy_rect, popup_id.with("copy-hex"), Sense::click());
                copy_response
                    .widget_info(|| WidgetInfo::labeled(egui::Role::Button, true, "Copy HEX"));
                super::buttons::tip(&copy_response, "Copy HEX", None);
                if copy_response.hovered() {
                    ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                    ui.painter().circle_filled(
                        copy_rect.center(),
                        10.0,
                        t.hover.gamma_multiply(0.65),
                    );
                }
                let now = ui.ctx().input(|input| input.time);
                if copy_response.clicked() {
                    let value = parse_hex_color(&state.hex).map_or_else(
                        || color_hex(Color32::from(state.hsva)),
                        |_| state.hex.clone(),
                    );
                    ui.ctx().copy_text(value.to_ascii_uppercase());
                    state.copied_at = Some(now);
                    ui.ctx().request_repaint();
                }
                let copied = state.copied_at.is_some_and(|at| (now - at).max(0.0) < 1.2);
                if let Some(at) = state.copied_at
                    && copied
                {
                    ui.ctx().request_repaint_after_secs(
                            (1.2_f64 - (now - at).max(0.0)).max(0.0) as f32,
                        );
                }
                if copied {
                    ui.painter().text(
                        copy_rect.center(),
                        Align2::CENTER_CENTER,
                        "✓",
                        FontId::proportional(14.0),
                        t.success,
                    );
                } else {
                    crate::icons::Icon::Copy.paint(
                        ui,
                        Rect::from_center_size(copy_rect.center(), Vec2::splat(12.0)),
                        t.muted,
                    );
                }

                let (close_rect, close_response) =
                    ui.allocate_exact_size(Vec2::splat(24.0), Sense::click());
                if close_response.hovered() {
                    ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                    ui.painter().circle_filled(
                        close_rect.center(),
                        11.0,
                        t.hover.gamma_multiply(0.65),
                    );
                }
                crate::icons::Icon::Close.paint(
                    ui,
                    Rect::from_center_size(close_rect.center(), Vec2::splat(12.0)),
                    t.muted,
                );
                close_response.widget_info(|| {
                    WidgetInfo::labeled(egui::Role::Button, true, "Close colour picker")
                });
                super::buttons::tip(&close_response, "Close colour picker", None);
                if close_response.clicked() {
                    close_requested = true;
                }
            });

            ui.add_space(8.0);
            if compact_saturation_field(ui, popup_id, &mut state.hsva) {
                state.hex = color_hex(Color32::from(state.hsva));
                changed = true;
            }
            ui.add_space(8.0);
            if compact_hue_slider(ui, &mut state.hsva) {
                state.hex = color_hex(Color32::from(state.hsva));
                changed = true;
            }
            ui.add_space(6.0);
            compact_hsv_readout(ui, &state.hsva, &t);
            if close_requested {
                ui.close();
            }
            changed
        });

    if let Some(inner) = shown.as_ref() {
        crate::surface::set_card_rect(ui.ctx(), popup_id, inner.response.rect);
        crate::z_order::register_nested_popup(ui.ctx(), inner.response.layer_id);
        crate::shared::ghost::skip(ui.ctx(), inner.response.layer_id);
        if open_before && !picker.clicked() && inner.response.clicked_elsewhere() {
            close_custom_color_popup(ui.ctx(), popup_id);
            open = false;
        }
    }
    if open {
        store_custom_color_state(ui.ctx(), popup_id, &state);
    }
    note_custom_color_popup(ui, popup_id, open, owner);

    let rgba = Color32::from(state.hsva).to_array();
    srgb = [rgba[0], rgba[1], rgba[2]];
    tip(&picker, "Custom", None);
    let edited = srgb != [custom.0, custom.1, custom.2];
    if edited {
        *custom = Rgb(srgb[0], srgb[1], srgb[2]);
    }
    picker.clicked() || edited
}

fn color_field_pixels(ctx: &egui::Context, popup_id: egui::Id, hue: f32) -> Arc<egui::ColorImage> {
    const TEXEL_W: usize = 256;
    const TEXEL_H: usize = 128;
    let key = color_field_pixels_key(popup_id);
    let hue_bits = hue.to_bits();
    if let Some(cached) = ctx.data(|data| data.get_temp::<ColorFieldPixels>(key))
        && cached.hue == hue_bits
    {
        return cached.image;
    }
    let mut pixels = Vec::with_capacity(TEXEL_W * TEXEL_H);
    for y in 0..TEXEL_H {
        for x in 0..TEXEL_W {
            let s = (x as f32 + 0.5) / TEXEL_W as f32;
            let v = 1.0 - (y as f32 + 0.5) / TEXEL_H as f32;
            pixels.push(Color32::from(egui::ecolor::HsvaGamma {
                h: hue,
                s,
                v,
                a: 1.0,
            }));
        }
    }
    let image = Arc::new(egui::ColorImage::new([TEXEL_W, TEXEL_H], pixels));
    ctx.data_mut(|data| {
        data.insert_temp(
            key,
            ColorFieldPixels {
                hue: hue_bits,
                image: Arc::clone(&image),
            },
        );
    });
    image
}

fn hue_track_pixels(ctx: &egui::Context) -> Arc<egui::ColorImage> {
    const HUE_TEXELS: usize = 1024;
    let key = egui::Id::unique("compact-color-hue-pixels");
    if let Some(image) = ctx.data(|data| data.get_temp::<Arc<egui::ColorImage>>(key)) {
        return image;
    }
    let pixels = (0..HUE_TEXELS * 16)
        .map(|i| {
            let x = i % HUE_TEXELS;
            Color32::from(egui::ecolor::HsvaGamma {
                h: x as f32 / (HUE_TEXELS - 1) as f32,
                s: 1.0,
                v: 1.0,
                a: 1.0,
            })
        })
        .collect();
    let image = Arc::new(egui::ColorImage::new([HUE_TEXELS, 16], pixels));
    ctx.data_mut(|data| data.insert_temp(key, Arc::clone(&image)));
    image
}

/// Paints and edits a landscape saturation/brightness field. The texture is
/// cached by popup id and hue; only the procedural image changes on hue.
fn compact_saturation_field(
    ui: &mut Ui,
    popup_id: egui::Id,
    hsva: &mut egui::ecolor::HsvaGamma,
) -> bool {
    let t = Tokens::get(ui.ctx());
    let width = ui.available_width().min(COLOR_POPUP_CONTENT_W);
    let (rect, response) =
        ui.allocate_exact_size(vec2(width, COLOR_POPUP_FIELD_H), Sense::click_and_drag());
    // Build the gradient once per popup and hue.
    let image = color_field_pixels(ui.ctx(), popup_id, hsva.h);
    let texture = ui.ctx().load_texture_cached(
        format!("custom-color-field-{popup_id:?}"),
        popup_id.with("saturation-brightness-texture"),
        image,
        egui::TextureOptions::LINEAR,
    );
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
        painter.add(
            egui::epaint::RectShape::filled(rect, 8, Color32::WHITE).with_texture(texture.id(), uv),
        );
        painter.rect_stroke(rect, 8, Stroke::new(1.0, t.line), StrokeKind::Inside);
        let at = pos2(
            egui::emath::lerp(rect.left()..=rect.right(), hsva.s),
            egui::emath::lerp(rect.bottom()..=rect.top(), hsva.v),
        );
        let live = Color32::from(*hsva);
        painter.circle_filled(at + vec2(0.0, 1.0), 8.0, Color32::from_black_alpha(55));
        painter.circle_filled(at, 6.5, live);
        painter.circle_stroke(at, 6.5, Stroke::new(1.5, Color32::WHITE));
        painter.circle_stroke(at, 8.0, Stroke::new(1.0, Color32::from_black_alpha(100)));
    }
    let mut changed = false;
    if (response.clicked() || response.dragged())
        && let Some(at) = response.interact_pointer_pos()
    {
        let s: f32 = ((at.x - rect.left()) / rect.width()).clamp(0.0, 1.0);
        let v: f32 = (1.0 - (at.y - rect.top()) / rect.height()).clamp(0.0, 1.0);
        if hsva.s != s || hsva.v != v {
            hsva.s = s;
            hsva.v = v;
            changed = true;
        }
    }
    response
        .widget_info(|| WidgetInfo::labeled(egui::Role::Slider, true, "Saturation and brightness"));
    changed
}

/// A slim rainbow hue track with a fixed hit area
/// and an accessible slider name.
fn compact_hue_slider(ui: &mut Ui, hsva: &mut egui::ecolor::HsvaGamma) -> bool {
    let t = Tokens::get(ui.ctx());
    let width = ui.available_width().min(COLOR_POPUP_CONTENT_W);
    let (rect, response) = ui.allocate_exact_size(vec2(width, 18.0), Sense::click_and_drag());
    let track = Rect::from_center_size(rect.center(), vec2(width, 11.0));
    if ui.is_rect_visible(rect) {
        let image = hue_track_pixels(ui.ctx());
        let texture = ui.ctx().load_texture_cached(
            "custom-color-hue",
            egui::Id::unique("compact-color-hue-texture"),
            image,
            egui::TextureOptions::LINEAR,
        );
        let painter = ui.painter();
        painter.add(
            egui::epaint::RectShape::filled(track, 6, Color32::WHITE).with_texture(
                texture.id(),
                Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
            ),
        );
        let at = pos2(
            egui::emath::lerp(track.left()..=track.right(), hsva.h),
            track.center().y,
        );
        let live_hue = Color32::from(egui::ecolor::HsvaGamma {
            h: hsva.h,
            s: 1.0,
            v: 1.0,
            a: 1.0,
        });
        painter.circle_filled(at + vec2(0.0, 1.0), 8.0, Color32::from_black_alpha(45));
        painter.circle_filled(at, 7.0, Color32::WHITE);
        painter.circle_filled(at, 5.5, live_hue);
        painter.circle_stroke(at, 7.0, Stroke::new(1.0, t.line));
    }
    let mut changed = false;
    if (response.clicked() || response.dragged())
        && let Some(at) = response.interact_pointer_pos()
    {
        let h: f32 = ((at.x - track.left()) / track.width()).clamp(0.0, 1.0);
        if hsva.h != h {
            hsva.h = h;
            changed = true;
        }
    }
    response.widget_info(|| WidgetInfo::labeled(egui::Role::Slider, true, "Hue"));
    changed
}

/// Fixed-width monospace values keep the readout from jittering while dragging.
fn hsv_readout(hsva: &egui::ecolor::HsvaGamma) -> String {
    format!(
        "H {:.0}° · S {:.0}% · B {:.0}%",
        hsva.h * 360.0,
        hsva.s * 100.0,
        hsva.v * 100.0
    )
}

fn compact_hsv_readout(ui: &mut Ui, hsva: &egui::ecolor::HsvaGamma, t: &Tokens) {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 18.0), Sense::hover());
    let text = hsv_readout(hsva);
    ui.painter().text(
        rect.left_center(),
        Align2::LEFT_CENTER,
        text,
        FontId::monospace(11.0),
        t.muted,
    );
    response.widget_info(|| WidgetInfo::labeled(egui::Role::Label, true, "HSV readout"));
}

/// A fixed-width, tabular percentage readout.
pub fn percent_readout(ui: &mut Ui, value: f64) {
    let t = Tokens::get(ui.ctx());
    let (rect, _) = ui.allocate_exact_size(vec2(44.0, 20.0), Sense::hover());
    ui.painter().text(
        rect.right_center(),
        Align2::RIGHT_CENTER,
        format!("{value:.0}%"),
        FontId::monospace(t.text),
        t.ink,
    );
}

/// Circular `22pt` swatch dot with active ring, disabled slash, and tooltip.
pub fn swatch_dot(
    ui: &mut Ui,
    fill: Color32,
    selected: bool,
    enabled: bool,
    label: &str,
    tip_text: &str,
) -> bool {
    let t = Tokens::get(ui.ctx());
    let (rect, r) = ui.allocate_exact_size(Vec2::splat(22.0), Sense::click());
    if enabled && r.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let painter = ui.painter();
    let shown_fill = if enabled {
        fill
    } else {
        fill.gamma_multiply(0.3)
    };
    painter.circle_filled(rect.center(), 9.0, shown_fill);
    let outline = if theme::ink_on(shown_fill) == Color32::WHITE {
        let toward = if t.dark {
            Color32::WHITE
        } else {
            Color32::BLACK
        };
        t.line.lerp_to_gamma(toward, 0.18)
    } else {
        t.line
    };
    painter.circle_stroke(rect.center(), 9.0, Stroke::new(1.0, outline));
    if selected {
        painter.circle_stroke(rect.center(), 10.5, Stroke::new(1.5, t.ink));
    }
    if !enabled {
        let d = vec2(5.0, -5.0);
        let slash = [rect.center() - d, rect.center() + d];
        painter.line_segment(slash, Stroke::new(1.5, t.muted));
    }
    r.widget_info(|| WidgetInfo::selected(egui::Role::Button, enabled, selected, label));
    tip(&r, tip_text, None);
    enabled && r.clicked()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[test]
    fn hsv_readout_labels_brightness_as_a_percentage() {
        let hsva = egui::ecolor::HsvaGamma {
            h: 0.5,
            s: 0.25,
            v: 0.75,
            a: 1.0,
        };
        assert_eq!(hsv_readout(&hsva), "H 180° · S 25% · B 75%");
    }

    #[test]
    fn colour_source_pixels_are_cached_by_popup_and_hue() {
        let ctx = egui::Context::default();
        let first = color_field_pixels(&ctx, egui::Id::unique("first"), 0.25);
        let same = color_field_pixels(&ctx, egui::Id::unique("first"), 0.25);
        assert!(Arc::ptr_eq(&first, &same));
        assert_eq!(first.resolution(), [256, 128]);

        let other_hue = color_field_pixels(&ctx, egui::Id::unique("first"), 0.5);
        assert!(!Arc::ptr_eq(&first, &other_hue));
        let other_popup = color_field_pixels(&ctx, egui::Id::unique("second"), 0.25);
        assert!(!Arc::ptr_eq(&first, &other_popup));

        let track = hue_track_pixels(&ctx);
        assert!(Arc::ptr_eq(&track, &hue_track_pixels(&ctx)));
        assert_eq!(track.resolution(), [1024, 16]);
        remove_custom_color_state(&ctx, egui::Id::unique("first"));
        let after_close = color_field_pixels(&ctx, egui::Id::unique("first"), 0.25);
        assert!(!Arc::ptr_eq(&first, &after_close));
    }
}
