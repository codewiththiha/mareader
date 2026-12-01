# EPUB: Plain-Text/Markdown Conversion, Footnotes, and Image Viewer

> **Index:** [`AGENTS.md`](../../AGENTS.md) · [`Docs map`](../README.md) · **Parent:** [`docs/epub.md`](../epub.md) · **Related:** [`../epub-layout.md`](../epub-layout.md) · [`../epub-support.md`](../epub-support.md) · [`../library/ingestion-and-covers.md`](../library/ingestion-and-covers.md)

## Text files as EPUBs (owner request, 2026-10-14)

Markdown and plain text open by converting them to an EPUB in memory,
then opening that EPUB like any other book. Every EPUB setting applies,
with no second pipeline (`crates/epub/src/convert/`).

**What it does.** Plain text gets a paragraph style (a blank line, an
indent, or every line), hard-wrapped lines are unwrapped, and chapter
headings are found by heuristics. Markdown keeps footnotes and tables, a
chapter starts at each `#` heading, the contents come from headings to
`###`, the title and author come from front matter, and pictures are
packed. Legacy encodings are guessed.

- **Which files.** mareader's extensions: `.txt` and `.text` are plain
  text; `.md`, `.markdown` and `.mdown` are Markdown. They are told by
  name, because text has no signature; every other file is still told by
  its content. The open dialog offers them. A file is capped at 64 MiB
  (`MAX_TEXT`); past that it is refused as too large, like a large EPUB.
- **Encoding.** A byte order mark wins (UTF-8 or UTF-16), then valid
  UTF-8, then chardetng's guess (Windows-1252, GBK, Shift_JIS and so on)
  decoded by encoding_rs. mareader read everything as lossy UTF-8.
- **What gets built.** An EPUB 3 container with `content.opf`, a nav
  document and one XHTML file per chapter, stored uncompressed in memory.
  Nothing is written to disk. Each chapter starts a new page, as in any
  book.
- **Markdown.** pulldown-cmark with GitHub's flavour, as mareader rendered
  it: tables, task lists, strikethrough, footnotes, alerts, definition
  lists, and `{#id}` on headings.
  - **Chapters and contents.** Each `#` heading opens a chapter; text
    before the first one is a chapter of its own. Headings
    `#` to `###` make the contents.
  - **Ids and links.** Ids follow GitHub's slugs, so `[x](#a-heading)`
    lands even in another chapter. Footnote marks link to their notes,
    which sit where they were written, under a rule.
  - **Title and metadata.** The title comes from front matter, else the
    first heading to `###`, else the file name. The author and language
    come from front matter too; YAML or TOML, as mareader read it.
  - **Pictures.** Local pictures (relative or absolute paths, PNG, JPEG,
    GIF or WebP) are read from beside the file and packed: 32 MiB each,
    256 MiB in all. An `<img src>` in raw HTML, common in READMEs for its
    width, is packed the same way. Web pictures aren't fetched; their alt text shows.
  - **Shown as text.** Task boxes are drawn as □ and ■, which every
    bundled face has, in place of the bullet, as on GitHub: the XHTML
    reader now honours `list-style: none`, which EPUBs use too. Raw HTML passes through to the hostile-proof XHTML
    reader; it runs no scripts.
- **Plain text.** Markup is never read, as in mareader: `# x` is two
  characters.
  - **Paragraphs.** Decided by the text: blank lines if there
    is one per 20 lines or more; else an indent starts a paragraph if one
    line in 20 is indented; else every line is one.
  - **Wrapped lines.** A paragraph joins into one when at least four
    breaks in five fell where the next word wouldn't fit the file's width
    (its 95th-percentile line). Verse breaks where the next word would
    have fit, so it keeps its lines, and their indents. A word hyphenated
    at a wrap joins without a space.
  - **Headings.** One-line paragraphs: `Part`, `Book` or `Volume` with a
    number are level 1; `Chapter`, `Act`, `Section`, `Canto`, `Scene` or
    `Letter` with a number, a word such as `Prologue` or `Epilogue`, or
    `第…章` style lines are level 2. So are a lone numeral where blank
    lines are the paragraph breaks, and a line in capitals with two or
    more blank lines before it (`COMMENT ON THE POEM.`, but not a
    signature after one). Each heading opens a chapter. A file with none
    gets one entry, its title.
  - **Title.** The file name.
