//! Searchable fixed-width dropdowns built on the shared side-list behavior.

use egui::{CornerRadius, Id, Response, Ui};

use crate::shared;
use crate::side_list::{self, Spec};

/// Configuration for a searchable combo-box popup backed by [`side_list`].
pub struct ComboSpec<'a, T> {
    pub items: &'a [(T, String)],
    pub find: &'a str,
    pub none: &'a str,
    pub combo_width: f32,
    pub list_width: f32,
    pub max_height: Option<f32>,
}

impl<'a, T> ComboSpec<'a, T> {
    pub fn new(items: &'a [(T, String)], find: &'a str, none: &'a str, width: f32) -> Self {
        Self {
            items,
            find,
            none,
            combo_width: width,
            list_width: width,
            max_height: None,
        }
    }

    pub fn list_width(mut self, width: f32) -> Self {
        self.list_width = width;
        self
    }

    pub fn max_height(mut self, height: f32) -> Self {
        self.max_height = Some(height);
        self
    }
}

/// Shows a searchable combo box with custom row rendering and enablement.
pub fn select_with<T: Clone>(
    ui: &mut Ui,
    salt: impl egui::AsIdSalt,
    search_id: Id,
    shown: impl Into<egui::WidgetText>,
    spec: ComboSpec<'_, T>,
    enabled: &dyn Fn(&T) -> bool,
    mut cell: impl FnMut(&mut Ui, &T, &str) -> bool,
) -> (Option<T>, Response) {
    let mut picked = None;
    let mut combo = shared::combo(salt)
        .selected_text(shown)
        .width(spec.combo_width)
        .wrap_mode(egui::TextWrapMode::Truncate)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside);
    if let Some(h) = spec.max_height {
        combo = combo.height(h);
    }
    let response = combo
        .show_ui(ui, |ui| {
            let list_spec = Spec {
                items: spec.items,
                find: spec.find,
                none: spec.none,
                width: spec.list_width,
                corners: CornerRadius::same(6),
            };
            picked = side_list::dropdown(ui, search_id, list_spec, enabled, &mut cell);
            if picked.is_some() {
                ui.close();
            }
        })
        .response;
    (picked, response)
}

/// A single-choice dropdown; typing filters, arrows move, and Enter picks.
pub fn select<T: Clone + PartialEq>(
    ui: &mut Ui,
    id: Id,
    shown: impl Into<egui::WidgetText>,
    width: f32,
    chosen: &mut T,
    items: &[(T, String)],
) -> Response {
    let spec = ComboSpec::new(items, "Find an option", "No options match", width);
    let (picked, mut response) = select_with(
        ui,
        id,
        id.with("search"),
        shown,
        spec,
        &|_| true,
        |ui, value, name| {
            let button = egui::Button::selectable(*chosen == *value, name).truncate();
            ui.add_sized([width, 26.0], button).clicked()
        },
    );
    if let Some(value) = picked {
        *chosen = value;
        response.mark_changed();
    }
    response
}
