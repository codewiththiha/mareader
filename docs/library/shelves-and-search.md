# Library Views, Folders, Shelves, Selection, and Search

> **Index:** [`AGENTS.md`](../../AGENTS.md) · [`Docs map`](../README.md) · **Parent:** [`docs/library.md`](../library.md) · **Related:** [`ingestion-and-covers.md`](ingestion-and-covers.md) · [`home-and-grid.md`](home-and-grid.md) · [`../search.md`](../search.md)

## Grid, list, sort and covers (2026-10-15)

- **View.** `mareader_library::View` keeps the layout, the pinned columns
  (none is Auto), the cover fit and the sort, inside the settings as
  `library`. An older settings file without it loads the defaults: grid,
  Auto, Fit, last read newest first. The View options menu (in the title
  bar, section Routes) changes each at once and stays open to chain changes.
- **Sort.** Last read, title, author or date added, either way. A new key
  starts in its natural direction (names A–Z, dates newest first). Names
  compare ignoring case, with digit runs as numbers, so Volume 2 comes
  before Volume 10 and `007` equals `7`. A blank author sorts last both
  ways. Ties fall to the title, then the book id, so the order never jumps.
- **Grid.** Auto fits as many 150 pt cards as the width allows, 2 to 10;
  a pinned count shares the width. Each card is an A4 cover box, the title,
  the author (else the page reached), and a progress line. A book with
  notes or studied words adds "3 notes · 12 words" under them: each part
  opens Space's Notes or Vocabs on that book alone, other filters let go.
  The counts are Space's own (`space::tally`). Fit shows the
  whole cover bottom-aligned; Crop fills the box. Covers shaped past 0.55
  to 1.8 are trimmed to it. Rows are virtual (`show_rows`).
- **List.** The rows gain a thumbnail; the format joins the detail line.
  The same counts sit on the right, under the time last opened.
  A missing row fades its time too, and the header lines up with the rows.
- **Authors.** An EPUB's first non-blank `dc:creator`, or a PDF's
  `/Author`, fills a book's author when it has none; a later open never
  overwrites it, so a reader's own edit will stand.
- **Covers** follow the section above. The session's `cover` reads the
  art: a PDF's first page; an EPUB's declared cover, else a picture among
  the first four blocks of its opening chapter; text and Markdown are
  converted first. One `covers` thread takes the first still-wanted ask;
  each frame replaces the asks (shown, then a screen below, then above).
  Results keep as JPEG (opaque) or PNG at 512 px in
  `<cache>/covers/v1/<content-id>`, written atomically; other versions'
  folders are deleted. The cache is the platform's (`~/Library/Caches`,
  `$XDG_CACHE_HOME` or `~/.cache`, `%LOCALAPPDATA%`), and tests have none.
  Four textures upload per frame within a 64 MiB budget, least recently
  shown dropped first; each fades in unless Animations are off. A book
  without art gets a drawn cover: a cloth binding in a steady per-book
  tone, its initial and format (`docs/design.md`, Book covers).
- **Title bar.** The library keeps its own pin (on by default), set from
  the bar's Pin alone, as mareader's.
- **Not yet.** Manual order arrives with shelves. A cover that failed is
  retried only after a relaunch.

## Folders read in place (2026-10-15)

- **Adding.** Folders (beside Open…, and on the empty page) adds a folder
  through the system dialog. Its books are read where they are: nothing is
  copied, moved or written there. A folder inside one already added is
  refused by name; one holding added folders takes them in (their books
  keep their places) and says so. The library's own folders are never
  walked. `library.json` moves to schema 2 with a `sources` list; an older
  app leaves the newer file alone.
- **What counts.** Each folder has formats (all four by default, at least
  one), a size floor and watching (on), under What counts. Narrowing
  keeps books already found; widening rescans that folder. A walk skips
  hidden and `~$` names, system folders (`node_modules`, `__MACOSX`, the
  recycle bin and the like) and links, stops at
  20,000 files, 20,000 folders or 24 levels, and says when a folder was cut
  short. A file written in the last 3 s waits for the next look, 3.5 s
  later, so a copy in progress isn't measured half done.
- **Rescans.** On launch, when the window comes back (at most every 2 s),
  from Rescan all, and per folder from its Rescan button. A full rescan
  first re-checks every known file, then walks the watched folders; a named
  one walks only that folder. Unchanged files (same size and modified time)
  aren't hashed again, and names are read only from contents the library
  hasn't met. The walk, hashing and reading run on the library worker.
