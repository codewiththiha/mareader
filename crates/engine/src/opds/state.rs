//! Per-catalog sync memory: what was taken, what failed, when to retry.

use std::collections::{BTreeMap, HashSet, VecDeque};
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};

use mareader_library::{BookId, disk};
use mareader_settings::Catalog;
use serde::{Deserialize, Serialize};

use super::fetch::SyncHit;
use super::{Feed, Link};

/// The byte `mareader_fetch::Halt::Cancel` carries: the fetch crate is
/// desktop-only, this state is not, so the value is spelled here.
const HALT_CANCEL: u8 = 2;

/// File beside the library records holding sync memory.
const FILE: &str = "opds-sync.json";
/// Milliseconds between automatic checks of one catalog.
pub const CHECK_GAP_MS: u64 = 5 * 60 * 1000;
/// Download attempts before a failure rests until the book changes.
const MAX_ATTEMPTS: u32 = 3;
/// First retry wait in milliseconds; each retry doubles it.
const RETRY_MS: u64 = 60 * 1000;
/// Entries remembered per catalog at most.
const MAX_KNOWN: usize = 2000;
/// Downloads taken at once at most.
const MAX_IN_FLIGHT: usize = 3;
/// Unwritten changes that force a save.
const FLUSH_CHANGES: usize = 10;
/// Cover fetches taken at once at most.
const MAX_COVER_FLIGHT: usize = 4;
/// Milliseconds between saves while changes wait.
const FLUSH_MS: u64 = 30 * 1000;

/// One catalog's sync memory, as saved.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct CatalogSync {
    /// When this catalog was last checked, epoch milliseconds.
    pub last_checked_ms: u64,
    /// Taken-down entry keys, each with its last-change text.
    pub known: BTreeMap<String, String>,
    /// Where each taken entry landed, as a book id text.
    pub placed: BTreeMap<String, String>,
    /// Entries whose download failed, with their retry state.
    pub failed: BTreeMap<String, Failed>,
    /// Why the last check failed, when it did.
    pub last_error: String,
}

/// One book in hand, as the activity stack reads it.
#[derive(Clone, Debug, PartialEq)]
pub struct Downloading {
    /// The flight's number, stable from queue to landing.
    pub seq: u64,
    /// The catalog it came from, by id and name.
    pub catalog_id: String,
    pub catalog_name: String,
    /// Its stable entry identity and display title.
    pub entry: String,
    pub title: String,
    /// Last-change text from the feed.
    pub updated: String,
    /// Asked for by the reader, not by a sync check.
    pub manual: bool,
    /// Waiting for a free slot.
    pub queued: bool,
    /// Its bytes are in; landing runs.
    pub landing: bool,
    /// The share in, when the server named a size.
    pub fraction: Option<f32>,
}

/// How one flight settled, remembered for its stack line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DownloadOutcome {
    Landed,
    Failed,
    Stopped,
}

/// One failed download: tries made, and when the next may run.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Failed {
    /// Last-change text when it failed.
    pub updated: String,
    /// Downloads tried so far.
    pub attempts: u32,
    /// Epoch milliseconds before which no retry runs.
    pub next_ms: u64,
}

/// One download waiting for, or holding, a slot.
#[derive(Clone, Debug, PartialEq)]
pub struct Pending {
    /// The catalog the book came from.
    pub catalog: Catalog,
    /// Stable entry identity.
    pub key: String,
    /// Display title.
    pub title: String,
    /// Last-change text from the feed.
    pub updated: String,
    /// Absolute download address.
    pub url: String,
    /// Media type the feed gave the link, when it gave one.
    pub kind: String,
    /// The record the feed advertises for this publication.
    pub meta: super::PublicationMeta,
    /// Asked for by the reader, not by a sync check.
    pub manual: bool,
}

/// One cover image waiting to be fetched, or going.
#[derive(Clone, Debug)]
pub struct CoverJob {
    /// The catalog whose credentials may be needed.
    pub catalog: Catalog,
    /// Cache key naming this cover's file.
    pub key: String,
    /// Absolute cover address.
    pub url: String,
    /// Where the bytes will wait.
    pub dest: PathBuf,
}

/// Runtime sync state; `records` is the part saved to disk.
#[derive(Default)]
pub struct OpdsState {
    dir: Option<PathBuf>,
    records: BTreeMap<String, CatalogSync>,
    checking: HashSet<String>,
    queue: VecDeque<Pending>,
    /// Feeds fetched this session, by their cache key.
    feeds: BTreeMap<String, Feed>,
    /// Why the last fetch of each key failed.
    feed_errors: BTreeMap<String, String>,
    /// Cache keys with a fetch still going.
    fetching: HashSet<String>,
    active: HashSet<(String, String)>,
    in_flight: usize,
    landing: HashSet<(String, String)>,
    /// Stop flags of streaming downloads, by catalog and entry.
    halts: BTreeMap<(String, String), Arc<AtomicU8>>,
    /// Bytes in against the total, for streaming downloads.
    progress: BTreeMap<(String, String), (u64, Option<u64>)>,
    /// The number each flight goes by, from queue to landing.
    seqs: BTreeMap<(String, String), u64>,
    /// The downloads a slot holds, by catalog and entry.
    jobs: BTreeMap<(String, String), Pending>,
    /// How flights settled, by number, for their stack lines.
    outcomes: BTreeMap<u64, DownloadOutcome>,
    next_flight: u64,
    /// Search links catalogs advertised, by catalog id: whichever
    /// feed named one lends it to every shelf of that catalog.
    search_links: BTreeMap<String, Link>,
    /// Deep searches walking right now, by catalog id and query.
    searching: HashSet<(String, String)>,
    cover_queue: VecDeque<CoverJob>,
    cover_active: HashSet<String>,
    cover_failed: HashSet<String>,
    cover_in_flight: usize,
    changed: usize,
    flushed_ms: u64,
}

