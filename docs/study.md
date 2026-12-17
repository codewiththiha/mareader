# Study tools

> **Index:** [`AGENTS.md`](../AGENTS.md) · [`Docs map`](README.md) · **Related:** [`study-mode.md`](study-mode.md) · [`assist.md`](assist.md) · [`selection-ai.md`](selection-ai.md) · [`page-ai.md`](page-ai.md)

Reading aids: explain a word in place, keep it marked, look words up in
offline dictionaries, and shade words above a chosen CEFR level. The parity
entries are `study.*` in `parity/mareader-features.toml`.

## What mareader does

- **Selection menu.** Any non-empty selection gets a small icon bar
  centred 10 px under it: Copy, Explain with AI, Look up. It hides while a
  card is open and when the selection scrolls away. A right-click on a live
  selection belongs to the bar, not the system menu.
- **Explain.** Only one word: trimmed, no inner whitespace, at most 60
  characters; anything else gets a toast saying so. The word and about 60
  characters either side go to the model, which answers part of speech,
  the word's common meaning, 2–5 synonyms, 2–3 usages that use the word
  itself and whether only this book uses it, as JSON. The sentence is
  there only to tell which word and class are meant; the meaning is the
  dictionary's, never what the word means in the story.
- **Marks.** Explaining a word marks it where it stands. The same word in
  the same spot reuses its mark. A click on a mark opens its card again; a
  right-click offers "Remove highlight", with Undo in the toast; while its
  answer is coming it offers "Cancel" instead, which stops the request and
  takes the mark away, the word back in its CEFR colour, with no Undo. An
  ask that fails takes its never-answered mark away too; its card stays
  with the error, and Try again marks the word again. Ask again on an
  answered mark keeps the mark and its old answer if it fails. Any other
  removal stops a pending ask. Long press selects many marks to remove at
  once.
