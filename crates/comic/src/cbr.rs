//! CBR (RAR4/RAR5) archive backend with solid-stream cursoring and LRU cache.

use std::collections::BTreeMap;
use std::io::{Read, Seek, SeekFrom};
use std::sync::{Arc, Mutex, PoisonError};

use mareader_pdf::{MAX_PAGES, OutlineEntry, PageSize};
use mareader_rar::{Archive, Error as RarError, Limits, Method};

use crate::archive::{RawSource, SolidCache, Stream};
use crate::exif::{DEFAULT_COMIC_PAGE, PROBE_BYTES, page_size, probe_dimensions};
use crate::info::{ComicInfo, MAX_INFO_BYTES};
use crate::order::{
    clean_path, comic_info_depth, folder_outline, is_image_entry, natural_path_cmp,
};
use crate::{MAX_DICT_KB, MAX_ENTRIES, MAX_ENTRY, OpenError};

const MAX_POOLED_RARS: usize = 4;
const FALLBACK_PROBE_BYTES: usize = 2 << 20;

#[derive(Clone, Copy)]
struct CbrPage {
    rar_idx: usize,
    stored: bool,
}

#[derive(Default)]
struct SolidState {
    reader: Option<Archive<Stream>>,
    cache: SolidCache<usize>,
}

/// Thread-safe CBR archive supporting RAR4, RAR5, solid streams, and SFX stubs.
pub(crate) struct CbrArchive {
    source: RawSource,
    pool: Mutex<Vec<Archive<Stream>>>,
    solid: Mutex<SolidState>,
    pages: Vec<CbrPage>,
    is_solid: bool,
    info: ComicInfo,
    outline: Vec<OutlineEntry>,
}

impl CbrArchive {
    pub(crate) fn open(source: RawSource) -> Result<Self, OpenError> {
        let stream = source.open_stream()?;
        let mut arch = Archive::with_limits(stream, cbr_limits()).map_err(map_rar_err)?;
        let is_solid = arch.is_solid();

        let mut raw_pages: Vec<(String, CbrPage)> = Vec::new();
        let mut info_idx: Option<(usize, usize)> = None;
        let mut saw_encrypted = false;

        for (idx, entry) in arch.entries().iter().enumerate() {
            if entry.is_encrypted {
                saw_encrypted = true;
                continue;
            }
            if entry.is_dir || entry.is_symlink {
                continue;
            }
            if let Some(depth) = comic_info_depth(&entry.name)
                && entry.unpacked_size <= MAX_INFO_BYTES
                && info_idx.is_none_or(|(best, _)| depth < best)
            {
                info_idx = Some((depth, idx));
                continue;
            }
            if is_image_entry(&entry.name) {
                if entry.unpacked_size > MAX_ENTRY {
                    return Err(OpenError::TooLarge);
                }
                if entry.unpacked_size == 0 {
                    continue;
                }
                if let Some(clean) = clean_path(&entry.name) {
                    raw_pages.push((
                        clean,
                        CbrPage {
                            rar_idx: idx,
                            stored: entry.method == Method::Store,
                        },
                    ));
                }
            }
        }

        if raw_pages.is_empty() {
            return Err(if saw_encrypted {
                OpenError::Encrypted
            } else {
                OpenError::NoPages
            });
        }
        if raw_pages.len() > MAX_PAGES {
            return Err(OpenError::TooLarge);
        }

        raw_pages.sort_by(|a, b| natural_path_cmp(&a.0, &b.0));
        let paths: Vec<String> = raw_pages.iter().map(|(p, _)| p.clone()).collect();
        let pages: Vec<CbrPage> = raw_pages.into_iter().map(|(_, p)| p).collect();

        let info = info_idx
            .and_then(|(_, idx)| {
                let xml = arch.read_entry(idx).ok()?;
                Some(ComicInfo::parse(&xml, pages.len()))
            })
            .unwrap_or_default();

        let outline = if info.bookmarks.is_empty() {
            folder_outline(&paths)
        } else {
            info.bookmarks.clone()
        };

        let (pool, solid) = if is_solid {
            (
                Mutex::new(Vec::new()),
                Mutex::new(SolidState {
                    reader: Some(arch),
                    cache: SolidCache::default(),
                }),
            )
        } else {
            (Mutex::new(vec![arch]), Mutex::new(SolidState::default()))
        };

        Ok(Self {
            source,
            pool,
            solid,
            pages,
            is_solid,
            info,
            outline,
        })
    }

