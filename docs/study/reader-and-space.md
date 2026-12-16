# Study Mode in the Reader and Space Workspace

> **Index:** [`AGENTS.md`](../../AGENTS.md) · [`Docs map`](../README.md) · **Parent:** [`docs/study-mode.md`](../study-mode.md) · **Related:** [`../study.md`](../study.md) · [`marks-and-notes.md`](marks-and-notes.md) · [`../library.md`](../library.md)

## In the reader (`crates/ui-egui/src/study_mode`)

- **The page menu** opens with a Study section: the switch, Proactive or
  Reactive, and the pages per batch. When a need is missing the switch is
  off, the reason shows and a row opens the settings tab that fixes it.
  *Ask every time* is the default (Settings › Study › Mode, one row of
  three beside Proactive and Reactive): the switch opens the mode's card
  instead (`choosing.rs`): Proactive or Reactive, and under Ask a second
  card asks who writes; a writer that is not set up is a link to its tab
  in its button's place.
  *Study settings…* opens Settings › Study mode, and goes with the tab
  when neither an AI nor a dictionary is set up. While a pane studies the
  AI tasks below it are disabled. Turning study on, or changing its mode,
  closes the menu, so the deck's *Preparing the words* shows clear.
- **The view holds at the gate:** a strip scrolls no further than the end
  of the gate page, and a paged mode turns no further than it. With the lock
  on it also holds at the top of the start page, and a frost covers the
  pages before it (`gate::StudySpan`, `gate::frost`).
- **The veil:** frosted paper over every locked page on screen, opaque to the
  words. While the locked pages only peek in it says what unlocks them and
  offers *Study the words*; once they fill 30 % of the strip (or any of a
  paged spread) the veil covers the pane and holds the deck. After a Read
  back it says the cards are waiting and offers *Open the cards* instead.
- **The deck:** flash cards centred in the pane, both ways. Small blocks
  sit in its top corners: the pages as bare numbers (*1 – 2*) on the left;
  the time left, when the deck has a limit, and a shuffle that only
  reorders what is shown on the right. A card's front holds the word,
  its band in the top right corner, and under it how the word sounds in
  the notation and accent Settings › Study › Pronunciation picks, with a
  speaker beside it that says the word (and stops it) without turning the
  card; nothing from the book's sentence, which would give it away. Its
  back is a column, not one centred block: the meaning sets from the left,
  and under it a short rule opens a notes column, drawn only when a field
  follows it, so a back that is one meaning keeps no rule. The column names
  its parts: *Synonyms* over the kin as one small pill, then *Example* over
  the sentence the word was read in as plain italic text, with no panel of
  its own. The word's class sits in the top corner beside the band. A short
  back centres its meaning over the notes at the foot; a long one shrinks by
  steps first, then scrolls.
  *Click to turn, drag to move on* shows on hover until the reader first
  turns, swipes or steps a card, and never again (a flag kept with the
  window's memory).
  The card (`study_mode/flip_card.rs`) is painted as shapes, tessellated
  and turned in perspective about its upright axis. Its texts are noted to
  `machine_fonts::note`, as the scan of drawn text never sees a mesh, so a
  word in any script gets the machine's fallback faces. A click, Space or
  Enter turns it over; a drag past 28 % of its width or a flick moves on,
  rubber-banded at either end, and the arrows step too. Two cards peek out
  beneath. With motion off it changes at once. Under the card, round step
  buttons flank *3 / 9*; then *I already know this* (K, its key cap shown)
  marks the word known, beside an undo once one is marked; then *Read
  back*, which shows the page before the batch, sits beside *Read now*,
  which asks first while time is left, since the cards then close for
  good; *Turn off study mode* always asks (`study_mode/confirm.rs`). The
  deck tells the engine as it appears and goes (`Action::Shown`), so its
  time runs only on screen.
- **Short and narrow panes** (`study_mode/tight.rs`, `rows.rs`,
  `card_face.rs`): the deck fits the pane. A pane tall and wide enough
  keeps the roomy deck, its card shrinking to 190 pt first. Shorter, or
  narrower than 300 pt (where the roomy rows would overflow), it turns
  compact and gives the card the room: the row over the card goes (the
  pages and shuffle drop), the card shows the time left top left, *3 / 9*
  top middle (while the corner pills leave room) and the band top right,
  the steps become round arrows on the card's edges, and one footer row
  holds the known check, undo, a bare *Read back* arrow and *Read now*
  (kept off the corner marks while it fits, its icon dropped when narrow);
  *Turn off study mode* is left to the page menu's switch, and the deck
  rises closer to the pane's top. The card is planned tall enough for the
  deck's longest back to read easily (up to 320 pt), taking the height left
  in a short pane; a narrow card never goes below its usual shape, a wide
  one down to 150 pt. The back always holds all an AI wrote: crowded, its
  text steps down in size (meaning 20 to 13 pt) and moves under the corner
  pills; past the smallest step it scrolls with the wheel under the pills,
  soft edges showing there is more. Shorter still, the compact deck
  scrolls with the wheel. What the deck takes besides its card is measured
  per layout, so the card fills exactly what is left.
- **Waiting:** while the deck is made (`study_mode/making.rs`), three blank
  cards the size of the real ones drift in a loose stack over the frost,
  their lines shimmering as if written; no paper sits behind them. Beneath,
  it says which stage it is at (finding the words, writing them with the
  model and how many are written, waiting while the model is busy with
  other work, looking them up) over a thin track filled as far as the
  deck is made.
  After 7 s of the AI it says it is slow and offers *Use the dictionary
  instead*. With motion off the stack stands still.
- **Failed:** an alert mark says why, with no paper behind it, then
  *Try again*, *Use the dictionary* and *Read previous pages*. A failure
  another try can't mend leads with its setup instead (`run::Setup`, set
  by the deck job): nobody to write the cards gives *Set up AI…* (Settings
  › AI) and, without a pack, *Get a dictionary…*, with no *Try again*,
  since a new model or pack makes the deck again by itself; a model turned
  away over its keys or settings gives *Check the model…* (AI models);
  missing word levels give *Get word data…* (Vocabulary). Those two keep
  *Try again* beside, as fixing them changes no recipe.
