# Study mode

> **Index:** [`AGENTS.md`](../AGENTS.md) · [`Docs map`](README.md) · **Related:** [`study.md`](study.md) · [`study/reader-and-space.md`](study/reader-and-space.md) · [`assist.md`](assist.md) · [`page-ai.md`](page-ai.md) · [`selection-ai.md`](selection-ai.md) · [`thumbnails.md`](thumbnails.md)

Study mode turns reading into vocabulary study. It comes from the lab's
`best-study-mode` prototype and is built in slices; this page describes what
has landed. Parity entries: `study.mode-proactive`, `study.mode-reactive`,
`study.space`, `study.mode-ai-cards`.

- **Proactive:** before each batch of pages, its hard words come up as cards.
  *Read now* unlocks the pages whenever the reader likes.
- **Reactive:** read freely, and recall what a shaded word means when you
  click it. The AI judges the answer.

## The rules (`crates/study/src/mode`)

Everything below is pure: the engine feeds it pages, levels and answers.

### Batches (`batches.rs`)

A batch is whole pages, and is stored as a text range, so a re-typeset keeps
it. A word is never studied after its page: a deck holds the words of its own
pages.

- **Words mode** (the default; an old *characters* setting reads as it)
  counts each page's hard words and breaks the pages the way line breaking
  spaces a paragraph's words (`even`, after Knuth and Plass). It keeps the
  sum of (words − Words per deck)² least over all the pages, not just the
  next batch, and among equal sums takes the fewest batches. At 12, pages of
  11, 2, 11 and 2 words make two batches of 13, not four. A batch of several
  pages stays under 1.5 times the target (`chunks`); a page with more stands alone. A batch spans up to 20 pages
  (`MAX_WORD_PAGES`). A word on several of its pages counts once; met again
  in a later batch, it counts again.
- **Pages mode** counts pages that carry text, 1 to 10 (`MAX_PAGES`).
- **In pages mode, light pages** (under 140 characters: a blank leaf, a lone
  heading) don't count and ride with a neighbour, and **a short tail** (under
  40% of the batch before it) merges into that batch, as long as it stays
  within 10 pages.
- **On a re-typeset,** unlocked progress rounds up to the end of its batch, so
  unlocked text never locks again.
- **Turning the mode on mid-book** starts the first batch at the page shown
  (`plan_from`). The pages before it read freely unless the lock is on. The
  start is kept as a book spot, so a re-typeset keeps it.

### Keys (`keys.rs`)

One card stands for one key: a lemma and its coarse class (noun, verb,
adjective or adverb).

- **The lemma** comes from folding common endings (`-ed`, `-ing`, `-s`,
  `-ies`, `-er`, `-est`, doubled consonants) against the words the level data
  knows. `acknowledged` becomes `acknowledge` only when `acknowledge` is known
  at the same band. A base at another band is another word, so `after` never
  becomes `aft`. The CEFR store stays as it is.
- **The class** comes from the Penn tag of the dataset's sense.
- **Proper nouns get no card:** a capitalised word inside a sentence reads as
  a name.

### Decks (`deck.rs`)

- **What makes a card:** the words the book's CEFR shading marks above *My
  level*, by the same rule (`mareader_cefr::word_band`). A name inside a
  sentence is the one shaded word left out. One card per key, with its
  count ("appears 3×") and the book's sentence of its first sighting.
- **Also as:** the same lemma in another class is its own card, linked by
  "also as".
- **Memorized words** are dropped when the deck is built, so a cached meaning
  never brings one back.
- **Order:** by count, then band, then reading order. A deck holds every
  word of its pages; 240 (`MOST_CARDS`) is a guard, not a cut.
