//! Route history navigation, multi-pane session snapshots, and resume logic.

use std::path::Path;

use mareader_library::BookId;
use mareader_session::{Anchor, SpinePlace};
use mareader_settings::HistoryReach;
use mareader_workspace::{PaneId, PaneTree};

use crate::documents::{OpenRequest, Placement};
use crate::event::Event;
use crate::history::{PaneSlot, ReaderSession, RouteHistory, RouteStop, SpaceStop};
use crate::pane::ViewMode;
use crate::reading::Place;
use crate::route::Route;
use crate::save::{LastDocument, SavedSession};
use crate::toast::Toast;

use super::{Done, Session};

/// Stops Back and Forward may land on: every stop, or only route stops.
fn reachable(routes_only: bool) -> impl Fn(&RouteStop) -> bool {
    move |stop: &RouteStop| !routes_only || !matches!(stop, RouteStop::Reader(_))
}

impl Session {
    /// True when Back can reach an earlier stop under the history setting.
    pub fn can_go_back(&self) -> bool {
        self.history
            .can_go_back_where(reachable(self.routes_only_history()))
    }

    /// True when Forward can reach a later stop under the history setting.
    pub fn can_go_forward(&self) -> bool {
        self.history
            .can_go_forward_where(reachable(self.routes_only_history()))
    }

    /// True when the workspace setting limits Back and Forward to routes.
    fn routes_only_history(&self) -> bool {
        self.settings().workspace.history_reach == HistoryReach::Routes
    }

    /// Read-only view of the route history stack.
    pub fn route_history(&self) -> &RouteHistory {
        &self.history
    }

    /// Stored recent single- and multi-pane reading sessions, newest first.
    pub fn recent_sessions(&self) -> &[ReaderSession] {
        self.recent_sessions.items()
    }

    /// Current dictionary page search text tracked for history and persistence.
    pub fn dict_query(&self) -> &str {
        &self.dict_query
    }

    /// Current Space filter/reveal state tracked for history and persistence.
    pub fn space_stop(&self) -> &SpaceStop {
        &self.space_state
    }

    /// Syncs the front end's current dictionary page search text.
    pub fn sync_dict_query(&mut self, query: String) {
        if self.dict_query == query {
            return;
        }
        self.dict_query = query.clone();
        if let Some(RouteStop::Dictionary { query: slot }) = self.history.current_mut() {
            *slot = query;
        }
    }

    /// Syncs the front end's current Space filters, view mode, and row reveal.
    pub fn sync_space_stop(&mut self, mut stop: SpaceStop) {
        stop.room = self.room;
        if self.space_state == stop {
            return;
        }
        self.space_state = stop.clone();
        if let Some(RouteStop::Space(slot)) = self.history.current_mut() {
            **slot = stop;
        }
    }

    /// Keeps each pane whose new document is still opening on the document it showed
    /// before, so a session recorded meanwhile does not show that pane as empty.
    fn keep_loading_panes(&self, mut reader: ReaderSession) -> ReaderSession {
        let Some(held) = &self.held_reader else {
            return reader;
        };
        let mut panes = Vec::with_capacity(reader.tree.len());
        for pane in reader.tree.panes() {
            let kept = reader.panes.iter().find(|slot| slot.pane == pane);
            let loading = self.documents.slot(pane).is_some();
            match kept {
                Some(slot) => panes.push(slot.clone()),
                None if loading => {
                    if let Some(old) = held.panes.iter().find(|slot| slot.pane == pane) {
                        panes.push(old.clone());
                    }
                }
                None => {}
            }
        }
        reader.panes = panes;
        reader
    }

    /// Captures the live reader workspace using `view_anchor` for each pane.
    pub fn reader_snapshot_with(
        &self,
        view_anchor: impl Fn(PaneId, &Place) -> Option<Anchor>,
    ) -> ReaderSession {
        let leaves = self.tree.panes();
        let mut panes = Vec::with_capacity(leaves.len());
        let mut live_open = false;
        for &pane in &leaves {
            if self.documents.slot(pane).is_some() {
                live_open = true;
            }
            if let Some(doc) = self.pane_document_with(pane, &view_anchor) {
                let mode = self.documents.mode(pane).unwrap_or_default();
                panes.push(PaneSlot { pane, doc, mode });
            }
        }
        if panes.is_empty()
            && !live_open
            && let Some(held) = &self.held_reader
            && !held.is_empty()
            && self.route != Route::Reader
        {
            return held.clone();
        }
        ReaderSession {
            tree: self.tree.clone(),
            active: self.active,
            recent: self.recent.clone(),
            panes,
            live_open,
        }
    }

