# Library Home Screen, Living Grid Physics, and Routes

> **Index:** [`AGENTS.md`](../../AGENTS.md) · [`Docs map`](../README.md) · **Parent:** [`docs/library.md`](../library.md) · **Related:** [`shelves-and-search.md`](shelves-and-search.md) · [`ai-organizer.md`](ai-organizer.md) · [`../design.md`](../design.md)

## Redesign: the page as a home screen (owner, 2026-10-15)

The owner asked for a page that looks like mareader's, with less on it, where
cards behave like apps on a phone's home screen. The owner's answers:

- **Order.** One order arranged by hand, "Arranged", is the default. Title,
  Author and the rest stay as views; dragging in one returns to Arranged,
  which is never lost.
- **Shelves sit anywhere,** mixed with books, drawn as a 2×2 plate of
  covers like a phone's folder.
- **Storage moves to SQLite** (bundled), shaped for sync as `docs/sync.md`
  describes. This replaces the decision to keep plain files.
- **The list stays** for scanning and selecting; arranging, stacking and
  filing by drag happen in the grid.
- **Old code goes** when the new design replaces it; no parallel paths.

Key parts of the home-screen redesign:

1. **Adding.** The header keeps the title and count. A book-sized
   card with a plus ends the grid (an Add row ends the list) and opens one
   menu: import copies, add a folder, a new shelf, and Restore for books
   removed from the folder shown. Files picked are always copied in, even
   from inside a folder read in place, and come back with their data when
   that folder had removed them; only a folder reads in place. One
   folder sheet, as in mareader, holds every choice (owner, 2026-10-15):
   formats included or excluded, a size floor, how books are held (copied
   in, read in place, or read in place and watched) and folder structure
   (a shelf per folder, one shelf, or none). Watched folders file books
   found later on the same shelves; a folder shelf removed stays removed.
2. **Storage.** Synced records are rows whose fields carry their
   own stamps; a removal is a tombstone that field writes never revive.
   Local facts (locations, folders) sit in their own table and never sync.
   Only records an edit touched are written, in one transaction off the UI
   thread. A change cursor lets a later sync ask what changed since.
3. **Arranged order.** Every item at a level, book or shelf, has
   a sort key between its neighbours', so two machines' moves merge.
4. **Living grid.** Cards ease to their slots on springs while
   a drag moves the hole; only cards on screen animate, and the page asks
   for frames only while something moves.
5. **Stacking.** Resting a carried book on another for a moment
   makes a shelf of both, named and ready to rename; a shelf takes drops,
   and opens when rested on; crumbs take drops.
6. **Multi-selection carries.** A long press selects; carrying a selected
   card carries all of them as a fanned stack with a count.

**Cheap on weak machines.** The grid lays out only rows in view, keeps
animation state only for cards drawn, allocates nothing per card per
frame, and stops repainting when nothing moves.

## Arranged order (2026-10-15)

- **One order per level.** The top level holds shelves and every book; a
  shelf holds its shelves and its books. `Library::arranged` lists either
  as `Item`s (shelf or book), mixed. Home's Unshelved choice filters the
  top's list without changing it.
- **Keys, not indexes.** A shelf's key places it beside its siblings; a
  book's own key places it on the top level; a membership's key places
  it on that shelf. Each is a stamped field, so two machines that move
  different cards merge, and the later move of the same card wins.
- **Joining a level** takes a key after the level's last. The top's last
  key is looked up once and kept, so importing thousands of books never
  rescans. A moved shelf joins its new level at the end; a twin sits right
  behind its book, on the top and on each of its shelves.
- **Moving.** `Library::arrange` puts cards, in the order shown, before
  another card or at the end, with keys spread evenly between the two
  neighbours, so a hundred cards dropped in one gap stay short. A level
  saved before keys existed shows as it did (shelves by name, then books
  by date added) and gets its keys on its first move.
- **Sorts are views.** Arranged is the default and has no direction; Last
  read, Title, Author and Added still sort either way, shelves first. A
  saved `manual` sort reads as Arranged.
- **Dragging.** In the grid, unsearched and showing everything, a card
  dropped on another card's left or right half lands on that side; a
  shelf's outer quarters arrange too, while its middle files the card
  into it. A bar marks the gap. A drop made while sorted switches the page
  to Arranged, so it shows what the drop did. The list files by drag but
  never rearranges. A shelf's plate shows its first four cards as
  arranged.
- **One type.** The page's `Pick` is the library's `Item`; the shelf-only
  reorder action became `ShelfAction::Arrange`.
- **Shots.** `books=6 shelves=demo library=show` shows the mixed grid;
  `carry=x1,y1,x2,y2` holds a drag over a card's side to show the bar.

## Living grid and drag physics (2026-10-15)

- **A hole, not a bar.** Carrying a card from the level shown lifts it
  (or the whole selection) out of the grid. A hole as wide as what's
  carried opens where it was, and the other cards close up around it.
- **The hole follows halves, after a rest.** Over a card's left half the
  hole moves just before it; over its right half, just after. It moves
  only once the pointer has rested there 0.18 s, so cards passed over on
  the way, such as a shelf entered from its far side, stay put. Empty
  space and the plus card leave the hole put; the last card's right half
  sends it to the end. A shelf's middle half takes the card in at once,
  ringed, and the hole stays put.
- **Letting go** lands where the pointer is, without waiting for the
  rest (`ShelfAction::Arrange`); back where it started, nothing is written.
  Off the grid (a crumb, the bar) the grid does nothing. Escape, or a
  drop elsewhere, flies the cards home.
- **Springs.** Each card drawn eases to its slot on a critically damped
  spring, so it never overshoots. Cards entering view start in place,
  and a new column count or width snaps every card. With Animations off,
  or the system asking for less motion, cards jump.
