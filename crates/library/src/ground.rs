//! Whose ground a shelf or book stands on, and which moves leave it.

use std::collections::BTreeMap;
use std::path::Path;

use crate::conflict::Level;
use crate::folder::{Folder, Mode, parent_key, rel_under};
use crate::id::{ContentId, FolderId, ShelfId};
use crate::shelves::{Shelf, ShelfKind};

/// The shelves by id, removed ones included; lookups skip those.
pub type Shelves = BTreeMap<ShelfId, Shelf>;

/// A chain of parents longer than this is a loop a merge left.
const DEPTH_MAX: usize = 64;

fn alive(shelves: &Shelves, id: ShelfId) -> Option<&Shelf> {
    shelves.get(&id).filter(|s| s.alive())
}

/// The shelves above `id`, nearest first; a loop ends the walk.
pub fn ancestors(shelves: &Shelves, id: ShelfId) -> Vec<ShelfId> {
    let mut out = Vec::new();
    let mut at = alive(shelves, id).and_then(|s| s.parent.value);
    while let Some(up) = at {
        if out.contains(&up) || up == id || out.len() >= DEPTH_MAX {
            break;
        }
        out.push(up);
        at = alive(shelves, up).and_then(|s| s.parent.value);
    }
    out
}

/// The shelves filed directly on a level.
pub fn children(shelves: &Shelves, level: Level) -> Vec<ShelfId> {
    shelves
        .values()
        .filter(|s| s.alive() && s.parent.value == level)
        .map(|s| s.id)
        .collect()
}

/// Everything below the roots, deepest last, never the roots themselves.
pub fn subtree(shelves: &Shelves, roots: &[ShelfId]) -> Vec<ShelfId> {
    let mut out: Vec<ShelfId> = Vec::new();
    let mut next: Vec<ShelfId> = roots.to_vec();
    while let Some(id) = next.pop() {
        for child in children(shelves, Some(id)) {
            if !roots.contains(&child) && !out.contains(&child) {
                out.push(child);
                next.push(child);
            }
        }
    }
    out
}

/// Whether a shelf may be filed on `into`: never itself or below itself.
pub fn can_nest(shelves: &Shelves, id: ShelfId, into: Level) -> bool {
    match into {
        None => true,
        Some(target) => target != id && !ancestors(shelves, target).contains(&id),
    }
}

/// The folder ground a shelf stands on: the rung a watch toggle writes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Seat {
    pub folder: FolderId,
    pub rung: String,
}

/// The tree a shelf stands in: its own rung, or a reader's shelf's nearest.
pub fn tree_of(shelves: &Shelves, folders: &[Folder], id: ShelfId) -> Option<Seat> {
    let shelf = alive(shelves, id)?;
    let seat = match &shelf.kind.value {
        ShelfKind::Rung { folder, key } => Seat {
            folder: *folder,
            rung: key.clone(),
        },
        // A departed shelf stands where the reader put it.
        ShelfKind::Departed => return None,
        ShelfKind::Own => ancestors(shelves, id)
            .into_iter()
            .filter_map(|up| alive(shelves, up))
            .take_while(|up| up.kind.value != ShelfKind::Departed)
            .find_map(|up| {
                up.kind.value.rung().map(|(folder, key)| Seat {
                    folder,
                    rung: key.to_string(),
                })
            })?,
    };
    folders.iter().any(|f| f.id == seat.folder).then_some(seat)
}

/// [`tree_of`], for trees read in place only: where watching is asked.
pub fn seat_of(shelves: &Shelves, folders: &[Folder], id: ShelfId) -> Option<Seat> {
    let seat = tree_of(shelves, folders, id)?;
    let folder = folders.iter().find(|f| f.id == seat.folder)?;
    folder.mode().in_place().then_some(seat)
}

/// How a shelf's books are held; `None` for a shelf no folder owns.
pub fn mode_of(shelves: &Shelves, folders: &[Folder], id: ShelfId) -> Option<Mode> {
    if alive(shelves, id)?.kind.value == ShelfKind::Departed {
        return Some(Mode::Copy);
    }
    let seat = tree_of(shelves, folders, id)?;
    folders
        .iter()
        .find(|f| f.id == seat.folder)
        .map(Folder::mode)
}

