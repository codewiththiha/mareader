//! Inline Backdrop colour rows and their fixed-width custom colour panels.

use egui::{
    Align, Align2, Color32, CornerRadius, FontId, Id, Layout, Mesh, Rect, Sense, Stroke,
    StrokeKind, Ui, Vec2, WidgetInfo, pos2, vec2,
};
use mareader_appearance::{Appearance, Rgb};

use crate::theme::{self, Tokens};

use super::buttons::{labelled, tip};
use super::drag_gate::DragGate;

const ACTIVE: &str = "backdrop-inline-colour-active";
const DRAFT: &str = "backdrop-inline-colour-draft";
const BUTTON_W: f32 = 30.0;
const LABEL_W: f32 = 64.0;
const VALUE_W: f32 = 44.0;
const GAP: f32 = 8.0;
const CLASSIC_PANEL_W: f32 = 264.0;
const DIAL_PANEL_W: f32 = 280.0;
const SETTINGS_PANEL_W: f32 = 280.0;

/// The visual pattern used by each Appearance surface.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ColourStyle {
    Classic,
    DialDeck,
    Settings,
}

impl ColourStyle {
    fn panel_width(self) -> f32 {
        match self {
            Self::Classic => CLASSIC_PANEL_W,
            Self::DialDeck => DIAL_PANEL_W,
            Self::Settings => SETTINGS_PANEL_W,
        }
    }
}

fn active(ui: &Ui) -> Id {
    ui.data(|d| d.get_temp::<Id>(Id::unique(ACTIVE)))
        .unwrap_or(Id::NULL)
}

fn set_active(ui: &Ui, id: Id) {
    ui.data_mut(|d| d.insert_temp(Id::unique(ACTIVE), id));
}

fn toggle(ui: &Ui, id: Id) {
    let next = if active(ui) == id { Id::NULL } else { id };
    set_active(ui, next);
}

/// Whether this row owns the one inline Backdrop colour panel.
pub fn colour_picker_open(ui: &Ui, id: Id) -> bool {
    active(ui) == id
}

/// A compact swatch button. It never opens egui's detached colour popup.
pub fn colour_button(ui: &mut Ui, id: Id, label: &str, value: &Rgb) {
    let t = Tokens::get(ui.ctx());
    let open = colour_picker_open(ui, id);
    let (rect, mut response) = ui.allocate_exact_size(vec2(BUTTON_W, 24.0), Sense::click());
    let swatch = Rect::from_center_size(rect.center(), Vec2::splat(20.0));
    ui.painter().rect(
        swatch,
        CornerRadius::same(4),
        theme::color(*value),
        Stroke::new(1.0, t.line),
        StrokeKind::Inside,
    );
    if open {
        let chevron =
            Rect::from_center_size(pos2(rect.right() - 4.0, rect.center().y), Vec2::splat(8.0));
        ui.painter().add(egui::Shape::line(
            vec![
                pos2(chevron.left() + 1.0, chevron.center().y - 1.0),
                pos2(chevron.center().x, chevron.center().y + 1.0),
                pos2(chevron.right() - 1.0, chevron.center().y - 1.0),
            ],
            Stroke::new(1.0, t.muted),
        ));
    }
    let accessible = format!("{label} custom colour");
    response.widget_info(|| WidgetInfo::labeled(egui::Role::Button, true, &accessible));
    tip(&response, "Choose a custom colour", None);
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if response.clicked() {
        toggle(ui, id);
        response.mark_changed();
    }
}

/// A complete labelled colour row for Classic and Dial deck.
pub fn colour_row(ui: &mut Ui, id: Id, label: &str, value: &mut Rgb, style: ColourStyle) {
    let open = colour_picker_open(ui, id);
    ui.horizontal(|ui| {
        if ui.selectable_label(open, label).clicked() {
            toggle(ui, id);
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            colour_button(ui, id, label, value);
        });
    });
    if colour_picker_open(ui, id) {
        colour_panel(ui, id, value, style);
    }
}

