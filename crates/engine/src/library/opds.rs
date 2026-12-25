//! Online discovery: catalog checks, downloads, and landing their books.

use std::collections::HashMap;
use std::path::PathBuf;

use mareader_library::screen::Why;
use mareader_library::{CatalogMetadata, Copied, Entry, series_index_text};
use mareader_settings::Catalog;

use super::{
    CopyIn, Files, Job, Measured, OpdsCoverDone, OpdsCoverJob, OpdsDeepSearchDone,
    OpdsDeepSearchJob, OpdsDownloadDone, OpdsDownloadJob, OpdsDownloadProgress, OpdsFeedDone,
    OpdsFeedJob, OpdsLot, OpdsSyncDone, OpdsSyncJob, Out, Pending, State, wall_ms,
};
use crate::opds::state::Pending as Download;
use crate::toast::Toast;

/// The title a landed book carries: the feed's when it names one.
fn landed_title(held: &str, meta: &crate::opds::PublicationMeta) -> String {
    let fed = meta.title.trim();
    if fed.is_empty() {
        held.to_owned()
    } else {
        fed.to_owned()
    }
}

/// The feed's record over a book's held one: named fields win, blanks keep.
fn feed_meta(held: &CatalogMetadata, meta: &crate::opds::PublicationMeta) -> CatalogMetadata {
    let mut next = held.clone();
    let named = |have: &Option<String>, give: &str| {
        !give.trim().is_empty() && have.as_deref() != Some(give.trim())
    };
    if named(&next.subtitle, &meta.subtitle) {
        next.subtitle = Some(meta.subtitle.trim().to_owned());
    }
    if named(&next.language, &meta.language) {
        next.language = Some(meta.language.trim().to_owned());
    }
    if named(&next.publisher, &meta.publisher) {
        next.publisher = Some(meta.publisher.trim().to_owned());
    }
    if named(&next.published, &meta.published) {
        next.published = Some(meta.published.trim().to_owned());
    }
    if named(&next.identifier, &meta.identifier) {
        next.identifier = Some(meta.identifier.trim().to_owned());
    }
    if named(&next.description, &meta.summary) {
        next.description = Some(meta.summary.trim().to_owned());
    }
    if !meta.subjects.is_empty() && next.subjects != meta.subjects {
        next.subjects = meta.subjects.clone();
    }
    if named(&next.series, &meta.series_name) {
        next.series = Some(meta.series_name.trim().to_owned());
        next.series_index = None;
        next.series_total = None;
    }
    if next.series_index.is_none() {
        let position = meta.series_position.trim();
        if !position.is_empty() {
            next.series_index = series_index_text(position);
        }
    }
    if !meta.cover.trim().is_empty() && next.cover_image_url.is_none() {
        next.cover_image_url = Some(meta.cover.trim().to_owned());
    }
    next
}

/// The entry identity a landed book keeps, so it can be found again.
fn stamped_entry(
    held: &CatalogMetadata,
    catalog_id: &str,
    key: &str,
    identifier: &str,
) -> CatalogMetadata {
    let mut next = held.clone();
    if !key.trim().is_empty() {
        next.catalog_entry = Some(format!("{catalog_id}\n{key}"));
    }
    if next.identifier.is_none() && !identifier.trim().is_empty() {
        next.identifier = Some(identifier.trim().to_owned());
    }
    next
}

impl State {
    /// Starts checks for due catalogs, then fills download slots.
    pub fn opds_checks(&mut self, catalogs: &[Catalog], now_ms: u64) {
        for catalog in catalogs {
            if !catalog.auto_download || !self.opds.due(&catalog.id, now_ms) {
                continue;
            }
            if self.opds.begin_check(&catalog.id) {
                self.send_check(catalog);
            }
        }
        self.opds_pump();
    }

    /// Starts one catalog's check now, whatever the schedule says.
    pub fn opds_check_now(&mut self, catalog: &Catalog) {
        if self.opds.begin_check(&catalog.id) {
            self.send_check(catalog);
        }
    }

    /// Starts one reader-asked download; false when it is already going.
    pub fn opds_take(&mut self, pending: Download) -> bool {
        if self.opds.taking(&pending.catalog.id, &pending.key) {
            return false;
        }
        if self.opds.has_slot() {
            if !self.opds.begin_manual(&pending) {
                return false;
            }
            self.send_download(&pending);
        } else if !self.opds.enqueue(pending) {
            return false;
        }
        true
    }

