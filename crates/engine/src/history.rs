//! Browser-style route history and bounded multi-pane reading sessions.

use std::path::Path;

use mareader_library::{BookId, ShelfId};
use mareader_workspace::{PaneId, PaneTree};
use serde::{Deserialize, Serialize};

use crate::library::Scope as LibraryScope;
use crate::pane::ViewMode;
use crate::route::Route;
use crate::save::LastDocument;
use crate::space::{Filter as WordsFilter, NotesFilter, Room};

/// Maximum entries retained in the back/forward history stack.
pub const MAX_HISTORY: usize = 64;
/// Maximum recent sessions retained in storage across launches.
pub const MAX_RECENT_SESSIONS: usize = 12;

/// One pane's saved document and layout mode inside a [`ReaderSession`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PaneSlot {
    pub pane: PaneId,
    pub doc: LastDocument,
    #[serde(default)]
    pub mode: ViewMode,
}

/// Snapshot of a single-pane or multi-pane reading workspace.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ReaderSession {
    pub tree: PaneTree,
    pub active: PaneId,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub recent: Vec<PaneId>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub panes: Vec<PaneSlot>,
    #[serde(skip)]
    pub live_open: bool,
}

impl Default for ReaderSession {
    fn default() -> Self {
        Self {
            tree: PaneTree::new(),
            active: PaneId(1),
            recent: vec![PaneId(1)],
            panes: Vec::new(),
            live_open: false,
        }
    }
}

impl ReaderSession {
    /// True when `other` has this session's pane tree and every document here.
    fn is_part_of(&self, other: &ReaderSession) -> bool {
        self.tree == other.tree
            && self.panes.iter().all(|slot| {
                other
                    .panes
                    .iter()
                    .any(|held| held.doc.path == slot.doc.path)
            })
    }

    /// Gives each pane of the tree that has no document in this session the
    /// document `from` shows for it.
    fn keep_panes_from(&mut self, from: &ReaderSession) {
        for pane in self.tree.panes() {
            if self.panes.iter().any(|slot| slot.pane == pane) {
                continue;
            }
            if let Some(slot) = from.panes.iter().find(|slot| slot.pane == pane) {
                self.panes.push(slot.clone());
            }
        }
    }

    /// True when no pane holds a document (persisted or in-memory).
    pub fn is_empty(&self) -> bool {
        self.panes.is_empty() && !self.live_open
    }

    /// True when persisted file-backed panes exist in this session.
    pub fn has_persisted_panes(&self) -> bool {
        !self.panes.is_empty()
    }

    /// Number of open book panes in this reading session.
    pub fn book_count(&self) -> usize {
        self.panes.len()
    }

    /// Primary document (active pane's, else first open pane's).
    pub fn primary_document(&self) -> Option<&LastDocument> {
        self.panes
            .iter()
            .find(|s| s.pane == self.active)
            .or_else(|| self.panes.first())
            .map(|s| &s.doc)
    }

    /// True when both sessions hold the same ordered book or file set.
    pub fn same_books_as(&self, other: &Self) -> bool {
        if self.panes.len() != other.panes.len() || self.panes.is_empty() {
            return false;
        }
        self.panes
            .iter()
            .zip(&other.panes)
            .all(|(a, b)| match (a.doc.book, b.doc.book) {
                (Some(x), Some(y)) => x == y,
                _ => a.doc.path == b.doc.path,
            })
            && self.tree.panes().len() == other.tree.panes().len()
    }

    /// Collapses panes failing `keep` and returns whether any pane remains.
    pub fn retain_valid(&mut self, mut keep: impl FnMut(&LastDocument) -> bool) -> bool {
        let valid_leaves = self.tree.panes();
        self.panes
            .retain(|slot| valid_leaves.contains(&slot.pane) && keep(&slot.doc));
        let open_ids: Vec<PaneId> = self.panes.iter().map(|s| s.pane).collect();
        if !open_ids.is_empty() {
            for leaf in self.tree.panes() {
                if !open_ids.contains(&leaf) {
                    let _ = self.tree.close(leaf);
                }
            }
        }
        let leaves = self.tree.panes();
        if !leaves.contains(&self.active) {
            self.active = open_ids
                .first()
                .or_else(|| leaves.first())
                .copied()
                .unwrap_or(PaneId(1));
        }
        self.recent.retain(|p| leaves.contains(p));
        if !self.recent.contains(&self.active) {
            self.recent.insert(0, self.active);
        }
        !self.panes.is_empty()
    }
}

