//! Pure-Rust RAR4 and RAR5 archive reader with solid-stream support (L0).
#![forbid(unsafe_code)]
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable,
    clippy::indexing_slicing
)]

mod bits;
mod ppmd7;
mod ppmd_mem;
mod ppmd_range;
mod rar4_filter;
mod rar4_head;
mod rar4_tables;
mod rar4_unpack;
mod rar5_filter;
mod rar5_head;
mod rar5_unpack;
pub mod sample;

use std::io::{Read, Seek, SeekFrom};

/// Maximum member headers accepted before rejecting a hostile archive.
pub const MAX_ENTRIES: usize = 50_000;
/// Default maximum uncompressed bytes extracted for a single entry (256 MiB).
pub const MAX_ENTRY_BYTES: u64 = 256 << 20;
/// Default maximum LZ dictionary or PPMd arena size in bytes (128 MiB).
pub const MAX_DICT_BYTES: usize = 128 << 20;
/// Maximum prefix scanned for self-extracting (`MZ` / `ELF`) RAR signatures.
pub const MAX_SFX_SCAN: usize = 512 * 1024;

pub(crate) const RAR5_MAGIC: &[u8; 8] = b"Rar!\x1a\x07\x01\x00";
pub(crate) const RAR4_MAGIC: &[u8; 7] = b"Rar!\x1a\x07\x00";

/// Recognised RAR container format generation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Version {
    Rar4,
    Rar5,
}

/// Member storage or compression method recorded in the file header.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Method {
    Store,
    Compressed(u8),
}

/// Resource caps enforced while parsing headers and unpacking member data.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    pub max_entries: usize,
    pub max_entry_bytes: u64,
    pub max_dict_bytes: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_entries: MAX_ENTRIES,
            max_entry_bytes: MAX_ENTRY_BYTES,
            max_dict_bytes: MAX_DICT_BYTES,
        }
    }
}

/// Metadata for a single member inside a RAR4 or RAR5 archive.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub unpacked_size: u64,
    pub packed_size: u64,
    pub crc32: Option<u32>,
    pub is_dir: bool,
    pub is_symlink: bool,
    pub is_encrypted: bool,
    pub is_solid: bool,
    pub method: Method,
}

/// Errors returned while opening or extracting a RAR archive.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    #[error("the data is not a valid RAR archive")]
    Invalid,
    #[error("the RAR archive or entry is password-protected")]
    Encrypted,
    #[error("the RAR archive uses an unsupported feature or version")]
    Unsupported,
    #[error("the RAR archive exceeds configured resource limits")]
    TooLarge,
    #[error("the unpacked RAR entry failed CRC-32 verification")]
    CrcMismatch,
}

enum Inner<R> {
    Rar4(Box<rar4_unpack::Rar4Archive<R>>),
    Rar5(Box<rar5_unpack::Rar5Archive<R>>),
}

/// Seekable RAR4/RAR5 archive reader with stateful solid-stream cursoring.
pub struct Archive<R> {
    inner: Inner<R>,
}

impl<R: Read + Seek> Archive<R> {
    /// Parses the archive catalog using [`Limits::default`].
    pub fn new(reader: R) -> Result<Self, Error> {
        Self::with_limits(reader, Limits::default())
    }

    /// Parses the archive catalog under caller-supplied [`Limits`].
    pub fn with_limits(mut reader: R, limits: Limits) -> Result<Self, Error> {
        let (version, start) = locate_signature(&mut reader)?.ok_or(Error::Invalid)?;
        let inner = match version {
            Version::Rar5 => {
                let rar5 = rar5_unpack::Rar5Archive::open(reader, start, limits)?;
                Inner::Rar5(Box::new(rar5))
            }
            Version::Rar4 => {
                let rar4 = rar4_unpack::Rar4Archive::open(reader, start, limits)?;
                Inner::Rar4(Box::new(rar4))
            }
        };
        Ok(Self { inner })
    }

    /// Container format generation (`Rar4` or `Rar5`).
    pub fn version(&self) -> Version {
        match &self.inner {
            Inner::Rar4(_) => Version::Rar4,
            Inner::Rar5(_) => Version::Rar5,
        }
    }

    /// True when the archive shares dictionary state across solid members.
    pub fn is_solid(&self) -> bool {
        match &self.inner {
            Inner::Rar4(a) => a.is_solid(),
            Inner::Rar5(a) => a.is_solid(),
        }
    }

    /// Ordered catalog of members recorded in the archive headers.
    pub fn entries(&self) -> &[Entry] {
        match &self.inner {
            Inner::Rar4(a) => a.entries(),
            Inner::Rar5(a) => a.entries(),
        }
    }

