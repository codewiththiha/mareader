//! Shared Backdrop rows and compact format controls for the Appearance surfaces.

use egui::{Align, Id, Layout, Ui, vec2};
use mareader_appearance::{Appearance, Rgb};

use super::buttons::labelled;

/// The visual pattern used by each Appearance surface.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ColourStyle {
    Classic,
    DialDeck,
    Settings,
}

/// A labelled Classic colour row using the existing custom-colour popup.
pub fn colour_row(ui: &mut Ui, label: &str, value: &mut Rgb) {
    let owner = ui.scope_id();
    colour_row_owned(ui, owner, label, value);
}

/// A colour row whose popup is owned by a particular parent surface.
pub fn colour_row_owned(ui: &mut Ui, owner: Id, label: &str, value: &mut Rgb) {
    ui.horizontal(|ui| {
        ui.label(label);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            super::custom_color_button_labeled_in(ui, value, label, owner);
        });
    });
}

/// Right-rail Theme and custom-colour controls for a Dim colour row.
pub fn dim_colour_button(ui: &mut Ui, appearance: &mut Appearance) {
    let owner = ui.scope_id();
    dim_colour_button_owned(ui, owner, appearance);
}

/// The Dim controls with an explicit owner for hierarchical popup cleanup.
pub fn dim_colour_button_owned(ui: &mut Ui, owner: Id, appearance: &mut Appearance) {
    let surface = appearance.ui_tokens().surface;
    let follow = appearance.backdrop_dim_follow_theme;
    let mut custom = appearance.resolved_backdrop_dim_color();
    let before = custom;
    if super::custom_color_button_labeled_in(ui, &mut custom, "Dim colour", owner)
        && custom != before
    {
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
    let owner = ui.scope_id();
    dim_colour_row_owned(ui, owner, appearance);
}

/// A complete Dim row owned by a particular Appearance surface.
pub fn dim_colour_row_owned(ui: &mut Ui, owner: Id, appearance: &mut Appearance) {
    ui.horizontal(|ui| {
        ui.label("Dim colour");
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            dim_colour_button_owned(ui, owner, appearance);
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

const CUTOUT_W: f32 = 152.0;

/// The Cut out/Solid track for one document format.
pub fn cutout_chips(ui: &mut Ui, value: &mut bool, format: &str) {
    ui.allocate_ui_with_layout(
        vec2(CUTOUT_W, 28.0),
        Layout::left_to_right(Align::Center),
        |ui| {
            ui.set_width(CUTOUT_W);
            super::segmented::segments_of_enabled_named(
                ui,
                28.0,
                value,
                &[true, false],
                2,
                |on| (None, if on { "Cut out" } else { "Solid" }),
                |_| true,
                |on| format!("{format} {}", if on { "Cut out" } else { "Solid" }),
            );
        },
    );
}

/// A format row with a fixed right rail, shared by Classic and Dial Deck.
pub fn cutout_row(ui: &mut Ui, format: &str, value: &mut bool) {
    ui.horizontal(|ui| {
        let named = ui.label(format);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            labelled(ui, named.id, |ui| cutout_chips(ui, value, format));
        });
    });
}