    pub(crate) fn page_count(&self) -> usize {
        self.pages.len()
    }

    pub(crate) fn info(&self) -> &ComicInfo {
        &self.info
    }

    pub(crate) fn outline(&self) -> &[OutlineEntry] {
        &self.outline
    }

    pub(crate) fn needs_progressive_open(&self, threshold: usize) -> bool {
        self.pages.len() > threshold || (self.is_solid && self.pages.len() > 8)
    }

    pub(crate) fn rest(&self) {
        self.pool
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
        let mut guard = self.solid.lock().unwrap_or_else(PoisonError::into_inner);
        guard.cache.clear_bytes();
        if let Some(reader) = &mut guard.reader {
            reader.rest();
        }
    }

    /// Probes page sizes, walking solid RAR streams strictly forward.
    pub(crate) fn probe_batch(&self, pages: &[usize]) -> Vec<(usize, PageSize)> {
        let mut missing: BTreeMap<usize, bool> = BTreeMap::new();
        {
            let guard = self.solid.lock().unwrap_or_else(PoisonError::into_inner);
            for &page in pages {
                if let Some(entry) = self.pages.get(page)
                    && !guard.cache.sizes.contains_key(&entry.rar_idx)
                {
                    missing.insert(entry.rar_idx, entry.stored);
                }
            }
        }

        if !missing.is_empty() {
            if self.is_solid {
                let _ = self.probe_solid(&missing);
            } else {
                let _ = self.probe_non_solid(&missing);
            }
        }

        let guard = self.solid.lock().unwrap_or_else(PoisonError::into_inner);
        pages
            .iter()
            .map(|&page| {
                let sz = self
                    .pages
                    .get(page)
                    .and_then(|e| guard.cache.sizes.get(&e.rar_idx).copied())
                    .unwrap_or(DEFAULT_COMIC_PAGE);
                (page, sz)
            })
            .collect()
    }

    pub(crate) fn read_page(&self, page: usize) -> Result<Arc<Vec<u8>>, OpenError> {
        let entry = *self.pages.get(page).ok_or(OpenError::Invalid)?;
        if let Some(hit) = self
            .solid
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .cache
            .get_bytes(entry.rar_idx)
        {
            return Ok(hit);
        }

        if self.is_solid {
            let mut guard = self.solid.lock().unwrap_or_else(PoisonError::into_inner);
            if guard.reader.is_none() {
                let stream = self.source.open_stream()?;
                let rar = Archive::with_limits(stream, cbr_limits()).map_err(map_rar_err)?;
                guard.reader = Some(rar);
            }
            let buf = match guard.reader.as_mut() {
                Some(r) => r.read_entry(entry.rar_idx).map_err(map_rar_err)?,
                None => return Err(OpenError::Invalid),
            };
            if let Some((w, h)) = probe_dimensions(&buf) {
                guard.cache.sizes.insert(entry.rar_idx, page_size(w, h));
            }
            let arc = Arc::new(buf);
            guard.cache.insert_bytes(entry.rar_idx, Arc::clone(&arc));
            return Ok(arc);
        }

        let buf = self.with_rar(|rar| rar.read_entry(entry.rar_idx).map_err(map_rar_err))?;
        let arc = Arc::new(buf);
        if !entry.stored {
            let mut guard = self.solid.lock().unwrap_or_else(PoisonError::into_inner);
            guard.cache.insert_bytes(entry.rar_idx, Arc::clone(&arc));
        }
        Ok(arc)
    }

