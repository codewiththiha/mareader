//! Unit tests for egui library panel.

use super::*;
use mareader_library::{ContentId, DeviceId, FileStamp, Measure, Opened};
use std::path::PathBuf;

fn library() -> (Library, Vec<BookId>, Vec<ShelfId>) {
    let mut lib = Library::new(DeviceId(1));
    let mut ids = Vec::new();
    for (n, title) in ["zeta", "Alpha notes", "plain", "Book"].iter().enumerate() {
        let opened = Opened {
            path: PathBuf::from(format!("/lib/{n}.epub")),
            measure: Measure {
                content: ContentId(n as u128 + 1),
                stamp: FileStamp::default(),
            },
            format: Format::Epub,
            title: (*title).to_owned(),
            author: None,
        };
        ids.push(lib.record_open(opened, 1));
    }
    let work = lib.create_shelf("Work", None, 2).unwrap();
    let archive = lib.create_shelf("Archive", Some(work), 3).unwrap();
    let empty = lib.create_shelf("empty", None, 4).unwrap();
    lib.file(ids[2], work, 5);
    lib.file(ids[3], archive, 6);
    (lib, ids, vec![work, archive, empty])
}

fn names(lines: &[Line]) -> Vec<String> {
    let name = |line: &Line| match line {
        Line::Shelf {
            name, depth, count, ..
        } => format!("{depth}:[{name} {count}]"),
        Line::Book { title, depth, .. } => format!("{depth}:{title}"),
    };
    lines.iter().map(name).collect()
}

#[test]
fn the_top_lists_shelves_then_what_home_shows() {
    let (lib, _, _) = library();
    let none = BTreeSet::new();
    let unshelved = lines(&lib, &none, Home::Unshelved);
    let expect = ["0:[empty 0]", "0:[Work 2]", "0:Alpha notes", "0:zeta"];
    assert_eq!(names(&unshelved), expect);
    let every = lines(&lib, &none, Home::Everything);
    assert_eq!(every.len(), 6, "{:?}", names(&every));
}

#[test]
fn an_open_shelf_shows_its_shelves_and_books_one_deeper() {
    let (lib, _, shelves) = library();
    let open: BTreeSet<ShelfId> = shelves.iter().take(2).copied().collect();
    let shown = lines(&lib, &open, Home::Unshelved);
    let expect = [
        "0:[empty 0]",
        "0:[Work 2]",
        "1:[Archive 1]",
        "2:Book",
        "1:plain",
        "0:Alpha notes",
        "0:zeta",
    ];
    assert_eq!(names(&shown), expect);
}

#[test]
fn the_rows_follow_the_open_set_and_the_library() {
    let (mut lib, ids, shelves) = library();
    let mut state = PanelState::default();
    assert_eq!(state.lines(&lib, Home::Unshelved).len(), 4);
    state.set_open(shelves[0], true);
    assert!(state.is_open(shelves[0]));
    // Work opens on Archive, still shut, and plain.
    assert_eq!(state.lines(&lib, Home::Unshelved).len(), 6);
    lib.unfile(ids[2], shelves[0], 9);
    let shown = names(state.lines(&lib, Home::Unshelved));
    assert!(shown.contains(&"0:plain".to_owned()), "{shown:?}");
}

#[test]
fn a_link_is_a_row_under_its_own_name_and_counts_on_its_shelf() {
    let (mut lib, ids, shelves) = library();
    let top = lib.link_to(LinkTo::Book(ids[3]), None, 7).unwrap();
    assert!(lib.rename_link(top, "Shortcut", 8));
    lib.link_to(LinkTo::Book(ids[0]), Some(shelves[0]), 9);
    // A link to a shelf has no row of its own.
    lib.link_to(LinkTo::Shelf(shelves[1]), None, 10);
    let shown = lines(&lib, &BTreeSet::new(), Home::Unshelved);
    let expect = [
        "0:[empty 0]",
        "0:[Work 3]",
        "0:Alpha notes",
        "0:Shortcut",
        "0:zeta",
    ];
    assert_eq!(names(&shown), expect);
    let row = shown
        .iter()
        .find(|l| matches!(l, Line::Book { link: Some(_), .. }));
    assert!(
        matches!(row, Some(Line::Book { id, .. }) if *id == ids[3]),
        "opens its book"
    );
}

#[test]
fn a_book_on_two_open_shelves_is_two_rows_of_their_own() {
    let (mut lib, ids, shelves) = library();
    lib.file(ids[3], shelves[0], 7);
    let open: BTreeSet<ShelfId> = shelves.iter().take(2).copied().collect();
    let shown = lines(&lib, &open, Home::Unshelved);
    let levels: Vec<Option<ShelfId>> = (shown.iter())
        .filter_map(|l| match l {
            Line::Book { id, level, .. } if *id == ids[3] => Some(*level),
            _ => None,
        })
        .collect();
    assert_eq!(levels, [Some(shelves[1]), Some(shelves[0])]);
}

fn carried(item: Item, from: Option<ShelfId>) -> Carried {
    Carried {
        book: None,
        item,
        title: String::new(),
        from,
    }
}

fn moved(action: Option<Action>) -> Option<(Option<ShelfId>, bool)> {
    match action {
        Some(Action::Shelf(ShelfAction::Carry(mv))) => Some((mv.to, mv.keep)),
        _ => None,
    }
}

#[test]
fn a_book_moves_to_a_shelf_or_the_top_but_not_where_it_is() {
    let (lib, ids, shelves) = library();
    let book = carried(Item::Book(ids[2]), Some(shelves[0]));
    let to = |target, alt| moved(drop_action(&lib, &book, target, alt));
    assert_eq!(to(Some(shelves[2]), false), Some((Some(shelves[2]), false)));
    assert_eq!(to(Some(shelves[2]), true), Some((Some(shelves[2]), true)));
    assert_eq!(to(None, false), Some((None, false)));
    assert_eq!(to(Some(shelves[0]), false), None, "already here");
    let loose = carried(Item::Book(ids[0]), None);
    let keep = moved(drop_action(&lib, &loose, Some(shelves[0]), true));
    assert_eq!(keep, Some((Some(shelves[0]), false)), "nothing to keep");
}

#[test]
fn a_shelf_never_goes_inside_itself() {
    let (lib, _, shelves) = library();
    let (work, archive, empty) = (shelves[0], shelves[1], shelves[2]);
    let shelf = carried(Item::Shelf(work), None);
    let to = |target| moved(drop_action(&lib, &shelf, target, true));
    assert_eq!(to(Some(work)), None);
    assert_eq!(to(Some(archive)), None, "its own child");
    assert_eq!(to(None), None, "already at the top");
    assert_eq!(to(Some(empty)), Some((Some(empty), false)));
    let inner = carried(Item::Shelf(archive), Some(work));
    let up = moved(drop_action(&lib, &inner, None, false));
    assert_eq!(up, Some((None, false)));
    assert!(within(&lib, Some(archive), work));
    assert!(!within(&lib, Some(work), archive));
    assert!(!within(&lib, None, work));
}
