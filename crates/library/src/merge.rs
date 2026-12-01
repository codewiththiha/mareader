//! Joining two copies of one record, as a sync will; order never matters.

use crate::ai_pages::AiPage;
use crate::ai_selections::AiSelection;
use crate::book::{Book, State};
use crate::clock::{NEVER, Stamp};
use crate::link::Link;
use crate::marks::Mark;
use crate::shelves::{Membership, Shelf};

pub trait Merge {
    /// Takes in `other`, a copy of the same record from elsewhere.
    fn merge(&mut self, other: Self);

    /// Its latest stamp, which this device's clock must then pass.
    fn latest(&self) -> Stamp;
}

/// The largest of `stamps`; never written if there are none.
pub(crate) fn newest(stamps: impl IntoIterator<Item = Option<Stamp>>) -> Stamp {
    stamps.into_iter().flatten().max().unwrap_or(NEVER)
}

impl Merge for Book {
    fn merge(&mut self, other: Self) {
        // A file edited in place: the newer open saw the newer content.
        let theirs = (other.opened.at, other.content) > (self.opened.at, self.content);
        if theirs {
            self.content = other.content;
            self.format = other.format;
        }
        self.title.merge(other.title);
        self.author.merge(other.author);
        self.opened.merge(other.opened);
        self.key.merge(other.key);
        self.added = self.added.min(other.added);
        self.removed = self.removed.max(other.removed);
        self.restored = self.restored.max(other.restored);
        self.twin_of.merge(other.twin_of);
        self.independent |= other.independent;
        self.design.merge(other.design);
        self.forgot = self.forgot.max(other.forgot);
        self.extra.merge(other.extra);
        // Locations are this machine's own; another's mean nothing here.
    }

    fn latest(&self) -> Stamp {
        newest([
            Some(self.title.at),
            Some(self.author.at),
            Some(self.opened.at),
            Some(self.key.at),
            Some(self.twin_of.at),
            Some(self.design.at),
            self.removed,
            self.restored,
            self.forgot,
            self.extra.latest(),
        ])
    }
}

impl Merge for Shelf {
    fn merge(&mut self, other: Self) {
        self.name.merge(other.name);
        // Where it came from goes with the move that won.
        let (mine, theirs) = (self.parent.at, other.parent.at);
        if theirs > mine || (theirs == mine && other.from > self.from) {
            self.from = other.from;
        }
        self.parent.merge(other.parent);
        self.key.merge(other.key);
        self.kind.merge(other.kind);
        self.moved.merge(other.moved);
        self.added = self.added.min(other.added);
        self.removed = self.removed.max(other.removed);
        self.restored = self.restored.max(other.restored);
        self.extra.merge(other.extra);
    }

    fn latest(&self) -> Stamp {
        newest([
            Some(self.name.at),
            Some(self.parent.at),
            Some(self.key.at),
            Some(self.kind.at),
            Some(self.moved.at),
            self.removed,
            self.restored,
            self.extra.latest(),
        ])
    }
}

impl Merge for Link {
    fn merge(&mut self, other: Self) {
        self.name.merge(other.name);
        self.level.merge(other.level);
        self.key.merge(other.key);
        self.added = self.added.min(other.added);
        self.removed = self.removed.max(other.removed);
        self.extra.merge(other.extra);
    }

    fn latest(&self) -> Stamp {
        newest([
            Some(self.name.at),
            Some(self.level.at),
            Some(self.key.at),
            self.removed,
            self.extra.latest(),
        ])
    }
}

impl Merge for Membership {
    fn merge(&mut self, other: Self) {
        self.key.merge(other.key);
        self.alive.merge(other.alive);
        self.extra.merge(other.extra);
    }

    fn latest(&self) -> Stamp {
        newest([Some(self.key.at), Some(self.alive.at), self.extra.latest()])
    }
}

impl Merge for Mark {
    fn merge(&mut self, other: Self) {
        self.book.merge(other.book);
        self.alive.merge(other.alive);
        self.gloss.merge(other.gloss);
        self.note.merge(other.note);
        self.style.merge(other.style);
        self.extra.merge(other.extra);
    }

    fn latest(&self) -> Stamp {
        let fields = [
            self.book.at,
            self.alive.at,
            self.gloss.at,
            self.note.at,
            self.style.at,
        ];
        let fields = fields.map(Some);
        newest(fields.into_iter().chain([self.extra.latest()]))
    }
}

impl Merge for AiPage {
    fn merge(&mut self, other: Self) {
        self.book.merge(other.book);
        self.alive.merge(other.alive);
        self.extra.merge(other.extra);
    }

    fn latest(&self) -> Stamp {
        let fields = [Some(self.book.at), Some(self.alive.at)];
        newest(fields.into_iter().chain([self.extra.latest()]))
    }
}

impl Merge for AiSelection {
    fn merge(&mut self, other: Self) {
        self.book.merge(other.book);
        self.alive.merge(other.alive);
        self.extra.merge(other.extra);
    }

    fn latest(&self) -> Stamp {
        let fields = [Some(self.book.at), Some(self.alive.at)];
        newest(fields.into_iter().chain([self.extra.latest()]))
    }
}

impl Merge for State {
    fn merge(&mut self, other: Self) {
        self.position.merge(other.position);
        self.unlocked.merge(other.unlocked);
        self.extra.merge(other.extra);
    }

    fn latest(&self) -> Stamp {
        let fields = [Some(self.position.at), Some(self.unlocked.at)];
        newest(fields.into_iter().chain([self.extra.latest()]))
    }
}

#[cfg(test)]
mod tests;
