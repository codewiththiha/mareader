//! Floating dictionary window, pill parking, and spoken entries.

use egui_kittest::kittest::Queryable as _;

use super::*;

#[test]
fn the_window_moves_and_resizes_and_remembers_where() {
    let dir = shelf();
    let mut h = reader(dir.path());
    h.state_mut()
        .set_option("dict_window", "show")
        .expect("a known option");
    h.run();
    let at = h.state().dict().window_rect().expect("a drawn window");
    drag(
        &mut h,
        at.left_top() + egui::vec2(60.0, 18.0),
        egui::vec2(-200.0, 40.0),
    );
    let moved = h.state().dict().window_rect().expect("still drawn");
    assert!(
        (moved.left() - (at.left() - 200.0)).abs() < 2.0,
        "{moved:?}"
    );
    assert!((moved.top() - (at.top() + 40.0)).abs() < 2.0, "{moved:?}");
    let saved = h.state().settings().dictionary.window.rect;
    assert_eq!(saved.map(|r| r[0].round()), Some(moved.left().round()));
    drag(
        &mut h,
        moved.right_bottom() - egui::vec2(3.0, 3.0),
        egui::vec2(60.0, -100.0),
    );
    let sized = h.state().dict().window_rect().expect("still drawn");
    assert!(
        (sized.width() - (moved.width() + 60.0)).abs() < 2.0,
        "{sized:?}"
    );
    assert!(
        (sized.height() - (moved.height() - 100.0)).abs() < 2.0,
        "{sized:?}"
    );
    assert_eq!(sized.left_top(), moved.left_top(), "the far corner held");
}

#[test]
fn dragging_past_a_side_peeks_the_dictionary_itself() {
    let dir = shelf();
    let mut h = reader(dir.path());
    h.state_mut()
        .set_option("dict_window", "show")
        .expect("a known option");
    h.run_steps(30);
    let at = h.state().dict().window_rect().expect("a drawn window");
    let size = at.size();
    let by = egui::vec2(-at.left() - at.width() * 0.5 - 8.0, 0.0);
    drag(&mut h, at.left_top() + egui::vec2(60.0, 18.0), by);
    h.run_steps(30);

    let tucked = h.state().dict().window_rect().expect("still drawn");
    let exposed = h.state().dict().window_cover().expect("visible edge");
    assert_eq!(tucked.size(), size, "the original shape stays whole");
    assert!(
        tucked.left() < 0.0,
        "it rests beyond the left edge: {tucked:?}"
    );
    assert!((exposed.width() - PEEK).abs() < 1.0, "{exposed:?}");
    assert!(h.query_by_label("Show the dictionary").is_some());
    assert!(h.query_by_label(CLOSE).is_some(), "controls stay visible");

    h.hover_at(exposed.center());
    h.run_steps(20);
    let lifted = h.state().dict().window_cover().expect("the lifted edge");
    assert!(lifted.width() > exposed.width() + 5.0, "{lifted:?}");
    h.hover_at(egui::pos2(450.0, 50.0));
    h.run_steps(20);
    let settled = h.state().dict().window_cover().expect("the settled edge");
    assert!((settled.width() - PEEK).abs() < 1.0, "{settled:?}");

    click_at(&mut h, settled.center());
    h.run_steps(30);
    let restored = h.state().dict().window_rect().expect("restored window");
    assert_eq!(restored.size(), size);
    assert!(restored.left() >= 0.0, "{restored:?}");
    assert!(h.query_by_label(MINIMIZE).is_some(), "controls return");
}

#[test]
fn a_dictionary_edge_tab_names_the_word_and_restores_the_window() {
    let dir = shelf();
    let mut h = reader(dir.path());
    h.state_mut()
        .set_option("set", "workspace.edge_parking:\"tab\"")
        .expect("tab parking setting");
    h.state_mut()
        .set_option("dict_window", "light")
        .expect("dictionary window");
    h.run_steps(30);
    let at = h.state().dict().window_rect().expect("window");
    let by = egui::vec2(-at.left() - at.width() * 0.5 - 8.0, 0.0);
    drag(&mut h, at.left_top() + egui::vec2(60.0, 18.0), by);
    h.run_steps(30);
    assert!(h.query_by_label("Restore dictionary: light").is_some());
    h.key_press(egui::Key::F6);
    h.run_steps(2);
    assert!(
        h.ctx
            .memory(|m| m.has_focus(egui::Id::unique("dict-edge-tab-button")))
    );
    h.key_press(egui::Key::Enter);
    h.run_steps(30);
    assert!(h.query_by_label(MINIMIZE).is_some());
}

