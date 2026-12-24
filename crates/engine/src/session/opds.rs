//! Online catalogs from the session: edits, checks, and downloads.

use mareader_settings::{Catalog, OpdsSettings, POPULAR};

use super::{Done, Session};
use crate::event::Event;
use crate::history::RouteStop;
use crate::library::wall_ms;
use crate::opds::Action as OpdsAction;
use crate::opds::fetch::feed_key;
use crate::opds::state::Pending;
use crate::opds::{Crumb, Feed, Publication, entry_key, resolve};
use crate::route::Route;
use crate::toast::Toast;

impl Session {
    /// Runs one online-library act.
    pub(crate) fn opds_act(&mut self, action: OpdsAction) -> Done {
        match action {
            OpdsAction::AddCatalog(catalog) => self.opds_add(catalog),
            OpdsAction::EditCatalog(catalog) => self.opds_save(catalog),
            OpdsAction::RemoveCatalog(id) => self.opds_remove(&id),
            OpdsAction::SetAutoDownload { id, on } => self.opds_set_auto(&id, on),
            OpdsAction::AddPopular(id) => self.opds_add_popular(&id),
            OpdsAction::ReorderCatalogs(ids) => self.opds_reorder(&ids),
            OpdsAction::SyncNow(id) => self.opds_sync_now(&id),
            OpdsAction::ShowCatalogs => self.opds_show_catalogs(),
            OpdsAction::Browse(id) => self.opds_browse(&id),
            OpdsAction::OpenUrl { url } => self.opds_open_url(&url),
            OpdsAction::Search(query) => self.opds_search(&query),
            OpdsAction::OpenPublication { key } => self.opds_open_publication(&key),
            OpdsAction::FetchFeed { catalog, url } => {
                self.library.opds_fetch(&catalog, &url);
            }
            OpdsAction::Download {
                catalog,
                key,
                title,
                url,
                kind,
                meta,
                updated,
            } => self.opds_take(&catalog, &key, &title, &url, &kind, &meta, &updated),
            OpdsAction::CancelDownload { id, key } => self.library.opds_cancel(&id, &key),
            OpdsAction::CancelDownloads => self.library.opds_cancel_all(),
        }
        Done::changed()
    }

    /// Starts due catalog checks and saves sync memory when it is due.
    pub(super) fn tick_opds(&mut self, tick: &mut super::tick::Tick) {
        let now_ms = wall_ms();
        let catalogs = self.settings.opds.catalogs.clone();
        self.library.opds_checks(&catalogs, now_ms);
        if self.library.opds.flush_due(now_ms) {
            tick.repaint = true;
        }
    }

    /// Applies one catalogs edit, saving when it changes anything.
    fn opds_settings_edit(&mut self, edit: impl FnOnce(&mut OpdsSettings)) {
        let mut next = self.settings.opds.clone();
        edit(&mut next);
        next.sanitize();
        if next != self.settings.opds {
            self.settings.opds = next;
            self.save.touch();
        }
    }

    /// Says one thing to the reader.
    fn opds_say(&mut self, toast: Toast) {
        self.emit(Event::Toast(toast));
    }

    /// Saves a new catalog.
    fn opds_add(&mut self, catalog: Catalog) {
        self.opds_settings_edit(|settings| settings.catalogs.push(catalog));
    }

    /// Saves changes to the catalog named.
    fn opds_save(&mut self, catalog: Catalog) {
        let id = catalog.id.clone();
        self.opds_settings_edit(|settings| {
            if let Some(slot) = settings.catalogs.iter_mut().find(|saved| saved.id == id) {
                *slot = catalog;
            }
        });
    }

    /// Removes one catalog and its sync memory.
    fn opds_remove(&mut self, id: &str) {
        self.opds_settings_edit(|settings| settings.catalogs.retain(|saved| saved.id != id));
        self.library.opds_forget(id);
    }

    /// Switches one catalog's automatic downloads.
    fn opds_set_auto(&mut self, id: &str, on: bool) {
        self.opds_settings_edit(|settings| {
            if let Some(catalog) = settings.catalogs.iter_mut().find(|saved| saved.id == id) {
                catalog.auto_download = on;
            }
        });
    }