    /// Drops one catalog's sync memory and queued downloads.
    pub fn opds_forget(&mut self, catalog_id: &str) {
        self.opds.forget(catalog_id);
    }

    /// Takes a finished check: remembers finds and starts their downloads.
    pub fn opds_sync_done(&mut self, done: OpdsSyncDone, out: &mut Vec<Out>) {
        let now_ms = wall_ms();
        match done.hits {
            Ok(hits) => {
                self.opds.finish_check(&done.catalog.id, now_ms, None);
                let mut taken = 0usize;
                for hit in &hits {
                    if !self.opds.wanted(&done.catalog.id, hit, now_ms) {
                        continue;
                    }
                    let pending = Download {
                        catalog: done.catalog.clone(),
                        key: hit.key.clone(),
                        title: hit.title.clone(),
                        updated: hit.updated.clone(),
                        url: hit.url.clone(),
                        kind: hit.kind.clone(),
                        meta: hit.meta.clone(),
                        manual: false,
                    };
                    if self.opds.enqueue(pending) {
                        taken += 1;
                    }
                }
                if taken > 0 {
                    let name = &done.catalog.name;
                    let note = match taken {
                        1 => format!("Downloading 1 new book from “{name}”."),
                        n => format!("Downloading {n} new books from “{name}”."),
                    };
                    out.push(Out::Toast(Toast::info(note)));
                }
            }
            Err(why) => {
                self.opds.finish_check(&done.catalog.id, now_ms, Some(&why));
            }
        }
        self.opds_pump();
    }

    /// Takes one finished download: measures its file for landing.
    pub fn opds_downloaded(&mut self, done: OpdsDownloadDone, out: &mut Vec<Out>) {
        // Bytes in frees the slot; the entry stays taken until landing settles.
        self.opds.release_slot(&done.catalog.id, &done.key);
        match done.file {
            Ok(temp) => {
                // Match the measure's canonical paths (symlinked temp dirs).
                let temp = std::fs::canonicalize(&temp).unwrap_or(temp);
                let lot = OpdsLot {
                    catalog: done.catalog.name.clone(),
                    catalog_id: done.catalog.id.clone(),
                    key: done.key.clone(),
                    updated: done.updated.clone(),
                    title: done.title.clone(),
                    manual: done.manual,
                    source: done.catalog.clone(),
                    meta: done.meta.clone(),
                    temp: temp.clone(),
                    found: None,
                };
                let tag = self.tag(Pending::OpdsFiles(Box::new(lot)));
                self.io.send(Job::Files(Box::new(Files {
                    tag,
                    run: None,
                    paths: vec![temp],
                })));
            }
            Err(why) => {
                let outcome = match done.cancelled {
                    true => crate::opds::state::DownloadOutcome::Stopped,
                    false => crate::opds::state::DownloadOutcome::Failed,
                };
                self.opds
                    .finish_download_outcome(&done.catalog.id, &done.key, outcome);
                // A reader-cancelled crawl is no failure: no retry, no message.
                if !done.cancelled {
                    self.opds
                        .mark_failed(&done.catalog.id, &done.key, &done.updated, wall_ms());
                    if done.manual {
                        let note = format!("Couldn't download “{}”: {why}", done.title);
                        out.push(Out::Toast(Toast::error(note)));
                    }
                }
            }
        }
        self.opds_pump();
    }

    /// Screens a downloaded file, then copies it into the store.
    pub fn opds_measured(&mut self, mut lot: OpdsLot, done: Measured, out: &mut Vec<Out>) {
        let Some(found) = done.found.into_iter().next() else {
            let why = done
                .failed
                .first()
                .map(|(_, why)| why.clone())
                .or_else(|| done.skipped.first().map(|_| String::new()));
            self.opds_failed(&lot, out, why.as_deref());
            return;
        };
        let screened = self.model.screen_files(vec![found.clone()], None);
        if screened.clean.is_empty() {
            if screened.asks.is_empty() {
                self.opds_failed(&lot, out, None);
            } else {
                // Already held: a silent success, placed to be shown again.
                for ask in &screened.asks {
                    let proven = matches!(ask.why, Why::AlreadyHave | Why::Covered(_));
                    if proven && let Entry::Book(book) = ask.existing {
                        self.opds.place(&lot.catalog_id, &lot.key, book);
                        self.opds_stamp_entry(book, &lot);
                        break;
                    }
                }
                self.opds
                    .mark_known(&lot.catalog_id, &lot.key, &lot.updated);
                self.opds_tidy(&lot);
                self.opds.finish_download_outcome(
                    &lot.catalog_id,
                    &lot.key,
                    crate::opds::state::DownloadOutcome::Landed,
                );
            }
            return;
        }
        lot.found = Some(found.clone());
        match self.store() {
            Some(store) => {
                let tag = self.tag(Pending::OpdsLoose(Box::new(lot)));
                self.io.send(Job::Copy(Box::new(CopyIn {
                    tag,
                    run: None,
                    store,
                    files: screened.clean,
                })));
            }
            None => {
                let copies = HashMap::from([(
                    found.path.clone(),
                    Copied {
                        path: found.path.clone(),
                        measure: found.measure,
                    },
                )]);
                self.opds_loose(lot, &copies, out);
            }
        }
    }

