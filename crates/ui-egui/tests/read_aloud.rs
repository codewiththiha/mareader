//! Reading aloud a book with no narration: a voice, a sentence at a time.

mod layout_and_tables;
mod panes;
mod pin_and_cards;
mod toasts_and_parking;

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;
use mareader_engine::command::Command;
use mareader_engine::read_aloud::ReadFrom;
use mareader_engine::read_aloud::lit::Span;
use mareader_speech::Spot;
use mareader_ui_egui::MareaderApp;
use mareader_ui_egui::park::PEEK;
use mareader_ui_egui::ui_command::{Sent, UiCommand};

use crate::common::{Dials, press, window_at};

/// A sample PDF, read by the engine that says nothing.
fn reader(pages: usize) -> Harness<'static, MareaderApp> {
    reader_sized(pages, egui::vec2(900.0, 700.0))
}

/// What the app holds in its library, for picking books.
fn library<'a>(h: &'a Harness<'static, MareaderApp>) -> &'a mareader_library::Library {
    h.state().library()
}

fn reader_sized(pages: usize, size: egui::Vec2) -> Harness<'static, MareaderApp> {
    let mut app = MareaderApp::default();
    app.set_option("workers", "0").ok();
    app.set_option("pdf", &format!("sample:{pages}")).ok();
    app.set_option("set", "read_aloud.engine:\"silent\"").ok();
    let mut h = Harness::builder()
        .with_size(size)
        .with_step_dt(1.0 / 60.0)
        .with_max_steps(400)
        .build_eframe(|_| app);
    h.run_steps(3);
    h.run();
    h
}

/// Starts reading, waiting for the pages' thread to light a sentence.
fn start(h: &mut Harness<'static, MareaderApp>, from: ReadFrom) {
    let pane = h.state().active_pane();
    h.state_mut()
        .queue(Sent::Engine(Command::ReadAloud { pane, from }));
    step_until(h, |h| lit(h).is_some());
}

