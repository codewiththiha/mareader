//! Consolidated searchable pickers for Settings tabs.

mod fonts;

pub(in crate::settings_window) use fonts::font_picker;

use egui::{Id, Ui};
use mareader_settings::ReadAloudSettings;
use mareader_speech::{Build, Model};

use super::super::read_aloud::{ALL, idle_label, language_name as speech_language_name, speaks};
use crate::shared;
#[cfg(not(target_arch = "wasm32"))]
use crate::shared::ComboSpec;
use crate::theme::Tokens;

#[cfg(not(target_arch = "wasm32"))]
const PICK_W: f32 = 240.0;
/// Room a row keeps at its right for the per-model count stepper.
#[cfg(not(target_arch = "wasm32"))]
const STEPPER_W: f32 = 80.0;

/// Saved model picker for a task, or `none`.
#[cfg(not(target_arch = "wasm32"))]
pub(in crate::settings_window) fn preset_picker(
    ui: &mut Ui,
    salt: &str,
    presets: &[mareader_settings::ModelPreset],
    chosen: &mut Option<mareader_settings::PresetId>,
    none: &str,
) {
    let title = |id: mareader_settings::PresetId| {
        presets
            .iter()
            .find(|p| p.id == id)
            .map(mareader_settings::ModelPreset::title)
    };
    let shown = chosen.and_then(title).unwrap_or_else(|| none.to_owned());
    let mut items = vec![(None, none.to_owned())];
    items.extend(presets.iter().map(|p| (Some(p.id), p.title())));
    let spec = ComboSpec::new(&items, "Find a model", "No model matches", PICK_W);
    let (picked, _) = shared::select_with(ui, salt, shown, spec, &|_| true, |ui, id, name| {
        let t = Tokens::get(ui.ctx());
        shared::picker_option(ui, *chosen == *id, name, &t)
    });
    if let Some(id) = picked {
        *chosen = id;
    }
}