    /// Captures the live reader workspace without view-level scroll hints.
    pub fn reader_snapshot(&self) -> ReaderSession {
        self.reader_snapshot_with(|_, _| None)
    }

    fn pane_document_with(
        &self,
        pane: PaneId,
        view_anchor: &impl Fn(PaneId, &Place) -> Option<Anchor>,
    ) -> Option<LastDocument> {
        let at = self
            .documents
            .resume_place(pane, |p| view_anchor(pane, p))?;
        let place = at.anchor.map(|anchor| (anchor.block, anchor.offset));
        let spine = at.spine.map(|place| mareader_library::SpinePosition {
            href: place.href,
            item: place.item,
            block: place.block,
            offset: place.offset,
        });
        let book = self.book_in(pane);
        Some(LastDocument {
            path: at.path,
            page: at.page,
            place,
            spine,
            pages: at.pages,
            book,
        })
    }

    /// Captures the current active route stop.
    pub(crate) fn current_stop_with(
        &self,
        view_anchor: impl Fn(PaneId, &Place) -> Option<Anchor>,
    ) -> RouteStop {
        match self.route {
            Route::Reader => RouteStop::Reader(self.reader_snapshot_with(view_anchor)),
            Route::Library => RouteStop::Library {
                at: self.library.at(),
                scope: self.library.scope,
            },
            Route::Dictionary => RouteStop::Dictionary {
                query: self.dict_query.clone(),
            },
            Route::Space => {
                let mut stop = self.space_state.clone();
                stop.room = self.room;
                RouteStop::Space(Box::new(stop))
            }
        }
    }

    pub(crate) fn current_stop(&self) -> RouteStop {
        self.current_stop_with(|_, _| None)
    }

    /// Records the live reading workspace in `recent_sessions` if non-empty.
    pub(crate) fn record_current_reader_session(&mut self) {
        let snap = self.keep_loading_panes(self.reader_snapshot());
        if !snap.is_empty() {
            self.held_reader = Some(snap.clone());
            if snap.has_persisted_panes() {
                self.recent_sessions.record(snap);
            }
        }
    }

    /// Updates live history & recent sessions using view-side scroll anchors.
    pub fn refresh_live_places(&mut self, view_anchor: impl Fn(PaneId, &Place) -> Option<Anchor>) {
        if self.route != Route::Reader {
            let current = self.current_stop_with(&view_anchor);
            if !self.history.is_empty() || !matches!(&current, RouteStop::Reader(r) if r.is_empty())
            {
                self.history.sync_current(current);
            }
            return;
        }
        let reader = self.keep_loading_panes(self.reader_snapshot_with(&view_anchor));
        if !reader.is_empty() {
            self.held_reader = Some(reader.clone());
            if reader.has_persisted_panes() {
                self.recent_sessions.record(reader.clone());
            }
        }
        let current = RouteStop::Reader(reader);
        if !self.history.is_empty() || !matches!(&current, RouteStop::Reader(r) if r.is_empty()) {
            self.history.sync_current(current);
        }
    }

    /// Builds the full [`SavedSession`] payload for `session.json` v2.
    pub fn saved_session_with(
        &mut self,
        last_override: Option<LastDocument>,
        view_anchor: impl Fn(PaneId, &Place) -> Option<Anchor>,
    ) -> Option<SavedSession> {
        self.refresh_live_places(&view_anchor);
        let mut reader = match self.route {
            Route::Reader => self.reader_snapshot_with(&view_anchor),
            _ => self.held_reader.clone().unwrap_or_default(),
        };
        reader.live_open = false;
        if !reader.has_persisted_panes()
            && let Some(last) = last_override.clone()
        {
            reader = ReaderSession {
                tree: PaneTree::new(),
                active: PaneId(1),
                recent: vec![PaneId(1)],
                panes: vec![PaneSlot {
                    pane: PaneId(1),
                    doc: last,
                    mode: ViewMode::default(),
                }],
                live_open: false,
            };
        }
        let last = last_override.or_else(|| reader.primary_document().cloned());
        let mut history = self.history.clone();
        history.sanitize(|_| true);
        let saved = SavedSession {
            version: crate::save::SESSION_VERSION,
            route: self.route,
            reader,
            history,
            recent_sessions: self.recent_sessions.clone(),
            last,
        };
        (!saved.is_empty()).then_some(saved)
    }