    /// Adds a built-in catalog, unless its address is already saved.
    fn opds_add_popular(&mut self, id: &str) {
        let Some(preset) = POPULAR.iter().find(|preset| preset.id == id) else {
            return;
        };
        let catalog = Catalog {
            name: preset.name.to_owned(),
            url: preset.url.to_owned(),
            description: preset.blurb.to_owned(),
            ..Catalog::default()
        };
        if self
            .settings
            .opds
            .catalogs
            .iter()
            .any(|saved| saved.url_key() == catalog.url_key())
        {
            let note = format!("“{}” is already in your catalogs.", preset.name);
            self.opds_say(Toast::info(note));
            return;
        }
        self.opds_add(catalog);
    }

    /// Puts the catalogs in the dragged-to order.
    fn opds_reorder(&mut self, ids: &[String]) {
        self.opds_settings_edit(|settings| settings.reorder(ids));
    }

    /// Opens the online library sheet.
    fn opds_show_catalogs(&mut self) {
        self.library.sheet = Some(crate::library::Sheet::OnlineLibrary);
    }

    /// Opens one catalog's shelves at its root.
    fn opds_browse(&mut self, id: &str) {
        let Some(catalog) = self.settings.opds.get(id).cloned() else {
            return;
        };
        let next = RouteStop::Opds {
            catalog: id.to_owned(),
            url: String::new(),
            pub_key: String::new(),
        };
        if self.route != Route::Opds || !self.current_stop().same_stop(&next) {
            self.push_stop(next);
        }
        self.opds_at = Some(id.to_owned());
        self.opds_url = None;
        self.opds_pub = None;
        self.show_raw(Route::Opds);
        self.opds_warm(&catalog, &catalog.url);
    }

    /// Opens one feed address inside the catalog being browsed.
    fn opds_open_url(&mut self, raw: &str) {
        let Some(catalog) = self.opds_current_catalog() else {
            return;
        };
        let base = self.opds_feed_url(&catalog);
        let clean = raw.trim().split('#').next().unwrap_or_default().trim();
        if clean.is_empty() {
            return;
        }
        let url = resolve(&base, clean);
        self.opds_go(&catalog, &url);
    }

    /// Searches the whole catalog, opening the answer: the catalog's
    /// search link when it offers one (from this feed, a remembered
    /// one, or the root's), else a shelf walked here from the root,
    /// matching every field a publication carries.
    fn opds_search(&mut self, query: &str) {
        let query = query.trim();
        if query.is_empty() {
            return;
        }
        let Some(catalog) = self.opds_current_catalog() else {
            return;
        };
        let base = self.opds_feed_url(&catalog);
        let key = feed_key(&catalog, &base);
        let root_key = feed_key(&catalog, &catalog.url);
        let link = self
            .library
            .opds
            .feed(&key)
            .and_then(|feed| feed.search_link().cloned())
            .or_else(|| self.library.opds.search_link(&catalog.id).cloned())
            .or_else(|| {
                self.library
                    .opds
                    .feed(&root_key)
                    .and_then(|feed| feed.search_link().cloned())
            });
        if let Some(link) = link
            && let Some(target) = crate::opds::search_url(&link, &base, query)
        {
            self.opds_go(&catalog, &target);
            return;
        }
        let _ = self.library.opds_deep_search(&catalog, query);
        // The searching shelf opens at once, loader first; results land on it.
        let url = crate::opds::deep_search_url(query);
        self.opds_go(&catalog, &url);
    }

    /// Goes to `url` in `catalog`, recording where Back and Forward read.
    fn opds_go(&mut self, catalog: &Catalog, url: &str) {
        let next = RouteStop::Opds {
            catalog: catalog.id.clone(),
            url: url.to_owned(),
            pub_key: String::new(),
        };
        if self.route != Route::Opds || !self.current_stop().same_stop(&next) {
            self.push_stop(next);
        }
        self.opds_at = Some(catalog.id.clone());
        self.opds_url = Some(url.to_owned());
        self.opds_pub = None;
        self.show_raw(Route::Opds);
        self.opds_warm(catalog, url);
    }