/// Whether the tree watches the rung this shelf stands on.
pub fn shelf_tracked(shelves: &Shelves, folders: &[Folder], id: ShelfId) -> bool {
    seat_of(shelves, folders, id).is_some_and(|seat| {
        folders
            .iter()
            .find(|f| f.id == seat.folder)
            .is_some_and(|f| f.tracks_rung(&seat.rung))
    })
}

/// Whether a book read in place, moving to `to`, must become a copy.
pub fn converts_on_move(folders: &[Folder], content: ContentId, path: &Path, to: Level) -> bool {
    let placing: Vec<&Folder> = folders
        .iter()
        .filter(|f| f.mode().in_place() && f.placed.contains(&content))
        .collect();
    if placing.is_empty() {
        return false;
    }
    match to {
        None => true,
        Some(to) => !placing.iter().any(|f| f.rungs_for(path).0 == Some(to)),
    }
}

/// Whether moving a rung onto `to` takes it off its tree's seat.
pub fn departs_on_move(shelves: &Shelves, folders: &[Folder], id: ShelfId, to: Level) -> bool {
    let Some(shelf) = alive(shelves, id) else {
        return false;
    };
    let Some((folder, key)) = shelf.kind.value.rung() else {
        return false;
    };
    let Some(folder) = folders
        .iter()
        .find(|f| f.id == folder && f.mode().in_place())
    else {
        return false;
    };
    // A reorder on the current seat is the folder's own business.
    if shelf.parent.value == to {
        return false;
    }
    let seat = parent_key(key).and_then(|rung| folder.shelf_map.get(rung).copied());
    seat != to
}

/// Split shelf moves into those that land and those that ask first.
pub fn departing_moves(
    shelves: &Shelves,
    folders: &[Folder],
    ids: &[ShelfId],
    to: Level,
) -> (Vec<ShelfId>, Vec<ShelfId>) {
    let (departing, clean): (Vec<ShelfId>, Vec<ShelfId>) = ids
        .iter()
        .partition(|id| departs_on_move(shelves, folders, **id, to));
    // A departing shelf inside another departing one rides with it.
    let riders: Vec<ShelfId> = departing
        .iter()
        .filter(|id| {
            ancestors(shelves, **id)
                .iter()
                .any(|up| departing.contains(up))
        })
        .copied()
        .collect();
    let departing = departing
        .into_iter()
        .filter(|id| !riders.contains(id))
        .collect();
    (clean, departing)
}

/// The folder, rung and standing shelf that answer for a directory.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Coverage {
    pub folder: FolderId,
    pub rel: String,
    pub shelf: ShelfId,
}

fn standing(shelves: &Shelves, folder: &Folder, rel: &str) -> Option<ShelfId> {
    folder
        .shelf_map
        .get(rel)
        .copied()
        .filter(|id| alive(shelves, *id).is_some())
}

/// The standing shelf a tree read in place holds for `dir`; a root wins.
pub fn covering(shelves: &Shelves, folders: &[Folder], dir: &Path) -> Option<Coverage> {
    let mut rung = None;
    for folder in folders.iter().filter(|f| f.mode().in_place()) {
        let Some(rel) = rel_under(dir, &folder.root) else {
            continue;
        };
        let Some(shelf) = standing(shelves, folder, &rel) else {
            continue;
        };
        let coverage = Coverage {
            folder: folder.id,
            rel,
            shelf,
        };
        if coverage.rel.is_empty() {
            return Some(coverage);
        }
        rung.get_or_insert(coverage);
    }
    rung
}

