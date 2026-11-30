//! Shared egui controls, menus, popovers, and surface helpers.

pub mod buttons;
pub mod chrome;
pub mod forms;
pub mod menus;
pub mod popovers;
pub mod scroll;
pub mod segmented;
pub mod text;

pub use crate::checkbox::{CHECKBOX_INDENT, checkbox, checkbox_labeled};
pub use crate::input_field::{InputField, InputResponse, input, input_multiline};
pub use crate::tab_bar::tab_bar;
pub use crate::{
    dropdown, floating_label, help_dot, icons, lift, loading_mark, modal, motion, resize, theme,
};

pub use buttons::{
    icon_button, icon_button_keyed, icon_button_tagged, labelled, name, paint_keycap,
    primary_button, small_icon_button, tip,
};
pub use chrome::{CaptionStyle, captions, panel_empty, vrule};
pub use forms::{choices, combo, stepper, switch};
pub use menus::{
    menu_check_row, menu_note, menu_row, menu_row_chevron, menu_row_danger, menu_row_tag,
    menu_rule, menu_section, menu_switch, menu_switch_keyed,
};
pub use popovers::{
    GROUPED_MENU_W, MENU_W, POPUP_SENSE, bare_pointer, close_on_key, context_menu,
    context_menu_sized, menu_style, submenu_row,
};
pub use scroll::{edge_fade_shapes, scroll_fades, vertical_fade_mesh};
pub use segmented::{segments, segments_of, segments_width};
pub use text::{elided, one_line, wrap_elided};