    /// Opens one publication's page in the feed already showing.
    fn opds_open_publication(&mut self, key: &str) {
        let Some(catalog) = self.opds_current_catalog() else {
            return;
        };
        let url = self.opds_feed_url(&catalog);
        let fkey = feed_key(&catalog, &url);
        let found = self
            .library
            .opds
            .feed(&fkey)
            .is_some_and(|feed| find_publication(feed, key).is_some());
        if !found {
            return;
        }
        let next = RouteStop::Opds {
            catalog: catalog.id.clone(),
            url: url.clone(),
            pub_key: key.to_owned(),
        };
        if self.route != Route::Opds || !self.current_stop().same_stop(&next) {
            self.push_stop(next);
        }
        self.opds_at = Some(catalog.id.clone());
        self.opds_url = Some(url);
        self.opds_pub = Some(key.to_owned());
        self.show_raw(Route::Opds);
    }

    /// Fetches `url` when it is neither cached nor failed before.
    fn opds_warm(&mut self, catalog: &Catalog, url: &str) {
        if crate::opds::is_deep_search_url(url) {
            return;
        }
        let key = feed_key(catalog, url);
        if self.library.opds.feed(&key).is_none() && self.library.opds.feed_error(&key).is_none() {
            self.library.opds_fetch(catalog, url);
        }
    }

    /// The publication open now, by catalog id and entry key.
    pub fn opds_open(&self) -> Option<(String, String)> {
        match (&self.opds_at, &self.opds_pub) {
            (Some(catalog), Some(entry)) => Some((catalog.clone(), entry.clone())),
            _ => None,
        }
    }

    /// The catalog being browsed, when it is still saved.
    fn opds_current_catalog(&self) -> Option<Catalog> {
        self.opds_at
            .as_deref()
            .and_then(|id| self.settings.opds.get(id).cloned())
    }

    /// The feed open now: its address, or the catalog root.
    fn opds_feed_url(&self, catalog: &Catalog) -> String {
        self.opds_url
            .clone()
            .filter(|url| !url.is_empty())
            .unwrap_or_else(|| catalog.url.clone())
    }

    /// The trail under the title bar: this catalog's stops, oldest first.
    pub fn opds_trail(&self) -> Vec<Crumb> {
        let Some(id) = self.opds_at.clone() else {
            return Vec::new();
        };
        let catalog = self.settings.opds.get(&id).cloned();
        let title_of = |url: &str| -> String {
            let Some(saved) = &catalog else {
                return "Online Library".to_owned();
            };
            let feed_url = if url.is_empty() {
                saved.url.as_str()
            } else {
                url
            };
            let key = feed_key(saved, feed_url);
            if let Some(feed) = self.library.opds.feed(&key)
                && !feed.title.trim().is_empty()
            {
                return feed.title.trim().to_owned();
            }
            if url.is_empty() {
                return saved.name.clone();
            }
            url.rsplit('/')
                .find(|part| !part.trim().is_empty())
                .map(|part| part.split('?').next().unwrap_or_default().to_owned())
                .filter(|part| !part.is_empty())
                .unwrap_or_else(|| saved.name.clone())
        };
        let index = self.history.index();
        let mut trail: Vec<Crumb> = Vec::new();
        for (at, stop) in self.history.entries().iter().enumerate().take(index + 1) {
            let RouteStop::Opds {
                catalog: cat,
                url,
                pub_key,
            } = stop
            else {
                trail.clear();
                continue;
            };
            if *cat != id {
                trail.clear();
                continue;
            }
            if trail.last().is_some_and(|crumb: &Crumb| &crumb.url == url) {
                if !pub_key.is_empty()
                    && let Some(last) = trail.last_mut()
                {
                    last.pub_key = pub_key.clone();
                }
                continue;
            }
            let title = if trail.is_empty() {
                catalog
                    .as_ref()
                    .map(|saved| saved.name.clone())
                    .unwrap_or_else(|| "Online Library".to_owned())
            } else {
                title_of(url)
            };
            let page = catalog
                .as_ref()
                .and_then(|saved| {
                    let feed_url = if url.is_empty() { &saved.url } else { url };
                    self.library.opds.feed(&feed_key(saved, feed_url))
                })
                .map_or(0, |feed| feed.page);
            // Pages of one feed fold into the crumb that opened the run.
            if page > 0
                && let Some(last) = trail.last_mut()
                && last.page > 0
                && last.title == title
            {
                last.url = url.clone();
                last.page = page;
                last.pub_key = pub_key.clone();
                continue;
            }
            trail.push(Crumb {
                title,
                url: url.clone(),
                back: index - at,
                pub_key: pub_key.clone(),
                page,
            });
        }
        if trail.is_empty()
            && let Some(catalog) = &catalog
        {
            trail.push(Crumb {
                title: title_of(&catalog.url),
                url: String::new(),
                back: 0,
                pub_key: String::new(),
                page: self
                    .library
                    .opds
                    .feed(&feed_key(catalog, &catalog.url))
                    .map_or(0, |feed| feed.page),
            });
        }
        trail
    }

