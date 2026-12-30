//! Shared Backdrop rows and compact format controls for the Appearance surfaces.

use egui::{Align, Id, Layout, Response, Ui, vec2};
use mareader_appearance::{Appearance, BackdropReadability, Rgb};

use super::buttons::labelled;

/// The visual pattern used by each Appearance surface.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ColourStyle {
    Classic,
    DialDeck,
    Settings,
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

/// A complete Dim row owned by a particular Appearance surface.
pub fn dim_colour_row_owned(ui: &mut Ui, owner: Id, appearance: &mut Appearance) {
    ui.horizontal(|ui| {
        ui.label("Dim colour");
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            dim_colour_button_owned(ui, owner, appearance);
        });
    });
}

/// Equal-width `1`–`8` chips for a Backdrop stroke size control.
///
/// Two rows of four keep every width visible, including a saved value above
/// four, without widening the compact Appearance popovers.
pub fn stroke_size_chips(ui: &mut Ui, value: &mut u8, style: ColourStyle) {
    let width = match style {
        ColourStyle::Classic | ColourStyle::Settings => 144.0,
        ColourStyle::DialDeck => 152.0,
    };
    ui.allocate_ui_with_layout(
        vec2(width, 56.0),
        Layout::left_to_right(Align::Center),
        |ui| {
            ui.set_width(width);
            super::segmented::segments_of(ui, 28.0, value, &[1u8, 2, 3, 4, 5, 6, 7, 8], 4, |px| {
                (
                    None,
                    match px {
                        1 => "1",
                        2 => "2",
                        3 => "3",
                        4 => "4",
                        5 => "5",
                        6 => "6",
                        7 => "7",
                        _ => "8",
                    },
                )
            });
        },
    );
}

/// Equal-width `1`–`8` chips on a common right rail.
pub fn stroke_size_row(ui: &mut Ui, value: &mut u8, style: ColourStyle) {
    ui.horizontal(|ui| {
        let named = ui.label("Stroke size");
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            labelled(ui, named.id, |ui| stroke_size_chips(ui, value, style));
        });
    });
}

/// The one dim-strength slider, with one range and rounding rule everywhere.
/// `slider_width` is supplied by the surface's layout wrapper; the percentage
/// readout and accessible label remain surface-specific.
pub fn dim_strength_slider(ui: &mut Ui, value: &mut u8, slider_width: f32) -> Response {
    ui.spacing_mut().slider_width = slider_width.max(40.0);
    let mut dim = f32::from(*value);
    let response = ui.add(
        egui::Slider::new(&mut dim, 0.0..=100.0)
            .step_by(1.0)
            .show_value(false),
    );
    *value = dim.round().clamp(0.0, 100.0) as u8;
    response
}

/// The shared readability choices; surfaces choose their columns and label.
pub fn readability_choices(
    ui: &mut Ui,
    value: &mut BackdropReadability,
    picture: bool,
    columns: usize,
) {
    super::forms::choices(
        ui,
        value,
        &BackdropReadability::ALL,
        |mode| mode.label_for(picture),
        columns,
    );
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

/// Visits every open format's cutout row in one order.
/// The callback supplies the surface's row wrapper and spacing.
pub fn cutout_rows(
    formats: crate::documents::Formats,
    appearance: &mut Appearance,
    mut row: impl FnMut(&str, &str, &mut bool),
) {
    if formats.pdf {
        row(
            "PDF",
            "Cut its pictures out with the glyphs",
            &mut appearance.cut_pdf_images,
        );
    }
    if formats.epub {
        row(
            "EPUB",
            "Cut its pictures out with the glyphs",
            &mut appearance.knock_pictures,
        );
    }
    if formats.comic {
        row(
            "Comic",
            "Cut its margins out with the art",
            &mut appearance.knock_comics,
        );
    }
}