    fn probe_solid(&self, missing: &BTreeMap<usize, bool>) -> Result<(), OpenError> {
        let mut guard = self.solid.lock().unwrap_or_else(PoisonError::into_inner);
        if guard.reader.is_none() {
            let stream = self.source.open_stream()?;
            let rar = Archive::with_limits(stream, cbr_limits()).map_err(map_rar_err)?;
            guard.reader = Some(rar);
        }
        for &rar_idx in missing.keys() {
            let res = guard.reader.as_mut().map(|r| r.read_entry(rar_idx));
            if let Some(Ok(buf)) = res {
                if let Some((w, h)) = probe_dimensions(&buf) {
                    guard.cache.sizes.insert(rar_idx, page_size(w, h));
                }
                guard.cache.insert_bytes(rar_idx, Arc::new(buf));
            }
        }
        Ok(())
    }

    fn probe_non_solid(&self, missing: &BTreeMap<usize, bool>) -> Result<(), OpenError> {
        let mut sizes: Vec<(usize, PageSize)> = Vec::with_capacity(missing.len());
        let mut warmed: Vec<(usize, Arc<Vec<u8>>)> = Vec::new();

        self.with_rar(|rar| {
            for (&rar_idx, &stored) in missing {
                if stored {
                    if let Ok(head) = rar.read_entry_prefix(rar_idx, PROBE_BYTES)
                        && let Some((w, h)) = probe_dimensions(&head)
                    {
                        sizes.push((rar_idx, page_size(w, h)));
                        continue;
                    }
                    if let Ok(head) = rar.read_entry_prefix(rar_idx, FALLBACK_PROBE_BYTES)
                        && let Some((w, h)) = probe_dimensions(&head)
                    {
                        sizes.push((rar_idx, page_size(w, h)));
                    }
                } else if let Ok(buf) = rar.read_entry(rar_idx) {
                    if let Some((w, h)) = probe_dimensions(&buf) {
                        sizes.push((rar_idx, page_size(w, h)));
                    }
                    warmed.push((rar_idx, Arc::new(buf)));
                }
            }
            Ok(())
        })?;

        let mut guard = self.solid.lock().unwrap_or_else(PoisonError::into_inner);
        for (idx, sz) in sizes {
            guard.cache.sizes.insert(idx, sz);
        }
        for (idx, bytes) in warmed {
            guard.cache.insert_bytes(idx, bytes);
        }
        Ok(())
    }

    fn with_rar<T>(
        &self,
        f: impl FnOnce(&mut Archive<Stream>) -> Result<T, OpenError>,
    ) -> Result<T, OpenError> {
        let cached = self
            .pool
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .pop();
        let mut rar = match cached {
            Some(r) => r,
            None => Archive::with_limits(self.source.open_stream()?, cbr_limits())
                .map_err(map_rar_err)?,
        };
        let res = f(&mut rar);
        let mut guard = self.pool.lock().unwrap_or_else(PoisonError::into_inner);
        if guard.len() < MAX_POOLED_RARS {
            guard.push(rar);
        }
        res
    }
}

fn cbr_limits() -> Limits {
    Limits {
        max_entries: MAX_ENTRIES,
        max_entry_bytes: MAX_ENTRY,
        max_dict_bytes: MAX_DICT_KB * 1024,
    }
}

fn map_rar_err(err: RarError) -> OpenError {
    match err {
        RarError::Encrypted => OpenError::Encrypted,
        RarError::Unsupported => OpenError::Unsupported,
        RarError::TooLarge => OpenError::TooLarge,
        RarError::Invalid | RarError::CrcMismatch => OpenError::Invalid,
    }
}

/// Fast catalog check: RAR4, RAR5, or SFX header with images or encryption.
pub(crate) fn is_cbr_reader<R: Read + Seek>(reader: &mut R) -> bool {
    if reader.seek(SeekFrom::Start(0)).is_err() || mareader_rar::sniff_reader(reader).is_none() {
        return false;
    }
    match Archive::with_limits(reader, cbr_limits()) {
        Err(RarError::Encrypted) => true,
        Err(_) => false,
        Ok(arch) => arch
            .entries()
            .iter()
            .any(|e| !e.is_dir && !e.is_symlink && (e.is_encrypted || is_image_entry(&e.name))),
    }
}
