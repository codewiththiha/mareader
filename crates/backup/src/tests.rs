//! A pack writes and reads back, and refuses what is not one.

use std::io::{Cursor, Write as _};

use mareader_library::{ContentId, Format};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, DateTime, ZipWriter};

use crate::{
    KIND, MANIFEST_NAME, PackBook, PackError, PackInput, VERSION, is_pack_name, pack, sniff, unpack,
};

/// A ready-to-pack row; the entry name is `pack`'s decision.
fn row(content: u128, name: &str) -> PackBook {
    PackBook {
        content: ContentId(content),
        format: Format::Epub,
        title: Some("Dune".to_owned()),
        author: Some("Frank Herbert".to_owned()),
        shelves: vec!["Fiction".to_owned()],
        file: name.to_owned(),
        size: 0,
        extras: None,
    }
}

fn one_pack() -> Vec<u8> {
    let books = vec![PackInput {
        book: row(1, "Dune.epub"),
        bytes: b"the book".to_vec(),
    }];
    pack(books, 7).unwrap_or_default()
}

#[test]
fn a_pack_reads_back_what_was_packed() {
    let written = one_pack();
    let read = unpack(&written);
    assert!(read.is_ok(), "a pack should read back");
    let Ok(read) = read else {
        return;
    };
    assert_eq!(read.manifest.kind, KIND);
    assert_eq!(read.manifest.version, VERSION);
    assert_eq!(read.manifest.created_ms, 7);
    assert_eq!(read.manifest.books.len(), 1);
    assert_eq!(read.files.len(), 1, "the book's file comes back");
    assert!(read.missing.is_empty());
    let file = read.files.first();
    assert_eq!(file.map(|f| f.bytes.as_slice()), Some(&b"the book"[..]));
    let book = file.map(|f| &f.book);
    assert_eq!(
        book.map(|b| b.file.clone()),
        Some("books/000/Dune.epub".to_owned())
    );
    assert_eq!(book.map(|b| b.size), Some(8), "the size was measured in");
    assert_eq!(
        book.map(|b| b.shelves.clone()),
        Some(vec!["Fiction".to_owned()])
    );
}

#[test]
fn bytes_that_are_not_a_pack_are_refused() {
    assert!(!sniff(b"not a zip at all"));
    assert!(unpack(b"\x00\x01\x02").is_err());
    let empty = pack(Vec::new(), 0);
    assert!(empty.is_ok(), "an empty pack is still a pack");
    let empty = empty.unwrap_or_default();
    assert!(sniff(&empty));
    assert_eq!(unpack(&empty).ok().map(|u| u.files.len()), Some(0));
}

#[test]
fn a_pack_from_the_future_is_refused_rather_than_half_read() {
    let written = archive_with(r#"{"kind":"mareader.backup","version":99,"books":[]}"#);
    assert!(!sniff(&written), "a newer pack is not one this build reads");
    assert!(matches!(unpack(&written), Err(PackError::NewerPack)));
}

#[test]
fn another_zip_is_not_a_pack() {
    let other = archive_with(r#"{"kind":"something.else","version":1,"books":[]}"#);
    assert!(!sniff(&other));
    assert!(matches!(unpack(&other), Err(PackError::NotAPack)));
}

#[test]
fn a_truncated_pack_never_passes_for_a_whole_one() {
    let written = one_pack();
    let half = written.get(..written.len() / 2).unwrap_or_default();
    assert!(!sniff(half), "half a pack has no manifest yet");
    assert!(unpack(half).is_err());
}

#[test]
fn packs_are_known_by_their_extension_too() {
    assert!(is_pack_name("Library.mrbk"));
    assert!(is_pack_name("dune.MRBK"));
    assert!(!is_pack_name("dune.epub"));
    assert!(!is_pack_name("mrbk"));
}

/// A zip holding only `manifest`, for the refusals above.
fn archive_with(manifest: &str) -> Vec<u8> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let stored = SimpleFileOptions::default()
        .compression_method(CompressionMethod::Stored)
        .last_modified_time(DateTime::default());
    if zip.start_file(MANIFEST_NAME, stored).is_err() {
        return Vec::new();
    }
    let _ = zip.write_all(manifest.as_bytes());
    zip.finish().map(|c| c.into_inner()).unwrap_or_default()
}
