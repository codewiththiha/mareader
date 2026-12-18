//! Player width resize, reflowed books, tables, and lists.

use egui_kittest::kittest::Queryable as _;

use super::*;
use crate::common::Dials;

#[test]
fn a_book_gone_from_disk_says_so_and_reading_goes_on() {
    let dir = tempfile::tempdir().expect("a temporary folder");
    let (mut h, path) = reader_from_file(dir.path());
    start(&mut h, ReadFrom::default());
    replace_book(&mut h);
    std::fs::remove_file(&path).expect("the file goes");
    h.run_steps(30);
    h.get_by_label("Show where it's reading").click();
    h.run_steps(3);
    let toast = h.state().toast().map(|t| t.message.clone());
    assert!(
        toast
            .as_ref()
            .is_some_and(|t| t.contains("moved or deleted")),
        "{toast:?}"
    );
    assert!(
        h.state().read_aloud().away().is_some(),
        "still reading unseen"
    );
    assert_eq!(h.state().panes().len(), 1);
}

#[test]
fn bar_only_stays_a_bar_until_asked_and_full_keeps_it_open() {
    use mareader_settings::Player;
    let mut h = reader(3);
    h.dial(|s| s.read_aloud.player = Player::Bar);
    start(&mut h, ReadFrom::default());
    h.dial(|s| s.read_aloud.follow = false);
    h.run_steps(2);
    assert!(!carded(&h), "bar only waits to be asked");
    h.get_by_label("Expand player").click();
    h.run_steps(30);
    assert!(carded(&h));
    let _ = h.get_by_label("Show where it's reading");
    h.dial(|s| s.read_aloud.player = Player::Full);
    h.run_steps(30);
    assert!(carded(&h));
    let _ = h.get_by_label("Show where it's reading");
}

#[test]
fn a_reflowed_book_opened_again_is_lit_and_followed_there() {
    let dir = tempfile::tempdir().expect("a temporary folder");
    let (mut h, _) = epub_from_file(dir.path());
    let first = h.state().active_pane();
    let pages = h.state().documents().page_count(first).unwrap_or(0);
    let from = ReadFrom {
        anchor: None,
        at: Some(Spot {
            page: pages / 2,
            char: 0,
        }),
        until: None,
    };
    start(&mut h, from);
    replace_book(&mut h);
    assert!(h.state().read_aloud().away().is_some());
    h.run_steps(30);
    h.get_by_label("Show where it's reading").click();
    step_until(&mut h, |h| {
        let aloud = h.state().read_aloud();
        aloud.home().is_some_and(|p| aloud.lit(p).is_some())
    });
    let home = h.state().read_aloud().home().expect("found again");
    assert_ne!(home, first, "beside the book now read");
    h.run_steps(20);
    let aloud = h.state().read_aloud();
    assert!(aloud.away().is_none(), "home, not away");
    assert_eq!(aloud.home(), Some(home));
    assert!(aloud.lit(home).is_some(), "lit there");
    let page = |h: &Harness<'static, MareaderApp>| {
        let spot = h.state().read_aloud().reading_spot();
        spot.map(|s| s.0)
    };
    step_until(&mut h, |h| h.state().documents().current(home) == page(h));
    assert_eq!(h.state().documents().current(home), page(&h));
    assert!(page(&h).is_some_and(|p| p > 0), "turned to the words read");
}

#[test]
fn dragging_a_side_sets_the_player_width_for_good() {
    let mut h = reader(3);
    start(&mut h, ReadFrom::default());
    h.run_steps(30);
    let side = |h: &Harness<'static, MareaderApp>, name: &str| {
        let label = format!("Resize player at its {name}");
        h.get_by_label(&label).rect().center()
    };
    let before = side(&h, "end").x - side(&h, "start").x;
    let from = side(&h, "end");
    let to = from + egui::vec2(40.0, 0.0);
    h.hover_at(from);
    h.run();
    h.drag_at(from);
    h.run();
    for step in 1..=8 {
        h.hover_at(from.lerp(to, step as f32 / 8.0));
        h.run();
    }
    h.event(egui::Event::PointerButton {
        pos: to,
        button: egui::PointerButton::Primary,
        pressed: false,
        modifiers: egui::Modifiers::NONE,
    });
    h.run_steps(3);
    let set = h.state().settings().read_aloud.player_width;
    let wider = set.expect("a width set by hand");
    assert!(
        wider > before + 50.0 && wider <= before + 82.0,
        "{before} → {wider}"
    );
    h.run_steps(20);
    let now = side(&h, "end").x - side(&h, "start").x;
    assert!((now - wider).abs() < 1.0, "it keeps that width: {now}");
}

