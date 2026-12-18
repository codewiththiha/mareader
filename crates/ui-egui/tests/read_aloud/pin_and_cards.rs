//! Pinned start marker, off-page player card, and replaced books.

use egui_kittest::kittest::Queryable as _;

use super::*;
use crate::common::Dials;

#[test]
fn each_voice_says_a_line_in_itself() {
    let mut h = voice_settings(1);
    press(&mut h, "Voices");
    h.run_steps(2);
    press(&mut h, "Preview Quiet");
    h.run_steps(1);
    let booth = &h.state().read_aloud().booth;
    assert_eq!(booth.samples(), 1);
    assert_eq!(booth.trying_voice(), Some("quiet-en"));
    assert_eq!(h.state().settings().read_aloud.voice(), None);
    step_until(&mut h, |h| !h.state().read_aloud().booth.trying());
    h.run_steps(1);
    let _ = h.get_by_label("Preview Quiet");
}

#[test]
fn a_preview_says_a_line_and_the_book_waits() {
    let mut h = voice_settings(1);
    start(&mut h, ReadFrom::default());
    assert!(h.state().read_aloud().playing());
    press(&mut h, "Preview");
    h.run_steps(1);
    assert_eq!(h.state().read_aloud().booth.samples(), 1);
    assert!(!h.state().read_aloud().playing(), "the book pauses");
    step_until(&mut h, |h| !h.state().read_aloud().booth.trying());
    let _ = h.get_by_label("Preview");
    h.state_mut().queue(Sent::Ui(UiCommand::CloseSettings));
    h.run_steps(2);
    assert!(
        !h.state().read_aloud().booth.is_open(),
        "closing lets it go"
    );
}

#[test]
fn the_shortcut_starts_reading_then_pauses_it() {
    let mut h = reader(3);
    let keys = egui::Modifiers::COMMAND | egui::Modifiers::SHIFT;
    h.key_press_modifiers(keys, egui::Key::U);
    step_until(&mut h, |h| lit(h).is_some());
    assert!(h.state().read_aloud().playing());
    h.key_press_modifiers(keys, egui::Key::U);
    h.run_steps(1);
    assert!(!h.state().read_aloud().playing(), "the same keys pause");
    step_until(&mut h, |h| lit(h).is_some());
    assert!(lit(&h).is_some(), "paused, it stays lit");
    assert!(!h.state().read_aloud().playing(), "and stays paused");
}

#[test]
fn a_book_set_in_new_type_reads_on_from_the_same_sentence() {
    let mut app = MareaderApp::default();
    app.set_option("workers", "0").ok();
    app.set_option("epub", "sample:3").ok();
    app.set_option("set", "read_aloud.engine:\"silent\"").ok();
    let mut h = Harness::builder()
        .allow_missing_glyphs()
        .with_size(egui::vec2(900.0, 700.0))
        .with_step_dt(1.0 / 60.0)
        .with_max_steps(400)
        .build_eframe(|_| app);
    h.run_steps(3);
    h.run();
    let pane = h.state().active_pane();
    let from = ReadFrom {
        anchor: None,
        at: Some(Spot { page: 1, char: 0 }),
        until: None,
    };
    start(&mut h, from);
    let first = lit(&h);
    step_until(&mut h, |h| lit(h) != first);
    h.get_by_label("Pause").click();
    h.run_steps(2);
    let said = |h: &Harness<'static, MareaderApp>| h.state().read_aloud().said().map(|(_, a)| a);
    let before = said(&h).expect("the sentence has a place");
    let doc =
        |h: &Harness<'static, MareaderApp>| h.state().documents().reading(pane).map(|r| r.doc);
    let was = doc(&h);
    h.state_mut().set_option("text_size", "28").ok();
    step_until(&mut h, |h| doc(h) != was && lit(h).is_some());
    assert_ne!(doc(&h), was, "set anew");
    assert!(h.state().read_aloud().active(), "reading goes on");
    assert_eq!(said(&h), Some(before), "the same sentence");
    let _ = h.get_by_label("Play");
    let reading = h.state().documents().reading(pane).expect("a book");
    let page = reading.document.locate(before);
    assert!(page.is_some(), "the new pages have it");
    assert_eq!(lit(&h).map(|(s, _)| s.page), page);
    let shown = h.state().documents().visible(pane).unwrap_or(0..0);
    assert!(
        page.is_some_and(|p| shown.contains(&p)),
        "{page:?} in {shown:?}"
    );
    h.get_by_label("Play").click();
    let now = lit(&h);
    step_until(&mut h, |h| lit(h) > now);
    assert!(lit(&h) > now, "playing goes on");
}