- **Parts** (`open.rs`): a deck over 1.5 times *Words per deck* (the
  `chunks` rule) comes in parts of about that many cards, back to back
  before its pages. Words mode makes one only for a crowded page. Each part
  has its own time; the pages chip reads `4 – 6 · 1/2`, and the primary
  button says *Next part* (no ask) until the last part, where it is *Read
  now* again. A part whose time is spent turns to the next. Finishing keeps
  the cards marked *I know it* — those reach Space as memorized the moment
  they are marked — and a deck kept to open again holds the rest, unmarked
  cards leaving no row behind.
- **The allowance** (`Allowance`): with *Time limit on cards* on (the
  default), a deck has *Seconds per card* (25 by default, 5 to 120) for
  each card it opens with: 12 cards at 25 s get 5:00, 20 at 10 s get 3:20.
  Its time runs only while the deck shows and is kept across visits.
  Nothing waits on it: *Read now* works at any time. The old fixed
  *Minutes per deck* key is let go on load.

### Recall (`recall.rs`)

- **Verdicts:** correct, close or wrong.
- **Tries & hearts:** up to three answers are judged (`3` hearts beside the
  `[CEFR]` and `[POS]` blocks, flipping above or below so the minimalist
  `growing_input` stays flush with the word). Misses retry inline without an
  extra button click, showing a hint after the first miss, and morph into the
  meaning once all three hearts are spent. The tries belong to the *place* the
  word is printed at: a right answer kept at one place leaves the same word at
  another with all three hearts, and a place left without an answer records
  nothing and wears no ring. A place given up on — three tries spent, or its
  meaning revealed — keeps no shade there for the hour, and comes back shaded
  once the mode is turned on again; the same word at another place is
  untouched, opens with all three hearts and answers as any other.
- **I don't know (`?`):** the subtle `?` satellite reveals the meaning in one
  click and saves the word as missed.
- **One cross, one meaning.** The `✕` shows only while an answer is being
  checked, and stops that check and nothing else. It takes the `?`'s place, so
  the two never share the row, and the card the app writes for the word goes
  on behind the field whatever the reader does.
- **A correct answer** can ask "Add to memorized?".
- **A failed judge** costs no try and paints nothing: the word keeps the
  shade it had and wears no ring.
- **Quiet work.** Only a check in flight turns the word's ring; the card the
  AI writes behind the field shows nothing but its line in the corner, and
  that only when Settings › AI › Background work asks for it. That line is a
  status, not a job: it has no *View*, and clears itself 5 s after the work
  ends. Every other line keeps 10 s once it ends, View opening its own
  visual again.
  The open field says what it is doing on its own satellite bar. A card
  already being written when the field goes still lands and is kept: closing
  a field cancels nothing the app owes the word, and a place nobody answered
  leaves no field, no ring and no cross behind it.

### What each mode needs (`mode.rs`)

| Mode | Needs |
|---|---|
| Proactive | word levels, an English book, and an AI model **or** a downloaded pack |
| Reactive | word levels, an English book, and an AI model |

A deck's dictionary cards need a downloaded pack: the AI dictionary's own rows
extend a pack's coverage and never stand for one, since a card matched against
only those comes back with nothing. A machine with the AI's rows and no pack is
therefore asked for a pack, not handed a deck.

*Cards from* picks Auto (AI first), AI, Dictionary or Ask, and the choice
counts only while both are there: with just one, that one writes every deck.
*Ask* puts both in the middle when Proactive starts and takes the pick for
that run alone (`Run::chosen`), so the setting stays Ask; a writer that is
not set up is a link to its tab (Dictionary, or AI) in its button's place.
The AI counts once its writer is wired, so `mareader-cli`, which has none,
uses a dictionary pack. With neither, a deck fails and says what it needs; no
card is made without a meaning.

