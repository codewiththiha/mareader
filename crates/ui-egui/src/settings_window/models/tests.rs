use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;
use mareader_assist::Reply;

use super::*;

#[test]
fn a_model_off_the_list_is_missing() {
    let list = Load::Ready(vec!["llama3.2:latest".to_owned()]);
    assert!(!missing("llama3.2", &list));
    assert!(!missing("llama3.2:latest", &list));
    assert!(!missing("", &list));
    assert!(missing("qwen3:4b", &list));
    // Unknown until the server answers.
    assert!(!missing("qwen3:4b", &Load::Busy));
}

struct State {
    ai: AiSettings,
    board: Board,
    out: Commands,
    shown: bool,
    fonts: bool,
}

fn asked(s: &State) -> usize {
    let models = |c: &&Sent| matches!(c, Sent::Engine(Command::Ai(Job::Models(_))));
    s.out.iter().filter(models).count()
}

fn harness(ai: AiSettings) -> Harness<'static, State> {
    let state = State {
        ai,
        board: Board::default(),
        out: Vec::new(),
        shown: true,
        fonts: false,
    };
    // Tall enough for every section without scrolling.
    Harness::builder()
        .with_size(egui::vec2(800.0, 2400.0))
        .build_ui_state(
            |ui, s: &mut State| {
                // Named fonts work from the frame after they're installed.
                if !s.fonts {
                    crate::theme::install_fonts(ui.ctx());
                    s.fonts = true;
                    ui.ctx().request_repaint();
                } else if s.shown {
                    let live = Live {
                        board: &s.board,
                        jobs: &[],
                        room: &|p| u32::from(p.at_once),
                    };
                    models_tab(ui, &mut s.ai, Some(live), &mut s.out);
                }
            },
            state,
        )
}

fn no_models() -> AiSettings {
    AiSettings {
        presets: Vec::new(),
        tasks: Default::default(),
        ..AiSettings::default()
    }
}

#[test]
fn opening_the_tab_asks_ollama_for_its_models() {
    let mut ai = no_models();
    ai.add_preset(Provider::Ollama, "llama3:8b");
    let mut h = harness(ai);
    h.step();
    h.step();
    // This board never starts the job, so each frame asks again.
    assert!(asked(h.state()) > 0);
    let p = Provider::Ollama;
    let s = h.state_mut();
    s.board.start(&Job::Models(p));
    let list = vec!["qwen3:4b".to_owned()];
    s.board.finish(Reply::Models(p, Ok(list)));
    s.out.clear();
    h.step();
    h.step();
    assert_eq!(asked(h.state()), 0, "no refetch while the tab stays open");
    // Opened, the model says it's gone from the server.
    h.get_by_label("Ollama · llama3:8b").click();
    h.step();
    h.step();
    h.get_by_label("Refresh models");
    h.get_by_label("llama3:8b isn't on the server now; choose another.");
    h.state_mut().shown = false;
    h.step();
    h.state_mut().shown = true;
    h.step();
    assert_eq!(asked(h.state()), 1, "reopening fetches again");
}

#[test]
fn a_named_model_keeps_its_name_and_an_unnamed_one_follows_its_model() {
    let mut ai = no_models();
    let id = ai.add_preset(Provider::OpenAi, "");
    let mut p = ai.preset(id).cloned().unwrap_or_default();
    renaming(&mut p, |p| p.model = "gpt-4.1-nano".into());
    assert_eq!(p.name, "OpenAI · gpt-4.1-nano");
    renaming(&mut p, |p| p.provider = Provider::OpenRouter);
    assert_eq!(p.name, "OpenRouter · gpt-4.1-nano");
    p.name = "Fast".into();
    renaming(&mut p, |p| p.model = "gpt-4.1".into());
    assert_eq!(p.name, "Fast");
}

#[test]
fn the_first_model_added_explains_words() {
    let mut h = harness(no_models());
    h.step();
    h.step();
    // With none saved, the providers wait as tiles.
    h.get_by_label("Custom server").click();
    h.step();
    h.step();
    let ai = &h.state().ai;
    let made = ai.model(TaskId::Explain).map(|p| p.provider);
    assert_eq!(made, Some(Provider::Custom));
    // Its provider's keys show below, and it opened.
    h.get_by_label("Add");
    h.get_by_label("Try it");
}

#[test]
fn a_duplicate_takes_a_fresh_name_and_the_same_settings() {
    let mut ai = no_models();
    let id = ai.add_preset(Provider::OpenAi, "gpt-4.1-mini");
    if let Some(p) = ai.preset_mut(id) {
        p.at_once = 3;
        p.cards_per_request = 6;
    }
    let one = duplicate(&mut ai, id).and_then(|c| ai.preset(c).cloned());
    let two = duplicate(&mut ai, id).and_then(|c| ai.preset(c).cloned());
    let names = [&one, &two].map(|p| p.as_ref().map(ModelPreset::title));
    let want = ["OpenAI · gpt-4.1-mini (2)", "OpenAI · gpt-4.1-mini (3)"];
    assert_eq!(names, want.map(|n| Some(n.to_owned())));
    assert_eq!(one.map(|p| (p.at_once, p.cards_per_request)), Some((3, 6)));
}

