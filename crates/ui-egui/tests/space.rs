//! Space, headless: the library bar's way in to the hub, the words page's
//! tabs and their counts, a word memorized or forgotten from its row, and
//! its sentence opening the book there, and a library card's counts.

mod actions;
mod locations;
mod mark_glow;
mod scroll_page;

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;
use mareader_engine::command::Command;
use mareader_engine::library::Action;
use mareader_engine::route::Route;
use mareader_engine::space::{Room, Tally, tally};
use mareader_library::WordStatus;
use mareader_ui_egui::MareaderApp;
use mareader_ui_egui::space::open_sentence;
use mareader_ui_egui::ui_command::Sent;

use crate::common::{act, press, reader};

type H = Harness<'static, MareaderApp>;
type Out = Result<(), Box<dyn std::error::Error>>;

/// Three books and the made-up words studied in them, on `page`.
fn shelf(page: &str) -> H {
    reader(&[("books", "3"), ("words", "demo"), ("route", page)])
}

/// The same books on Space's words page.
fn words() -> H {
    reader(&[("books", "3"), ("words", "demo"), ("space", "words")])
}

/// Scope: Merged, opening the rail first when it is folded away.
fn merged(h: &mut H) {
    h.run_steps(24);
    if h.query_by_label("Merged").is_none() {
        h.get_by_label("Toggle sidebar").click();
        h.run_steps(24);
    }
    h.get_by_label("Merged").click();
    h.run();
}

fn status(h: &H, lemma: &str) -> Option<WordStatus> {
    let lib = h.state().session().library_model();
    let found = lib.words().find(|w| w.lemma == lemma);
    found.map(|w| w.status.value)
}

#[test]
fn the_library_bar_opens_the_hub_and_its_card_every_sighting() {
    let mut h = shelf("library");
    assert_eq!(h.state().route(), Route::Library);
    h.get_by_label("Space").click();
    h.run();
    assert_eq!(h.state().route(), Route::Space);
    assert_eq!(h.state().session().room(), Room::Hub);
    h.get_by_label("Vocabs").click();
    h.run();
    assert_eq!(h.state().session().room(), Room::Words);
    // Two of the eight words were met in a second book.
    assert!(h.query_by_label("All 10").is_some());
    assert!(h.query_by_label("Memorized 4").is_some());
    assert!(h.query_by_label("Missed 2").is_some());
    merged(&mut h);
    h.run();
    assert!(h.query_by_label("All 8").is_some(), "a row per word");
}

#[test]
fn a_tab_keeps_only_its_status() {
    let mut h = words();
    h.get_by_label("Missed 2").click();
    h.run();
    assert!(h.query_by_label("Memorize ponder").is_some());
    assert!(h.query_by_label("Un-memorize arcane").is_none());
    assert!(
        h.query_by_label("All 10").is_some(),
        "counts ignore the tab"
    );
}

#[test]
fn a_row_memorizes_and_forgets_its_word() {
    let mut h = words();
    assert_eq!(status(&h, "ponder"), Some(WordStatus::Missed));
    press(&mut h, "Memorize ponder");
    h.run();
    assert_eq!(status(&h, "ponder"), Some(WordStatus::Memorized));
    assert!(h.query_by_label("Memorized 5").is_some());
    press(&mut h, "Un-memorize ponder");
    h.run();
    assert_eq!(status(&h, "ponder"), Some(WordStatus::Learning));
    press(&mut h, "Forget ponder");
    h.run();
    assert!(
        h.query_all_by_label("Also delete from AI dictionary")
            .next()
            .is_some()
    );
    assert_eq!(status(&h, "ponder"), Some(WordStatus::Learning));
    h.get_by_label("Delete").click();
    h.run();
    assert_eq!(status(&h, "ponder"), Some(WordStatus::Learning));
    h.get_by_label("Are you sure?").click();
    h.run();
    assert_eq!(status(&h, "ponder"), None);
    assert!(h.query_by_label("All 9").is_some());
}