*Ask every time* (Settings › Study › Mode, the third button in the mode row
and the default a fresh reader gets) keeps the page menu's Study switch
from turning its mode on: two floating buttons ask Proactive or Reactive
instead (`ui-egui/src/study_mode/choosing.rs`). They drift like the satellite
blocks over the theme's own paper (`shared::wash`), the ground the deck's cards
are read on: the page is a ghost of itself while the question stands, so the
two buttons stand out by being lit rather than by the page going dark. That
ground is the asking pane's own cell: out to the bar above it and to the
window's edge where nothing stands between, and halfway to the pane beside it
where something does — a pane's page is drawn a gutter inside its cell, and a
ground that stopped at the page fell short of the bar. A pane too narrow to
hold the pair, both buttons and a finger of paper round them, hands the
question to the whole reading ground instead, centred over the seam, so no
button lands on the page being read beside it. The deck's frost and this paper
take one rule for where they stand: over one pane of a split they are under the
bars, so that pane's bar keeps its words while the page beneath it is a ghost,
and over every pane they take the bars with them. The pick still starts in the
pane that asked.
Each button is only its name — no hint over it, no label beside it; a click is
how its words are found. A press always answers, so no button is ever a dead
one: it starts the run, or asks who writes, or — a mode pinned to one writer
that is not there — names that writer's fix and leaves for its tab, the fix's
words in the mode's place. Reactive is the AI's alone, so with no model it says
*Set up AI…* until one is chosen; a book that cannot be studied at all says its
mode muted and answers nothing, since no tab fixes what it lacks. There is no
Back and no
Cancel: a click on the ground off the two buttons (or Escape) lets the chooser
go, and on *Cards from: Ask* picking Proactive asks who writes in the same two
buttons, with the ground still under them. The switch waits on neither mode
while the setting is on, so a pane that could only study one way still asks.

## What is kept (`crates/library/src/study_words.rs`)

- **Words** (kind `word`): one per lemma and class for the reader, in every
  book. The id is a hash of both, so two machines agree unasked. Status is
  learning, memorized or missed; a card never lowers memorized.
- **Sightings** (kind `sighting`): a word met in one book, with its form,
  sentence, meaning, who asked it and the last tries. The id hashes the book
  and the word, so a word met in a second book is a second sighting: its own
  form, sentence and three tries, while the status stays the word's.
- **Tries kept:** a recall's answers stay with the sighting that was met, so
  a word keeps its tries per book, but the cap counts them together across
  every book: 30 by default (Settings › Space › Vocab). Past the cap the
  word's oldest try goes, or, evenly by book, the oldest try of the book
  holding most, so a word met once in a book is never emptied for one met
  often (`Library::cap_tries`).
- **The gate** is `unlocked` on the book's position record: the text read
  past its cards, as a `Spot`. Older builds keep it as an unknown field.
- **Removal:** forgetting a word is a tombstone that Undo lifts. Erasing a
  book's data takes its sightings and gate; the words stay the reader's.
- **Sync:** both kinds are synced records and merge per field, newest wins.

## In the session (`crates/engine/src/study_mode`)

Each pane runs its own mode; `study.mode` turns it on and works the deck
(`toggle`, `off`, `start`, `reopen`, `known`, `undo`, `next_batch`, `retry`,
`use_dictionary`, `skip_rest`, `read_previous`, `recall`).

- **Planning:** once the layout is complete, every page's characters and
  words are read off the frame and batches are planned from the settings. A
  new layout or batch size plans again, keeping unlocked text unlocked.
- **Counting, in words mode** (`counts.rs`, `run_words.rs`): the levels of
  each page's words are asked in rounds of whole pages from the run's first
  page, and a page counts its distinct lemmas above the level, less
  memorized ones. The pane holds where it is until 60 pages (`WINDOW`), or
  the book, are counted; the pages past the count stand as pages-mode
  batches. Each later round plans again from the first batch not in use (one
  passed, the gate's with a deck, or one with a deck made ahead). Without the
  word data, words mode plans by pages.
- **The gate:** the first locked page. The pane may show it, veiled with its
  deck, but no further: jumps and turns past it land on it with a toast.
  Read-aloud stops when it reaches it. `Session::study_gate` answers it.
- **Decks:** the gate batch's words are read, levelled, tagged when the
  tagger is there (a proper-noun tag drops the word) and given meanings by the
  dictionary in the Dictionary's selected language (Settings › Dictionary ›
  *Default language*; Automatic is the first one). That may be a language
  only the AI dictionary keeps; its entries are then the deck's meanings.
  A dictionary deck holds only words the dictionary has: they are looked up
  48 at a time, most seen first, until the deck is full, so no card has an
  empty back. A silent tagger is given up after 10 s and a silent
  dictionary after 20 s, ending the deck with the cards found (or an error
  if none).
  A deck with no new words unlocks its batch with a toast.
