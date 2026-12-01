# Memory Audits: Late October – November 2026 (`Reflow`, `Icons`, and `Streaming`)

> **Index:** [`AGENTS.md`](../../AGENTS.md) · [`Docs map`](../README.md) · **Parent:** [`docs/memory.md`](../memory.md) · **Related:** [`audits-2026-10.md`](audits-2026-10.md) · [`../animation-performance.md`](../animation-performance.md) · [`../library.md`](../library.md)

## 2026-10-22: Books at rest and after closing (fix/epub-memory)

- **Why:** a book's memory at rest was often larger than a PDF's.
- **What:** as at M8, plus counts the reflow crate now keeps
  (`mareader_reflow::held`): set books (flows) alive, their laid blocks and
  their decoded pictures, as a column of every row.
- **New steps:** after the search, four quiet seconds ("left alone"); six
  text sizes and four window sizes (each sets the book again); the page
  grid shown.
- **How:** `tools/ci.py memory`, CI's Linux runner with lavapipe. Before:
  run 39755733368 on `e1236d2` (the counts alone). After: on `11df8cc`.

| Workload, step | Before | After |
|---|---|---|
| War and Peace, its pane closed: flows alive | 1 (25.1 MiB laid) | 0 |
| War and Peace, opened again: flows alive | 2 | 1 |
| The Raven, its pane closed: flows alive | 1 | 0 |
| War and Peace at rest: page textures, text layers, laid | 251 MiB, 96, 16.0 MiB | 57 MiB, 2, 4.0 MiB |
| The Raven at rest: page textures, text layers | 251 MiB, 46 | 57 MiB, 2 |
| tracemonkey at rest: page textures, text layers | 104 MiB, 14 | 59 MiB, 1 |
| Six text sizes and four window sizes: flows alive | 1 | 1 |

Findings:

- **The leak was the page grid's picks.** They kept the last book read
  (`Picks::counted`) so picked pages could be found again in a new
  typesetting. Nothing let it go, so a closed book stayed whole, with its
  blocks, layouts and pictures, until another book was read. Now the
  picks hold it only while pages are picked, and an empty pane lets go.
- **Setting a book again does not pile up.** Ten re-sets in a row leave
  one flow; the old ones go with their last pane.
- **Why a book looked larger than a PDF:** per page they cost about the
  same (8 MiB of texture at this size against 7.4). A novel has hundreds
  of pages, so reading fills the 256 MiB texture cap, where a 14-page PDF
  stops at 104. On top came up to 32 MiB of laid blocks and 96 text
  layers, which only a page being drawn needs.
- **Fixed: caches rest.** Three quiet seconds after the last input or
  job, page textures go down to 64 MiB, text layers keep only the pages
  shown, and each book keeps 4 MiB of laid blocks and 16 MiB of decodes
  (`a_resting_book_keeps_only_its_newest_layouts`,
  `at_rest_cold_pages_go_and_the_pages_in_view_stay`). Pages in view and
  their prefetched neighbours are touched every frame, so they stay.
- **The layout measurement ran alongside another.** The two ignored tests
  in `layout_memory.rs` shared one process, so 4M characters read +186 MB.
  Each now runs alone: +18 MB to open (M4: +16), peak 59 MB.
- **Known limit, measuring:** the runner's RSS does not follow freed
  textures. Lavapipe keeps texture memory in large blocks and wgpu frees
  late, so RSS stayed level at rest and on closing, before and after,
  while the counts above fell. On a Mac, Metal frees each texture on its
  own; check the footprint in Activity Monitor.
- **Known limit, blocks:** 200,000 one-word paragraphs now hold +154 MB
  (807 bytes each; M4: +59 MB). Most likely the book-design fields added
  since M4, which every block and set line carries even when unused. A
  novel of 20,000 paragraphs pays about 16 MB; moving those fields into one
  boxed, often absent part would bound it. Not yet measured field by field.

## 2026-10-22: A paragraph's block and set (perf/block-size)

- **Why:** the known limit above: 200,000 one-word paragraphs held 807
  bytes each, against about 300 at M4.
- **What:** the ignored `layout_memory.rs` test, each run in its own
  process, and the full audit as before. Sizes came from `size_of`.
- **How:** `tools/ci.py memory`, CI's Linux runner. Before: `11df8cc`
  (the section above). After: run 39769928578 on `f9ee4b3`.

