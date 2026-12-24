//! The library: opens are recorded, positions kept, books reopened.

mod catalog_lookup;
mod details_sheet;
mod folders;
mod imports;
mod meta_edit;
pub(crate) mod online_sheet;
mod picks;
mod scroll_page;
mod shelves;
mod support;

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT as _, Queryable as _};
use mareader_engine::library::{Action, BookAction, Named, SearchAction, Sheet, ShelfAction};
use mareader_engine::library::{Pick, PickAction};
use mareader_engine::{command::Command, host::Machine};
use mareader_library::{
    BookId, CoverFit, Format, Home, Layout, Library, LinkId, LinkTo, Move, Origin, ShelfId, SortKey,
};
use mareader_settings::Bar;
use mareader_ui_egui::MareaderApp;
use mareader_ui_egui::ui_command::{Sent, UiCommand};

use crate::common::{act, carry, go_to, reader, release, until};

/// Canonical, as the library records it; opens take any spelling.
fn fixture(name: &str) -> PathBuf {
    long(name).canonicalize().unwrap()
}

/// The fixture by way of `crates/ui-egui/..`.
fn long(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../epub/tests/books");
    dir.join(name)
}

fn raven() -> PathBuf {
    fixture("the-raven-gutenberg-17192.epub")
}

fn harness(app: MareaderApp) -> Harness<'static, MareaderApp> {
    let mut h = Harness::builder()
        .allow_missing_glyphs()
        .with_size(egui::vec2(900.0, 700.0))
        .with_step_dt(1.0 / 60.0)
        .with_max_steps(400)
        .build_eframe(|_| app);
    h.run_steps(3);
    h.run();
    h
}

fn open(h: &mut Harness<'static, MareaderApp>, key: &str, value: &str) {
    h.state_mut().set_option(key, value).ok();
    h.run();
}

fn library<'a>(h: &'a Harness<'static, MareaderApp>) -> &'a Library {
    h.state().library()
}

/// A press of `button` at `pos`, the way a pointer makes it.
fn press(h: &mut Harness<'static, MareaderApp>, pos: egui::Pos2, button: egui::PointerButton) {
    h.hover_at(pos);
    h.step();
    for pressed in [true, false] {
        h.event(egui::Event::PointerButton {
            pos,
            button,
            pressed,
            modifiers: egui::Modifiers::NONE,
        });
        h.step();
    }
    h.run();
}

/// The page the focused pane shows, as the library would record it.
fn page(h: &Harness<'static, MareaderApp>) -> usize {
    h.state().last_document().map_or(usize::MAX, |d| d.page)
}

/// What the app holds, for a failing assertion's message.
fn state(h: &Harness<'static, MareaderApp>) -> String {
    let app = h.state();
    let pane = app.active_pane();
    let open = app.documents().reading(pane).map(|r| r.name);
    let toast = app.toast().map(|t| t.message.clone());
    let books: Vec<_> = app.library().books().map(|b| b.locations.clone()).collect();
    format!(
        "open {open:?}, title {}, toast {toast:?}, books {books:?}",
        app.title()
    )
}

fn top(h: &Harness<'static, MareaderApp>, label: &str) -> f32 {
    h.get_by_label(label).rect().top()
}

const NOTES: &[u8] = b"---\ntitle: Field Notes\nauthor: A. Walker\n---\n\n# One\n\nText.\n";

fn raven_bytes() -> Vec<u8> {
    std::fs::read(raven()).unwrap()
}

/// Writes a file an hour old, so no scan waits for it to settle.
fn put(dir: &Path, name: &str, bytes: &[u8]) -> PathBuf {
    let path = dir.join(name);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, bytes).unwrap();
    let old = SystemTime::now() - Duration::from_secs(3_600);
    let file = std::fs::File::options().write(true).open(&path).unwrap();
    file.set_modified(old).unwrap();
    path.canonicalize().unwrap()
}

fn toast(h: &Harness<'static, MareaderApp>) -> String {
    let toast = h.state().toast().map(|t| t.message.clone());
    toast.unwrap_or_default()
}

fn moved(from: &Path, to: &Path) -> PathBuf {
    std::fs::create_dir_all(to.parent().unwrap()).unwrap();
    std::fs::rename(from, to).unwrap();
    to.canonicalize().unwrap()
}

