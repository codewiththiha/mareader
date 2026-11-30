use super::*;
use crate::{BarItem, Corners, Notation, Pen, PronunciationSettings, Swatch};

#[test]
fn every_saved_section_is_read_back() {
    let mut saved = Settings::default();
    let id = saved.ai.add_preset(Provider::Ollama, "llama3.2:latest");
    saved.ai.tasks.choose(TaskId::Explain, Some(id));
    saved.ai.tasks.explain.language = Some("my".to_owned());
    saved.motion.icon_animations = false;
    saved.updates.check_on_startup = false;
    saved.updates.auto_update = false;
    let got = load(&to_json(&saved));
    assert!(got.notes.is_empty(), "{:?}", got.notes);
    assert!(got.unknown.is_empty(), "never read: {:?}", got.unknown);
    assert_eq!(got.settings.ai, saved.ai);
    assert_eq!(got.settings.motion, saved.motion);
    assert_eq!(got.settings.updates, saved.updates);
}

#[test]
fn v4_s_chosen_provider_becomes_the_model_explain_uses() {
    let v4 = r#"{"version":4,"ai":{"provider":"ollama",
        "ollama":{"url":"http://box:11434/v1","model":"qwen3:4b"},
        "openai":{"model":"gpt-x"}}}"#;
    let got = load(v4);
    assert!(got.notes.is_empty(), "{:?}", got.notes);
    let ai = got.settings.ai;
    let p = ai.model(TaskId::Explain).cloned().unwrap_or_default();
    assert_eq!(
        (p.provider, p.model.as_str()),
        (Provider::Ollama, "qwen3:4b")
    );
    assert_eq!(p.name, "Ollama · qwen3:4b");
    assert_eq!(ai.presets.len(), 1, "only the chosen one moves");
    assert_eq!(ai.url(Provider::Ollama), "http://box:11434/v1");
    let v4 = r#"{"version":4,"ai":{"provider":"openai"}}"#;
    let ai = load(v4).settings.ai;
    let model = ai.model(TaskId::Explain).map(|p| p.model().to_owned());
    assert_eq!(model.as_deref(), Some("gpt-4.1-mini"));
}

#[test]
fn v4_s_automatic_is_apple_on_a_mac_and_nothing_elsewhere() {
    let ai = load(r#"{"version":4,"ai":{"provider":"auto"}}"#)
        .settings
        .ai;
    let apple = ai.model(TaskId::Explain).map(|p| p.provider);
    match cfg!(target_os = "macos") {
        true => assert_eq!(apple, Some(Provider::Apple)),
        false => assert!(apple.is_none() && ai.presets.is_empty()),
    }
}

#[test]
fn garbage_falls_back_with_a_note() {
    let got = load("not json");
    assert_eq!(got.settings, Settings::default());
    assert_eq!(got.notes.len(), 1);
}

#[test]
fn a_bad_section_resets_only_itself() {
    let json = r#"{"version":1,"motion":{"zoom":"yes"},"chrome":{"titlebar_pinned":true}}"#;
    let got = load(json);
    assert!(
        got.settings.chrome.titlebar_pinned,
        "the good section survives"
    );
    assert_eq!(got.settings.motion, Default::default());
    assert!(got.notes.iter().any(|n| n.contains("settings.motion")));
}

#[test]
fn the_v0_shell_blob_migrates() {
    let v0 = r#"{
        "appearance": {"base": "dim"},
        "titlebar_pinned": true,
        "animations": false,
        "sidebar_overlay": true,
        "sidebar_slide": false,
        "workspace": {"gap": 6.0, "outline_width": 3.0, "outline_color": "Custom",
                      "outline_custom": [255, 0, 16], "rounded": true, "shadow": true}
    }"#;
    let got = load(v0);
    let s = got.settings;
    assert!(got.notes.is_empty(), "{:?}", got.notes);
    assert!(s.chrome.titlebar_pinned && s.chrome.sidebar_overlay);
    assert!(!s.motion.enabled && !s.motion.sidebar_slide);
    let look = s.workspace.look;
    assert_eq!((look.gap, look.outline_width), (6.0, 3.0));
    assert_eq!(look.outline_color, Swatch::Custom);
    assert_eq!(look.outline_custom.to_hex(), "#ff0010");
    assert_eq!(look.corners, Corners::Rounded);
    assert!(look.shadow);
}