#[test]
fn the_pills_name_every_task_a_model_runs() {
    let mut ai = no_models();
    let first = ai.add_preset(Provider::OpenAi, "");
    let local = ai.add_preset(Provider::Ollama, "llama3.2");
    ai.tasks.choose(TaskId::Explain, Some(first));
    ai.tasks.choose(TaskId::StudyJudge, Some(local));
    let summarize = Skill::Builtin(PageTask::Summarize);
    ai.tasks.skills.set_own(summarize, Some(local));
    // Tasks with none of their own fall back to the AI Dictionary's.
    let want = [
        "AI Dictionary",
        "Organize library",
        "Selection AI",
        "Study cards",
    ];
    assert_eq!(uses(&ai, first), want);
    assert_eq!(uses(&ai, local), ["Study judge", "Summarize"]);
}

#[test]
fn provider_hides_address_until_unchecked_and_spaces_add_key() {
    let mut ai = no_models();
    ai.add_preset(Provider::Gemini, "gemini-2.5-pro");
    let mut h = harness(ai);
    h.step();
    h.step();
    h.get_by_label("Google Gemini").click();
    h.step();
    h.step();
    // Default URL is checked; raw Address box stays hidden.
    let check = egui::accesskit::Role::CheckBox;
    let toggle = h.get_by_role_and_label(check, "Use default address");
    assert!(h.query_by_label("Address").is_none());
    let add = h.get_by_label("Add").rect();
    let field = h
        .get_by_role_and_label(egui::accesskit::Role::PasswordInput, "Paste an API key")
        .rect();
    assert!(
        add.height() >= 30.0,
        "Add button matches compact field height"
    );
    assert!(
        add.left() - field.right() >= 18.0,
        "Add button sits after the input box with margin"
    );
    assert!((add.center().y - field.center().y).abs() < 2.0);
    // Unchecking reveals Address while blank still falls back to default.
    toggle.click();
    h.step();
    h.step();
    assert!(h.query_all_by_label("Address").next().is_some());
    assert_eq!(
        h.state().ai.url(Provider::Gemini),
        Provider::Gemini.default_url()
    );
    // Re-checking clears any custom URL and hides Address again.
    h.state_mut().ai.gemini.url = "https://proxy.example/v1/".into();
    let toggle = h.get_by_role_and_label(check, "Use default address");
    toggle.click();
    h.step();
    h.step();
    assert!(h.state().ai.gemini.url.is_empty());
    assert!(h.query_by_label("Address").is_none());
}

#[test]
fn model_picker_filters_suggestions_and_expands_choose_menu() {
    use super::super::model_picker;

    let list: Vec<String> = [
        "gemini-2.5-pro",
        "gemini-2.5-flash",
        "gemini-2.5-flash-lite",
        "gemini-3-flash-preview",
        "gemini-2.5-pro-preview-tts",
        "gemini-2.0-flash",
        "gemini-2.0-pro",
        "gemini-1.5-pro",
        "gemini-1.5-flash",
        "gemma-3-27b",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect();
    assert_eq!(model_picker::matching(&list, "gemma"), vec!["gemma-3-27b"]);
    assert!(model_picker::matching(&list, "gemma-3-27b").is_empty());
    let flash = model_picker::matching(&list, "flash");
    assert!(flash.contains(&"gemini-2.5-flash"));
    assert!(flash.contains(&"gemini-3-flash-preview"));

    let mut ai = no_models();
    let id = ai.add_preset(Provider::Gemini, "gemini-2.5-pro");
    let mut h = harness(ai);
    h.state_mut().board.start(&Job::Models(Provider::Gemini));
    h.state_mut()
        .board
        .finish(Reply::Models(Provider::Gemini, Ok(list)));
    h.step();
    h.step();
    // Open the model editor and click Choose: focuses input & lists all.
    h.get_by_label("Google Gemini · gemini-2.5-pro").click();
    h.step();
    h.step();
    h.get_by_label("Choose").click();
    h.step();
    h.step();
    let field = h.get_by_role_and_label(egui::accesskit::Role::TextInput, "Model");
    assert!(field.is_focused(), "Choose focuses the model input");
    let first_y = h.get_by_label("gemini-2.5-pro").rect().top();
    let sixth_y = h.get_by_label("gemini-2.0-flash").rect().bottom();
    assert!(sixth_y - first_y > 100.0, "Suggestions show many rows");
    // Top suggestion starts selected; Down + Enter picks the second one.
    h.key_press(egui::Key::ArrowDown);
    h.step();
    h.key_press(egui::Key::Enter);
    h.step();
    h.step();
    assert_eq!(
        h.state().ai.preset(id).map(|p| p.model.as_str()),
        Some("gemini-2.5-flash")
    );
    // Typing a partial model hides the missing-model error.
    if let Some(p) = h.state_mut().ai.preset_mut(id) {
        p.model = "gemma".into();
    }
    let field = h.get_by_role_and_label(egui::accesskit::Role::TextInput, "Model");
    field.click();
    h.step();
    h.step();
    let gone = "gemma isn't on the server now; choose another.";
    assert!(h.query_by_label(gone).is_none());
    h.get_by_label("gemma-3-27b").click();
    h.step();
    h.step();
    assert_eq!(
        h.state().ai.preset(id).map(|p| p.model.as_str()),
        Some("gemma-3-27b")
    );
}
