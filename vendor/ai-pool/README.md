# ai-pool

A fault-tolerant Rust client for OpenAI-compatible APIs. It pools API keys,
rotates them, tracks per-key rate quotas, and can store keys encrypted on
disk.

Send a request through the pool and it picks a healthy key, retries when a
retry can help, and rotates to another key when it cannot. If no key works,
the error says why. The client speaks the OpenAI chat-completions dialect,
so the same type works with OpenAI, Gemini, OpenRouter, local servers, and
other compatible endpoints.

## Features

- Key pooling with round-robin rotation or sticky failover.
- Failure handling: rate limits cool a key down, dead keys are banned,
  server errors retry with backoff, and request errors fail fast.
- Per-key quotas: per-minute and per-hour limits, concurrency caps, and live
  usage snapshots for dashboards.
- Encrypted storage: AES-256-GCM sealed keys in one SQLite file, scoped per
  provider. The master key lives in the OS keychain, a file, or memory.
- Structured output from any JSON Schema, normalised for strict mode, with
  an optional derive path.
- Adaptive JSON for models that refuse or ignore schemas. It tries JSON
  mode, then a strict chat prompt, and remembers what works per model.
- Keyless mode for Ollama, LM Studio, and other local servers.
- Streaming that handles characters split across network frames and errors
  injected mid-stream.

## Installation

```toml
[dependencies]
ai-pool = { git = "https://github.com/codewiththiha/ai-pool", features = ["sqlite", "os-keychain", "stream"] }
```

| Feature | Enables | Extra dependencies |
|---|---|---|
| `derive` (default) | `response_format_schema::<T>()` from `#[derive(JsonSchema)]` | `schemars` |
| `sqlite` | Encrypted, scoped key store in one file | `rusqlite` (bundled SQLite) |
| `os-keychain` | Master key in the macOS Keychain, Windows Credential Manager or Secret Service | `keyring` |
| `stream` | SSE streaming (`chat_stream`, `send_stream`) | `futures-util` |

On Linux, the keychain uses the Secret Service through a pure-Rust D-Bus
client. No system libraries are needed, and keys survive reboots.

## Quick start

```rust,ignore
use ai_pool::AiClient;

let client = AiClient::builder()
    .default_url("https://api.openai.com/v1/")
    .api_keys(["sk-first-key", "sk-second-key"])
    .build()
    .await?;

let text = client
    .chat_builder()
    .model("gpt-4o-mini")
    .user("Hello!")
    .send_text()
    .await?;
```

## Providers

One client per provider; `default_url` ends where `/chat/completions`
would start.

| Provider | `default_url` | Auth |
|---|---|---|
| OpenAI | `https://api.openai.com/v1/` | default (`Bearer`) |
| Gemini | `https://generativelanguage.googleapis.com/v1beta/openai/` | default |
| OpenRouter | `https://openrouter.ai/api/v1/` | default; add `.header("X-Title", "My App")` |
| Ollama | `http://localhost:11434/v1/` | `.keyless()` |
| LM Studio | `http://localhost:1234/v1/` | `.keyless()` |

Providers that expect the key in a different header can use
`.auth(Auth::Header("api-key".into()))`. `client.models().await?` returns the
endpoint's models sorted, with Gemini's `models/` prefix removed, ready for
a model picker.

## How failures are handled

| Response | Action |
|---|---|
| 2xx | Return the response |
| 429 | Cool the key down (honouring `Retry-After`), rotate, retry |
| 429 `insufficient_quota` | Ban the key: waiting will not refill it |
| 401 / 402 / 403 | Ban the key, rotate, retry |
| 400 naming an invalid key | Ban the key, rotate, retry (Gemini answers bad keys this way) |
| 400 / 404 / 413 / 422 | Fail at once with `BadRequest`; the request itself is wrong |
| 408 / 5xx | Retry the same key with exponential backoff and jitter |
| Timeout | Fail at once; the key is not at fault |

`Retry-After` accepts seconds or an HTTP date, and cooldowns top out at an
hour. When no key is usable, the request fails with
`AiError::AllKeysExhausted { retry_in_ms }`. That value is the soonest
recovery time, or `None` when only a person can fix things, such as every
key being banned or no keys being added. If a key is only at its concurrency
cap, it reports `Some(0)`. `AiError::is_retryable()` separates errors worth
retrying later from the rest.

