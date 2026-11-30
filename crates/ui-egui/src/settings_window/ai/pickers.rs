//! Searchable model and language choices shared by settings tasks.

use egui::{Id, Ui};
use mareader_dict::LANGUAGES;
use mareader_settings::{ModelPreset, PresetId};

use crate::dropdown::{self, ComboSpec};

const WIDTH: f32 = 240.0;

/// A saved model for a task, or `none`.
pub(crate) fn preset_picker(
    ui: &mut Ui,
    salt: &str,
    presets: &[ModelPreset],
    chosen: &mut Option<PresetId>,
    none: &str,
) {
    let title = |id: PresetId| presets.iter().find(|p| p.id == id).map(ModelPreset::title);
    let shown = chosen.and_then(title).unwrap_or_else(|| none.to_owned());
    let mut items = vec![(None, none.to_owned())];
    items.extend(presets.iter().map(|p| (Some(p.id), p.title())));
    let spec = ComboSpec::new(&items, "Find a model", "No model matches", WIDTH);
    let (picked, _) = dropdown::select_with(
        ui,
        salt,
        Id::new((salt, "search")),
        shown,
        spec,
        &|_| true,
        |ui, id, name| {
            ui.add_sized(
                [WIDTH, 26.0],
                egui::Button::selectable(*chosen == *id, name).truncate(),
            )
            .clicked()
        },
    );
    if let Some(id) = picked {
        *chosen = id;
    }
}

/// The default language or a listed one; ones Apple can't write are greyed.
pub(crate) fn language_picker(
    ui: &mut Ui,
    (salt, none): (&str, &str),
    chosen: &mut Option<String>,
    speaks: &dyn Fn(&str) -> Option<bool>,
) {
    let name = chosen.as_deref().map(|tag| {
        if speaks(tag) == Some(false) {
            mareader_settings::effective_language(Some(tag), None, speaks)
                .and_then(mareader_settings::language_name)
                .unwrap_or("No supported language")
        } else {
            mareader_settings::language_name(tag).unwrap_or(none)
        }
    });
    let mut items = vec![(None, none.to_owned())];
    items.extend(
        LANGUAGES
            .iter()
            .map(|l| (Some(l.tag.to_owned()), l.name.to_owned())),
    );
    let enabled = |tag: &Option<String>| tag.as_deref().is_none_or(|t| speaks(t) != Some(false));
    let spec =
        ComboSpec::new(&items, "Find a language", "No language matches", WIDTH).max_height(320.0);
    let (picked, _) = dropdown::select_with(
        ui,
        salt,
        Id::new((salt, "search")),
        name.unwrap_or(none),
        spec,
        &enabled,
        |ui, tag, name| {
            let button = egui::Button::selectable(*chosen == *tag, name).truncate();
            let response = ui.add_enabled(enabled(tag), button);
            let clicked = response.clicked();
            response.on_disabled_hover_text("Apple Intelligence doesn't write this language");
            clicked
        },
    );
    if let Some(tag) = picked {
        *chosen = tag;
    }
}