#[test]
fn v1_column_width_moves_to_the_text() {
    let v1 = r#"{"version":1,"layout":{"column_width_pct":80,"page_margin":8}}"#;
    let got = load(v1);
    assert!(got.notes.is_empty(), "{:?}", got.notes);
    assert_eq!(got.settings.text.column_width_pct, 80.0);
    assert_eq!(got.settings.layout.page_margin, 8.0);
    assert_eq!(got.settings.version, SCHEMA_VERSION);
}

#[test]
fn v3_and_v5_menus_gain_note_and_read_aloud_after_look_up() {
    let v3 = r#"{"version":3,"study":{"highlights":{"bar":["look_up",{"highlight":"full"}]}}}"#;
    assert_eq!(
        load(v3).settings.study.highlights.bar,
        [
            BarItem::Skills,
            BarItem::LookUp,
            BarItem::ReadAloud,
            BarItem::Note,
            BarItem::Highlight(Pen::Full),
        ]
    );
    let v5 =
        r#"{"version":5,"study":{"highlights":{"bar":["copy","look_up",{"highlight":"full"}]}}}"#;
    assert_eq!(
        load(v5).settings.study.highlights.bar,
        [
            BarItem::Copy,
            BarItem::Skills,
            BarItem::LookUp,
            BarItem::ReadAloud,
            BarItem::Highlight(Pen::Full),
        ]
    );
    let v6 = r#"{"version":6,"study":{"highlights":{"bar":["copy"]}}}"#;
    assert_eq!(
        load(v6).settings.study.highlights.bar,
        [BarItem::Copy, BarItem::Skills]
    );
}

#[test]
fn v6_motion_gains_icon_animations_on() {
    let v6 = r#"{"version":6,"motion":{"enabled":false,"sidebar_slide":false}}"#;
    let motion = load(v6).settings.motion;
    assert!(!motion.enabled && !motion.sidebar_slide);
    assert!(motion.icon_animations, "existing behaviour stays on");
}

#[test]
fn loading_clamps_out_of_range_values() {
    let json = r#"{"version":1,"text":{"font_size":400,"line_height":0.2}}"#;
    let text = load(json).settings.text;
    assert_eq!(text.font_size, 34.0);
    assert_eq!(text.line_height, 1.0);
}

#[test]
fn old_menu_sizes_are_ignored_without_resetting_other_settings() {
    let saved = r##"{
        "version": 10,
        "study": {
            "selection_menu": {"width": 340, "height": 480},
            "highlights": {"opacity": 0.7}
        },
        "motion": {"icon_animations": false}
    }"##;
    let loaded = load(saved);
    assert!(loaded.notes.is_empty(), "{:?}", loaded.notes);
    assert!(!loaded.settings.motion.icon_animations);
    assert!((loaded.settings.study.highlights.opacity - 0.7).abs() < 0.001);
    let json = to_json(&loaded.settings);
    assert!(!json.contains("selection_menu"));
    let old_bad = saved.replace(r#"{"width": 340, "height": 480}"#, "null");
    let bad = load(&old_bad);
    assert!(bad.notes.is_empty(), "{:?}", bad.notes);
    assert_eq!(
        bad.settings.study.highlights,
        loaded.settings.study.highlights
    );
}

#[test]
fn defaults_to_easy_but_keeps_an_explicit_ipa_choice() {
    let fresh: Option<PronunciationSettings> = serde_json::from_str("{}").ok();
    assert_eq!(fresh.map(|p| p.notation), Some(Notation::Easy));
    let saved: Option<PronunciationSettings> = serde_json::from_str(r#"{"notation":"ipa"}"#).ok();
    assert_eq!(saved.map(|p| p.notation), Some(Notation::Ipa));
}