Banned keys keep their reason. `manager().recover_key(id)` reinstates one.

## Rotation modes

**Proactive** (default) moves a shared cursor on every request so
concurrent load spreads across keys.

**Reactive** keeps using one key until it fails or runs out of quota. With a
concurrency cap, overflow moves to the next key right away instead of
waiting behind a rate limit, and the primary keeps its role once it has
room again.

## Per-key quotas

All limits are optional and apply per key:

```rust,ignore
use ai_pool::{AiClient, KeyLimits, RotationMode};

let client = AiClient::builder()
    .rotation_mode(RotationMode::Reactive)
    .api_key_with_limits("sk-limited", KeyLimits::none().per_minute(5).per_hour(100))
    .api_key("sk-other")
    .build()
    .await?;

let quota = client.manager().key_quota(&key_id)?;
```

Windows start at a key's first use. When a key reaches a limit, it sits out
until the window ends. With the `sqlite` store, hour windows are flushed
periodically, on health changes, and when the client drops. Concurrency
caps need reactive mode; combining them with proactive mode is rejected at
build time.

## Key management

```rust,ignore
let manager = client.manager();
let keys = manager.list_keys().await?;     // censored: "sk-proj...8f92"
let id = manager.add_key("sk-new-key\n").await?; // trimmed; blank keys refused
manager.ban_key(&id).await?;
manager.recover_key(&id).await?;
manager.set_key_limits(&id, Some(KeyLimits::none().per_minute(10))).await?;
let secret = manager.get_decrypted_key(&id).await?; // explicit, on demand
manager.remove_key(&id).await?;
```

Nothing `list_keys` returns contains plaintext.

## Encrypted persistence

```rust,ignore
use ai_pool::{AiClient, MasterKeyProvider};

let gemini = AiClient::builder()
    .default_url("https://generativelanguage.googleapis.com/v1beta/openai/")
    .sqlite_store(data_dir.join("keys.db"))
    .key_scope("gemini")
    .master_key_provider(MasterKeyProvider::os_keychain("com.example.myapp"))
    .build()
    .await?;
```

- Scopes let one file hold every provider's keys without mixing them.
- Master keys: `os_keychain(service)` uses your app's own service name,
  `File(path)` creates an owner-only file, `custom_from_slice(&bytes)` takes
  raw bytes, and `Ephemeral` is the default for the in-memory store.
  Resolving a key may block or prompt, so `build` runs it off the async
  workers.
- Tampering: a modified row fails authentication, so that key is banned as
  corrupted while the rest load normally.
- Lost master key: if the key is gone (keychain reset, file deleted), a new
  one is created and old rows are banned with `LOST_MASTER_KEY`. Adding the
  same key again replaces the row, so users just re-enter it.
- Upgrades: rows from 0.2's unscoped table move to the empty scope.

Seeded keys get ids derived from their contents, so re-running the builder
never duplicates rows.

## Structured output

A schema written once can serve this crate and any other backend:

```rust,ignore
#[derive(serde::Deserialize)]
struct Sentiment { label: String, confidence: f64 }

let schema = serde_json::json!({
    "type": "object",
    "properties": {
        "label": { "type": "string", "enum": ["positive", "negative", "neutral"] },
        "confidence": { "type": "number", "description": "Between 0 and 1." }
    },
    "required": ["label", "confidence"]
});

let result: Sentiment = client
    .chat_builder()
    .model("gpt-4o-mini")
    .user("The product arrived two days early and works great.")
    .response_json_schema("sentiment", schema)
    .send()
    .await?;
```

- Strict mode needs every object closed and every property required, so
  the schema is rewritten on the way out: `additionalProperties: false`
  everywhere, and optional properties become required and nullable. Model
  optional fields as `Option<T>`. `ResponseFormat::JsonSchema { strict:
  false, .. }` sends the schema untouched.
- Property order is preserved, and models fill fields in that order.
- `.response_json::<T>()` asks for any JSON object on servers without schema
  support; describe the shape in the prompt.
