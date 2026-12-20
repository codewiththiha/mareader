//! Reading a pack back: is this one, and what does it hold.

use std::collections::HashMap;
use std::io::{Cursor, Read as _};
use std::path::Path;

use zip::ZipArchive;

use crate::manifest::{EXTENSION, KIND, MANIFEST_NAME, Manifest, PackBook, VERSION};
use crate::pack::{MAX_FILE, MAX_TOTAL, PackError};

/// One book's row and its file, as read back.
#[derive(Clone, Debug, PartialEq)]
pub struct PackFile {
    pub book: PackBook,
    pub bytes: Vec<u8>,
}

/// A pack, read: its manifest, the files found, and the ones that were not.
#[derive(Clone, Debug, PartialEq)]
pub struct Unpacked {
    pub manifest: Manifest,
    pub files: Vec<PackFile>,
    /// Entries the manifest names but the archive lacks.
    pub missing: Vec<String>,
}

/// Whether a file's name says it is a pack; the bytes still have to agree.
pub fn is_pack_name(name: &str) -> bool {
    Path::new(name)
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case(EXTENSION))
}

/// Whether these bytes are a mareader pack, without unpacking the books.
pub fn sniff(bytes: &[u8]) -> bool {
    manifest_of(bytes).is_some_and(|manifest| manifest.readable())
}

/// Reads a pack whole; a damaged entry is skipped, a damaged manifest refuses.
pub fn unpack(bytes: &[u8]) -> Result<Unpacked, PackError> {
    let mut archive = ZipArchive::new(Cursor::new(bytes)).map_err(|_| PackError::NotAPack)?;
    let manifest = read_manifest(&mut archive)?;
    if manifest.kind != KIND {
        return Err(PackError::NotAPack);
    }
    if manifest.version > VERSION {
        return Err(PackError::NewerPack);
    }
    let held = read_entries(&mut archive)?;
    let mut files = Vec::with_capacity(manifest.books.len());
    let mut missing = Vec::new();
    for book in manifest.books.iter() {
        match held.get(&book.file) {
            Some(bytes) => files.push(PackFile {
                book: book.clone(),
                bytes: bytes.clone(),
            }),
            None => missing.push(book.file.clone()),
        }
    }
    Ok(Unpacked {
        manifest,
        files,
        missing,
    })
}

/// The manifest alone, for the deciding glance a drop needs.
fn manifest_of(bytes: &[u8]) -> Option<Manifest> {
    let mut archive = ZipArchive::new(Cursor::new(bytes)).ok()?;
    read_manifest(&mut archive).ok()
}

fn read_manifest(archive: &mut ZipArchive<Cursor<&[u8]>>) -> Result<Manifest, PackError> {
    let mut file = archive
        .by_name(MANIFEST_NAME)
        .map_err(|_| PackError::NotAPack)?;
    file.enclosed_name().ok_or(PackError::NotAPack)?;
    let mut json = Vec::new();
    let mut capped = (&mut file).take(MAX_FILE);
    capped
        .read_to_end(&mut json)
        .map_err(|_| PackError::Damaged)?;
    serde_json::from_slice(&json).map_err(|_| PackError::NotAPack)
}

/// Every entry, read once, under its normalised name and nothing else.
fn read_entries(
    archive: &mut ZipArchive<Cursor<&[u8]>>,
) -> Result<HashMap<String, Vec<u8>>, PackError> {
    let mut out = HashMap::new();
    let mut total: u64 = 0;
    for index in 0..archive.len() {
        let mut file = archive.by_index(index).map_err(|_| PackError::Damaged)?;
        // A name that leaves the archive is never a pack's own entry.
        let Some(path) = file.enclosed_name() else {
            continue;
        };
        let name = path.to_string_lossy().replace('\\', "/");
        let mut bytes = Vec::new();
        let mut capped = (&mut file).take(MAX_FILE);
        capped
            .read_to_end(&mut bytes)
            .map_err(|_| PackError::Damaged)?;
        total = total.saturating_add(u64::try_from(bytes.len()).unwrap_or(MAX_FILE));
        if total > MAX_TOTAL {
            return Err(PackError::TooLarge);
        }
        out.insert(name, bytes);
    }
    Ok(out)
}
