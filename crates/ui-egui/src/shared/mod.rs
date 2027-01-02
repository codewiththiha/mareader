//! Shared egui controls, menus, popovers, feedback badges, and surface helpers.

pub mod backdrop;
pub mod backdrop_controls;
pub mod buttons;
pub mod cascade;
pub mod checkbox;
pub mod choreo;
pub mod chrome;
pub mod control;
pub mod crossfade;
pub mod drag_gate;
pub mod drag_grid;
pub mod dropdown;
pub mod engine;
pub mod feedback;
pub mod floating_label;
pub mod fold;
pub mod forms;
pub mod ghost;
pub mod growing_input;
pub mod help_dot;
pub mod hover_guard;
pub mod input_field;
pub mod lift;
pub mod loading_mark;
pub mod menus;
pub mod motion;
pub mod pickers;
pub mod picture_scope;
pub mod popovers;
pub mod popup;
pub mod popup_tuning;
pub mod scroll;
pub mod segmented;
pub mod selection;
pub mod side_list;
pub mod tab_bar;
pub mod text;
pub mod wash;

pub use crate::{icons, modal, resize, theme};

pub use backdrop_controls::{
    ColourStyle, colour_row_owned, cutout_chips, cutout_row, cutout_rows, dim_colour_button_owned,
    dim_colour_row_owned, dim_strength_slider, readability_choices, stroke_size_chips,
    stroke_size_row,
};
pub use buttons::{
    icon_button, icon_button_enabled, icon_button_keyed, icon_button_on_press, icon_button_tagged,
    labelled, name, primary_button, small_icon_button, tip,
};
pub use checkbox::{CHECKBOX_INDENT, checkbox, checkbox_labeled};
pub use chrome::{CaptionStyle, captions, panel_empty, vrule};
pub use feedback::{
    accent_chip, cefr_chip, cefr_chip_fill, cefr_chip_width, count_pill,
    custom_color_button_labeled_in, dismiss_custom_color_popup, keycap_legend, keycap_pill,
    muted_chip, paint_keycap, percent_readout, pill_tag, reset_custom_color_popups, swatch_dot,
};
pub(crate) use forms::switch_colors;
pub use forms::{choices, stepper, switch};
pub use growing_input::{GrowingInput, GrowingOutput, growing_input, minimal_surface};
pub use input_field::{InputField, InputResponse, input, input_multiline};
pub use menus::{
    menu_check_row, menu_note, menu_row, menu_row_chevron, menu_row_danger, menu_row_tag,
    menu_rule, menu_section, menu_switch, menu_switch_keyed,
};
pub use pickers::{
    ComboSpec, OPTION_H, picker_option, picker_option_row, picker_option_submenu,
    picker_option_with, select, select_with,
};
pub use popovers::{
    GROUPED_MENU_W, MENU_W, POPUP_SENSE, bare_pointer, bubble_frame, card_frame, close_on_key,
    context_menu, context_menu_sized, menu_style, submenu_row,
};
pub use scroll::{
    appearance_menu_body_scroll, apply_keyboard_scroll, dialog_bleed_scroll, edge_fade_shapes,
    keyboard_scroll_delta, menu_body_height, menu_body_scroll, page_scroll, scroll_fades,
    sync_keyboard_scroll, vertical_fade_mesh,
};
pub use segmented::{
    segments, segments_enabled, segments_of, segments_of_enabled, segments_of_enabled_named,
    segments_width, tab_bar, tab_bar_badged, underline_tabs,
};
pub use selection::MultiSelect;
pub use text::{elided, one_line, wrap_elided};

/// Whether the pointer is over `rect`, counting whatever is painted
/// on it, unless a popup or modal lies over that spot.
pub fn hovering(ui: &egui::Ui, rect: egui::Rect) -> bool {
    bare_pointer(ui.ctx(), ui.layer_id()).is_some_and(|p| rect.contains(p))
}

#[cfg(test)]
mod tests {
    use super::hovering;
    use egui::{Context, Id, Pos2, RawInput, Rect, Sense, pos2, vec2};

    /// Hovering `card` with the pointer at `at`, a popup over its right half.
    fn covered(at: Pos2) -> bool {
        let ctx = Context::default();
        let card = Rect::from_min_size(pos2(0.0, 0.0), vec2(200.0, 100.0));
        let mut seen = false;
        for frame in 0..3 {
            let input = RawInput {
                time: Some(frame as f64 * 0.016),
                screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(400.0, 300.0))),
                events: vec![egui::Event::PointerMoved(at)],
                ..Default::default()
            };
            let mut full = ctx.run_ui(input, |ui| {
                ui.allocate_exact_size(vec2(200.0, 100.0), Sense::hover());
                egui::Area::new(Id::unique("cover"))
                    .fixed_pos(pos2(100.0, 0.0))
                    .show(ui.ctx(), |ui| {
                        ui.allocate_exact_size(vec2(100.0, 100.0), Sense::hover());
                    });
                if frame == 2 {
                    seen = hovering(ui, card);
                }
            });
            full.textures_delta.clear();
        }
        seen
    }

    #[test]
    fn a_popup_over_the_card_owns_the_hover() {
        assert!(!covered(pos2(150.0, 50.0)), "under the popup");
        assert!(covered(pos2(50.0, 50.0)), "the bare half still hovers");
    }
}
