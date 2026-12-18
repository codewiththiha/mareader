//! Opening and scrolling PDFs, headless, with jobs run between frames.

mod reload;
mod typography;

use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;
use mareader_engine::command::Command;
use mareader_engine::documents::{OpenRequest, Placement};
use mareader_ui_egui::MareaderApp;
use mareader_ui_egui::ui_command::{Sent, UiCommand};

use crate::common::reader_200 as reader;
use crate::common::reader_kept;

fn textures(h: &Harness<'static, MareaderApp>) -> usize {
    h.ctx.tex_manager().read().num_allocated()
}

fn visible(h: &Harness<'static, MareaderApp>) -> std::ops::Range<usize> {
    let pane = h.state().active_pane();
    h.state().documents().visible(pane).unwrap_or(0..0)
}

fn sample(pages: usize) -> OpenRequest {
    let pdf = mareader_pdf::sample::pdf(pages, "A Mareader Sample");
    OpenRequest::bytes(pdf, "sample.pdf")
}

/// A file as the desktop hands it over: a path, read by a worker.
#[derive(Debug)]
struct Dropped(std::path::PathBuf);

impl egui::DroppedFile for Dropped {
    fn path(&self) -> &std::path::Path {
        &self.0
    }

    fn bytes(&self) -> Result<Vec<u8>, String> {
        std::fs::read(&self.0).map_err(|e| e.to_string())
    }
}

fn zoom(h: &Harness<'static, MareaderApp>) -> mareader_ui_egui::zoom::ZoomState {
    let pane = h.state().active_pane();
    let state = h.state().documents().zoom_state(pane);
    state.unwrap_or(mareader_ui_egui::zoom::ZoomState {
        zoom: 0.0,
        fit: None,
    })
}

fn current(h: &Harness<'static, MareaderApp>) -> usize {
    let pane = h.state().active_pane();
    h.state().documents().current(pane).unwrap_or(usize::MAX)
}

/// Opens 60 pages and wheels down to somewhere in the middle.
fn reading_page_twenty() -> Harness<'static, MareaderApp> {
    let mut h = reader(&[("pdf", "sample:60")]);
    h.hover_at(egui::pos2(450.0, 400.0));
    for _ in 0..12 {
        h.event(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(0.0, -1000.0),
            modifiers: egui::Modifiers::NONE,
            source: egui::MouseWheelSource::Wheel,
            phase: egui::TouchPhase::Move,
        });
        h.step();
    }
    h.run();
    h
}

/// A directory that goes when the test does.
fn tempdir() -> tempfile::TempDir {
    tempfile::tempdir().expect("a temporary folder")
}

/// What the engine wrote about the document read at exit.
fn session_file(dir: &std::path::Path) -> Result<String, String> {
    let path = dir.join(mareader_engine::save::SESSION_FILE);
    std::fs::read_to_string(path).map_err(|e| e.to_string())
}

/// A sample PDF on disk, deleted when dropped.
struct File(std::path::PathBuf);

impl File {
    fn sample(pages: usize, tag: &str) -> Result<Self, String> {
        let name = format!("mareader-{tag}-{}.pdf", std::process::id());
        let path = std::env::temp_dir().join(name);
        let pdf = mareader_pdf::sample::pdf(pages, "Read Last Time");
        std::fs::write(&path, pdf).map_err(|e| e.to_string())?;
        Ok(Self(path))
    }
}

impl File {
    fn book(chapters: usize, tag: &str) -> Result<Self, String> {
        let name = format!("mareader-{tag}-{}.epub", std::process::id());
        let path = std::env::temp_dir().join(name);
        let epub = mareader_epub::sample::epub(chapters, "Read Last Time");
        std::fs::write(&path, epub).map_err(|e| e.to_string())?;
        Ok(Self(path))
    }
}

impl Drop for File {
    fn drop(&mut self) {
        std::fs::remove_file(&self.0).ok();
    }
}

