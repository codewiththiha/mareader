//! Shared keycap pills, CEFR/status/count badges, and colour swatch dots.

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

/// The laid-out rectangle of a visible, explicitly hosted custom-colour popup.
pub fn custom_color_popup_rect(ctx: &egui::Context) -> Option<Rect> {
    let ids =
        ctx.data(|data| data.get_temp::<Vec<egui::Id>>(egui::Id::unique(CUSTOM_COLOR_POPUPS)));
    ids.unwrap_or_default().into_iter().find_map(|id| {
        let open = ctx.data(|data| data.get_temp::<bool>(id)).unwrap_or(false);
        if !open {
            return None;
        }
        let tier = if crate::z_order::modal_open(ctx) {
            crate::z_order::Tier::ModalPopover
        } else {
            crate::z_order::Tier::Popover
        };
        let layer = crate::z_order::layer(tier, id);
        ctx.memory(|memory| {
            if !memory.areas().is_visible(&layer) {
                return None;
            }
            memory
                .area_rect(id)
                .filter(|rect| rect.width() > 0.0 && rect.height() > 0.0)
        })
    })
}

/// Whether a labelled, explicitly hosted custom-colour popup is visible.
pub fn custom_color_popup_open(ctx: &egui::Context) -> bool {
    custom_color_popup_rect(ctx).is_some()
}

fn note_custom_color_popup(ui: &Ui, popup_id: egui::Id, open: bool) {
    let key = egui::Id::unique(CUSTOM_COLOR_POPUPS);
    let mut ids = ui
        .ctx()
        .data(|data| data.get_temp::<Vec<egui::Id>>(key))
        .unwrap_or_default();
    ids.retain(|id| *id != popup_id);
    if open {
        ids.push(popup_id);
    }
    ui.ctx().data_mut(|data| {
        data.insert_temp(key, ids);
        data.insert_temp(popup_id, open);
    });
}

/// Custom `20pt` sRGB colour-picker button; true when clicked or edited.
pub fn custom_color_button(ui: &mut Ui, custom: &mut Rgb) -> bool {
    let mut srgb = [custom.0, custom.1, custom.2];
    ui.spacing_mut().interact_size = Vec2::splat(20.0);
    let picker = egui::color_picker::color_edit_button_srgb(ui, &mut srgb);
    tip(&picker, "Custom", None);
    let edited = srgb != [custom.0, custom.1, custom.2];
    if edited {
        *custom = Rgb(srgb[0], srgb[1], srgb[2]);
    }
    picker.clicked() || edited
}

/// The same detached popup with a surface-specific name and explicit open state.
///
/// egui's memory-managed popups replace one another. Backdrop rows can sit inside
/// the Classic Appearance flyout, so this variant keeps its own boolean state and
/// lets the flyout and colour popup remain visible together.
pub fn custom_color_button_labeled(ui: &mut Ui, custom: &mut Rgb, label: &str) -> bool {
    let mut srgb = [custom.0, custom.1, custom.2];
    ui.spacing_mut().interact_size = Vec2::splat(20.0);
    let size = ui.spacing().interact_size;
    let popup_id = ui.make_persistent_id((label, "custom-color-popup"));
    let (rect, mut picker) = ui.allocate_exact_size(size, Sense::click());
    let mut open = ui
        .ctx()
        .data(|data| data.get_temp::<bool>(popup_id))
        .unwrap_or(false);
    if picker.clicked() {
        open = !open;
    }

    if ui.is_rect_visible(rect) {
        let visuals = if open {
            &ui.visuals().widgets.open
        } else {
            ui.style().interact(&picker)
        };
        let rect = rect.expand(visuals.expansion);
        ui.painter().rect_filled(
            rect,
            visuals.corner_radius,
            Color32::from_rgb(srgb[0], srgb[1], srgb[2]),
        );
        ui.painter().rect_stroke(
            rect,
            visuals.corner_radius,
            (1.0, visuals.bg_fill),
            StrokeKind::Inside,
        );
    }
    let value = format!("#{:02x}{:02x}{:02x}ff", srgb[0], srgb[1], srgb[2]);
    picker.widget_info(|| {
        let mut info = WidgetInfo::labeled(egui::Role::ColorWell, ui.is_enabled(), label);
        info.current_text_value = Some(value.clone());
        info
    });

    let mut hsva = egui::ecolor::Hsva::from(Color32::from_rgb(srgb[0], srgb[1], srgb[2]));
    let shown = egui::Popup::menu(&picker)
        .id(popup_id)
        .accessible_name(label)
        .open_bool(&mut open)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            ui.spacing_mut().slider_width = 275.0;
            if egui::color_picker::color_picker_hsva_2d(
                ui,
                &mut hsva,
                egui::color_picker::Alpha::Opaque,
            ) {
                picker.mark_changed();
            }
        });
    if let Some(inner) = shown {
        crate::z_order::register_popup(ui.ctx(), inner.response.layer_id);
    }
    note_custom_color_popup(ui, popup_id, open);

    let rgba = Color32::from(hsva).to_array();
    srgb = [rgba[0], rgba[1], rgba[2]];
    tip(&picker, "Custom", None);
    let edited = srgb != [custom.0, custom.1, custom.2];
    if edited {
        *custom = Rgb(srgb[0], srgb[1], srgb[2]);
    }
    picker.clicked() || edited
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