    /// Lands a copied download and remembers it taken.
    pub fn opds_loose(
        &mut self,
        lot: OpdsLot,
        copies: &HashMap<PathBuf, Copied>,
        out: &mut Vec<Out>,
    ) {
        let copy = lot.found.as_ref().and_then(|found| {
            copies
                .get(&found.path)
                .or_else(|| copies.get(&lot.temp))
                .cloned()
        });
        let (Some(found), Some(copy)) = (&lot.found, copy) else {
            self.opds_failed(&lot, out, None);
            return;
        };
        let landed = self
            .model
            .land_copies(&[(found.clone(), copy.clone())], None, wall_ms());
        self.opds_tidy(&lot);
        if landed.is_empty() {
            self.opds_failed(&lot, out, None);
            return;
        }
        for id in &landed {
            self.opds_apply_meta(*id, &lot);
        }
        if let Some(first) = landed.first() {
            self.opds.place(&lot.catalog_id, &lot.key, *first);
        }
        self.opds
            .mark_known(&lot.catalog_id, &lot.key, &lot.updated);
        self.opds.finish_download_outcome(
            &lot.catalog_id,
            &lot.key,
            crate::opds::state::DownloadOutcome::Landed,
        );
        if !lot.manual {
            return;
        }
        let note = format!("Downloaded “{}” from “{}”.", lot.title, lot.catalog);
        out.push(Out::Toast(Toast::info(note)));
    }

    /// Stamps a held copy with its entry identity, keeping its own words.
    fn opds_stamp_entry(&mut self, id: mareader_library::BookId, lot: &OpdsLot) {
        let Some(book) = self.model.book(id).cloned() else {
            return;
        };
        let held = book.catalog_metadata();
        let next = stamped_entry(&held, &lot.catalog_id, &lot.key, &lot.meta.identifier);
        if next != held {
            let title = book.title.value.clone();
            let author = book.author.value.clone();
            self.model
                .set_catalog_metadata(id, &title, author, next, wall_ms());
        }
    }

    /// Carries the feed's record into a landed book: the feed wins per field.
    fn opds_apply_meta(&mut self, id: mareader_library::BookId, lot: &OpdsLot) {
        let meta = &lot.meta;
        let Some(book) = self.model.book(id).cloned() else {
            return;
        };
        let held_title = book.title.value.clone();
        let held_author = book.author.value.clone();
        let held = book.catalog_metadata();
        let next = stamped_entry(
            &feed_meta(&held, meta),
            &lot.catalog_id,
            &lot.key,
            &meta.identifier,
        );
        let names: Vec<&str> = meta
            .authors
            .iter()
            .map(|name| name.trim())
            .filter(|name| !name.is_empty())
            .collect();
        let author = if names.is_empty() {
            held_author.clone()
        } else {
            Some(names.join(", "))
        };
        let title = landed_title(&held_title, meta);
        if next != held || author != held_author || title != held_title {
            self.model
                .set_catalog_metadata(id, &title, author, next, wall_ms());
        }
        self.opds_book_cover(id, lot);
    }

    /// Fetches the feed's cover into the kept slot beside the cover cache.
    fn opds_book_cover(&mut self, id: mareader_library::BookId, lot: &OpdsLot) {
        let url = lot.meta.cover.trim();
        if !(url.starts_with("http://") || url.starts_with("https://")) {
            return;
        }
        let Some(cache) = self.cache.clone() else {
            return;
        };
        let Some(stem) = self.model.book(id).map(|book| book.content.cover_stem()) else {
            return;
        };
        let dest = cache.join(format!("{stem}.jpg"));
        if dest.exists() {
            return;
        }
        self.io.send(Job::OpdsCover(Box::new(OpdsCoverJob {
            catalog: lot.source.clone(),
            key: format!("book-cover:{stem}"),
            url: url.to_owned(),
            dest,
        })));
    }