impl OpdsState {
    /// Reads sync memory kept in `dir`; unreadable means a fresh start.
    pub fn load(dir: &Path) -> Self {
        let mut state = Self {
            dir: Some(dir.to_owned()),
            ..Self::default()
        };
        if let Ok(text) = std::fs::read_to_string(dir.join(FILE))
            && let Ok(records) = serde_json::from_str(&text)
        {
            state.records = records;
        }
        state
    }

    /// Whether any check or download is still going.
    pub fn busy(&self) -> bool {
        !self.checking.is_empty() || self.in_flight > 0 || !self.queue.is_empty()
    }

    /// One catalog's saved memory, when it has any.
    pub fn record(&self, catalog_id: &str) -> Option<&CatalogSync> {
        self.records.get(catalog_id)
    }

    /// Whether a download for this entry is queued or going.
    pub fn taking(&self, catalog_id: &str, key: &str) -> bool {
        self.active
            .contains(&(catalog_id.to_owned(), key.to_owned()))
    }

    /// The number `flight` goes by, taking the next when it has none.
    fn flight_seq(&mut self, flight: &(String, String)) -> u64 {
        if let Some(seq) = self.seqs.get(flight) {
            return *seq;
        }
        let seq = self.next_flight;
        self.next_flight += 1;
        self.seqs.insert(flight.clone(), seq);
        seq
    }

    /// Tests and shots: stands one download as streaming partway.
    pub fn seed_taking(&mut self, catalog_id: &str, key: &str) {
        let flight = (catalog_id.to_owned(), key.to_owned());
        self.flight_seq(&flight);
        self.active.insert(flight.clone());
        self.landing.remove(&flight);
        self.in_flight += 1;
    }

    /// Whether this entry's bytes are in and its landing runs.
    pub fn landing(&self, catalog_id: &str, key: &str) -> bool {
        self.landing
            .contains(&(catalog_id.to_owned(), key.to_owned()))
    }

    /// Tests and shots: stands one download as landing landed bytes.
    pub fn seed_landing(&mut self, catalog_id: &str, key: &str) {
        let flight = (catalog_id.to_owned(), key.to_owned());
        self.flight_seq(&flight);
        self.active.insert(flight.clone());
        self.landing.insert(flight);
    }

    /// Whether this entry was taken at this version.
    pub fn taken(&self, catalog_id: &str, key: &str, updated: &str) -> bool {
        match self.records.get(catalog_id).and_then(|r| r.known.get(key)) {
            Some(known) => updated.is_empty() || known.is_empty() || known == updated,
            None => false,
        }
    }

    /// Whether this catalog wants a check at `now_ms`.
    pub fn due(&self, catalog_id: &str, now_ms: u64) -> bool {
        if self.checking.contains(catalog_id) {
            return false;
        }
        match self.records.get(catalog_id) {
            Some(record) => now_ms.saturating_sub(record.last_checked_ms) >= CHECK_GAP_MS,
            None => true,
        }
    }

    /// Marks this catalog's check as running; false when it already runs.
    pub fn begin_check(&mut self, catalog_id: &str) -> bool {
        self.checking.insert(catalog_id.to_owned())
    }

    /// Ends a check, remembering when it ran and how it ended.
    pub fn finish_check(&mut self, catalog_id: &str, now_ms: u64, error: Option<&str>) {
        self.checking.remove(catalog_id);
        let record = self.records.entry(catalog_id.to_owned()).or_default();
        record.last_checked_ms = now_ms;
        record.last_error = error.unwrap_or_default().to_owned();
        self.changed += 1;
    }

    /// Whether this find wants downloading at `now_ms`.
    pub fn wanted(&self, catalog_id: &str, hit: &SyncHit, now_ms: u64) -> bool {
        if hit.key.is_empty()
            || hit.url.is_empty()
            || self
                .active
                .contains(&(catalog_id.to_owned(), hit.key.clone()))
        {
            return false;
        }
        let Some(record) = self.records.get(catalog_id) else {
            return true;
        };
        if let Some(known) = record.known.get(&hit.key) {
            return !hit.updated.is_empty() && *known != hit.updated;
        }
        match record.failed.get(&hit.key) {
            None => true,
            Some(failed) => {
                (!hit.updated.is_empty() && failed.updated != hit.updated)
                    || (failed.attempts < MAX_ATTEMPTS && now_ms >= failed.next_ms)
            }
        }
    }