- **AI cards:** *Cards from* picks who writes the backs: Auto (the AI when
  study has a model, else the dictionary), AI, Dictionary, or Ask, answered
  per run from the chooser's second card. The AI writes a
  deck's backs in `StudyCards` requests (the meaning the word carries in the
  sentence it was met in, its class, up to three synonyms, one example that
  uses the word itself, and whether only this book uses it, as a name does)
  on study's model, else Explain's, in study's language. The sentence decides
  the sense: a word met in its rarer sense is not carded by its common one,
  and the meaning never retells the story. Each request carries at most the
  model's **Cards per request**
  (in the Study cards model menu, default 10, range 1–20). A deck is cut
  evenly into enough requests to stay within that limit (`request_chunks`):
  at 10, 13 words go as 7 and 6, and 32 as four groups of 8. All are asked at
  once and the model's queue runs as many as its At once lets in (with
  At once 2 or more, a task of the Ahead class, as study cards are by
  default, leaves one place free for the reader's own asks). A back is
  kept per word, sentence and writer for the session, so a deck made again
  asks only for the new ones, and a deck whose one request failed asks
  only that request's words when tried again. An AI deck that fails says
  why; `use_dictionary` has the dictionary write that batch's deck instead.
- **The AI dictionary** (`deck_job/reuse.rs`, `docs/study.md`): before the
  AI is asked, the cards with a tagger class look in it, and one kept for
  the same lemma, class and study language becomes the back (three
  synonyms and one example at most); only the rest are written. Written
  backs that aren't book-only go in, and a meaning kept before stays.
- **Half written** (`deck_job/early.rs`, `open.rs`): an AI deck opens once
  half its cards (rounded up) have backs and requests are still out. Those
  cards' classes come from the tagger and the AI only. The same job writes
  on behind the deck (`Rest`); its cards join the last part as they land,
  minus any the deck has (same key, or same lemma where a class is
  missing), with time added for them. A muted line under the header counts
  them. If the rest fails, the line says why and offers *Try again*
  (`retry`), *Finish with the dictionary* (`use_dictionary`) and *Skip the
  rest* (`skip_rest`). Read now drops a rest still being written.
- **Look-ahead:** `study.mode.ahead` decks are made while the reader reads:
  the gate's and up to `ahead - 1` past it, each opened at once when its
  batch reaches the gate. At 0 the gate's deck waits until the reader nears
  it. A deck whose batch is no longer coming is dropped, cancelling its ask;
  a new source, level, Words per deck, model or language makes the decks not yet
  open again, and words memorized since a deck was made leave it as it opens.
- **Known** saves the word as memorized; **Undo** puts back what the word
  was. **Start** (Read now) keeps the rest as learning, unlocks the batch and
  shows it from its first page.
- **The time limit:** with the limit on, Read now or a spent allowance
  closes that batch's deck for good, the latter with a toast. With it off,
  the deck is kept, and coming into its pages from the ones before offers it
  again in a toast whose *Open cards* sends `reopen`.
