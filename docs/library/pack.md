# Pack files (`.mrbk`)

> **Index:** [`AGENTS.md`](../../AGENTS.md) · [`Docs map`](../README.md) · **Related:** [`../library.md`](../library.md) · [`../epub.md`](../epub.md) · [`../adr/0009-pack-format.md`](../adr/0009-pack-format.md)

> **Status:** implemented · **Last updated:** 2026-12-20

A pack carries books **and** what the reader added to them: marks, notes, AI
answers, and the place they had got to. It is a zip with a manifest, written by
`crates/backup` (L4), driven by `engine::library` (`Job::Pack` / `Job::Unpack`).

## Why it is a durable format

A pack leaves the app: it goes on a stick, into a mail, onto another machine. So
the format is a **contract**, not an implementation detail — see
[ADR 0009](../adr/0009-pack-format.md). Readers must keep reading version 1.

## Layout

```
Dune.mrbk                       (zip, entries stored, never compressed)
├── mareader.json               the manifest — written last
└── books/
    ├── 000/Dune.epub
    └── 001/Dune_1.epub
```

- **The manifest is written last.** A truncated pack therefore has no manifest
  and is refused as a whole; a pack can never be half-readable.
- **One folder a book.** Two copies of `Dune` keep their own folder, so their
  files never overwrite each other.
- **Entries are stored, not deflated.** Books are already compressed
  containers; a second pass costs time and buys nothing.
- **Names are enclosed.** `enclosed_name()` guards every entry, so no pack can
  write outside the folder it is unpacked into.

## The manifest

```json
{
  "kind": "mareader.backup",
  "version": 1,
  "created_ms": 1766000000000,
  "app": "mareader 0.0.8",
  "books": [
    {
      "content": 1234,
      "format": "epub",
      "title": "Dune",
      "author": "Frank Herbert",
      "shelves": [],
      "file": "books/000/Dune.epub",
      "extras": {
        "marks": [ ... ],
        "ai_pages": [ ... ],
        "ai_selections": [ ... ],
        "place": { ... }
      }
    }
  ]
}
```

`extras` reuses the library's own types verbatim (`Mark`, `AiPage`,
`AiSelection`, `Position`), so a pack never invents a second spelling of a
mark. `shelves` is present and empty in version 1: shelf membership travels
later, and an older reader must not mistake its absence for a lost shelf.

## Version policy

| Field | Meaning |
|---|---|
| `kind` | Must be `mareader.backup`; anything else is `NotAPack`. |
| `version` | `1` today. A pack from a **newer** app is `NewerPack` — refused, not guessed at. |

A reader may add fields it understands (serde ignores what it does not), so a
new optional field is not a version bump. A field a reader cannot ignore
sensibly is.

## Caps

`MAX_BOOKS` 10 000 · `MAX_FILE` 2 GiB · `MAX_TOTAL` 8 GiB. A pack over a cap is
refused before anything is written.

## Export

`library.act` with `action: "backup"` (the book menu's **Back up…**): the books,
three flags (`marks`, `ai`, `place`), the shape (`single` one pack, `each` a pack
a book), and the folder. Files are read and zipped on the disk worker, never on
the frame; a book whose file has gone is counted and left out with a toast.

## Import: no button of its own

Dropping a `.mrbk` takes the road a dropped book takes
([`../library.md`](../library.md)):

1. `import_files` splits the drop into folders, **packs** and files.
2. The worker unpacks each pack into a scratch folder, one folder a book.
3. Those files are handed to `import_files` itself — so replacing, merging and
   keeping both (`Dune_1`) are decided by the existing screen and the existing
   answers. Nothing here resolves a conflict twice.
4. What the pack carried waits in `Carried` rows until its content id appears in
   the library, then `backup::restore` puts the marks, notes and answers back on
   that book. A mark already there folds into itself; an AI answer already there
   is left alone; a row whose book never lands gives up after thirty seconds.

A pack is recognised **by name** on the way in and **by its manifest bytes** on
the worker: a file named `.mrbk` that is not one fails with a single toast and
nothing lands.
