use super::*;

impl AiSettings {
    pub(crate) fn bare() -> Self {
        Self {
            presets: Vec::new(),
            tasks: AiTasks::default(),
            ..Self::default()
        }
    }
}

#[test]
fn blank_addresses_fall_back_to_each_provider_s_default() {
    let mut ai = AiSettings::default();
    assert_eq!(ai.url(Provider::Gemini), Provider::Gemini.default_url());
    assert_eq!(ai.url(Provider::Custom), "");
    ai.ollama.url = "  http://box:11434/v1  ".into();
    assert_eq!(ai.url(Provider::Ollama), "http://box:11434/v1");
    assert_eq!(ai.endpoint(Provider::Apple), None);
}

#[test]
fn a_mac_starts_with_apple_explaining_and_others_with_nothing() {
    let ai = AiSettings::default();
    match cfg!(target_os = "macos") {
        true => assert_eq!(
            ai.model(TaskId::Explain).map(|p| p.provider),
            Some(Provider::Apple)
        ),
        false => assert!(ai.presets.is_empty() && ai.tasks.models.is_empty()),
    }
}

#[test]
fn presets_get_fresh_ids_and_removal_unassigns_tasks() {
    let mut ai = AiSettings {
        presets: Vec::new(),
        ..AiSettings::default()
    };
    let fast = ai.add_preset(Provider::OpenAi, " gpt-4.1-nano ");
    let local = ai.add_preset(Provider::Ollama, "");
    assert_ne!(fast, local);
    assert_eq!(
        ai.preset(fast).map(|p| p.name.as_str()),
        Some("OpenAI · gpt-4.1-nano")
    );
    assert_eq!(ai.preset(local).map(ModelPreset::model), Some(""));
    ai.tasks.choose(TaskId::Explain, Some(fast));
    assert_eq!(ai.model(TaskId::Organize).map(|p| p.id), Some(fast));
    ai.tasks.choose(TaskId::Organize, Some(local));
    assert_eq!(ai.model(TaskId::Organize).map(|p| p.id), Some(local));
    ai.remove_preset(fast);
    assert_eq!(ai.tasks.choice(TaskId::Explain), None);
    assert_eq!(ai.add_preset(Provider::Gemini, ""), PresetId(3));
}

#[test]
fn sanitize_clamps_and_drops_what_no_longer_points_anywhere() {
    let mut ai = AiSettings::default();
    let id = ai.add_preset(Provider::Custom, "m");
    let second = ai.add_preset(Provider::Ollama, "two");
    let third = ai.add_preset(Provider::Ollama, "three");
    if let Some(p) = ai.preset_mut(id) {
        p.at_once = 99;
        p.cards_per_request = 0;
        p.name = "n".repeat(ModelPreset::NAME_MAX + 5);
    }
    if let Some(p) = ai.preset_mut(second) {
        p.cards_per_request = 30;
    }
    if let Some(p) = ai.preset_mut(third) {
        p.cards_per_request = 7;
    }
    let twin = ai.presets.first().cloned().unwrap_or_default();
    ai.presets.push(twin);
    let organize = vec![PresetId(77), id, id];
    ai.tasks.models.insert(TaskId::Organize, organize);
    ai.tasks.organize.batch = 1;
    ai.tasks.explain.language = Some("xx".into());
    ai.custom.url = "h".into();
    let json = serde_json::to_string(&ai).unwrap_or_default();
    let mut ai: AiSettings = serde_json::from_str(&json).unwrap_or_default();
    ai.sanitize();
    let p = ai.preset(id).cloned().unwrap_or_default();
    assert_eq!(p.at_once, ModelPreset::AT_ONCE_MAX);
    assert_eq!(p.cards_per_request, 1);
    assert_eq!(ai.preset(second).map(|p| p.cards_per_request), Some(20));
    assert_eq!(ai.preset(third).map(|p| p.cards_per_request), Some(7));
    let old: Option<ModelPreset> = serde_json::from_str(r#"{"id": 4}"#).ok();
    assert_eq!(old.map(|p| p.cards_per_request), Some(10), "older files");
    assert_eq!(p.name.chars().count(), ModelPreset::NAME_MAX);
    let ids: std::collections::HashSet<_> = ai.presets.iter().map(|p| p.id).collect();
    assert_eq!(ids.len(), ai.presets.len(), "ids are unique");
    assert_eq!(ai.tasks.models.get(&TaskId::Organize), Some(&vec![id]));
    assert_eq!(ai.tasks.organize.batch, OrganizeTask::BATCH_MIN);
    assert_eq!(ai.tasks.explain.language, None);
    assert_eq!(ai.custom.url, "h", "text being typed survives");
}

#[test]
fn a_language_tag_is_named() {
    assert_eq!(language_name("my"), Some("Burmese"));
    assert_eq!(language_name("zh-Hant"), Some("Chinese (Traditional)"));
    assert_eq!(language_name("??"), None);
}

#[test]
fn providers_keep_their_names_in_the_file() {
    let names: Vec<String> = Provider::ALL
        .iter()
        .filter_map(|p| serde_json::to_string(p).ok())
        .collect();
    let want = [
        "apple",
        "openai",
        "gemini",
        "openrouter",
        "ollama",
        "lm_studio",
        "custom",
    ];
    let want: Vec<String> = want.iter().map(|w| format!("\"{w}\"")).collect();
    assert_eq!(names, want);
}

#[test]
fn page_tasks_follow_explain_until_given_their_own() {
    let mut ai = AiSettings::default();
    let explain = ai.add_preset(Provider::Ollama, "qwen3");
    let own = ai.add_preset(Provider::OpenAi, "");
    ai.tasks.choose(TaskId::Explain, Some(explain));
    let skill = crate::Skill::Builtin(PageTask::Translate);
    ai.tasks.skills.set_own(skill, Some(own));
    let id = |ai: &AiSettings, t: PageTask| ai.page_model(t).map(|p| p.id);
    assert_eq!(id(&ai, PageTask::Summarize), Some(explain));
    assert_eq!(id(&ai, PageTask::Translate), Some(own));
    ai.remove_preset(own);
    assert_eq!(ai.tasks.skills.own(skill), None);
    assert_eq!(id(&ai, PageTask::Translate), Some(explain));
}

#[test]
fn translate_keeps_recent_languages_and_page_runs_stay_in_range() {
    let mut ai = AiSettings::default();
    let t = &mut ai.tasks.translate;
    for tag in ["my", "fr", "de", "my", "ja", "es", "it", "xx"] {
        t.pick(tag);
    }
    assert_eq!(t.language.as_deref(), Some("it"));
    assert_eq!(t.recent, ["it", "es", "ja", "my", "de"]);
    t.recent.push("zz".into());
    t.language = Some("zz".into());
    ai.tasks.pages = PageRun {
        dwell: 1,
        at_once: 99,
        per_request: 0,
    };
    ai.sanitize();
    assert_eq!(ai.tasks.translate.language, None);
    assert!(!ai.tasks.translate.recent.contains(&"zz".to_owned()));
    assert_eq!(ai.tasks.pages.dwell, PageRun::DWELL_MIN);
    assert_eq!(ai.tasks.pages.at_once, PageRun::AT_ONCE_MAX);
    assert_eq!(PageRun::default().at_once, 5);
    assert_eq!(ai.tasks.pages.per_request, 1);
    assert_eq!(PageRun::default().per_request, 5);
    assert_eq!(ai.tasks.simplify.start, PageStart::Ask);
}
