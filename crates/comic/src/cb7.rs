//! CB7 (7-Zip) archive backend with bounded solid-block LRU caching.

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::io::Seek as _;
use std::io::SeekFrom;
use std::sync::{Arc, Mutex, PoisonError};

use mareader_pdf::{MAX_PAGES, OutlineEntry, PageSize};
use sevenz_rust2::{Archive, BlockDecoder, Error as SevenZError, Password};

use crate::archive::{RawSource, probe_reader_size, read_capped};
use crate::exif::DEFAULT_COMIC_PAGE;
use crate::info::{ComicInfo, MAX_INFO_BYTES};
use crate::order::{
    clean_path, comic_info_depth, folder_outline, is_image_entry, natural_path_cmp,
};
use crate::{MAX_DICT_KB, MAX_ENTRIES, MAX_ENTRY, OpenError};

/// Maximum uncompressed page bytes retained across solid-block reads (64 MiB).
const SOLID_CACHE_CAP: usize = 64 << 20;
/// Solid blocks up to this image total cache every page on first decode.
const WHOLE_BLOCK_WARM_CAP: u64 = 32 << 20;
/// Sliding read-ahead entries cached when decoding inside a huge solid block.
const SOLID_WINDOW_AHEAD: usize = 7;
const SOLID_WINDOW_BEHIND: usize = 2;
const AES_CODER_ID: &[u8] = &[0x06, 0xF1, 0x07, 0x01];

type BlockKey = (usize, usize);
type CachedBytes = (BlockKey, Arc<Vec<u8>>);
type ExtractedPage = (BlockKey, Arc<Vec<u8>>, Option<PageSize>);

#[derive(Clone, Copy)]
struct Cb7Page {
    block_idx: usize,
    block_ord: usize,
}

#[derive(Default)]
struct SolidCache {
    entries: VecDeque<CachedBytes>,
    sizes: HashMap<BlockKey, PageSize>,
    bytes: usize,
}

impl SolidCache {
    fn get_bytes(&mut self, key: BlockKey) -> Option<Arc<Vec<u8>>> {
        let pos = self.entries.iter().position(|(k, _)| *k == key)?;
        let item = self.entries.remove(pos)?;
        let out = Arc::clone(&item.1);
        self.entries.push_back(item);
        Some(out)
    }

