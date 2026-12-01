//! Fixtures shared by the library's unit-test suites.

use std::path::PathBuf;

use crate::{
    BookId, ContentId, DeviceId, FileStamp, Format, Library, Measure, Opened, Position, Row,
    ShelfId,
};

pub(crate) fn opened(
    path: &str,
    content: u128,
    format: Format,
    stamp: Option<FileStamp>,
) -> Opened {
    Opened {
        path: PathBuf::from(path),
        measure: Measure {
            content: ContentId(content),
            stamp: stamp.unwrap_or_default(),
        },
        format,
        title: format!("Book {content}"),
        author: None,
    }
}

pub(crate) fn library_with_books(device: DeviceId, count: u128) -> (Library, Vec<BookId>) {
    let mut lib = Library::new(device);
    let ids = (1..=count)
        .map(|n| {
            lib.record_open(
                opened(&format!("/books/{n}.pdf"), n, Format::Pdf, None),
                n as u64,
            )
        })
        .collect();
    lib.take_dirty();
    (lib, ids)
}

pub(crate) fn shelf_named(lib: &Library, name: &str) -> ShelfId {
    lib.shelves()
        .find(|s| s.name.value == name)
        .map(|s| s.id)
        .unwrap()
}

pub(crate) fn titles_on(lib: &Library, shelf: ShelfId) -> Vec<String> {
    let mut t: Vec<String> = lib
        .shelf_books(shelf)
        .iter()
        .map(|b| b.title.value.clone())
        .collect();
    t.sort();
    t
}

pub(crate) fn page(page: usize, pages: usize) -> Position {
    Position {
        page,
        pages,
        place: None,
        spine: None,
    }
}

/// The synced rows a machine hasn't sent yet.
pub(crate) fn unsent(lib: &mut Library) -> Vec<Row> {
    let dirty = lib.take_dirty();
    let rows = lib.changes(&dirty).put.into_iter();
    rows.filter(|r| r.kind.synced()).collect()
}

pub(crate) fn measure(content: u128) -> Measure {
    Measure {
        content: ContentId(content),
        stamp: FileStamp {
            size: 100,
            mtime_ms: 1,
        },
    }
}