- **Card.** The word, then Meaning, Synonyms (chips) and Usages; a shimmer
  while waiting; an error with Retry when retrying can help. Escape or a
  press outside closes it. Answers are saved with their mark (see "Saved
  answers" below); failures are not kept.
- **Answers.** Configured AI models in Settings › AI models (hosted providers,
  OpenAI-compatible local servers, or macOS Apple Intelligence via `fm-bridge`);
  when unconfigured, the card links to model setup.
- **Dictionaries.** Parquet packs downloaded with mirrors and resume,
  converted to SQLite, looked up on click or hover.
- **CEFR.** A tagger and a word-level table shade words at or above a
  chosen level; a click explains.

## Where it lives

| Piece | Home | Why |
|---|---|---|
| The one-word rule, context, the answer's shape and limits, the `Explainer` contract | `crates/study` (L1) | pure rules, no egui, tested alone |
| Mark records | `crates/library` | every synced row lives in one store, merged and absorbed alike (`docs/sync.md`) |
| Bar, card, mark layer | `crates/ui-egui/src/study/` | egui; one place hooks into the page view |
| Packs, downloads, conversion, lookups | `crates/dict` (L1) | threads and SQLite, no egui; the browser lists packs only |
| Lookup card, Dictionary panel, Settings › Dictionary | `crates/ui-egui/src/dict/`, `settings_window/dictionary.rs` | egui |
| Study mode's batches, decks, keys and recall | `crates/study/src/mode` (L1) | pure rules; see [`study-mode.md`](study-mode.md) |

The `study` crate is the "gloss requests and marks" row of
`docs/architecture.md`; the marks' records join the library's rows so a
sync carries them with the books they belong to.

## Marks

A mark is a synced record: an id, its book (stamped, so merging two
copies of one book can move marks), the word, its context, where it is,
when it was made, and `alive` (stamped, so a removal and an Undo merge
like a membership). Unknown fields from newer builds are kept.

Where a mark is depends on the page:

- **A PDF** keeps the page and the word's box in page units. Text read
  again lands in the same place, whatever the zoom.
- **A book** keeps the block and the byte range in its text, the same
  terms as a position. Re-typesetting moves the word to another page; the
  mark follows, because the page is found from the block each time.

Every character of a book's page knows its block and byte, so a selection
turns into a range and a range back into boxes on whichever page shows it.
Table cells have no such place; a word in one is explained, not marked.

## The answer

`Explainer::explain(word, context)` answers once, on a worker thread:
`Ok(WordInfo)` or an error with a kind, a message for the card and whether
Retry can help. `WordInfo` is clamped as mareader clamps it: meaning 1200
characters, 16 synonyms of 80, 8 usages of 400, cut text ending in "…".

- `Unavailable` explains nothing and says why. It is what every build has
  until the Apple bridge lands.
- `Canned` answers from a small table, for tests and shots
  (`explain=canned`); the word `fail` gives a retryable error.

## Capabilities

| Capability | Summary | Check |
|---|---|---|
| Selection bar & marks | Selection bar (Copy, Explain) on PDFs and books; Explain marks the word and opens its card; marks drawn in the gloss colour and opacity, kept per book as synced records; a click opens a mark's card, a right-click removes it with Undo | select a word, click Explain: it's shaded and a card opens; click elsewhere, click the shading: the card is back; right-click it, Remove highlight, then Undo; `pdf=sample:5 explain=canned selection=0:quick gloss=open` in shots |
| AI answers | Apple Intelligence through `fm-bridge` (macOS) or OpenAI-compatible servers everywhere, the card filling as the answer streams, Retry | configure a provider in Settings › AI, select a word, Explain answers in place |
| Highlighters | Full, half and underline looks; user highlights from the selection menu on PDFs and books; Settings › Highlights for each pen's colour, menu buttons and colour-on-click; reserved AI look; multi-mark removal | select text, click Highlight or Underline: it stays after a relaunch; add Half in Settings and it joins the menu; change a colour and highlights follow live |
| Offline dictionaries | Dictionary packs downloaded with mirrors and resume, converted to SQLite, Look up in the selection bar, lookup card and Dictionary panel | download a pack, select a word, Look up |
| CEFR vocabulary shading | Word-level dataset and role tagger, level setting, reserved highlighter look (red by default), click to explain, hover to look up with a set wait | turn CEFR on at B2: harder words are shaded; click to explain, rest to look up; `pdf=sample:5 cefr=<dir> workers=0` in shots |

## Detailed study sub-specs (`docs/study/`)

| Sub-document | Topics covered |
|---|---|
| [`study/dictionary-and-vocab.md`](study/dictionary-and-vocab.md) | Selection bar, AI answers, AI dictionary, saved answers, cross-language meanings, pronunciation, and study-mode bridge |
| [`study/marks-and-notes.md`](study/marks-and-notes.md) | Notes, single & batch highlight restyling, Markdown/CSV exports, bookmarks, and note search |
| [`study/reader-and-space.md`](study/reader-and-space.md) | In-reader study-mode UI (`crates/ui-egui/src/study_mode`) and the Space words/notes rooms |

## Highlighters

Asked for by the owner (2026-10-16) for slice 3; the CEFR half lands with
slice 5.

- **Three looks:** **full**, a square fill per
  line of text at half opacity; **half**, the same fill over the lower half
  of the line only; **underline**, a thin line under the text. No
  strikethrough (owner). They replace today's rounded mark fills.
- **Your own highlights.** The selection menu offers Highlight and
  Underline by default; Half can be added. A highlight covers any
  selection, not just one word, on PDFs and books alike, and is a synced
  record like a mark.
- **Settings › Highlights.** Each highlighter's default colour; which
  buttons the selection menu shows and in what order (Copy and Explain
  too); and what a click does: use the default colour, or show a colour
  row each time.
- **Reserved looks.** AI marks (owner) and, from slice 5, CEFR each pick
  a highlighter and a colour. That pair is then not offered for your own
  highlights, so nothing you highlight can pass for an AI mark or a CEFR
  word. AI marks default to a full violet highlight.


## Highlighter behaviour

- **Records.** A highlight is a mark with `kind: highlight`, its `pen` and
  maybe a `color`; marks saved before keep reading as Explain marks. Its
  spot spans pages: `Chars` keeps a PDF's `[page, char]` from and to,
  `Blocks` a book's `[block, byte]`, so type changes find it again. The
  same text with the same pen is one highlight; another pen is another.
- **Colours.** A highlight made with "Use its colour" keeps none and
  follows its pen's colour in Settings. One picked from the colour row
  keeps it. A kept colour that later meets a reserved look is drawn in
  its pen's colour instead.
- **Drawing.** Fills are square, at Fill strength (50% by default, 20 to
  80%); half fills the lower half of each line; underlines are solid, about
  8% of the line high. Highlights are drawn first and AI marks over them.
- **Under the ink (2026-10-22).** Fills, CEFR shading included, lie under
  the page's text as a highlighter's do: the page pass multiplies them on
  light paper and screens them on dark, so marked words keep their own
  ink. On dark pages a fill starts at 80% of Fill strength and is capped
  so the ink keeps 4.5:1 against it, or 60% of the page's own contrast
  when that is lower; on light pages black ink stays black. The settings
  preview uses the same rule (`PageTone::mark`). Without a GPU, fills fall
  back to a translucent box on top.
- **Lifted on dim pages (2026-10-22).** Where a page's ink is darker than
  its dark paper, as in Dim, no blend can make marked text readable, so a
  highlight redraws the page inside its box: the paper becomes the pen's
  wash at Fill strength and the ink near-white, the wash darkened until
  that ink keeps 5:1. PDFs, books and CEFR shading share it.
- **Clicks.** A click on an AI mark opens its card, as before; a click on
  your highlight opens its menu with Remove highlight, with Undo.
- **The bar** shows the menu's buttons in order, each pen's button with
  its colour underneath. With every button hidden no bar shows; Copy's
  shortcut still works. With "Choose a colour each time" a pen opens a
  colour row: its own colour, then the palette, without reserved pairs.
- **Settings › Highlights.** Each pen's colour (eight preset colours or
  a custom one), Fill strength, the click choice, the menu's buttons with
  show switches and up and down, then the AI's pen, colour and the card's
  spacing. Reserved pairs show crossed out. The AI cannot take a pen's own
  colour; if the AI moves to a pen whose colour it holds, that pen moves
  to the next free colour.