#[test]
fn the_player_wears_its_own_panes_look_and_the_windows_when_away() {
    use mareader_ui_egui::theme::Tokens;
    let mut app = MareaderApp::default();
    for (key, value) in [
        ("workers", "0"),
        ("pdf", "sample:3"),
        ("panes", "2"),
        ("independent", "true"),
        ("set", "read_aloud.engine:\"silent\""),
    ] {
        app.set_option(key, value).ok();
    }
    let mut h = Harness::builder()
        .allow_missing_glyphs()
        .with_size(egui::vec2(1100.0, 700.0))
        .with_step_dt(1.0 / 60.0)
        .with_max_steps(400)
        .build_eframe(|_| app);
    h.run_steps(3);
    let window = Tokens::new(&h.state().settings().appearance);
    let panes = h.state().panes();
    let own = |h: &Harness<'static, MareaderApp>, p| Tokens::new(&h.state().look(p));
    let pane = (panes.iter().copied())
        .find(|&p| own(&h, p) != window)
        .expect("a pane in a look of its own");
    h.state_mut().queue(Sent::Engine(Command::FocusPane(pane)));
    h.run_steps(2);
    replace_book(&mut h);
    step_until(&mut h, |h| h.state().documents().page_count(pane).is_some());
    start(&mut h, ReadFrom::default());
    h.run_steps(30);
    let aloud = h.state().read_aloud();
    assert_eq!(aloud.home(), Some(pane));
    assert_ne!(own(&h, pane), window, "focus leaves the window's look be");
    assert_eq!(aloud.colours(), Some(own(&h, pane)), "its book's look");
    replace_book(&mut h);
    h.run_steps(30);
    assert_eq!(
        h.state().read_aloud().colours(),
        Some(own(&h, pane)),
        "still resting on that pane"
    );
    let to_lib = Command::ShowRoute(mareader_engine::route::Route::Library);
    h.state_mut().queue(Sent::Engine(to_lib));
    h.run_steps(30);
    assert_eq!(
        h.state().read_aloud().colours(),
        Some(window),
        "the window's when away from the reader"
    );
}

#[test]
fn a_voice_not_downloaded_links_to_its_settings() {
    let shelf = tempfile::tempdir().expect("an empty models folder");
    let mut app = MareaderApp::default();
    let shelf_path = shelf.path().to_string_lossy().into_owned();
    let options = [
        ("workers", "0"),
        ("pdf", "sample:2"),
        ("voice_models", shelf_path.as_str()),
        ("set", "read_aloud.engine:\"kokoro\""),
    ];
    for (k, v) in options {
        app.set_option(k, v).expect("a known option");
    }
    let mut h = Harness::builder()
        .allow_missing_glyphs()
        .with_size(egui::vec2(900.0, 700.0))
        .with_step_dt(1.0 / 60.0)
        .with_max_steps(400)
        .build_eframe(|_| app);
    h.run_steps(3);
    let pane = h.state().active_pane();
    let from = ReadFrom::default();
    h.state_mut()
        .queue(Sent::Engine(Command::ReadAloud { pane, from }));
    let link = "Kokoro isn't downloaded · Voice settings";
    step_until(&mut h, |h| h.query_by_label(link).is_some());
    assert!(!h.state().read_aloud().booth.is_open());
    h.get_by_label(link).click();
    h.run_steps(4);
    assert!(
        h.state().read_aloud().booth.is_open(),
        "on the Read aloud tab"
    );
}

