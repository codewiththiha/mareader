//! What a pack carries: which books, how many files, and what else goes along.

use std::collections::BTreeMap;
use std::path::PathBuf;

use mareader_backup::{Extras, PackBook};
use mareader_library::{BookId, Library, free_name, stem};

/// What the reader ticked to carry along with the files themselves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Wanted {
    pub marks: bool,
    pub ai: bool,
    pub place: bool,
}

impl Wanted {
    /// Everything a pack can hold.
    pub const ALL: Self = Self {
        marks: true,
        ai: true,
        place: true,
    };
    /// The books alone: their files and names, nothing the reader added.
    pub const BOOKS: Self = Self {
        marks: false,
        ai: false,
        place: false,
    };

    /// Whether anything beyond the files was asked for.
    pub fn adds(self) -> bool {
        self.marks || self.ai || self.place
    }
}

/// Whether the reader gets one pack or one each.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    /// One pack holding everything picked.
    Single,
    /// A pack for each book.
    PerBook,
}

impl Shape {
    pub const ALL: [Self; 2] = [Self::Single, Self::PerBook];

    pub fn label(self) -> &'static str {
        match self {
            Self::Single => "One pack",
            Self::PerBook => "A pack for each book",
        }
    }

    /// How the shape reads when the export writes folders of files.
    pub fn folder_label(self) -> &'static str {
        match self {
            Self::Single => "One folder",
            Self::PerBook => "Books only",
        }
    }
}

/// What to do when two copies would write onto one name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClashRule {
    /// The first keeps its name; the rest take `_1`, `_2`, and so on.
    Rename,
    /// One copy per name; the rest stay behind.
    KeepOne,
    /// Every copy writes; the last one stands.
    Replace,
}

/// Names two or more copies would write over, with how many want each.
///
/// Keys read as they land under the chosen folder. Only copies of one
/// run count; whatever waits in the folder already is replaced.
pub fn clashes(shape: Shape, native: bool, rows: &[PackBook]) -> Vec<(String, usize)> {
    if !native {
        return Vec::new();
    }
    let mut counted: BTreeMap<String, usize> = BTreeMap::new();
    let mut note = |key: String| *counted.entry(key).or_default() += 1;
    match shape {
        Shape::Single => {
            let base = match rows {
                [one] => base_name(one),
                _ => "Library".to_owned(),
            };
            for row in rows {
                let shelfed: Vec<&str> = match row.shelves.is_empty() {
                    true => vec![""],
                    false => row.shelves.iter().map(String::as_str).collect(),
                };
                for shelf in shelfed {
                    let key = match shelf.is_empty() {
                        true => format!("{base}/{}", row.file),
                        false => format!("{base}/{shelf}/{}", row.file),
                    };
                    note(key);
                }
            }
        }
        Shape::PerBook => {
            for row in rows {
                note(row.file.clone());
            }
        }
    }
    counted.into_iter().filter(|(_, n)| *n > 1).collect()
}

/// What a book says it is, as a sheet writes it into the file itself.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Fields {
    pub title: Option<String>,
    pub author: Option<String>,
    pub language: Option<String>,
    pub publisher: Option<String>,
    pub description: Option<String>,
}

impl Fields {
    /// Whether the sheet asked for anything at all.
    pub fn empty(&self) -> bool {
        let parts = [
            &self.title,
            &self.author,
            &self.language,
            &self.publisher,
            &self.description,
        ];
        parts.iter().all(|part| part.is_none())
    }
}

/// How long a pack's row waits for its book to land, in milliseconds.
pub const LAND_WAIT_MS: u64 = 30_000;

/// A pack's row, waiting for the book it names to appear in the library.
#[derive(Clone, Debug)]
pub struct Carried {
    pub row: PackBook,
    /// When to give up waiting, in wall milliseconds.
    pub until: u64,
}

/// A book's row for a pack, and the file to read into it.
///
/// `None` when the book is gone or has no file to pack.
pub fn out_for(model: &Library, id: BookId, wanted: Wanted) -> Option<(PackBook, PathBuf)> {
    let book = model.book(id)?;
    let path = book.path()?.to_owned();
    let extra = extras_of(model, id, wanted);
    let title = book.title.value.trim();
    let row = PackBook {
        content: book.content,
        format: book.format,
        title: (!title.is_empty()).then(|| title.to_owned()),
        author: book.author.value.clone(),
        // Shelves are a later slice; the file and its data matter first.
        shelves: Vec::new(),
        file: path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default(),
        size: 0,
        extras: extra,
    };
    Some((row, path))
}

/// Everything the reader added to `id`, as far as `wanted` asks for it.
fn extras_of(model: &Library, id: BookId, wanted: Wanted) -> Option<Extras> {
    if !wanted.adds() {
        return None;
    }
    let mut extras = Extras::default();
    if wanted.marks {
        extras.marks = model.marks(id).into_iter().cloned().collect();
    }
    if wanted.ai {
        extras.ai_pages = model.ai_pages(id).into_iter().cloned().collect();
        extras.ai_selections = model.ai_selections(id).into_iter().cloned().collect();
    }
    if wanted.place {
        extras.place = model.position(id);
    }
    (!extras.is_empty()).then_some(extras)
}