- **What a scan does.** A known content under a new path is the same book,
  followed with its place, and its lost addresses are dropped. A known path
  with new content is an edit in place: the same book. A removed book's
  content comes back as that book, with its place. Anything else is a new
  book, found but never opened: it lists "Not opened" and sorts last by
  last read. Titles come from the file (an EPUB's `dc:title`, a PDF's
  `/Title` unless generic, Markdown front matter), else the file name; PDFs
  opened in the reader now use the same rule.
- **Missing books.** A missing book stays listed, faded, until found or
  removed. When its folder's drive isn't there, it reads Offline ("Drive
  not connected") instead of Moved or deleted. The chips over the books
  show All books, Missing (when any) and each folder with its count.
- **Find again.** Clicking a missing book opens a sheet with its last path:
  Choose the file… or Search a folder…. A chosen file of the same content
  heals the book and opens it. A search walks the folder for the same
  content under any name, checking only files of its old name or size.
  A namesake with other content (another edition, or edited) is offered:
  Use this file keeps the book and its place. A file that is another book,
  or another format, is refused in one sentence. Cancel or Escape changes
  nothing, and Escape doesn't leave the library while a sheet is up.
- **Removing a folder** asks first and says how many books found only there
  leave the library. Books also opened from elsewhere stay. Files are never
  touched; adding the folder again brings the books back with their places.
- **Not yet.** Folders as a browsable tree, hiding single books from a
  folder and restoring them, and a progress card for big first scans come
  with slices 4, 5 and 7. There is no file watcher: rescans are cheap and
  run when the window comes back, as mareader does.

## Shelves and breadcrumbs (2026-10-15)

- **Shelves.** New shelf (in the page header and the View menu) makes
  one where the reader is, opens it and selects its name in the
  breadcrumb: type, then Enter or click away; Escape keeps the old name.
  Shelves nest without limit and sort by name, numbers by value. Names are
  one line, trimmed, at most 120 characters, and unique among siblings
  ignoring case; a clash is refused in a toast. A book may sit on any
  number of shelves; a shelf holds books by id, so moves, edits in place
  and find-again keep it on its shelves.
- **The page.** Shelf cards come first: a 2 × 2 plate of the first four
  shelves (a shelf tile) and covers, the name and "4 books · 1 shelf". In
  the list, shelves are rows with a chevron. A click opens a shelf; the
  header then shows its name and counts, and the top level keeps Open…
  and Folders. The chips (All books, Missing, each folder) show only at
  the top level and list matching books flat, without shelves; opening a
  shelf returns them to All books. Right-click on a shelf: Open, Rename…,
  Remove shelf….
- **What the top level shows** is a View setting, Library shows: All books
  (the default) or Unshelved, books on no shelf. Either way shelves come
  first.
- **Drag to file.** A book card dragged onto a shelf card or a crumb is
  filed there, with a label under the pointer. From an open shelf it moves:
  it leaves that shelf, unless Alt is held, which adds it and keeps it
  (the label shows "+"). Dropped on the top level's crumb, it leaves the
  open shelf only. A shelf dragged onto a shelf or crumb moves inside it;
  into itself or its own shelves is refused ("A shelf can't go inside
  itself."). A book already there says so. Escape drops what's carried
  and stays on the page. Each drop says what it did in a toast.
- **Manual order.** Sort by Manual (First to last, Last to first) shows a
  shelf in its own order; books are added at its end, and dragging a book
  beside another on that shelf puts it there, with an accent bar where it
  lands. Elsewhere Manual reads as date added. Each membership carries a
  base-62 fractional key, so a move rewrites one record and another key
  always fits between two (`crates/library/src/key.rs`); a merge that
  leaves two keys equal or out of order still yields a usable one.
- **Breadcrumb.** On a shelf the bar's left shows Library › … › the last
  levels, and the centre title gives way. Past four crumbs the middle
  folds into a … menu; each name is cut at 160 pt. Crumbs open their level
  and take drops. The open shelf's crumb has Rename… and Remove shelf….
- **Removing a shelf** asks first: its books stay in the library, and its
  shelves move up to its parent (or the top), a clashing one renamed
  "Name 2". The page then shows the parent. The shelf and its memberships
  become tombstones, so a sync can't bring them back. A shelf open while
  removed elsewhere gives way to its nearest living parent.
- **Saved.** `library.json` moves to schema 3 with `shelves` and
  `members`; names, parents, keys and the alive flag are stamped fields
  (`docs/sync.md`). A parent that is removed, unknown or loops back counts
  as the top level, so a bad merge can't hide a shelf.
- **Not yet.** Several books at once (selection) and shelf menus for
  books come with slice 5; dragging onto panes with slice 7.

## Selection, menus, removal and imports (2026-10-15)

- **Picking.** Ctrl-click (⌘ on macOS) picks a book or shelf card;
  Shift-click picks the run from the last pick, in the order shown;
  Ctrl/⌘+A picks everything on the page. While anything is picked a plain
  click picks too, instead of opening (owner decision). Picked cards wear
  an accent ring and a check. Escape, a click on empty page or Clear
  selection lets go; changing level or chip does too.
- **The selection bar** rises at the page's foot: "3 books · 1 shelf
  selected", then New shelf from these, Take off this shelf (on a shelf),
  Remove… and Clear. Dragging a picked card carries all the picks; the
  drop files them together and lets go.
- **Menus.** Right-click a book: Open (Find… when missing), Select,
  Rename…, Read separately, Show in Finder / Explorer / folder, Take off
  this shelf, Remove…. A shelf: Open, Select, Rename…, New shelf inside,
  Remove shelf…. Right-click inside a selection: the bar's actions for
  all of it. Empty page: New shelf, Organize with AI, Select all, and
  Remove all missing books… when at least two listed books are missing.
  The bulk option is not shown during a search and leaves Offline books alone.
  On library home it counts only unshelved books, even if other shelved books
  are displayed there. On a shelf it counts its direct members, not nested
  shelves. It asks for confirmation and checks again before removing; links
  are not included. Removing a book removes its library entry from
  every shelf it belongs to, not just the current shelf.
- **Removal receipt.** Remove… asks first and says what goes: how many
  books, the places and shelf spots kept, the store copies deleted and the
  folder books hidden. A book that is also somewhere else is only taken
  off; removing a shelf among the picks keeps its books.
- **What removing does** depends on where the book lives (owner decision):
  - in a folder: hidden. Its file is never touched, a rescan leaves it out,
    and Folders lists it under Removed · N with Restore and Restore all.
    Restored, it comes back with its place and shelves.
  - in the library's own folder (a store copy): the record becomes a
    tombstone and the copy is deleted once no other book lists it.
  - opened from elsewhere: the record goes; opening the file again brings
    the book back.
  The toast names what went and, for folder books, where to restore them.
- **Read separately** makes an independent twin ("The Raven (2)") with
  its own place, name and shelves, sharing the file. Opening a twin reads
  at its own place; the original keeps its own. Removing the original
  promotes the first living twin, so opening the file by path still finds
  a book.
  Which book a pane reads as travels with its open request into the
  pane's view, and is saved with the last-read file. A failed open
  leaves nothing behind, another pane on the same file is never taken
  over, and a twin reopens as itself after a relaunch. A pane reading a
  removed book stops recording its place rather than hand it to another.
- **Rename…** edits a book's title in a sheet: Enter or Rename saves,
  Escape cancels; at most 120 characters. Rescans and later opens keep
  it; the title is a stamped field for sync.
- **Imports are copies** (owner decision). Import… (the page header) and
  files dropped on the library copy books into `files/<content>/<name>` in
  the library's folder, onto the shelf shown, and record them as store
  locations. The copy is written to a `.part` file and renamed, so a
  crash leaves no half book. Content the library already has is the same
  book, not a second copy ("was already in your library"); files it can't
  read are named in the toast. Folders dropped are added as folders read
  in place, and Open… still reads a file where it is.
- **Reveal.** Show in Finder selects the file (`open -R`); on Windows
  Explorer selects it; on Linux the file manager's D-Bus ShowItems, else
  the parent folder opens. A failure says so in a toast.
- **Saved.** `library.json` moves to schema 4: `Origin::Store`
  locations, `twin_of`, and each folder's `hidden` set.
- **Not yet.** Search with slice 6; dragging onto panes and import
  progress with slice 7.

## Search (2026-10-15)

- **One rule.** `mareader_library::Query` decides both what the page
  keeps and what the bar suggests. A query is split into words, and every
  word must turn up in the title, the author or the address. A word can
  turn up as a substring, or as an ordered subsequence that keeps its
  shape: `mthmtcl` finds "Mathematical", `tlhod` finds "The Left Hand of
  Darkness", while `dunee` does not find "Dune". Case doesn't matter, nor do
  Latin accents (`elan` finds "Élan", `zola` finds "Zoła"), curly quotes or
  long dashes. Nothing is indexed: the page's list is cached instead.
- **Scores.** A substring scores by its length, and more at the start of a
  word. A subsequence scores per letter: more for runs, less for gaps, and
  more at word starts. Words start after a space or mark, at a case step
  ("MobyDick") and where letters meet digits ("vol10"). Each word takes its
  best field: title ×3, author ×2, address ×1. Ties go to the book read
  last, then by name.
- **The address** is what the file's place says: the path inside its folder
  ("Scifi/1984.pdf"), or the parent and name of a loose file
  ("Downloads/paper.pdf"). A store copy's path names only its content, so
  it isn't searched.
- **The field** takes the centre of the library's bar where the reader's
  title sits. It reads "Search 12 books", or names the shelf or folder
  chip it searches. ⌘F or Ctrl+F focuses it with its text selected. With
  no document open, the find key opens the library and focuses its
  search. While typing, or while a search filters the page, the bar stays
  shown even if unpinned.
- **The page** filters as you type. At the top level a search looks through
  every book, shelved or not, whatever Library shows; a folder or Missing
  chip narrows it, and on a shelf it searches that shelf. Shelf cards are
  kept by name; at the top a search lists nested shelves too. The header counts "3 of 12 books". When nothing here
  matches, the page says so and offers "Show the N matches elsewhere" and
  Clear the search. Going into a shelf ends the search (it was found);
  going up keeps it.
- **Suggestions** list under the field: the best seven books and shelves
  from the whole library, each with its thumbnail or shelf mark, the
  matched letters picked out, and the author underneath (or the address,
  when that's what matched; a shelf's parents for a shelf). Down opens the
  list or moves down, Up moves up and closes it from the top row. Enter or
  a click shows the chosen one. Enter with nothing lit closes the list and
  keeps the filter.
- **Showing a choice.** A book visible where you are is ringed in place.
  Otherwise the page goes to the top level, where the search lists every
  match; a shelf chosen from inside another shelf opens its parent. The card is scrolled to the middle
  and ringed in the accent with a halo that pulses twice. The ring fades
  after four seconds; with reduced motion only the ring shows.
- **Escape peels** one layer at a time. In the field: the list, then the
  text, then the focus. On the page: the selection, then the search, then
  back to reading.
- **Kept fresh** by a revision number the model bumps on every change it
  shows, saved or not (a rescan, a presence check). The page's list is
  cached by revision, open shelf, chip, sort, Library setting and query.
  That also ends the per-frame sort of slice 2.
- **Shots.** `search=<text>` types into the field and `open=search`
  focuses it: `books=10 library=show search=essays open=search`.

## Library panel, drops on panes and progress (2026-10-15)

- **The panel.** The reading sidebar's Library panel lists shelves, then
  books, by name (natural order, case folded). The top level shows what
  Home shows: every book or only unshelved ones. A shelf opens in place
  with its chevron, a click or Right, and folds with Left; each counts
  the books under it. Books carry a format badge and a dot when open in
  a pane; the focused pane's book is lit. A missing book is faded and
  opens the find-again sheet instead of a pane.
- **Tabs.** While the window is split, the panes are listed above the tree
  as tabs, named by the library (so twins differ) or the document. A
  click focuses a pane, × closes it.
- **A click** follows Settings › Panes › Library panel:
  Open in focused pane (default), Open as a new split, or Do
  nothing. A book already shown only focuses its pane. Beside splits to
  the right, or below when there is no room, and an empty focused pane
  takes the book instead. Do nothing still lets Enter open beside, so
  the panel works from the keyboard. The Library page follows the first
  two; with Do nothing it opens in the focused pane, since the page has
  no panes to drag onto.
- **A drag** from a book row onto a pane shows where it lands: the half
  the new pane would take, lit, named "Split right of Middlemarch". The
  edge is the nearest one, ties going right, then below, left, above. An
  empty pane takes the book whole ("Open here"). Letting go elsewhere, on
  the rail, or on the library page drops nothing. The rule lives in
  `mareader_workspace::DropTarget`, so it is tested without a window.
- **Progress.** A folder walk or an import that runs longer than 0.4 s
  gets a card in the bottom-left corner: a ring that spins while a
  folder is walked, then fills as files are read or copied ("Reading 4 of
  12", "Importing 3 of 12") with the file at hand underneath. One card
  per run; it leaves when the run ends, and the toast reports the result,
  so the card never needs closing. The worker sends a beat only when the
  ring moves a whole percent, so huge folders don't flood the queue.
- **Not yet.** Importing a mareader library is deferred (owner,
  2026-10-15); see section Optional below. Dropped (owner, 2026-10-16).
- **Shots.** `sidebar=library` opens the panel; `library_click=split`
  picks the click; `carry=x1,y1,x2,y2` holds a drag without letting go;
  `runs=demo` shows two cards: `pdf=sample:5 books=10 shelves=demo
  sidebar=library panes=2`.