/// Study writer picker with per-model request-count steppers.
#[cfg(not(target_arch = "wasm32"))]
pub(in crate::settings_window) fn cards_picker(
    ui: &mut Ui,
    salt: &str,
    presets: &mut [mareader_settings::ModelPreset],
    chosen: &mut Option<mareader_settings::PresetId>,
    none: &str,
) {
    let shown = chosen
        .and_then(|id| presets.iter().find(|p| p.id == id))
        .map(mareader_settings::ModelPreset::title)
        .unwrap_or_else(|| none.to_owned());
    let mut items = vec![(None, none.to_owned())];
    items.extend(presets.iter().map(|p| (Some(p.id), p.title())));
    let spec = ComboSpec::new(&items, "Find a model", "No model matches", PICK_W).max_height(320.0);
    let (picked, _) = shared::select_with(ui, salt, shown, spec, &|_| true, |ui, id, name| {
        let t = Tokens::get(ui.ctx());
        let Some(id) = id else {
            return shared::picker_option(ui, chosen.is_none(), name, &t);
        };
        let Some(p) = presets.iter_mut().find(|p| p.id == *id) else {
            return false;
        };
        let on = *chosen == Some(p.id);
        let count = &mut p.cards_per_request;
        shared::picker_option_with(ui, on, name, &t, STEPPER_W, |ui| {
            count_stepper(ui, count, name);
        })
    });
    if let Some(id) = picked {
        *chosen = id;
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn count_stepper(ui: &mut Ui, count: &mut u8, name: &str) {
    let max = mareader_study::mode::PER_REQUEST_MAX;
    let less = format!("Less cards per request for {name}");
    let more = format!("More cards per request for {name}");
    if ui
        .add_enabled_ui(*count > 1, |ui| {
            shared::small_icon_button(ui, crate::icons::Icon::Minus, &less)
        })
        .inner
        .clicked()
    {
        *count = count.saturating_sub(1).max(1);
    }
    ui.add_sized([20.0, 24.0], egui::Label::new(count.to_string()));
    if ui
        .add_enabled_ui(*count < max, |ui| {
            shared::small_icon_button(ui, crate::icons::Icon::Plus, &more)
        })
        .inner
        .clicked()
    {
        *count = count.saturating_add(1).min(max);
    }
}

/// Target language picker; unsupported Apple languages are disabled.
#[cfg(not(target_arch = "wasm32"))]
pub(in crate::settings_window) fn language_picker(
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
        mareader_dict::LANGUAGES
            .iter()
            .map(|l| (Some(l.tag.to_owned()), l.name.to_owned())),
    );
    let enabled = |tag: &Option<String>| tag.as_deref().is_none_or(|t| speaks(t) != Some(false));
    let spec =
        ComboSpec::new(&items, "Find a language", "No language matches", PICK_W).max_height(320.0);
    let shown = name.unwrap_or(none);
    let (picked, _) = shared::select_with(ui, salt, shown, spec, &enabled, |ui, tag, name| {
        let t = Tokens::get(ui.ctx());
        let row = ui
            .add_enabled_ui(enabled(tag), |ui| {
                shared::picker_option_row(ui, *chosen == *tag, name, &t)
            })
            .inner;
        let row = row.on_disabled_hover_text("Apple Intelligence doesn't write this language");
        row.clicked()
    });
    if let Some(tag) = picked {
        *chosen = tag;
    }
}

/// Provider picker; clears the model name when the provider changes.
#[cfg(not(target_arch = "wasm32"))]
pub(in crate::settings_window) fn provider_picker(
    ui: &mut Ui,
    p: &mut mareader_settings::ModelPreset,
) {
    use mareader_settings::Provider;
    let before = p.provider;
    let items: Vec<_> = Provider::ALL
        .into_iter()
        .filter(|q| cfg!(target_os = "macos") || *q != Provider::Apple || *q == before)
        .map(|q| (q, q.label().to_owned()))
        .collect();
    let id = Id::new(("ai-provider", p.id.0));
    let spec = ComboSpec::new(&items, "Find a provider", "No providers match", PICK_W);
    let (picked, _) = shared::select_with(ui, id, before.label(), spec, &|_| true, |ui, q, l| {
        let t = Tokens::get(ui.ctx());
        shared::picker_option_row(ui, before == *q, l, &t)
            .on_hover_text(q.detail())
            .clicked()
    });
    if let Some(q) = picked {
        p.provider = q;
    }
    if p.provider != before {
        p.model.clear();
    }
}

/// Speech build picker for a model's initial download; its tunes open
/// beside the list, one step in, under a head of their own.
pub(in crate::settings_window) fn build_picker(
    ui: &mut Ui,
    model: &'static Model,
    on: &Build,
) -> Option<(&'static Model, &'static Build)> {
    let t = Tokens::get(ui.ctx());
    let tunes = mareader_speech::variants(model);
    let id = Id::new(("first build", model.id));
    let mut pick = None;
    let mut open = |ui: &mut Ui, on: &Build| {
        shared::menu_style(ui, 200.0);
        for b in model.builds {
            let size = crate::dict::megabytes(model.bytes_with(b));
            let name = format!("{} · {size}", b.name);
            if shared::picker_option(ui, b.id == on.id, &name, &t) {
                pick = Some((model, b));
            }
        }
        if tunes.is_empty() {
            return;
        }
        let (_, row) = ui.allocate_exact_size(
            egui::vec2(ui.available_width(), shared::OPTION_H),
            egui::Sense::click(),
        );
        shared::picker_branch(ui, &row, false, "Fine-tunes", &t);
        let spec = shared::cascade::Spec {
            id: id.with("tunes"),
            popup_id: id.with("tunes-popup"),
            width: 200.0,
            parent: Some(row.rect),
            keep: None,
            place: shared::cascade::Place::Beside,
            drop: 0.0,
            enter_opens: true,
            hold_open: false,
        };
        let body = |ui: &mut Ui| {
            shared::menu_style(ui, 200.0);
            let mut chosen = None;
            for (tune, build) in &tunes {
                let size = crate::dict::megabytes(tune.bytes_with(build));
                let name = format!("{} · {size}", speaks(tune));
                if shared::picker_option(ui, false, &name, &t) {
                    chosen = Some((*tune, *build));
                }
            }
            chosen
        };
        let shown = shared::cascade::show(ui, &row, spec, body, |chosen| chosen.is_some());
        if let Some(chosen) = shown.inner.flatten() {
            pick = chosen.into();
        }
        if pick.is_some() {
            ui.close();
        }
    };
    let response = shared::combo(id)
        .selected_text(on.name)
        .width(72.0)
        .wrap_mode(egui::TextWrapMode::Truncate)
        .show_ui(ui, |ui| open(ui, on))
        .response;
    let label = format!("{} build", model.name);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::ComboBox, true, &label));
    response.on_hover_text(on.about);
    pick.filter(|(m, b)| *m != model || b.id != on.id)
}

pub(in crate::settings_window) fn idle_picker(ui: &mut Ui, selected: &mut u32) {
    let items: Vec<_> = ReadAloudSettings::IDLE_MIN
        .into_iter()
        .map(|n| (n, idle_label(n)))
        .collect();
    shared::select(
        ui,
        Id::new("model-idle"),
        idle_label(*selected),
        150.0,
        selected,
        &items,
    );
}

pub(in crate::settings_window) fn read_aloud_language_picker(
    ui: &mut Ui,
    engine: &str,
    languages: &[String],
    selected: &mut String,
) {
    let shown = match selected.as_str() {
        ALL => "All languages".to_owned(),
        tag => speech_language_name(tag),
    };
    let mut items = vec![(ALL.to_owned(), "All languages".to_owned())];
    items.extend(
        languages
            .iter()
            .map(|tag| (tag.clone(), speech_language_name(tag))),
    );
    shared::select(
        ui,
        Id::new(("read-aloud-language", engine)),
        shown,
        180.0,
        selected,
        &items,
    );
}

#[cfg(test)]
mod tests {
    use egui_kittest::Harness;
    use egui_kittest::kittest::{NodeT as _, Queryable as _};
    use mareader_settings::FontChoice;