#[test]
fn the_line_read_stays_clear_of_the_player() {
    let mut h = reader_sized(3, egui::vec2(900.0, 420.0));
    start(&mut h, ReadFrom::default());
    let pane = h.state().active_pane();
    let mut lines = Vec::new();
    for _ in 0..12 {
        h.get_by_label("Pause").click();
        h.run_steps(60);
        let (from, to) = lit(&h).expect("a line is lit");
        let end = if to.page == from.page {
            to.char
        } else {
            from.char + 1
        };
        let docs = h.state().documents();
        let line = docs.hit_box(pane, from.page, from.char..end);
        let line = line.expect("the line read is on screen");
        let player = h.get_by_label("Play").rect();
        assert!(
            line.bottom() <= player.top(),
            "{line:?} under the player at {player:?}"
        );
        lines.push(from);
        h.get_by_label("Play").click();
        step_until(&mut h, |h| lit(h).is_some_and(|l| l.0 != from));
    }
    lines.dedup();
    assert!(lines.len() >= 6, "{lines:?}");
}

#[test]
fn a_table_read_aloud_can_be_skipped_and_stepped_back_into() {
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
    let skip = "Skip the rest of this table";
    assert!(h.query_by_label(skip).is_none(), "no table, no skip");
    let at = first_table(&h).expect("the sample has a table");
    let from = ReadFrom {
        anchor: None,
        at: Some(at),
        until: None,
    };
    start(&mut h, from);
    h.get_by_label("Pause").click();
    step_until(&mut h, |h| h.query_by_label("Play").is_some());
    assert!(lit_in_table(&h), "a cell is read first");
    let was = lit(&h);
    h.get_by_label(skip).click();
    step_until(&mut h, |h| lit(h) != was && !lit_in_table(h));
    step_until(&mut h, |h| h.query_by_label(skip).is_none());
    assert!(!lit_in_table(&h), "past the table: {:?}", lit(&h));
    assert!(lit(&h).is_some_and(|(s, _)| s > at), "it went on");
    assert!(h.query_by_label(skip).is_none(), "no skip outside it");
    let _ = h.get_by_label("Play");
    h.get_by_label("Previous sentence").click();
    step_until(&mut h, |h| h.query_by_label(skip).is_some());
    assert!(lit_in_table(&h), "back in the table");
    assert!(lit(&h) > was, "on a later cell");
}

#[test]
fn a_table_can_be_asked_about_or_passed_over() {
    use mareader_settings::Skip;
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
    let ask = Skip {
        on: true,
        ask: true,
    };
    h.dial(|s| s.read_aloud.skips.tables = ask);
    let at = first_table(&h).expect("the sample has a table");
    let before = Spot {
        page: at.page.saturating_sub(1),
        char: 0,
    };
    let from = ReadFrom {
        anchor: None,
        at: Some(before),
        until: None,
    };
    let past =
        |h: &Harness<'static, MareaderApp>| !lit_in_table(h) && lit(h).is_some_and(|(s, _)| s > at);
    start(&mut h, from);
    step_until(&mut h, |h| h.query_by_label("Read the table").is_some());
    h.run_steps(20);
    assert!(lit_in_table(&h), "held at the table: {:?}", lit(&h));
    let _ = h.get_by_label("Play");
    h.key_press(egui::Key::Escape);
    step_until(&mut h, past);
    h.run_steps(30);
    assert!(h.query_by_label("Read the table").is_none(), "answered");
    start(&mut h, from);
    step_until(&mut h, |h| h.query_by_label("Read the table").is_some());
    h.run_steps(20);
    h.key_press(egui::Key::Space);
    h.run_steps(2);
    let _ = h.get_by_label("Pause");
    assert!(lit_in_table(&h), "reading the table");
    h.dial(|s| s.read_aloud.skips.tables.ask = false);
    start(&mut h, from);
    let seen = std::cell::Cell::new(false);
    step_until(&mut h, |h| {
        seen.set(seen.get() || lit_in_table(h));
        past(h)
    });
    assert!(!seen.get(), "no cell was read");
    assert!(h.query_by_label("Read the table").is_none());
}