- **The corner stack** (`crate::activity`, the AI's work in one place):
  while the AI writes a deck, the gate's or one made ahead, and its own
  waiting card is out of view, a ring sits in the pane's bottom left
  corner, its bottom edge matching the page counter and toast inset,
  rising over the page bar while that is up; toasts keep the right,
  filled as far as the deck is made. Each job is a line in the stack.
  Folded, it is one ring holding how many jobs it has, coloured by how
  they stand: in the panes' AI glow while any works (`glow::tint`, the
  same colours, turning as a pane's do), red while a failure's line
  stays, green once all are done; one job done shows a tick instead of
  1. A hover fans them out to
  say so (*Writing cards 3 of 8 · pages 4–6*) with *Cancel*, which asks to
  turn study mode off. Lines fan up from the corner, ring first, then the
  words and buttons. Where a low deck covers the corner, it glides up
  above it, never past the pane's middle and never to the top (`seen::deck`
  marks where the deck drew, and that its job is in view). The gate's deck,
  finished while away, stays as *Cards ready* with *View*; one made ahead
  says *Next cards ready*. A failure shows red as long as any line does,
  longer while hovered, and a failed or stopped deck also shows a toast.
  Dictionary cards come at once and never show it. Any ended line keeps
  10 s (`ledger::LANDED`), hovered it stays a moment more, and every way
  out is one 0.4 s fade (`ledger::OUTRO`): seen, dismissed, stopped, or
  quietly done, so no line ever blinks away. A landed line whose own visual
  is already on the page goes at once, nothing to *View*. A line of the
  work done behind the field keeps 5 s (`ledger::BACKGROUND`): it has no
  view to open, so it says what became of the work and clears itself.
- **One stack, or one a pane** (`engine::activity::place`): the app's own work,
  as organizing the library, is global. Alone, it stacks once, at the
  workspace's bottom left, however many panes show. Once a pane's job
  needs its corner, every pane's corner shows the global lines, and the
  owning pane its own in front of them; when that job's visual is back in
  view, the one workspace stack returns. On the library page, its own
  card says how organizing goes, so the stack leaves it out.
- **Progress out of view only** (Settings › AI › Progress, on by default):
  the corner keeps to work whose own visual is away. Off, it stops asking
  and lists every job, one whose card sits open on the page included. A
  landed line the reader is already looking at is read as it lands, so it
  still fades at once: *View* is for what is not in sight.
- **The AI Dictionary** joins it (`docs/study.md`, The glow): each word
  asked is a line while its glow and card are both out of view, and so
  does each skill card (`docs/selection-ai.md`) while its card is away.
- **The page AI** joins it (`docs/page-ai.md`, `activity::pages`): a page
  rewrite is a line while its bubble and words are off screen
  (`seen::page_runs`), picked pages one line counting their groups, and a
  continuous run one, with *Continue* when it asks; it leaves the stack
  while a page of its spins its bubble in view. Cancel stops a
  rewrite at once (`page_ai::Action::StopRun`) with a toast. The old pill
  at the pane's bottom is gone.