    /// Tests and shots: caches one feed as if it had been fetched.
    pub fn opds_seed_feed(&mut self, catalog: &Catalog, url: &str, feed: Feed) {
        let key = feed_key(catalog, url);
        self.library.opds.finish_fetch(&key, Ok(feed));
    }

    /// Tests and shots: stands a fetch as still going at `url`.
    pub fn opds_seed_fetching(&mut self, catalog: &Catalog, url: &str) {
        let key = feed_key(catalog, url);
        self.library.opds.begin_fetch(&key);
    }

    /// Tests and shots: remembers a catalog checked, so no check fires.
    pub fn opds_seed_checked(&mut self, catalog_id: &str) {
        self.library.opds.finish_check(catalog_id, u64::MAX, None);
    }

    /// Tests and shots: remembers a catalog whose last check failed.
    pub fn opds_seed_error(&mut self, catalog_id: &str, error: &str) {
        self.library
            .opds
            .finish_check(catalog_id, u64::MAX, Some(error));
    }

    /// Tests and shots: remembers one entry as taken.
    pub fn opds_seed_taken(&mut self, catalog_id: &str, key: &str, updated: &str) {
        self.library.opds.mark_known(catalog_id, key, updated);
    }

    /// Tests and shots: remembers where one entry landed.
    pub fn opds_seed_placed(
        &mut self,
        catalog_id: &str,
        key: &str,
        book: mareader_library::BookId,
    ) {
        self.library.opds.place(catalog_id, key, book);
    }

    /// Tests and shots: stands one download as streaming partway.
    pub fn opds_seed_taking(&mut self, catalog_id: &str, key: &str) {
        self.library.opds.seed_taking(catalog_id, key);
    }

    /// Tests and shots: stands one download as landing its bytes.
    pub fn opds_seed_landing(&mut self, catalog_id: &str, key: &str) {
        self.library.opds.seed_landing(catalog_id, key);
    }

    /// Tests and shots: stands one download as streamed partway.
    pub fn opds_seed_progress(&mut self, catalog_id: &str, key: &str, got: u64, total: u64) {
        self.library
            .opds
            .note_progress(catalog_id, key, got, Some(total));
    }

    /// Tests and shots: stands one download as streamed, size unreported.
    pub fn opds_seed_progress_unknown(&mut self, catalog_id: &str, key: &str, got: u64) {
        self.library.opds.note_progress(catalog_id, key, got, None);
    }

    /// Tests and shots: keeps cover bytes where a fetch would put them.
    pub fn opds_seed_cover(&mut self, url: &str, updated: &str, bytes: &[u8]) {
        let _ = self.library.opds.seed_cover(url, updated, bytes);
    }

    /// Checks one catalog now.
    fn opds_sync_now(&mut self, id: &str) {
        if let Some(catalog) = self.settings.opds.get(id).cloned() {
            self.library.opds_check_now(&catalog);
        }
    }

    /// Downloads one publication the reader asked for.
    #[allow(clippy::too_many_arguments)]
    fn opds_take(
        &mut self,
        catalog_id: &str,
        key: &str,
        title: &str,
        url: &str,
        kind: &str,
        meta: &crate::opds::PublicationMeta,
        updated: &str,
    ) {
        let Some(catalog) = self.settings.opds.get(catalog_id).cloned() else {
            return;
        };
        let pending = Pending {
            catalog,
            key: key.to_owned(),
            title: title.to_owned(),
            updated: updated.to_owned(),
            url: url.to_owned(),
            kind: kind.to_owned(),
            meta: meta.clone(),
            manual: true,
        };
        if !self.library.opds_take(pending) {
            self.opds_say(Toast::info("That download is already going."));
        }
    }
}

/// A publication by its entry key.
fn find_publication(feed: &Feed, key: &str) -> Option<Publication> {
    let mut all = feed.publications.iter().collect::<Vec<_>>();
    for group in feed.groups.iter() {
        all.extend(group.publications.iter());
    }
    all.into_iter()
        .find(|pub_| entry_key(pub_) == key || pub_.id == key)
        .cloned()
}
