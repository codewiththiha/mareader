# Library Behaviour Parity, AI Organizer, and Rail Management

> **Index:** [`AGENTS.md`](../../AGENTS.md) · [`Docs map`](../README.md) · **Parent:** [`docs/library.md`](../library.md) · **Related:** [`home-and-grid.md`](home-and-grid.md) · [`../assist.md`](../assist.md) · [`../assist/queue-and-workflows.md`](../assist/queue-and-workflows.md)

## Rewrite: mareader's library behaviour (owner, 2026-10-18)

The library was rewritten to behave like mareader's, edge cases included,
on mareader2's own storage: SQLite rows, stamped fields and tombstones,
ready for sync. Where this section and an earlier one disagree, this one
holds; in particular folders are no longer read-only source trees (see
section Dropped on purpose) but shelves cut from the folder, as below.

- **Folders.** One import sheet: formats (include or exclude), a size
  floor (strictly larger), Copy into the library, Read at place, or Read
  at place and watch, and a shelf per folder or one shelf for everything.
  Answers can differ per subfolder; the deepest answer wins. A copying
  folder is walked once and owes no watch. Each subfolder becomes a rung:
  a shelf the folder cut. Watched rungs rescan on launch and window focus;
  unwatched ones add nothing on a rescan, but an explicit import does.
- **The ledger.** A folder remembers what it placed, where it last saw
  each file, and a tombstone for every book removed from it. A tombstone
  beats everything on a rescan; an explicit import lifts it. Moving a
  book read in place off its folder's shelves stores a copy and writes a
  move-out log, so the folder doesn't place it again.
