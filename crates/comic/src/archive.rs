//! Shared byte or file-backed archive streams and bounded read helpers.

use std::collections::{HashMap, VecDeque};
use std::hash::Hash;
use std::io::{Cursor, Read, Seek, SeekFrom};
use std::sync::Arc;
#[cfg(not(target_arch = "wasm32"))]
use std::{
    fs::File,
    io::BufReader,
    path::{Path, PathBuf},
    sync::{Mutex, PoisonError},
};

use mareader_pdf::{OutlineEntry, PageSize};

use crate::cb7::Cb7Archive;
use crate::cbr::CbrArchive;
use crate::cbz::CbzArchive;
use crate::exif::{DEFAULT_COMIC_PAGE, PROBE_BYTES, page_size, probe_dimensions};
use crate::info::ComicInfo;
use crate::{Kind, MAX_ENTRY, OpenError};

#[cfg(not(target_arch = "wasm32"))]
const MAX_POOLED_FILES: usize = 8;
/// Maximum uncompressed page bytes retained across solid-block reads (64 MiB).
const SOLID_CACHE_CAP: usize = 64 << 20;

/// Byte-bounded LRU cache for extracted solid pages and probed dimensions.
pub(crate) struct SolidCache<K> {
    entries: VecDeque<(K, Arc<Vec<u8>>)>,
    pub(crate) sizes: HashMap<K, PageSize>,
    bytes: usize,
}

impl<K> Default for SolidCache<K> {
    fn default() -> Self {
        Self {
            entries: VecDeque::new(),
            sizes: HashMap::new(),
            bytes: 0,
        }
    }
}

impl<K: Copy + Eq + Hash> SolidCache<K> {
    pub(crate) fn get_bytes(&mut self, key: K) -> Option<Arc<Vec<u8>>> {
        let pos = self.entries.iter().position(|(k, _)| *k == key)?;
        let item = self.entries.remove(pos)?;
        let out = Arc::clone(&item.1);
        self.entries.push_back(item);
        Some(out)
    }

    pub(crate) fn insert_bytes(&mut self, key: K, data: Arc<Vec<u8>>) {
        if data.len() > SOLID_CACHE_CAP {
            return;
        }
        if let Some(pos) = self.entries.iter().position(|(k, _)| *k == key)
            && let Some((_, old)) = self.entries.remove(pos)
        {
            self.bytes = self.bytes.saturating_sub(old.len());
        }
        self.bytes += data.len();
        self.entries.push_back((key, data));
        while self.bytes > SOLID_CACHE_CAP {
            let Some((_, evicted)) = self.entries.pop_front() else {
                self.bytes = 0;
                break;
            };
            self.bytes = self.bytes.saturating_sub(evicted.len());
        }
    }

    pub(crate) fn clear_bytes(&mut self) {
        self.entries.clear();
        self.entries.shrink_to_fit();
        self.bytes = 0;
    }
}

/// Shared `Arc<Vec<u8>>` wrapper implementing `AsRef<[u8]>` for `Cursor`.
#[derive(Clone)]
pub(crate) struct SharedBytes(pub Arc<Vec<u8>>);

impl AsRef<[u8]> for SharedBytes {
    fn as_ref(&self) -> &[u8] {
        &self.0
    }
}

/// Where an archive reads compressed bytes from: memory or pooled OS files.
pub(crate) enum RawSource {
    Bytes(SharedBytes),
    #[cfg(not(target_arch = "wasm32"))]
    File {
        path: PathBuf,
        pool: Mutex<Vec<BufReader<File>>>,
    },
}