/// The Theme/custom row for Dim colour, including its one-tap Theme choice.
pub fn dim_colour_row(ui: &mut Ui, id: Id, appearance: &mut Appearance, style: ColourStyle) {
    let open = colour_picker_open(ui, id);
    ui.horizontal(|ui| {
        if ui.selectable_label(open, "Dim colour").clicked() {
            toggle(ui, id);
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            dim_colour_button(ui, id, appearance);
        });
    });
    if colour_picker_open(ui, id) {
        dim_colour_panel(ui, id, appearance, style);
    }
}

/// Right-rail controls for Settings' fixed-height Dim colour row.
pub fn dim_colour_button(ui: &mut Ui, id: Id, appearance: &mut Appearance) {
    let surface = appearance.ui_tokens().surface;
    let follow = appearance.backdrop_dim_follow_theme;
    let custom = appearance.resolved_backdrop_dim_color();
    colour_button(ui, id, "Dim colour", &custom);
    if ui.selectable_label(follow, "Theme").clicked() {
        appearance.select_theme_backdrop_dim(surface);
    }
}

/// The expanded Dim panel for Settings, after its fixed-height row.
pub fn dim_colour_panel(ui: &mut Ui, id: Id, appearance: &mut Appearance, style: ColourStyle) {
    let surface = appearance.ui_tokens().surface;
    if appearance.backdrop_dim_follow_theme {
        appearance.backdrop_dim_color = surface;
    }
    let mut custom = appearance.resolved_backdrop_dim_color();
    if colour_panel(ui, id, &mut custom, style) {
        appearance.select_backdrop_dim_color(custom);
    }
}

/// The expanded custom panel for Settings, after its fixed-height row.
pub fn colour_panel_row(ui: &mut Ui, id: Id, value: &mut Rgb, style: ColourStyle) -> bool {
    if colour_picker_open(ui, id) {
        colour_panel(ui, id, value, style)
    } else {
        false
    }
}

/// Equal-width `1`–`4` chips for a Backdrop stroke size control.
pub fn stroke_size_chips(ui: &mut Ui, value: &mut u8, style: ColourStyle) {
    let width = match style {
        ColourStyle::Classic | ColourStyle::Settings => 144.0,
        ColourStyle::DialDeck => 152.0,
    };
    ui.allocate_ui_with_layout(
        vec2(width, 28.0),
        Layout::left_to_right(Align::Center),
        |ui| {
            ui.set_width(width);
            super::segmented::segments_of(ui, 28.0, value, &[1u8, 2, 3, 4], 4, |px| {
                (
                    None,
                    match px {
                        1 => "1",
                        2 => "2",
                        3 => "3",
                        _ => "4",
                    },
                )
            });
        },
    );
}

/// Equal-width `1`–`4` chips on a common right rail.
pub fn stroke_size_row(ui: &mut Ui, value: &mut u8, style: ColourStyle) {
    ui.horizontal(|ui| {
        let named = ui.label("Stroke size");
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            labelled(ui, named.id, |ui| stroke_size_chips(ui, value, style));
        });
    });
}

#[derive(Clone, Copy)]
struct Hsl {
    h: f32,
    s: f32,
    l: f32,
}

impl Hsl {
    fn from_rgb(rgb: Rgb) -> Self {
        let [r, g, b] = rgb.to_unit();
        let max = r.max(g).max(b);
        let min = r.min(g).min(b);
        let l = (max + min) * 0.5;
        let d = max - min;
        if d <= f32::EPSILON {
            return Self { h: 0.0, s: 0.0, l };
        }
        let s = (d / (1.0 - (2.0 * l - 1.0).abs()).max(f32::EPSILON)).clamp(0.0, 1.0);
        let h = if max == r {
            60.0 * ((g - b) / d).rem_euclid(6.0)
        } else if max == g {
            60.0 * ((b - r) / d + 2.0)
        } else {
            60.0 * ((r - g) / d + 4.0)
        };
        Self { h, s, l }
    }

