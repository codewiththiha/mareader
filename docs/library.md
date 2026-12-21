# Library

> **Index:** [`AGENTS.md`](../AGENTS.md) · [`Docs map`](README.md) · **Related:** [`sync.md`](sync.md) · [`study-mode.md`](study-mode.md) · [`assist.md`](assist.md) · [`architecture.md`](architecture.md)

> **Status:** implemented

User library for gathering, shelving, searching, watching, and resuming PDF,
EPUB, Markdown, and plain-text books (`crates/library` at L1, controller in
`crates/engine/src/library`, views in `crates/ui-egui/src/library/` and
`library_panel.rs`).

## Capabilities

1. **Gather books from anywhere:** Import copies into the managed store or read
   folders in place (optionally watched), cutting nested shelves ("rungs") per
   folder or filing into one shelf.
2. **Stay in sync with disk:** Watched folders rescan on launch and window focus;
   moved files are followed by content identity, vanished files flag as missing,
   and removed folder books record tombstones with one-click Restore.
3. **Organise & link:** Nested shelves, arranged fractional-key ordering or
   sorted views, drag-to-file/stack, lightweight book/shelf links, and
   independent twins ("Read separately").
4. **Find & resume:** Instant substring/fuzzy search with accent/ligature
   folding; reading positions and study marks belong to the book record and
   survive moves, renames, and relinks.
5. **Safe removal:** Managed store copies delete only when no remaining book
   record references them; disk folders read in place are never modified.

## Core model & SQLite store (`crates/library`, L1)

Filesystem operations sit behind a `Disk` trait so every library rule is unit
tested against an in-memory disk.

- **Content identity:** File size plus SHA-256 over the first and last `64 KiB`,
  paired with a `(path, size, mtime)` stamp cache so focus rescans skip
  re-hashing unchanged files.
- **Independent twins (`twin_of`):** "Read separately" creates a second
  `BookId` sharing the underlying file/cover facts while owning independent
  title, reading position, marks, and shelf memberships. Opening by path opens
  the primary record (`twin_of: None`).
- **Walk guards:** Filter formats/depth while walking, skip hidden/system
  directories and `~$` temp files, refuse symlinks, cap walks (`20,000` files /
  folders, `24` levels), and delete only canonicalised store paths.
- **Bundled SQLite (`library.sqlite`, WAL mode):** Opened on the library worker
  thread (in-memory fallback on `mareader-web`). Tables separate `meta` (clock,
  save sequence), `records` (synced stamped rows: books, shelves, memberships,
  links, reading state, marks, tombstones; see [`sync.md`](sync.md)), and
  `local` (machine paths, watched-folder ledgers). `Tracked` maps write only
  dirty keys in a single transaction; corrupted stores quarantine to
  `library.unreadable.sqlite`, and newer-schema files open read-only.

## Front-end surfaces (`crates/ui-egui`)

- **Library route (`crates/ui-egui/src/library/`):** Mixed home-screen grid and
  expandable tree list (`ScrollArea::show_rows`), living-grid spring drag
  physics, 2×2 cover plates on shelves, breadcrumb drop targets, multi-select
  action bar, search popup, and modal sheets (import folder, conflict queue,
  removal receipt, find-again, AI shelf plan).
- **Reader sidebar (`crates/ui-egui/src/library_panel.rs`):** Compact shelf/book
  tree with inline `F2` rename, drag-to-move/split-pane (up to 4 panes), `+`
  menu, and AI organizer controls without leaving the open book.

## Metadata embedded in book files

The book menu's **Write metadata to file…** reads the source file and edits the
fields that format can store. **Edit book details…** opens a separate app-owned
catalog editor and does not rewrite the source file.

What a format can carry is stated once, in `library::Embedded`
(`crates/library/src/file_meta.rs`), and the sheet obeys it:

| Format | Embedded | Writer |
|---|---|---|
| EPUB | `Full` — five `dc:` fields in the OPF | `epub::rewrite_metadata` |
| CBZ | `Partial` — title and author in `ComicInfo.xml` | `comic::rewrite` |
| PDF | `Partial` — `/Title` and `/Author` in the Info dictionary | `pdf::rewrite` |
| CB7, CBR | `None` — RAR refuses rather than pretend | none — muted |
| TXT, MD | `None` — the text *is* the file | **Convert to EPUB** |

The sheet gates on a **writer that exists**, not on the matrix alone
(`library::writable`), and it offers only the fields that writer can put in the
file (`library::carries`): a PDF or a comic shows Language, Publisher and
Description greyed, with one line saying where they have nowhere to go.

A PDF's edit is an **incremental update** (`crates/pdf/src/meta.rs`): the new
`/Info` object and a new cross-reference section are appended, `/Prev` points at
the old section, and every original byte stays where it was. So the pages cannot
be damaged by a write, the keys we do not own (`/Producer`, `/CreationDate`)
are copied across, the `/ID` is carried forward, and an encrypted document is
refused rather than half-written. A file whose newest section is a
cross-reference stream is read the same way as one with a plain table.

Text formats gain metadata one way — conversion (`BookAction::ConvertToEpub`).
The worker packs the text into a real EPUB 3 (`epub::convert`), writes it beside
the file, and repoints the book at it. A file under the library's store is the
library's own copy and is replaced; a file read in place is never touched, and
its EPUB sits next to it.

## App-owned catalog metadata

The library may also keep metadata that is not in the source file. This is a
separate record under the book's forward-compatible stamped `Extra` data
(`crates/library/src/catalog_metadata.rs`); it participates in ordinary library row
persistence and per-record merge. Old rows without it read as empty. The app-
owned fields include subtitle, series details, publisher, publication date,
language, ISBN/identifier, subjects, tags, description, and a cover URL, in
addition to the library title and author. The catalog is for app-owned fields
and must not be confused with the embedded-file editor above. Saving details
never rewrites the source file; users choose **Write metadata to file…** when
they explicitly want supported fields written into the book.

The catalog editor can search Open Library asynchronously on the library's
background worker. Search terms are title, author, ISBN, and language; the
bounded search returns up to five preview cards with deterministic confidence
scores. Selecting a card merges its non-empty fields into the draft. Temporary
per-field locks, plus **Lock All** / **Unlock All**, disable manual typing and
protect those fields from lookup merges; lock state and provider provenance
last only for the editing session and are not saved. Lookup errors leave the
draft intact. The desktop lookup sends these query terms to Open Library; it is
not available on the web build.

Packs ([`pack.md`](library/pack.md)) carry books with their marks, notes and AI answers.

## Detailed library sub-specs (`docs/library/`)

| Sub-document | Topics covered |
|---|---|
| [`library/ingestion-and-covers.md`](library/ingestion-and-covers.md) | Content identity edge cases, `.txt`/`.md` ingestion & live reload, cover extraction/caching, and reading records/resume |
| [`library/shelves-and-search.md`](library/shelves-and-search.md) | Grid/list/sort, watched folders & rescans, missing-book relink, shelves & breadcrumbs, selection/menus, search, and drops |
| [`library/home-and-grid.md`](library/home-and-grid.md) | Arranged fractional keys, living-grid drag physics, hover-to-stack shelves, multi-selection carries, and library/reader routes |
| [`library/ai-organizer.md`](library/ai-organizer.md) | Watched-folder rungs/tombstones/links/duplicates, AI shelf organizer workflow (pause/resume/undo), and sidebar rail management |
