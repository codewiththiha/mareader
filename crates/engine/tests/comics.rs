//! Engine tests for CBZ, CB7, and CBR comic reading and library filing.

use std::sync::Arc;
use std::time::{Duration, Instant};

use mareader_comic::{PREVIEW_THRESHOLD, sample};
use mareader_engine::command::Command;
use mareader_engine::documents::OpenRequest;
use mareader_engine::host::Fake;
use mareader_engine::options;
use mareader_engine::pane::ViewMode;
use mareader_engine::session::Session;
use mareader_library::Format;

const WAIT: Duration = Duration::from_secs(5);

fn wait_until(timeout: Duration, mut pred: impl FnMut() -> bool) -> bool {
    let start = Instant::now();
    while start.elapsed() < timeout {
        if pred() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    false
}

#[test]
fn cbz_and_cb7_open_stream_record_formats_and_hide_typography() -> Result<(), String> {
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let cbz_path = dir.path().join("manga.cbz");
    let cb7_path = dir.path().join("solid.cb7");
    std::fs::write(&cbz_path, sample::manga_cbz(8, "Wind Blade")).map_err(|e| e.to_string())?;
    std::fs::write(&cb7_path, sample::cb7(10, "Solid Odyssey")).map_err(|e| e.to_string())?;

    let mut session = Session::new(Arc::new(Fake::default()), Arc::new(|| {}));
    session.wire_library(dir.path().join("library"));
    assert!(wait_until(WAIT, || {
        session.tick(0.5);
        !session.library().loading()
    }));
    session.execute(Command::Open(OpenRequest::path(cbz_path.clone())), 1.0);
    let pane = session.active();
    assert!(wait_until(WAIT, || {
        session.pump();
        session.documents().page_count(pane) == Some(8)
    }));
    session.library_observe(|_, _| None);
    assert!(wait_until(WAIT, || {
        session.tick(1.5);
        session.library_model().books().count() == 1
    }));
    session.drain();

    assert!(!session.documents().reflowable(pane));
    assert!(session.documents().typography(pane).is_none());
    let doc = session
        .documents()
        .document_of(pane)
        .ok_or("missing document")?;
    let place = session.documents().place(pane).ok_or("missing place")?;
    assert!(doc.right_to_left());
    assert_eq!(place.lead, 1);

    session.execute(Command::View(ViewMode::Spread), 2.0);
    assert_eq!(session.documents().mode(pane), Some(ViewMode::Spread));

    session.execute(Command::Open(OpenRequest::path(cb7_path.clone())), 3.0);
    assert!(wait_until(WAIT, || {
        session.pump();
        session.documents().page_count(pane) == Some(10)
    }));
    session.library_observe(|_, _| None);
    assert!(wait_until(WAIT, || {
        session.tick(4.0);
        session.library_model().books().count() == 2
    }));
    session.drain();

    let cbr_path = dir.path().join("chronicle.cbr");
    std::fs::write(&cbr_path, sample::cbr(9, "Rar Chronicle")).map_err(|e| e.to_string())?;
    session.execute(Command::Open(OpenRequest::path(cbr_path)), 4.5);
    assert!(wait_until(WAIT, || {
        session.pump();
        session.documents().page_count(pane) == Some(9)
    }));
    session.library_observe(|_, _| None);
    assert!(wait_until(WAIT, || {
        session.tick(5.5);
        session.library_model().books().count() == 3
    }));
    session.drain();

    let formats: Vec<Format> = session.library_model().books().map(|b| b.format).collect();
    assert!(formats.contains(&Format::Cbz));
    assert!(formats.contains(&Format::Cb7));
    assert!(formats.contains(&Format::Cbr));
    Ok(())
}

#[test]
fn cli_comic_options_and_progressive_omnibus_preserve_reading_page() -> Result<(), String> {
    let mut session = Session::new(Arc::new(Fake::default()), Arc::new(|| {}));
    let cmds = options::parse("cbr", "manga:6", &session).ok_or("missing cbr option")??;
    for cmd in cmds {
        session.execute(cmd, 1.0);
    }
    let pane = session.active();
    assert!(wait_until(WAIT, || {
        session.pump();
        session.documents().page_count(pane) == Some(6)
    }));
    session.drain();

    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let omnibus = dir.path().join("omnibus.cb7");
    let total = PREVIEW_THRESHOLD + 12;
    std::fs::write(&omnibus, sample::cb7(total, "Omnibus")).map_err(|e| e.to_string())?;

    let mut req = OpenRequest::path(omnibus);
    req.page = total - 3;
    session.execute(Command::Open(req), 4.0);
    assert!(wait_until(WAIT, || {
        session.pump();
        session.documents().page_count(pane) == Some(total)
    }));
    session.execute(
        Command::GoTo {
            pane,
            page: total - 2,
        },
        5.0,
    );
    assert_eq!(session.documents().current(pane), Some(total - 2));
    Ok(())
}