#[test]
fn escape_never_moves_between_space_rooms_by_itself() {
    let mut h = words();
    h.key_press(egui::Key::Escape);
    h.run();
    assert_eq!(h.state().route(), Route::Space);
    assert_eq!(
        h.state().session().room(),
        Room::Words,
        "nothing to clear, so nothing moves"
    );
    h.key_press(egui::Key::Escape);
    h.run();
    assert_eq!(h.state().route(), Route::Space);
    assert_eq!(h.state().session().room(), Room::Words);
}

#[test]
fn a_legacy_rows_sentence_opens_its_book_without_search() -> Out {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let raven = dir.join("../epub/tests/books/the-raven-gutenberg-17192.epub");
    let raven = raven.canonicalize()?;
    let mut h = reader(&[("epub", raven.to_str().ok_or("a path in UTF-8")?)]);
    h.run_steps(3);
    act(&mut h, Action::SeedWords);
    let words = Sent::Engine(Command::ShowSpace(Room::Words));
    h.state_mut().queue(words);
    h.run();
    press(&mut h, "Show where lintel was met");
    h.run();
    press(&mut h, &open_sentence("lintel"));
    for _ in 0..20 {
        h.run_steps(1);
    }
    assert_eq!(h.state().route(), Route::Reader, "back in the book");
    let find = h.state().find();
    assert!(
        !find.is_open(),
        "an unanchored legacy row must not search for a guess"
    );
    Ok(())
}

#[test]
fn a_library_cards_counts_open_space_on_that_book() -> Out {
    let mut h = shelf("library");
    act(&mut h, Action::SeedMarks);
    h.run();
    let counts = tally(h.state().session().library_model());
    // A book whose word count no other book shares, so its label is its own.
    let words: Vec<usize> = counts.values().map(|n| n.words).collect();
    let alone = |n: &&Tally| n.words > 0 && words.iter().filter(|w| **w == n.words).count() == 1;
    let n = counts.values().find(alone);
    let n = *n.ok_or("a book with its own word count")?;
    h.get_by_label(&format!("{} words", n.words)).click();
    h.run();
    assert_eq!(h.state().route(), Route::Space);
    assert_eq!(h.state().session().room(), Room::Words);
    let all = format!("All {}", n.words);
    assert!(h.query_by_label(&all).is_some(), "that book's alone");
    h.get_by_label("Back").click();
    h.run();
    assert_eq!(h.state().route(), Route::Library);
    let noted = counts.values().find(|n| n.notes > 0);
    let notes = match noted.ok_or("a book with notes")?.notes {
        1 => "1 note".to_owned(),
        n => format!("{n} notes"),
    };
    let card = h.query_all_by_label(&notes).next();
    card.ok_or("its notes on the card")?.click();
    h.run();
    assert_eq!(h.state().session().room(), Room::Notes);
    Ok(())
}

#[test]
fn word_details_open_from_list_and_escape_returns_to_words() -> Out {
    let mut h = words();
    h.get_by_label("Details for arcane").click();
    h.run_steps(30);
    assert!(h.query_by_label("Close word details").is_some());
    assert!(h.query_by_label("Correct").is_some());
    assert!(h.query_by_label("known by very few").is_some());
    assert!(h.query_by_label("obscure").is_some());
    h.key_press(egui::Key::Escape);
    h.run_steps(30);
    assert!(h.query_by_label("Close word details").is_none());
    assert_eq!(h.state().session().room(), Room::Words);
    assert_eq!(h.state().route(), Route::Space);
    Ok(())
}

#[test]
fn a_word_without_recall_uses_one_full_width_flow() {
    let mut h = words();
    h.get_by_label("Details for brusquely").click();
    h.run_steps(30);
    assert!(h.query_by_label("Correct").is_none());
    assert!(
        h.query_by_label("No synonyms or examples available.")
            .is_none()
    );
    assert!(h.query_by_label("Show in book").is_some());
}