#[test]
fn the_page_menu_pins_the_start_and_reads_once_it_rests() {
    let mut h = reader(1);
    let (quick, at) = word(&h, "quick");
    let inside = at.center() + egui::vec2(at.width() * 2.0, 0.0);
    h.event(egui::Event::PointerMoved(inside));
    for pressed in [true, false] {
        h.event(egui::Event::PointerButton {
            pos: inside,
            button: egui::PointerButton::Secondary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        });
        h.run_steps(1);
    }
    h.run_steps(3);
    h.get_by_label("Read aloud from “quick”").click();
    h.run_steps(3);
    assert_eq!(marker(&h), Some(quick), "pinned at the word's start");
    let _ = h.get_by_label("Reading starts here");
    h.run_steps(40);
    assert!(lit(&h).is_none(), "nothing reads before it rests");
    step_until(&mut h, |h| lit(h).is_some());
    assert_eq!(lit(&h).map(|(s, _)| s), Some(quick));
    assert_eq!(marker(&h), None, "the pin gives way to the reading");
    h.run_steps(30);
    assert!(h.query_by_label("Reading starts here").is_none());
}

#[test]
fn the_pin_is_dragged_to_a_word_and_reads_from_there_after_resting() {
    let mut h = reader(1);
    let pane = h.state().active_pane();
    let (quick, from) = word(&h, "quick");
    let (lazy, to) = word(&h, "lazy");
    h.state_mut()
        .queue(Sent::Engine(Command::PlaceReadMarker { pane, spot: quick }));
    h.run_steps(20);
    let pin = h.get_by_label("Reading starts here").rect();
    let grab = egui::pos2(pin.center().x, pin.min.y + 14.0);
    pointer(&mut h, grab, Some(true));
    let left = |r: egui::Rect| egui::pos2(r.left(), r.center().y);
    let drop = left(to) + (grab - left(from));
    for k in 1..=12 {
        let p = grab + (drop - grab) * (k as f32 / 12.0);
        pointer(&mut h, p, None);
    }
    h.run_steps(5);
    assert_eq!(marker(&h), Some(lazy), "it snaps to the word's start");
    h.run_steps(100);
    assert!(lit(&h).is_none(), "nothing reads while it is held");
    pointer(&mut h, drop, Some(false));
    h.run_steps(30);
    assert!(lit(&h).is_none(), "it rests a moment first");
    step_until(&mut h, |h| lit(h).is_some());
    assert_eq!(lit(&h).map(|(s, _)| s), Some(lazy));
}

#[test]
fn escape_sends_the_pin_away_unread() {
    let mut h = reader(1);
    let pane = h.state().active_pane();
    let (quick, _) = word(&h, "quick");
    h.state_mut()
        .queue(Sent::Engine(Command::PlaceReadMarker { pane, spot: quick }));
    h.run_steps(5);
    assert_eq!(marker(&h), Some(quick));
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    assert_eq!(marker(&h), None);
    h.run_steps(120);
    assert!(lit(&h).is_none(), "nothing reads");
    assert!(h.query_by_label("Reading starts here").is_none());
}

#[test]
fn the_right_clicked_word_is_lit_where_reading_would_start() {
    let mut h = reader(1);
    let pane = h.state().active_pane();
    let (quick, _) = word(&h, "quick");
    let k = {
        let docs = h.state().documents();
        let layer = docs.reading(pane).map(|r| r.document.text_layer(0));
        let layer = layer.and_then(Result::ok).expect("page 0's text");
        let sheet = *docs
            .sheets(pane)
            .iter()
            .find(|s| s.page == 0)
            .expect("page 0");
        let bounds = layer
            .text
            .chars()
            .get(quick.char + 4)
            .expect("its k")
            .bounds;
        sheet.to_screen(bounds)
    };
    let at = egui::pos2(k.right() - 1.0, k.center().y);
    h.event(egui::Event::PointerMoved(at));
    for pressed in [true, false] {
        h.event(egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Secondary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        });
        h.run_steps(1);
    }
    h.run_steps(3);
    let lit_word = h
        .state()
        .page_ai()
        .washed_word(pane)
        .expect("a word is lit");
    assert_eq!(lit_word.page, 0);
    assert!(
        (quick.char..quick.char + 5).contains(&lit_word.char),
        "{lit_word:?} is in “quick” at {quick:?}"
    );
    h.get_by_label("Read aloud from “quick”").click();
    h.run_steps(3);
    assert_eq!(marker(&h), Some(quick), "the pin takes the lit word");
}

