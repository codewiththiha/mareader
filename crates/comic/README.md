# mareader-comic

Pure-Rust CBZ (ZIP), CB7 (7-Zip), and CBR (RAR4/RAR5) comic archive reader built on `zip`, `sevenz-rust2`, `mareader-rar`, `imagesize`, and `image` (L2).

## Capabilities

- Streams comic archives from file handles on desktop or shared byte buffers in WebAssembly without copying full multi-hundred-megabyte archives into memory.
- Opens large comics progressively (`OpenComic`) around the reader's target page so the active page renders immediately while remaining headers finish probing in the background.
- Caches active 7-Zip and RAR solid streams plus decoded RGBA8 frames under strict byte budgets so turning pages inside solid `.cb7`/`.cbr` archives and panning deep-zoom tiles avoid repeat decompression.
- Parses `ComicInfo.xml` metadata (title, series, writer, right-to-left manga direction, front cover, and bookmarks) and falls back to natural-sorted folder outlines.
- Enforces untrusted-input entry, decompression, dictionary, and pixel limits (`MAX_ENTRIES`, `MAX_ENTRY`, `MAX_IMAGE_SIDE`, `MAX_IMAGE_PIXELS`).

## Dependency

```toml
[dependencies]
mareader-comic = { git = "https://github.com/codewiththiha/mareader", package = "mareader-comic" }
```

Requires Rust edition 2024 (`rust-version` pinned in the workspace `Cargo.toml`).

## Related Docs

- [`docs/architecture.md`](../../docs/architecture.md)
- [`docs/README.md`](../../docs/README.md)
