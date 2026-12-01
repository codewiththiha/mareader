# Study: Notes, Highlight Restyling, Exports, and Bookmarks

> **Index:** [`AGENTS.md`](../../AGENTS.md) · [`Docs map`](../README.md) · **Parent:** [`docs/study.md`](../study.md) · **Related:** [`dictionary-and-vocab.md`](dictionary-and-vocab.md) · [`reader-and-space.md`](reader-and-space.md) · [`../library.md`](../library.md)

## Notes

A note is the reader's own words on a highlight. It is one more stamped
field of the mark (`note`), so it saves, merges and syncs with it, and it
hides and returns with the mark.

- **Note** in the selection bar highlights the words in the bar's first
  pen, then opens a draft beside them, with a caret pointing at them.
  The draft quotes the words under a rule in the highlight's colour.
  Save, or Ctrl+Enter (⌘Enter on a Mac), keeps it.
- Cancel and Escape drop the draft. If Note made the highlight, the
  highlight goes too; one made before stays.
- A press outside the draft keeps it: typed words are never lost by a
  stray click. While a draft is open it stays, even if its words scroll
  away.
- A noted highlight shows a small badge in its colour in the margin beside
  its last line, never over text; with no margin it sits raised and small
  over the line's end.
  Clicking the highlight or the badge shows the note, with Edit and Delete.
  Delete offers Undo.
- The mark menu offers Add note or Edit note; AI marks take no notes.
- The **Notes** panel lists the book's highlights in reading order, each
  with its page and note. All and Notes filter the list. A click goes to
  the page; the right-click menu edits, deletes or removes.
- Settings v4 adds Note to saved selection bars after Look up.

## Restyling a highlight

Right-click a highlight to change its look at any time. The menu opens on
its pen and colour; each choice applies at once, and the menu stays open so
looks can be compared.
It opens under the highlight, or above it near the window's foot, so it
never hides the words being restyled.

- **Pens.** Highlight, Half and Underline sit in one segmented row, named
  under their icons. Each shows the colour the highlight would take.
- **Colours.** The pen's own colour comes first, then the palette. The
  colour shown is ringed. Choosing the pen's own colour stores none, so the
  highlight follows the pen if Settings change it later.
- **Reserved looks.** A pen and colour pair kept for AI marks, CEFR
  shading, or standalone notes is shown struck out and can't be chosen; its
  tooltip says what keeps it. A new pen keeps the colour unless that pair
  is reserved; then it takes the pen's own colour.
- AI marks keep the AI's look: their menu has no pens or colours.
- The look is a stamped field of the mark (`style`), so the latest restyle
  wins when libraries merge.

## Exporting highlights and notes

The Notes panel's header has **Copy all** and **Export…**. Both take the
list as shown: with the Notes filter on, only noted highlights go.

- **Copy all** puts Markdown on the clipboard and says how much it copied.
- **Export…** offers Markdown (.md), Plain text (.txt) and JSON (.json),
  then the system save dialog, named after the book. A toast says where
  it went, or why it couldn't be written.
- Highlights follow reading order, under their chapter from the outline.
  Each has its words on one line (a PDF's line breaks are layout), its
  note, and its page. JSON adds the pen, the colour and when it was made.
- The browser preview can't write files; it says so.

## Bookmarks

A bookmark keeps a page to come back to.

- **Bookmark this page** is the ribbon at the end of the page bar, or
  Cmd+D (Ctrl+D). On a bookmarked page the button shows pressed, and
  the same button or key takes the bookmark back, with Undo.
- A bookmarked page hangs a ribbon from its top edge, in the accent.
- A PDF bookmark keeps its page. A book's keeps the text its page
  started with, so it stays with that text when the type changes.
- The Notes panel lists bookmarks among the highlights in reading order,
  each with its page and chapter. A **Bookmarks** filter appears once
  there is one. Click goes to the page; right-click adds a note or
  removes the bookmark.
- Exports and Copy all carry highlights only.
- Bookmarks are stored as marks and sync like them. An older build
  skips them rather than failing to load.

## Restyling several highlights

Select several's bar has **Style…** beside Remove. It opens the same
pens and colours as a highlight's menu, for every highlight picked.

- A pen restyles each highlight, keeping its colour unless that look
  is reserved; then it takes the pen's own colour.
- A colour goes to each highlight whose pen may take it; the rest stay.
  The toast says so: "Restyled 1 of 2 highlights".
- A colour is struck through only when every pen in the group keeps it
  for AI marks or CEFR shading. With one pen in common, that pen and the
  shared colour show as current; mixed, none does.
- AI marks in the selection keep their look. Style… is off when no
  highlight is picked.
- Undo in the toast puts every look back. Picking goes on after either.

## Finding notes

The Notes panel reads like a notebook as a book's highlights grow.

- **Chapters.** Rows sit under their chapter from the outline, each heading
  with how many rows follow. A book with no outline lists them unheaded.
- **Search.** The field under the filters keeps rows whose words, note or
  chapter hold every word typed, in any case; matches are washed in the
  accent. Escape or × clears it. It narrows within the filter chosen.
- Copy all and Export take what the search leaves, like the filters.