#[test]
fn the_menu_keeps_off_its_word_and_rides_along_with_it() {
    let mut h = reader(2);
    crate::common::without_models(&mut h);
    let pane = h.state().active_pane();
    let (_, at) = word(&h, "quick");
    right_click(&mut h, at.center());
    let menu = h.state().page_ai().menu_rect().expect("the menu shows");
    let (_, lit) = word(&h, "quick");
    let whole = lit.expand2(egui::vec2(lit.width() * 4.0, 0.0));
    assert!(!menu.intersects(lit), "{menu:?} covers the word at {lit:?}");
    assert!(menu.top() > whole.bottom() || menu.bottom() < whole.top());
    h.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(0.0, -30.0),
        phase: egui::TouchPhase::Move,
        modifiers: egui::Modifiers::NONE,
        source: egui::MouseWheelSource::Wheel,
    });
    h.run_steps(20);
    let (_, moved) = word(&h, "quick");
    let dy = moved.top() - lit.top();
    assert!(dy < -5.0, "the page scrolled: {dy}");
    let now = h.state().page_ai().menu_rect().expect("the menu stays");
    assert!(
        (now.top() - menu.top() - dy).abs() < 1.5,
        "{now:?} after {menu:?}, {dy}"
    );
    assert_eq!(h.state().page_ai().washed(pane), Some(&[0][..]));
}

#[test]
fn off_the_text_it_reads_from_the_page_s_start() {
    let mut h = reader(1);
    let pane = h.state().active_pane();
    let sheet = *h.state().documents().sheets(pane).first().expect("a page");
    right_click(&mut h, sheet.shown.min + egui::vec2(14.0, 14.0));
    h.get_by_label("Read aloud from page start").click();
    h.run_steps(3);
    let first = marker(&h).expect("a pin");
    assert_eq!(first, Spot { page: 0, char: 0 }, "the page's first word");
}

#[test]
fn a_pin_off_screen_is_brought_into_view_before_it_reads() {
    let mut h = reader(3);
    let pane = h.state().active_pane();
    let spot = Spot { page: 2, char: 0 };
    h.state_mut()
        .queue(Sent::Engine(Command::PlaceReadMarker { pane, spot }));
    h.run_steps(40);
    assert!(lit(&h).is_none(), "it waits its rest first");
    let shown = |h: &Harness<'static, MareaderApp>| {
        let sheets = h.state().documents().sheets(pane);
        sheets
            .iter()
            .any(|s| s.page == 2 && s.shown.height() > 40.0)
    };
    assert!(shown(&h), "its page came into view");
    assert!(h.query_by_label("Reading starts here").is_some());
    step_until(&mut h, |h| lit(h).is_some());
    assert_eq!(lit(&h).map(|(s, _)| s), Some(spot));
}

#[test]
fn the_player_opens_into_a_card_when_the_page_stops_following() {
    let mut h = reader(3);
    start(&mut h, ReadFrom::default());
    h.run_steps(2);
    assert!(!carded(&h), "the words are in sight");
    let _ = h.get_by_label("Expand player");
    h.dial(|s| s.read_aloud.follow = false);
    h.run_steps(2);
    assert!(carded(&h));
    h.run_steps(30);
    let _ = h.get_by_label("Show where it's reading");
    let _ = h.get_by_label("Pause");
    h.get_by_label("Collapse player").click();
    h.run_steps(2);
    assert!(!carded(&h), "asked by hand, the pill stays");
    h.dial(|s| s.read_aloud.follow = true);
    h.run_steps(2);
    assert!(!carded(&h));
    h.run_steps(30);
    h.get_by_label("Expand player").click();
    h.run_steps(2);
    assert!(carded(&h));
}

