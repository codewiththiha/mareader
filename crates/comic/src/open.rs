//! Progressive comic opener: instant target-window preview, background finish.

#[cfg(not(target_arch = "wasm32"))]
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use mareader_pdf::PageSize;

use crate::OpenError;
use crate::archive::{Backend, RawSource};
use crate::comic::{Comic, SharedComic};
use crate::exif::DEFAULT_COMIC_PAGE;
use crate::raster::FrameCache;

/// Comics with more pages than this emit a fast preview around the target page.
pub const PREVIEW_THRESHOLD: usize = 24;
const PREVIEW_BEFORE: usize = 6;
const PREVIEW_AFTER: usize = 14;
const BG_BATCH_PAGES: usize = 32;

/// One resumable step while opening a comic archive.
#[derive(Debug)]
pub enum OpenStep {
    Continue,
    Preview(Comic),
    Complete(Comic),
}

/// Resumable state machine probing comic page headers in bounded steps.
pub struct OpenComic {
    shared: Arc<SharedComic>,
    target_page: usize,
    sizes: Vec<Option<PageSize>>,
    fallback: PageSize,
    previewed: bool,
    cursor: usize,
    progressive: bool,
}

impl OpenComic {
    /// Opens shared archive bytes, optionally focused at `target`.
    pub fn new(bytes: Arc<Vec<u8>>, target: Option<usize>) -> Result<Self, OpenError> {
        Self::from_source(RawSource::from_bytes(bytes), target)
    }

    /// Streams from `path` on desktop without reading the whole file.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn open_path(path: &Path, target: Option<usize>) -> Result<Self, OpenError> {
        Self::from_source(RawSource::from_path(path)?, target)
    }

    fn from_source(source: RawSource, target: Option<usize>) -> Result<Self, OpenError> {
        let backend = Backend::open(source)?;
        let count = backend.page_count();
        let progressive = backend.needs_progressive_open(PREVIEW_THRESHOLD);
        let focus = target.unwrap_or(0).min(count.saturating_sub(1));
        let shared = Arc::new(SharedComic {
            backend,
            frames: FrameCache::default(),
        });
        Ok(Self {
            shared,
            target_page: focus,
            sizes: vec![None; count],
            fallback: DEFAULT_COMIC_PAGE,
            previewed: false,
            cursor: 0,
            progressive,
        })
    }

    /// True when the archive is large enough to emit a `Preview` first.
    pub fn is_progressive(&self) -> bool {
        self.progressive
    }

    /// Target page index this opener centres its initial preview window on.
    pub fn target_page(&self) -> usize {
        self.target_page
    }

    /// Advances one step without cancellation.
    pub fn step(&mut self) -> Result<OpenStep, OpenError> {
        let never = AtomicBool::new(false);
        self.step_cancellable(&never)
    }

    /// Completes all remaining steps synchronously.
    pub fn finish(&mut self) -> Result<Comic, OpenError> {
        loop {
            match self.step()? {
                OpenStep::Complete(comic) => return Ok(comic),
                OpenStep::Continue | OpenStep::Preview(_) => {}
            }
        }
    }

    /// Advances header probing, yielding early if `pause` is signalled.
    pub fn step_cancellable(&mut self, pause: &AtomicBool) -> Result<OpenStep, OpenError> {
        let count = self.sizes.len();
        if !self.progressive {
            let all: Vec<usize> = (0..count).collect();
            self.apply_batch(&all);
            return Ok(OpenStep::Complete(self.snapshot(true)));
        }

        if !self.previewed {
            let start = self.target_page.saturating_sub(PREVIEW_BEFORE);
            let end = (self.target_page + PREVIEW_AFTER).min(count);
            let mut window: Vec<usize> = Vec::with_capacity(end - start + 2);
            window.push(0);
            for p in start..end {
                if p != 0 {
                    window.push(p);
                }
            }
            self.apply_batch(&window);
            self.fallback = self.representative_size();
            self.previewed = true;
            if self.all_probed() {
                return Ok(OpenStep::Complete(self.snapshot(true)));
            }
            return Ok(OpenStep::Preview(self.snapshot(false)));
        }

        while self.cursor < count {
            if pause.load(Ordering::Relaxed) {
                return Ok(OpenStep::Continue);
            }
            let mut batch = Vec::with_capacity(BG_BATCH_PAGES);
            while self.cursor < count && batch.len() < BG_BATCH_PAGES {
                let p = self.cursor;
                self.cursor += 1;
                if self.sizes.get(p).copied().flatten().is_none() {
                    batch.push(p);
                }
            }
            if !batch.is_empty() {
                self.apply_batch(&batch);
            }
        }

        Ok(OpenStep::Complete(self.snapshot(true)))
    }

    fn apply_batch(&mut self, pages: &[usize]) {
        for (page, sz) in self.shared.backend.probe_batch(pages) {
            if let Some(slot) = self.sizes.get_mut(page) {
                *slot = Some(sz);
            }
        }
    }

    fn all_probed(&self) -> bool {
        self.sizes.iter().all(Option::is_some)
    }

    fn representative_size(&self) -> PageSize {
        // Prefer an interior page over page 0 (covers may be wraparounds).
        self.sizes
            .get(self.target_page)
            .copied()
            .flatten()
            .or_else(|| self.sizes.iter().skip(1).find_map(|s| *s))
            .or_else(|| self.sizes.first().copied().flatten())
            .unwrap_or(DEFAULT_COMIC_PAGE)
    }

    fn snapshot(&self, complete: bool) -> Comic {
        let fallback = self.fallback;
        let sizes = self.sizes.iter().map(|s| s.unwrap_or(fallback)).collect();
        Comic {
            shared: Arc::clone(&self.shared),
            sizes,
            complete,
        }
    }
}