/// The first page's words in the active pane's book.
fn first_page(h: &Harness<'static, MareaderApp>) -> String {
    let pane = h.state().active_pane();
    let doc = h.state().documents().reading(pane).map(|r| r.document);
    let layer = doc.and_then(|d| d.text_layer(0).ok());
    layer.map_or(String::new(), |l| l.text.text(0..l.text.len()))
}

/// Runs frames in real time, for the file watch, until `done` or 6 s.
fn settle(
    h: &mut Harness<'static, MareaderApp>,
    done: impl Fn(&Harness<'static, MareaderApp>) -> bool,
) {
    for _ in 0..60 {
        if done(h) {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
        h.run_steps(2);
    }
}

fn launched(mut app: MareaderApp) -> Harness<'static, MareaderApp> {
    app.set_option("workers", "0").ok();
    let mut h = Harness::builder()
        .allow_missing_glyphs()
        .with_size(egui::vec2(900.0, 700.0))
        .with_step_dt(1.0 / 60.0)
        .with_max_steps(200)
        .build_eframe(|_| app);
    h.run_steps(3);
    h.run();
    h
}

fn open_appearance(h: &mut Harness<'static, MareaderApp>) {
    h.hover_at(egui::pos2(450.0, 20.0));
    h.run_steps(2);
    h.get_by_label("Appearance").click();
    h.run_steps(2);
}

/// Whether the open settings window shows a row labelled `label`.
fn shows(h: &Harness<'static, MareaderApp>, label: &str) -> bool {
    h.query_all_by_label(label).next().is_some()
}

fn press(h: &mut Harness<'static, MareaderApp>, pos: egui::Pos2) {
    h.hover_at(pos);
    h.step();
    for pressed in [true, false] {
        h.event(egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        });
        h.step();
    }
    h.run();
}

fn raven() -> std::path::PathBuf {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    dir.join("../epub/tests/books/the-raven-gutenberg-17192.epub")
}

#[test]
fn the_sample_opens_titled_with_its_first_page_drawn() {
    let h = reader(&[("pdf", "sample:500")]);
    assert_eq!(h.state().title(), "A Mareader Sample");
    let pane = h.state().active_pane();
    assert_eq!(h.state().documents().page_count(pane), Some(500));
    assert_eq!(visible(&h).start, 0);
    // What is on screen, plus one page of prefetch.
    let (docs, pages) = h.state().documents().stats();
    assert_eq!((docs, pages), (1, visible(&h).len() + 1));
}

#[test]
fn the_wheel_scrolls_and_only_nearby_pages_are_kept_drawn() {
    let mut h = reader(&[("pdf", "sample:10000")]);
    let pane = h.state().active_pane();
    assert_eq!(h.state().documents().page_count(pane), Some(10_000));
    h.hover_at(egui::pos2(450.0, 400.0));
    for _ in 0..20 {
        h.event(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(0.0, -2000.0),
            modifiers: egui::Modifiers::NONE,
            source: egui::MouseWheelSource::Wheel,
            phase: egui::TouchPhase::Move,
        });
        h.step();
    }
    h.run();
    let shown = visible(&h);
    assert!(shown.start > 20, "scrolled to {shown:?}");
    // Ten thousand pages, yet work and textures track the viewport.
    let (_, pages) = h.state().documents().stats();
    assert!(pages <= 40, "{pages} textures");
}

#[test]
fn closing_the_last_pane_on_a_book_frees_its_textures() {
    let mut h = reader(&[("panes", "2")]);
    let baseline = textures(&h);
    let panes = h.state().panes();
    let (first, second) = (panes[0], panes[1]);
    h.state_mut().set_option("focus", "2").ok();
    h.state_mut().set_option("pdf", "sample:30").ok();
    h.run();
    assert!(textures(&h) > baseline, "pages were uploaded");
    h.state_mut()
        .queue(Sent::Engine(Command::ClosePane(second)));
    h.run();
    assert_eq!(h.state().active_pane(), first);
    // Nothing of it is left: no document, raster, text layer or job.
    let empty = mareader_ui_egui::documents::Meter::default();
    assert_eq!(h.state().documents().meter(), empty);
    assert_eq!(textures(&h), baseline);
}

