# Memory

> **Index:** [`AGENTS.md`](../AGENTS.md) · [`Docs map`](README.md) · **Related:** [`guides/ui-and-resources.md`](guides/ui-and-resources.md) · [`architecture.md`](architecture.md) · [`animation-performance.md`](animation-performance.md) · [`verification.md`](verification.md)

> **Status:** full-workspace budgets audited; release icon-atlas and streaming-perf RSS pending measurement · **Last updated:** 2026-11-15

Every memory claim in this repository needs:
- what was measured (RSS peak, texture bytes, heap);
- how (tool and command);
- the workload;
- before and after;
- known limits.

Add a dated section per audit; never overwrite one.

## 2026-10-13: renderer baseline

- **What:** peak memory above the process baseline while rendering every page
  at 150 %, one thread.
- **How:** the harness in the earlier study (`bench/`, not in this repo).
- **Limits:** pdf.js and WASM ran in Node, not a webview, so pdf.js numbers are
  pessimistic for the GPU canvas path.

| Document | hayro native | pdf.js (Node) |
|---|---|---|
| tracemonkey, 14 pp | 12 MiB | 128 MiB |
| arXiv "Attention", 15 pp | 21 MiB | 269 MiB |
| PDF 1.7 spec, first 40 pp | 18 MiB | 56 MiB |
| scanned, 8 pp at 400 dpi | 49 MiB | 195 MiB |
| CAD, 4 pp × 170k paths | 118 MiB | 550 MiB |

## Budgets to hold

- **Idle window, no document:** record and hold the empty-window floor.
- **Closing the last pane on a document:** texture count and bytes return to
  their value before it opened (a kittest test).
- **The same book in two panes:** one parse, one tile set; the second pane adds
  only the tiles its own zoom needs.
- **Thumbnails:** LRU of 16, as in mareader.
- **Resting icon glyphs:** context-local cache capped at 4 MiB of accounted
  premultiplied RGBA pixels and 512 textures. One tightly cropped texture holds
  only the canonical first sample of one pack and one device-pixel size.
- **Animated icon atlases:** context-local cache capped at 8 MiB of accounted
  premultiplied RGBA pixels and 512 textures. One texture contains tight,
  deduplicated part variants for every 60 Hz sample of one pack and one
  device-pixel size. Atomic part scenes retain nested compositing without
  whole-frame cells. Driver overhead and release-build RSS remain to be
  measured; a pending or unadmitted atlas uses the generated resting glyph.

## Dated milestone memory audits (`docs/memory/`)

Record every new milestone measurement in the active audit log with workload,
method, before/after RSS or cache bytes, and known limits:

| Audit log | Milestones covered |
|---|---|
| [`memory/audits-2026-10.md`](memory/audits-2026-10.md) | PDF teardown, high-zoom tiling, EPUB hostile-input caps, on-demand layout, full-workspace audit, and macOS emoji books (`2026-10-13` .. `2026-10-19`) |
| [`memory/audits-late-oct-nov.md`](memory/audits-late-oct-nov.md) | Books at rest/close, block sizing, frame copies/search index, macOS RSS return, progressive EPUB, icon atlases, persistence cadence, and streaming covers (`2026-10-22` .. `2026-11-15`) |