impl RawSource {
    pub(crate) fn from_bytes(bytes: Arc<Vec<u8>>) -> Self {
        Self::Bytes(SharedBytes(bytes))
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn from_path(path: &Path) -> Result<Self, OpenError> {
        let file = File::open(path).map_err(|_| OpenError::Invalid)?;
        Ok(Self::File {
            path: path.to_path_buf(),
            pool: Mutex::new(vec![BufReader::with_capacity(64 * 1024, file)]),
        })
    }

    /// Borrows a seekable stream for one operation and returns it on finish.
    pub(crate) fn with_stream<T>(
        &self,
        f: impl FnOnce(&mut Stream) -> Result<T, OpenError>,
    ) -> Result<T, OpenError> {
        match self {
            Self::Bytes(bytes) => {
                let mut stream = Stream::Bytes(Cursor::new(bytes.clone()));
                f(&mut stream)
            }
            #[cfg(not(target_arch = "wasm32"))]
            Self::File { path, pool } => {
                let reader = pool.lock().unwrap_or_else(PoisonError::into_inner).pop();
                let reader = match reader {
                    Some(mut r) => {
                        let _ = r.seek(SeekFrom::Start(0));
                        r
                    }
                    None => {
                        let file = File::open(path).map_err(|_| OpenError::Invalid)?;
                        BufReader::with_capacity(64 * 1024, file)
                    }
                };
                let mut stream = Stream::File(reader);
                let res = f(&mut stream);
                if let Stream::File(r) = stream {
                    let mut guard = pool.lock().unwrap_or_else(PoisonError::into_inner);
                    if guard.len() < MAX_POOLED_FILES {
                        guard.push(r);
                    }
                }
                res
            }
        }
    }

    /// Opens an independent seekable stream owned by a container handle pool.
    pub(crate) fn open_stream(&self) -> Result<Stream, OpenError> {
        match self {
            Self::Bytes(bytes) => Ok(Stream::Bytes(Cursor::new(bytes.clone()))),
            #[cfg(not(target_arch = "wasm32"))]
            Self::File { path, pool } => {
                let cached = pool.lock().unwrap_or_else(PoisonError::into_inner).pop();
                if let Some(mut reader) = cached {
                    let _ = reader.seek(SeekFrom::Start(0));
                    return Ok(Stream::File(reader));
                }
                let file = File::open(path).map_err(|_| OpenError::Invalid)?;
                Ok(Stream::File(BufReader::with_capacity(64 * 1024, file)))
            }
        }
    }
}

/// Seekable byte source backing a ZIP, 7z, or RAR reader.
pub(crate) enum Stream {
    Bytes(Cursor<SharedBytes>),
    #[cfg(not(target_arch = "wasm32"))]
    File(BufReader<File>),
}

impl Read for Stream {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        match self {
            Self::Bytes(c) => c.read(buf),
            #[cfg(not(target_arch = "wasm32"))]
            Self::File(f) => f.read(buf),
        }
    }
}

impl Seek for Stream {
    fn seek(&mut self, pos: SeekFrom) -> std::io::Result<u64> {
        match self {
            Self::Bytes(c) => c.seek(pos),
            #[cfg(not(target_arch = "wasm32"))]
            Self::File(f) => f.seek(pos),
        }
    }
}

/// Reads up to `cap` bytes from `reader`, failing if more follow.
pub(crate) fn read_capped(
    reader: &mut dyn Read,
    hint: u64,
    cap: u64,
) -> Result<Vec<u8>, OpenError> {
    if hint > cap {
        return Err(OpenError::TooLarge);
    }
    let reserve = usize::try_from(hint.min(cap).min(8 << 20)).unwrap_or(0);
    let mut out = Vec::with_capacity(reserve);
    reader
        .take(cap.saturating_add(1))
        .read_to_end(&mut out)
        .map_err(|_| OpenError::Invalid)?;
    if out.len() as u64 > cap {
        return Err(OpenError::TooLarge);
    }
    Ok(out)
}

/// Probes pixel dimensions from an entry stream with bounded header scan.
pub(crate) fn probe_reader_size(reader: &mut dyn Read, declared_size: u64) -> Option<PageSize> {
    if declared_size > MAX_ENTRY {
        return None;
    }
    let mut head = Vec::with_capacity(PROBE_BYTES);
    reader
        .take(PROBE_BYTES as u64)
        .read_to_end(&mut head)
        .ok()?;
    if let Some((w, h)) = probe_dimensions(&head) {
        return Some(page_size(w, h));
    }
    // Unusual JPEG APP markers can push SOF past 32 KiB; scan up to 2 MiB.
    const FALLBACK_SCAN: usize = 2 << 20;
    reader
        .take((FALLBACK_SCAN - head.len()) as u64)
        .read_to_end(&mut head)
        .ok()?;
    let (w, h) = probe_dimensions(&head)?;
    Some(page_size(w, h))
}