/// The deepest standing tree `dir` belongs to without a rung of its own.
pub fn family(shelves: &Shelves, folders: &[Folder], dir: &Path) -> Option<(FolderId, String)> {
    folders
        .iter()
        .filter(|f| f.mode().in_place() && standing(shelves, f, "").is_some())
        .filter_map(|f| {
            rel_under(dir, &f.root)
                .filter(|rel| !rel.is_empty())
                .map(|rel| (f, rel))
        })
        .max_by_key(|(_, rel)| rel.len())
        .and_then(|(f, rel)| standing(shelves, f, &rel).is_none().then_some((f.id, rel)))
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use crate::clock::{Field, NEVER};
    use crate::extra::Extra;
    use crate::folder::{Folder, Mode, Options};
    use crate::ground::{
        Coverage, Seat, Shelves, ancestors, can_nest, converts_on_move, covering, departing_moves,
        departs_on_move, family, mode_of, seat_of, shelf_tracked, subtree, tree_of,
    };
    use crate::id::{ContentId, FolderId, ShelfId};
    use crate::shelves::{Shelf, ShelfKind};

    fn s(n: u128) -> ShelfId {
        ShelfId(n)
    }

    fn shelf(n: u128, parent: Option<u128>, kind: ShelfKind) -> Shelf {
        Shelf {
            id: s(n),
            name: Field::new(format!("S{n}"), NEVER),
            parent: Field::new(parent.map(s), NEVER),
            from: None,
            added: 0,
            key: Field::default(),
            kind: Field::new(kind, NEVER),
            moved: Field::default(),
            removed: None,
            restored: None,
            extra: Extra::default(),
        }
    }

    fn rung(key: &str) -> ShelfKind {
        ShelfKind::Rung {
            folder: FolderId(1),
            key: key.into(),
        }
    }

    fn map(list: Vec<Shelf>) -> Shelves {
        list.into_iter().map(|sh| (sh.id, sh)).collect()
    }

    /// `/books`: root 1, rungs a (2) and a/b (3), own 4 in a.
    fn books(mode: Mode) -> (Shelves, Vec<Folder>) {
        let mut opts = Options::default();
        opts.set_mode(mode);
        let mut f = Folder::new(FolderId(1), PathBuf::from("/books"), opts, 0);
        f.shelf_map.insert(String::new(), s(1));
        f.shelf_map.insert("a".into(), s(2));
        f.shelf_map.insert("a/b".into(), s(3));
        f.placed.insert(ContentId(7));
        let shelves = map(vec![
            shelf(1, None, rung("")),
            shelf(2, Some(1), rung("a")),
            shelf(3, Some(2), rung("a/b")),
            shelf(4, Some(2), ShelfKind::Own),
            shelf(5, None, ShelfKind::Own),
            shelf(6, Some(2), ShelfKind::Departed),
            shelf(7, Some(6), ShelfKind::Own),
        ]);
        (shelves, vec![f])
    }

    #[test]
    fn the_way_out_of_a_shelf_is_the_chain_above_it() {
        let (sh, _) = books(Mode::InPlace);
        assert_eq!(ancestors(&sh, s(3)), vec![s(2), s(1)]);
        assert!(ancestors(&sh, s(1)).is_empty());
        let mut looped = sh.clone();
        if let Some(top) = looped.get_mut(&s(1)) {
            top.parent.value = Some(s(3));
        }
        assert_eq!(ancestors(&looped, s(3)).len(), 2, "a loop ends the walk");
    }

    #[test]
    fn a_shelf_cannot_be_filed_inside_itself_or_its_own_children() {
        let (sh, _) = books(Mode::InPlace);
        assert!(!can_nest(&sh, s(2), Some(s(2))));
        assert!(!can_nest(&sh, s(2), Some(s(3))));
        assert!(can_nest(&sh, s(3), Some(s(5))));
        assert!(can_nest(&sh, s(3), None));
    }

    #[test]
    fn the_subtree_is_everything_below_and_never_the_root_itself() {
        let (sh, _) = books(Mode::InPlace);
        let mut below = subtree(&sh, &[s(2)]);
        below.sort();
        assert_eq!(below, vec![s(3), s(4), s(6), s(7)]);
    }

    #[test]
    fn a_shelf_the_reader_made_answers_for_the_tree_it_stands_inside() {
        let (sh, f) = books(Mode::InPlace);
        let seat = |folder, rung: &str| Seat {
            folder,
            rung: rung.into(),
        };
        assert_eq!(tree_of(&sh, &f, s(3)), Some(seat(FolderId(1), "a/b")));
        assert_eq!(tree_of(&sh, &f, s(4)), Some(seat(FolderId(1), "a")));
        assert_eq!(tree_of(&sh, &f, s(5)), None, "the reader's own ground");
        assert_eq!(
            tree_of(&sh, &f, s(6)),
            None,
            "a departed shelf answers no tree"
        );
        assert_eq!(tree_of(&sh, &f, s(7)), None, "nor does a shelf inside one");
    }

    #[test]
    fn a_copying_tree_gives_the_badge_but_no_seat() {
        let (sh, f) = books(Mode::Copy);
        assert_eq!(seat_of(&sh, &f, s(2)), None);
        assert_eq!(mode_of(&sh, &f, s(2)), Some(Mode::Copy));
        assert_eq!(
            mode_of(&sh, &f, s(6)),
            Some(Mode::Copy),
            "a departed shelf is copies"
        );
        assert_eq!(mode_of(&sh, &f, s(5)), None);
    }

    #[test]
    fn a_watch_dot_is_the_rungs_answer_not_the_trees() {
        let (sh, mut f) = books(Mode::InPlace);
        f[0].set_tracking("a/b", true);
        assert!(shelf_tracked(&sh, &f, s(3)));
        assert!(!shelf_tracked(&sh, &f, s(2)));
        assert!(!shelf_tracked(&sh, &f, s(5)));
    }

    #[test]
    fn only_a_linked_book_of_a_reading_folder_owes_the_copy() {
        let (_, f) = books(Mode::InPlace);
        let path = Path::new("/books/a/x.pdf");
        let content = ContentId(7);
        assert!(
            !converts_on_move(&f, content, path, Some(s(2))),
            "its own rung"
        );
        assert!(
            converts_on_move(&f, content, path, Some(s(3))),
            "another rung departs"
        );
        assert!(converts_on_move(&f, content, path, Some(s(5))));
        assert!(
            converts_on_move(&f, content, path, None),
            "the top level is nobody's ground"
        );
        assert!(
            !converts_on_move(&f, ContentId(9), path, None),
            "a book it never placed"
        );
        let (_, copies) = books(Mode::Copy);
        assert!(!converts_on_move(&copies, content, path, None));
    }

    #[test]
    fn a_rung_of_a_reading_folder_departs_whatever_it_leaves_for() {
        let (sh, f) = books(Mode::InPlace);
        assert!(
            !departs_on_move(&sh, &f, s(3), Some(s(2))),
            "a reorder on its seat"
        );
        assert!(departs_on_move(&sh, &f, s(3), Some(s(5))));
        assert!(departs_on_move(&sh, &f, s(3), None));
        assert!(
            !departs_on_move(&sh, &f, s(4), None),
            "the reader's own shelf moves freely"
        );
        let (sh, copies) = books(Mode::Copy);
        assert!(
            !departs_on_move(&sh, &copies, s(3), None),
            "a copying folder's too"
        );
    }

    #[test]
    fn a_return_to_its_seat_copies_nothing() {
        let (mut sh, f) = books(Mode::InPlace);
        if let Some(b) = sh.get_mut(&s(3)) {
            b.parent.value = Some(s(5));
        }
        assert!(!departs_on_move(&sh, &f, s(3), Some(s(2))), "back home");
    }

    #[test]
    fn a_departing_shelf_inside_another_departing_one_rides_with_it() {
        let (sh, f) = books(Mode::InPlace);
        let (clean, departing) = departing_moves(&sh, &f, &[s(2), s(3), s(4)], Some(s(5)));
        assert_eq!(clean, vec![s(4)]);
        assert_eq!(departing, vec![s(2)], "3 rides inside 2");
    }

    #[test]
    fn a_tree_covers_its_own_root_and_a_rung_inside_it() {
        let (sh, f) = books(Mode::InPlace);
        assert_eq!(
            covering(&sh, &f, Path::new("/books/a")),
            Some(Coverage {
                folder: FolderId(1),
                rel: "a".into(),
                shelf: s(2),
            })
        );
        assert_eq!(covering(&sh, &f, Path::new("/books/z")), None);
        let (sh, copies) = books(Mode::Copy);
        assert_eq!(
            covering(&sh, &copies, Path::new("/books")),
            None,
            "a copying tree covers nothing"
        );
    }

    #[test]
    fn the_family_is_the_deepest_tree_whose_rung_for_the_ground_is_free() {
        let (sh, f) = books(Mode::InPlace);
        assert_eq!(
            family(&sh, &f, Path::new("/books/a/c")),
            Some((FolderId(1), "a/c".into()))
        );
        assert_eq!(
            family(&sh, &f, Path::new("/books/a")),
            None,
            "a standing rung"
        );
        let mut gone = sh.clone();
        gone.remove(&s(1));
        assert_eq!(
            family(&gone, &f, Path::new("/books/a/c")),
            None,
            "a taken-out root leaves no family behind it"
        );
    }
}