- **The judge** joins it (`Key::Judge`): while it checks a recall's
  answer and the recall's word is off screen, a line says *Checking your
  answer · “brisk”* (*Waiting for the model* while queued). View goes back
  to the word; Cancel asks to turn study mode off, as a deck's does. Its
  verdict, landed with the field gone, keeps its line ten seconds like any
  other; one that lands with the field open keeps no line at all, the field
  already showing it. View on it opens the word's field again on the
  verdict the judge gave, so nothing read is lost to a field closed in a
  hurry. Nothing keeps a field open
  for a word once its answer is in: the line is how the reader gets back.
  Its verdict and the card's back are two different prompts: the judge
  reads the answer for a verdict and a line of feedback, the writer fills
  the card's meaning, synonyms and example. The recall asks for the back
  as the field opens, before the reader has answered, so a word memorized
  on the first try still reaches Space with a meaning and the card is
  usually written before any answer is sent: on a model with one slot the
  verdict does not queue behind it. A field closed without an answer still
  costs its card, cached for the next open; a write that fails is said to
  have failed in its line, and asked again at the next answer.
- **Work behind the field** (`Key::Warm`): every opened field asks for its
  word's card before the reader answers, and Settings › AI › Background work
  (off by default) decides only whether that shows as a line. It has
  no card, bubble or view of its own, so it is not a line unless asked for;
  asked, it is one in the same stack, *Writing the card · “brisk”*, under
  the app's own lines. It shows status only, no *View* (nothing to open),
  but keeps *Cancel*. The line names its word, so a cross stops that word's
  card and no other write in the same pane; the word is asked again at its
  next answer or reveal, so a cross costs the reader nothing but the wait.
  A stop ends the line saying so (*Stopped writing the card for “brisk”*),
  never as *Card written*, and it fades within the same 0.4 s outro; a
  write that fails ends it saying so too, kept as any background line is.
  Being a job class that only appears once a phase is under way, it
  follows the rule every such class follows.
- **In sight** (`crate::sight`): one rule says whether a visual is on
  screen, a rect touching its pane's room; the read-aloud player asks it
  too, of its pane above the page bar's band (`sight::reading_room`). A
  visual in a page calls `seen::watch(ctx, key, (room, rect))` with where
  it drew, and stamps only while that shows; one on screen whenever drawn,
  as an open card or the library page, calls `seen::in_view`.