/// Steps until `done`, giving the pages' thread time between frames.
///
/// Running out is a failure with the caller's line on it, so a slow machine
/// reads as slow, not as a wrong answer.
#[track_caller]
fn step_until(
    h: &mut Harness<'static, MareaderApp>,
    done: impl Fn(&Harness<'static, MareaderApp>) -> bool,
) {
    for _ in 0..600 {
        h.run_steps(1);
        if done(h) {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    panic!("still waiting after 600 frames for the state this line asks for");
}

/// Where the sentence lit now starts and ends.
fn lit(h: &Harness<'static, MareaderApp>) -> Option<(Spot, Spot)> {
    let pane = h.state().active_pane();
    match h.state().read_aloud().lit(pane)?.span {
        Span::Chars { start, end } => Some((start, end)),
        Span::Anchors { .. } => None,
    }
}

/// The reader with settings open on the Read aloud tab.
fn voice_settings(pages: usize) -> Harness<'static, MareaderApp> {
    let mut h = reader(pages);
    let tab = mareader_engine::settings::Tab::ReadAloud;
    h.state_mut()
        .queue(Sent::Engine(Command::OpenSettings(tab)));
    h.run_steps(4);
    h
}

/// The first character of `word` on page 0, and where it sits on screen.
fn word(h: &Harness<'static, MareaderApp>, word: &str) -> (Spot, egui::Rect) {
    let pane = h.state().active_pane();
    let docs = h.state().documents();
    let layer = docs.reading(pane).map(|r| r.document.text_layer(0));
    let layer = layer.and_then(Result::ok).expect("page 0's text");
    let sheet = *docs
        .sheets(pane)
        .iter()
        .find(|s| s.page == 0)
        .expect("page 0");
    let letters: Vec<char> = layer.text.chars().iter().map(|c| c.ch).collect();
    let want: Vec<char> = word.chars().collect();
    let char = (letters.windows(want.len()))
        .position(|w| w == want.as_slice())
        .expect("the word is on the page");
    let bounds = layer.text.chars().get(char).expect("its letter").bounds;
    (Spot { page: 0, char }, sheet.to_screen(bounds))
}

fn pointer(h: &mut Harness<'static, MareaderApp>, pos: egui::Pos2, pressed: Option<bool>) {
    h.event(egui::Event::PointerMoved(pos));
    if let Some(pressed) = pressed {
        h.event(egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        });
    }
    h.run_steps(1);
}

fn marker(h: &Harness<'static, MareaderApp>) -> Option<Spot> {
    let pane = h.state().active_pane();
    h.state().documents().read_marker(pane)
}

fn right_click(h: &mut Harness<'static, MareaderApp>, at: egui::Pos2) {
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
    h.run_steps(12);
}

fn carded(h: &Harness<'static, MareaderApp>) -> bool {
    h.state().read_aloud().carded()
}

/// Another book, opened over the one in the active pane.
fn replace_book(h: &mut Harness<'static, MareaderApp>) {
    use mareader_engine::documents::OpenRequest;
    let pdf = mareader_pdf::sample::pdf(2, "Another Book");
    let request = OpenRequest {
        pane: Some(h.state().active_pane()),
        ..OpenRequest::bytes(pdf, "another.pdf")
    };
    h.state_mut().queue(Sent::Engine(Command::Open(request)));
    h.run_steps(3);
}

/// A sample read from a file, so it can be opened again.
fn reader_from_file(dir: &std::path::Path) -> (Harness<'static, MareaderApp>, std::path::PathBuf) {
    use mareader_engine::documents::OpenRequest;
    let path = dir.join("Kept.pdf");
    std::fs::write(&path, mareader_pdf::sample::pdf(40, "Kept")).expect("a sample file");
    let mut h = reader(1);
    let request = OpenRequest {
        pane: Some(h.state().active_pane()),
        ..OpenRequest::path(path.clone())
    };
    h.state_mut().queue(Sent::Engine(Command::Open(request)));
    let pane = h.state().active_pane();
    step_until(&mut h, |h| {
        h.state().documents().page_count(pane) == Some(40)
    });
    (h, path)
}

/// A sample EPUB read from a file, so it can be opened again.
fn epub_from_file(dir: &std::path::Path) -> (Harness<'static, MareaderApp>, std::path::PathBuf) {
    use mareader_engine::documents::OpenRequest;
    let path = dir.join("Kept.epub");
    let bytes = mareader_epub::sample::epub(8, "Kept");
    std::fs::write(&path, bytes).expect("a sample file");
    let mut h = reader(1);
    let request = OpenRequest {
        pane: Some(h.state().active_pane()),
        ..OpenRequest::path(path.clone())
    };
    h.state_mut().queue(Sent::Engine(Command::Open(request)));
    let pane = h.state().active_pane();
    step_until(&mut h, |h| {
        let docs = h.state().documents();
        docs.path(pane).is_some_and(|p| p.ends_with("Kept.epub"))
            && docs.page_count(pane).is_some_and(|n| n > 4)
    });
    (h, path)
}

/// The page and first character of the first table in the sample book.
fn first_table(h: &Harness<'static, MareaderApp>) -> Option<Spot> {
    let pane = h.state().active_pane();
    let document = &h.state().documents().reading(pane)?.document;
    (0..document.page_count()).find_map(|page| {
        let layer = document.text_layer(page).ok()?;
        let (run, _) = layer.tables.first()?;
        Some(Spot {
            page,
            char: run.start,
        })
    })
}

/// Whether the sentence lit now starts in a table cell.
fn lit_in_table(h: &Harness<'static, MareaderApp>) -> bool {
    let pane = h.state().active_pane();
    let Some(((start, _), reading)) = lit(h).zip(h.state().documents().reading(pane)) else {
        return false;
    };
    let layer = reading.document.text_layer(start.page).ok();
    layer.is_some_and(|l| l.table(start.char).is_some())
}

/// The lists the sentence lit now starts in, by which one.
fn lit_lists(h: &Harness<'static, MareaderApp>) -> Vec<usize> {
    let pane = h.state().active_pane();
    let Some(((start, _), reading)) = lit(h).zip(h.state().documents().reading(pane)) else {
        return Vec::new();
    };
    let Ok(layer) = reading.document.text_layer(start.page) else {
        return Vec::new();
    };
    let lists = layer.passages(start.char).iter();
    let lists = lists.filter(|(kind, _)| *kind == mareader_session::Passage::List);
    lists.map(|&(_, id)| id).collect()
}

/// The page and first character of the first list in the sample book.
fn first_list(h: &Harness<'static, MareaderApp>) -> Option<Spot> {
    let pane = h.state().active_pane();
    let document = &h.state().documents().reading(pane)?.document;
    (0..document.page_count()).find_map(|page| {
        let layer = document.text_layer(page).ok()?;
        let (run, _) = layer.passages.first()?;
        Some(Spot {
            page,
            char: run.start,
        })
    })
}

#[test]
fn sentences_are_lit_one_after_another_and_pages_follow() {
    let mut h = reader(2);
    start(&mut h, ReadFrom::default());
    let first = lit(&h).expect("the first sentence is lit");
    assert_eq!(first.0.page, 0);
    assert!(first.0 < first.1);
    let _ = h.get_by_label("Pause");
    let _ = h.get_by_label("Next sentence");
    step_until(&mut h, |h| lit(h) != Some(first));
    let second = lit(&h).expect("the next sentence is lit");
    assert!(second.0 >= first.1, "{second:?} comes after {first:?}");
    // Read on to the second page; the pane turns with it.
    step_until(&mut h, |h| lit(h).is_none_or(|(s, _)| s.page > 0));
    assert_eq!(lit(&h).map(|(s, _)| s.page), Some(1));
    h.run_steps(5);
    let pane = h.state().active_pane();
    assert_eq!(h.state().documents().current(pane), Some(1));
}

#[test]
fn pause_holds_the_sentence_and_previous_steps_back() {
    let mut h = reader(1);
    start(&mut h, ReadFrom::default());
    let first = lit(&h);
    step_until(&mut h, |h| lit(h) != first);
    h.get_by_label("Pause").click();
    // The voice may move on in the frame the click lands.
    h.run_steps(2);
    let _ = h.get_by_label("Play");
    let before = lit(&h);
    h.run_steps(6);
    assert_eq!(lit(&h), before, "paused, the same sentence stays lit");
    h.get_by_label("Previous sentence").click();
    h.run_steps(1);
    let back = lit(&h);
    assert!(back < before, "{back:?} is before {before:?}");
    h.get_by_label("Play").click();
    step_until(&mut h, |h| lit(h) > back);
    assert!(lit(&h) > back, "playing goes on");
}

#[test]
fn reading_starts_at_the_character_asked_for() {
    let mut h = reader(2);
    let at = Spot { page: 1, char: 0 };
    let from = ReadFrom {
        anchor: None,
        at: Some(at),
        until: None,
    };
    start(&mut h, from);
    assert_eq!(lit(&h).map(|(s, _)| s), Some(at));
}

#[test]
fn a_selection_is_read_alone_and_again_from_its_start() {
    let mut h = reader(2);
    let (at, until) = (Spot { page: 0, char: 0 }, Spot { page: 0, char: 120 });
    let from = ReadFrom {
        anchor: None,
        at: Some(at),
        until: Some(until),
    };
    start(&mut h, from);
    let first = lit(&h);
    assert_eq!(first.map(|(s, _)| s), Some(at));
    // Each sentence lit ends by the selection's end, then reading stops.
    for _ in 0..600 {
        h.run_steps(1);
        let Some((_, end)) = lit(&h) else {
            break;
        };
        assert!(end <= until, "{end:?} is past {until:?}");
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    h.run_steps(1);
    let _ = h.get_by_label("Selection read");
    // Play again reads the selection again, not the book.
    h.get_by_label("Play").click();
    step_until(&mut h, |h| lit(h).is_some());
    assert_eq!(lit(&h), first);
}

#[test]
fn the_selection_bar_reads_just_the_selection() {
    let mut h = reader(1);
    let pane = h.state().active_pane();
    let text = "The quick brown fox jumps over the lazy dog.".to_owned();
    h.state_mut().queue(Sent::Engine(Command::SelectText {
        pane,
        page: 0,
        text,
    }));
    h.run();
    h.get_by_label("Read aloud").click();
    step_until(&mut h, |h| lit(h).is_some());
    assert!(h.state().documents().selection(pane).is_none());
    let (start, _) = lit(&h).expect("the selection is lit");
    assert!(
        start.char > 100,
        "{start:?} is the selection's, not the page's"
    );
}

#[test]
fn the_reading_ends_and_says_so() {
    let mut h = reader(1);
    start(&mut h, ReadFrom::default());
    step_until(&mut h, |h| lit(h).is_none());
    h.run_steps(1);
    let _ = h.get_by_label("The end");
    h.get_by_label("Stop reading aloud").click();
    h.run_steps(2);
    assert!(!h.state().read_aloud().active());
}

#[test]
fn a_sentence_below_the_fold_is_brought_into_view() {
    let mut h = reader_sized(1, egui::vec2(900.0, 360.0));
    start(&mut h, ReadFrom::default());
    step_until(&mut h, |h| lit(h).is_none_or(|(s, _)| s.char > 250));
    let (start, end) = lit(&h).expect("a sentence far down is lit");
    h.get_by_label("Pause").click();
    h.run_steps(40);
    let pane = h.state().active_pane();
    let rects = h.state().pane_rects().to_vec();
    let (_, shown) = rects
        .into_iter()
        .find(|(p, _)| *p == pane)
        .expect("the pane");
    let chars = start.char..end.char.max(start.char + 1);
    let at = h
        .state()
        .documents()
        .hit_box(pane, 0, chars)
        .expect("drawn");
    assert!(shown.contains_rect(at), "{at:?} shows within {shown:?}");
}

#[test]
fn the_player_shows_time_left_and_seeks_to_a_page() {
    let mut h = reader(3);
    // Wide enough for the time, which the narrowest leaves out.
    h.dial(|s| s.read_aloud.player_width = Some(560.0));
    start(&mut h, ReadFrom::default());
    h.run_steps(2);
    let _ = h.get_by_label_contains("left");
    // The track's middle is the second of three pages.
    h.get_by_label("Reading position").click();
    step_until(&mut h, |h| lit(h).is_some_and(|(s, _)| s.page == 1));
    assert_eq!(lit(&h).map(|(s, _)| (s.page, s.char)), Some((1, 0)));
    h.run_steps(3);
    let pane = h.state().active_pane();
    assert_eq!(
        h.state().documents().current(pane),
        Some(1),
        "the pane turns"
    );
    // Seeking while paused stays paused.
    h.get_by_label("Pause").click();
    h.run_steps(2);
    h.get_by_label("Reading position").click();
    h.run_steps(3);
    assert!(!h.state().read_aloud().playing());
    let _ = h.get_by_label("Play");
}

#[test]
fn the_tab_lists_the_engine_voices_and_picks_one() {
    let mut h = voice_settings(1);
    assert!(h.state().read_aloud().booth.is_open());
    // The list starts folded, its pick named on the fold.
    assert!(h.query_by_label("System default").is_none());
    press(&mut h, "Voices");
    h.run_steps(2);
    // English first: the French voice waits behind the language picker.
    let _ = h.get_by_label("System default");
    assert!(h.query_by_label("Hush").is_none());
    press(&mut h, "Quiet");
    h.run_steps(2);
    let picked = h.state().settings().read_aloud.voice().map(str::to_owned);
    assert_eq!(picked.as_deref(), Some("quiet-en"));
    press(&mut h, "System default");
    h.run_steps(2);
    assert_eq!(h.state().settings().read_aloud.voice(), None);
    // The list folds away, its pick still named; the fold eases, so it waits.
    press(&mut h, "Voices");
    h.run_steps(30);
    assert!(h.query_by_label("Quiet").is_none());
    press(&mut h, "Voices");
    h.run_steps(30);
    let _ = h.get_by_label("Quiet");
}