    /// Fetches one feed into the cache; false when that fetch goes.
    pub fn opds_fetch(&mut self, catalog: &Catalog, url: &str) -> bool {
        let key = crate::opds::fetch::feed_key(catalog, url);
        if !self.opds.begin_fetch(&key) {
            return false;
        }
        self.io.send(Job::OpdsFeed(Box::new(OpdsFeedJob {
            catalog: catalog.clone(),
            url: url.to_owned(),
        })));
        true
    }

    /// Caches one finished feed fetch, then queues the covers it shows.
    pub fn opds_feed_done(&mut self, done: OpdsFeedDone) {
        self.opds.finish_fetch(&done.key, done.result);
        if let Some(feed) = self.opds.feed(&done.key).cloned() {
            self.opds.remember_search(&done.catalog.id, &feed);
            self.opds.queue_covers(&done.catalog, &feed);
        }
        self.opds_cover_pump();
    }

    /// Starts a whole-catalog search in the worker; false when one
    /// like it already walks.
    pub fn opds_deep_search(&mut self, catalog: &Catalog, query: &str) -> bool {
        if !self.opds.begin_search(&catalog.id, query) {
            return false;
        }
        self.io
            .send(Job::OpdsDeepSearch(Box::new(OpdsDeepSearchJob {
                catalog: catalog.clone(),
                query: query.to_owned(),
            })));
        true
    }

    /// Takes a finished whole-catalog search: caches its results as a
    /// shelf and opens it. An empty match caches as an empty shelf, so
    /// the page the search opened settles on its answer.
    pub fn opds_search_done(&mut self, done: OpdsDeepSearchDone, out: &mut Vec<Out>) {
        self.opds.end_search(&done.catalog.id, &done.query);
        let url = crate::opds::deep_search_url(&done.query);
        let key = crate::opds::fetch::feed_key(&done.catalog, &url);
        self.opds.queue_covers(&done.catalog, &done.feed);
        self.opds.finish_fetch(&key, Ok(done.feed));
        self.opds_cover_pump();
        out.push(Out::Command(crate::command::Command::Opds(
            crate::opds::Action::OpenUrl { url },
        )));
    }

    /// Takes one finished cover fetch, then fills the free slots.
    pub fn opds_cover_done(&mut self, done: OpdsCoverDone) {
        if done.key.starts_with("book-cover:") {
            return;
        }
        self.opds.cover_done(&done.key, done.ok);
        self.opds_cover_pump();
    }

    /// Sends queued cover fetches into free slots.
    fn opds_cover_pump(&mut self) {
        for job in self.opds.take_covers() {
            self.io.send(Job::OpdsCover(Box::new(OpdsCoverJob {
                catalog: job.catalog,
                key: job.key,
                url: job.url,
                dest: job.dest,
            })));
        }
    }

    /// Sends one catalog check to the worker.
    fn send_check(&mut self, catalog: &Catalog) {
        self.io.send(Job::OpdsSync(Box::new(OpdsSyncJob {
            catalog: catalog.clone(),
        })));
    }

    /// Sends one queued or asked download to the worker.
    fn send_download(&mut self, pending: &Download) {
        let halt = self.opds.arm_halt(&pending.catalog.id, &pending.key);
        self.io.send(Job::OpdsDownload(Box::new(OpdsDownloadJob {
            catalog: pending.catalog.clone(),
            key: pending.key.clone(),
            title: pending.title.clone(),
            updated: pending.updated.clone(),
            url: pending.url.clone(),
            kind: pending.kind.clone(),
            meta: pending.meta.clone(),
            manual: pending.manual,
            halt,
        })));
    }

    /// Cancels one download asked to stop, streaming or queued.
    pub fn opds_cancel(&mut self, catalog_id: &str, key: &str) {
        self.opds.cancel_download(catalog_id, key);
        self.opds_pump();
    }

    /// Cancels every download still going; landings are spared.
    pub fn opds_cancel_all(&mut self) {
        self.opds.cancel_all_downloads();
        self.opds_pump();
    }

