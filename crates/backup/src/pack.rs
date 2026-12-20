//! Writing a pack: the manifest, and one file per book beside it.

use std::io::{Cursor, Write as _};

use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, DateTime, ZipWriter};

use crate::manifest::{MANIFEST_NAME, Manifest, PackBook};

/// Books in one pack; a library that large exports in pieces.
pub const MAX_BOOKS: usize = 10_000;
/// One book's file, generous for a scanned PDF.
pub const MAX_FILE: u64 = 2 << 30;
/// Everything a pack holds together.
pub const MAX_TOTAL: u64 = 8 << 30;

/// One book to pack: its row, and the bytes to carry.
#[derive(Clone, Debug, PartialEq)]
pub struct PackInput {
    /// Its `file` field is re-pointed at the entry [`pack`] writes.
    pub book: PackBook,
    pub bytes: Vec<u8>,
}

/// Why a pack could not be written.
#[derive(Debug, thiserror::Error)]
pub enum PackError {
    #[error("a pack holds at most {MAX_BOOKS} books")]
    TooManyBooks,
    #[error("these books are too large for one pack")]
    TooLarge,
    #[error("the pack could not be written")]
    Write,
    #[error("this is not a mareader pack")]
    NotAPack,
    #[error("this pack was written by a newer mareader")]
    NewerPack,
    #[error("the pack is damaged")]
    Damaged,
}

/// Packs `books` into one archive; the manifest is written last, so a
/// half-written pack is never mistaken for a whole one.
pub fn pack(books: Vec<PackInput>, created_ms: u64) -> Result<Vec<u8>, PackError> {
    if books.len() > MAX_BOOKS {
        return Err(PackError::TooManyBooks);
    }
    let mut total: u64 = 0;
    let mut rows = Vec::with_capacity(books.len());
    for (index, input) in books.into_iter().enumerate() {
        let size = u64::try_from(input.bytes.len()).map_err(|_| PackError::TooLarge)?;
        total = total.saturating_add(size);
        if size > MAX_FILE || total > MAX_TOTAL {
            return Err(PackError::TooLarge);
        }
        let entry = entry_name(index, &input.book.file);
        rows.push((entry, input.bytes, input.book));
    }
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let mut manifest_books = Vec::with_capacity(rows.len());
    for (entry, bytes, mut book) in rows {
        put(&mut zip, &entry, &bytes)?;
        book.file = entry;
        book.size = u64::try_from(bytes.len()).unwrap_or(MAX_FILE);
        manifest_books.push(book);
    }
    let manifest = Manifest::new(manifest_books, created_ms);
    let json = serde_json::to_vec(&manifest).map_err(|_| PackError::Write)?;
    put(&mut zip, MANIFEST_NAME, &json)?;
    let written = zip.finish().map_err(|_| PackError::Write)?;
    Ok(written.into_inner())
}

/// A book's entry: numbered, so two books of one name never collide.
fn entry_name(index: usize, file: &str) -> String {
    format!("books/{index:03}/{}", safe_name(file))
}

/// The file's own name, with anything a path could carry taken out.
fn safe_name(file: &str) -> String {
    let last = file.rsplit(['/', '\\']).next().unwrap_or(file);
    let cleaned: String = last
        .chars()
        .map(|c| {
            if c.is_control() || "/\\:*?\"<>|".contains(c) {
                '_'
            } else {
                c
            }
        })
        .collect();
    let trimmed = cleaned.trim_matches([' ', '.']).trim();
    match trimmed.is_empty() {
        true => "book".to_owned(),
        false => trimmed.to_owned(),
    }
}

fn put(zip: &mut ZipWriter<Cursor<Vec<u8>>>, name: &str, bytes: &[u8]) -> Result<(), PackError> {
    // Stored, not deflated: a book is compressed already and reads once.
    let stored = SimpleFileOptions::default()
        .compression_method(CompressionMethod::Stored)
        .last_modified_time(DateTime::default());
    zip.start_file(name, stored).map_err(|_| PackError::Write)?;
    zip.write_all(bytes).map_err(|_| PackError::Write)
}

#[cfg(test)]
mod tests {
    use super::{entry_name, safe_name};

    #[test]
    fn entries_are_numbered_and_names_are_kept_whole() {
        assert_eq!(entry_name(0, "Dune.epub"), "books/000/Dune.epub");
        assert_eq!(
            entry_name(12, "/a/b/Coraline.pdf"),
            "books/012/Coraline.pdf"
        );
        assert_eq!(
            entry_name(1, "..\\..\\etc\\passwd.txt"),
            "books/001/passwd.txt"
        );
        assert_eq!(safe_name("bad:name?.cbz"), "bad_name_.cbz");
        assert_eq!(safe_name(""), "book");
        assert_eq!(safe_name("  ..  "), "book");
    }
}