#[test]
fn synonyms_reclaim_the_width_below_a_short_recall_card() {
    let mut h = words();
    h.get_by_label("Details for arcane").click();
    h.run_steps(30);

    let first = h.get_by_label("obscure").rect();
    let words = [
        "obscure",
        "esoteric",
        "mysterious",
        "enigmatic",
        "recondite",
        "abstruse",
        "specialized",
        "cryptic",
        "secretive",
        "opaque",
        "mystifying",
        "little-known",
    ];
    let first_row = words
        .iter()
        .map(|word| h.get_by_label(word).rect())
        .filter(|rect| (rect.top() - first.top()).abs() < 1.0)
        .count();
    assert!(first_row > 3, "chips use the full width below recall");
    assert!(
        first.top() > h.get_by_label("That fits the sentence.").rect().bottom(),
        "the synonym flow begins after the parked recall note"
    );
}

#[test]
fn word_detail_footer_stays_put_when_long_recall_scrolls() -> Out {
    let mut h = words();
    merged(&mut h);
    h.run();
    h.get_by_label("Details for gaunt").click();
    h.run_steps(30);
    let before = h.get_by_label("haggard").rect();
    let footer = h.get_by_label("Show in book").rect();
    h.hover_at(h.get_by_label("Close word details").rect().center() + egui::vec2(-30.0, 45.0));
    h.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(0.0, -180.0),
        phase: egui::TouchPhase::Move,
        modifiers: egui::Modifiers::NONE,
        source: egui::MouseWheelSource::Wheel,
    });
    h.run_steps(30);
    assert_ne!(h.get_by_label("haggard").rect(), before);
    assert_eq!(h.get_by_label("Show in book").rect(), footer);
    Ok(())
}

#[test]
fn word_detail_wraps_synonyms_and_keeps_footer_after_content() {
    let mut h = words();
    merged(&mut h);
    h.run();
    h.set_size(egui::vec2(600.0, 850.0));
    h.run();
    h.get_by_label("Details for arcane").click();
    h.run_steps(30);

    let first = h.get_by_label("obscure").rect();
    let last = h.get_by_label("little-known").rect();
    assert!(
        last.top() > first.top(),
        "synonym chips wrap to another line"
    );

    let cancel = h.get_by_label("Cancel").rect();
    let show = h.get_by_label("Show in book").rect();
    assert!((cancel.center().y - show.center().y).abs() < 1.0);
    assert!(show.top() > last.bottom(), "footer follows the content");
}

#[test]
fn narrow_word_details_scroll_without_moving_the_header() {
    let mut h = words();
    h.get_by_label("Details for arcane").click();
    h.run_steps(30);
    h.set_size(egui::vec2(420.0, 500.0));
    h.run_steps(15);
    let before = h.get_by_label("Correct").rect().top();
    let close = h.get_by_label("Close word details").rect();
    h.hover_at(egui::pos2(40.0, 205.0));
    h.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(0.0, -250.0),
        phase: egui::TouchPhase::Move,
        modifiers: egui::Modifiers::NONE,
        source: egui::MouseWheelSource::Wheel,
    });
    h.run_steps(30);
    assert!(h.get_by_label("Correct").rect().top() < before - 20.0);
    assert_eq!(h.get_by_label("Close word details").rect(), close);
}

#[test]
fn recall_scrolls_independently_of_the_word_and_header() {
    let mut h = words();
    merged(&mut h);
    h.run();
    h.get_by_label("Details for gaunt").click();
    h.run_steps(30);
    let first = h
        .query_all_by_label("Wrong")
        .next()
        .expect("first attempt")
        .rect();
    let close = h.get_by_label("Close word details").rect();
    let meaning = h.get_by_label("haggard").rect();
    h.hover_at(first.center());
    h.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(0.0, -180.0),
        phase: egui::TouchPhase::Move,
        modifiers: egui::Modifiers::NONE,
        source: egui::MouseWheelSource::Wheel,
    });
    h.run_steps(30);
    let moved = h
        .query_all_by_label("Wrong")
        .next()
        .expect("first attempt")
        .rect();
    assert!(
        moved.top() < first.top() - 20.0,
        "recall scrolls in its own area"
    );
    assert_eq!(h.get_by_label("Close word details").rect(), close);
    assert_eq!(h.get_by_label("haggard").rect(), meaning);
}

