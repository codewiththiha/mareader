# Memory

> **Index:** [`AGENTS.md`](../AGENTS.md) · [`Docs map`](README.md) · **Related:** [`guides/ui-and-resources.md`](guides/ui-and-resources.md) · [`architecture.md`](architecture.md) · [`animation-performance.md`](animation-performance.md) · [`verification.md`](verification.md)

Every memory claim in this repository records:
- **what** was measured (RSS peak, steady-state RSS, texture bytes, heap);
- **how** (`crates/ui-egui/examples/memory.rs` or OS profiler);
- **workload** (exact document, pane count, zoom, open/read/close rounds);
- **before and after**, plus known platform limits.

Run the automated budget suite locally or via `python3 tools/ci.py memory`.

## Budgets to hold

| Resource / cache | Enforced bound | Owner |
|---|---|---|
| Page tile & raster cache | Shared byte-capped LRU across all panes (`Arc<Document>` opened once) | `crates/ui-egui` / `crates/engine` |
| EPUB laid-out paragraphs | Laid out on demand; `<= 32 MiB` retained per open book | `crates/reflow` |
| EPUB decoded images | Header-probed dimensions; lazy decode into a `64 MiB` cache | `crates/epub` |
| Resting stock icons | `<= 4 MiB` and `<= 512` tightly cropped neutral-white textures | `crates/ui-egui/src/icons/rest.rs` |
| Animated icon part atlases | `<= 8 MiB` (`MAX_SIDE = 192 px`) lazy worker cache | `crates/animated-icons` / `icons/anim.rs` |
| Idle heap return | `crates/memory` (`malloc_trim` on Linux, pressure relief on macOS) when caches rest or TTS unloads | `crates/memory` |
| Close teardown | Documents, page rasters, text layers, search indexes, and workers return to `0` on close | `crates/engine` / `crates/ui-egui` |

## Measured milestone baselines

| Date | Milestone / scope | Measured result |
|---|---|---|
| `2026-10-13` | M2 renderer & PDF teardown audit | Empty shell `wgpu` baseline measured; `12` open → read → close PDF rounds return documents, rasters, text layers, and jobs to `0` with flat steady-state RSS; high-zoom tiling bounds peak page texture bytes. |
| `2026-10-14` | M4 EPUB hostile-input & on-demand layout | Zip/XML/CSS allocation caps verified; on-demand chapter layout keeps unopened spine items unshaped (`<= 32 MiB` cap). |
| `2026-10-16` | M8 full-workspace audit (PDF, EPUB, Library) | End-to-end multi-pane PDF + EPUB + Library session measured within budget via `examples/memory.rs`. |
| `2026-10-24` | Reflow block compaction & macOS RSS relief | Compacted paragraph `Block` representation, eliminated per-frame draw clones, and wired `crates/memory` heap return after document/model teardown. |
| `2026-11-07` | Generated icon caches | Verified `4 MiB` resting-glyph cache and `8 MiB` animated part-atlas bound with zero idle atlas allocation. |
| `2026-11-15` | Engine persistence & streaming loads | Atomic debounced `Session` writes, streamed EPUB cover extraction, and streamed Kokoro weight loading verified without RSS spikes. |