- **Not built.** The converted EPUB isn't saved: a library copy can come
  with M5 if wanted. Strikethrough shows as plain text, as `<del>` does
  in any EPUB here. The system isn't asked to open `.txt` or `.md` with
  mareader; mareader registered only `.pdf`.
- **Proof.** `crates/epub/tests/convert.rs` opens Project Gutenberg's
  *The Raven* as plain text (CRLF, wrapped prose, verse, headings in
  capitals) and `river.md`. Unit tests in `convert/tests.rs` cover
  encodings, paragraph styles, headings, front matter, chapters, links,
  footnotes and pictures. The session tests open both formats by name.

### Text file edge cases (2026-10-15)

- **Names that say more.** Chinese novels are named `《河流》作者：林.txt`,
  `《河流》[林].txt` or `【河流】作者:林.txt`: the title and author come
  from the name. A copy mark goes: `notes (1).md` is titled `notes`.
- **Labelled lines in the head.** Within its first 40 lines, a plain text's
  `Title:` and `Author:` lines (or `书名：`, `标题：`, `作者：`) win over
  the name, as front matter does in Markdown. Project Gutenberg's files
  carry them, so *The Raven* is titled "The Raven", by Edgar Allan Poe.
- **Chinese headings.** Numerals include the traditional and formal forms
  (`两`, `兩`, `萬`, `貳`, `拾` and kin). Units that are also measure words
  (`卷`, `部`, `集`, `本`, `册`) head a part only when a space or colon
  parts them from the title or nothing follows, so `第一本书记载着…` stays
  prose. A title runs 36 characters at most after its unit, and a line
  ending in `。`, `，` or `；` is a sentence.
- **A missed heading style costs only its own chapters.** Lines are judged
  one at a time, so an unknown style joins the chapter before it; the
  book's other headings stand.
- **No chunking of heading-less files.** A book is one list of blocks
  however many chapters it has, so splitting a long file into chapters of
  100 paragraphs would buy no speed and fill the contents with numbers.
- **Same text, same bytes.** The zip's dates and the package's modified
  date are fixed, so a file converts to identical bytes every time. The
  library relies on this to cache the result (`docs/library.md` section Text
  files in the library).

## Footnotes (owner request, 2026-10-18)

A click on a footnote's mark opens the note in a card on the mark, its
caret pointing there, instead of jumping away from the page.

- **Which links.** A link marked `epub:type="noteref"` or
  `role="doc-noteref"`; one to an element marked as a footnote, endnote
  or note (EPUB or ARIA); or a link whose words look like a mark ("3",
  "[12]", "*", "iv") pointing at an id. A mark-like link to a heading,
  or to more than three blocks, is a cross-reference and still jumps.
- **What shows.** The element the id is on: every block it holds, up to
  12 blocks and 2,000 characters. An id inside a paragraph shows that
  paragraph from the id on. Arrows back to the mark are dropped.
- **The card** reads at the page's size, scrolls when long, and has
  **Go to page N** for the note in its place. Escape, × or a press
  outside closes it; so does scrolling its mark off screen.
- Markdown files mark their footnotes this way when converted.

## Pictures opened large (owner request, 2026-10-18)

A double click on a book's picture opens it over the window, dimmed
behind, at its own pixels rather than the page's size for it.

- **Zoom and pan.** The wheel or a pinch zooms about the pointer; a drag
  pans once the picture outgrows the window. A double click switches
  between fitting the window and one pixel per point (or twice the fit,
  for a picture already enlarged). Fitting enlarges at most four times;
  zoom stops at eight points a pixel.
- **The bar** at the foot: Zoom out, the zoom (pressed, one pixel a
  point), Zoom in, Fit to window, Close. Keys: `+` and `-` zoom, `0` fits, Escape closes; a click
  beside the picture closes it too. The app's other shortcuts wait
  while it's open.
- **Decoding** runs on its own thread, up to 4096 pixels on the long
  edge (less if the graphics card's textures are smaller), so a large
  picture never stalls a frame; a spinner shows until it's ready.
- **PDFs.** The text layer also lists where a page draws its images. A
  double click on one, away from any word, draws that box of the page
  at up to eight pixels a point and opens it the same way. Where images
  overlap, the smallest is taken, so a figure on a scanned page opens
  rather than the whole scan.