#[test]
fn disabling_edge_parking_keeps_the_dictionary_on_screen() {
    let dir = shelf();
    let mut h = reader(dir.path());
    h.state_mut()
        .set_option("set", "workspace.edge_parking:\"off\"")
        .expect("disabled parking setting");
    h.state_mut()
        .set_option("dict_window", "show")
        .expect("dictionary window");
    h.run_steps(30);
    let at = h.state().dict().window_rect().expect("window");
    let by = egui::vec2(-at.left() - at.width() * 0.5 - 8.0, 0.0);
    drag(&mut h, at.left_top() + egui::vec2(60.0, 18.0), by);
    h.run_steps(30);
    let rect = h.state().dict().window_rect().expect("window");
    assert!(rect.left() >= 0.0, "{rect:?}");
    assert!(h.query_by_label(MINIMIZE).is_some());
}

#[test]
fn open_as_a_page_carries_the_search_over() {
    let dir = shelf();
    let mut h = reader(dir.path());
    h.state_mut()
        .set_option("dict_window", "ight")
        .expect("a known option");
    h.run_steps(30);
    h.get_by_label(EXPAND).click();
    h.run();
    assert_eq!(h.state().route(), Route::Dictionary);
    assert_eq!(h.state().dict().page_text(), "ight");
    assert_eq!(window_open(&h), (false, false));
}

#[test]
fn escape_in_the_window_clears_then_closes() {
    let dir = shelf();
    let mut h = reader(dir.path());
    h.state_mut()
        .set_option("dict_window", "quick")
        .expect("a known option");
    h.run_steps(30);
    h.key_press(egui::Key::Escape);
    h.run();
    assert_eq!(h.state().dict().page_text(), "");
    assert_eq!(window_open(&h), (true, false));
    h.key_press(egui::Key::Escape);
    h.run();
    assert_eq!(window_open(&h), (false, false));
}

#[test]
fn the_tab_chooses_how_the_reader_opens_it() {
    let dir = shelf();
    let mut h = reader(dir.path());
    h.state_mut()
        .queue(Sent::Engine(Command::OpenSettings(Tab::Dictionary)));
    h.run();
    h.get_by_label("Full page").click();
    h.run();
    let opens = h.state().settings().dictionary.opens;
    assert_eq!(opens, DictionaryOpens::Page);
}

#[test]
fn a_look_up_fills_the_open_window_and_keeps_the_selection() {
    let dir = shelf();
    let mut h = reader(dir.path());
    h.state_mut()
        .set_option("dict_window", "show")
        .expect("a known option");
    h.run();
    h.get_by_label(MINIMIZE).click();
    h.run();
    select_text(&mut h, "quick");
    h.get_by_label("Look up").click();
    h.run();
    assert_eq!(window_open(&h), (true, false), "a folded window comes back");
    let dict = h.state().dict();
    assert_eq!(dict.page_text(), "quick");
    assert_eq!(dict.card_word(), None, "no card over the page");
    assert!(!dict.typing(), "the reader keeps the keys");
    let pane = h.state().active_pane();
    assert!(h.state().documents().selection(pane).is_some());
}

#[test]
fn the_card_carries_its_word_into_the_window_or_the_page() {
    let dir = shelf();
    let mut h = reader(dir.path());
    select_text(&mut h, "quick");
    h.get_by_label("Look up").click();
    h.run();
    h.get_by_label(PURSUE).click();
    h.run();
    assert_eq!(window_open(&h), (true, false));
    assert_eq!(h.state().dict().card_word(), None);
    assert_eq!(h.state().dict().page_text(), "quick");
    assert!(h.state().dict().typing(), "ready to search on");

    h.get_by_label(CLOSE).click();
    let mut s = h.state().settings().clone();
    s.dictionary.opens = DictionaryOpens::Page;
    h.state_mut()
        .queue(Sent::Engine(Command::SetSettings(Box::new(s))));
    select_text(&mut h, "brown");
    h.get_by_label("Look up").click();
    h.run();
    h.get_by_label(PURSUE).click();
    h.run();
    assert_eq!(h.state().route(), Route::Dictionary);
    assert_eq!(h.state().dict().page_text(), "brown");
}