- **Left for later.** Selecting many marks to remove at once moves to the
  next study slice.
- **Checks.** Unit tests cover the records, old rows, spans and reserved
  pairs; kittests highlight and underline from the bar, remove with a
  click, pick from the colour row, set the tab, and stage highlights with
  the `highlight=full|half|underline` option after `selection=`.

## Dictionary

- **Packs.** Nine, English to Burmese, Chinese, French, German,
  Japanese, Korean, Russian, Spanish and Thai, built in
  [mareader-dict-packs](https://github.com/codewiththiha/mareader-dict-packs)
  (its docs name each source and licence). Each comes from GitHub, then two
  jsDelivr mirrors, all pinned to one commit of it, two tries each. A
  download resumes from its part file when the server honours the range and
  its start matches; anything that isn't a parquet at both ends is dropped
  and the next mirror tried.
  Pause keeps the part, Cancel and Remove delete it.
- **Conversion.** The parquet is streamed row by row, by column
  name (word and definition required; part of speech, romanization and
  sense if present), into `<id>.db` beside it, then the parquet goes.
  Empty words or definitions are skipped and cells cut at 2,000 chars.
  A whole download found at launch converts then; a leftover table half
  built is deleted.
- **Look up** joins the selection menu after Explain, saved menus too
  (settings v3). It takes the selection, one line, edge punctuation
  trimmed, up to 60 characters, and opens a card beside it; nothing is
  marked. The card answers in Default language, else the first other
  language a pack holds. The word's scripts name its language: Burmese,
  Korean, Thai, Cyrillic for Russian, kana for Japanese, Han alone for
  Chinese (Japanese when only it is downloaded); Latin is read as English.
- **Marks.** A mark drawn over a letter, as Russian packs write the stress,
  is no part of the word asked: "вода" finds "вода́" and shows it as
  found, not as a near miss. A table an older build wrote (layout 1) is
  rewritten where it lies when the app next starts — its rows re-folded
  and the table restamped — so nothing is downloaded a second time.
- **Routes.** One pack either way round, else two packs meeting at
  English, so Burmese reaches French; such answers say "via" the English
  word. A card takes exact entries, then prefixes, then near misses (two
  edits at most), marked "≈" with the entry found. Repeats show once.
- **The card** closes on Escape, a press outside, or a scroll. Without
  packs it offers Get dictionaries…, which opens Settings › Dictionary.
- **The Dictionary panel** searches as you type (180 ms after the last
  key): every pack or one, both sides, with substrings; or between two
  languages, each Automatic or chosen, with a swap. When nothing is found
  between languages it offers "Search as" each other language.
- **Settings › Dictionary** lists packs on this device, downloading ones
  included, by language name; the rest wait in a More languages fold,
  open while nothing is downloaded. Rows offer Download, progress with
  Pause and Cancel, Resume, Remove and Try again, then Default language,
  offered only for downloaded packs.
- **Picking several marks**, left from slice 3. A long press on a mark
  (half a second) or Select several in its menu starts it: picked marks
  get a ring, a click toggles one, and a bar offers This page, All,
  Remove (N) with Undo, and Done. Escape stops picking.
- **Left for later.** Lookup on hover over CEFR words comes with slice 5;
  a browser lists packs but can't download them.
- **Checks.** The dict crate's tests convert both fixture packs, serve
  downloads from a local server (mirrors, error pages, a dropped
  connection resumed, pause and cancel), and ask cards, bridges and
  searches; kittests look up from the bar, follow Get dictionaries…,
  remove a pack, search in the panel, and pick and remove marks.

## Vocabulary

- **The dataset.** Settings › Vocabulary downloads mareader's word levels
  (about 2.9 MB, some 248,000 senses) and the role tagger (about 6.7 MB)
  from the cefr-rs repository, then two jsDelivr mirrors, through the
  same resumable fetch as the dictionary packs. The parquet becomes
  `cefr.db` in `<data>/vocabulary/`; a whole download found at launch
  converts then. Pause, Cancel, Resume, Remove and Try again act on both.
- **One download.** The tab shows both files as one Word data row at its
  top, with one progress bar over both. The shading options appear only
  once the levels are in, and go again when they are removed. Levels kept
  from before the roles model existed say "Word roles missing" and offer
  Download for the rest.
- **Shading.** With the switch on, a word whose level is above My level
  (A2 to C2, B2 by default; C2 shades nothing) is shaded on PDFs and
  books alike using its reserved pen (Highlight, Half highlight, or
  Underline) and colour. A word counts as hard when it, a
  contraction's base or a part of a hyphenated compound is.
  Pages are planned once per text layer, level, dataset and the reader's
  words, and capped at 5,000 words; levels not yet known are asked off the
  frame and the page repaints when they land. A word the reader memorized
  is not shaded — they said they know it — and un-memorizing it brings the
  shading back with the words' next change. It is the same spelling that
  goes: a memorized *run* still leaves *ran* and *runs* shaded, since each
  is a word of its own.
- **Reserved.** Like the AI's look, the CEFR look can't be taken by a
  highlighter, and the two can't share one. Settings › Vocabulary picks
  its pen and colour, offering neither a pen's own colour nor the AI's.
- **Under your marks.** Shading is drawn beneath highlights and AI marks;
  a hover or click on a word under a mark goes to the mark.
- **Click to explain** (on by default): a click on a shaded word asks the
  AI as Explain does and marks the word, the AI mark drawn over the
  shade. With no model, or none that has a key, the switch reads off: a
  click on a shade is a click on paper, and the shade keeps its pen. The
  card shows the word's class from the AI's answer (the tagger's until it
  comes), then that sense's CEFR level beside it.
- **One word class everywhere.** Every card names a word's class by one
  rule: the AI's answer, else the tagger's reading in the sentence, else
  the word's dictionary rows. Explain and AI decks both ask the AI for
  every word's class, with the same field, and give it the tagger's class
  as a guess where there is one; the AI's answer replaces it. The
  dictionary is asked only when neither named one, and on the web, which
  has no tagger, at once. Short and long dictionary cells
  read alike ("v", "verb", "v.", "transitive verb"); a cell naming no
  class (a prefix, a phrase) gives none. The class shows only when one
  source names it. On a deck it is the card's class too: two cards that
  settle on one class join, and a memorized word stays out under the class
  it settled on. A recall saves its word with the class it showed.
- **The glow.** While any AI mark's answer is coming (a click on a shaded
  word, or Explain), the word's edges glow: rainbow light flaring from it,
  reaching further where it burns brightest, circling it,
  easing as it goes, its colours wandering slowly. Shutting the card never
  cancels the ask and the glow stays; the answer waits on the mark, no
  card pops back, and the glow opens into a full ring and fades. Small
  words light the whole ring with the colours turning round it.
  Its colours come from the look (`Appearance::glow_palette`): the accent
  takes the nearest of Google's blue, green, yellow and red, a tint bends
  the rest, and darker paper turns them softer and brighter, added to the
  page as light, so one rule fits Light, Dim, Dark, Black and every tint.
  `glow.rs` paints it round any outline: one mesh of a few hundred
  vertices, woken only as often as it visibly moves (24 to 60 a second),
  breathing in place with reduced motion. Shots: `explain=slow:20000`.