- **Adding a job.** Both rules and every state come with the stack; a new
  job needs: a `Key` variant; its `Kind` in the `kinds!` list; its arms in
  `scope`, `kind`, `stop_word`, the words and `ending` (one line an arm,
  each calling the owner's own helper); a reader of it in
  `Session::activities`; `seen::watch` from its visual; and its View and
  Cancel in `app/activity.rs::press_activity`. The compiler asks for every
  arm. The UI tests' `jobs::scene` asks for a scene with the job at work
  and its visual in view; one test walks `Kind::ALL` through them. It
  fails if `Session::activities` misses the job, or if a visual in view
  leaves its line in the stack.
  Closing the recall keeps the judge: the field goes, the check goes on,
  and the stack still lists it, so *Stopped checking* is said only when the
  work really stops.
- **Toasts rise above it** (`stack::toast_lift`): a toast never covers
  a stack, nor waits behind it, so a failure's toast shows with its red
  line.
- **Progress is real** (`DeckJob::made`, `deck_job/progress.rs`): the
  track and the ring show the same share, counted from real steps only.
  Finding the words is the first 10%: their levels looked up, then their
  classes tagged. Writing is the rest, one step per card, cached cards
  first; cards arrive one by one as the model streams each request's
  answer. Before
  the first card nothing is known, so the fill holds still; a soft pulse
  at its head (steady with reduced motion) says the work goes on. The fill
  eases to each new step.
- **Thumbnails** (`thumbnails/study.rs`, from `Session::study_stands`):
  pages that read freely show as they are. A locked page stands one of
  three ways: **shut** (its cards not ready: no deck yet, a deck waiting in
  line for the model, a failed one, or a page before a locked start) is
  dimmed under a padlock; **writing** (the AI writes its cards now) is
  dimmed under a padlock and wears the AI glow; **ready** (its cards wait
  at the gate) keeps the padlock, undimmed. The dictionary writes at once,
  so its locked pages are always ready. The batch whose deck the reader
  faces has an accent bar beside it. The glow is the one page AI runs show
  ([Thumbnails](../thumbnails.md#the-ai-glow)).
- **Word help is off:** the selection bar drops Explain and Look up, and
  CEFR shading hides unless Hints is on.
- **Reactive:** shading stays, a click on a shaded word opens the recall
  popover beside it and a rest looks nothing up. The popover shows the band
  and the tries used, asks what the word means here, and answers *Almost* or
  *Not quite* with the AI's feedback and a hint, *Correct* with
  *Add to memorized?*, the meaning and synonyms once revealed, or why the
  judge failed with *Retry*. Escape closes it. With *Ask before adding to
  memorized* off, a correct answer is memorized at once.
- **Settled words:** a word recalled drops its vocabulary shading for the
  rest of the run without adding any highlight on the page, and opens no
  recall again. A memorized word is not shaded at all, in every book, until
  it is un-memorized.
- **Settings › Study mode** (`settings_window/study.rs`): listed only when
  an AI model or a dictionary pack could write cards. The mode as one row
  of three, Proactive, Reactive and *Ask every time*, and a note naming the
  Vocabulary level it uses (set only in Vocabulary); Batches
  (size by words or pages, pages per batch, words per deck up to 50);
  Proactive (prepare ahead, time limit and seconds per card, the lock,
  shading, and *Cards from*, Ask included, only when both could write);
  Reactive (ask before memorizing); AI
  (study's model and language, desktop only, once a model is set up); and
  *Open Vocabs* (Space's words page).
- **Shots:** `settings=study` opens the tab,
  `study_mode=ask|proactive|reactive|off` (ask opens the chooser),
  `study_gate=on` (in the focused pane,
  or the one `study_focus=N` names, for split panes; `pdf=sample:30:beside`
  opens a book in a new pane beside),
  `study_deck=reveal` (each pane's card turned), `study_deck=drag:-140`
  (held mid-swipe) or `study_deck=scroll:80` (a long back scrolled),
  `study_notation=ipa|easy|raw` (how the cards write their sound),
  `study_cards=ready|bare|ai|silent|failing|keyless` (a scripted AI that
  writes every back, for `ai` from a long JSON answer read as a model's
  would be, `bare` writes the meaning and no kin or example, and judges
  "right" correct and "close" close, never answers, fails, or fails for want
  of an API key) and `recall=word` or `recall=word:answer`, a recall on
  the first `word` of the page read. The shot applies them once the book and
  its word levels are in, then waits for the deck or the recall.

## Space (`crates/engine/src/space.rs`, `crates/ui-egui/src/space`)

Space is every studied word across books, on its own page beside the
library: the library bar's *Your words* button opens it, and its pressed
button, the Library button or Escape go back.

- **Rows:** *With books* lists a row per book that met the word; *Merged*
  folds a word's books into one row, newest first, its tries summed.
- **The rail:** the books with their counts, B1 to C2, *Learned by* (Any,
  Cards, Recall), *Meaning from* (Any, Dictionary, AI) and the part of
  speech. No level picked shows every level. Words kept before a row knew
  who wrote its meaning show only under Any.
- **The head:** a search over the word, its meaning and its sentence;
  *Export CSV*; the status tabs, each counted after every other filter.
- **Stats:** memorized words of those met, first-try answers of the
  reactive answers, and a bar per level's memorized words.
- **Toolbar:** group by none, book, level, day, month or status (never book when
  merged; levels go hardest first), sort by recent, A–Z, hardest, most tries
  or book, and a list or cards.
- **A row** shows the word, its class and level, its meaning, its status,
  *card* or its tries, *first try*, its books and the day it was last met.
  Its chevron opens the sentence and highlights the form in it. A row or card
  opens its detail view; Escape closes it. Available meanings, synonyms,
  examples and recall answers show there while dictionary lookup runs separately.
  Judged answers are kept by book and session when a recall ends or closes;
  older answer texts were not saved. *Memorize* and *Un-memorize* act on the
  word in every book; *Forget* drops it, so it is carded again when met.
- **CSV** (`mareader-space.csv`): a line per row shown under the header
  `lemma,pos,level,meaning,context,book,status,date`, every cell quoted;
  books are joined by `; ` and the date is in UTC.
- **Scripts:** `space.word` with `action` memorize, unmemorize or forget and
  `word` as `lemma|class`.
- **Shots:** `words=demo` studies eight made-up words in the first books,
  `route=space` opens the page and `space_view=cards` draws cards.
