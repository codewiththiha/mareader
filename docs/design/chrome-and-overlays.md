# Design: Window Chrome, Panes, Settings, Folds, and Menus

> **Index:** [`AGENTS.md`](../../AGENTS.md) · [`Docs map`](../README.md) · **Parent:** [`docs/design.md`](../design.md) · **Related:** [`surfaces-and-motion.md`](surfaces-and-motion.md) · [`../ui-layers.md`](../ui-layers.md) · [`../reuse.md`](../reuse.md)

## Title bar

`crates/ui-egui/src/titlebar.rs`. An `egui::Area` at `Order::Foreground` floating
over the panes, so content never moves when it appears.

- **Reveal.** The top 48 pt (after a docked sidebar) shows it at once.
- **Hide.** 400 ms after the pointer leaves, then a 200 ms fade.
- **Held** while any popup is open, or while a press that began on it is down.
- **Pinned** by the pin button; persisted. Each page keeps its own pin through
  `ChromeSettings::pinned`/`pin` and `Bar` (`Route::bar` maps a page to it):
  the reader starts unpinned, the library and the dictionary pinned.
- **Page room.** `TitleBar::page_top` is where the library and the dictionary
  start: under the bar while pinned, at the window's top once unpinned, with
  a short slide. The dictionary's field sits in the band then, so it is the
  bar's `quiet` rect: the pointer on it never calls the bar.
- **Pin, since the UX audit.** The bar has no pin button now: View ▸ "Keep
  title bar shown" (also in Settings) pins it. The pin icon means one thing
  only, docking the sidebar from its header.
- **Chromeless** mode never shows it.
- **Sidebar edge.** In overlay mode the window's left 6 pt opens the rail
  at once, but within the bar's band only after resting there 0.5 s, so
  overshooting Library onto the edge doesn't move it.
- **Sidebar shortcut.** Command+Option+Z on macOS and Ctrl+Alt+Z on Windows/Linux
  toggles visibility; an open overlay preview collapses instead of docking.
- **Page bar edge.** A pane's bottom 8 pt brings its page bar up at once,
  but under the AI stack's corner only after the same 0.5 s rest
  (`activity::stack::under`), so leaving the stack downward doesn't.
- **Fading out, it ignores clicks**, so a click meant for the page lands there.
- **Window moves.** Dragging the empty bar moves the window; double-click
  toggles maximise.