    /// Records a shelf/scope transition on `Route::Library` into history.
    pub(crate) fn record_library_subroute(
        &mut self,
        was: (Option<mareader_library::ShelfId>, crate::library::Scope),
        next: (Option<mareader_library::ShelfId>, crate::library::Scope),
    ) {
        if self.restoring_stop || was == next {
            return;
        }
        let prev = RouteStop::Library {
            at: was.0,
            scope: was.1,
        };
        let target = RouteStop::Library {
            at: next.0,
            scope: next.1,
        };
        self.history.push(prev, target);
    }

    /// Pushes `next` onto route history after capturing the current stop.
    pub(crate) fn push_stop(&mut self, next: RouteStop) {
        if self.restoring_stop {
            return;
        }
        self.record_current_reader_session();
        let current = self.current_stop();
        self.history.push(current, next);
    }

    /// Steps back one stop in route history and restores it.
    pub(crate) fn navigate_back(&mut self, now: f64) -> Done {
        let keep = reachable(self.routes_only_history());
        if !self.history.can_go_back_where(&keep) {
            return Done::quiet();
        }
        self.record_current_reader_session();
        let current = self.current_stop();
        let Some(target) = self.history.step_back_where(current, &keep) else {
            return Done::quiet();
        };
        self.apply_stop(target, now);
        Done::changed()
    }

    /// Steps forward one stop in route history and restores it.
    pub(crate) fn navigate_forward(&mut self, now: f64) -> Done {
        let keep = reachable(self.routes_only_history());
        if !self.history.can_go_forward_where(&keep) {
            return Done::quiet();
        }
        self.record_current_reader_session();
        let current = self.current_stop();
        let Some(target) = self.history.step_forward_where(current, &keep) else {
            return Done::quiet();
        };
        self.apply_stop(target, now);
        Done::changed()
    }

    /// Opens a recent reading session by index (`0` = most recent).
    pub(crate) fn open_recent_session(&mut self, index: usize, now: f64) -> Done {
        let Some(mut target) = self.recent_sessions.items().get(index).cloned() else {
            return Done::refused(format!("no recent session at index {index}"));
        };
        let valid = target.retain_valid(|doc| self.doc_available(doc));
        if !valid {
            self.recent_sessions.remove(index);
            self.emit(Event::Toast(Toast::warning(
                "Those books are no longer available.",
            )));
            return Done::changed();
        }
        let next = RouteStop::Reader(target.clone());
        self.push_stop(next);
        self.restore_reader_session(target, now);
        self.show_raw(Route::Reader);
        self.emit(Event::RouteRestored);
        Done::changed()
    }

    /// Removes a recent reading session by index (`0` = most recent).
    pub(crate) fn remove_recent_session(&mut self, index: usize) -> Done {
        match self.recent_sessions.remove(index) {
            true => {
                self.save.touch();
                Done::changed()
            }
            false => Done::quiet(),
        }
    }

    /// Resets a multi-pane reader workspace to a clean 1-pane workspace.
    pub(crate) fn reset_to_single_pane(&mut self, now: f64) {
        self.record_current_reader_session();
        let existing = self.tree.panes();
        for pane in existing {
            self.close_document_pane(pane);
            self.page_ai.close_pane(pane);
            self.skills.keep_pane(pane, None);
        }
        self.tree = PaneTree::new();
        self.active = PaneId(1);
        self.recent = vec![PaneId(1)];
        self.randomize_pane_looks(now);
        self.reconcile_texts();
    }

    /// Restores the saved session loaded from `session.json` at startup.
    pub fn resume_session(&mut self, now: f64) -> bool {
        if let Some(mut saved) = self.loaded_session.take() {
            saved.sanitize(true);
            self.recent_sessions = saved.recent_sessions;
            self.history = saved.history;
            let has_reader = !saved.reader.is_empty();
            let non_default_route = saved.route != Route::Reader;
            if !has_reader && !non_default_route {
                self.last = None;
                return false;
            }
            self.last = None;
            if has_reader {
                self.restore_reader_session(saved.reader, now);
            }
            if let Some(stop) = self.history.current().cloned()
                && stop.route() == saved.route
                && saved.route != Route::Reader
            {
                self.apply_non_reader_stop(stop);
            } else if saved.route != Route::Reader {
                self.show_raw(saved.route);
            } else {
                self.show_raw(Route::Reader);
            }
            self.emit(Event::RouteRestored);
            return true;
        }
        let Some(request) = self.resume_request() else {
            return false;
        };
        self.last = None;
        self.execute(crate::command::Command::Open(request), now);
        true
    }