- **Read back** (`read_previous`) shows the page just before the gate (or
  before a reopened deck's batch) and stops the deck's time. Coming back to
  the gate shows the veil, not the deck, and a toast offers the cards with
  the time left (*Open the cards for pages 3–7? · 2:10 left*).
- **The lock** (`study.mode.lock`, off by default) keeps the pane at or
  after the start: jumps and turns below it land on it with a toast, and
  Read back stops there. `Session::study_floor` answers it.
- **Kept:** a library book keeps its gate as `unlocked`, so every pane on it
  shares one gate. A file outside the library keeps its gate for the session,
  and its words marked known leave the run's later decks though none is saved.
- **Reactive recall:** `recall` with `ask` works one recall at a time: `open`
  (`page`, `from`, `to`) on a word of a Reactive pane, `answer` (`text`),
  `again`, `reveal`, `memorized`, `learning`, `missed` or `close`. Opening
  it keys and bands the word from the levels and asks the card writer for the
  word's back, which is the meaning the reveal shows; the hint after a miss
  names the word's class, never a synonym.
  Each answer goes to the `Judge` as `StudyJudge` on study's model, a closed
  schema of check, verdict and feedback, with the sentence's part of speech
  and the tries already judged: the judge reads the sense the word has in its
  sentence itself, from the word and the sentence alone, and grades against
  that reading and nothing else, so no call runs before the reader answers
  and nothing of the grade leans toward what the reader wrote. A
  definition, a paraphrase, a translation, a plainer or rougher wording of the
  sense and a short form answered by what it shortens are all correct; a
  synonym is never required, and a category wide enough to fit other words of
  the sentence is close, not correct. A judge that fails
  costs no try and keeps the answer. A model that cannot write the study
  language writes the feedback in one it speaks, as
  Apple Intelligence does when the language is not among those it lists; the
  check stays English whatever the reader studies. With
  `study.mode.ask_memorize` off, a correct answer memorizes at once. The word
  is saved met by Reactive, with its tries and whether the first was right; a
  reveal saves it as missed, and closing a revealed recall does too. A recall's
  tries are its own place's, so keeping a word at one place asks nothing of the
  same word at another: `Hearts` (`study_mode/hearts.rs`) keeps one place, by
  page and first character, and only what that place gave up on.
- **Reading order.** Each file answers one question, and reading them in this
  order is reading the whole of Reactive mode:
  1. `crates/study/src/mode/recall.rs` — one word's rule: its phases, its
     three tries, what a verdict does; `mode/judge.rs` — what a judge is
     given, and what it answers.
  2. `crates/engine/src/study_mode/recalling.rs` — one recall in the engine:
     its word, its judge, its card, and `shows_result` (the reader has the
     verdict in front of them).
  3. `crates/engine/src/study_mode/hearts.rs` — what a place given up on has
     spent: `Place`, `spend`, `spent_out_places`, and the hour `age` ends.
  4. `crates/engine/src/study_mode.rs` — per pane: the run, the open recall,
     the parked ones (`Parked`, a recall whose field closed) and the hearts.
  5. `crates/engine/src/session/study_recall.rs` — the lifecycle that ties
     them: `open`, `answer`, `close` (park), `settle` (save), and the two
     ticks that step the open recall and the parked ones.
  6. `crates/ui-egui/src/study_mode/recall.rs` — the popover that shows it.
  7. `crates/ui-egui/src/app/frame/pages.rs::recall_marks` and
     `crates/ui-egui/src/reading/vocab.rs` — what the page shows of it: a
     ring per recall, and no shade at a place given up on.
- **One hour, one rule.** A recall's field closing, its verdict landing
  unseen, and its hearts are all kept for `PARKED_SECS` and swept together,
  so a word comes back within the hour exactly as it was left: same ring,
  same saved answer, same hearts.
- **Refused while on:** Explain, Look up and the page AI in that pane.
- **Turns itself off** with a toast when the pane's document closes or a need
  above is lost; another file opened in the pane ends it quietly.

## Reader UI and Space rooms

In-reader study overlays/cards (`crates/ui-egui/src/study_mode`) and the Space
vocabulary/notes workspace (`crates/engine/src/space.rs`,
`crates/ui-egui/src/space`) are documented in
[`study/reader-and-space.md`](study/reader-and-space.md).
