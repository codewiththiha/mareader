//! Integration tests for route history, multi-pane persistence, and recents.

use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

use mareader_engine::command::Command;
use mareader_engine::documents::{OpenRequest, Placement};
use mareader_engine::host::Fake;
use mareader_engine::library::{Action as LibAction, Scope as LibScope};
use mareader_engine::pane::ViewMode;
use mareader_engine::route::Route;
use mareader_engine::session::Session;
use mareader_engine::space::Room;
use mareader_settings::HistoryReach;
use mareader_workspace::{PaneId, SplitAxis};

fn write_pdf(dir: &std::path::Path, name: &str, pages: usize, title: &str) -> PathBuf {
    let path = dir.join(name);
    let bytes = mareader_pdf::sample::pdf(pages, title);
    fs::write(&path, bytes).expect("sample pdf");
    path
}

#[test]
fn multipane_session_and_history_persist_and_reopen_across_launches() {
    let dir = tempfile::tempdir().expect("tempdir");
    let pdf_a = write_pdf(dir.path(), "alpha.pdf", 12, "Alpha");
    let pdf_b = write_pdf(dir.path(), "beta.pdf", 16, "Beta");

    let mut s1 = Session::headless(Arc::new(Fake::under(dir.path())));
    let mut open_a = OpenRequest::path(pdf_a.clone());
    open_a.page = 4;
    s1.execute(Command::Open(open_a), 1.0);
    s1.pump();
    let p1 = s1.active();
    s1.execute(Command::View(ViewMode::Spread), 1.1);

    s1.execute(Command::Split(SplitAxis::Horizontal), 2.0);
    let p2 = s1.active();
    assert_ne!(p1, p2);
    let mut open_b = OpenRequest::path(pdf_b.clone());
    open_b.pane = Some(p2);
    open_b.placement = Placement::Into;
    open_b.page = 9;
    s1.execute(Command::Open(open_b), 2.1);
    s1.pump();

    s1.execute(Command::ShowRoute(Route::Library), 3.0);
    s1.execute(Command::Library(LibAction::Scope(LibScope::Missing)), 3.1);
    s1.execute(Command::ShowSpace(Room::Words), 4.0);
    s1.sync_dict_query("ephemeral".into());
    s1.execute(Command::ShowRoute(Route::Dictionary), 5.0);
    s1.execute(Command::ShowRoute(Route::Reader), 6.0);

    let last = s1.last_document();
    s1.settle(last);

    let mut s2 = Session::headless(Arc::new(Fake::under(dir.path())));
    assert!(s2.resume_session(10.0));
    s2.pump();

    assert_eq!(s2.route(), Route::Reader);
    assert_eq!(s2.tree().panes(), vec![p1, p2]);
    assert_eq!(s2.active(), p2);
    assert_eq!(s2.documents().current(p1), Some(4));
    assert_eq!(s2.documents().current(p2), Some(9));
    assert_eq!(s2.documents().mode(p1), Some(ViewMode::Spread));
    assert!(s2.can_go_back());
    assert!(!s2.recent_sessions().is_empty());

    s2.execute(Command::NavigateBack, 11.0);
    assert_eq!(s2.route(), Route::Dictionary);
    assert_eq!(s2.dict_query(), "ephemeral");

    s2.execute(Command::NavigateBack, 12.0);
    assert_eq!(s2.route(), Route::Space);
    assert_eq!(s2.room(), Room::Words);

    s2.execute(Command::NavigateBack, 13.0);
    assert_eq!(s2.route(), Route::Library);
    assert_eq!(s2.library().scope, LibScope::Missing);

    s2.execute(Command::NavigateBack, 14.0);
    assert_eq!(s2.route(), Route::Library);
    assert_eq!(s2.library().scope, LibScope::All);

    s2.execute(Command::NavigateForward, 15.0);
    assert_eq!(s2.route(), Route::Library);
    assert_eq!(s2.library().scope, LibScope::Missing);
}