- **The ghost.** The carried card rides under the pointer where it was
  grabbed, a touch larger on a deep shadow, with a count for a selection
  and a plus while Alt adds a copy. When it lands, it flies from there
  into its slot. The list keeps the small label.
- **Edges scroll.** Held within 32 points of the grid's top or bottom,
  the grid scrolls that way, faster nearer the edge.
- **Cheap.** Springs live in one map keyed by card, kept only for cards
  drawn this frame. A frame allocates the list of cards left behind only
  while carrying. The page asks for frames only while a card moves.
- **Code.** `library/living.rs` holds the hole, springs and lift, and
  `library/view/grid.rs` draws the grid.

## Stacking and resting (2026-10-15)

Each rest is one `Aim` on the lift, timed from when the pointer settled
on it; moving to another place restarts the clock.

| Rest on | For | Then |
|---|---|---|
| A card's outer quarter (any card's half, for a shelf carried alone) | 0.18 s | the hole moves beside it |
| A book's middle half, carrying a book | 0.3 s | the book sinks into a ringed plate; letting go makes a shelf |
| A shelf's middle half | 0.7 s | the shelf opens; letting go before that files onto it |
| A crumb | 0.7 s | that level opens; letting go before that moves it there |

- **A stack** (`ShelfAction::Stack`) makes the shelf at the book's place
  in the arranged order and files both there. Inside a shelf both move
  into the new one, Alt keeping the carried copy, like any filing. It is
  named after the books' one shared author when that name is free there,
  else "New shelf". A carried shelf goes in too; a shelf alone never
  stacks. Letting go on a middle without the rest only moves the card,
  by halves.
- **Carrying across levels.** A carry outlives the level it began on.
  On a level it didn't come from, its cards open a hole at the end (or
  where one already shows, as the top shows every book). Letting go
  files or moves them here first, then arranges them at the hole.
- **No surprise after opening.** The card under the pointer when a level
  opens takes no rest until the pointer moves 8 points.
- **Another level snaps.** Springs are kept per level, so cards shown on
  both levels don't fly between pages when a shelf opens.
- **Edges scroll only with room**, and only with the pointer inside the
  grid, so a carry held over the bar or a short grid costs no frames.
- **Code.** `Lift::aim` in `library/living.rs`; the crumb's rest is in
  `library/crumbs.rs`, kept in egui's memory with the frame it was seen.

## Multi-selection carries (2026-10-15)

- **Long press picks.** A press held still for 0.45 s on a card or row
  picks it, as on a phone, and starts picking: plain clicks then toggle.
  Its release is no click, so the card stays picked and nothing opens.
- **Holding on lifts.** Held past a click's length (egui's 0.8 s), the
  press becomes a carry without moving, of the whole selection when the
  card is in it. Press, wait, then move: the cards are already in hand.
- **A fanned stack.** The ghost of a selection shows up to two cards
  behind the one held, turned a few degrees either way in their own
  tints, with the count badge. Landing, they fly to their slots fanned.
  The selection bar steps aside while they're in hand.
- **Together.** A selection makes room as one hole, stacks onto a book
  into one shelf (books and shelves alike), files onto a shelf, opens
  shelves and climbs crumbs as one carry, and lands in place anywhere.
- **Touch screens.** egui turns a 0.8 s touch into a right-click, so on
  a touch screen the hold also opens the card's menu; the desktop app is
  driven by mouse and trackpad.
- **Code.** `long_press` in `library/view.rs`; `fanned` in
  `library/view/grid.rs`.

## Routes: the reader and the library (2026-10-15)

The window shows one of two routes, `crates/engine/src/route.rs`'s `Route`:
the reader (panes beside the rail) or the library (the shelf alone). The
library replaces the panes without closing them, unlike mareader, which
closes the book. `Route::allows` is one exhaustive table of which commands
each route takes. The keymap skips bindings the route drops, so their keys
reach the page's own widgets. The app drops the same commands from any
other source, and the bar, rail and lights read the route, not flags.

**No rail in the library.** The sidebar's panels (outline, pages) serve
the focused document, which the library hides. The library draws no docked
or overlay rail, no edge reveal and no toggle. The rail keeps its state, so
going back finds it as it was. On macOS the bar's gutter hosts the lights.

**The library's bar** keeps only what acts on the shelf or the window:

| Item | Library | Why |
|---|---|---|
| Sidebar toggle | gone | No rail in the library (above). |
| Library button | pressed, "Back to reading", only while a pane is open | Panes wait behind the page; with nothing open there is no way back. |
| Title | the search field | The centre holds the library's search (slice 6); the breadcrumb (slice 4) takes the left. |
| Settings | gone | Settings are about reading; the gear lives on the reader's bar, as in mareader. |
| Search | gone | It finds in the focused document. The library's own search field replaces the title (slice 6). |
| Split down, Split right | gone | They split panes, which the library hides. |
| View & tools (☰) | replaced by View options | Its rows serve the panes: folded tools, view mode, zoom, the reader's shortcuts. Open… stays on the shelf, full screen on its key. |
| View options | in the ☰ slot | mareader keeps the shelf's View menu in its bar; the slot keeps Pin and Appearance where the reader has them. |
| Appearance | kept, without Page texture | The shelf has no page, as in mareader. The ink dial and per-pane switches go too. It edits the window's look, which the shelf wears. |
| Pin | kept | The library's own pin, on by default. |
| Window buttons | kept | The window's. |

**Keys in the library.** Zoom, page moves, view modes, the sidebar, Split
and Settings do nothing. Find focuses the library's search (slice 6). Open (⌘O) and full screen still work. The
View menu command (`open=menu` in shots) opens the library's own menu.
Escape and the Library button go back only while a pane has a document.
Entering the library closes the find bar and the settings window.