    fn to_rgb(self) -> Rgb {
        let h = self.h.rem_euclid(360.0) / 60.0;
        let c = (1.0 - (2.0 * self.l - 1.0).abs()) * self.s;
        let x = c * (1.0 - (h % 2.0 - 1.0).abs());
        let (r, g, b) = match h as u8 {
            0 => (c, x, 0.0),
            1 => (x, c, 0.0),
            2 => (0.0, c, x),
            3 => (0.0, x, c),
            4 => (x, 0.0, c),
            _ => (c, 0.0, x),
        };
        let m = self.l - c * 0.5;
        Rgb::from_unit([r + m, g + m, b + m])
    }

    fn colour(self) -> Color32 {
        theme::color(self.to_rgb())
    }
}

#[derive(Clone, Copy)]
struct Draft {
    h: f32,
    s: f32,
    l: f32,
    source: Rgb,
}

impl Draft {
    fn from_rgb(rgb: Rgb) -> Self {
        let hsl = Hsl::from_rgb(rgb);
        Self {
            h: hsl.h,
            s: hsl.s,
            l: hsl.l,
            source: rgb,
        }
    }

    fn rgb(self) -> Rgb {
        Hsl {
            h: self.h,
            s: self.s,
            l: self.l,
        }
        .to_rgb()
    }
}

fn load_draft(ui: &Ui, id: Id, value: Rgb) -> Draft {
    let key = id.with(DRAFT);
    let mut draft = ui
        .data(|d| d.get_temp::<Draft>(key))
        .unwrap_or_else(|| Draft::from_rgb(value));
    if draft.source != value {
        draft = Draft::from_rgb(value);
    }
    draft
}

fn save_draft(ui: &Ui, id: Id, mut draft: Draft, value: Rgb) {
    draft.source = value;
    ui.data_mut(|d| d.insert_temp(id.with(DRAFT), draft));
}

/// The inline panel; true when the saved RGB value changed.
pub fn colour_panel(ui: &mut Ui, id: Id, value: &mut Rgb, style: ColourStyle) -> bool {
    if !colour_picker_open(ui, id) {
        return false;
    }
    let before = *value;
    let mut draft = load_draft(ui, id, before);
    let width = match style {
        ColourStyle::Settings => style.panel_width().min(ui.available_width()),
        ColourStyle::Classic | ColourStyle::DialDeck => style.panel_width(),
    };
    let t = Tokens::get(ui.ctx());
    let mut edited = false;
    let mut done = false;
    ui.vertical(|ui| {
        ui.set_width(width);
        ui.spacing_mut().item_spacing.y = 6.0;
        ui.horizontal(|ui| {
            let hex = draft.rgb().to_hex();
            ui.label(
                egui::RichText::new(hex)
                    .font(FontId::monospace(t.text_small))
                    .color(t.muted),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let button = ui.button("Done");
                tip(&button, "Collapse colour picker", None);
                if button.clicked() {
                    done = true;
                }
            });
        });
        edited = match style {
            ColourStyle::Classic | ColourStyle::Settings => {
                compact_panel(ui, id, &mut draft, width)
            }
            ColourStyle::DialDeck => dial_panel(ui, id, &mut draft, width),
        };
    });
    if done {
        set_active(ui, Id::NULL);
    }
    if edited {
        *value = draft.rgb();
    }
    save_draft(ui, id, draft, *value);
    *value != before
}

fn compact_panel(ui: &mut Ui, id: Id, draft: &mut Draft, width: f32) -> bool {
    let mut edited = spectrum(ui, id, draft, width);
    spectrum_readouts(ui, draft, width);
    let h = draft.h;
    let s = draft.s;
    edited |= colour_slider(
        ui,
        id.with("lightness"),
        "Lightness",
        &mut draft.l,
        width,
        |l| Hsl { h, s, l }.colour(),
        |l| format!("{:.0}%", l * 100.0),
    );
    edited
}