    /// Queues one download; false when it is already queued or going.
    pub fn enqueue(&mut self, pending: Pending) -> bool {
        let flight = (pending.catalog.id.clone(), pending.key.clone());
        if !self.active.insert(flight.clone()) {
            return false;
        }
        self.flight_seq(&flight);
        self.queue.push_back(pending);
        true
    }

    /// Takes one reader-asked download straight away; false when going.
    pub fn begin_manual(&mut self, pending: &Pending) -> bool {
        let flight = (pending.catalog.id.clone(), pending.key.clone());
        if !self.active.insert(flight.clone()) {
            return false;
        }
        self.flight_seq(&flight);
        self.jobs.insert(flight, pending.clone());
        self.in_flight += 1;
        true
    }

    /// Whether a download slot is free.
    pub fn has_slot(&self) -> bool {
        self.in_flight < MAX_IN_FLIGHT
    }

    /// Takes the next queued download into a slot, if one is free.
    pub fn take_next(&mut self) -> Option<Pending> {
        if !self.has_slot() {
            return None;
        }
        let pending = self.queue.pop_front()?;
        let flight = (pending.catalog.id.clone(), pending.key.clone());
        self.flight_seq(&flight);
        self.jobs.insert(flight, pending.clone());
        self.in_flight += 1;
        Some(pending)
    }

    /// The books in hand, oldest flight first.
    pub fn downloads(&self) -> Vec<Downloading> {
        let mut seen = std::collections::HashSet::new();
        let mut all = Vec::new();
        let mut push = |pending: Option<&Pending>,
                        flight: &(String, String),
                        queued: bool,
                        all: &mut Vec<Downloading>| {
            if !seen.insert(flight.clone()) {
                return;
            }
            let seq = self.seqs.get(flight).copied().unwrap_or(u64::MAX);
            let landing = self.landing.contains(flight);
            let fraction = match landing {
                true => Some(0.9),
                false => self.progress.get(flight).and_then(|(got, total)| {
                    let total = (*total)?;
                    (total > 0).then(|| ((*got as f32 / total as f32).clamp(0.0, 1.0)).min(0.9))
                }),
            };
            all.push(Downloading {
                seq,
                catalog_id: flight.0.clone(),
                catalog_name: pending.map_or_else(|| flight.0.clone(), |p| p.catalog.name.clone()),
                entry: flight.1.clone(),
                title: pending.map_or_else(|| flight.1.clone(), |p| p.title.clone()),
                updated: pending.map_or_default(|p| p.updated.clone()),
                manual: pending.is_some_and(|p| p.manual),
                queued,
                landing,
                fraction,
            });
        };
        for pending in &self.queue {
            let flight = (pending.catalog.id.clone(), pending.key.clone());
            push(Some(pending), &flight, true, &mut all);
        }
        for (flight, pending) in &self.jobs {
            push(Some(pending), flight, false, &mut all);
        }
        for flight in self.seqs.keys() {
            if self.active.contains(flight) {
                push(None, flight, false, &mut all);
            }
        }
        all.sort_by_key(|down| down.seq);
        all
    }

    /// How the flight `seq` settled, when it has.
    pub fn outcome(&self, seq: u64) -> Option<DownloadOutcome> {
        self.outcomes.get(&seq).copied()
    }

    /// Starts a fresh halt flag for one streaming download.
    pub fn arm_halt(&mut self, catalog_id: &str, key: &str) -> Arc<AtomicU8> {
        let halt = Arc::new(AtomicU8::new(0));
        self.halts
            .insert((catalog_id.to_owned(), key.to_owned()), halt.clone());
        halt
    }

    /// Remembers how many bytes one streaming download has in.
    pub fn note_progress(&mut self, catalog_id: &str, key: &str, got: u64, total: Option<u64>) {
        self.progress
            .insert((catalog_id.to_owned(), key.to_owned()), (got, total));
    }

    /// How far one download reads as done, in percent: its bytes count
    /// to ninety and saving holds there; finished downloads show no
    /// percent (their pill has resolved), nor do unknown sizes.
    pub fn download_percent(&self, catalog_id: &str, key: &str) -> Option<u32> {
        let flight = (catalog_id.to_owned(), key.to_owned());
        if !self.active.contains(&flight) {
            return None;
        }
        if self.landing.contains(&flight) {
            return Some(90);
        }
        let (got, total) = *self.progress.get(&flight)?;
        let total = total?;
        if total == 0 {
            return None;
        }
        Some((got.saturating_mul(90) / total).min(90) as u32)
    }

    /// Whether any download is streaming or queued, landing aside.
    pub fn any_downloading(&self) -> bool {
        self.active
            .iter()
            .any(|flight| !self.landing.contains(flight))
    }