/// Space room, filters, view mode, and optional row reveal for history stops.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SpaceStop {
    pub room: Room,
    pub words: WordsFilter,
    pub notes: NotesFilter,
    pub cards: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notes_cards: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reveal: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note_reveal: Option<String>,
}

impl SpaceStop {
    /// Same logical destination in Space (ignoring transient row glow).
    pub fn same_place(&self, other: &Self) -> bool {
        self.room == other.room
            && self.words.book == other.words.book
            && self.words.tab == other.words.tab
            && self.notes.book == other.notes.book
            && self.notes.kept == other.notes.kept
    }
}

/// One stop in the browser-style navigation history.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase", tag = "route")]
pub enum RouteStop {
    Reader(ReaderSession),
    Library {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        at: Option<ShelfId>,
        #[serde(default)]
        scope: LibraryScope,
    },
    Dictionary {
        #[serde(default, skip_serializing_if = "String::is_empty")]
        query: String,
    },
    Space(Box<SpaceStop>),
    Opds {
        /// The catalog being browsed, by id.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        catalog: String,
        /// Feed open in the catalog; empty is its root.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        url: String,
        /// Publication page open in the feed, by entry key; empty lists.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        pub_key: String,
    },
}

impl RouteStop {
    /// Top-level [`Route`] of this history stop.
    pub fn route(&self) -> Route {
        match self {
            Self::Reader(_) => Route::Reader,
            Self::Library { .. } => Route::Library,
            Self::Dictionary { .. } => Route::Dictionary,
            Self::Space(_) => Route::Space,
            Self::Opds { .. } => Route::Opds,
        }
    }

    /// True when two stops represent the same destination and should coalesce.
    pub fn same_stop(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Reader(a), Self::Reader(b)) => {
                (a.is_empty() && b.is_empty())
                    || (a.panes.is_empty()
                        && b.panes.is_empty()
                        && a.live_open
                        && b.live_open
                        && a.tree == b.tree)
                    || a.same_books_as(b)
            }
            (Self::Library { at: a, scope: sa }, Self::Library { at: b, scope: sb }) => {
                a == b && sa == sb
            }
            (Self::Dictionary { query: a }, Self::Dictionary { query: b }) => a.trim() == b.trim(),
            (Self::Space(a), Self::Space(b)) => a.same_place(b),
            (
                Self::Opds {
                    catalog: a,
                    url: ua,
                    pub_key: pa,
                },
                Self::Opds {
                    catalog: b,
                    url: ub,
                    pub_key: pb,
                },
            ) => a == b && ua == ub && pa == pb,
            _ => false,
        }
    }
}

/// Bounded browser-style navigation stack (`entries` + `index`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RouteHistory {
    entries: Vec<RouteStop>,
    index: usize,
}

impl RouteHistory {
    /// True when no navigation stops have been recorded yet.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Number of stops in the stack.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Current cursor index within `entries`.
    pub fn index(&self) -> usize {
        self.index
    }

    /// All recorded stops, oldest first.
    pub fn entries(&self) -> &[RouteStop] {
        &self.entries
    }

    /// Current stop at `index`, if any.
    pub fn current(&self) -> Option<&RouteStop> {
        self.entries.get(self.index)
    }

    /// Mutable access to the current stop at `index`.
    pub fn current_mut(&mut self) -> Option<&mut RouteStop> {
        self.entries.get_mut(self.index)
    }

    /// True when an earlier stop exists before `index`.
    pub fn can_go_back(&self) -> bool {
        !self.entries.is_empty() && self.index > 0
    }

    /// True when a forward stop exists after `index`.
    pub fn can_go_forward(&self) -> bool {
        self.index + 1 < self.entries.len()
    }