/// Container-agnostic comic archive shared between preview and final docs.
pub(crate) enum Backend {
    Cbz(CbzArchive),
    Cb7(Cb7Archive),
    Cbr(CbrArchive),
}

impl Backend {
    pub(crate) fn open(source: RawSource) -> Result<Self, OpenError> {
        let kind = source.with_stream(|s| {
            s.seek(SeekFrom::Start(0)).map_err(|_| OpenError::Invalid)?;
            let mut magic = [0u8; 8];
            let n = s.read(&mut magic).map_err(|_| OpenError::Invalid)?;
            let head = magic.get(..n).unwrap_or_default();
            if head.starts_with(&[b'7', b'z', 0xBC, 0xAF, 0x27, 0x1C]) {
                return Ok(Some(Kind::Cb7));
            }
            if head.starts_with(b"PK\x03\x04") {
                return Ok(Some(Kind::Cbz));
            }
            let _ = s.seek(SeekFrom::Start(0));
            if mareader_rar::sniff_reader(s).is_some() {
                return Ok(Some(Kind::Cbr));
            }
            Ok(None)
        })?;
        match kind {
            Some(Kind::Cb7) => Cb7Archive::open(source).map(Self::Cb7),
            Some(Kind::Cbz) => CbzArchive::open(source).map(Self::Cbz),
            Some(Kind::Cbr) => CbrArchive::open(source).map(Self::Cbr),
            None => Err(OpenError::Invalid),
        }
    }

    pub(crate) fn kind(&self) -> Kind {
        match self {
            Self::Cbz(_) => Kind::Cbz,
            Self::Cb7(_) => Kind::Cb7,
            Self::Cbr(_) => Kind::Cbr,
        }
    }

    pub(crate) fn page_count(&self) -> usize {
        match self {
            Self::Cbz(a) => a.page_count(),
            Self::Cb7(a) => a.page_count(),
            Self::Cbr(a) => a.page_count(),
        }
    }

    pub(crate) fn info(&self) -> &ComicInfo {
        match self {
            Self::Cbz(a) => a.info(),
            Self::Cb7(a) => a.info(),
            Self::Cbr(a) => a.info(),
        }
    }

    pub(crate) fn outline(&self) -> &[OutlineEntry] {
        match self {
            Self::Cbz(a) => a.outline(),
            Self::Cb7(a) => a.outline(),
            Self::Cbr(a) => a.outline(),
        }
    }

    pub(crate) fn needs_progressive_open(&self, threshold: usize) -> bool {
        match self {
            Self::Cbz(a) => a.page_count() > threshold,
            Self::Cb7(a) => a.needs_progressive_open(threshold),
            Self::Cbr(a) => a.needs_progressive_open(threshold),
        }
    }

    pub(crate) fn probe_batch(&self, pages: &[usize]) -> Vec<(usize, PageSize)> {
        match self {
            Self::Cbz(a) => pages
                .iter()
                .map(|&p| (p, a.probe_page(p).unwrap_or(DEFAULT_COMIC_PAGE)))
                .collect(),
            Self::Cb7(a) => a.probe_batch(pages),
            Self::Cbr(a) => a.probe_batch(pages),
        }
    }

    pub(crate) fn read_page(&self, page: usize) -> Result<Arc<Vec<u8>>, OpenError> {
        match self {
            Self::Cbz(a) => a.read_page(page),
            Self::Cb7(a) => a.read_page(page),
            Self::Cbr(a) => a.read_page(page),
        }
    }

    pub(crate) fn rest(&self) {
        match self {
            Self::Cbz(_) => {}
            Self::Cb7(a) => a.rest(),
            Self::Cbr(a) => a.rest(),
        }
    }
}