/// The note an import that found nothing new shows; closing lights its shelf.
fn nothing_new(h: &mut Harness<'static, MareaderApp>) -> ShelfId {
    let sheet = h.state().library_state().sheet().cloned();
    let Some(Sheet::Note {
        shelf,
        returned: false,
    }) = sheet
    else {
        panic!("no note: {sheet:?}\n{}", state(h));
    };
    assert!(shows(h, "Nothing new to import"));
    h.get_by_label("Show the shelf").click();
    h.run();
    assert!(h.state().library_state().sheet().is_none());
    assert_eq!(
        h.state().library_state().revealed(),
        Some(Pick::Shelf(shelf))
    );
    shelf
}

/// Opens the plus card's menu and picks `entry`.
fn from_add_menu(h: &mut Harness<'static, MareaderApp>, entry: &str) {
    h.get_by_label("Add books").click();
    h.run();
    h.get_by_label(entry).click();
    h.run();
}

/// Reads a folder in place and watches it, every file counted.
fn read_in(root: impl Into<PathBuf>) -> Action {
    let opts = mareader_library::Options {
        watch: true,
        min_size: 0,
        ..mareader_library::Options::default()
    };
    let root = root.into();
    Action::ImportFolder { root, opts }
}

fn open_shelf(h: &Harness<'static, MareaderApp>) -> Option<ShelfId> {
    h.state().library_state().at()
}

fn shelve(h: &mut Harness<'static, MareaderApp>, action: ShelfAction) {
    act(h, Action::Shelf(action));
}

/// Carries books from one level to another, as a drop does.
fn file(books: &[BookId], from: Option<ShelfId>, to: Option<ShelfId>, keep: bool) -> ShelfAction {
    ShelfAction::Carry(Move {
        books: books.to_vec(),
        shelves: Vec::new(),
        links: Vec::new(),
        from,
        to,
        keep,
        before: None,
    })
}

/// A shelf made through the page's own action, at the top level.
fn new_shelf(h: &mut Harness<'static, MareaderApp>, name: &str) -> ShelfId {
    shelve(h, ShelfAction::New);
    let id = open_shelf(h).expect("a new shelf opens");
    act(h, Action::Rename(Named::Shelf(id), name.into()));
    shelve(h, ShelfAction::GoTo(None));
    id
}

/// The field a name is typed in; the bar's search is the other.
fn name_field<'a>(h: &'a Harness<'static, MareaderApp>) -> egui_kittest::Node<'a> {
    let search = Some(mareader_ui_egui::library::search::LABEL.to_owned());
    let mut fields =
        (h.get_all_by_role(Role::TextInput)).filter(|n| n.accesskit_node().label() != search);
    fields.next().expect("a name field")
}

fn title_of(h: &Harness<'static, MareaderApp>, n: usize) -> String {
    let mut books: Vec<_> = library(h).books().collect();
    books.sort_by_key(|b| b.id);
    books[n].title.value.clone()
}

fn book_id(h: &Harness<'static, MareaderApp>, n: usize) -> BookId {
    let mut ids: Vec<BookId> = library(h).books().map(|b| b.id).collect();
    ids.sort();
    ids[n]
}

/// Opens the crumb menu of the shelf on the page and picks Rename….
fn rename_from_crumb(h: &mut Harness<'static, MareaderApp>, name: &str) {
    let options = format!("{name} shelf options");
    h.get_by_role_and_label(Role::Button, &options).click();
    h.run();
    h.get_by_label("Rename…").click();
    h.run();
}

fn picks(h: &Harness<'static, MareaderApp>) -> Vec<BookId> {
    h.state().library_state().picks().books()
}

fn book(h: &mut Harness<'static, MareaderApp>, action: BookAction) {
    act(h, Action::Book(action));
}

/// The Raven, read to page 2, and a twin of it.
fn raven_and_twin(h: &mut Harness<'static, MareaderApp>, path: &Path) -> (BookId, BookId) {
    go_to(h, 2);
    h.run_steps(3);
    let id = library(h).book_at(path).unwrap();
    book(h, BookAction::Twin(id));
    let twin = library(h).books().find(|b| b.twin_of.value == Some(id));
    (
        id,
        twin.map(|b| b.id).unwrap_or_else(|| panic!("{}", state(h))),
    )
}