#[test]
fn the_shortcut_gives_an_idle_window_the_keys_then_closes_it() {
    let dir = shelf();
    let mut h = reader(dir.path());
    let keys = egui::Modifiers::COMMAND | egui::Modifiers::SHIFT;
    h.key_press_modifiers(keys, egui::Key::D);
    h.run();
    assert!(h.state().dict().typing());
    h.ctx.memory_mut(|m| m.stop_text_input());
    h.run();
    assert!(!h.state().dict().typing());
    h.key_press_modifiers(keys, egui::Key::D);
    h.run();
    assert_eq!(window_open(&h), (true, false), "fetched, not closed");
    assert!(h.state().dict().typing());
    h.key_press_modifiers(keys, egui::Key::D);
    h.run();
    assert_eq!(window_open(&h), (false, false));
}

#[test]
fn the_pill_goes_anywhere_and_unfolds_onto_the_stage() {
    let dir = shelf();
    let mut h = reader(dir.path());
    h.state_mut()
        .set_option("dict_window", "ight")
        .expect("a known option");
    h.run_steps(30);
    h.get_by_label(MINIMIZE).click();
    h.run();
    let pill = h.state().dict().window_rect().expect("a pill");
    assert!(pill.height() < 60.0, "{pill:?}");
    drag(
        &mut h,
        pill.center(),
        egui::pos2(960.0, 795.0) - pill.center(),
    );
    let pill = h.state().dict().window_rect().expect("a pill");
    assert!(pill.right() > 975.0 && pill.bottom() > 735.0, "{pill:?}");
    assert!(
        pill.bottom() <= 800.0 - 40.0,
        "clear of the page bar: {pill:?}"
    );
    h.get_by_label(RESTORE).click();
    h.run();
    let open = h.state().dict().window_rect().expect("a window");
    assert!(open.height() >= 240.0, "{open:?}");
    assert!(open.right() <= 1000.0 && open.bottom() <= 800.0, "{open:?}");
    assert!(
        (open.right() - pill.right()).abs() < 1.0,
        "{open:?} {pill:?}"
    );
    assert!(
        (open.bottom() - pill.bottom()).abs() < 1.0,
        "{open:?} {pill:?}"
    );
}

#[test]
fn a_bridge_names_english_and_each_answer_its_word() {
    let dir = shelf();
    let mut h = reader(dir.path());
    let mut s = h.state().settings().dictionary.clone();
    (s.pair, s.from, s.to) = (true, Some("fr".into()), Some("my".into()));
    h.state_mut()
        .queue(Sent::Engine(Command::SetDictionary(Box::new(s))));
    h.run();
    h.state_mut()
        .set_option("dict_page", "lumière")
        .expect("a known option");
    h.run_steps(30);
    h.get_by_label("via English");
    assert!(h.query_all_by_label("via light").count() >= 1);
}

#[test]
fn the_card_says_its_word_in_the_reading_voice() {
    use mareader_ui_egui::read_aloud::SAY;
    let dir = shelf();
    let mut h = reader(dir.path());
    let mut s = h.state().settings().clone();
    s.read_aloud.engine = "silent".into();
    h.state_mut()
        .queue(Sent::Engine(Command::SetSettings(Box::new(s))));
    h.run();
    select_text(&mut h, "quick");
    h.get_by_label("Look up").click();
    h.run();
    assert_eq!(h.state().read_aloud().words_said(), 0);
    h.get_by_label(SAY).click();
    h.run_steps(3);
    assert_eq!(h.state().read_aloud().words_said(), 1);
    h.run();
    assert_eq!(h.state().read_aloud().saying(), None, "the word ends");
    assert_eq!(
        h.state().dict().card_word(),
        Some("quick"),
        "the card stays"
    );
}