    /// Cancels one download: a streaming one is halted, a queued one
    /// dropped. Landing downloads cannot cancel (their bytes are in).
    /// True when there was something to cancel.
    pub fn cancel_download(&mut self, catalog_id: &str, key: &str) -> bool {
        let flight = (catalog_id.to_owned(), key.to_owned());
        if self.landing.contains(&flight) {
            return false;
        }
        let halted = match self.halts.get(&flight) {
            Some(halt) => {
                halt.store(HALT_CANCEL, Ordering::Relaxed);
                true
            }
            None => false,
        };
        let queued_before = self.queue.len();
        self.queue
            .retain(|p| (p.catalog.id.as_str(), p.key.as_str()) != (catalog_id, key));
        let dropped = self.queue.len() != queued_before;
        if halted {
            return true;
        }
        // Nothing is streaming it: queued just now, or only stood seeded.
        if dropped || self.active.contains(&flight) {
            self.finish_download_outcome(catalog_id, key, DownloadOutcome::Stopped);
            return true;
        }
        false
    }

    /// Cancels every streaming or queued download; landings are spared.
    /// How many stopped.
    pub fn cancel_all_downloads(&mut self) -> usize {
        let flights: Vec<(String, String)> = self
            .active
            .iter()
            .filter(|flight| !self.landing.contains(*flight))
            .cloned()
            .collect();
        flights
            .iter()
            .filter(|(id, key)| self.cancel_download(id, key))
            .count()
    }

    /// Frees one download's slot once its bytes are in.
    pub fn release_slot(&mut self, catalog_id: &str, key: &str) {
        self.in_flight = self.in_flight.saturating_sub(1);
        let flight = (catalog_id.to_owned(), key.to_owned());
        self.landing.insert(flight.clone());
        self.halts.remove(&flight);
    }

    /// Ends one download for good once its landing settles.
    pub fn finish_download(&mut self, catalog_id: &str, key: &str) {
        self.finish_download_outcome(catalog_id, key, DownloadOutcome::Stopped);
    }

    /// Ends one download, remembering how its flight settled.
    pub fn finish_download_outcome(
        &mut self,
        catalog_id: &str,
        key: &str,
        outcome: DownloadOutcome,
    ) {
        let flight = (catalog_id.to_owned(), key.to_owned());
        let seq = self.seqs.remove(&flight);
        self.active.remove(&flight);
        self.landing.remove(&flight);
        self.halts.remove(&flight);
        self.progress.remove(&flight);
        self.jobs.remove(&flight);
        if let Some(seq) = seq {
            self.outcomes.insert(seq, outcome);
            while self.outcomes.len() > 64 {
                self.outcomes.pop_first();
            }
        }
    }

    /// Remembers one entry taken, clearing any failure of it.
    pub fn mark_known(&mut self, catalog_id: &str, key: &str, updated: &str) {
        let record = self.records.entry(catalog_id.to_owned()).or_default();
        record.failed.remove(key);
        record.known.insert(key.to_owned(), updated.to_owned());
        while record.known.len() > MAX_KNOWN {
            record.known.pop_first();
        }
        self.changed += 1;
    }

    /// Remembers where a taken entry landed, so it can be shown again.
    pub fn place(&mut self, catalog_id: &str, key: &str, book: BookId) {
        let record = self.records.entry(catalog_id.to_owned()).or_default();
        record.placed.insert(key.to_owned(), book.to_string());
        while record.placed.len() > MAX_KNOWN {
            record.placed.pop_first();
        }
        self.changed += 1;
    }

    /// Where a taken entry landed, when remembered.
    pub fn placed_book(&self, catalog_id: &str, key: &str) -> Option<BookId> {
        let text = self.records.get(catalog_id)?.placed.get(key)?;
        BookId::try_from(text.clone()).ok()
    }

    /// Remembers one failed download, with its next retry time.
    pub fn mark_failed(&mut self, catalog_id: &str, key: &str, updated: &str, now_ms: u64) {
        let record = self.records.entry(catalog_id.to_owned()).or_default();
        let prior = record
            .failed
            .get(key)
            .map(|failed| failed.attempts)
            .unwrap_or(0);
        let attempts = (prior + 1).min(MAX_ATTEMPTS);
        let wait = RETRY_MS.saturating_mul(1u64 << (attempts - 1).min(3));
        record.failed.insert(
            key.to_owned(),
            Failed {
                updated: updated.to_owned(),
                attempts,
                next_ms: now_ms.saturating_add(wait),
            },
        );
        self.changed += 1;
    }

    /// The feed cached under `key`, when one was fetched.
    pub fn feed(&self, key: &str) -> Option<&Feed> {
        self.feeds.get(key)
    }

    /// Every feed cached this session.
    pub fn feeds(&self) -> impl Iterator<Item = &Feed> {
        self.feeds.values()
    }

    /// Why the last fetch under `key` failed, when it did.
    pub fn feed_error(&self, key: &str) -> Option<&str> {
        self.feed_errors.get(key).map(String::as_str)
    }

    /// Whether a fetch under `key` is still going.
    pub fn fetching(&self, key: &str) -> bool {
        self.fetching.contains(key)
    }

    /// Marks a fetch under `key` as going; false when it already goes.
    pub fn begin_fetch(&mut self, key: &str) -> bool {
        self.fetching.insert(key.to_owned())
    }

    /// Ends a fetch under `key`, caching its feed or its failure.
    pub fn finish_fetch(&mut self, key: &str, result: Result<Feed, String>) {
        self.fetching.remove(key);
        match result {
            Ok(feed) => {
                self.feed_errors.remove(key);
                self.feeds.insert(key.to_owned(), feed);
            }
            Err(why) => {
                self.feed_errors.insert(key.to_owned(), why);
            }
        }
    }