/// A library kept in `dir/library`, its page showing.
fn kept_in(dir: &Path) -> Harness<'static, MareaderApp> {
    let mut app = MareaderApp::wired(Machine::library(dir.join("library")));
    app.set_option("workers", "0").ok();
    app.set_option("library", "show").ok();
    harness(app)
}

/// Steps the import sheet's size floor down to nothing.
fn every_size(h: &mut Harness<'static, MareaderApp>) {
    for _ in 0..3 {
        h.get_by_label("Smaller files count too").click();
        h.run_steps(30);
    }
}

fn note(title: &str) -> Vec<u8> {
    format!("---\ntitle: {title}\n---\n\n# {title}\n\nText.\n").into_bytes()
}

/// The crumb menu's word on a shelf a watched folder cut.
const WATCHED_NOTE: &str = "Cut from a watched folder: removing takes it off the list, and it \
                            returns if the folder places a book here again.";

fn shows(h: &Harness<'static, MareaderApp>, label: &str) -> bool {
    h.query_all_by_label(label).next().is_some()
}

/// A link made straight on the model, named, where the page is.
fn make_link(h: &mut Harness<'static, MareaderApp>, target: LinkTo, name: &str) -> LinkId {
    let id = h.state_mut().seed_library_link(target, name).unwrap();
    h.run();
    id
}

#[test]
fn an_opened_book_is_recorded_once_and_reopens_where_it_was_left() {
    let path = raven();
    let mut h = reader(&[("epub", path.to_str().unwrap())]);
    let id = library(&h).book_at(&path);
    let id = id.unwrap_or_else(|| panic!("{path:?} not recorded: {}", state(&h)));
    let book = library(&h).book(id).unwrap();
    assert_eq!(book.format, Format::Epub);
    assert!(!book.title.value.is_empty());
    let pages = h.state().documents().page_count(h.state().active_pane());
    assert!(pages.unwrap_or(0) > 3, "{pages:?}");
    go_to(&mut h, 2);
    assert_eq!(library(&h).position(id).map(|p| p.page), Some(2));
    // Something else, then the book again: page 2, still one book.
    open(&mut h, "pdf", "sample:5");
    assert_eq!(h.state().title(), "A Mareader Sample");
    // Any spelling of the file finds its book.
    let long = long("the-raven-gutenberg-17192.epub");
    open(&mut h, "epub", long.to_str().unwrap());
    assert_eq!(page(&h), 2);
    assert_eq!(library(&h).len(), 1, "samples aren't files, so not books");
}

#[test]
fn text_files_are_recorded_as_themselves() {
    let path = fixture("river.md");
    let h = reader(&[("epub", path.to_str().unwrap())]);
    let id = library(&h).book_at(&path);
    let id = id.unwrap_or_else(|| panic!("{path:?} not recorded: {}", state(&h)));
    assert_eq!(
        library(&h).book(id).map(|b| b.format),
        Some(Format::Markdown)
    );
}

#[test]
fn the_library_page_opens_a_book_where_it_was_left() {
    let path = raven();
    let mut h = reader(&[("epub", path.to_str().unwrap())]);
    go_to(&mut h, 3);
    open(&mut h, "pdf", "sample:5");
    h.state_mut().queue(Sent::Ui(UiCommand::ShowLibrary));
    h.run();
    assert!(h.state().library_showing());
    assert!(h.query_by_label("1 book").is_some(), "{}", state(&h));
    let title = library(&h).recent()[0].title.value.clone();
    h.get_by_label(&title).click();
    h.run();
    assert!(!h.state().library_showing());
    assert_eq!(page(&h), 3);
    assert_eq!(h.state().last_document().map(|d| d.path), Some(path));
}

#[test]
fn escape_never_leaves_the_library_by_itself() {
    let mut h = reader(&[("library", "show")]);
    assert!(h.query_by_label("Your library is empty").is_some());
    h.key_press(egui::Key::Escape);
    h.run();
    assert!(
        h.state().library_showing(),
        "nothing to clear, so nothing happens"
    );
    open(&mut h, "pdf", "sample:5");
    assert!(!h.state().library_showing(), "an open shows the reader");
    h.state_mut().queue(Sent::Ui(UiCommand::ShowLibrary));
    h.run();
    h.key_press(egui::Key::Escape);
    h.run();
    assert!(
        h.state().library_showing(),
        "Escape does not go back to the reader"
    );
}