    /// Prunes deleted/missing books from stored history and recent sessions.
    pub(crate) fn prune_deleted_books(&mut self, books: &[BookId], paths: &[&Path]) {
        self.recent_sessions.forget_books(books, paths);
        self.history.forget_books(books, paths);
        if let Some(held) = &mut self.held_reader
            && !held.retain_valid(|doc| {
                let book_gone = doc.book.is_some_and(|b| books.contains(&b));
                let path_gone = paths.contains(&doc.path.as_path());
                !book_gone && !path_gone
            })
        {
            self.held_reader = None;
        }
    }

    fn doc_available(&self, doc: &LastDocument) -> bool {
        if let Some(book_id) = doc.book
            && let Some(book) = self.library.model().book(book_id)
        {
            return !book.missing();
        }
        doc.path.as_os_str().is_empty() || doc.path.is_file()
    }

    fn apply_stop(&mut self, stop: RouteStop, now: f64) {
        self.restoring_stop = true;
        match stop {
            RouteStop::Reader(mut reader) => {
                if reader.has_persisted_panes() {
                    if !reader.retain_valid(|d| self.doc_available(d)) {
                        self.emit(Event::Toast(Toast::warning(
                            "That book is no longer available.",
                        )));
                        self.restoring_stop = false;
                        return;
                    }
                    self.restore_reader_session(reader, now);
                }
                self.show_raw(Route::Reader);
            }
            other => self.apply_non_reader_stop(other),
        }
        self.restoring_stop = false;
        self.emit(Event::RouteRestored);
    }

    fn apply_non_reader_stop(&mut self, stop: RouteStop) {
        match stop {
            RouteStop::Library { at, scope } => {
                let valid_at = at.filter(|&id| self.library.model().shelf(id).is_some());
                self.library.at = valid_at;
                self.library.scope = scope;
                self.library.renaming = None;
                self.show_raw(Route::Library);
            }
            RouteStop::Dictionary { query } => {
                self.dict_query = query;
                self.show_raw(Route::Dictionary);
            }
            RouteStop::Space(space) => {
                self.room = space.room;
                self.space_state = *space;
                self.show_raw(Route::Space);
            }
            RouteStop::Reader(_) => {}
        }
    }

    pub(crate) fn restore_reader_session(&mut self, reader: ReaderSession, now: f64) {
        let old_panes = self.tree.panes();
        let next_panes = reader.tree.panes();
        for old in old_panes {
            if !next_panes.contains(&old) || reader.panes.iter().all(|slot| slot.pane != old) {
                self.close_document_pane(old);
                self.page_ai.close_pane(old);
                self.skills.keep_pane(old, None);
            }
        }
        self.tree = reader.tree.clone();
        self.active = if next_panes.contains(&reader.active) {
            reader.active
        } else {
            next_panes.first().copied().unwrap_or(PaneId(1))
        };
        self.recent = reader
            .recent
            .iter()
            .copied()
            .filter(|p| next_panes.contains(p))
            .collect();
        self.focus(self.active);

        self.randomize_pane_looks(now);
        self.reconcile_texts();
        let mut sink = super::documents::EventSink::default();
        self.sync_documents_text(&mut sink);
        self.events.extend(sink.events);

        for slot in &reader.panes {
            if !next_panes.contains(&slot.pane) {
                continue;
            }
            let request = slot_to_request(slot);
            if let Some(held) = self.library_resume(request)
                && let Some(toast) = self.open_pane(slot.pane, held)
            {
                self.emit(Event::Toast(toast));
            }
        }
        if reader.has_persisted_panes() {
            self.held_reader = Some(reader.clone());
            self.recent_sessions.record(reader);
        }
    }
}

fn slot_to_request(slot: &PaneSlot) -> OpenRequest {
    let doc = &slot.doc;
    let place = doc.place.map(|(block, offset)| Anchor { block, offset });
    let spine = doc.spine.as_ref().map(|s| SpinePlace {
        href: s.href.clone(),
        item: s.item,
        block: s.block,
        offset: s.offset,
    });
    OpenRequest {
        pane: Some(slot.pane),
        placement: Placement::Into,
        page: doc.page,
        place,
        spine,
        pages: doc.pages,
        book: doc.book,
        mode: Some(slot.mode),
        ..OpenRequest::path(doc.path.clone())
    }
}