- Answers wrapped in code fences or prose still parse.
- A refusal surfaces as `AiError::Refused(reason)`; an answer cut off at
  the token limit as `AiError::Truncated`.
- With `derive`, `.response_format_schema::<T>("name")` builds the schema
  from `#[derive(JsonSchema)]`, with field doc comments as descriptions.

### Any model, adaptively

Servers differ in what they honour. Some refuse `json_schema` with a 400,
some accept it and ignore it (Ollama's cloud models), and some only chat.
`.structured(name, schema)` starts with the strictest mode a model accepts
and steps down when a mode is refused or the answer misses the schema:

| Mode | Request |
|---|---|
| `JsonMode::Schema` | `json_schema` format, the schema also in the system text |
| `JsonMode::Object` | `json_object` format, the schema in the system text |
| `JsonMode::Prompted` | no format; one user message holding the instructions, the request and strict answer rules: one JSON object, no markdown or commentary, these keys, this schema, this example shape |

```rust,ignore
let answer = client
    .chat_builder()
    .model("gemma3")
    .system("Explain the word in its context.")
    .user("Word: \"quick\"")
    .structured("word_info", schema)
    .send()
    .await?;
println!("{} via {:?}", answer.value, answer.mode);
```

- It sticks. The mode that worked is remembered per base URL and model,
  so the next request starts there; another model on the same server starts
  from `Schema` again. `ModeMemory::open(path)` keeps the memory in a JSON
  file across runs, `.json_modes(memory)` shares it between clients, and
  `forget(url, model)` starts a model over.
- Answers are read leniently. Fences, prose around the object, and a
  leading `<think>` block are skipped. Checking covers types, required
  keys, enums, and local `$ref`; extra keys and lengths are allowed.
- The last mode still answers. If the answer misses the schema, `send`
  returns it with `mismatch` describing what is off. Text with no JSON at
  all is `AiError::InvalidResponse`. Any other failure (bad key, missing
  model, timeout) returns immediately without stepping down.
- Streaming. With `stream`, `.send_stream()` yields
  `StructuredEvent::Partial` values as the object fills in, `Retry(mode)`
  when it steps down (partials start over), then `Done(answer)`.
- `ai_pool::json` provides `extract`, `partial` (closes an unfinished
  object), `check`, and `skeleton`.

Reasoning controls map to the JSON providers expect:

| Configuration | Payload |
|---|---|
| `ThinkingConfig::Effort(ReasoningEffort::High)` | `"reasoning_effort": "high"` |
| `ThinkingConfig::Effort(ReasoningEffort::None)` | `"reasoning_effort": "none"` (Gemini 2.5 Flash, GPT-5.1) |
| `ThinkingConfig::Enabled { budget_tokens: Some(1024) }` | `"thinking": {"thinking_budget": 1024}` |
| `ThinkingConfig::Disabled` | `"reasoning_effort": null` |

`.max_completion_tokens(n)` sends the field OpenAI reasoning models require
instead of `max_tokens`. Anything else goes through `.extra(key, value)`.

Content arriving as an array of parts is joined into text, and non-text
parts are skipped.

## Streaming

```rust,ignore
use futures_util::StreamExt;

let mut stream = client.chat_builder().model("gpt-4o-mini").user("A poem").send_stream().await?;
while let Some(chunk) = stream.next().await {
    if let Some(text) = chunk?.choices.first().and_then(|c| c.delta.content.as_deref()) {
        print!("{text}");
    }
}
```

`request_timeout` bounds each wait for the next byte of a stream, not the
whole stream, so long answers keep flowing. An error event inside a live
stream updates the key's health and ends the stream with
`AiError::StreamInterrupted`. If the body closes before `[DONE]` or a
`finish_reason`, the stream ends with `AiError::InvalidResponse`.

## Custom storage

Implement `KeyStore` and pass it with `.custom_store(...)`. Override
`flush_quota` to save quota windows synchronously when the client drops.

## Minimum supported Rust version

Rust 1.88 (edition 2024).

## Contributing

Read [AGENTS.md](AGENTS.md) first: comment and commit rules, the never-crash
rules, and the gates CI runs.

## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))
- MIT license ([LICENSE-MIT](LICENSE-MIT))

at your option.