#[test]
fn near_matches_can_be_left_off_the_card() {
    let dir = shelf();
    let mut h = reader(dir.path());
    select_text(&mut h, "quic");
    h.get_by_label("Look up").click();
    h.run();
    let near = h.state().dict().card_answers().unwrap_or_default();
    assert!(!near.is_empty(), "the card offers the nearest entries");
    h.key_press(egui::Key::Escape);
    h.run();
    h.state_mut()
        .queue(Sent::Engine(Command::OpenSettings(Tab::Dictionary)));
    h.run();
    let switch = h.get_by_role_and_label(Role::CheckBox, "Show near matches");
    switch.scroll_to_me();
    h.run();
    h.get_by_role_and_label(Role::CheckBox, "Show near matches")
        .click();
    h.run();
    assert!(!h.state().settings().dictionary.near);
    h.state_mut().queue(Sent::Ui(UiCommand::CloseSettings));
    h.run();
    select_text(&mut h, "quic");
    h.get_by_label("Look up").click();
    h.run();
    assert_eq!(h.state().dict().card_answers(), Some(Vec::new()));
}

#[test]
fn only_words_the_voice_speaks_can_be_said() {
    assert_eq!(says_in("silent", None), 1);
    assert_eq!(says_in("kokoro", Some("ff_siwis")), 2);
}

#[test]
fn another_languages_voice_says_its_words() {
    assert_eq!(sayable(true), 3);
    assert_eq!(sayable(false), 1);
}

#[test]
fn a_missing_voice_offers_its_download_and_reveals_it() {
    use mareader_speech::KOKORO;
    use mareader_ui_egui::settings_window::{fold_open, voice_fold};
    const OFFER: &str = "Get a French voice to hear these";
    let dir = shelf();
    let models = kokoro_here();
    let path = models.path().to_string_lossy().into_owned();
    let mut h = light_in(dir.path(), ("kokoro", Some("af_heart")), true);
    assert_eq!(h.query_all_by_label(OFFER).count(), 0, "not without Kokoro");
    h.state_mut()
        .set_option("voice_models", &path)
        .expect("a known option");
    h.run_steps(5);
    assert_eq!(
        h.query_all_by_label(mareader_ui_egui::read_aloud::SAY)
            .count(),
        1
    );
    assert_eq!(h.query_all_by_label(OFFER).count(), 1);
    let fold = voice_fold(&KOKORO, "fr-FR");
    assert!(!fold_open(&h.ctx, fold));
    h.get_by_label(OFFER).click();
    h.run();
    h.run_steps(5);
    assert_eq!(h.state().settings_window().tab(), Tab::Model(&KOKORO));
    assert!(fold_open(&h.ctx, fold), "the French voices unfold");
}

#[test]
fn dictionary_window_parked_on_the_bed_keeps_clear_of_a_toast() {
    let dir = shelf();
    let mut h = reader(dir.path());
    h.state_mut().set_option("dict_window", "show").unwrap();
    h.run();
    let at = h.state().dict().window_rect().expect("a drawn window");
    let stage = h.state().pane_rects()[0].1;
    let bed = mareader_ui_egui::toast::bed(stage, 0.0, true);
    // Park the window across the toast bed so one must move aside.
    drag(
        &mut h,
        at.left_top() + egui::vec2(60.0, 18.0),
        bed.center() - at.center(),
    );
    let corner = h.state().dict().window_rect().expect("moved over the bed");
    h.state_mut().set_option("toast", "Saved").unwrap();
    h.run_steps(20);
    let after = h.state().dict().window_rect().expect("still drawn");
    let toast = h.get_by_label("Saved").rect();
    assert!(
        !after.intersects(toast),
        "the window and toast never cover: {after:?} {toast:?}"
    );
    h.state_mut().queue(Sent::Ui(UiCommand::ClearToasts));
    h.run_steps(30);
    let back = h.state().dict().window_rect().expect("restored");
    assert!(
        (back.left() - corner.left()).abs() < 2.0,
        "restored to corner"
    );
}

#[test]
fn user_dragging_dictionary_window_into_toast_clears_it() {
    let dir = shelf();
    let mut h = reader(dir.path());
    h.state_mut().set_option("toast", "Exported").unwrap();
    h.state_mut().set_option("dict_window", "show").unwrap();
    h.run_steps(4);
    assert_eq!(h.state().toasts().0.len(), 1, "toast is up");
    let at = h.state().dict().window_rect().expect("a drawn window");
    let toast = h.get_by_label("Exported").rect();
    let grab_at = at.left_top() + egui::vec2(60.0, 18.0);
    drag(&mut h, grab_at, toast.center() - grab_at);
    h.run_steps(4);
    assert_eq!(
        h.state().toasts().0.len(),
        0,
        "manual conflict sends toast away"
    );
}