    #[test]
    fn typing_and_enter_picks_a_bundled_font() {
        let face = &mareader_session::FACES[0];
        let mut h = Harness::builder()
            .with_size(egui::vec2(600.0, 500.0))
            .build_ui_state(
                |ui, choice| {
                    // A picker needs the room the settings page gives it.
                    ui.add_space(160.0);
                    super::font_picker(ui, "Body font", "", choice, None)
                },
                FontChoice::Default,
            );
        crate::theme::install_fonts(&h.ctx);
        h.run();
        h.get_by_role(egui::accesskit::Role::ComboBox).click();
        h.run_steps(4);
        // No field until a key lands.
        assert!(h.query_by_label("Find a font").is_none());
        h.event(egui::Event::Text(face.name.into()));
        h.run_steps(2);
        let field = h
            .get_by_role_and_label(egui::accesskit::Role::TextInput, "Find a font")
            .rect();
        let row = h.get_by_role(egui::accesskit::Role::ComboBox).rect();
        assert!(field.top() < row.bottom(), "the field floats over the row");
        h.key_press(egui::Key::Enter);
        h.run_steps(4);
        assert_eq!(*h.state(), FontChoice::Bundled(face.id.to_owned()));
    }

    /// A row at the very top has no room above it, so the list drops and
    /// the field stays on screen.
    #[test]
    fn a_row_at_the_top_keeps_the_field_on_screen() {
        let mut h = Harness::builder()
            .with_size(egui::vec2(600.0, 500.0))
            .build_ui_state(
                |ui, choice| super::font_picker(ui, "Body font", "", choice, None),
                FontChoice::Default,
            );
        crate::theme::install_fonts(&h.ctx);
        h.run();
        let row = h.get_by_role(egui::accesskit::Role::ComboBox).rect();
        h.get_by_role(egui::accesskit::Role::ComboBox).click();
        h.run_steps(4);
        h.event(egui::Event::Text("a".into()));
        h.run_steps(2);
        let field = h
            .get_by_role_and_label(egui::accesskit::Role::TextInput, "Find a font")
            .rect();
        assert!(field.top() >= 0.0, "the field stays on screen: {row:?}");
        assert!(
            field.bottom() <= row.bottom(),
            "the list made the room: {field:?}"
        );
    }

    /// A long list, to watch its height across a search.
    fn long_list() -> Harness<'static, usize> {
        let mut h = Harness::builder()
            .with_size(egui::vec2(600.0, 700.0))
            .build_ui_state(
                |ui, chosen: &mut usize| {
                    ui.add_space(120.0);
                    let items: Vec<_> = (0..20).map(|i| (i, format!("Item {i}"))).collect();
                    crate::shared::select(ui, egui::Id::new("dbg"), "Pick", 180.0, chosen, &items);
                },
                0usize,
            );
        crate::theme::install_fonts(&h.ctx);
        h.run();
        h.get_by_role(egui::accesskit::Role::ComboBox).click();
        h.run_steps(6);
        h
    }

    fn erase(h: &mut Harness<'static, usize>, times: usize) {
        for _ in 0..times {
            h.event(egui::Event::Key {
                key: egui::Key::Backspace,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            });
            h.run_steps(2);
        }
    }

    /// The caret waits after the first keys the list takes.
    #[test]
    fn the_caret_lands_after_the_typed_text() {
        let mut h = long_list();
        h.event(egui::Event::Text("Item 15".into()));
        h.run_steps(2);
        erase(&mut h, 1);
        let field = h.get_by_role_and_label(egui::accesskit::Role::TextInput, "Find an option");
        assert_eq!(field.accesskit_node().value().as_deref(), Some("Item 1"));
    }

    /// A search narrows the list; clearing it gives the whole height back.
    #[test]
    fn a_cleared_query_gives_the_list_its_height_back() {
        let mut h = long_list();
        h.event(egui::Event::Text("Item 15".into()));
        h.run_steps(4);
        assert!(h.query_by_label("Item 9").is_none(), "one row matches");
        erase(&mut h, 8);
        h.run_steps(4);
        assert!(
            h.query_by_label("Item 9").is_some(),
            "the list is whole again"
        );
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn typing_and_enter_picks_a_provider_and_clears_the_old_model() {
        let mut ai = mareader_settings::AiSettings::default();
        let id = ai.add_preset(mareader_settings::Provider::Ollama, "old-model");
        let preset = ai.preset(id).unwrap().clone();
        let mut h = Harness::builder()
            .with_size(egui::vec2(600.0, 500.0))
            .build_ui_state(
                |ui, preset| {
                    // A picker needs the room the settings page gives it.
                    ui.add_space(160.0);
                    super::provider_picker(ui, preset)
                },
                preset,
            );
        crate::theme::install_fonts(&h.ctx);
        h.run();
        h.get_by_role(egui::accesskit::Role::ComboBox).click();
        h.run_steps(4);
        h.event(egui::Event::Text("openai".into()));
        h.run_steps(2);
        h.key_press(egui::Key::Enter);
        h.run_steps(4);
        assert_eq!(h.state().provider, mareader_settings::Provider::OpenAi);
        assert!(h.state().model.is_empty());
    }
}