    fn insert_bytes(&mut self, key: BlockKey, data: Arc<Vec<u8>>) {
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

    fn clear_bytes(&mut self) {
        self.entries.clear();
        self.entries.shrink_to_fit();
        self.bytes = 0;
    }
}

/// Thread-safe CB7 archive with per-block ordinal mapping and solid LRU cache.
pub(crate) struct Cb7Archive {
    source: RawSource,
    archive: Arc<Archive>,
    pages: Vec<Cb7Page>,
    block_image_totals: Vec<u64>,
    block_image_ords: Vec<Vec<usize>>,
    info: ComicInfo,
    outline: Vec<OutlineEntry>,
    cache: Mutex<SolidCache>,
}

impl Cb7Archive {
    pub(crate) fn open(source: RawSource) -> Result<Self, OpenError> {
        let archive = source.with_stream(|stream| {
            stream
                .seek(SeekFrom::Start(0))
                .map_err(|_| OpenError::Invalid)?;
            Archive::read_with_memory_limit(stream, &Password::empty(), MAX_DICT_KB)
                .map_err(map_7z_err)
        })?;

        if archive.files.len() > MAX_ENTRIES {
            return Err(OpenError::TooLarge);
        }
        if is_encrypted(&archive) {
            return Err(OpenError::Encrypted);
        }

        // Map `file_idx -> (block_idx, ordinal_within_block)`.
        let mut block_counts = vec![0usize; archive.blocks.len()];
        let mut file_loc: Vec<Option<(usize, usize)>> = Vec::with_capacity(archive.files.len());
        for file_idx in 0..archive.files.len() {
            let block_opt = archive
                .stream_map
                .file_block_index
                .get(file_idx)
                .copied()
                .flatten();
            let loc = block_opt.and_then(|b| {
                let ord = block_counts.get_mut(b)?;
                let cur = *ord;
                *ord += 1;
                Some((b, cur))
            });
            file_loc.push(loc);
        }

        let mut raw_pages: Vec<(String, Cb7Page)> = Vec::new();
        let mut info_loc: Option<(usize, usize, usize, u64)> = None;
        let mut block_image_totals = vec![0u64; archive.blocks.len()];
        let mut block_image_ords = vec![Vec::new(); archive.blocks.len()];

        for (file_idx, entry) in archive.files.iter().enumerate() {
            if entry.is_directory || entry.is_anti_item || !entry.has_stream {
                continue;
            }
            let Some((block_idx, block_ord)) = file_loc.get(file_idx).copied().flatten() else {
                continue;
            };
            let name = entry.name.as_str();
            let size = entry.size;
            if let Some(depth) = comic_info_depth(name)
                && size <= MAX_INFO_BYTES
                && info_loc.is_none_or(|(best, _, _, _)| depth < best)
            {
                info_loc = Some((depth, block_idx, block_ord, size));
                continue;
            }
            if is_image_entry(name) {
                if size > MAX_ENTRY {
                    return Err(OpenError::TooLarge);
                }
                if let Some(clean) = clean_path(name) {
                    if let Some(sum) = block_image_totals.get_mut(block_idx) {
                        *sum = sum.saturating_add(size);
                    }
                    if let Some(ords) = block_image_ords.get_mut(block_idx) {
                        ords.push(block_ord);
                    }
                    raw_pages.push((
                        clean,
                        Cb7Page {
                            block_idx,
                            block_ord,
                        },
                    ));
                }
            }
        }

        if raw_pages.is_empty() {
            return Err(OpenError::NoPages);
        }
        if raw_pages.len() > MAX_PAGES {
            return Err(OpenError::TooLarge);
        }
        for ords in &mut block_image_ords {
            ords.sort_unstable();
        }

        raw_pages.sort_by(|a, b| natural_path_cmp(&a.0, &b.0));
        let paths: Vec<String> = raw_pages.iter().map(|(p, _)| p.clone()).collect();
        let pages: Vec<Cb7Page> = raw_pages.into_iter().map(|(_, p)| p).collect();
        let archive = Arc::new(archive);

        let info = info_loc
            .and_then(|(_, b_idx, b_ord, size)| {
                let xml =
                    extract_single(&source, &archive, b_idx, b_ord, size, MAX_INFO_BYTES).ok()?;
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
            archive,
            pages,
            block_image_totals,
            block_image_ords,
            info,
            outline,
            cache: Mutex::new(SolidCache::default()),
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

    pub(crate) fn rest(&self) {
        self.cache
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clear_bytes();
    }

    pub(crate) fn needs_progressive_open(&self, threshold: usize) -> bool {
        self.pages.len() > threshold.min(12) || (self.archive.is_solid && self.pages.len() > 8)
    }

    /// Probes dimensions for `pages` in one pass per touched 7z block.
    pub(crate) fn probe_batch(&self, pages: &[usize]) -> Vec<(usize, PageSize)> {
        let mut results = HashMap::with_capacity(pages.len());
        let mut by_block: BTreeMap<usize, usize> = BTreeMap::new();
        {
            let guard = self.cache.lock().unwrap_or_else(PoisonError::into_inner);
            for &page in pages {
                let Some(entry) = self.pages.get(page) else {
                    continue;
                };
                if let Some(&sz) = guard.sizes.get(&(entry.block_idx, entry.block_ord)) {
                    results.insert(page, sz);
                } else {
                    let max_ord = by_block.entry(entry.block_idx).or_insert(0);
                    *max_ord = (*max_ord).max(entry.block_ord);
                }
            }
        }

        for (block_idx, stop_ord) in by_block {
            let _ = self.scan_block_headers(block_idx, stop_ord);
        }

        let guard = self.cache.lock().unwrap_or_else(PoisonError::into_inner);
        pages
            .iter()
            .map(|&page| {
                let sz = results
                    .get(&page)
                    .copied()
                    .or_else(|| {
                        let e = self.pages.get(page)?;
                        guard.sizes.get(&(e.block_idx, e.block_ord)).copied()
                    })
                    .unwrap_or(DEFAULT_COMIC_PAGE);
                (page, sz)
            })
            .collect()
    }

    pub(crate) fn read_page(&self, page: usize) -> Result<Arc<Vec<u8>>, OpenError> {
        let entry = *self.pages.get(page).ok_or(OpenError::Invalid)?;
        let key = (entry.block_idx, entry.block_ord);
        if let Some(hit) = self
            .cache
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get_bytes(key)
        {
            return Ok(hit);
        }

        let block_total = self
            .block_image_totals
            .get(entry.block_idx)
            .copied()
            .unwrap_or(u64::MAX);
        let whole = block_total <= WHOLE_BLOCK_WARM_CAP;
        let min_ord = if whole {
            0
        } else {
            entry.block_ord.saturating_sub(SOLID_WINDOW_BEHIND)
        };
        let max_ord = if whole {
            usize::MAX
        } else {
            entry.block_ord.saturating_add(SOLID_WINDOW_AHEAD)
        };
        let image_ords = self.block_image_ords.get(entry.block_idx);

        let mut extracted: Vec<ExtractedPage> = Vec::new();
        let mut target_bytes: Option<Arc<Vec<u8>>> = None;
        let password = Password::empty();

        self.source.with_stream(|stream| {
            stream
                .seek(SeekFrom::Start(0))
                .map_err(|_| OpenError::Invalid)?;
            let decoder = BlockDecoder::new_with_memory_limit(
                1,
                MAX_DICT_KB,
                entry.block_idx,
                &self.archive,
                &password,
                stream,
            );
            let mut ord = 0usize;
            decoder
                .for_each_entries(&mut |ae, reader| {
                    let cur = ord;
                    ord += 1;
                    let want = cur == entry.block_ord
                        || (cur >= min_ord
                            && cur <= max_ord
                            && image_ords.is_some_and(|v| v.binary_search(&cur).is_ok()));
                    if want && let Ok(buf) = read_capped(reader, ae.size, MAX_ENTRY) {
                        let sz = crate::exif::probe_dimensions(&buf)
                            .map(|(w, h)| crate::exif::page_size(w, h));
                        let arc = Arc::new(buf);
                        if cur == entry.block_ord {
                            target_bytes = Some(Arc::clone(&arc));
                        }
                        extracted.push(((entry.block_idx, cur), arc, sz));
                    }
                    Ok(cur < max_ord)
                })
                .map_err(map_7z_err)?;
            Ok(())
        })?;

        let mut guard = self.cache.lock().unwrap_or_else(PoisonError::into_inner);
        for (k, bytes, sz) in extracted {
            if let Some(sz) = sz {
                guard.sizes.insert(k, sz);
            }
            guard.insert_bytes(k, bytes);
        }
        target_bytes.ok_or(OpenError::Invalid)
    }

    fn scan_block_headers(&self, block_idx: usize, stop_ord: usize) -> Result<(), OpenError> {
        let image_ords = self.block_image_ords.get(block_idx);
        let warm_opening = block_idx == 0;
        let mut found_sizes: Vec<(BlockKey, PageSize)> = Vec::new();
        let mut warm_pages: Vec<CachedBytes> = Vec::new();
        let password = Password::empty();

        self.source.with_stream(|stream| {
            stream
                .seek(SeekFrom::Start(0))
                .map_err(|_| OpenError::Invalid)?;
            let decoder = BlockDecoder::new_with_memory_limit(
                1,
                MAX_DICT_KB,
                block_idx,
                &self.archive,
                &password,
                stream,
            );
            let mut ord = 0usize;
            decoder
                .for_each_entries(&mut |ae, reader| {
                    let cur = ord;
                    ord += 1;
                    let is_img = image_ords.is_some_and(|v| v.binary_search(&cur).is_ok());
                    if is_img {
                        if warm_opening
                            && warm_pages.len() < 4
                            && ae.size <= (16 << 20)
                            && let Ok(buf) = read_capped(reader, ae.size, MAX_ENTRY)
                        {
                            if let Some((w, h)) = crate::exif::probe_dimensions(&buf) {
                                found_sizes.push(((block_idx, cur), crate::exif::page_size(w, h)));
                            }
                            warm_pages.push(((block_idx, cur), Arc::new(buf)));
                        } else if let Some(sz) = probe_reader_size(reader, ae.size) {
                            found_sizes.push(((block_idx, cur), sz));
                        }
                    }
                    Ok(cur < stop_ord)
                })
                .map_err(map_7z_err)?;
            Ok(())
        })?;

        let mut guard = self.cache.lock().unwrap_or_else(PoisonError::into_inner);
        for (k, sz) in found_sizes {
            guard.sizes.insert(k, sz);
        }
        for (k, bytes) in warm_pages {
            guard.insert_bytes(k, bytes);
        }
        Ok(())
    }
}

fn extract_single(
    source: &RawSource,
    archive: &Archive,
    block_idx: usize,
    target_ord: usize,
    declared_size: u64,
    cap: u64,
) -> Result<Vec<u8>, OpenError> {
    let mut found = None;
    let password = Password::empty();
    source.with_stream(|stream| {
        stream
            .seek(SeekFrom::Start(0))
            .map_err(|_| OpenError::Invalid)?;
        let decoder = BlockDecoder::new_with_memory_limit(
            1,
            MAX_DICT_KB,
            block_idx,
            archive,
            &password,
            stream,
        );
        let mut ord = 0usize;
        decoder
            .for_each_entries(&mut |_, reader| {
                let cur = ord;
                ord += 1;
                if cur == target_ord {
                    found = read_capped(reader, declared_size, cap).ok();
                    return Ok(false);
                }
                Ok(true)
            })
            .map_err(map_7z_err)?;
        Ok(())
    })?;
    found.ok_or(OpenError::Invalid)
}

fn is_encrypted(archive: &Archive) -> bool {
    archive
        .blocks
        .iter()
        .flat_map(|b| b.coders.iter())
        .any(|c| c.encoder_method_id() == AES_CODER_ID)
}

fn map_7z_err(err: SevenZError) -> OpenError {
    match err {
        SevenZError::PasswordRequired | SevenZError::MaybeBadPassword(_) => OpenError::Encrypted,
        SevenZError::UnsupportedCompressionMethod(_) => OpenError::Unsupported,
        SevenZError::MaxMemLimited { .. } => OpenError::TooLarge,
        _ => OpenError::Invalid,
    }
}