    /// Syncs the current stop in place; initializes the stack if empty.
    pub fn sync_current(&mut self, current: RouteStop) {
        if self.entries.is_empty() {
            self.entries.push(current);
            self.index = 0;
            return;
        }
        let clamped = self.index.min(self.entries.len() - 1);
        self.index = clamped;
        if let Some(slot) = self.entries.get_mut(clamped) {
            *slot = current;
        }
    }

    /// Saves `current` at `index`, truncates forward stops, and pushes `next`.
    pub fn push(&mut self, current: RouteStop, next: RouteStop) {
        if self.entries.is_empty() && matches!(&current, RouteStop::Reader(r) if r.is_empty()) {
            self.entries.push(next);
            self.index = 0;
            return;
        }
        self.sync_current(current);
        if self.current().is_some_and(|here| here.same_stop(&next)) {
            self.sync_current(next);
            return;
        }
        if self.index + 1 < self.entries.len() {
            self.entries.truncate(self.index + 1);
        }
        self.entries.push(next);
        self.index = self.entries.len() - 1;
        self.trim_cap();
    }

    /// Saves `current` at `index`, steps back one stop, and returns the target.
    pub fn step_back(&mut self, current: RouteStop) -> Option<RouteStop> {
        self.step_back_where(current, |_| true)
    }

    /// Saves `current` at `index`, steps forward one stop, and returns it.
    pub fn step_forward(&mut self, current: RouteStop) -> Option<RouteStop> {
        self.step_forward_where(current, |_| true)
    }

    /// True when an earlier stop passing `keep` exists before `index`.
    pub fn can_go_back_where(&self, keep: impl Fn(&RouteStop) -> bool) -> bool {
        self.back_target(keep).is_some()
    }

    /// True when a later stop passing `keep` exists after `index`.
    pub fn can_go_forward_where(&self, keep: impl Fn(&RouteStop) -> bool) -> bool {
        self.forward_target(keep).is_some()
    }

    /// Saves `current`, moves to the nearest earlier stop passing `keep`,
    /// and returns it. Skipped stops stay in the stack for later.
    pub fn step_back_where(
        &mut self,
        current: RouteStop,
        keep: impl Fn(&RouteStop) -> bool,
    ) -> Option<RouteStop> {
        let target = self.back_target(keep)?;
        self.sync_current(current);
        self.index = target;
        self.entries.get(target).cloned()
    }

    /// Saves `current`, moves to the nearest later stop passing `keep`,
    /// and returns it. Skipped stops stay in the stack for later.
    pub fn step_forward_where(
        &mut self,
        current: RouteStop,
        keep: impl Fn(&RouteStop) -> bool,
    ) -> Option<RouteStop> {
        let target = self.forward_target(keep)?;
        self.sync_current(current);
        self.index = target;
        self.entries.get(target).cloned()
    }

    fn back_target(&self, keep: impl Fn(&RouteStop) -> bool) -> Option<usize> {
        let last = self.entries.len().checked_sub(1)?;
        let from = self.index.min(last);
        (0..from)
            .rev()
            .find(|&i| self.entries.get(i).is_some_and(&keep))
    }

    fn forward_target(&self, keep: impl Fn(&RouteStop) -> bool) -> Option<usize> {
        let last = self.entries.len().checked_sub(1)?;
        let from = self.index.min(last);
        ((from + 1)..=last).find(|&i| self.entries.get(i).is_some_and(&keep))
    }

    /// Clamps `index`, drops invalid reader stops, and caps at [`MAX_HISTORY`].
    pub fn sanitize(&mut self, mut valid_doc: impl FnMut(&LastDocument) -> bool) {
        let mut kept = Vec::with_capacity(self.entries.len().min(MAX_HISTORY));
        let mut next_index = 0usize;
        let clamped = self.index.min(self.entries.len().saturating_sub(1));
        for (i, mut stop) in self.entries.drain(..).enumerate() {
            let keep = match &mut stop {
                RouteStop::Reader(rs) if rs.has_persisted_panes() => {
                    rs.retain_valid(&mut valid_doc)
                }
                RouteStop::Reader(rs) => rs.live_open,
                _ => true,
            };
            if !keep {
                continue;
            }
            if kept
                .last()
                .is_some_and(|prev: &RouteStop| prev.same_stop(&stop))
            {
                if let Some(last) = kept.last_mut() {
                    *last = stop;
                }
                if i <= clamped {
                    next_index = kept.len().saturating_sub(1);
                }
                continue;
            }
            if i <= clamped {
                next_index = kept.len();
            }
            kept.push(stop);
        }
        self.entries = kept;
        self.index = next_index.min(self.entries.len().saturating_sub(1));
        self.trim_cap();
    }