    /// Remembers the search link a feed from `catalog_id` advertises.
    pub fn remember_search(&mut self, catalog_id: &str, feed: &Feed) {
        if let Some(link) = feed.search_link() {
            self.search_links
                .insert(catalog_id.to_owned(), link.clone());
        }
    }

    /// The search link remembered for a catalog, when one was seen.
    pub fn search_link(&self, catalog_id: &str) -> Option<&Link> {
        self.search_links.get(catalog_id)
    }

    /// Marks a deep search going; false when it already walks.
    pub fn begin_search(&mut self, catalog_id: &str, query: &str) -> bool {
        self.searching
            .insert((catalog_id.to_owned(), query.to_owned()))
    }

    /// Marks a deep search done.
    pub fn end_search(&mut self, catalog_id: &str, query: &str) {
        self.searching
            .remove(&(catalog_id.to_owned(), query.to_owned()));
    }

    /// Drops one catalog's memory and its queued downloads.
    pub fn forget(&mut self, catalog_id: &str) {
        self.records.remove(catalog_id);
        self.checking.remove(catalog_id);
        self.queue
            .retain(|pending| pending.catalog.id != catalog_id);
        self.cover_queue.retain(|job| job.catalog.id != catalog_id);
        self.active.retain(|(id, _)| id != catalog_id);
        self.landing.retain(|(id, _)| id != catalog_id);
        self.halts.retain(|(id, _), _| id != catalog_id);
        self.progress.retain(|(id, _), _| id != catalog_id);
        let dropped: Vec<u64> = self
            .seqs
            .iter()
            .filter(|((id, _), _)| id == catalog_id)
            .map(|(_, seq)| *seq)
            .collect();
        for seq in dropped {
            self.outcomes.insert(seq, DownloadOutcome::Stopped);
        }
        while self.outcomes.len() > 64 {
            self.outcomes.pop_first();
        }
        self.seqs.retain(|(id, _), _| id != catalog_id);
        self.jobs.retain(|(id, _), _| id != catalog_id);
        self.search_links.remove(catalog_id);
        self.searching.retain(|(id, _)| id != catalog_id);
        self.changed += 1;
    }

    /// Where `url`'s cover waits, keyed by address and last-change text.
    pub fn cover_path(&self, url: &str, updated: &str) -> PathBuf {
        cover_file(self.dir.as_deref(), url, updated)
    }

    /// Queues the covers one feed advertises, once each, skipping the
    /// ready, the going, the failed, and inline `data:` art.
    pub fn queue_covers(&mut self, catalog: &Catalog, feed: &Feed) {
        let mut seen: HashSet<String> = HashSet::new();
        let mut wanted: Vec<(String, String)> = Vec::new();
        let mut take = |url: &str, updated: &str| {
            if !url.is_empty() && !url.starts_with("data:") {
                wanted.push((url.to_owned(), updated.to_owned()));
            }
        };
        for nav in feed
            .navigation
            .iter()
            .chain(feed.groups.iter().flat_map(|group| group.navigation.iter()))
        {
            if let Some(cover) = &nav.cover {
                take(cover, "");
            }
        }
        for pub_ in feed.publications.iter().chain(
            feed.groups
                .iter()
                .flat_map(|group| group.publications.iter()),
        ) {
            if let Some(cover) = &pub_.cover {
                take(cover, &pub_.updated);
            }
        }
        for (url, updated) in &wanted {
            let key = cover_key(url, updated);
            if !seen.insert(key.clone())
                || self.cover_failed.contains(&key)
                || self.cover_active.contains(&key)
                || self.cover_queue.iter().any(|job| job.key == key)
            {
                continue;
            }
            let dest = self.cover_path(url, updated);
            if dest.exists() {
                continue;
            }
            self.cover_queue.push_back(CoverJob {
                catalog: catalog.clone(),
                key,
                url: url.to_owned(),
                dest,
            });
        }
    }

    /// Takes cover fetches into free slots.
    pub fn take_covers(&mut self) -> Vec<CoverJob> {
        let mut out = Vec::new();
        while self.cover_in_flight < MAX_COVER_FLIGHT
            && let Some(job) = self.cover_queue.pop_front()
        {
            self.cover_active.insert(job.key.clone());
            self.cover_in_flight += 1;
            out.push(job);
        }
        out
    }

    /// Ends one cover fetch; failures rest until the session does.
    pub fn cover_done(&mut self, key: &str, ok: bool) {
        self.cover_active.remove(key);
        self.cover_in_flight = self.cover_in_flight.saturating_sub(1);
        if !ok {
            self.cover_failed.insert(key.to_owned());
        }
    }

    /// Whether this cover's fetch already failed here.
    pub fn cover_failed(&self, url: &str, updated: &str) -> bool {
        self.cover_failed.contains(&cover_key(url, updated))
    }