#[test]
fn a_missing_book_asks_where_it_went_instead_of_opening() {
    let mut h = reader(&[("books", "4"), ("library", "show")]);
    assert!(h.query_by_label("4 books").is_some());
    let missing = library(&h).books().find(|b| b.missing()).unwrap();
    let title = missing.title.value.clone();
    h.get_by_label(&title).click();
    h.run();
    assert!(h.state().library_showing());
    assert!(h.query_by_label(&format!("Find “{title}”")).is_some());
    assert!(h.query_by_label("Choose the file…").is_some());
    assert!(h.query_by_label("Search a folder…").is_some());
    // Escape closes the sheet, not the library; nothing changed.
    h.key_press(egui::Key::Escape);
    h.run();
    assert!(h.query_by_label("Choose the file…").is_none());
    assert!(h.state().library_showing());
    assert!(library(&h).books().any(|b| b.missing()));
}

#[test]
fn the_library_and_positions_come_back_after_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("library");
    let path = raven();
    let launch = || {
        let mut app = MareaderApp::wired(Machine::library(root.clone()));
        app.set_option("workers", "0").ok();
        harness(app)
    };
    let mut h = launch();
    open(&mut h, "epub", path.to_str().unwrap());
    go_to(&mut h, 2);
    // Writes leave half a second apart; give them a second.
    h.run_steps(60);
    let id = library(&h).book_at(&path);
    let id = id.unwrap_or_else(|| panic!("{path:?} not recorded: {}", state(&h)));
    assert!(root.join("library.sqlite").is_file());
    drop(h);

    let mut h = launch();
    assert_eq!(library(&h).position(id).map(|p| p.page), Some(2));
    open(&mut h, "epub", path.to_str().unwrap());
    assert_eq!(page(&h), 2);
}

#[test]
fn titles_with_numbers_sort_by_their_value() {
    let options = [("books", "10"), ("layout", "list"), ("sort", "title")];
    let h = reader(&[options.as_slice(), &[("library", "show")]].concat());
    let order = [
        "A Field Guide to Ferns",
        "An Atlas of Rivers",
        "Collected Essays, Volume 2",
        "Collected Essays, Volume 10",
    ];
    let tops: Vec<f32> = order.iter().map(|t| top(&h, t)).collect();
    assert!(tops.windows(2).all(|w| w[0] < w[1]), "{tops:?}");
}

#[test]
fn the_library_menu_offers_the_shortcut_sheet() {
    let mut h = reader(&[("library", "show")]);
    h.get_by_label("View options").click();
    h.run();
    h.get_by_label("Keyboard shortcuts").click();
    h.run();
    assert!(mareader_ui_egui::shortcuts::is_open(&h.ctx));
}

#[test]
fn the_view_menu_sets_layout_columns_covers_and_order() {
    let mut h = reader(&[("books", "4"), ("library", "show")]);
    let view = |h: &Harness<'static, MareaderApp>| h.state().settings().library;
    assert_eq!(view(&h).layout, Layout::Grid);
    h.get_by_label("View options").click();
    h.run();
    h.get_by_label("List").click();
    h.run();
    assert_eq!(view(&h).layout, Layout::List);
    h.get_by_label("Grid").click();
    h.run();
    // 900 wide: five automatic columns, so one more pins six.
    h.get_by_label("More columns").click();
    h.run();
    assert_eq!(view(&h).columns, Some(6));
    h.get_by_label("Auto").click();
    h.run();
    assert_eq!(view(&h).columns, None);
    h.get_by_label("Crop").click();
    h.run();
    assert_eq!(view(&h).cover, CoverFit::Crop);
    // Sort by starts shut, keeping only the order in use.
    let shown = |h: &Harness<'static, MareaderApp>, label| h.query_by_label(label).is_some();
    assert!(shown(&h, "Arranged") && !shown(&h, "Title"));
    h.get_by_label("Sort by").click();
    h.run_steps(30);
    h.get_by_label("Title").click();
    h.run();
    assert_eq!((view(&h).sort, view(&h).ascending), (SortKey::Title, true));
    h.get_by_label("Z–A").click();
    h.run();
    assert!(!view(&h).ascending);
    h.get_by_label("Sort by").click();
    h.run_steps(30);
    assert!(
        shown(&h, "Title") && !shown(&h, "Arranged"),
        "shut, it keeps Title"
    );
    assert!(shown(&h, "Z–A"), "and its direction");
}