    /// Prunes removed books/paths across all reader stops in history.
    pub fn forget_books(&mut self, books: &[BookId], paths: &[&Path]) {
        self.sanitize(|doc| {
            let book_gone = doc.book.is_some_and(|b| books.contains(&b));
            let path_gone = paths.contains(&doc.path.as_path());
            !book_gone && !path_gone
        });
    }

    fn trim_cap(&mut self) {
        while self.entries.len() > MAX_HISTORY {
            if self.index > 0 {
                self.entries.remove(0);
                self.index -= 1;
            } else {
                self.entries.pop();
            }
        }
    }
}

/// Bounded MRU list of single-pane and multi-pane reading sessions.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct RecentSessions {
    items: Vec<ReaderSession>,
}

impl RecentSessions {
    /// True when no recent reading sessions are stored.
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Stored recent sessions, most recent first.
    pub fn items(&self) -> &[ReaderSession] {
        &self.items
    }

    /// Records `session` at the front, deduplicating matching book sets.
    ///
    /// A snapshot taken while the reader is torn down can lack a pane's document.
    /// A stored session with the same pane tree keeps those panes' documents.
    pub fn record(&mut self, mut session: ReaderSession) {
        if !session.has_persisted_panes() {
            return;
        }
        if let Some(full) = self.items.iter().find(|held| held.tree == session.tree) {
            session.keep_panes_from(full);
        }
        self.items
            .retain(|existing| !existing.same_books_as(&session) && !existing.is_part_of(&session));
        self.items.insert(0, session);
        if self.items.len() > MAX_RECENT_SESSIONS {
            self.items.truncate(MAX_RECENT_SESSIONS);
        }
    }

    /// Removes the recent session at `index`, if present.
    pub fn remove(&mut self, index: usize) -> bool {
        if index >= self.items.len() {
            return false;
        }
        self.items.remove(index);
        true
    }

    /// Self-cleans missing/deleted documents, collapsing or dropping sessions.
    pub fn sanitize(&mut self, mut valid_doc: impl FnMut(&LastDocument) -> bool) {
        let mut next: Vec<ReaderSession> = Vec::with_capacity(self.items.len());
        for mut session in self.items.drain(..) {
            if !session.retain_valid(&mut valid_doc) {
                continue;
            }
            if next.iter().any(|held| held.same_books_as(&session)) {
                continue;
            }
            next.push(session);
            if next.len() >= MAX_RECENT_SESSIONS {
                break;
            }
        }
        self.items = next;
    }

    /// Prunes removed books/paths from every stored recent session.
    pub fn forget_books(&mut self, books: &[BookId], paths: &[&Path]) {
        self.sanitize(|doc| {
            let book_gone = doc.book.is_some_and(|b| books.contains(&b));
            let path_gone = paths.contains(&doc.path.as_path());
            !book_gone && !path_gone
        });
    }
}

/// Parses a hex `u128` row key stored inside [`SpaceStop`].
pub fn parse_row_key(s: &str) -> Option<u128> {
    u128::from_str_radix(s, 16).ok()
}