#[test]
fn a_broken_file_says_why_and_leaves_the_pane_empty() {
    let mut h = reader(&[]);
    let junk = OpenRequest::bytes(b"%PDF-1.7 nonsense".to_vec(), "Notes.pdf");
    h.state_mut().queue(Sent::Engine(Command::Open(junk)));
    h.run();
    let toast = h.state().toast().map(|t| t.message.clone());
    let cut = "Couldn't open Notes: the PDF is cut short. \
               It may not have finished downloading; download it again.";
    assert_eq!(toast.as_deref(), Some(cut));
    assert_eq!(h.state().title(), "Mareader");
}

#[test]
fn a_damaged_file_and_a_web_page_are_told_apart() {
    let mut h = reader(&[]);
    let broken = b"%PDF-1.7\nnonsense\n%%EOF\n".to_vec();
    h.state_mut()
        .queue(Sent::Engine(Command::Open(OpenRequest::bytes(
            broken, "Deed.pdf",
        ))));
    h.run();
    let toast = h.state().toast().map(|t| t.message.clone());
    let said = toast.unwrap_or_default();
    assert!(
        said.starts_with("Couldn't open Deed: the PDF is damaged."),
        "{said}"
    );
    let page = b"<html><body>Sign in</body></html>".to_vec();
    h.state_mut()
        .queue(Sent::Engine(Command::Open(OpenRequest::bytes(
            page, "Bill.pdf",
        ))));
    h.run();
    let toast = h.state().toast().map(|t| t.message.clone());
    let said = toast.unwrap_or_default();
    assert!(
        said.starts_with("Couldn't open Bill: the file isn't a PDF."),
        "{said}"
    );
}

#[test]
fn a_cut_short_file_opens_with_a_warning() {
    let mut h = reader(&[]);
    let mut bytes = mareader_pdf::sample::pdf(3, "Partial");
    bytes.truncate(bytes.len() - "%%EOF\n".len());
    h.state_mut()
        .queue(Sent::Engine(Command::Open(OpenRequest::bytes(
            bytes,
            "Partial.pdf",
        ))));
    h.run();
    let toast = h.state().toast().cloned();
    let tone = toast.as_ref().map(|t| t.tone);
    assert_eq!(tone, Some(mareader_engine::toast::Tone::Warning));
    let said = toast.map(|t| t.message).unwrap_or_default();
    assert_eq!(said, "Partial looks cut short; some pages may be missing.");
    assert_ne!(h.state().title(), "Mareader", "it opened");
}

#[test]
fn an_epub_opens_titled_with_its_pages_drawn() {
    let h = reader(&[("epub", "sample:3")]);
    assert_eq!(h.state().title(), "A Mareader Book");
    let pane = h.state().active_pane();
    let pages = h.state().documents().page_count(pane);
    // Three chapters, each opening a page and running onto another.
    assert!(pages.is_some_and(|n| n >= 6), "{pages:?}");
    assert!(h.state().settings_scope().book());
    let (docs, drawn) = h.state().documents().stats();
    assert_eq!((docs, drawn), (1, visible(&h).len() + 1));
}

#[test]
fn a_broken_epub_says_why() {
    let mut h = reader(&[]);
    let book = OpenRequest::bytes(b"PK\x03\x04 not really".to_vec(), "Dune.epub");
    h.state_mut().queue(Sent::Engine(Command::Open(book)));
    h.run_steps(3);
    let toast = h.state().toast().map(|t| t.message.clone());
    assert!(
        toast.as_ref().is_some_and(|t| t.contains("EPUB")),
        "{toast:?}"
    );
}

