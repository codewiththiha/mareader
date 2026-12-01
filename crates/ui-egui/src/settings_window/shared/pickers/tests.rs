//! Kittest coverage for consolidated Settings pickers.

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;
use mareader_settings::FontChoice;

#[test]
fn typing_and_enter_picks_a_bundled_font() {
    let face = &mareader_session::FACES[0];
    let mut h = Harness::builder()
        .with_size(egui::vec2(600.0, 500.0))
        .build_ui_state(
            |ui, choice| super::font_picker(ui, "Body font", "", choice, None),
            FontChoice::Default,
        );
    h.run();
    h.get_by_role(egui::accesskit::Role::ComboBox).click();
    h.run();
    h.event(egui::Event::Text(face.name.into()));
    h.run();
    h.key_press(egui::Key::Enter);
    h.run();
    assert_eq!(*h.state(), FontChoice::Bundled(face.id.to_owned()));
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn typing_and_enter_picks_a_provider_and_clears_the_old_model() {
    let mut ai = mareader_settings::AiSettings::default();
    let id = ai.add_preset(mareader_settings::Provider::Ollama, "old-model");
    let preset = ai.preset(id).unwrap().clone();
    let mut h = Harness::builder()
        .with_size(egui::vec2(600.0, 500.0))
        .build_ui_state(super::provider_picker, preset);
    h.run();
    h.get_by_role(egui::accesskit::Role::ComboBox).click();
    h.run();
    h.event(egui::Event::Text("openai".into()));
    h.run();
    h.key_press(egui::Key::Enter);
    h.run();
    assert_eq!(h.state().provider, mareader_settings::Provider::OpenAi);
    assert!(h.state().model.is_empty());
}