/// Formats a `u128` row key for [`SpaceStop`] persistence.
pub fn format_row_key(key: u128) -> String {
    format!("{key:032x}")
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use mareader_workspace::{Bounds, Side, SplitAxis};

    use super::*;

    const AREA: Bounds = Bounds {
        x: 0.0,
        y: 0.0,
        w: 1200.0,
        h: 800.0,
    };

    fn doc(name: &str, book: u128) -> LastDocument {
        LastDocument {
            path: PathBuf::from(format!("/{name}.pdf")),
            page: 3,
            place: None,
            spine: None,
            pages: 20,
            book: Some(BookId(book)),
        }
    }

    #[test]
    fn history_pushes_steps_back_forward_and_truncates_on_branch() -> Result<(), String> {
        let mut h = RouteHistory::default();
        let lib = RouteStop::Library {
            at: None,
            scope: LibraryScope::All,
        };
        let shelf = RouteStop::Library {
            at: Some(ShelfId(7)),
            scope: LibraryScope::All,
        };
        let dict = RouteStop::Dictionary {
            query: "lintel".into(),
        };
        h.push(lib, shelf.clone());
        assert!(h.can_go_back());
        assert!(!h.can_go_forward());
        h.push(shelf.clone(), dict.clone());
        assert_eq!(h.len(), 3);

        let back1 = h
            .step_back(dict)
            .ok_or_else(|| "back to shelf".to_owned())?;
        assert_eq!(back1, shelf);
        assert!(h.can_go_back() && h.can_go_forward());

        let space = RouteStop::Space(Box::default());
        h.push(shelf, space.clone());
        assert!(!h.can_go_forward(), "new branch truncates forward history");
        assert_eq!(h.current(), Some(&space));
        Ok(())
    }

    #[test]
    fn route_only_steps_skip_book_stops_and_keep_them_for_later() {
        let lib = RouteStop::Library {
            at: None,
            scope: LibraryScope::All,
        };
        let book = RouteStop::Reader(ReaderSession {
            live_open: true,
            ..ReaderSession::default()
        });
        let dict = RouteStop::Dictionary {
            query: "lintel".into(),
        };
        let routes = |s: &RouteStop| !matches!(s, RouteStop::Reader(_));
        let mut h = RouteHistory::default();
        h.push(book.clone(), lib.clone());
        h.push(lib.clone(), dict.clone());
        assert!(h.can_go_back_where(routes));

        // Dictionary back lands on the library; the book before it is skipped.
        assert_eq!(h.step_back_where(dict.clone(), routes), Some(lib.clone()));
        assert!(
            !h.can_go_back_where(routes),
            "only a book is left behind the library"
        );
        assert_eq!(h.step_back_where(lib.clone(), routes), None);
        assert_eq!(h.index(), 1, "a refused step leaves the cursor alone");

        // Forward skips the book too: the dictionary is the only route ahead.
        assert_eq!(
            h.step_forward_where(lib.clone(), routes),
            Some(dict.clone())
        );
        assert_eq!(h.len(), 3, "skipped stops stay in the stack");
        assert!(!h.can_go_forward_where(routes));

        // Unfiltered steps still reach the book.
        assert_eq!(h.step_back(dict.clone()), Some(lib.clone()));
        assert_eq!(h.step_back(lib.clone()), Some(book));
    }

    #[test]
    fn opds_stops_match_by_catalog_and_feed() {
        let root = RouteStop::Opds {
            catalog: "c1".to_owned(),
            url: String::new(),
            pub_key: String::new(),
        };
        let popular = RouteStop::Opds {
            catalog: "c1".to_owned(),
            url: "https://lib.example/popular".to_owned(),
            pub_key: String::new(),
        };
        let other = RouteStop::Opds {
            catalog: "c2".to_owned(),
            url: String::new(),
            pub_key: "urn:book:9".to_owned(),
        };
        assert!(root.same_stop(&root.clone()));
        assert!(!root.same_stop(&popular));
        assert!(!root.same_stop(&other));
        let paged = RouteStop::Opds {
            catalog: "c1".to_owned(),
            url: "https://lib.example/popular".to_owned(),
            pub_key: "urn:book:1".to_owned(),
        };
        assert!(!popular.same_stop(&paged));
        assert_eq!(popular.route(), Route::Opds);
    }

    #[test]
    fn recent_sessions_deduplicate_and_collapse_deleted_books() -> Result<(), String> {
        let mut tree = PaneTree::new();
        let second = tree
            .split(PaneId(1), SplitAxis::Horizontal, Side::After, AREA)
            .map_err(|e| format!("{e:?}"))?;
        let two_pane = ReaderSession {
            tree,
            active: second,
            recent: vec![second, PaneId(1)],
            panes: vec![
                PaneSlot {
                    pane: PaneId(1),
                    doc: doc("a", 1),
                    mode: ViewMode::Single,
                },
                PaneSlot {
                    pane: second,
                    doc: doc("b", 2),
                    mode: ViewMode::Spread,
                },
            ],
            live_open: false,
        };
        let mut recents = RecentSessions::default();
        recents.record(two_pane.clone());
        recents.record(two_pane);
        assert_eq!(recents.items().len(), 1);

        recents.forget_books(&[BookId(1)], &[]);
        assert_eq!(recents.items().len(), 1);
        let survivor = recents
            .items()
            .first()
            .ok_or_else(|| "survivor".to_owned())?;
        assert_eq!(survivor.panes.len(), 1);
        let pane_slot = survivor
            .panes
            .first()
            .ok_or_else(|| "pane slot".to_owned())?;
        assert_eq!(pane_slot.doc.book, Some(BookId(2)));
        assert_eq!(survivor.tree.panes(), [second]);

        recents.forget_books(&[BookId(2)], &[]);
        assert!(recents.is_empty());
        Ok(())
    }

    #[test]
    fn a_partial_snapshot_keeps_the_panes_it_lost() -> Result<(), String> {
        let mut tree = PaneTree::new();
        let second = tree
            .split(PaneId(1), SplitAxis::Horizontal, Side::After, AREA)
            .map_err(|e| format!("{e:?}"))?;
        let full = ReaderSession {
            tree,
            active: second,
            recent: vec![second, PaneId(1)],
            panes: vec![
                PaneSlot {
                    pane: PaneId(1),
                    doc: doc("a", 1),
                    mode: ViewMode::Single,
                },
                PaneSlot {
                    pane: second,
                    doc: doc("b", 2),
                    mode: ViewMode::Spread,
                },
            ],
            live_open: false,
        };
        let partial = ReaderSession {
            panes: vec![full.panes[0].clone()],
            ..full.clone()
        };
        let mut recents = RecentSessions::default();
        recents.record(full.clone());
        recents.record(partial.clone());
        assert_eq!(recents.items().len(), 1);
        assert_eq!(recents.items()[0].panes.len(), 2);

        // The partial snapshot first, then the full one: only the full one stays.
        let mut later = RecentSessions::default();
        later.record(partial);
        later.record(full);
        assert_eq!(later.items().len(), 1);
        assert_eq!(later.items()[0].panes.len(), 2);
        Ok(())
    }

    #[test]
    fn pane_tree_json_round_trips_and_sanitizes_splits() -> Result<(), String> {
        let mut t = PaneTree::new();
        let b = t
            .split(PaneId(1), SplitAxis::Horizontal, Side::After, AREA)
            .map_err(|e| format!("{e:?}"))?;
        t.split(b, SplitAxis::Vertical, Side::Before, AREA)
            .map_err(|e| format!("{e:?}"))?;
        t.set_ratio(&[], 0.35);
        t.set_ratio(&[true], 0.65);
        let json = serde_json::to_string(&t).map_err(|e| e.to_string())?;
        let mut back: PaneTree = serde_json::from_str(&json).map_err(|e| e.to_string())?;
        assert_eq!(back, t);
        let next = back
            .split(PaneId(1), SplitAxis::Vertical, Side::After, AREA)
            .map_err(|e| format!("{e:?}"))?;
        assert_eq!(next, PaneId(4));

        let extreme = r#"{"root":{"kind":"split","axis":"horizontal","ratio":0.01,"first":{"kind":"leaf","id":1},"second":{"kind":"leaf","id":3}},"next":0}"#;
        let clamped: PaneTree = serde_json::from_str(extreme).map_err(|e| e.to_string())?;
        assert_eq!(clamped.panes(), [PaneId(1), PaneId(3)]);
        assert_eq!(clamped.dividers(AREA).first().map(|d| d.at), Some(180.0));

        let dup = r#"{"root":{"kind":"split","axis":"horizontal","ratio":0.5,"first":{"kind":"leaf","id":2},"second":{"kind":"leaf","id":2}},"next":3}"#;
        assert!(serde_json::from_str::<PaneTree>(dup).is_err());
        Ok(())
    }
}
