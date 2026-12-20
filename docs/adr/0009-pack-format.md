# ADR 0009: a pack is a durable file format

> **Index:** [`AGENTS.md`](../../AGENTS.md) · [`Docs map`](../README.md) · **Related:** [`../pack.md`](../library/pack.md) · [`../library.md`](../library.md) · [`0007-engine-first.md`](0007-engine-first.md)

- **Status:** accepted, 2026-12-20
- **Context:** mareader can export notes (`export.write`, Markdown/Text/JSON),
  but a reader who moves a book between machines loses what made it *theirs*:
  highlights, notes, AI answers and the place they had got to. A backup that
  lived only inside the app's own store would be useless the moment the store
  is the thing that was lost. The obvious shortcut — a JSON sidecar beside the
  book — is exactly what the reader cannot see, and it is lost with the folder.
- **Decision:** `crates/backup` defines `.mrbk`: a zip holding the books
  themselves plus `mareader.json`. It is treated as a **durable, versioned
  format**, not a private encoding:
  - the manifest carries `kind` and `version`, and a newer pack is refused
    (`NewerPack`) rather than guessed at;
  - unknown JSON fields are ignored, so optional additions need no bump;
  - the manifest is written last, so a truncated file cannot pass as whole;
  - the format is specified in [`../pack.md`](../library/pack.md), outside the code.
- **Consequences:** the pack crate must keep reading version 1 for as long as
  packs exist, so a field can be added but not redefined. Extra data reuses the
  library's own serde types (`Mark`, `AiPage`, `AiSelection`, `Position`) so
  there is one spelling of a mark in the project. Import deliberately reuses the
  existing drop screen and conflict answers instead of a second resolver, which
  keeps "replace / merge / keep both" in one place.
- **Alternatives rejected:** a folder of files (no marker, no version, easy to
  half-copy); a JSON bundle with base64 books (large, and a book stops being a
  book); a store-only backup (lost with the store); reusing `.zip` as the
  extension (no way to tell a mareader pack from any other archive on sight).