fn dial_panel(ui: &mut Ui, id: Id, draft: &mut Draft, width: f32) -> bool {
    let mut edited = hue_ring(ui, draft);
    hue_readout(ui, draft, width);
    let h = draft.h;
    let l = draft.l;
    edited |= colour_slider(
        ui,
        id.with("saturation"),
        "Saturation",
        &mut draft.s,
        width,
        |s| Hsl { h, s, l }.colour(),
        |s| format!("{:.0}%", s * 100.0),
    );
    let h = draft.h;
    let s = draft.s;
    edited |= colour_slider(
        ui,
        id.with("lightness"),
        "Lightness",
        &mut draft.l,
        width,
        |l| Hsl { h, s, l }.colour(),
        |l| format!("{:.0}%", l * 100.0),
    );
    edited
}

fn spectrum(ui: &mut Ui, id: Id, draft: &mut Draft, width: f32) -> bool {
    let height = 92.0;
    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    let mut response = ui.interact(rect, id, Sense::click_and_drag());
    let mut edited = false;
    if response.clicked() || response.dragged_primary() {
        if let Some(pointer) = response.interact_pointer_pos() {
            let h = ((pointer.x - rect.left()) / rect.width()).clamp(0.0, 1.0) * 360.0;
            let s = (1.0 - (pointer.y - rect.top()) / rect.height()).clamp(0.0, 1.0);
            if (h - draft.h).abs() > 0.01 || (s - draft.s).abs() > 0.001 {
                draft.h = h;
                draft.s = s;
                edited = true;
            }
        }
    }
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
    }
    response.widget_info(|| WidgetInfo::labeled(egui::Role::Button, true, "Colour spectrum"));
    let t = Tokens::get(ui.ctx());
    let cols = 32;
    let rows = 12;
    let mut mesh = Mesh::default();
    for y in 0..rows {
        for x in 0..cols {
            let x0 = x as f32 / cols as f32;
            let x1 = (x + 1) as f32 / cols as f32;
            let s0 = 1.0 - y as f32 / rows as f32;
            let s1 = 1.0 - (y + 1) as f32 / rows as f32;
            let p00 = pos2(
                rect.left() + x0 * rect.width(),
                rect.top() + (1.0 - s0) * rect.height(),
            );
            let p10 = pos2(
                rect.left() + x1 * rect.width(),
                rect.top() + (1.0 - s0) * rect.height(),
            );
            let p11 = pos2(
                rect.left() + x1 * rect.width(),
                rect.top() + (1.0 - s1) * rect.height(),
            );
            let p01 = pos2(
                rect.left() + x0 * rect.width(),
                rect.top() + (1.0 - s1) * rect.height(),
            );
            let base = mesh.vertices.len() as u32;
            let l = draft.l;
            mesh.colored_vertex(
                p00,
                Hsl {
                    h: x0 * 360.0,
                    s: s0,
                    l,
                }
                .colour(),
            );
            mesh.colored_vertex(
                p10,
                Hsl {
                    h: x1 * 360.0,
                    s: s0,
                    l,
                }
                .colour(),
            );
            mesh.colored_vertex(
                p11,
                Hsl {
                    h: x1 * 360.0,
                    s: s1,
                    l,
                }
                .colour(),
            );
            mesh.colored_vertex(
                p01,
                Hsl {
                    h: x0 * 360.0,
                    s: s1,
                    l,
                }
                .colour(),
            );
            mesh.add_triangle(base, base + 1, base + 2);
            mesh.add_triangle(base, base + 2, base + 3);
        }
    }
    ui.painter().add(mesh);
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(4),
        Stroke::new(1.0, t.line),
        StrokeKind::Outside,
    );
    let knob = pos2(
        rect.left() + draft.h / 360.0 * rect.width(),
        rect.top() + (1.0 - draft.s) * rect.height(),
    );
    ui.painter().circle(
        knob,
        5.0,
        Hsl {
            h: draft.h,
            s: draft.s,
            l: draft.l,
        }
        .colour(),
        Stroke::new(2.0, Color32::WHITE),
    );
    ui.painter()
        .circle_stroke(knob, 6.0, Stroke::new(1.0, t.line));
    if edited {
        response.mark_changed();
    }
    edited
}

