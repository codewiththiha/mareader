//! Searchable choices in Read aloud settings.

use egui::{Id, Ui};
use mareader_settings::ReadAloudSettings;
use mareader_speech::{Build, Model};

use super::{ALL, idle_label, language_name};
use crate::dropdown::{self, ComboSpec};

/// Which build a first download brings; keeps its explanatory tooltips.
pub(super) fn build_pick(ui: &mut Ui, model: &'static Model, on: &Build) -> Option<&'static str> {
    let items: Vec<_> = model
        .builds
        .iter()
        .map(|b| {
            let size = crate::dict::megabytes(model.bytes_with(b));
            (b.id, format!("{} · {size}", b.name))
        })
        .collect();
    let spec = ComboSpec::new(&items, "Find a build", "No builds match", 72.0).list_width(200.0);
    let (pick, response) = dropdown::select_with(
        ui,
        ("first build", model.id),
        Id::new(("first-build-search", model.id)),
        on.name,
        spec,
        &|_| true,
        |ui, id, name| {
            let about = model
                .builds
                .iter()
                .find(|b| b.id == *id)
                .map_or("", |b| b.about);
            ui.selectable_label(*id == on.id, name)
                .on_hover_text(about)
                .clicked()
        },
    );
    let label = format!("{} build", model.name);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::ComboBox, true, &label));
    response.on_hover_text(on.about);
    pick.filter(|id| *id != on.id)
}

pub(super) fn idle(ui: &mut Ui, selected: &mut u32) {
    let items: Vec<_> = ReadAloudSettings::IDLE_MIN
        .into_iter()
        .map(|n| (n, idle_label(n)))
        .collect();
    crate::dropdown::select(
        ui,
        Id::new("model-idle"),
        idle_label(*selected),
        150.0,
        selected,
        &items,
    );
}

pub(super) fn language(ui: &mut Ui, engine: &str, languages: &[String], selected: &mut String) {
    let shown = match selected.as_str() {
        ALL => "All languages".to_owned(),
        tag => language_name(tag),
    };
    let mut items = vec![(ALL.to_owned(), "All languages".to_owned())];
    items.extend(
        languages
            .iter()
            .map(|tag| (tag.clone(), language_name(tag))),
    );
    crate::dropdown::select(
        ui,
        Id::new(("read-aloud-language", engine)),
        shown,
        180.0,
        selected,
        &items,
    );
}
