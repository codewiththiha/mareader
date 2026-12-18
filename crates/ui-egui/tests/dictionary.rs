//! Look up, the Dictionary page and Settings over fixture packs.

mod settings;
mod window_and_voices;

use std::path::Path;

use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT as _, Queryable as _};
use mareader_dict::{PACKS, State, build, db_file};
use mareader_engine::command::Command;
use mareader_engine::route::Route;
use mareader_engine::settings::Tab;
use mareader_settings::{Bar, DictionaryOpens};
use mareader_ui_egui::MareaderApp;
use mareader_ui_egui::dict::card::PURSUE;
use mareader_ui_egui::dict::page::LABEL;
use mareader_ui_egui::dict::window::{CLOSE, EXPAND, MINIMIZE, RESTORE};
use mareader_ui_egui::park::PEEK;
use mareader_ui_egui::settings_window::{ALL_LANGUAGES, MORE_LANGUAGES};
use mareader_ui_egui::ui_command::{Sent, UiCommand};

use crate::common::{click_at, select_text};

pub(crate) type H = Harness<'static, MareaderApp>;

/// A folder holding the Burmese and French packs, converted.
pub(crate) fn shelf() -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("a temporary folder");
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../dict/tests/fixtures");
    for (file, id) in [
        ("en-my.parquet", "mcfnlp-en-my"),
        ("en-fr.parquet", "wiktionary-en-fr"),
    ] {
        let pack = PACKS.iter().find(|p| p.id == id).expect("a pack on offer");
        build(&fixtures.join(file), &db_file(dir.path(), pack)).expect("a fixture converts");
    }
    dir
}

/// The folder's packs with the Russian one beside them.
pub(crate) fn russian_shelf() -> tempfile::TempDir {
    let dir = shelf();
    let pack = PACKS
        .iter()
        .find(|p| p.id == "wiktionary-en-ru")
        .expect("the Russian pack is offered");
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../dict/tests/fixtures");
    build(&fixtures.join("en-ru.parquet"), &db_file(dir.path(), pack))
        .expect("the Russian fixture converts");
    dir
}

pub(crate) fn reader(dir: &Path) -> H {
    let mut app = MareaderApp::default();
    let path = dir.to_string_lossy().into_owned();
    for (k, v) in [
        ("workers", "0"),
        ("animations", "false"),
        ("dictionaries", path.as_str()),
        ("pdf", "sample:5"),
    ] {
        app.set_option(k, v).expect("a known option");
    }
    let mut h = Harness::builder()
        .allow_missing_glyphs()
        .with_size(egui::vec2(1000.0, 800.0))
        .with_step_dt(1.0 / 60.0)
        .with_max_steps(200)
        .build_eframe(|_| app);
    h.run_steps(3);
    h.run();
    h
}

/// A reader with motion on, so entrances and exits are visible frame to frame.
fn moving_reader(dir: &Path) -> H {
    let mut h = reader(dir);
    let mut s = h.state().settings().clone();
    s.motion.enabled = true;
    let set = Sent::Engine(Command::SetSettings(Box::new(s)));
    h.state_mut().queue(set);
    h.run();
    h
}

#[test]
fn the_pickers_search_field_leaves_rather_than_vanishing() {
    let dir = shelf();
    let mut h = moving_reader(dir.path());
    let page = h.state_mut().set_option("dict_page", "quick");
    page.expect("a known option");
    h.run_steps(30);
    h.get_by_label("Dictionary to search").click();
    h.run();
    h.event(egui::Event::Text("bur".into()));
    h.run();
    let field = |h: &H| h.query_by_label("Find a dictionary").is_some();
    assert!(field(&h), "typing brings the search field up");
    h.key_press(egui::Key::Escape);
    h.run_steps(1);
    assert!(field(&h), "shut, the field is still drawn on its way out");
    h.run_steps(30);
    assert!(!field(&h), "and is gone once its exit is spent");
}

/// Settings › Dictionary › Full page: the reader opens the page.
fn full_page(h: &mut H) {
    let mut s = h.state().settings().clone();
    s.dictionary.opens = DictionaryOpens::Page;
    h.state_mut()
        .queue(Sent::Engine(Command::SetSettings(Box::new(s))));
    h.run();
}

fn window_open(h: &H) -> (bool, bool) {
    let w = &h.state().settings().dictionary.window;
    (w.open, w.minimized)
}

/// Presses at `from`, moves by `by` in steps, and lets go.
fn drag(h: &mut H, from: egui::Pos2, by: egui::Vec2) {
    let button = |pos, pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    h.hover_at(from);
    h.run_steps(2);
    h.event(button(from, true));
    h.run_steps(2);
    for i in 1..=6 {
        h.hover_at(from + by * (i as f32 / 6.0));
        h.run_steps(1);
    }
    h.event(button(from + by, false));
    h.run_steps(3);
}