#[test]
fn bigger_type_sets_an_open_book_again_at_the_page_read() {
    let mut h = reader(&[("epub", "sample:6")]);
    let pane = h.state().active_pane();
    let view = mareader_engine::pane::ViewMode::Single;
    h.state_mut().queue(Sent::Engine(Command::View(view)));
    // A single page takes the pane's size: the book is set again first.
    h.run();
    let before = h.state().documents().page_count(pane).unwrap_or(0);
    let read = before / 2;
    h.state_mut()
        .queue(Sent::Engine(Command::GoTo { pane, page: read }));
    h.run();
    let document = |h: &Harness<'static, MareaderApp>| {
        let reading = h.state().documents().reading(pane);
        reading.map(|r| r.document)
    };
    let place = document(&h).and_then(|d| d.anchor(read));
    assert!(place.is_some(), "an EPUB page has a place");
    h.state_mut().set_option("text_size", "26").ok();
    h.run();
    let after = h.state().documents().page_count(pane).unwrap_or(0);
    assert!(after > before, "{after} > {before}");
    // The page read now holds the old place: it starts at or before it.
    let current = h.state().documents().current(pane).unwrap_or(0);
    let book = document(&h);
    let start = book.as_ref().and_then(|d| d.anchor(current));
    let next = book.as_ref().and_then(|d| d.anchor(current + 1));
    assert!(start.is_some() && start <= place, "{start:?} {place:?}");
    assert!(next.is_none() || next > place, "{next:?} {place:?}");
    // The old book is closed, its pages with it.
    let (docs, _) = h.state().documents().stats();
    assert_eq!(docs, 1);
}

#[test]
fn a_book_s_vertical_strip_streams_one_column_edge_to_edge() {
    use mareader_engine::pane::Step;
    use mareader_engine::pane::ZoomCommand;
    let options = [
        ("epub", "sample:6"),
        ("book_layout", "true"),
        ("column", "left"),
    ];
    let mut h = reader(&options);
    let pane = h.state().active_pane();
    let vertical = Some(mareader_engine::pane::ViewMode::Vertical);
    assert_eq!(h.state().documents().mode(pane), vertical);
    for _ in 0..8 {
        h.state_mut()
            .queue(Sent::Engine(Command::Zoom(ZoomCommand::Step(Step::Out))));
    }
    h.run();
    // Each page's column, and where its band ends, on screen.
    let columns = |h: &Harness<'static, MareaderApp>| {
        let reading = h.state().documents().reading(pane);
        let book = reading.map(|r| r.document);
        let bands = book.as_ref().and_then(|d| d.bands()).unwrap_or(&[]);
        let sheets = h.state().documents().sheets(pane);
        let cut = |s: &mareader_ui_egui::selection::Sheet| {
            let b = bands.get(s.page)?;
            let left = s.rect.left() + b.x * s.scale;
            let top = s.rect.top() + b.y * s.scale;
            Some((left, top, top + b.height * s.scale))
        };
        sheets.iter().filter_map(cut).collect::<Vec<_>>()
    };
    let cuts = columns(&h);
    assert!(cuts.len() >= 3, "{cuts:?}");
    for pair in cuts.windows(2) {
        let [(left, _, bottom), (next_left, top, _)] = pair else {
            continue;
        };
        // No gaps (sheets round alone), one column though book layout shifts.
        assert!((bottom - top).abs() < 2.0, "{pair:?}");
        assert!((left - next_left).abs() < 1.5, "{pair:?}");
    }
    let pane_left = h
        .state()
        .pane_rects()
        .first()
        .map_or(0.0, |(_, r)| r.left());
    let left = cuts.first().map_or(0.0, |c| c.0);
    assert!((left - pane_left - 16.0).abs() < 1.5, "{left} {pane_left}");
    h.state_mut().set_option("column", "right").ok();
    h.run();
    let right = columns(&h).first().map_or(0.0, |c| c.0);
    assert!(right > left + 50.0, "{right} > {left}");
}