#[test]
fn opening_from_non_reader_route_resets_multipane_to_single_and_keeps_recent() {
    let dir = tempfile::tempdir().expect("tempdir");
    let pdf_a = write_pdf(dir.path(), "a.pdf", 8, "Book A");
    let pdf_b = write_pdf(dir.path(), "b.pdf", 8, "Book B");
    let pdf_c = write_pdf(dir.path(), "c.pdf", 8, "Book C");
    let pdf_d = write_pdf(dir.path(), "d.pdf", 8, "Book D");

    let mut s = Session::headless(Arc::new(Fake::under(dir.path())));
    s.execute(Command::Open(OpenRequest::path(pdf_a)), 1.0);
    s.pump();
    let mut split_b = OpenRequest::path(pdf_b);
    split_b.placement = Placement::Beside;
    s.execute(Command::Open(split_b), 2.0);
    s.pump();
    assert_eq!(s.tree().len(), 2);

    s.execute(Command::ShowRoute(Route::Library), 3.0);
    assert_eq!(s.recent_sessions().len(), 2);
    assert_eq!(s.recent_sessions()[0].panes.len(), 2);
    assert_eq!(s.recent_sessions()[1].panes.len(), 1);

    // Plain open from Library resets the multi-pane workspace to 1 pane.
    s.execute(Command::Open(OpenRequest::path(pdf_c)), 4.0);
    s.pump();

    assert_eq!(s.route(), Route::Reader);
    assert_eq!(s.tree().panes(), vec![PaneId(1)]);
    assert_eq!(s.recent_sessions().len(), 3);
    assert_eq!(s.recent_sessions()[0].panes.len(), 1);
    assert_eq!(s.recent_sessions()[1].panes.len(), 2);

    s.execute(Command::OpenRecentSession(1), 5.0);
    s.pump();
    assert_eq!(s.tree().len(), 2);

    // Explicit "Open in split" from Library extends the multi-pane layout!
    s.execute(Command::ShowRoute(Route::Library), 5.5);
    let mut split_d = OpenRequest::path(pdf_d);
    split_d.placement = Placement::Beside;
    s.execute(Command::Open(split_d), 5.8);
    s.pump();
    assert_eq!(s.route(), Route::Reader);
    assert_eq!(s.tree().len(), 3);

    s.execute(Command::NavigateBack, 6.0);
    assert_eq!(s.route(), Route::Library);
    s.execute(Command::NavigateBack, 6.2);
    s.pump();
    assert_eq!(s.route(), Route::Reader);
    assert_eq!(s.tree().len(), 2);
}

#[test]
fn empty_query_search_suggests_recent_books_and_workspace_recent_sessions_setting_updates() {
    use mareader_engine::library::SearchAction;

    let dir = tempfile::tempdir().expect("tempdir");
    let mut s = Session::headless(Arc::new(Fake::under(dir.path())));
    s.execute(Command::Library(LibAction::Seed(5)), 1.0);
    assert!(s.library().search.suggestions.is_none());

    // Empty-query Suggest opens default rows without lighting row 0.
    s.execute(
        Command::Library(LibAction::Search(SearchAction::Suggest)),
        2.0,
    );
    assert!(s.library().search.open);
    assert_eq!(s.library().search.lit, None);
    let cached = s
        .library()
        .search
        .suggestions
        .as_ref()
        .map(|(_, _, rows)| rows.len())
        .unwrap_or(0);
    assert!(cached > 0);

    // Down arrow lights row 0 even when the query is empty.
    s.execute(
        Command::Library(LibAction::Search(SearchAction::Move(1))),
        2.1,
    );
    assert_eq!(s.library().search.lit, Some(0));

    // Escape closes the dropdown while keeping the empty query.
    s.execute(
        Command::Library(LibAction::Search(SearchAction::Close)),
        2.2,
    );
    assert!(!s.library().search.open);

    // workspace.recent_sessions updates and clamps cleanly to 0..=8.
    assert_eq!(s.settings().workspace.recent_sessions, 3);
    s.execute(
        Command::SetField {
            path: "workspace.recent_sessions".into(),
            value: "20".into(),
        },
        3.0,
    );
    assert_eq!(s.settings().workspace.recent_sessions, 8);
    s.execute(
        Command::SetField {
            path: "workspace.recent_sessions".into(),
            value: "0".into(),
        },
        3.1,
    );
    assert_eq!(s.settings().workspace.recent_sessions, 0);

    // LibraryClick::Split still resets panes on plain Library OpenBook.
    let pdf_a = write_pdf(dir.path(), "la.pdf", 6, "Lib A");
    let pdf_b = write_pdf(dir.path(), "lb.pdf", 6, "Lib B");
    let pdf_c = write_pdf(dir.path(), "lc.pdf", 6, "Lib C");
    s.execute(
        Command::SetField {
            path: "workspace.library_click".into(),
            value: "\"split\"".into(),
        },
        3.5,
    );
    s.execute(Command::Open(OpenRequest::path(pdf_a)), 4.0);
    s.pump();
    let mut sb = OpenRequest::path(pdf_b);
    sb.placement = Placement::Beside;
    s.execute(Command::Open(sb), 4.2);
    s.pump();
    let mut sc = OpenRequest::path(pdf_c.clone());
    sc.placement = Placement::Into;
    s.execute(Command::Open(sc), 4.4);
    s.pump();
    assert_eq!(s.tree().len(), 2);

    let canon_c = pdf_c.canonicalize().unwrap_or(pdf_c);
    if let Some(book_c) = s.library().model().book_at(&canon_c) {
        s.execute(Command::ShowRoute(Route::Library), 5.0);
        s.execute(Command::OpenBook(book_c), 5.2);
        s.pump();
        assert_eq!(s.route(), Route::Reader);
        assert_eq!(s.tree().len(), 1);
    }
}

