//! The worker's news: what a job coming back does to the library.

use mareader_library::Opened;

use super::{News, Out, State, Status, wall_ms};
use crate::command::Command;
use crate::toast::Toast;

impl State {
    /// Fills empty catalog series slots from what the file named.
    fn fill_series(
        &mut self,
        id: mareader_library::BookId,
        series: Option<(String, Option<String>, Option<u32>)>,
    ) {
        let Some((name, index, total)) = series else {
            return;
        };
        let Some(found) = self.model.book(id).cloned() else {
            return;
        };
        let mut meta = found.catalog_metadata();
        if meta.fill_series(&name, index.as_deref(), total) {
            let title = found.title.value.clone();
            let author = found.author.value.clone();
            self.model
                .set_catalog_metadata(id, &title, author, meta, wall_ms());
        }
    }

    /// Takes in finished disk work.
    pub fn receive(&mut self, now: f64, out: &mut Vec<Out>) {
        for news in self.io.poll() {
            match news {
                News::Loaded(loaded) => {
                    // Opens before loading can't have touched the model.
                    let loaded = *loaded;
                    self.model = loaded.library;
                    self.status = match loaded.writable {
                        true => Status::Ready,
                        false => Status::ReadOnly,
                    };
                    let notes = loaded.notes.into_iter().map(Toast::error);
                    out.extend(notes.map(Out::Toast));
                    let held = self.waiting.drain(..);
                    out.extend(held.map(|r| Out::Command(Command::Open(r))));
                    // Gone files and new books, found where they're kept.
                    self.rescan(now);
                }
                News::Measured(probe, measure) => {
                    let series = probe.series.clone();
                    let opened = Opened {
                        path: probe.path,
                        measure,
                        format: probe.format,
                        title: probe.title,
                        author: probe.author,
                    };
                    let id = self.model.record_open_as(opened, wall_ms(), probe.book);
                    self.fill_series(id, series);
                }
                News::Written(changes, error) => {
                    self.selection_written(&changes, error.is_some());
                    if let Some(error) = error {
                        out.push(Out::Toast(Toast::error(error)));
                    }
                }
                News::Walked(done) => self.walked(*done, now, out),
                News::Files(done) => self.measured(*done, now, out),
                News::Copied(done) => self.copied(*done, now, out),
                News::Checked(gone) => self.checked(&gone),
                News::Relinked(relink, measured) => self.relink_measured(relink, measured, out),
                News::Sought {
                    book,
                    folder,
                    found,
                } => self.sought_found(book, &folder, found, out),
                News::Packed(done) => self.packed(&done, out),
                News::Unpacked(done) => self.unpacked(&done, out),
                News::Meta(done) => self.wrote_meta(&done, out),
                News::BookMeta(done) => self.read_meta_edit(&done, out),
                News::CatalogLookup(query, result) => self.catalog_lookup_completed(query, result),
                News::OpdsSync(done) => self.opds_sync_done(*done, out),
                News::OpdsDownloaded(done) => self.opds_downloaded(*done, out),
                News::OpdsDownloadProgress(progress) => self.opds_progress(*progress),
                News::OpdsFeed(done) => self.opds_feed_done(*done),
                News::OpdsDeepSearch(done) => self.opds_search_done(*done, out),
                News::OpdsCover(done) => self.opds_cover_done(*done),
                News::CoverFound { book, path } => self.cover_found(book, path, out),
                News::Converted(done) => self.converted(&done, out),
                News::Beat(beat) => self.runs.beat(beat),
            }
        }
        // A pack's marks wait for their books to land; this is the look.
        self.restore_carried(out);
    }
}