#[test]
fn narrow_recall_keeps_room_for_multiple_attempts_after_scrolling() {
    let mut h = words();
    merged(&mut h);
    h.run();
    h.get_by_label("Details for gaunt").click();
    h.run_steps(30);
    h.set_size(egui::vec2(420.0, 500.0));
    h.run_steps(15);
    h.hover_at(egui::pos2(40.0, 205.0));
    h.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(0.0, -350.0),
        phase: egui::TouchPhase::Move,
        modifiers: egui::Modifiers::NONE,
        source: egui::MouseWheelSource::Wheel,
    });
    h.run_steps(30);
    let second = h
        .query_all_by_label("Close")
        .next()
        .expect("second verdict")
        .rect();
    let hint = h.get_by_label("Scroll to browse attempts").rect();
    assert!(
        second.bottom() < hint.top(),
        "the panel shows more than one attempt"
    );
    let close = h.get_by_label("Close word details").rect();
    h.hover_at(second.center());
    h.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(0.0, -160.0),
        phase: egui::TouchPhase::Move,
        modifiers: egui::Modifiers::NONE,
        source: egui::MouseWheelSource::Wheel,
    });
    h.run_steps(30);
    let after = h
        .query_all_by_label("Close")
        .next()
        .expect("second verdict")
        .rect();
    assert!(after.top() < second.top() - 20.0, "the inner panel scrolls");
    assert_eq!(h.get_by_label("Scroll to browse attempts").rect(), hint);
    assert_eq!(h.get_by_label("Close word details").rect(), close);
}

#[test]
fn long_context_scrolls_without_moving_recall() -> Out {
    let mut h = words();
    merged(&mut h);
    h.run();
    h.get_by_label("Details for gaunt").click();
    h.run_steps(30);
    h.set_size(egui::vec2(420.0, 500.0));
    h.run_steps(15);
    let text = "The gaunt hound watched from the porch, its ears raised toward the distant road";
    let before = h.get_by_label_contains(text).rect();
    let recall = h
        .query_all_by_label("Wrong")
        .next()
        .expect("attempt")
        .rect();
    let hint = h.get_by_label("Scroll to read").rect();
    h.hover_at(hint.center() - egui::vec2(0.0, 60.0));
    h.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(0.0, -180.0),
        phase: egui::TouchPhase::Move,
        modifiers: egui::Modifiers::NONE,
        source: egui::MouseWheelSource::Wheel,
    });
    h.run_steps(30);
    assert!(h.get_by_label_contains(text).rect().top() < before.top() - 10.0);
    assert_eq!(
        h.query_all_by_label("Wrong")
            .next()
            .expect("attempt")
            .rect(),
        recall
    );
    Ok(())
}

#[test]
fn long_book_title_line_scrolls_without_moving_close() {
    let mut h = words();
    merged(&mut h);
    h.run();
    h.get_by_label("Details for gaunt").click();
    h.run_steps(30);
    h.set_size(egui::vec2(260.0, 680.0));
    h.run_steps(15);
    let title = "Middlemarch, A Field Guide to Ferns";
    let before = h.get_by_label(title).rect();
    let close = h.get_by_label("Close word details").rect();
    h.hover_at(egui::pos2(100.0, close.center().y));
    h.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(-220.0, 0.0),
        phase: egui::TouchPhase::Move,
        modifiers: egui::Modifiers::NONE,
        source: egui::MouseWheelSource::Wheel,
    });
    h.run_steps(30);
    assert!(h.get_by_label(title).rect().left() < before.left() - 10.0);
    assert_eq!(h.get_by_label("Close word details").rect(), close);
}

#[test]
fn word_details_open_from_cards_without_breaking_row_actions() {
    let mut h = reader(&[
        ("books", "3"),
        ("words", "demo"),
        ("space", "words"),
        ("space_view", "cards"),
    ]);
    h.get_by_label("Details for arcane").click();
    h.run_steps(30);
    assert!(h.query_by_label("Close word details").is_some());
    h.get_by_label("Close word details").click();
    h.run_steps(30);
    assert_eq!(status(&h, "ponder"), Some(WordStatus::Missed));
    press(&mut h, "Memorize ponder");
    h.run();
    assert_eq!(status(&h, "ponder"), Some(WordStatus::Memorized));
}
