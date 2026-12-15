# AI assist (`crates/assist`)

> **Index:** [`AGENTS.md`](../AGENTS.md) · [`Docs map`](README.md) · **Related:** [`assist/queue-and-workflows.md`](assist/queue-and-workflows.md) · [`study.md`](study.md) · [`study-mode.md`](study-mode.md) · [`page-ai.md`](page-ai.md) · [`selection-ai.md`](selection-ai.md) · [`packaging.md`](packaging.md)

The study tools ask an AI for answers: Explain today, more tasks later.
`mareader-assist` keeps three things apart so each can change alone:

| Piece | What it is | Change it to… |
|---|---|---|
| **Task** | a `Prompt` (system text, the reader's text, a JSON Schema) and how to read the answer | ask something new |
| **Backend** | sends a `Prompt`, returns JSON, reports partial answers | add a provider |
| **Service** | `Assist`: a runtime off the UI thread, clients, keys, the settings' jobs | change how the app holds it all |

Every provider gets the same `Prompt`. Nothing in a task knows who
answers, and nothing in a backend knows what was asked.

## The seam

```rust,ignore
pub trait Task: Send + Sync {
    type Output: Send;
    fn prompt(&self) -> Prompt;
    /// A partial answer may lack fields; a whole one may not.
    fn read(&self, answer: &Value, whole: bool) -> Option<Self::Output>;
}

pub trait Backend: Send + Sync {
    fn ask<'a>(&'a self, prompt: &'a Prompt, partial: Partial<'a>)
        -> BoxFuture<'a, Result<Value, Failure>>;
}

// Any task on any backend; `partial` sees each readable answer so far.
let info = run(backend, &Explain { word, context }, &|p| show(p)).await?;
```

Errors are `mareader_study::Failure`: a `Why` the card can explain
(no key, keys turned away, offline, busy, a model to check…) plus a
short detail from the provider.

## Adding a task

Three places; the task's row gives the rest (its model, queue place,
retry and fallback):

1. **A file with the Task**: a struct with what it needs, its
   `prompt()` and its `read()`.
   - `prompt()`: system text, then the reader's text through `quote()`,
     which flattens it into one JSON string so it reads as data, not
     instructions. The schema must be closed (`additionalProperties:
     false`), list every field in `required`, and use no `$ref`. Apple's
     guided generation and OpenAI's strict mode both need that.
   - `read()`: turn the JSON into the output, leniently. Models wrap
     objects and send lists as comma-separated strings; `Explain::read`
     shows how. Return `None` for a whole answer missing what matters.
2. **A `TaskId` and its row** in `TaskId::spec()`
   (`crates/settings/src/ai_task.rs`): label, what it is busy doing,
   class, retry, and the task it follows. The compiler then asks for the
   arms that list every task: where Settings › AI shows it (`place()` in
   `settings_window/ai.rs`) and how `tests/conformance.rs` starts one.
3. **A call to `ask()`** where the answer is wanted: the dispatcher
   routes it, queues it by class and retries it by its row. The `step`
   asks one model through `retry::attempt(backend, &task, partial,
   retry)`; `Assist::rewrite` is the shortest example.