| Measure | Before | After |
|---|---|---|
| `Block`, one per paragraph the book keeps | 392 B | 264 B |
| `Set`, one per paragraph a set book keeps | 376 B | 200 B |
| 200,000 paragraphs: open | +154 MB, 807 B each | +93 MB, 488 B each |
| 200,000 paragraphs: read through, peak | +171 MB, 282 MB | +112 MB, 189 MB |
| 4M characters: open, peak | +18 MB, 59 MB | +18 MB, 58 MB |
| War and Peace: every page read, at rest | 622, 642 MiB | 606, 633 MiB |

Findings:

- **Empty lists cost 24 bytes each.** A text kept seven `Vec`s (spans,
  links, pictures, ruby, faces, combined runs) and a frame two (bars,
  boxes), nearly always empty. They are now `ThinVec`s: 8 bytes, no
  allocation while empty, the same methods.
- **Design parts nobody uses rode on every set block.** Its grid cell,
  float, grid place and positioned box took 136 bytes inline; they are
  boxed now, 8 bytes each when absent. Its line counts are `u8` and
  `u16`, and a picture's links and a table's head rows are thin too.
- **The block list kept its spare room.** Grown by pushing, 200,000
  blocks sat in room for 262,144; it is shrunk before it is shared.
- **Guarded:** `a_paragraphs_block_and_set_stay_small` fails if either
  grows past these sizes.
- **Known limit:** 488 bytes is still above M4's 300. What is left is
  each paragraph's own text and its line tops and offsets, three small
  allocations, plus the frame's look, cell and marker. Merging the line
  tops and offsets would save about 50 bytes more.

## 2026-10-22: Copies while drawing, and the search index (perf/copies)

- **Why:** a pass over code that copies or keeps more than it needs:
  hard-word shading, marks, highlights, page AI and search.
- **What:** the full audit as before, run twice because RSS on the
  runner wanders by about 15 MiB between runs. Sizes are computed.
- **How:** `tools/ci.py memory`, CI's Linux runner. Before: run
  39769928578 on `f9ee4b3` (the section above). After: runs 39774922698
  and 39777829841 on `cac57e6`.

| Measure | Before | After (two runs) |
|---|---|---|
| War and Peace: every page read | 606 MiB | 615, 587 MiB |
| War and Peace: searched for "the" | +27 MiB | +2, +18 MiB |
| War and Peace: at rest, then closed | 633, 524 MiB | 619, 492; 605, 470 MiB |
| tracemonkey: rounds 2 to 12 | 421 to 440 MiB | 425 flat; 14 MiB lower by round 12 |
| Search index, per character kept | 4 B, plus spare room | about 0.3 B |

Findings:

- **Every frame copied boxes.** Marks, hits, read-aloud and hard words
  each built a `Vec` of boxes per line, twice; a noted mark boxed every
  character of its page. Line boxes now stream from the text layer.
- **Hard-word shading kept each word's boxes apart.** The words of a
  shaded page now share one list behind an `Arc`, each plan reads the
  page's characters once, and the memo of 32 pages drops the least
  recently used instead of starting over.
- **Each pane listed its marks from scratch every frame,** scanning
  every mark in the library, and page AI cloned its index and scanned
  every result. Tracked maps now carry a stamp that moves on any
  change; lists are rebuilt only when it moves, then shared.
- **The search index kept a `u32` per character** pointing into the
  text layer: 13 MB for War and Peace. It is now runs that count up
  together plus the gaps' places, and each page drops its spare room.
- **Guarded:** `every_change_moves_the_stamp_and_reads_do_not`,
  `every_mark_change_moves_the_marks_stamp`,
  `listed_marks_are_shared_until_one_changes` and
  `the_layer_map_reads_as_a_list_in_a_few_runs`.
- **Noise:** the first run's emoji Markdown and library grid rows came
  out 15 to 30 MiB higher; the second run matched the earlier ones.
  Neither workload runs the changed code.

## 2026-10-24: An egui app's memory, and macOS giving it back

- **Why:** to find memory handling carried over from a web front end that
  an immediate-mode app does not need, check whether virtual lists help in
  egui, and make macOS let go of memory while reading and scrolling as
  Linux and Windows do.
- **How:** `tools/ci.py memory`, now on two runners. Linux as before
  (lavapipe). macOS on a real GPU, reading the footprint Activity Monitor
  shows (`footprint`), each book run as the app runs, with
  `MallocLargeCache=0`, and tracemonkey once more with macOS's default
  allocator for comparison. Before: `4942826`. After: `b66b326`.

What an immediate-mode app needs, and what was checked:

