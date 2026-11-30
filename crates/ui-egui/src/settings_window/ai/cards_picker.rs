//! Study writer choice and per-model request sizes.

use egui::{Id, Ui};
use mareader_settings::{ModelPreset, PresetId};

use crate::dropdown::{self, ComboSpec};
use crate::icons::Icon;
use crate::shared;

/// Study's writer picker keeps each model's request size beside its name.
pub(super) fn cards_picker(
    ui: &mut Ui,
    salt: &str,
    presets: &mut [ModelPreset],
    chosen: &mut Option<PresetId>,
    none: &str,
) {
    let shown = chosen
        .and_then(|id| presets.iter().find(|p| p.id == id))
        .map(ModelPreset::title)
        .unwrap_or_else(|| none.to_owned());
    let mut items = vec![(None, none.to_owned())];
    items.extend(presets.iter().map(|p| (Some(p.id), p.title())));
    let spec = ComboSpec::new(&items, "Find a model", "No model matches", 240.0).max_height(320.0);
    let (picked, _) = dropdown::select_with(
        ui,
        salt,
        Id::new((salt, "search")),
        shown,
        spec,
        &|_| true,
        |ui, id, name| {
            let Some(id) = id else {
                return ui.selectable_label(chosen.is_none(), name).clicked();
            };
            let Some(p) = presets.iter_mut().find(|p| p.id == *id) else {
                return false;
            };
            let mut row_picked = false;
            ui.horizontal(|ui| {
                let button = egui::Button::selectable(*chosen == Some(p.id), name).truncate();
                row_picked = ui.add_sized([130.0, 26.0], button).clicked();
                count_stepper(ui, &mut p.cards_per_request, name);
            });
            row_picked
        },
    );
    if let Some(id) = picked {
        *chosen = id;
    }
}

fn count_stepper(ui: &mut Ui, count: &mut u8, name: &str) {
    let max = mareader_study::mode::PER_REQUEST_MAX;
    let less = format!("Less cards per request for {name}");
    let more = format!("More cards per request for {name}");
    if ui
        .add_enabled_ui(*count > 1, |ui| {
            shared::small_icon_button(ui, Icon::Minus, &less)
        })
        .inner
        .clicked()
    {
        *count = count.saturating_sub(1).max(1);
    }
    ui.add_sized([20.0, 24.0], egui::Label::new(count.to_string()));
    if ui
        .add_enabled_ui(*count < max, |ui| {
            shared::small_icon_button(ui, Icon::Plus, &more)
        })
        .inner
        .clicked()
    {
        *count = count.saturating_add(1).min(max);
    }
}