    /// Takes one download's streaming progress.
    pub fn opds_progress(&mut self, progress: OpdsDownloadProgress) {
        self.opds.note_progress(
            &progress.catalog_id,
            &progress.key,
            progress.got,
            progress.total,
        );
    }

    /// Fills free download slots from the queue.
    fn opds_pump(&mut self) {
        while let Some(pending) = self.opds.take_next() {
            self.send_download(&pending);
        }
    }

    /// A download that could not land: remembers it, tidies, maybe says.
    fn opds_failed(&mut self, lot: &OpdsLot, out: &mut Vec<Out>, why: Option<&str>) {
        self.opds.finish_download_outcome(
            &lot.catalog_id,
            &lot.key,
            crate::opds::state::DownloadOutcome::Failed,
        );
        self.opds
            .mark_failed(&lot.catalog_id, &lot.key, &lot.updated, wall_ms());
        self.opds_tidy(lot);
        if lot.manual {
            let note = match why {
                Some(why) if !why.is_empty() => {
                    format!("Couldn't read “{}”: {why}.", lot.title)
                }
                _ => format!("“{}” isn't a book Mareader reads.", lot.title),
            };
            out.push(Out::Toast(Toast::error(note)));
        }
    }

    /// Deletes a waiting download file.
    fn opds_tidy(&self, lot: &OpdsLot) {
        let _ = std::fs::remove_file(&lot.temp);
    }
}

#[cfg(test)]
mod tests {
    use super::{feed_meta, stamped_entry};
    use mareader_library::CatalogMetadata;

    #[test]
    fn feed_fields_win_and_blanks_never_erase() {
        let held = CatalogMetadata {
            publisher: Some("Old House".to_owned()),
            language: Some("de".to_owned()),
            series: Some("Old Saga".to_owned()),
            series_index: Some("9".to_owned()),
            series_total: Some(12),
            ..Default::default()
        };
        let meta = crate::opds::PublicationMeta {
            publisher: "New House".to_owned(),
            published: "1813-01-28".to_owned(),
            series_name: "New Saga".to_owned(),
            series_position: "2".to_owned(),
            subjects: vec!["Novel".to_owned(), "Classic".to_owned()],
            summary: "A summary.".to_owned(),
            ..Default::default()
        };
        let next = feed_meta(&held, &meta);
        assert_eq!(next.publisher.as_deref(), Some("New House"));
        assert_eq!(next.published.as_deref(), Some("1813-01-28"));
        assert_eq!(next.language.as_deref(), Some("de"));
        assert_eq!(next.description.as_deref(), Some("A summary."));
        assert_eq!(next.subjects, meta.subjects);
        assert_eq!(next.series.as_deref(), Some("New Saga"));
        assert_eq!(next.series_index.as_deref(), Some("2"));
        assert_eq!(next.series_total, None);
    }

    #[test]
    fn the_feed_title_wins_and_a_blank_keeps_the_files() {
        let named = crate::opds::PublicationMeta {
            title: "Everybody’s Illustrated Book of Puzzles".to_owned(),
            ..Default::default()
        };
        assert_eq!(
            super::landed_title("mareader-cd57ef7ea38642a9", &named),
            "Everybody’s Illustrated Book of Puzzles"
        );
        assert_eq!(
            super::landed_title(
                "mareader-cd57ef7ea38642a9",
                &crate::opds::PublicationMeta::default()
            ),
            "mareader-cd57ef7ea38642a9"
        );
    }

    #[test]
    fn a_landed_book_keeps_its_entry_identity() {
        let next = stamped_entry(&CatalogMetadata::default(), "cat", "urn:1", " isbn-1 ");
        assert_eq!(next.catalog_entry.as_deref(), Some("cat\nurn:1"));
        assert_eq!(next.identifier.as_deref(), Some("isbn-1"));
        assert!(!next.is_empty());
        let held = CatalogMetadata {
            identifier: Some("kept".to_owned()),
            ..Default::default()
        };
        let next = stamped_entry(&held, "cat", "", "other");
        assert_eq!(next.identifier.as_deref(), Some("kept"));
        assert_eq!(next.catalog_entry, None);
    }

    #[test]
    fn a_blank_feed_record_changes_nothing() {
        let held = CatalogMetadata {
            publisher: Some("House".to_owned()),
            ..Default::default()
        };
        let next = feed_meta(&held, &crate::opds::PublicationMeta::default());
        assert_eq!(next, held);
    }
}