    /// Tests and shots: keeps cover bytes where a fetch would put them.
    pub fn seed_cover(&self, url: &str, updated: &str, bytes: &[u8]) -> Option<PathBuf> {
        let path = self.cover_path(url, updated);
        let dir = path.parent()?;
        std::fs::create_dir_all(dir).ok()?;
        std::fs::write(&path, bytes).ok()?;
        Some(path)
    }

    /// Saves when enough changed, or enough time passed; true when saved.
    pub fn flush_due(&mut self, now_ms: u64) -> bool {
        if self.changed < FLUSH_CHANGES && now_ms < self.flushed_ms.saturating_add(FLUSH_MS) {
            return false;
        }
        self.write_records(now_ms)
    }

    /// Saves now, whatever the cadence; true when saved.
    pub fn flush_now(&mut self, now_ms: u64) -> bool {
        self.write_records(now_ms)
    }

    /// Writes the sync records when anything waits; true when saved.
    fn write_records(&mut self, now_ms: u64) -> bool {
        if self.changed == 0 {
            return false;
        }
        let (Some(dir), Ok(text)) = (&self.dir, serde_json::to_string(&self.records)) else {
            return false;
        };
        if disk::write_atomic(&dir.join(FILE), text.as_bytes()).is_err() {
            return false;
        }
        self.changed = 0;
        self.flushed_ms = now_ms;
        true
    }
}

/// The cache key naming one cover's file.
fn cover_key(url: &str, updated: &str) -> String {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    url.hash(&mut hasher);
    updated.hash(&mut hasher);
    format!("{:016x}", hasher.finish())
}

