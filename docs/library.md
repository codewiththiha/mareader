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

## Detailed library sub-specs (`docs/library/`)

| Sub-document | Topics covered |
|---|---|
| [`library/ingestion-and-covers.md`](library/ingestion-and-covers.md) | Content identity edge cases, `.txt`/`.md` ingestion & live reload, cover extraction/caching, and reading records/resume |
| [`library/shelves-and-search.md`](library/shelves-and-search.md) | Grid/list/sort, watched folders & rescans, missing-book relink, shelves & breadcrumbs, selection/menus, search, and drops |
| [`library/home-and-grid.md`](library/home-and-grid.md) | Arranged fractional keys, living-grid drag physics, hover-to-stack shelves, multi-selection carries, and library/reader routes |
| [`library/ai-organizer.md`](library/ai-organizer.md) | Watched-folder rungs/tombstones/links/duplicates, AI shelf organizer workflow (pause/resume/undo), and sidebar rail management |