/// The window, English → French, searching "light" in `voice`; `others`
/// lends other languages' voices.
fn light_in(dir: &Path, (engine, voice): (&str, Option<&str>), others: bool) -> H {
    let mut h = reader(dir);
    let mut s = h.state().settings().clone();
    s.read_aloud.engine = engine.into();
    if let Some(voice) = voice {
        s.read_aloud.voices.insert(engine.into(), voice.into());
    }
    (s.dictionary.pair, s.dictionary.to) = (true, Some("fr".into()));
    s.dictionary.other_voices = others;
    h.state_mut()
        .queue(Sent::Engine(Command::SetSettings(Box::new(s))));
    h.run();
    h.state_mut()
        .set_option("dict_window", "light")
        .expect("a known option");
    h.run_steps(30);
    assert!(h.query_all_by_label_contains("lumière").count() >= 1);
    h
}

fn says_in(engine: &str, voice: Option<&str>) -> usize {
    let dir = shelf();
    let h = light_in(dir.path(), (engine, voice), false);
    h.query_all_by_label(mareader_ui_egui::read_aloud::SAY)
        .count()
}

/// A voice models folder with Kokoro's English voice, its files stand-ins.
fn kokoro_here() -> tempfile::TempDir {
    use mareader_speech::KOKORO;
    let dir = tempfile::tempdir().expect("a temporary folder");
    let build = KOKORO.builds.first().map(|b| b.files()).unwrap_or_default();
    let voice = KOKORO
        .voice("af_heart")
        .map(|v| v.files())
        .unwrap_or_default();
    for f in KOKORO.core().into_iter().chain(build).chain(voice) {
        let path = dir.path().join(KOKORO.id).join(f.path);
        std::fs::create_dir_all(path.parent().expect("a folder")).expect("made");
        let file = std::fs::File::create(&path).expect("a stand-in file");
        file.set_len(f.bytes).expect("its size");
    }
    dir
}

/// Counts who can be said in a system-like engine, before any voice spoke.
fn sayable(others: bool) -> usize {
    use mareader_ui_egui::read_aloud::SAY;
    let dir = shelf();
    let mut h = light_in(dir.path(), ("silent", None), others);
    let before = h.query_all_by_label(SAY).count();
    // Listed once, the voices stay known frames later.
    h.run_steps(5);
    assert_eq!(h.query_all_by_label(SAY).count(), before);
    before
}

#[test]
fn look_up_answers_from_the_packs_in_the_default_language() {
    let dir = shelf();
    let mut h = reader(dir.path());
    select_text(&mut h, "quick");
    h.get_by_label("Look up").click();
    h.run();
    let pane = h.state().active_pane();
    assert!(h.state().documents().selection(pane).is_none());
    let dict = h.state().dict();
    assert_eq!(dict.card_word(), Some("quick"));
    // No default yet: the first language other than English.
    assert_eq!(dict.card_answers(), Some(vec!["မြန်သော".to_owned()]));
    h.get_by_label("English → Burmese");
    // The card points at its words from beside them, never over them.
    let (card, at) = h.state().dict().card_place().expect("a drawn card");
    assert!(!card.intersects(at), "{card:?} covers {at:?}");
    assert!(card.top() >= at.bottom() || card.bottom() <= at.top());
    h.key_press(egui::Key::Escape);
    h.run();
    assert_eq!(h.state().dict().card_word(), None);

    let mut s = h.state().settings().clone();
    s.dictionary.default_lang = Some("fr".into());
    h.state_mut()
        .queue(Sent::Engine(Command::SetSettings(Box::new(s))));
    select_text(&mut h, "quick brown");
    h.get_by_label("Look up").click();
    h.run();
    let dict = h.state().dict();
    assert_eq!(dict.card_word(), Some("quick brown"));
    assert_eq!(dict.card_answers(), Some(Vec::new()));
    h.get_by_label("No entry for “quick brown”.");
}

#[test]
fn without_packs_the_card_leads_to_settings() {
    let empty = tempfile::tempdir().expect("a temporary folder");
    let mut h = reader(empty.path());
    select_text(&mut h, "fox");
    h.get_by_label("Look up").click();
    h.run();
    h.get_by_label("No dictionary is downloaded.");
    h.get_by_label("Get dictionaries…").click();
    h.run();
    h.get_by_label("Language packs");
    h.get_by_label(ALL_LANGUAGES);
    h.get_by_label("Download English → Burmese");
}