- **Restore.** A folder shelf's Add menu lists what can come back:
  removed books first ("removed 3 minutes ago · 12 MB", or "not there any
  more"), then books that moved to another shelf, which offer "Also show
  it here" or "Show it in …". A restored file lands on its old shelf, or
  the folder's root, whatever the folder's filters say.
- **Removal.** One sheet for books, shelves and links, itemised: reading
  position, highlights, cover art, the app's own copies, the shelves it
  was on. Switches, off every time: remove everything inside, and delete
  the highlights and reading position (kept by default, they come back
  if the file is imported again). The library's own copies are deleted.
- **Questions.** One queue and one sheet: a held name on import (open,
  add as new, make link), a move onto a held name (merge, replace, as
  new; or merge, make link, as new when the book just became a copy and
  the one there is the library's own), content already held, a file
  inside a tree read in place, a folder merging into a shelf, and a
  folder whose name a top-level shelf holds, asked before the walk.
  Cancel leaves every waiting question; "Apply to all" answers the same
  kind at once.
- **Re-imports.** A pick inside a tree read in place continues that
  tree. A subfolder imported on its own earlier folds back in when its
  parent is imported, and a different shape re-files the tree. An import
  that finds nothing new, or folds back, says so in a note whose close
  lights the shelf.
- **Copy ask.** Any gesture that takes books read in place off their
  ground asks first: copy and move, copy and take apart, copy and
  remove, put shelves back in their places, or let the folder make them
  again. The folder on disk is never touched.
- **Links.** A pointer at a book or a shelf, never a copy. It stands
  among the cards, moves like one, never collides with a name, and goes
  when its target does. Clicking it shows the target where it lives.
- **Duplicate.** A book duplicates as the library's own copy, marks and
  place included, under the next free name. A shelf duplicates as a
  shelf of the reader's own with fresh copies of every book once.
- **Badges.** A shelf says where its books live: On disk, Copied or
  Mixed, from its own books, else everything below, else its folder's
  way of holding them. A book link counts as its book. Watched shelves
  carry a dot.
- **The list.** A tree: a shelf row unfolds in place (click, Space, or
  resting a dragged card on it) and its folder button opens it. Search
  unfolds shelves only. Cards show plates two levels deep, with empty
  cells hatched.
- **The panel.** The reading sidebar's tree also lists book links under
  their own names; a book on two open shelves is two rows. Counts include
  links. A missing book is faded and does nothing: it is never opened or
  dragged, and its tooltip sends the reader to the Library page to find it.
- **Kept apart from mareader.** The progress card leaves when its run
  ends and the toast reports the outcome; mareader kept a finished card
  until dismissed. Twins stay independent ("Read separately").

## AI organizer (2026-10-19)

The AI can shelve loose books. How it plans is in `docs/assist.md`,
section Workflows; this is what the library does with the plan.

- **Starting.** "Organize with AI" sits under New shelf in View options and
  on the page's right-click menu, and covers every loose book. On a long
  press, the selection bar's sparkle button ("Organize these with AI")
  covers the picked books.
- **Which books.** Only imported copies on no shelf whose file is there.
  Books read in place from a folder are never touched, even off every
  shelf. If none qualify, or no model is chosen, a toast says why.
- **Which shelves.** Every shelf goes to the model, folder shelves too, so
  the plan may file onto any of them. Shelves are never locked.
- **While it runs.** On the library page a corner card, bottom left, shows a
  ring, "Planning shelves…" or "Filing books…", the count and the model,
  with ✕ to stop. Off the library page the card steps aside for the AI
  stack (`docs/study-mode.md`, The corner stack): one line at the
  workspace's bottom left, *Filing books · 5 books · Fast model*, with
  *Pause*. A pass of
  light crosses the books' covers and their captions read "Finding a
  shelf" (`docs/design.md`, Book covers); they open as usual, but they
  don't move. A drag won't
  lift them, a selection carries the others, and a menu move leaves them
  with a toast. One run at a time.
- **The plan.** A sheet shows the tree: existing shelves by their path,
  new ones tagged New, each with its count and first titles, and the books
  left on no shelf. Only Apply or Discard closes it. It waits behind any
  other sheet, as questions do, so another sheet can't lose it. If it
  comes in while the reader is reading, the stack keeps *Shelf plan ready*
  with *View*, which opens the library, until it is seen or dismissed.
- **Apply** makes the new shelves, parents first, and files each book.
  Books that changed meanwhile (shelved, removed or missing) stay put, and
  the toast counts them. A new shelf left empty isn't kept.
- **Undo**, on that toast, takes the books off again and removes the new
  shelves that are empty.

Code: `crates/engine/src/library/organizing.rs` (which books qualify, the run's
state, Apply and Undo) and `filing.rs` beside it (what the library asks, hears
and files), `review.rs` (the sheet), `runs.rs` (the card), and
`crates/ui-egui/src/ai.rs`, which turns the library's ask into the service's
keys and its news back. The library side never names `mareader_assist`,
so it builds for the browser preview too.

Tests: `crates/engine/tests/filing.rs`, the unit tests in `review.rs` and
`runs.rs`, and `crates/ui-egui/tests/organize.rs` (a run held and stopped, Apply then Undo,
Discard, the View options row, books read in place refused, the stack
off the library page). Shots:
`organize=running` or `organize=review` with `copies=N`.

### Pausing and resuming (2026-10-19)

A run that fails, is paused, or is cut short by quitting keeps every
step it finished (how is in `docs/assist.md`, section Pausing and resuming).
The library shows where it stands.

- **Pause.** The running card's ✕ is "Pause organizing", not a cancel.
  The books are free again at once: they move, and a paused run holds
  nothing.
- **The paused card.** It sits in the same corner, on the library page
  only, so pages being read stay clear. It has a still ring at the share
  done, "Organizing paused", "3 of 8 steps · 24 books", **Resume**, and
  ✕ "Discard what's done". It stays after a restart, and hides while
  another run goes or a plan is up.
- **A finished plan not yet reviewed** (the app quit while it waited)
  shows "Shelf plan ready" with **Review**. Review opens the sheet
  without asking the model again, even if the model is busy or gone.
- **Failures.** The toast says what went wrong and offers **Resume**.
  Busy, offline and slow servers are first waited out twice.
- **Menus.** With a run paused, View options and the page menu offer
  "Resume organizing" with how far it got, and "Organize from the start".
- **Starting another.** The selection bar's sparkle button, or Organize
  with AI, first asks "Replace the paused run?", with three buttons:
  **Resume it** (or **Review its plan**), **Start over**, and Cancel.
  Start over replaces the run only once the model takes it, so a busy
  model loses nothing.
- **Resuming** asks about the paused run's books that are still loose.
  For a whole-library run, books imported or taken off shelves since
  then join too. If none are left, a toast says so and the run is
  dropped.
- **Discard.** Discarding the paused run, or the plan on the review
  sheet, gives a toast with Undo, which brings it back. Applying a plan
  ends the run for good.

Code: `organizing.rs` (`Paused`, `ask_resume`, the card's state),
`runs.rs` (the paused and ready card), `sheets.rs` (Replace), and
`app.rs` (`organize`, `resume_organizing`, `take_organized`). Tests in
`crates/ui-egui/tests/organize.rs`: a paused run waits on its card with its
books free, a new run while one is paused asks first, and a finished
plan waits for review while a failure offers Resume. Shots:
`organize=paused` or `organize=ready` with `copies=N`.

## Managing the library from the rail (2026-10-19)

The reading sidebar's Library tree manages the library too, compactly, so
there's no need to leave the book.

- **The "+" button** by the Library heading, and a right-click on blank
  space, offer New shelf, Import books…, Import a folder…, and the AI
  organizer: Organize library with AI, or, with a run paused, "Resume
  organizing" and "Organize from the start".
- **A shelf's menu:** New shelf inside, Import books here…, Rename, Show
  in Library, and Remove….
- **A book's menu:** Rename, Take off "shelf" (on a shelf), Show in
  Library, and Remove…. Show in Library switches to the library page,
  showing the item.
- **Naming in place.** Rename, F2 on a focused row, and a new shelf all
  show a name field in the row with the old name selected. Enter or a
  click away keeps it; Escape, or a blank or unchanged name, keeps the
  old one. Delete or Backspace on a focused row asks to remove it.
- **Dragging in the tree.** Books, links and shelves are grabbed and
  dropped on a shelf row to move there. Dropping on a book's row files
  next to it, on its shelf, and dropping on the heading or blank space
  moves to the top level. The target shelf lights up, and a chip says
  what happens: "Move to Fiction", "Also on Fiction" (Alt keeps a
  shelved book on its shelf too), "Move to the top level", or "Already
  here". Resting on a closed shelf opens it after 0.6 seconds, and
  holding near the tree's top or bottom edge scrolls it. A shelf never
  goes inside itself or its own shelves. Missing books aren't carried.
- **Books the AI is organizing** show breathing dots, as their cards'
  captions do. They open as usual but stay put, so moving one says why.
- **The AI mark (2026-10-22)** replaces that sparkle, and the one on the
  selection bar's Organize button (`docs/design.md`, Icons).
- **At the pane limit.** With 4 panes open the tree is still grabbable
  for moving. Dropping onto a pane's edge shows "4 panes are open.
  Close one to open another." and opens nothing. An empty pane still
  takes the book. Shelves never open a pane.

Code: `library_panel.rs` (`drop_action`, `tree_drop`, the menus and
`rename_row`), `shelving.rs` (`ShelfAction::NewIn`, `take_made`),
`menus.rs` (`organize_rows`, shared with View options) and `app.rs`
(`Action::PickInto`, `drops_from_rail`). Tests: unit tests for
`drop_action` in `library_panel.rs`, and in `crates/ui-egui/tests/panel.rs` a
book dragged onto a shelf row moves, a shelf never goes inside itself,
F2 renames in place, and at 4 panes the tree still moves books but
splits no more.
