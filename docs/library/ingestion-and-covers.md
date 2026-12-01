# Library Ingestion, Identity, Covers, and Resume

> **Index:** [`AGENTS.md`](../../AGENTS.md) · [`Docs map`](../README.md) · **Parent:** [`docs/library.md`](../library.md) · **Related:** [`shelves-and-search.md`](shelves-and-search.md) · [`../sync.md`](../sync.md) · [`../epub.md`](../epub.md)

## Identity and naming edge cases (2026-10-15)

- **Text is hashed whole.** Head and tail suffice for PDF and EPUB, whose
  tails (the xref, the zip's directory with each entry's CRC) change with
  any edit. A same-length typo fix in the middle of a Markdown note
  changes neither end, so `.txt` and `.md` (64 MiB at most) hash
  entirely.
- **Metadata never decides identity.** Generic PDF titles ("Microsoft Word
  - Document1", "PowerPoint Presentation", "untitled") would merge
  unrelated files; only content does.
- **Display title.** The document's title, unless it is empty, generic or
  just the file name; then the file name, without a copy mark: `book
  (1).pdf` shows as `book`.
- **A source file edited in place** (a Markdown note, a re-saved PDF) is
  the same book with new content: it keeps its id, position, marks and
  shelves. A source path is the user's own file. Store copies never
  change.
- **A newer version imported** (a re-downloaded or re-exported book) is new
  content. When its title, author and format match a book, the import
  sheet offers "Replace": the book keeps its id, shelves and marks, and its
  position clamps to the new length. One book, last import wins.
- **Hash races.** Two imports of one content in a single batch, or a scan
  and a drop at once, meet in one lookup by content id inside the
  operation, so they make one book.

## Text files in the library (2026-10-15, corrected 2026-10-25)

Markdown and plain text open by converting to an EPUB in memory on the
session's workers (`docs/epub.md` section Text files as EPUBs). Conversion is
cheap and byte-for-byte repeatable, so the library keeps only the source:
no EPUB is written, and every open converts afresh, so a better converter
reaches old books too.

- **Read in place.** The library holds the file's path; an edit to it is
  the same book with new content (section Identity and naming edge cases).
- **Live reload (2026-10-25).** An open book saved elsewhere, in any
  format, reloads within about two seconds where it is read
  (`docs/architecture.md` section Threads and resources). Store copies never
  change, so only files read in place ever do.
- **Store copies** are the source file in `files/<content>/<name>`. A
  Markdown file's local pictures come with it (`disk::copy_beside`), so the
  copy shows them even once the original is gone. Paths inside the file's
  folder keep their place; the rest are kept inside it under a stand-in
  (`../a.png` as `^/a.png`, `/x/b.png` as `^root/x/b.png`), which the
  copy looks for when the real path isn't there. The copied note itself is
  untouched, so its content id holds. Deleting the copy deletes its folder,
  pictures and all.
- **Titles and covers** convert the file too: `describe` without its
  pictures, `cover` with them.

## Covers in detail (2026-10-15)

mareader made covers for PDFs only, keyed by path (a move re-rendered
them), held as data URLs and capped at 60. mareader2 covers every format,
keyed by content:

- **Where the art comes from.**
  - PDF: the first page, rendered at cover size on a worker, apart from the
    page cache.
  - EPUB: the manifest's `cover-image`, then EPUB 2's `meta name="cover"`,
    then the first picture of the first chapter, as the reader places it.
  - Markdown: the front matter's `cover`, then its first picture.
  - Plain text and books without art: a drawn cover, the title and author
    on a card tinted from the theme. Painted by egui, so it follows the
    theme instantly and costs no file.
- **The cached file:** `<cache>/covers/v<N>/<content-id>.jpg` (or `.png`
  when the art has transparency), long edge 512 px, never upscaled.
  - Written atomically, temp then rename.
  - Bumping `N` when rendering changes rebuilds every cover; the old
    directory is deleted at launch.
  - Twins share one cover, and a moved file keeps it.
- **Failures.** Undecodable art writes nothing; the content is remembered
  as failed until the next launch, and shows the drawn cover.
- **Loading in egui.** `ScrollArea::show_rows` names the visible rows, so
  no observer is needed.
  - The visible rows are requested first, then a screen above and below.
    Rows scrolled away are dropped from the queue by a generation number.
  - Workers decode to a `ColorImage` at the card's pixel size
    (`pixels_per_point`); the UI uploads a few per frame, so a fast scroll
    never stalls a frame.
  - Textures sit in an LRU keyed by content id with a byte budget; the
    drawn cover shows until the art arrives, then fades in unless
    Animations are off.
- **A cover the user picks** (later) is user data: it lives in the data
  directory, not the cache, and syncs.

## Ready for sync (2026-10-15)

Sync is optional future work (`docs/sync.md`), with its groundwork already
built into the library schema so no library needs migrating later: ids nobody
else mints, a hybrid-clock stamp on each synced field, tombstones instead of
deletion, sort keys for manual order, and synced facts kept apart from a
machine's own (`docs/sync.md` section Library groundwork).

## Records and resume (2026-10-15)

What the first slice built, and where it stops short of the model above.

- **Opened files are books.** Every file a pane opens (dialog, drop, the
  system, launch) is measured on the library's worker and recorded with a
  third origin, `Opened`: read where it is, never moved or deleted. Sources
  and the store arrive with their slices. Samples and other in-memory
  documents have no file, so they are not recorded.
- **Recording an open.** The book already at that path, while its content
  matches, is the one opened: a kept second copy stays its own book. Next,
  the book holding that content takes the path as its newest location (a
  move). Failing that, the book at that path takes the new content (an edit
  in place). Failing all, a new book is made, and a removed book of that
  content comes back. A path belongs to one book; the book that held it
  loses it.
- **Opening a copy keeps it a copy.** A path the book holds as a store copy
  stays `Store`, with the file it came from; only other paths are `Opened`.
  Before 2026-10-25 an open marked the copy `Opened`, so the AI skipped it
  and removing left its file. Loading turns any `Opened` location shaped
  like a copy (`files/<content>/<name>`) back into `Store`.
- **Positions** are the page, the page count then, and a book's block
  anchor, recorded each frame but written only when they change. Opening a
  known file without a page asks the library, so any open resumes. Opens
  that come before the library has loaded wait for it.
- **Measuring.** SHA-256 of the size and, for PDF and EPUB, 64 KiB from each
  end; text, and anything up to 128 KiB, is hashed whole. The first 16
  bytes are the content id.
- **Files.** `library.json` is `{ schema, clock, books }`;
  `state/<id>.json` is `{ schema, book, state }`. Each field carries its
  stamp. Writes leave at most every half second, and on exit.
- **Failure.** A `library.json` from a newer schema is not written to; the
  library lives in memory and says so. An unreadable one is renamed to
  `library.unreadable.json` and the library starts empty. An unreadable or
  orphaned state file is skipped. Each location is checked when the library
  loads; a book with none left shows as missing and says so when clicked.
- **The page.** The title bar's Library button swaps the panes for a list,
  last opened first: format, title, page and progress, and when it was last
  opened. Escape goes back if something is open; any open does too.
- **Not yet.** No `Disk` trait: the pure rules take what they need (the
  existence check is a closure) and `disk` does the rest. Authors, covers,
  the character offset for converted books, and following a file that
  moved while the app was closed all wait for later slices.