- **Out of view, the AI stack.** While neither the glow nor the word's
  card is on screen, the ask is a line in the pane's corner stack
  (`docs/study-mode.md`, The corner stack): *Explaining “quick”* with
  *Cancel*, which stops the request at once, with a toast, and takes a
  never-answered mark away. An answer landed meanwhile waits as *Explained “quick”*
  for 10 s; *View* turns back to the mark and opens its card. A glow on a
  thumbnail doesn't count.
  The card open as the answer lands leaves no line: there is nothing to
  open.
- **Rest to look up** (`dictionary.hover`, on by default): resting on a
  shaded word opens its dictionary card, once per rest, after
  `dictionary.hover_delay_ms` (160 by default, 0 to 1000 in Settings ›
  Vocabulary › Hover card). The wait is paid once a visit: moving from
  word to word shows each card at once, as the app's tooltips do, until
  the pointer leaves the words for longer than 0.4 s. It never replaces
  a Look up or Explain card and waits for a dictionary that can answer;
  leaving the word and its card (8 points of slack) or a press outside
  closes it.
- **Left for later.** A browser shows the tab but can't download; word
  roles for books in other languages.
- **Checks.** The cefr crate converts a fixture parquet, plans hard words
  and drives the service end to end; kittests shade a fixture page,
  explain on a click, open the dictionary card on a rest, and set the
  level, the look and Remove in the tab.