#[test]
fn a_scroll_hidden_highlight_makes_the_dictionary_yield_to_the_player() {
    use mareader_settings::Player;

    let mut h = reader(3);
    h.dial(|s| s.read_aloud.player = Player::Full);
    start(&mut h, ReadFrom::default());
    h.get_by_label("Pause").click();
    h.run_steps(300);
    assert!(!carded(&h), "the highlight starts in view");

    let id = egui::Id::unique("read-aloud-bar");
    let compact = h.ctx.memory(|m| m.area_rect(id)).expect("compact player");
    let room_top = h.ctx.content_rect().top() + mareader_ui_egui::theme::TITLE_BAR_H + 12.0;
    let height = 420.0_f32.min(compact.top() - room_top - 16.0);
    assert!(height > 240.0, "not enough room for the test: {height}");
    let top = compact.top() - height - 4.0;
    h.dial(|s| s.dictionary.window = window_at([100.0, top, 300.0, height]));
    h.run_steps(30);
    let home = h.state().dict().window_rect().expect("dictionary home");
    assert!(
        !home.intersects(compact),
        "the bar fits beside it: {home:?}"
    );

    let pane = h.state().active_pane();
    let pane_rect = h
        .state()
        .pane_rects()
        .iter()
        .find(|(p, _)| *p == pane)
        .map(|(_, r)| *r)
        .expect("reader pane");
    h.hover_at(egui::pos2(pane_rect.right() - 20.0, pane_rect.center().y));
    h.run_steps(1);
    for _ in 0..4 {
        h.event(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(0.0, -500.0),
            phase: egui::TouchPhase::Move,
            modifiers: egui::Modifiers::NONE,
            source: egui::MouseWheelSource::Wheel,
        });
        h.run_steps(3);
    }
    h.run_steps(60);

    assert!(carded(&h), "the hidden highlight opens the full player");
    let full = h.ctx.memory(|m| m.area_rect(id)).expect("full player");
    assert!(
        home.intersects(full),
        "the full player needs room: {home:?} vs {full:?}"
    );
    let aside = h
        .state()
        .dict()
        .window_rect()
        .expect("dictionary steps clear");
    assert!(!aside.intersects(full), "{aside:?} vs {full:?}");
    assert!(
        aside.height() < home.height() || aside.top() < home.top() - 20.0,
        "the dictionary moves or shortens: {aside:?} vs {home:?}"
    );
    assert!(h.query_by_label("Collapse player").is_some());
    assert!(h.query_by_label("Show the read-aloud player").is_none());
}

#[test]
fn the_card_shows_over_the_library_and_leads_back_to_the_words() {
    use mareader_engine::route::Route;
    let mut h = reader(3);
    start(&mut h, ReadFrom::default());
    let first = lit(&h);
    h.state_mut().queue(Sent::Ui(UiCommand::ShowLibrary));
    h.run_steps(2);
    assert_eq!(h.state().route(), Route::Library);
    assert!(carded(&h), "the library hides the words");
    // The move and the sound both come from the player: wait on the state.
    step_until(&mut h, |h| {
        lit(h) != first && h.state().read_aloud().playing()
    });
    h.run_steps(30);
    h.get_by_label("Show where it's reading").click();
    h.run_steps(4);
    assert_eq!(h.state().route(), Route::Reader);
    assert!(!carded(&h), "back with the words, it folds away");
    let (pane, page, _) = h.state().read_aloud().spot().expect("still reading");
    assert_eq!(h.state().documents().current(pane), Some(page));
}

#[test]
fn a_book_replaced_in_its_pane_reads_on_unseen() {
    let mut h = reader(3);
    start(&mut h, ReadFrom::default());
    let pane = h.state().active_pane();
    let before = h.state().read_aloud().reading_spot();
    replace_book(&mut h);
    let aloud = h.state().read_aloud();
    assert!(aloud.away().is_some(), "its pane shows another book");
    assert!(aloud.lit(pane).is_none(), "nothing is lit in the new book");
    assert_eq!(
        aloud.origin().map(|o| o.name.as_str()),
        Some("A Mareader Sample")
    );
    step_until(&mut h, |h| h.state().read_aloud().reading_spot() != before);
    assert!(h.state().read_aloud().playing(), "it reads on");
    h.run_steps(2);
    assert!(carded(&h), "the card shows the words instead");
}

#[test]
fn the_card_opens_the_book_again_beside_and_reads_on_there() {
    let dir = tempfile::tempdir().expect("a temporary folder");
    let (mut h, _) = reader_from_file(dir.path());
    let first = h.state().active_pane();
    start(&mut h, ReadFrom::default());
    replace_book(&mut h);
    assert!(h.state().read_aloud().away().is_some());
    h.run_steps(30);
    h.get_by_label("Show where it's reading").click();
    step_until(&mut h, |h| h.state().read_aloud().home().is_some());
    let home = h.state().read_aloud().home().expect("found again");
    assert_ne!(home, first, "beside the book now read");
    assert_eq!(h.state().panes().len(), 2);
    assert!(h.state().read_aloud().lit(home).is_some(), "lit there");
    let page = |h: &Harness<'static, MareaderApp>| {
        let spot = h.state().read_aloud().reading_spot();
        spot.map(|s| s.0)
    };
    step_until(&mut h, |h| h.state().documents().current(home) == page(h));
    assert_eq!(h.state().documents().current(home), page(&h));
}