Every backend already works with it. See
[Tasks as data](assist/queue-and-workflows.md#tasks-as-data-schema-v8) and
[The queue](assist/queue-and-workflows.md#the-queue-who-runs-who-waits-phase-4).

## Adding a provider

Implement `Backend::ask` for it, stream if it can, and map its errors to a
`Failure`. Two exist:

- **`Apple`**, through the [fm-bridge](https://github.com/codewiththiha/fm-bridge)
  helper: the schema goes in as guided generation, snapshots stream as
  partials. Only on macOS 26 with Apple Intelligence; `probe()` says why
  not. Packaging the helper is in `docs/packaging.md`.
- **`Compat`**, any OpenAI-compatible server through
  [ai-pool](https://github.com/codewiththiha/ai-pool), which brings keys,
  rotation, retries and streaming. Its `structured` request sends the
  schema as `json_schema` and in the system text. If the server refuses
  the format, or the answer has no JSON or misses the schema (Ollama
  Cloud accepts a schema and ignores it), it asks again with `json_object`,
  then with one plain prompt that spells out the reply. The mode that
  worked is kept per address and model in `ai/json-modes.json`. Answers
  are read leniently: keys ignore case, and names like `definition` or
  `examples` count. An unreadable answer names the keys it had.

A server-shaped provider usually needs only a `Provider` preset in
`crates/settings/src/ai.rs` (address, default model, whether it takes
keys). Anything else implements `Backend` and gets a match arm in
`Assist::backend`.

## Providers and settings

A provider is a server that saved models run on. Until schema v4 the
settings held one chosen provider and its model; v5 replaced that with
saved models that tasks pick from (see "Saved models and tasks" below).

`AiSettings` holds the saved models (`presets`), the tasks (`tasks`) and
an `Endpoint` per server provider. An `Endpoint` holds only the address;
blank means the provider's default. Keys are kept per provider (see
Keys), so every saved model on one provider shares them.

| Provider | Answers through | Keys | Blank model means |
|---|---|---|---|
| Apple Intelligence | the fm-bridge helper (macOS only) | — | the system model |
| OpenAI, Gemini, OpenRouter | their OpenAI-compatible APIs | required | a set default, e.g. `gpt-6-luna` |
| Ollama, LM Studio | the local server | — | the server's first model |
| Custom | any OpenAI-compatible address | optional | the server's first model |

A saved model's blank name shows as the provider and model ("Ollama ·
qwen3"). There is no Automatic provider any more: a new Mac starts with
an Apple Intelligence model explaining words, other systems with none.

Settings are only saved, never checked, as they are typed. Addresses
(http or https only), keys and models are checked when used, and the
answer says what's wrong.

## Keys

- One encrypted SQLite store, `ai/keys.sqlite` in the app's data folder.
  Each provider's keys are a separate scope.
- The master key sits in the system keychain under the app's bundle id, or
  in `ai/master.key` where there is no keychain. A marker file records the
  keychain choice, so a locked keychain gets reported, never quietly
  replaced by a new key that would orphan the store.
- With several keys, requests take turns. A key the provider rejects is
  set aside with the reason; a rate-limited key rests and comes back. The
  AI tab adds, sets aside, brings back and removes keys, and shows only a
  key's ends.
- A pasted key must be one ASCII word, up to 1024 characters.

## The service in the app

`Assist::new(root, waker)` starts a small Tokio runtime. The UI owns it
through `crates/ui-egui/src/ai.rs`:

- each frame, `follow(&settings.ai)` takes in finished jobs and, when the
  AI settings changed, follows them and hands the engine its
  `Answerers` in one call (`Session::study_set_ai`);
- the AI tab sends `Job`s (probe Apple, list keys or models, add, set
  aside, bring back or remove a key, try the provider) and draws the
  `Board`, plain data that each finished job updates. Then `waker`
  repaints.

`Explainer::explain` runs on the study tools' worker thread and blocks on
the runtime there, never on the UI thread. The browser build has no
assist: the AI tab is hidden and Explain says it can't answer.

### Live settings (Phase 5)

Every port reads the settings when its job starts, not when it was made.
`Assist::configure` swaps one `Arc` in the `Dispatcher` (`follow`), with
each task's route under the new settings. The explainer, the card writer
and the judge hold the dispatcher, not a model, so a port made before a
change asks the new model on its next job. A fourth port added the same
way can't keep asking the old model.

- **Who answered.** `Explainer::explain_by` returns the answer and the
  model that gave it, from `Event::Started`; the word card's small print
  shows that one, even after a fall-through to a fallback.
- **Cached backs.** A deck, and a recall's back, file what comes under
  the writer's `id()` read when they were asked. Study cards ask only
  their first model, so that is the model that wrote them.
- **A sense before an answer.** `StudySense` (`crates/assist/src/study_sense.rs`)
  shares the judge's row and model, and is given the word and its sentence
  alone: the sense it names settles the grade and the card the reveal shows,
  so neither leans on what the reader wrote. Its schema is one field. A
  scripted answer in a test must carry every field `StudyJudge` asks for,
  `check` too: a closed schema reads a missing field as no answer at all.
- **One pending answer.** The engine sees every AI job as
  `mareader_study::pending::Pending`: `news()` gives `Partial`, then
  `Done`. `Writing`, `CardJob` and `JudgeJob` are aliases of it, and
  assist's `Running` implements it, so the engine still never names
  assist.

### See it working (Phase 6)

- **Jobs list.** `Dispatcher::jobs()` (`Assist::jobs`) lists every job
  queued or running as a `JobInfo`: task, saved model, running or
  waiting, and since when. Those running come first, then the line in
  its order. Settings › AI models draws a line under each model's row,
  "AI Dictionary · running 4 s" or "Study cards · waiting 12 s", and the
  seconds tick while any line shows. A request that carries one card says
  "Study card": a recall's back is one word's card, not a deck, and the
  task's row gives both names (`TaskSpec::one`).
- **Cards as they are written.** The card writer passes each partial
  answer on as `Event::Partial`. `StudyCards::read` leaves a partial
  answer's last card out, as it may be half written. `DeckJob` fills
  its backs from each partial, so the waiting card and the toast count
  "Writing cards 3 of 12" as cards arrive. Only the whole answer goes in
  the cache, and it stands over what came on the way.

## Tests

- `tests/compat.rs`: streaming with the schema sent, the format
  fallback, a blank model taking the server's first, error mapping.
- `tests/service.rs`: a keyless local server; keys added, used, rotated,
  set aside, brought back and removed; providers that can't answer saying
  why; Apple Intelligence through a scripted helper (Unix).
- `tests/study_mode.rs`: a request's backs by number, and card by card
  as they stream; the model's Cards per request; the judge before decks;
  cancels.
- `tests/conformance.rs`: every `TaskId` has a spec whose `follows` ends,
  routes through its fallback and loses a removed model, waits out a busy
  model as its spec says, frees its model when cancelled, and asks the new
  model after a settings change, through ports made before it.

A small HTTP server in `tests/support` stands in for providers; it
records what it was asked. Nothing in CI calls a real provider.

## Retry budget

One loop, `retry::attempt`, asks again for every task, following the
task's `Retry` (a plain value in the settings crate):

| Policy | Tasks | Unreadable answer | Busy, Offline, TimedOut |
|---|---|---|---|
| `WAITED` | Explain, the study judge | asked again once | one 2 s wait, then asked again |
| `AHEAD` | Study cards, the organizer, page rewrites | asked again once | waits 3 s, then 12 s |

ai-pool asks a key again by itself after a 5xx or 408: three times, from
200 ms, doubling. The `Busy` it then gives up with is marked `retried`
(`compat.rs`), and the loop doesn't wait on it again. Resting keys
(`AllKeysExhausted` with a time) aren't marked: ai-pool hasn't asked
again, and waiting is what helps.

ai-pool also steps an answer with no JSON in it down from a JSON schema
to JSON mode to a plain prompt, and remembers the first mode that gave
JSON for that model. If no mode gave any, the `BadAnswer` is marked
`retried` and not asked again: asking would replay the whole chain. If a
mode gave JSON with the wrong fields, the one re-ask goes out in that
remembered mode, a single request.

What one task can cost against a server that keeps failing:

| Failure | `WAITED` | `AHEAD` |
|---|---|---|
| 5xx or 408 | ai-pool's 1 + 3 = **4** requests | **4** |
| Busy (429, resting keys), Offline, TimedOut | 1 + 1 wait = **2** | 1 + 2 waits = **3** |
| Unreadable answer, no step-down | 1 + 1 re-ask = **2** | **2** |
| No JSON in any mode | ai-pool's 3 modes = **3** | **3** |
| Wrong fields after a step-down | 3 modes + 1 re-ask = **4** | **4** |

Pinned by `tests/retry_budget.rs`, `tests/retry_baseline.rs` and the
unit tests in `retry.rs`.

## Model routing, task queue, schema v8, and organizer workflows

Saved model/task slots, Settings › AI / AI models tabs, the Phase 4 priority
queue, task execution table, schema-v8 data tasks, and the library organizer
workflow live in [`assist/queue-and-workflows.md`](assist/queue-and-workflows.md).