fn spectrum_readouts(ui: &mut Ui, draft: &Draft, width: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(width, 20.0), Sense::hover());
    let gap = 12.0;
    let half = (rect.width() - gap) * 0.5;
    let hue = Rect::from_min_size(rect.min, vec2(half, rect.height()));
    let saturation = Rect::from_min_size(
        pos2(rect.left() + half + gap, rect.top()),
        vec2(half, rect.height()),
    );
    readout(ui, hue, "Hue", format!("{:.0}°", draft.h));
    readout(
        ui,
        saturation,
        "Saturation",
        format!("{:.0}%", draft.s * 100.0),
    );
}

fn hue_readout(ui: &mut Ui, draft: &Draft, width: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(width, 20.0), Sense::hover());
    readout(ui, rect, "Hue", format!("{:.0}°", draft.h));
}

fn readout(ui: &mut Ui, rect: Rect, label: &str, value: String) {
    let t = Tokens::get(ui.ctx());
    ui.painter().text(
        pos2(rect.left(), rect.center().y),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(t.text_small),
        t.muted,
    );
    ui.painter_at(rect).text(
        rect.right_center(),
        Align2::RIGHT_CENTER,
        value,
        FontId::monospace(t.text_small),
        t.ink,
    );
}

fn colour_slider(
    ui: &mut Ui,
    id: Id,
    label: &str,
    value: &mut f32,
    width: f32,
    colour: impl Fn(f32) -> Color32,
    shown: impl Fn(f32) -> String,
) -> bool {
    let t = Tokens::get(ui.ctx());
    let (row, _) = ui.allocate_exact_size(vec2(width, 26.0), Sense::hover());
    ui.painter().text(
        pos2(row.left(), row.center().y),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(t.text_small),
        t.muted,
    );
    let track_w = (width - LABEL_W - VALUE_W - GAP * 2.0).max(40.0);
    let track = Rect::from_min_size(
        pos2(row.left() + LABEL_W + GAP, row.center().y - 9.0),
        vec2(track_w, 18.0),
    );
    let mut response = ui.interact(track, id, Sense::click_and_drag());
    let mut edited = false;
    if response.clicked() || response.dragged_primary() {
        if let Some(pointer) = response.interact_pointer_pos() {
            let next = ((pointer.x - track.left()) / track.width()).clamp(0.0, 1.0);
            if (next - *value).abs() > 0.001 {
                *value = next;
                edited = true;
            }
        }
    }
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response.widget_info(|| WidgetInfo::slider(true, f64::from(*value), label));
    paint_gradient(ui, track, &colour, &t);
    let x = egui::lerp(track.left()..=track.right(), *value);
    let knob = pos2(x, track.center().y);
    ui.painter()
        .circle(knob, 6.0, colour(*value), Stroke::new(2.0, Color32::WHITE));
    ui.painter()
        .circle_stroke(knob, 7.0, Stroke::new(1.0, t.line));
    let value_rect = Rect::from_min_size(
        pos2(row.right() - VALUE_W, row.top()),
        vec2(VALUE_W, row.height()),
    );
    ui.painter_at(value_rect).text(
        value_rect.right_center(),
        Align2::RIGHT_CENTER,
        shown(*value),
        FontId::monospace(t.text_small),
        t.ink,
    );
    if edited {
        response.mark_changed();
    }
    edited
}

fn paint_gradient(ui: &mut Ui, rect: Rect, colour: impl Fn(f32) -> Color32, t: &Tokens) {
    const STEPS: usize = 40;
    let step = rect.width() / STEPS as f32;
    for i in 0..STEPS {
        let f = (i as f32 + 0.5) / STEPS as f32;
        let segment = Rect::from_min_size(
            pos2(rect.left() + i as f32 * step, rect.top()),
            vec2(step + 0.5, rect.height()),
        );
        ui.painter()
            .rect_filled(segment, CornerRadius::ZERO, colour(f));
    }
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(3),
        Stroke::new(1.0, t.line),
        StrokeKind::Outside,
    );
}