- **No retained widget tree.** egui rebuilds the frame from the app's own
  state, so there is no DOM, style engine, script heap or second process to
  feed. egui's own share is a few MiB, mostly the font atlas. Idle, two
  empty panes, the app's footprint on macOS is **27 MiB**.
- **Nothing web-shaped was found.** Page rasters go straight to GPU
  textures and the CPU copy is dropped; no images travel as PNG or base64;
  JSON is only for settings, export and AI replies. The things a web front
  end needed (frames, message passing, measuring the DOM, pdf.js latches)
  were never carried over (ADR 0005).
- **Virtual lists stay.** egui's `show_rows` and `show_viewport` lay out
  and paint only what is in view: library grid and list, the tree, find
  results, thumbnails and the outline. That saves work each frame, not
  memory egui would keep; the data behind them is capped on its own. The
  highlights panel lays out every row (rows differ in height) and costs
  only while open; the word list stops its preview already.
- **Kept, as they help an egui app:** the byte-capped caches that rest
  after three quiet seconds, the upload limit per frame (no frame stalls),
  waiting for a resize to settle before drawing pages again, and machine
  fonts lent to egui from mapped files, never copied. egui's URI image
  loaders keep every image forever; here they hold only a few small logos.

| Workload, step (MiB) | Linux before | Linux after | macOS, default allocator | macOS, as the app runs |
|---|---|---|---|---|
| tracemonkey, every page read | 372 | 370 | 383 | 133 |
| tracemonkey, left alone four seconds | 365 | 350 | 443 | 91 |
| tracemonkey, its pane closed | 366 | 383 | 414 | 33 |
| tracemonkey, after six rounds | 426 | 438 | 972 | 33 |
| War and Peace, every page read | 605 | 598 | — | 326 |
| War and Peace, left alone | 621 | 558 | — | 131 |
| War and Peace, its pane closed | 493 | 493 | — | 40 |
| The Raven, left alone | 541 | 518 | — | — |
| Attention, left alone | 371 | 341 | — | — |
| Library of 3,000, list scrolled to the end | 450 | 429 | — | 108 |

Findings:

- **macOS kept what the app freed.** Its allocator holds freed large blocks
  (page rasters, pictures, decoded fonts) as its own until the machine is
  short, and counts them in the app's footprint: six rounds of reading and
  closing a 14-page PDF reach 972 MiB with nothing open. The app now starts
  itself with that cache off (`apps/mareader/src/main.rs`); the same rounds
  end at 33 MiB, and memory follows the caches down as pages scroll away,
  rest and close. The setting is read only at start, hence the relaunch.
- **Resting caches now hand memory back.** A second after caches rest, a
  short thread asks the allocator to return free pages
  (`mareader_memory::give_back`: `malloc_trim` on Linux, pressure relief on
  macOS; Windows returns it already). On Linux, books at rest are 15 to 63
  MiB lower and the library 21 MiB.
- **Known limit, measuring:** on Linux the rows right after closing hardly
  move, as before: lavapipe keeps texture memory in large blocks. macOS
  frees each texture, so its rows show what the app holds.
- **Known limit, cost:** without the large-block cache, macOS gets that
  memory from the system again each time. Others report 4 to 8% slower
  allocation-heavy work; not yet measured here.

## 2026-10-31: Progressive EPUB opening

A saved-place open publishes one bounded, target-centered preview of up to
seven spine items, falling back to five when its markup or block budget is hit.
Once the target raster is ready, one continuation parses the remaining spine
and publishes the completed layout; no widening prefix snapshots are published.
Missing scroll rasters remain blank, without a per-page loading animation.

The remote memory task also runs a generated 800-chapter EPUB with one worker,
a saved location at chapter 400, and one adjacent-page raster request during
continuation. Its table records preview, target-raster, scroll-raster and full-
completion latency, plus process RSS above the generated-input baseline. These
are scheduler and whole-book measurements, not device-wall-time guarantees.
PDF page-tree enumeration remains eager, with rasters requested on demand.

## 2026-11-06: generated animated-icon part-atlas bound

- **What changed:** active icon animation no longer retains independently parsed
  SVG frames. `mareader-animated-icons` generates atomic top-level part scenes,
  rasterises their tight state variants and packs them into one texture per pack
  and device-pixel size. `mareader-ui-egui` composes each sample as ordered egui mesh
  quads.