- **Layout.** `egui::Sides`: leading cluster (`Back`, `Forward`, then the
  route's sidebar/library/dictionary/Space buttons and shelf breadcrumbs) and
  trailing cluster (search, appearance, settings on non-Reader pages, overflow
  menu, then the captions). `Back` and `Forward` step through `RouteHistory`
  (`⌘[`/`⌘]`, `⌘←`/`⌘→` or `Alt+←`/`Alt+→`, mouse `Extra1`/`Extra2`). No split
  buttons (owner, 2026-10-17): panes split by dragging a book onto a pane edge
  or choosing **Open in split**. The title is centred on the window when it fits, else in the gap,
  truncated with an ellipsis, and hidden when the gap is under 48 pt.
- **Document controls.** When documents open, the trailing cluster gains
  the pane's own controls (zoom, view mode).

### Window controls

| Platform | Look |
|---|---|
| macOS | Native traffic lights at x 20, centred in the 48 pt row; the bar leaves 80 pt for them when it hosts them |
| Windows | 46 pt full-height squares, flush right; hover `line`; close hover `#e81123`, pressed `#c50f1f`, white glyph; 14 pt glyphs |
| GNOME/Linux | 24 pt circles, 8 pt apart; ink at 12 / 24 / 34 % for rest / hover / pressed; close `#e0524f` / `#c53a37`, white glyph; 12 pt glyphs |

**macOS traffic lights** (owner decision, 2026-10-13). AppKit puts them at
the top of a 28 pt strip; `apps/mareader/src/traffic_lights.rs` moves them to
the middle of the 48 pt row; `NativeLights` (`crates/ui-egui/src/chrome/platform.rs`)
says where, each frame:

- **A drawn sidebar hosts them**, docked or floating: they sit in its header
  at full opacity and slide with it, leaving past the window's left edge.
- **Otherwise the bar does**, fading with it (and in after a rail's exit).
- **Overlay mode, no rail:** hidden, and the bar keeps no gutter (mareader).
- **Zoomed interface:** nothing zooms the interface now, and a zoom egui
  saved from older builds is put back to 100% at launch. Were it zoomed, the
  binary still centres the lights in the taller row and scales the slide.
- **Glass backing:** macOS 26 draws the lights as glass whose white sheen
  fades into a light bar. On light themes the app paints a dark disc half a
  point inside each, where the binary measured it (`LightSpots`), fading and
  sliding with them.

Hidden lights can't take clicks. Full screen is left to AppKit. Off a Mac,
shots and the preview draw three stand-in dots in their place. It is the
workspace's one `unsafe` module and the `traffic-lights` feature (on by
default); `--no-default-features` keeps AppKit's position.

**Frameless edges.** On Windows and Linux the outer 5 pt resize the window
(`crates/ui-egui/src/resize.rs`); corners win over edges.

## Panes

Model `crates/workspace`, view `crates/ui-egui/src/panes.rs`. Each pane is drawn in
a scoped `Ui` region (`Ui::scope_builder` with a `max_rect`), the way
egui_tiles lays out tiles. That is layout only: panes share the app's
documents, caches and workers (ADR 0006).

- Up to 4 panes; a split refuses below a 0.15 ratio or 200 pt per side.
- Dividers: an 8 pt drag band with resize cursors.
- The active pane (when split) has an accent outline, 2 pt by default.
- Workspace look settings: gap, outline width, rounded corners
  (`Tokens::radius_lg`), shadow (0 5 18, `Tokens::shadow`).
- Dragging a divider sends `Command::SetRatio` every frame it moves.
- A close button appears at the top right of a hovered pane, below the hover
  band.

### Lifting a pane (owner request, 2026-10-18)

In a split, pressing empty space in a pane (off the pages, or away from
their words) and holding still for a second lifts the pane; moving more
than 4 pt first makes the press a pan instead. A ring fills round the
press from a fifth of a second on, so plain clicks never flash it.

- While lifted, the pane dims where it was, a chip "Moving <title>"
  follows the pointer, and the box it would get lights in the accent
  with the move in words.
- Over another pane's middle third it swaps with that pane; elsewhere it
  docks beside the nearest edge with room for two 200 pt halves. A pane
  too small to halve either way swaps.
- Letting go moves it (`PaneTree::swap`, `PaneTree::move_to`); the pane
  keeps its id, so its document, page bar and look go with it. Letting
  go off any pane, or Escape, leaves everything as it was.
- One pane alone never lifts; a move that would not fit is refused
  whole, with a note.

## Settings that follow the focused pane

The settings window shows only what reaches the focused pane, as mareader
does, but from one rule instead of a condition at every row.
`settings_window::Scope` says what the focused pane shows (nothing, a PDF,
or a book read as a stream or as pages), whether the window is split,
whether any pane shows a book, and whether pages scroll sideways. An optional
EPUB scope carries the open book's stream and design when split view shows
its settings. Each tab, section and row names an `Applies`, and
`Scope::applies` is the only place that decides. A section's rows go through
`Rows`, which draws a divider only between rows it drew, so hiding a row
never leaves a double line.

| Applies | Shown when | Used by |
|---|---|---|
| `Always` | always | most rows |
| `Book` | a book is focused | the Fonts tab, Column width included |
| `NotBook` | a PDF or nothing is focused | Scale my zoom with the pane |
| `Pages` | not a book's vertical stream | No gap, Page shadow |
| `Split` | the window is split | Split pane appearance |
| `SplitWithText` | split, with text settings in any pane | Pane text |

Appearance's Paper and Cutout images use `Always`. In split view with an
open EPUB, “Show epub settings” chooses whether its text groups replace the
focused format's Text group; that choice lasts only for the settings opening.

A new setting picks its `Applies` once; nothing else changes.

Away from the books, the library's and the dictionary's bars carry a
Settings button (and Cmd/Ctrl+, works there). It lists only the tabs those
pages use: Read aloud with its voice models, Highlights, Vocabulary,
Dictionary, Languages, AI and AI models (`Tab::beyond_books`). The dictionary's page
opens it on Dictionary. A link to any other tab opens the full list.

## Folds

`fold` is the shared disclosure primitive. `fold::head` draws a title row
(`Head::Title`), a two-line row (`Head::Row`), or a section (`Head::Section`);
`fold::body` eases its contents open and shut. `fold::state` and
`fold::paint_chevron_turn` let rich custom heads share that motion without a
new fold variant. `fold::rows` keeps chosen rows visible while others grow in,
clipped and fading, and takes clicks only once wholly shown. Settings' Voice
engines (keeping the engine in use and the tab shown) and the library menu's
Sort by (keeping the order in use, its direction below) use it. Model/provider
editors, AI Dictionary looks, Notes and Shortcuts groups keep their specialized
contents on the same state and body; Shortcuts search and go-to still force or
reveal their group.

## Tooltips, toasts and the menu

The reader's View & tools menu presents title-bar pinning and distraction-free
as switch rows with accessible on/off state. Distraction-free hides the bar and
its menu when enabled; Escape or its shortcut returns it. Settings and Keyboard
shortcuts share a two-up footer. The version remains factual: no update status is
shown without an update check.

- **Tooltips.** `shared::tip`: a chip on `surface` with a `line` edge,
  radius 6, 12 pt text, the shortcut beside it in `muted`. 350 ms delay.
- **Toasts.** `crates/ui-egui/src/toast.rs` and `toast/`. They stack in the
  bottom-right corner of the panes, 12 pt in, above the page bar in the
  reader; 320 pt wide and 44 pt tall, with 12.5 pt message text.
  - **Card.** The tone icon and edge mark each card. The card is the
    theme's paper (`surface`); a bold block of its green, amber or red
    (the tone mixed 45%, or 55% for errors, into the paper) covers it and
    shrinks right to left, its edge feathered, to show the time left, so
    the paper shows more as it goes. The words stay legible on both. In
    the opened list a card's tone drains into the paper instead. The tone
    stays in its mark, count and action. An action such as
    Undo shows its shortcut; a dismiss button remains available.
  - **Pile and fan.** The newest is in front, with older cards peeking behind
    and a count badge. Hover fans the pile into a paused list; click the pile
    or badge to keep it open for keyboard and touch. The header clears all,
    and the list scrolls past its height cap. Repeats deduplicate and at most
    12 are kept.
  - **Player island.** Short player confirmations rise from the player when
    they fit and their space is clear. Long messages, a compact player, other
    notifications and conflicts use the regular corner stack instead.
  - **Swipe.** A card dragged right past 96 pt, or flicked, flies off;
    shorter, it springs back. A pull left barely moves it.
  - **Never over what was summoned.** When an open menu, a word or
    dictionary card, a note, the highlight bar, the selection bar, the
    page's right-click menu or the "Table ahead" prompt would sit under the
    stack, the toasts leave at once with their usual fade, their time cut
    short (`toast::keep_clear`). Toasts that come meanwhile wait and come in
    once the corner is clear, with their full time; one kept waiting longer
    than it would have shown is dropped.
  - **Corner bed and conflicts.** Toasts sit at their usual spot in the
    corner (`toast::bed`). When chrome is idling in the toast bed, it eases
    aside or narrows automatically (the player shrinks; the dictionary
    window shifts left), easing back to its place once toasts leave. When a
    user manually widens the player or drags the dictionary into the toast,
    the toast plays its outro and disappears immediately.
  - **Above what was summoned.** Whatever asks to stay clear of toasts
    (`toast::keep_clear`) also lifts the player: over the selection bar on
    the library page it glides up and glides back down once it's gone.
  - **Out of the way.** The stack takes the pointer only over its cards and
    badge. While something on the page is carried near it, it fades to 30 %
    and lets the pointer through, so drops beneath it still work.
  - **Time.** Up 3.5 s, 6 s for errors and for cards with an action.
    Hovering, the open list or a drag stops every clock, and at least
    1.5 s is left after. They come in with a 200 ms rise and fade.
- **Read-aloud question.** `read_aloud/ask.rs`. When Skip tables, lists,
  figures or asides is set to Ask me, reading pauses at one and a 44 pt
  pill rises 8 pt into place 10 pt above the player: the part's mark in a
  soft accent round, "List ahead" (or Table, Figure, Aside), a quiet Read
  and a filled accent Skip. Play or Next mean Read, Esc means Skip, and a
  changed setting answers it. Inside both a list and a figure, the outer
  one is asked about first.
- **Read-aloud player width.** It starts as narrow as it goes: 300 pt, or
  the steps, play, a short track and stop if wider; the full card opens to
  380 pt. Dragging a side sets a width (300–960 pt) that every shape keeps,
  and the time left and speed come back as room allows. A double-click on
  a side resets it to the narrowest.
- **View & tools menu.** The last button in the bar (`view_menu.rs`). It
  holds full screen, the keyboard shortcut list and the version; Open…
  is left to Ctrl+O (⌘O) alone. When the bar is narrow, Settings, Search
  and the splits fold into it, leftmost first, so the title keeps 160 pt.
- **Shortcuts.** `keymap.rs` is the only table: the handler, tooltips and
  the list all read it, so they cannot disagree. macOS shows symbols (⌘,),
  other desktops words (Ctrl+,).
- **Shortcut sheet.** "Keyboard shortcuts" in either View menu, or Ctrl+/
  (⌘/), opens a centred modal (`shortcuts.rs`) instead of unfolding a list in
  the menu. Groups (Moving around, View, Find, General, Panes, Controls) sit
  in two balanced columns, one when narrow; every key for an action shows as
  a key cap. The filter takes focus, matching action names, group names or a
  whole key. Esc, the backdrop, ✕ or its own key close it; page keys stay
  inert behind it.
- **Selection bar icons.** The bar over selected text shows icons alone at
  every width; each name is its tooltip and accessible label. Words made it
  far too wide.
- **Modals.** Every sheet, alert and window-sized panel is a
  `modal::Dialog`: centred, on `surface` with a `line` edge, the large radius
  and the window shadow, over one backdrop (black at 48, 90 in dark). Its
  parts are shared too: the heading with an optional mark, the switch card,
  and the filled and quiet buttons. A test refuses `Modal::new` anywhere else.
- **Remove alert.** Removing asks in a small centred alert
  (`library/remove_alert.rs`), fixed at 440 px so it never jumps. It holds the
  question by name ("Remove “Dune”?"), one line on what happens to the files,
  and switches only where they mean something: "Remove everything inside" for
  a shelf with contents, and "Erase highlights and reading position" when
  there is any. Both start off each time; the erase switch turns its card red
  and the button to "Erase & remove". No counts, sizes or shelf lists. Enter
  removes, Esc or Cancel keeps, and a short toast follows.
- **Import sheet.** A short form (`library/import_sheet.rs`, 460 px): the
  folder as a field the whole row of which picks another; format checkboxes,
  ticked ones counted; "File size larger than" with its dial on one line;
  "Read books in place" with "Check for new books" nested under it; then the
  folder structure as two radios. Each answer has one small line under it,
  no paragraphs. Import stays off until a format is ticked; Enter imports.
- **Dictionary card, compact.** 300 px wide with tighter padding; the
  languages sit on the word's line before ✕. Burmese and other tall scripts
  draw answers at 1.05× the text size, not 1.15×: they run taller at a size.
  An AI dictionary row has the AI card's layout (`ai_said.rs`): Meaning,
  synonym chips, Usages. A small accent "AI" sits in the footer after the
  *1 of N* pager, with a pencil that opens the entry's editor. A pair no
  pack can swap (English to English, or a language only the AI dictionary
  keeps) shows no swap.
- **Long highlights.** A notes-panel quote stops at three lines and a note at
  four; a cut row ends in "Show more", which opens it in place, then "Show
  less". The row's accessible label always carries the whole text.
- **Shaped text in panels.** Burmese, Thai, Arabic and Indic text egui would
  garble goes through `shaped.rs`: notes, chapter titles in Contents and the
  notes headings, Library titles, and the AI card's word, meaning and usages.
  Heights come from a cheap measure; a texture is drawn only once on screen.
  Search does not wash words in shaped text.