#[test]
fn removing_books_and_serializing_blobs_prunes_history_and_recent_sessions() {
    use mareader_engine::library::BookAction;
    use mareader_engine::save;

    let dir = tempfile::tempdir().expect("tempdir");
    let pdf_a = write_pdf(dir.path(), "ra.pdf", 8, "Removable A");
    let pdf_b = write_pdf(dir.path(), "rb.pdf", 8, "Surviving B");
    let canon_a = pdf_a.canonicalize().unwrap_or_else(|_| pdf_a.clone());

    let mut s = Session::headless(Arc::new(Fake::under(dir.path())));
    s.execute(Command::Open(OpenRequest::path(pdf_a.clone())), 1.0);
    s.pump();
    let mut split_b = OpenRequest::path(pdf_b);
    split_b.placement = Placement::Beside;
    s.execute(Command::Open(split_b), 2.0);
    s.pump();
    assert_eq!(s.tree().len(), 2);

    s.execute(Command::ShowRoute(Route::Library), 3.0);
    assert_eq!(s.recent_sessions().len(), 2);
    assert_eq!(s.recent_sessions()[0].panes.len(), 2);

    // Wait for background library measurement, then remove Book A.
    for _ in 0..50 {
        s.pump();
        if s.library().model().book_at(&canon_a).is_some() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let book_a = s
        .library()
        .model()
        .book_at(&canon_a)
        .or_else(|| s.library().model().book_at(&pdf_a));
    if let Some(book_a) = book_a {
        s.execute(
            Command::Library(LibAction::Book(BookAction::Remove {
                books: vec![book_a],
                shelves: Vec::new(),
                links: Vec::new(),
                cascade: false,
                forget: false,
            })),
            4.0,
        );
    } else {
        s.execute(
            Command::ForgetPositions {
                books: Vec::new(),
                paths: vec![pdf_a, canon_a],
            },
            4.0,
        );
    }
    assert_eq!(s.recent_sessions().len(), 1);
    assert_eq!(s.recent_sessions()[0].panes.len(), 1);

    // Session::blobs() encodes v2 session.json and round-trips cleanly.
    let last = s.last_document();
    s.settle(last);
    let blobs = s.blobs().expect("blobs");
    let settings_json = blobs
        .iter()
        .find(|(k, _)| *k == save::SETTINGS_FILE)
        .map(|(_, v)| v.clone());
    let session_json = blobs
        .iter()
        .find(|(k, _)| *k == save::SESSION_FILE)
        .map(|(_, v)| v.clone());
    let loaded = save::parse(settings_json, session_json);
    let saved = loaded.saved.expect("v2 saved session");
    assert_eq!(saved.route, Route::Library);
    assert_eq!(saved.recent_sessions.items().len(), 1);

    // RemoveRecentSession clears the remaining entry cleanly.
    s.execute(Command::RemoveRecentSession(0), 5.0);
    assert!(s.recent_sessions().is_empty());
}

#[test]
fn routes_only_history_skips_books_both_ways_until_the_setting_changes() {
    let dir = tempfile::tempdir().expect("tempdir");
    let pdf = write_pdf(dir.path(), "book.pdf", 8, "Book");
    let mut s = Session::headless(Arc::new(Fake::under(dir.path())));

    let mut routes = s.settings().clone();
    routes.workspace.history_reach = HistoryReach::Routes;
    s.execute(Command::SetSettings(Box::new(routes)), 0.5);
    s.execute(Command::Open(OpenRequest::path(pdf)), 1.0);
    s.pump();
    s.execute(Command::ShowRoute(Route::Library), 2.0);
    s.execute(Command::ShowRoute(Route::Dictionary), 3.0);

    // The book sits behind the library, so Back stops at the library.
    s.execute(Command::NavigateBack, 4.0);
    assert_eq!(s.route(), Route::Library);
    assert!(!s.can_go_back(), "the book is skipped, nothing is left");
    s.execute(Command::NavigateBack, 5.0);
    assert_eq!(s.route(), Route::Library, "Back does not reopen the book");

    s.execute(Command::NavigateForward, 6.0);
    assert_eq!(s.route(), Route::Dictionary);
    assert!(!s.can_go_forward());

    // Switching the setting back brings the book into Back again.
    let mut everything = s.settings().clone();
    everything.workspace.history_reach = HistoryReach::RoutesAndBooks;
    s.execute(Command::SetSettings(Box::new(everything)), 7.0);
    assert!(s.can_go_back());
    s.execute(Command::NavigateBack, 8.0);
    assert_eq!(s.route(), Route::Library);
    s.execute(Command::NavigateBack, 9.0);
    assert_eq!(s.route(), Route::Reader);
    assert!(s.documents().current(s.active()).is_some());
}