- **Admission bound:** both one generated atlas and the context-local sum of
  retained atlas pixels are capped at 8 MiB. The cache also remains capped at
  512 entries. Generation is lazy; all 104 packs and DPI sizes are never
  allocated eagerly. Exhaustive atlas tests require every current pack to fit
  the bound without whole-frame cells.
- **In-flight bound:** the native queue has two jobs and one raster worker, while
  a context retains at most one completed pixel atlas awaiting publication. A
  threadless build generates synchronously. The generated resting glyph remains
  visible while work is pending or storage cannot be admitted.
- **Limits:** these are byte-accounting rules, not RSS or driver measurements.
  Texture-manager overhead, upload staging, temporary generation buffers and
  release-build RSS still need the performance harness and a real GPU run.

## 2026-11-07: generated resting-icon bound

- **What changed:** stock idle icons no longer use `egui-lucide`. The same typed
  scene used by animation evaluates only its canonical first sample, composites
  it once, tightly crops transparent margins and uploads one neutral-white
  texture. A virtual-canvas UV keeps the 24-unit margins while drawing one quad.
- **Admission bound:** the context-local resting cache is capped at 4 MiB and
  512 `(pack, device-pixel side)` entries. A single cropped glyph is bounded by
  the existing 192-pixel side ceiling. Idle display never builds an animation
  atlas.
- **Limits:** generation is synchronous on the first use of each pack and size
  so the glyph is never blank. Release startup time, texture-manager overhead,
  cache churn across DPI changes, RSS and driver bytes remain to be measured.

## 2026-11-13: Engine persistence and write cadence

- **What changed:** the settings and the last document are written by the engine,
  to a place the host names. `engine::save::Save` holds `settings.json` and
  `session.json` under `host::Machine`'s library directory, and writes nothing at
  all when the host gave it none. `ui-egui/src/import.rs` is the only module that
  names `eframe::Storage`; it moves the browser's two keys into those files once,
  and only when neither file exists yet and the store still holds a key.
- **When it writes:** the cadence is `save::EVERY`, half a second, armed by
  `Save::touch` (a dial moved, a page turned, a library write), so the next frame
  more than half a second past the last one carries it to disk, and `on_exit`
  flushes whatever is outstanding. A refused write re-arms the flag instead of
  dropping it, and the refusal surfaces as a toast rather than a dialog.
- **What survives an interrupted write:** `mareader_library::disk::write_atomic`
  leaves a temp file behind when a write is cut short, and `load` does not read
  it. `save_tests.rs`'s `a_temp_file_left_by_an_interrupted_write_is_not_read`
  holds that invariant.
- **What reaches the engine by name:** `engine::options::parse` answers 49 of
  `set_option`'s keys as `Command`s, in batches, because one key can write two
  settings. Shots, query strings and the headless CLI set dials through the same
  path, while the front end keeps only the keys that read window-ephemeral state.
  No file under `crates/ui-egui/src` is toolkit-free beyond the two-file
  allowlist, so `cargo xtask trapped` fails on the first violation.
- **Limits:** the browser preview still persists through the browser's store,
  because that is the only store available on web. `persist_window: true` leaves
  window geometry in eframe's own `egui_storage.json`, which no code here reads.
  None of this measures RSS, write latency or a real disk's behaviour under power
  loss; the bounds are about what is written, by whom and when.

## 2026-11-15: Streaming covers, weight loading and frame allocations

- **What changed:**
  - **EPUB covers (`crates/session`):** `cover_bytes` streams the cover image
    directly from the zip archive without unpacking or parsing the whole book.
  - **PDF rendering (`crates/pdf`):** `RenderSession` is reused across tiles on
    the same page instead of re-interpreting shared document state per call.
  - **Kokoro ONNX weights (`crates/kokoro`):** model tensors stream from disk
    by byte offset instead of reading the whole ONNX archive into a single
    `Vec<u8>` buffer at load time.
  - **Search (`crates/search`):** soft-hyphen folding scans in place without
    building temporary stripped strings per page.
  - **G2P (`crates/g2p`):** neural fallback layers store flattened vectors and
    reuse an attention KV cache across decoding steps.
  - **GPU & notes (`crates/ui-egui`):** glass and page passes reuse uniform
    buffers (packing params via `as_chunks_mut`), and the Notes panel caches
    derived rows between revisions.
- **Verification:** all 75 workspace test suites (2,131 passed, 0 failed) and
  headless CLI scripts passed in CI.
- **Limits:** this entry records the structural allocation reductions only;
  before/after peak RSS and wall-clock timings remain to be measured with
  `python3 tools/ci.py memory` on release builds.