/// The outputs to write: each one's name and the rows it carries.
pub fn plan(shape: Shape, native: bool, rows: &[PackBook]) -> Vec<(String, Vec<usize>)> {
    // A native export names folders; a pack takes its extension.
    let named = |base: String| match native {
        true => base,
        false => format!("{base}.mrbk"),
    };
    match shape {
        Shape::Single => {
            let base = match rows {
                [one] => base_name(one),
                _ => "Library".to_owned(),
            };
            vec![(named(base), (0..rows.len()).collect())]
        }
        Shape::PerBook if native => {
            // Books only: no folder stands between the books and the target.
            vec![(String::new(), (0..rows.len()).collect())]
        }
        Shape::PerBook => {
            let mut taken: Vec<String> = Vec::with_capacity(rows.len());
            let mut out = Vec::with_capacity(rows.len());
            for (index, row) in rows.iter().enumerate() {
                // `Dune`, then `Dune_1`, as a level names copies.
                let name = free_name(&base_name(row), taken.iter().map(String::as_str));
                taken.push(name.clone());
                out.push((named(name), vec![index]));
            }
            out
        }
    }
}

/// A row's file stem: its title, or the file's own name without its extension.
fn base_name(row: &PackBook) -> String {
    match row.title.as_deref() {
        Some(title) => pack_stem(title),
        None => pack_stem(&stem(std::path::Path::new(&row.file))),
    }
}

/// A pack's stem: the text with anything a path would mind taken out.
fn pack_stem(text: &str) -> String {
    let bad = |c: char| c.is_control() || "/\\:*?\"<>|".contains(c);
    let cleaned: String = text.chars().map(|c| if bad(c) { ' ' } else { c }).collect();
    let trimmed = cleaned.trim().trim_matches('.');
    match trimmed.is_empty() {
        true => "Library".to_owned(),
        false => trimmed.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::{Shape, Wanted, pack_stem, plan};
    use mareader_backup::PackBook;
    use mareader_library::{ContentId, Format};

    fn row(title: Option<&str>, file: &str) -> PackBook {
        PackBook {
            content: ContentId(1),
            format: Format::Epub,
            title: title.map(str::to_owned),
            author: None,
            shelves: Vec::new(),
            file: file.to_owned(),
            size: 0,
            extras: None,
        }
    }

    #[test]
    fn one_pack_is_named_after_the_book_or_the_library() {
        let one = plan(Shape::Single, false, &[row(Some("Dune"), "Dune.epub")]);
        assert_eq!(one, vec![("Dune.mrbk".to_owned(), vec![0])]);
        let two = plan(
            Shape::Single,
            false,
            &[row(Some("Dune"), "Dune.epub"), row(None, "Hyperion.epub")],
        );
        assert_eq!(two, vec![("Library.mrbk".to_owned(), vec![0, 1])]);
        let folder = plan(Shape::Single, true, &[row(Some("Dune"), "Dune.epub")]);
        assert_eq!(folder, vec![("Dune".to_owned(), vec![0])]);
    }

    #[test]
    fn a_pack_each_never_collides_and_counts_like_a_level() {
        let rows = [
            row(Some("Dune"), "a.epub"),
            row(Some("Dune"), "b.epub"),
            row(None, "Hyperion.epub"),
        ];
        let each = plan(Shape::PerBook, false, &rows);
        let names: Vec<&str> = each.iter().map(|(name, _)| name.as_str()).collect();
        assert_eq!(names, vec!["Dune.mrbk", "Dune_1.mrbk", "Hyperion.mrbk"]);
        assert_eq!(
            each.iter().map(|(_, at)| at.clone()).collect::<Vec<_>>(),
            vec![vec![0], vec![1], vec![2]]
        );
    }

    #[test]
    fn books_only_plans_one_flat_group() {
        let rows = [row(Some("Dune"), "a.epub"), row(Some("Dune"), "b.epub")];
        assert_eq!(
            plan(Shape::PerBook, true, &rows),
            vec![(String::new(), vec![0, 1])]
        );
    }

    #[test]
    fn shared_names_only_clash_inside_one_run() {
        use super::clashes;
        let mut one = row(Some("One"), "one.epub");
        one.shelves = vec!["New shelf".to_owned()];
        let mut two = row(Some("One"), "one.epub");
        two.shelves = vec!["Fiction".to_owned()];
        // Separate shelf folders keep the same names apart.
        assert!(clashes(Shape::Single, true, &[one.clone(), two.clone()]).is_empty());
        // Books only lands them on one name.
        assert_eq!(
            clashes(Shape::PerBook, true, &[one.clone(), two.clone()]),
            vec![("one.epub".to_owned(), 2)]
        );
        // One shelf twice over shares its folder, and so clashes there.
        assert_eq!(
            clashes(Shape::Single, true, &[one.clone(), one.clone()]),
            vec![("Library/New shelf/one.epub".to_owned(), 2)]
        );
        // Two shelves of one book are two copies in two folders.
        assert!(clashes(Shape::Single, true, &[one]).is_empty());
        // Packs name their own files, counting copies like a level.
        assert!(
            clashes(
                Shape::PerBook,
                false,
                &[row(None, "one.epub"), row(None, "one.epub")]
            )
            .is_empty()
        );
    }

    #[test]
    fn names_lose_what_a_path_would_mind() {
        assert_eq!(pack_stem("a/b:c*d"), "a b c d");
        assert_eq!(pack_stem("  ..Dune.. "), "Dune");
        assert_eq!(pack_stem("   "), "Library");
        assert_eq!(pack_stem("Dune"), "Dune");
    }

    #[test]
    fn wanted_says_whether_it_carries_more_than_files() {
        assert!(!Wanted::BOOKS.adds());
        assert!(Wanted::ALL.adds());
        assert!(
            Wanted {
                marks: true,
                ..Wanted::BOOKS
            }
            .adds()
        );
    }
}
