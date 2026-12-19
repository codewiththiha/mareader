//! Row projection and movement rules behind the egui library rail.

use super::SHELF_DEPTH_MAX;
use mareader_engine::library::{Action, Carry, Named};
use mareader_library::{
    Book, BookId, Format, Home, Item, Library, LinkId, LinkTo, ShelfId, natural,
};
use std::collections::BTreeSet;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Carried {
    /// The book a pane would open; none for a shelf.
    pub book: Option<BookId>,
    pub item: Item,
    pub title: String,
    /// The shelf its row stood on; none at the top level.
    pub from: Option<ShelfId>,
}

/// One visible row of the tree, in drawing order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Line {
    Shelf {
        id: ShelfId,
        name: String,
        depth: usize,
        open: bool,
        /// Books on it and under it.
        count: usize,
    },
    /// A book, or a link to one shown under its own name.
    Book {
        id: BookId,
        title: String,
        format: Format,
        depth: usize,
        missing: bool,
        /// The shelf the row stands on: a book may show on many.
        level: Option<ShelfId>,
        link: Option<LinkId>,
    },
}

impl Line {
    /// What a rename or a removal names: a link under its own name.
    pub fn named(&self) -> Named {
        match self {
            Line::Shelf { id, .. } => Named::Shelf(*id),
            Line::Book { link: Some(l), .. } => Named::Link(*l),
            Line::Book { id, .. } => Named::Book(*id),
        }
    }

    pub(super) fn item(&self) -> Item {
        match self.named() {
            Named::Shelf(id) => Item::Shelf(id),
            Named::Book(id) => Item::Book(id),
            Named::Link(id) => Item::Link(id),
        }
    }

    pub(super) fn name(&self) -> &str {
        match self {
            Line::Shelf { name, .. } => name,
            Line::Book { title, .. } => title,
        }
    }

    pub(super) fn depth(&self) -> usize {
        match self {
            Line::Shelf { depth, .. } | Line::Book { depth, .. } => *depth,
        }
    }

    /// Where it stands: a shelf in its parent, a book on its level.
    pub(super) fn level(&self, model: &Library) -> Option<ShelfId> {
        match self {
            Line::Shelf { id, .. } => model.shelf(*id).and_then(|s| model.parent_of(s)),
            Line::Book { level, .. } => *level,
        }
    }
}

/// Dropping `carried` on `target`; none if a no-op or a loop.
pub fn drop_action(
    model: &Library,
    carried: &Carried,
    target: Option<ShelfId>,
    keep: bool,
) -> Option<Action> {
    if let Item::Shelf(shelf) = carried.item
        && (carried.from == target || within(model, target, shelf))
    {
        return None;
    }
    let carry = Carry {
        items: vec![carried.item],
        from: carried.from,
    };
    carry.onto(target, keeps(carried, keep))
}

/// Whether Alt keeps a book on its shelf too: only a shelved book can.
pub(super) fn keeps(carried: &Carried, alt: bool) -> bool {
    alt && carried.from.is_some() && matches!(carried.item, Item::Book(_))
}

/// Whether `at` is `shelf` or somewhere inside it.
pub(super) fn within(model: &Library, mut at: Option<ShelfId>, shelf: ShelfId) -> bool {
    for _ in 0..=SHELF_DEPTH_MAX {
        match at {
            Some(id) if id == shelf => return true,
            Some(id) => at = model.shelf(id).and_then(|s| model.parent_of(s)),
            None => return false,
        }
    }
    false
}

/// Rows with `open` shelves expanded: shelves, then books, by name.
pub fn lines(model: &Library, open: &BTreeSet<ShelfId>, home: Home) -> Vec<Line> {
    let mut out = Vec::new();
    let shelved = model.shelved();
    let top: Vec<&Book> = match home {
        Home::Everything => model.books().collect(),
        Home::Unshelved => model.books().filter(|b| !shelved.contains(&b.id)).collect(),
    };
    push_level(model, None, top, 0, open, &mut out);
    out
}

fn push_level(
    model: &Library,
    shelf: Option<ShelfId>,
    books: Vec<&Book>,
    depth: usize,
    open: &BTreeSet<ShelfId>,
    out: &mut Vec<Line>,
) {
    if depth > SHELF_DEPTH_MAX {
        return;
    }
    for child in model.children(shelf) {
        let is_open = open.contains(&child.id);
        out.push(Line::Shelf {
            id: child.id,
            name: child.name.value.clone(),
            depth,
            open: is_open,
            count: count_under(model, child.id, depth),
        });
        if is_open {
            let books = model.shelf_books(child.id);
            push_level(model, Some(child.id), books, depth + 1, open, out);
        }
    }
    let line = |b: &Book, title: &str, link| Line::Book {
        id: b.id,
        title: title.to_owned(),
        format: b.format,
        depth,
        missing: b.missing(),
        level: shelf,
        link,
    };
    let mut rows: Vec<Line> = (books.into_iter())
        .map(|b| line(b, &b.title.value, None))
        .collect();
    // A link to a gone book, or to a shelf, has no row here.
    rows.extend(linked(model, shelf).map(|(l, b)| line(b, &l.name.value, Some(l.id))));
    rows.sort_by(|a, b| match (a, b) {
        (
            Line::Book {
                title: x, id: i, ..
            },
            Line::Book {
                title: y, id: j, ..
            },
        ) => natural(x, y).then(i.cmp(j)),
        _ => std::cmp::Ordering::Equal,
    });
    out.extend(rows);
}

/// The book links standing on `level`, with the books they open.
fn linked(
    model: &Library,
    level: Option<ShelfId>,
) -> impl Iterator<Item = (&mareader_library::Link, &Book)> {
    (model.links())
        .filter(move |l| l.level.value == level)
        .filter_map(|l| match l.target {
            LinkTo::Book(b) => Some((l, model.book(b)?)),
            LinkTo::Shelf(_) => None,
        })
}

/// Books on `shelf` and its shelves, each counted once, and links.
fn count_under(model: &Library, shelf: ShelfId, depth: usize) -> usize {
    let (mut seen, mut links) = (BTreeSet::new(), 0);
    let mut stack = vec![(shelf, depth)];
    while let Some((at, d)) = stack.pop() {
        seen.extend(model.shelf_books(at).into_iter().map(|b| b.id));
        links += linked(model, Some(at)).count();
        if d < SHELF_DEPTH_MAX {
            stack.extend(model.children(Some(at)).into_iter().map(|c| (c.id, d + 1)));
        }
    }
    seen.len() + links
}