#[test]
fn the_tab_lists_packs_and_removes_one() {
    let dir = shelf();
    let mut h = reader(dir.path());
    h.state_mut()
        .queue(Sent::Engine(Command::OpenSettings(Tab::Dictionary)));
    h.run();
    // Packs on this device show; the rest wait in a fold.
    assert!(h.query_by_label("Download English → Japanese").is_none());
    h.get_by_label(MORE_LANGUAGES).click();
    h.run();
    h.get_by_label("Download English → Japanese");
    h.get_by_label("Download English → Korean");
    h.get_by_label("Download English → Russian");
    h.get_by_label("Remove English → French").click();
    h.run();
    let fr = PACKS
        .iter()
        .find(|p| p.id == "wiktionary-en-fr")
        .expect("French");
    assert_eq!(*h.state().dict().state(fr), State::Absent);
    h.get_by_label("Download English → French");
    h.get_by_label("Default language");
}

#[test]
fn the_panel_searches_every_pack_as_typed() {
    let dir = shelf();
    let mut h = reader(dir.path());
    h.state_mut()
        .set_option("dict_page", "show")
        .expect("a known option");
    h.run();
    assert_eq!(h.state().route(), Route::Dictionary);
    // Focused first, as a click does, then typed into.
    h.get_by_label(LABEL).click();
    h.run();
    h.get_by_label(LABEL).type_text("ight");
    // The debounce passes, then the reply lands.
    h.run_steps(30);
    // Each answer shows in its row, and the chosen one in full.
    assert!(h.query_all_by_label_contains("lumière").count() >= 1);
    assert!(h.query_all_by_label_contains("အလင်း").count() >= 1);
}

/// Russian writes the stress over the vowel and a reader typing it does
/// not; the word typed must still be the word found, and read as Russian.
#[test]
fn a_russian_word_typed_without_its_stress_is_found() {
    let dir = russian_shelf();
    let mut h = reader(dir.path());
    h.state_mut()
        .set_option("dict_page", "show")
        .expect("a known option");
    h.run();
    h.get_by_label(LABEL).click();
    h.run();
    h.get_by_label(LABEL).type_text("вода");
    h.run_steps(30);
    assert!(h.query_all_by_label_contains("water").count() >= 1);
    let answers: Vec<String> = h
        .query_all_by_label_contains("вода")
        .map(|n| n.accesskit_node().label().unwrap_or_default())
        .collect();
    assert!(
        answers.iter().any(|a| a.contains("вода\u{301}")),
        "the pack's own spelling shows: {answers:?}"
    );
}

#[test]
fn the_shortcut_opens_the_page_and_escape_only_clears_it() {
    let dir = shelf();
    let mut h = reader(dir.path());
    full_page(&mut h);
    let keys = egui::Modifiers::COMMAND | egui::Modifiers::SHIFT;
    h.key_press_modifiers(keys, egui::Key::D);
    h.run();
    assert_eq!(h.state().route(), Route::Dictionary);
    // Cmd+D's bookmark never rode along with the Shift.
    assert!(!h.get_by_label("Back").accesskit_node().is_disabled());
    h.get_by_label(LABEL).type_text("quick");
    h.run_steps(30);
    h.key_press(egui::Key::Escape);
    h.run();
    assert_eq!(h.state().dict().page_text(), "", "Escape clears first");
    assert_eq!(h.state().route(), Route::Dictionary);
    h.key_press(egui::Key::Escape);
    h.run();
    assert_eq!(
        h.state().route(),
        Route::Dictionary,
        "Escape never goes back by itself"
    );
}

#[test]
fn the_page_bar_opens_its_settings_and_keeps_a_pin() {
    let dir = shelf();
    let mut h = reader(dir.path());
    // The reader's button opens the floating window; this is the page.
    h.state_mut()
        .set_option("dict_page", "show")
        .expect("a known option");
    h.run();
    assert_eq!(h.state().route(), Route::Dictionary);
    h.get_by_label("Settings").click();
    h.run();
    let window = h.state().settings_window();
    assert!(window.is_open());
    assert_eq!(window.tab(), Tab::Dictionary);
    assert_eq!(h.query_all_by_label("Layout").count(), 0, "a reading tab");
    h.state_mut().queue(Sent::Ui(UiCommand::CloseSettings));
    h.run();
    assert!(h.state().pinned(), "the page starts pinned");
    let field_top = |h: &H| h.state().dict().page_field().map(|r| r.top());
    let below_bar = field_top(&h).expect("the field shows");
    assert!(below_bar > 48.0, "pinned, the page starts under the bar");
    h.get_by_label("Dictionary options").click();
    h.run();
    h.get_by_label("Keep title bar shown").click();
    h.run();
    assert!(!h.state().pinned());
    let pins = &h.state().settings().chrome;
    assert!(!pins.pinned(Bar::Dictionary) && pins.pinned(Bar::Library));
    // A press on the page shuts the menu; the pointer gone, the bar hides.
    let away = egui::pos2(500.0, 600.0);
    h.hover_at(away);
    for pressed in [true, false] {
        h.event(egui::Event::PointerButton {
            pos: away,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        });
    }
    h.run_steps(60);
    assert!(!h.state().bar_shown(), "unpinned, it hides");
    let risen = field_top(&h).expect("the field shows");
    assert!(risen < below_bar - 40.0, "the page takes the bar's room");
    // Over the field, the bar stays away; above it, the bar comes.
    h.hover_at(egui::pos2(500.0, risen + 10.0));
    h.run_steps(8);
    assert!(!h.state().bar_shown(), "the field keeps it away");
    h.hover_at(egui::pos2(500.0, 5.0));
    h.run_steps(8);
    assert!(h.state().bar_shown(), "the top edge brings it back");
}

