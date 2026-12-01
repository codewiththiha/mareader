# AI Assist: Model Slots, Priority Queue, Task Schema, and Organizer

> **Index:** [`AGENTS.md`](../../AGENTS.md) · [`Docs map`](../README.md) · **Parent:** [`docs/assist.md`](../assist.md) · **Related:** [`../page-ai.md`](../page-ai.md) · [`../selection-ai.md`](../selection-ai.md) · [`../study-mode.md`](../study-mode.md) · [`../library/ai-organizer.md`](../library/ai-organizer.md)

## Saved models and tasks (2026-10-19)

Settings schema v5 replaces the one chosen provider described above with
saved models that tasks pick from:

- **`ModelPreset`**: an id, a name (blank suggests one from the provider
  and model), a provider, a model, and **At once**, 1 to 8 tasks at the
  same time (default 1). The same provider and model may be saved twice,
  e.g. under another name with a different At once, to give one task its
  own room.
- **`AiTasks`**: one entry per task. `explain` has `preset` and
  `language`; `organize` has `preset` (none follows Explain's model) and
  `batch`, the books per request (10 to 200, default 50).
- **`Endpoint`** now holds only a provider's address; keys stay per
  provider, so every saved model of a provider shares its keys.

Loading a v4 file moves its provider and that provider's model into one
saved model and gives it to Explain. Automatic becomes Apple Intelligence
on a Mac and no model elsewhere.

Schema v8 replaced the per-task `preset` fields and their resolvers with
one map and one `route()`: see
[Tasks as data](#tasks-as-data-schema-v8).

## Two tabs: AI and AI models (2026-10-22)

The owner split the one AI tab in two and renamed Explain:

- **AI** (Study group) is what the AI does. **Words** holds the **AI
  Dictionary**, the word card that gives a word's meaning, usage and
  examples (Explain before; `tasks.explain` and `BarItem::Explain` keep
  their saved names). Clicking its name folds open how its words are
  marked: Mark, Colour and Card spacing, moved here from Highlights.
  **Library** holds Organize library and Books per request; **Pages** and
  **More than one page** hold the page tasks. With no model saved, the tab
  opens with one button to AI models, and every task reads None.
- **AI models** (App group) is where models are made and kept
  (`settings_window/models.rs`):
  - Each row shows its provider's logo, its name once, and small print
    that says what needs a hand: no API key, every key set aside, the
    server not reachable, or a model gone from it. Pills name every task
    the model runs, fallbacks included, two at most and then a count.
  - An open model edits Name, Provider, Model, At once and **Cards per
    request** (study-card words in one request, 1 to 30, default 10; a
    deck with more is split, see `docs/study-mode.md` section AI cards), and can
    be tried, made the AI Dictionary's, duplicated under a fresh name such
    as "(2)" with the same settings, or deleted after a second click.
  - **Add a model** shows the providers as tiles; with none saved they
    show at once. Adding opens the new model and its provider's row.
  - **Providers** lists the ones in use, each a row with its standing
    ("2 keys ready", "3 models on this computer"). It opens on the address
    and keys, and opens by itself when it needs a hand.
- Messages about keys and models point to Settings › AI models; the page
  menu's "Set up AI…" opens it when no model is saved.

## The queue: who runs, who waits (Phase 4)

Every AI job goes through the dispatcher (`dispatch.rs`): `ask()` for one
request, `flow()` for the organizer's many. Both return a `Running`. In
front of each saved model is a queue (`slots.rs`), and a running job holds
a `Ticket`. Dropping the ticket, or the job, lets the next one in.

- **One capacity number.** At once × usable keys: keys not set aside, at
  least one. Keyless providers count one. The queue counts a provider's
  keys the first time it is asked, and again whenever a key list comes back
  from Settings. The engine's page runs and Settings read the same number
  (`Assist::capacity`). ai-pool rotates keys request by request, so tasks
  running together already go out on different keys.
- **Keys from one account share its limits.** OpenAI counts rate limits per
  organisation and project, Gemini per project. More keys from one account
  add room here but rarely more throughput; the AI tab says so.
- **Order.** Waited before Asked before Ahead, then first come first
  served. A running job is never stopped. Each task's row gives its usual
  class (Explain and a recall's verdict Waited, page rewrites Asked, decks
  ahead and the organizer Ahead). The reader can pick another in Settings ›
  AI › Who goes first ("Right away", "Normal", "Background"), kept in
  `AiTasks::priority`; `AiSettings::class(task)` is the one reader, and a
  job queues as an `Asker`, its task and that class. The class also picks
  the retry (`Class::retry`).
- **Nothing is turned away.** Past capacity, a job waits its turn however
  long it takes, until it gets a place or its handle is dropped. Nothing
  answers `InUse` because a model is full.
- **The reader is told.** A job that waits behind a different task makes a
  toast: "“Fast” is organizing your library and runs 1 task at a time.
  Explaining a word starts when it's free." A deck behind a deck, or a page
  behind a page, is no news.
- **Bulk work steps aside.** The organizer gives its place back between
  requests while a Waited job is in line, then queues again. With room for
  two or more, Ahead work never takes the last free place.
- **Every job falls through its route.** A job moves to its next model at
  once on Busy, Offline, TimedOut or rejected keys, whatever its class. A
  Waited job also moves on after 15 s in line; other classes wait their
  turn. On its last model a job uses its class's waits. A failure names
  every model asked. The organizer's lane moves on the same way between
  requests. The table is in `dispatch.rs`.
- **News.** `Event` carries `Queued { behind }`, `Started { by }`,
  `Partial`, `Again { why, attempt }` and `Done`. `Again` comes from a
  single request asked again; a flow's steps don't send it.
- Each saved model's summary shows its capacity, how many tasks run now,
  and which tasks use it. Under it, a line per job names what runs and
  waits (see [See it working](#see-it-working-phase-6)).

Owner's call for p4-4 (2026-11-23): the limit is per saved model, the
order is by who waits, and bulk work steps aside, so Explain works while
the library is organized whenever the model has room or the organizer
is between requests.

## How each task runs today (2026-11-23)

The checklist a new task is compared against until tasks become rows of
one table, copied from the AI architecture review. Line numbers are those
of `0ebd450`. ⚠ marks a risk, ⧉ a copy of something found elsewhere.

| Task | Impl | Start | Handle | Queue | Retry | Stream | Model |
|---|---|---|---|---|---|---|---|
| AI Dictionary (Explain) | `task.rs:85` | `rt.block_on` on the study worker thread (`service.rs:511`) | None. A blocking Explainer call | Short: waits up to 15 s | ⚠ None | Yes | `explain_preset()`, frozen in `configure()` (`service.rs:130`) |
| Organize library (Shelving, Filing) | `organize.rs:551, :664` | `rt.spawn` (`service.rs:219`) | ⧉ `Organizing` (`service.rs:426`) | Long: never waits, and nothing waits behind it | ⧉ `attempt()`: one re-ask, then waits 3 s and 12 s (`organize.rs:301`) | Progress events | `organize_preset()`, read at the call (`settings/ai.rs:508`) |
| Page rewrite (Summarize, Translate, Simplify) | `page.rs:573` | `rt.spawn` (`service.rs:272`) | ⧉ `Rewriting` (`service.rs:461`) | Short: waits up to 15 s | ⧉ A copy of that loop, plus an engine requeue ×3 on InUse (`page.rs:620`) | Yes | `page_preset(task)`, read at the call (`settings/ai.rs:514`) |
| Study cards (new) | `study_mode.rs:158` | `rt.spawn` (`service/cards.rs:109`) | ⧉ `Pending<T>` (`service/cards.rs:163`) | ⚠ Short: waits up to 15 s | ⚠ None (`service/cards.rs:130`) | ⧉ Dropped | `study_preset()`, frozen in `study_ai()` (`service/cards.rs:35`) |
| Study judge (new) | `study_judge.rs:80` | `rt.spawn` (`service/cards.rs:109`) | ⧉ `Pending<T>` (`service/cards.rs:163`) | Short: waits up to 15 s | ⚠ None (`service/cards.rs:146`) | Dropped | `study_preset()`, frozen in `study_ai()` (`service/cards.rs:35`) |
| Settings jobs (Probe, Keys, Models, Try) | `settings/ai_job.rs` | `rt.spawn` (`service.rs:328`) | None. The reply lands on the Board; no cancel | Not traced | Not traced | No | The preset is passed in |

Traced since the review: of the settings jobs only Try takes a slot (a
short one), and none retries.

Underneath every row, ai-pool retries a 5xx or 408 three times on the same
key; `compat.rs` turns the last `ServerError` into `Why::Busy`, which the
organizer and page loops wait out twice more. A failing server can be
asked (1 + 3) × (1 + 2) = 12 times for one organizer step. Phase 2 of the
AI plan settled this and gave every task a retry: see
[Retry budget](#retry-budget).

The queue columns above are history: Phase 4 replaced short and long
slots with one queue, and the engine's requeue on `InUse` is gone. See
[The queue](#the-queue-who-runs-who-waits-phase-4).

## Tasks as data (schema v8)

Each AI task is a `TaskId` with one row, its `TaskSpec`
(`settings/src/ai_task.rs`). `spec()` is an exhaustive match, so a task
without a row doesn't compile.

Class and retry below are the usual ones; the reader's pick wins.

| Task | Label | Class | Retry | Follows |
|---|---|---|---|---|
| `explain` | AI Dictionary | Waited | `WAITED` | — |
| `organize` | Organize library | Ahead | `AHEAD` | Explain |
| `summarize`, `translate`, `simplify` | Summarize, Translate, Simplify | Asked | `AHEAD` | Explain |
| `study_cards` | Study cards | Ahead | `AHEAD` | Explain |
| `study_judge` | Study judge | Waited | `WAITED` | Explain |

`doing` is the phrase a task is busy with, as "organizing your library".
`class` orders the queue (Phase 4 of the AI plan) and picks the retry.

- **`AiTasks::models`** maps each task to its saved models, first choice
  first. Per-task options (language, batch, style, start) stay in their
  own structs.
- **`AiSettings::route(task)`** is the one resolver: the task's own
  models, then those of the task it follows, then the backups, each once.
  A task with no model of its own or followed gets no backups, so None on
  the AI Dictionary still leaves the following tasks off. `model(task)` is
  its first. Every call site asks for a `TaskId`; a page task converts
  with `TaskId::from(PageTask)`.
- **Backups** (`AiTasks::backups`, `ai_backups.rs`) are one ordered list
  for every task, set in Settings › AI › Backup models: drag or the arrows
  to reorder, × to remove, "Add a backup" for more. Until the reader
  changes it the list is `null` in the file and means the first
  `Backups::AUTO` (3) saved models, oldest first, kept up to date. Once
  arranged it is stored and new models aren't added. The section shows
  from two saved models. A task's own model is skipped in it.
- **Per-task fallbacks** stay file-only: Settings shows one model per row;
  choosing one keeps any fallbacks behind it, and None clears them. They
  come before the backups.
- **Removing a model** drops its id from every list, the backups too, and
  a task's list left empty goes. `sanitize()` does the same for ids no model has.
- **A task this build doesn't know**, as a newer build's, is skipped when
  the file is read; the rest of the AI settings stay.

Loading a v7 file moves each `tasks.<task>.preset` into `models`. Study's
one model goes to both `study_cards` and `study_judge`. A null leaves the
task following Explain, and a lost id is dropped. Settings › Study shows
the two study tasks as two rows.

Shared words have one home each:

- **Prompts** (`prompt.rs`): `JSON_ONLY` ends every system prompt.
  `AS_DATA` follows each prompt's word on what it quotes. `bilingual()`
  is the rule for a meaning in another language, for Explain and the
  cards.
- **No model** (`settings::no_model(task)`): "No AI model is set for
  organizing your library. Choose one in Settings › AI." It is built from
  the task's `doing`. The service puts it in a `NotHere` failure's small
  print, and the engine and the organizer's toasts say it as it is.
- **A failure** (`Failure::said()`): its `Why` message, then the small
  print in brackets. A `NotHere` failure's small print is the whole of it.

## Workflows: the organizer

Organizing is a fixed workflow, not an open-ended agent loop: the steps
are known, so code runs them and checks every answer before the next step.
That keeps the cost predictable and the result reviewable. The plan builds
the shelf tree over batches first, then files each book; the same split
appears in the TnT-LLM taxonomy work (KDD 2024).

1. **Shelving.** Each batch of `batch` books (title and author, quoted as
   data) is shown with every shelf so far, both existing and new. The model
   answers `{"shelves": ["Fiction > Classics", …]}`. A batch may add no
   shelves.
2. **Filing.** For each batch the model sees numbered shelves and books
   `b1…`, and answers each book's shelf number; 0 leaves it on no shelf.
   Books it skipped or misnumbered are asked once more, then left on no
   shelf.

Guards, all in `organize.rs`:

- Paths split on `>` and `›` only, so names may hold `/`.
- Names match existing shelves ignoring case.
- Depth is capped at 5 (deeper ones fold into their parent), new shelves at
  120, and names at 60 characters.
- An unreadable answer is asked again once. A shelving batch still
  unreadable is skipped; a transport error fails the run.
- New shelves left empty are dropped. In the `Plan`, a new shelf's parent
  always comes before it.

**Chat-only models.** Every step is an ordinary task, so it goes through
the same `structured` request: a JSON Schema first, then `json_object`,
then a plain prompt that spells out the reply. The system text ends
"Reply with one JSON object only", and ai-pool cuts the JSON out of code
fences, `<think>` blocks or surrounding prose. Anything that doesn't read
into the expected shape counts as unreadable, so the workflow never
guesses.

**The service.** `Assist::organize(Request)` returns an `Organizing` at
once and runs on the runtime:

- It takes a place on its first model through `flow()`, waiting its turn
  on a full model, and steps aside between requests for a Waited job. A
  model that fails hands the run to the next in its route. No model chosen
  is `NotHere`.
- `poll()` returns `Organized::Progress` events (one at the start, then one
  per request, out of 2 × batches), then a final `Done` with the plan or
  the failure.
- `cancel()`, or dropping the handle, stops the run and frees its place.

The crate knows nothing of the library: books and shelves go in and come
back as `u128` keys (`BookId.0`, `ShelfId.0`). What the library does with
the plan is in `docs/library.md`, section AI organizer.

A new workflow is the same shape: write its tasks, chain them in an async
function over `&dyn Backend`, and start it from `Assist` with `flow()`.

### Pausing and resuming (2026-10-19)

A run can stop partway: a failure, the Pause button, or quitting the
app. It never starts over on its own. After every step, `organize_from`
hands a `Checkpoint` to its `save` hook. The checkpoint holds:

- the batches as split when the run began,
- whether it covered the whole library,
- how many batches are shelved and filed,
- the shelf paths named so far,
- each book filed so far, by place.

A place is `Place::Shelf(key)` for a shelf there before, or
`Place::Path` for a new one. A rename or removal is therefore noticed
later.

The service writes the checkpoint to `organize.json` under the AI
folder, whole or not at all (a `.part` file renamed over it). It keeps
it until the plan is applied or discarded.

- `Assist::resume(Request)` loads it and calls `Checkpoint::carry_on`
  with today's request. Books no longer loose drop out, and edited
  titles are asked as they are now. For a whole-library run, books
  loose since then join as extra batches. Done steps are not asked
  again.
- At the end, a book whose shelf went meanwhile is filed again. If that
  can't be done now, it is left on no shelf.
- A finished checkpoint only makes its plan. It takes no slot and needs
  no model, so a plan that waited over a restart opens even with the
  model busy or gone.
- `Busy`, `Offline` and `TimedOut` are waited out twice (`WAITS`, 3 s
  then 12 s) before the run fails, unless ai-pool already asked again
  (see [Retry budget](#retry-budget)). Other failures fail at once.
  Either way, every saved step stays.
- A fresh `Assist::organize` replaces the checkpoint only once it holds
  its place. No model (`NotHere`), or a run dropped while it waits, leaves
  a paused run as it was.
- `paused()` reads the checkpoint, `set_aside()` and `bring_back()`
  rename it to `organize.old.json` and back (for Undo), and `forget()`
  removes both.

### Its tests

- `src/organize.rs`: a scripted backend answers each step: 100 books
  in two batches, the repair round, unreadable answers and a dead server,
  paths tidied and capped in depth, and titles quoted as data.
- `tests/service.rs`: a chatty model with no JSON mode organizes books
  while holding its model; on a busy model it waits, and cancelling frees
  it.
- Resuming (`src/organize.rs`): a stopped run carries on without asking
  again; a resumed run fits the library as it is now; a finished run
  makes its plan without asking; a busy server is waited out, then the
  run pauses; a checkpoint reads back as written.
- `tests/service.rs`: a failed run is kept and resumed where it stopped.