#[test]
fn a_list_can_be_asked_about_or_passed_over() {
    use mareader_settings::Skip;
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
    let ask = Skip {
        on: true,
        ask: true,
    };
    h.dial(|s| s.read_aloud.skips.lists = ask);
    let at = first_list(&h).expect("the sample has a list");
    let before = Spot {
        page: at.page.saturating_sub(1),
        char: 0,
    };
    let from = ReadFrom {
        anchor: None,
        at: Some(before),
        until: None,
    };
    start(&mut h, from);
    step_until(&mut h, |h| h.query_by_label("Read the list").is_some());
    h.run_steps(20);
    let first = lit_lists(&h);
    assert_eq!(first.len(), 1, "held at the list: {:?}", lit(&h));
    let _ = h.get_by_label("Play");
    h.get_by_label("Skip the list").click();
    let left = |h: &Harness<'static, MareaderApp>| lit_lists(h) != first;
    step_until(&mut h, left);
    step_until(&mut h, |h| h.query_by_label("Read the list").is_some());
    h.run_steps(20);
    let second = lit_lists(&h);
    assert!(!second.is_empty() && second != first, "the next list");
    h.get_by_label("Read the list").click();
    step_until(&mut h, |h| {
        h.query_by_label("Skip the rest of this list").is_some()
    });
    let _ = h.get_by_label("Pause");
    h.dial(|s| s.read_aloud.skips.lists.ask = false);
    start(&mut h, from);
    let seen = std::cell::Cell::new(false);
    let past = |h: &Harness<'static, MareaderApp>| lit(h).is_some_and(|(s, _)| s.page > at.page);
    step_until(&mut h, |h| {
        seen.set(seen.get() || !lit_lists(h).is_empty());
        past(h)
    });
    assert!(!seen.get(), "no list was read");
    assert!(h.query_by_label("Read the list").is_none());
}

#[test]
fn the_options_menu_sets_the_player_and_stays_over_it() {
    use mareader_settings::{Highlight, Player};
    let mut h = reader(3);
    start(&mut h, ReadFrom::default());
    h.get_by_label("Pause").click();
    h.run_steps(2);
    h.get_by_label("Read-aloud options").click();
    h.run_steps(4);
    h.get_by_label("Full").click();
    h.run_steps(2);
    h.get_by_label("Words").click();
    h.run_steps(2);
    let follow = h.state().settings().read_aloud.follow;
    h.get_by_label("Turn pages to follow").click();
    h.run_steps(2);
    let s = &h.state().settings().read_aloud;
    assert_eq!((s.player, s.highlight), (Player::Full, Highlight::Words));
    assert_ne!(s.follow, follow, "the switch flips it");
    let row = h.get_by_label("Voice settings…").rect();
    let menu = h.ctx.layer_id_at(row.center()).expect("the menu's layer");
    let play = h.get_by_label("Play").rect();
    pointer(&mut h, play.center(), Some(true));
    h.run_steps(1);
    let bar = egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("read-aloud-bar"));
    let order: Vec<_> = h.ctx.memory(|m| m.layer_ids().collect());
    let at = |l: egui::LayerId| order.iter().position(|o| *o == l);
    assert!(at(menu) > at(bar), "{order:?}");
}

#[test]
fn player_confirmations_ride_the_player_without_shrinking_it() {
    let mut h = reader(2);
    start(&mut h, ReadFrom::default());
    h.get_by_label("Pause").click();
    h.run_steps(30);
    let id = egui::Id::unique("read-aloud-bar");
    let before = h.ctx.memory(|m| m.area_rect(id)).expect("player");
    h.state_mut()
        .set_option("toast", "player:Speed_saved")
        .unwrap();
    h.run_steps(10);
    assert!(h.query_by_label("Speed saved").is_some());
    assert!(
        h.ctx
            .memory(|m| m.area_rect(egui::Id::unique("toast-island")))
            .is_some()
    );
    let after = h.ctx.memory(|m| m.area_rect(id)).expect("player");
    assert!((before.width() - after.width()).abs() < 1.0);
}