fn polar(center: egui::Pos2, radius: f32, degrees: f32) -> egui::Pos2 {
    let radians = (degrees - 90.0).to_radians();
    pos2(
        center.x + radius * radians.cos(),
        center.y + radius * radians.sin(),
    )
}

fn hue_ring(ui: &mut Ui, draft: &mut Draft) -> bool {
    const SIZE: f32 = 112.0;
    const SEGMENTS: usize = 72;
    let (rect, mut response) = ui.allocate_exact_size(vec2(SIZE, SIZE), Sense::click_and_drag());
    let center = rect.center();
    let outer = SIZE * 0.5 - 2.0;
    let inner = outer - 11.0;
    let mut edited = false;
    if response.clicked() || response.dragged_primary() {
        if let Some(pointer) = response.interact_pointer_pos() {
            let delta = pointer - center;
            let h = (delta.y.atan2(delta.x).to_degrees() + 90.0).rem_euclid(360.0);
            if (h - draft.h).abs() > 0.01 {
                draft.h = h;
                edited = true;
            }
        }
    }
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response.widget_info(|| WidgetInfo::labeled(egui::Role::Button, true, "Hue ring"));
    let t = Tokens::get(ui.ctx());
    let mut mesh = Mesh::default();
    for i in 0..SEGMENTS {
        let a0 = i as f32 * 360.0 / SEGMENTS as f32;
        let a1 = (i + 1) as f32 * 360.0 / SEGMENTS as f32;
        let base = mesh.vertices.len() as u32;
        let colour = Hsl {
            h: (a0 + a1) * 0.5,
            s: 0.85,
            l: 0.5,
        }
        .colour();
        mesh.colored_vertex(polar(center, inner, a0), colour);
        mesh.colored_vertex(polar(center, outer, a0), colour);
        mesh.colored_vertex(polar(center, outer, a1), colour);
        mesh.colored_vertex(polar(center, inner, a1), colour);
        mesh.add_triangle(base, base + 1, base + 2);
        mesh.add_triangle(base, base + 2, base + 3);
    }
    ui.painter().add(mesh);
    ui.painter()
        .circle_stroke(center, outer, Stroke::new(1.0, t.line));
    ui.painter()
        .circle_stroke(center, inner, Stroke::new(1.0, t.line));
    ui.painter().circle(
        center,
        inner - 2.0,
        Hsl {
            h: draft.h,
            s: draft.s,
            l: draft.l,
        }
        .colour(),
        Stroke::new(1.0, t.line),
    );
    let marker = polar(center, (inner + outer) * 0.5, draft.h);
    ui.painter().circle(
        marker,
        5.0,
        Hsl {
            h: draft.h,
            s: 0.85,
            l: 0.5,
        }
        .colour(),
        Stroke::new(2.0, Color32::WHITE),
    );
    ui.painter()
        .circle_stroke(marker, 6.0, Stroke::new(1.0, t.line));
    if edited {
        response.mark_changed();
    }
    edited
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hsl_round_trips_representative_backdrop_colours() {
        for rgb in [
            Rgb(0, 0, 0),
            Rgb(255, 255, 255),
            Rgb(12, 120, 240),
            Rgb(93, 58, 100),
            Rgb(122, 84, 32),
        ] {
            assert_eq!(Hsl::from_rgb(rgb).to_rgb(), rgb);
        }
    }

    #[test]
    fn an_achromatic_draft_retains_its_chosen_hue() {
        let mut draft = Draft::from_rgb(Rgb(0, 0, 0));
        draft.h = 210.0;
        draft.s = 1.0;
        draft.l = 0.5;
        assert_eq!(draft.rgb(), Rgb(0, 128, 255));
    }
}
