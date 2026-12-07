//! CBZ (ZIP) archive backend with pooled `ZipArchive` handles for O(1) seeks.

use std::sync::{Arc, Mutex, PoisonError};

use mareader_pdf::{MAX_PAGES, OutlineEntry, PageSize};
use zip::ZipArchive;
use zip::result::ZipError;

use crate::archive::{RawSource, Stream, probe_reader_size, read_capped};
use crate::info::{ComicInfo, MAX_INFO_BYTES};
use crate::order::{
    clean_path, comic_info_depth, folder_outline, is_image_entry, natural_path_cmp,
};
use crate::{MAX_ENTRIES, MAX_ENTRY, OpenError};

const MAX_POOLED_ZIPS: usize = 6;

#[derive(Clone)]
struct CbzPage {
    zip_index: usize,
    size: u64,
}

/// Thread-safe CBZ archive pooling parsed `ZipArchive` handles across workers.
pub(crate) struct CbzArchive {
    source: RawSource,
    zips: Mutex<Vec<ZipArchive<Stream>>>,
    pages: Vec<CbzPage>,
    info: ComicInfo,
    outline: Vec<OutlineEntry>,
}

impl CbzArchive {
    pub(crate) fn open(source: RawSource) -> Result<Self, OpenError> {
        let stream = source.open_stream()?;
        let mut zip = ZipArchive::new(stream).map_err(map_zip_err)?;
        let total = zip.len();
        if total > MAX_ENTRIES {
            return Err(OpenError::TooLarge);
        }
        // Reject real EPUB containers so callers never confuse EPUB and CBZ.
        if zip.by_name("META-INF/container.xml").is_ok() {
            return Err(OpenError::Invalid);
        }

        let mut raw_pages: Vec<(String, CbzPage)> = Vec::new();
        let mut info_entry: Option<(usize, usize, u64)> = None;
        let mut saw_encrypted = false;

        for idx in 0..total {
            let meta = zip.by_index_raw(idx).map_err(map_zip_err)?;
            if meta.encrypted() {
                saw_encrypted = true;
                continue;
            }
            if meta.is_dir() {
                continue;
            }
            let name = String::from_utf8_lossy(meta.name_raw()).into_owned();
            let size = meta.size();
            if let Some(depth) = comic_info_depth(&name)
                && size <= MAX_INFO_BYTES
                && info_entry.is_none_or(|(best, _, _)| depth < best)
            {
                info_entry = Some((depth, idx, size));
                continue;
            }
            if is_image_entry(&name) {
                if size > MAX_ENTRY {
                    return Err(OpenError::TooLarge);
                }
                if let Some(clean) = clean_path(&name) {
                    raw_pages.push((
                        clean,
                        CbzPage {
                            zip_index: idx,
                            size,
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
        let pages: Vec<CbzPage> = raw_pages.into_iter().map(|(_, p)| p).collect();

        let info = info_entry
            .and_then(|(_, idx, size)| {
                let mut entry = zip.by_index(idx).ok()?;
                let xml = read_capped(&mut entry, size, MAX_INFO_BYTES).ok()?;
                Some(ComicInfo::parse(&xml, pages.len()))
            })
            .unwrap_or_default();

        let outline = if info.bookmarks.is_empty() {
            folder_outline(&paths)
        } else {
            info.bookmarks.clone()
        };

        Ok(Self {
            source,
            zips: Mutex::new(vec![zip]),
            pages,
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

    pub(crate) fn probe_page(&self, page: usize) -> Option<PageSize> {
        let entry = self.pages.get(page)?;
        self.with_zip(|zip| {
            let mut file = zip.by_index(entry.zip_index).map_err(map_zip_err)?;
            probe_reader_size(&mut file, entry.size).ok_or(OpenError::Invalid)
        })
        .ok()
    }

    pub(crate) fn read_page(&self, page: usize) -> Result<Arc<Vec<u8>>, OpenError> {
        let entry = self.pages.get(page).ok_or(OpenError::Invalid)?;
        self.with_zip(|zip| {
            let mut file = zip.by_index(entry.zip_index).map_err(map_zip_err)?;
            read_capped(&mut file, entry.size, MAX_ENTRY).map(Arc::new)
        })
    }

    fn with_zip<T>(
        &self,
        f: impl FnOnce(&mut ZipArchive<Stream>) -> Result<T, OpenError>,
    ) -> Result<T, OpenError> {
        let cached = self
            .zips
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .pop();
        let mut zip = match cached {
            Some(z) => z,
            None => ZipArchive::new(self.source.open_stream()?).map_err(map_zip_err)?,
        };
        let res = f(&mut zip);
        let mut guard = self.zips.lock().unwrap_or_else(PoisonError::into_inner);
        if guard.len() < MAX_POOLED_ZIPS {
            guard.push(zip);
        }
        res
    }
}

fn map_zip_err(err: ZipError) -> OpenError {
    match err {
        ZipError::UnsupportedArchive(msg) if msg.to_ascii_lowercase().contains("password") => {
            OpenError::Encrypted
        }
        ZipError::UnsupportedArchive(_) => OpenError::Unsupported,
        _ => OpenError::Invalid,
    }
}

/// Fast check: ZIP signature without `META-INF/container.xml`, with >= 1 image.
pub(crate) fn is_cbz_stream(stream: &mut Stream) -> bool {
    let Ok(mut zip) = ZipArchive::new(stream) else {
        return false;
    };
    if zip.len() > MAX_ENTRIES || zip.by_name("META-INF/container.xml").is_ok() {
        return false;
    }
    for i in 0..zip.len() {
        let Ok(entry) = zip.by_index_raw(i) else {
            continue;
        };
        let name = String::from_utf8_lossy(entry.name_raw());
        if !entry.is_dir() && is_image_entry(&name) {
            return true;
        }
    }
    false
}