/// Where cover files wait: under the state dir, else the temp dir.
fn cover_file(dir: Option<&Path>, url: &str, updated: &str) -> PathBuf {
    let base = match dir {
        Some(dir) => dir.join("opds-covers"),
        None => {
            #[cfg(target_arch = "wasm32")]
            {
                PathBuf::from("opds-covers")
            }
            #[cfg(not(target_arch = "wasm32"))]
            {
                std::env::temp_dir().join("mareader-opds-covers")
            }
        }
    };
    let path = url.split(['?', '#']).next().unwrap_or_default();
    let ext = path
        .rsplit('.')
        .next()
        .filter(|ext| {
            ["jpg", "jpeg", "png", "webp", "gif"].contains(&ext.to_ascii_lowercase().as_str())
        })
        .unwrap_or("jpg")
        .to_ascii_lowercase();
    base.join(format!("{}.{}", cover_key(url, updated), ext))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cover_files_key_by_address_and_change() {
        let a = cover_file(None, "https://lib.example/covers/1.jpg", "v1");
        let b = cover_file(None, "https://lib.example/covers/1.jpg", "v1");
        let c = cover_file(None, "https://lib.example/covers/1.jpg", "v2");
        assert_eq!(a, b);
        assert_ne!(a, c);
        assert!(a.to_string_lossy().ends_with(".jpg"), "{a:?}");
        let png = cover_file(None, "https://lib.example/c/1.PNG?size=2\u{1}", "");
        assert!(png.to_string_lossy().ends_with(".png"), "{png:?}");
    }

    #[test]
    fn a_catalog_remembers_its_search_link() {
        use super::super::{Feed, Link};

        let feed = Feed {
            links: vec![Link {
                href: "https://lib.example/search{?query}".to_owned(),
                rels: vec!["search".to_owned()],
                templated: true,
                ..Link::default()
            }],
            ..Feed::default()
        };
        let mut state = OpdsState::default();
        state.remember_search("c1", &feed);
        assert_eq!(
            state.search_link("c1").map(|link| link.href.as_str()),
            Some("https://lib.example/search{?query}")
        );
        assert!(state.search_link("c2").is_none());
        state.forget("c1");
        assert!(
            state.search_link("c1").is_none(),
            "forgetting drops the link"
        );
    }

    #[test]
    fn one_deep_search_per_catalog_and_query_runs() {
        let mut state = OpdsState::default();
        assert!(state.begin_search("c1", "dune"));
        assert!(!state.begin_search("c1", "dune"), "already walking");
        assert!(state.begin_search("c1", "hobbit"), "another query may walk");
        state.end_search("c1", "dune");
        assert!(state.begin_search("c1", "dune"), "free once done");
    }

    #[test]
    fn covers_queue_once_and_rest_after_failure() {
        use super::super::{Feed, NavItem, Publication};
        let catalog = Catalog {
            id: "c1".to_owned(),
            ..Catalog::default()
        };
        let feed = Feed {
            publications: vec![Publication {
                title: "Book".to_owned(),
                updated: "v1".to_owned(),
                cover: Some("https://lib.example/covers/1.jpg".to_owned()),
                ..Publication::default()
            }],
            navigation: vec![NavItem {
                title: "Shelf".to_owned(),
                cover: Some("data:image/png;base64,AAAA".to_owned()),
                ..NavItem::default()
            }],
            ..Feed::default()
        };
        let mut state = OpdsState::default();
        state.queue_covers(&catalog, &feed);
        state.queue_covers(&catalog, &feed);
        let jobs = state.take_covers();
        assert_eq!(jobs.len(), 1);
        state.queue_covers(&catalog, &feed);
        assert!(state.take_covers().is_empty());
        state.cover_done(&jobs[0].key, false);
        assert!(state.cover_failed("https://lib.example/covers/1.jpg", "v1"));
        state.queue_covers(&catalog, &feed);
        assert!(state.take_covers().is_empty());
    }

    fn hit(key: &str, updated: &str) -> SyncHit {
        SyncHit {
            key: key.to_owned(),
            title: "Book".to_owned(),
            updated: updated.to_owned(),
            url: format!("https://lib.example/get/{key}"),
            kind: "application/epub+zip".to_owned(),
            meta: Default::default(),
        }
    }

    #[test]
    fn checks_run_once_then_wait_the_gap() {
        let mut state = OpdsState::default();
        assert!(state.due("c1", 1_000));
        assert!(state.begin_check("c1"));
        assert!(!state.begin_check("c1"));
        assert!(!state.due("c1", 9_999_999));
        state.finish_check("c1", 1_000, None);
        assert!(!state.due("c1", 1_000 + CHECK_GAP_MS - 1));
        assert!(state.due("c1", 1_000 + CHECK_GAP_MS));
        state.finish_check("c1", 9_999_999, Some("timed out"));
        assert_eq!(
            state.record("c1").map(|r| r.last_error.as_str()),
            Some("timed out")
        );
    }

    #[test]
    fn placed_books_are_remembered() {
        let mut state = OpdsState::default();
        assert_eq!(state.placed_book("c1", "k1"), None);
        state.place("c1", "k1", BookId(7));
        assert_eq!(state.placed_book("c1", "k1"), Some(BookId(7)));
        assert_eq!(state.placed_book("c1", "other"), None);
        assert_eq!(state.placed_book("other", "k1"), None);
    }

    #[test]
    fn taken_entries_rest_until_the_book_changes() {
        let mut state = OpdsState::default();
        assert!(state.wanted("c1", &hit("k1", "v1"), 0));
        state.mark_known("c1", "k1", "v1");
        assert!(state.taken("c1", "k1", "v1"));
        assert!(state.taken("c1", "k1", ""));
        assert!(!state.taken("c1", "k1", "v2"));
        assert!(!state.taken("c1", "other", "v1"));
        assert!(!state.wanted("c1", &hit("k1", "v1"), 9_999_999));
        assert!(!state.wanted("c1", &hit("k1", ""), 9_999_999));
        assert!(state.wanted("c1", &hit("k1", "v2"), 9_999_999));
        assert!(!state.wanted("c1", &hit("", "v1"), 0));
    }

    #[test]
    fn failures_retry_with_growing_waits_then_rest() {
        let mut state = OpdsState::default();
        state.mark_failed("c1", "k1", "v1", 10_000);
        assert!(!state.wanted("c1", &hit("k1", "v1"), 10_000));
        assert!(state.wanted("c1", &hit("k1", "v1"), 10_000 + RETRY_MS));
        state.mark_failed("c1", "k1", "v1", 10_000 + RETRY_MS);
        assert!(!state.wanted("c1", &hit("k1", "v1"), 10_000 + RETRY_MS + RETRY_MS));
        assert!(state.wanted("c1", &hit("k1", "v1"), 10_000 + 3 * RETRY_MS));
        state.mark_failed("c1", "k1", "v1", 10_000 + 3 * RETRY_MS);
        assert!(!state.wanted("c1", &hit("k1", "v1"), 99_000_000));
        assert!(state.wanted("c1", &hit("k1", "v2"), 99_000_000));
        state.mark_known("c1", "k1", "v1");
        assert!(!state.wanted("c1", &hit("k1", "v1"), 99_000_000));
    }

    #[test]
    fn download_percent_counts_to_ninety_then_holds() {
        let mut state = OpdsState::default();
        assert_eq!(
            state.download_percent("c1", "a"),
            None,
            "not taking, no percent"
        );
        state.seed_taking("c1", "a");
        assert_eq!(
            state.download_percent("c1", "a"),
            None,
            "streaming, size unknown"
        );
        state.note_progress("c1", "a", 50, Some(100));
        assert_eq!(
            state.download_percent("c1", "a"),
            Some(45),
            "bytes count toward ninety, saving keeps the last tenth"
        );
        state.note_progress("c1", "a", 100, Some(100));
        assert_eq!(
            state.download_percent("c1", "a"),
            Some(90),
            "bytes in at ninety, not a hundred"
        );
        state.release_slot("c1", "a");
        assert_eq!(
            state.download_percent("c1", "a"),
            Some(90),
            "saving holds at ninety"
        );
        state.finish_download("c1", "a");
        assert_eq!(
            state.download_percent("c1", "a"),
            None,
            "landed: no percent"
        );
    }

    #[test]
    fn cancelling_drops_queued_and_halts_streaming() {
        let mut state = OpdsState::default();
        let pending = |key: &str| Pending {
            catalog: Catalog {
                id: "c1".to_owned(),
                ..Catalog::default()
            },
            key: key.to_owned(),
            title: "Book".to_owned(),
            updated: String::new(),
            url: format!("https://lib.example/get/{key}"),
            kind: "application/epub+zip".to_owned(),
            meta: Default::default(),
            manual: false,
        };
        assert!(state.enqueue(pending("static")));
        assert!(
            state.cancel_download("c1", "static"),
            "a queued download cancels"
        );
        assert!(!state.taking("c1", "static"));
        assert!(
            !state.cancel_download("c1", "static"),
            "twice is nothing left to cancel"
        );
        assert!(state.begin_manual(&pending("live")));
        let halt = state.arm_halt("c1", "live");
        assert!(
            state.cancel_download("c1", "live"),
            "a streaming download cancels"
        );
        assert_eq!(halt.load(Ordering::Relaxed), HALT_CANCEL);
        assert!(state.taking("c1", "live"), "until its stop lands");
        state.finish_download("c1", "live");
        assert!(!state.cancel_download("c1", "live"));
    }

    #[test]
    fn cancelling_all_spares_what_is_landing() {
        let mut state = OpdsState::default();
        state.seed_taking("c1", "a");
        let halt_a = state.arm_halt("c1", "a");
        state.seed_taking("c1", "b");
        state.release_slot("c1", "b");
        assert!(state.any_downloading());
        assert_eq!(
            state.cancel_all_downloads(),
            1,
            "only the streaming one stops"
        );
        assert_eq!(halt_a.load(Ordering::Relaxed), HALT_CANCEL);
        assert_eq!(
            state.download_percent("c1", "b"),
            Some(90),
            "landing keeps its ninety"
        );
        assert!(
            !state.cancel_download("c1", "b"),
            "bytes in: landing cannot be cancelled"
        );
        state.finish_download("c1", "a");
        assert!(!state.any_downloading());
    }

    #[test]
    fn downloads_take_slots_once_each() {
        let mut state = OpdsState::default();
        let pending = |key: &str| Pending {
            catalog: Catalog {
                id: "c1".to_owned(),
                ..Catalog::default()
            },
            key: key.to_owned(),
            title: "Book".to_owned(),
            updated: String::new(),
            url: format!("https://lib.example/get/{key}"),
            kind: "application/epub+zip".to_owned(),
            meta: Default::default(),
            manual: false,
        };
        for key in ["a", "b", "c", "d"] {
            assert!(state.enqueue(pending(key)));
        }
        assert!(!state.enqueue(pending("a")));
        assert!(state.taking("c1", "a"));
        assert!(state.take_next().is_some());
        assert!(state.take_next().is_some());
        assert!(state.take_next().is_some());
        assert!(state.take_next().is_none());
        state.release_slot("c1", "a");
        assert!(state.taking("c1", "a"), "landing keeps the entry taken");
        assert!(!state.enqueue(pending("a")));
        state.finish_download("c1", "a");
        assert!(!state.taking("c1", "a"));
        assert_eq!(state.take_next().map(|p| p.key).as_deref(), Some("d"));
        assert!(state.busy());
        state.forget("c1");
        assert!(state.wanted("c1", &hit("a", ""), 0));
    }

    #[test]
    fn a_going_download_refuses_a_second_start() {
        let mut state = OpdsState::default();
        let pending = Pending {
            catalog: Catalog {
                id: "c1".to_owned(),
                ..Catalog::default()
            },
            key: "a".to_owned(),
            title: "Book".to_owned(),
            updated: String::new(),
            url: "https://lib.example/get/a".to_owned(),
            kind: "application/epub+zip".to_owned(),
            meta: Default::default(),
            manual: true,
        };
        assert!(state.begin_manual(&pending));
        assert!(!state.begin_manual(&pending));
        state.release_slot("c1", "a");
        assert!(state.taking("c1", "a"), "still taken while landing");
        assert!(state.landing("c1", "a"), "bytes in, landing next");
        assert!(!state.begin_manual(&pending));
        state.finish_download("c1", "a");
        assert!(!state.taking("c1", "a"));
        assert!(!state.landing("c1", "a"));
        assert!(state.begin_manual(&pending));
    }

    #[test]
    fn memory_survives_a_round_trip_and_stays_bounded() {
        let dir = tempfile::tempdir().expect("tempdir");
        let mut state = OpdsState::load(dir.path());
        state.mark_known("c1", "k1", "v1");
        for n in 0..MAX_KNOWN + 5 {
            state.mark_known("c1", &format!("bulk-{n}"), "v1");
        }
        let record = state.record("c1").expect("record");
        assert_eq!(record.known.len(), MAX_KNOWN);
        assert!(state.flush_due(1_000_000));
        let loaded = OpdsState::load(dir.path());
        assert_eq!(loaded.record("c1"), state.record("c1"));
        assert_eq!(
            loaded
                .record("c1")
                .and_then(|r| r.known.get("k1"))
                .map(String::as_str),
            Some("v1")
        );
    }

    #[test]
    fn placed_books_survive_an_immediate_exit() {
        let dir = tempfile::tempdir().expect("tempdir");
        let mut state = OpdsState::load(dir.path());
        state.mark_known("c1", "k1", "v1");
        assert!(state.flush_due(1_000_000));
        state.place("c1", "k2", BookId(7));
        assert!(state.flush_now(1_001_000));
        let loaded = OpdsState::load(dir.path());
        assert_eq!(loaded.placed_book("c1", "k2"), Some(BookId(7)));
    }
}
