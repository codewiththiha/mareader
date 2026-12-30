//! Shared Backdrop rows and the Dial deck's colour-wheel swatch state.

use egui::{Align, Id, Layout, Rect, Sense, Stroke, StrokeKind, Ui, Vec2, WidgetInfo, pos2, vec2};
use mareader_appearance::{Appearance, Rgb};

use crate::theme::{self, Tokens};

use super::buttons::{labelled, tip};

const ACTIVE: &str = "backdrop-dial-colour-active";
const BUTTON_W: f32 = 30.0;

/// The visual pattern used by each Appearance surface.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ColourStyle {
    Classic,
    DialDeck,
    Settings,
}

fn active(ui: &Ui) -> Id {
    ui.data(|d| d.get_temp::<Id>(Id::unique(ACTIVE)))
        .unwrap_or(Id::NULL)
}

fn set_active(ui: &Ui, id: Id) {
    ui.data_mut(|d| d.insert_temp(Id::unique(ACTIVE), id));
}

/// Whether this Dial deck row owns the shared Backdrop colour wheel.
pub fn colour_picker_open(ui: &Ui, id: Id) -> bool {
    active(ui) == id
}

/// Toggle the Dial deck wheel for one Backdrop colour.
pub fn toggle_colour_picker(ui: &Ui, id: Id) {
    let next = if active(ui) == id { Id::NULL } else { id };
    set_active(ui, next);
}

/// A compact Dial deck swatch. It opens the deck's existing colour wheel.
pub fn colour_button(ui: &mut Ui, id: Id, label: &str, value: &Rgb) {
    let t = Tokens::get(ui.ctx());
    let open = colour_picker_open(ui, id);
    let (rect, mut response) = ui.allocate_exact_size(vec2(BUTTON_W, 24.0), Sense::click());
    let swatch = Rect::from_center_size(rect.center(), Vec2::splat(20.0));
    ui.painter().rect(
        swatch,
        egui::CornerRadius::same(4),
        theme::color(*value),
        Stroke::new(
            if open { 1.5 } else { 1.0 },
            if open { t.accent } else { t.line },
        ),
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
    tip(&response, "Choose a colour with the wheel", None);
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if response.clicked() {
        toggle_colour_picker(ui, id);
        response.mark_changed();
    }
}

/// A labelled Classic colour row using the existing custom-colour popup.
pub fn colour_row(ui: &mut Ui, label: &str, value: &mut Rgb) {
    ui.horizontal(|ui| {
        ui.label(label);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            super::custom_color_button_labeled(ui, value, label);
        });
    });
}

/// Right-rail Theme and custom-colour controls for a Dim colour row.
pub fn dim_colour_button(ui: &mut Ui, appearance: &mut Appearance) {
    let surface = appearance.ui_tokens().surface;
    let follow = appearance.backdrop_dim_follow_theme;
    let mut custom = appearance.resolved_backdrop_dim_color();
    let before = custom;
    if super::custom_color_button_labeled(ui, &mut custom, "Dim colour") && custom != before {
        // Opening the popup is not an explicit fixed-colour choice.
        appearance.select_backdrop_dim_color(custom);
    } else if follow {
        // Keep the saved RGB snapshot in step with the linked surface.
        appearance.backdrop_dim_color = surface;
    }
    if ui.selectable_label(follow, "Theme").clicked() {
        appearance.select_theme_backdrop_dim(surface);
    }
}

/// A complete labelled Dim colour row using the existing custom-colour popup.
pub fn dim_colour_row(ui: &mut Ui, appearance: &mut Appearance) {
    ui.horizontal(|ui| {
        ui.label("Dim colour");
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            dim_colour_button(ui, appearance);
        });
    });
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