    /// Extracts all bytes of `index` and verifies its CRC-32 checksum.
    pub fn read_entry(&mut self, index: usize) -> Result<Vec<u8>, Error> {
        match &mut self.inner {
            Inner::Rar4(a) => a.read_entry(index),
            Inner::Rar5(a) => a.read_entry(index),
        }
    }

    /// Extracts up to `max_bytes` from the start of `index` for header probing.
    pub fn read_entry_prefix(&mut self, index: usize, max_bytes: usize) -> Result<Vec<u8>, Error> {
        match &mut self.inner {
            Inner::Rar4(a) => a.read_entry_prefix(index, max_bytes),
            Inner::Rar5(a) => a.read_entry_prefix(index, max_bytes),
        }
    }

    /// Releases transient LZ window and PPMd arena allocations when idle.
    pub fn rest(&mut self) {
        match &mut self.inner {
            Inner::Rar4(a) => a.rest(),
            Inner::Rar5(a) => a.rest(),
        }
    }

    /// Consumes the archive and returns the underlying stream.
    pub fn into_inner(self) -> R {
        match self.inner {
            Inner::Rar4(a) => (*a).into_inner(),
            Inner::Rar5(a) => (*a).into_inner(),
        }
    }
}

/// Inspects a byte slice for a RAR4 or RAR5 signature (including SFX).
pub fn sniff(bytes: &[u8]) -> Option<Version> {
    sniff_at_zero(bytes).or_else(|| {
        if is_sfx_stub(bytes) {
            let cap = bytes.len().min(MAX_SFX_SCAN);
            find_signature_in_slice(bytes.get(..cap)?).map(|(ver, _)| ver)
        } else {
            None
        }
    })
}

/// Inspects a seekable stream for a RAR4 or RAR5 signature without full reads.
pub fn sniff_reader<R: Read + Seek>(reader: &mut R) -> Option<Version> {
    locate_signature(reader).ok().flatten().map(|(v, _)| v)
}

pub(crate) fn locate_signature<R: Read + Seek>(
    reader: &mut R,
) -> Result<Option<(Version, u64)>, Error> {
    reader
        .seek(SeekFrom::Start(0))
        .map_err(|_| Error::Invalid)?;
    let mut head = [0u8; 8];
    let n = read_up_to(reader, &mut head)?;
    let slice = head.get(..n).unwrap_or_default();
    if let Some(v) = sniff_at_zero(slice) {
        return Ok(Some((v, 0)));
    }
    if !is_sfx_stub(slice) {
        return Ok(None);
    }
    reader
        .seek(SeekFrom::Start(0))
        .map_err(|_| Error::Invalid)?;
    let mut window = vec![0u8; MAX_SFX_SCAN];
    let total = read_up_to(reader, &mut window)?;
    let hay = window.get(..total).unwrap_or_default();
    Ok(find_signature_in_slice(hay).map(|(v, off)| (v, off as u64)))
}

fn sniff_at_zero(bytes: &[u8]) -> Option<Version> {
    if bytes.starts_with(RAR5_MAGIC) {
        Some(Version::Rar5)
    } else if bytes.starts_with(RAR4_MAGIC) {
        Some(Version::Rar4)
    } else {
        None
    }
}

fn is_sfx_stub(bytes: &[u8]) -> bool {
    bytes.starts_with(b"MZ") || bytes.starts_with(b"\x7fELF")
}

fn find_signature_in_slice(bytes: &[u8]) -> Option<(Version, usize)> {
    let mut i = 1usize;
    while i.saturating_add(7) <= bytes.len() {
        let tail = bytes.get(i..)?;
        if tail.starts_with(RAR5_MAGIC) {
            return Some((Version::Rar5, i));
        }
        if tail.starts_with(RAR4_MAGIC) {
            return Some((Version::Rar4, i));
        }
        i += 1;
    }
    None
}

pub(crate) fn read_up_to<R: Read>(reader: &mut R, buf: &mut [u8]) -> Result<usize, Error> {
    let mut filled = 0usize;
    while filled < buf.len() {
        let dst = buf.get_mut(filled..).ok_or(Error::Invalid)?;
        match reader.read(dst) {
            Ok(0) => break,
            Ok(n) => filled += n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => return Err(Error::Invalid),
        }
    }
    Ok(filled)
}

pub(crate) fn read_exact_bytes<R: Read>(reader: &mut R, buf: &mut [u8]) -> Result<(), Error> {
    let n = read_up_to(reader, buf)?;
    if n == buf.len() {
        Ok(())
    } else {
        Err(Error::Invalid)
    }
}