#[test]
fn from_the_library_the_page_returns_to_the_library() {
    let dir = shelf();
    let mut h = reader(dir.path());
    h.state_mut().queue(Sent::Ui(UiCommand::ShowLibrary));
    h.run();
    h.get_by_label("Dictionary").click();
    h.run();
    assert_eq!(h.state().route(), Route::Dictionary);
    h.get_by_label("Back").click();
    h.run();
    assert_eq!(h.state().route(), Route::Library);
    // The page's Library button goes there from the reader's side too.
    h.state_mut().queue(Sent::Ui(UiCommand::ShowLibrary));
    h.run();
    full_page(&mut h);
    h.state_mut().queue(Sent::Ui(UiCommand::ShowDictionary));
    h.run();
    h.get_by_label("Library").click();
    h.run();
    assert_eq!(h.state().route(), Route::Library);
}

#[test]
fn arrows_pick_a_result_and_enter_keeps_the_search() {
    let dir = shelf();
    let mut h = reader(dir.path());
    h.state_mut()
        .set_option("dict_page", "ight")
        .expect("a known option");
    h.run_steps(30);
    h.key_press(egui::Key::ArrowDown);
    h.key_press(egui::Key::Enter);
    h.run();
    let recent = &h.state().settings().dictionary.recent;
    assert_eq!(recent, &["ight".to_owned()]);
    // Cleared, the page offers it again; a click searches it.
    h.key_press(egui::Key::Escape);
    h.run();
    h.get_by_label("Recent");
    h.get_by_label("ight").click();
    h.run();
    assert_eq!(h.state().dict().page_text(), "ight");
}

#[test]
fn an_answer_can_be_looked_up_in_turn() {
    let dir = shelf();
    let mut h = reader(dir.path());
    let mut s = h.state().settings().clone();
    s.dictionary.langs = vec!["wiktionary-en-fr".into()];
    h.state_mut()
        .queue(Sent::Engine(Command::SetSettings(Box::new(s))));
    h.state_mut()
        .set_option("dict_page", "light")
        .expect("a known option");
    h.run_steps(30);
    h.get_by_label_contains("Look up “").click();
    h.run();
    let text = h.state().dict().page_text().to_owned();
    assert!(!text.is_empty() && text != "light", "{text}");
}

#[test]
fn in_the_reader_the_button_floats_a_window_that_folds_and_closes() {
    let dir = shelf();
    let mut h = reader(dir.path());
    // As the bar's Dictionary button sends.
    h.state_mut().queue(Sent::Ui(UiCommand::ShowDictionary));
    h.run();
    assert_eq!(h.state().route(), Route::Reader, "the book stays");
    assert_eq!(window_open(&h), (true, false));
    h.get_by_label(LABEL).type_text("ight");
    h.run_steps(30);
    assert!(h.query_all_by_label_contains("lumière").count() >= 1);
    h.get_by_label(MINIMIZE).click();
    h.run();
    assert_eq!(window_open(&h), (true, true));
    assert!(h.query_by_label(LABEL).is_none(), "folded to a pill");
    // The pill names the word last searched.
    h.get_by_label("ight");
    h.get_by_label(RESTORE).click();
    h.run();
    assert_eq!(window_open(&h), (true, false));
    h.get_by_label(CLOSE).click();
    h.run();
    assert_eq!(window_open(&h), (false, false));
    // The shortcut brings it back, its field ready for typing.
    let keys = egui::Modifiers::COMMAND | egui::Modifiers::SHIFT;
    h.key_press_modifiers(keys, egui::Key::D);
    h.run();
    assert_eq!(window_open(&h), (true, false));
    assert!(h.state().dict().typing(), "the field has the keys");
}
