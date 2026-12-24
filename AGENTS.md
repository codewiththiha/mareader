# AGENTS.md — Binding Engineering Rules & Documentation Map

These rules bind every AI agent and human contributor in this repository and
take precedence over every other doc. Detailed operating rules live in
[`docs/guides/`](docs/guides/) (equally binding); domain specs live in
[`docs/README.md`](docs/README.md); build/CLI commands live in
[`docs/development.md`](docs/development.md); agent boot steps live in
[`CLAUDE.md`](CLAUDE.md).

## Task-to-doc routing (`MUST` read before acting)

Prefer retrieval from these versioned docs over training-data assumptions:

| Task or area | Required docs (`MUST` read before editing) |
|---|---|
| **Every code or test change** | [`docs/guides/shape-and-tests.md`](docs/guides/shape-and-tests.md) and [`docs/reuse.md`](docs/reuse.md) |
| **Build, CI, cache, commits, PRs, releases** | [`docs/guides/ci-and-commits.md`](docs/guides/ci-and-commits.md), [`docs/development.md`](docs/development.md), [`docs/verification.md`](docs/verification.md) |
| **UI, theme, modals, z-order, animations, shots** | [`docs/guides/ui-and-resources.md`](docs/guides/ui-and-resources.md), [`docs/guides/full-width-scroll.md`](docs/guides/full-width-scroll.md), [`docs/design.md`](docs/design.md), [`docs/ui-layers.md`](docs/ui-layers.md), [`docs/animation-performance.md`](docs/animation-performance.md) |
| **Engine, commands, crate layers, porting** | [`docs/architecture.md`](docs/architecture.md), [`docs/adr/0007-engine-first.md`](docs/adr/0007-engine-first.md), [`docs/porting.md`](docs/porting.md) |
| **PDF, EPUB, reflow, search, thumbnails** | [`docs/pdf.md`](docs/pdf.md), [`docs/epub.md`](docs/epub.md), [`docs/epub-layout.md`](docs/epub-layout.md), [`docs/epub-support.md`](docs/epub-support.md), [`docs/search.md`](docs/search.md), [`docs/thumbnails.md`](docs/thumbnails.md) |
| **Library, covers, shelves, Space, sync** | [`docs/library.md`](docs/library.md), [`docs/library/pack.md`](docs/library/pack.md), [`docs/sync.md`](docs/sync.md), [`docs/study-mode.md`](docs/study-mode.md) |
| **Dictionary, CEFR, marks, study mode, AI** | [`docs/study.md`](docs/study.md), [`docs/study-mode.md`](docs/study-mode.md), [`docs/assist.md`](docs/assist.md), [`docs/page-ai.md`](docs/page-ai.md), [`docs/selection-ai.md`](docs/selection-ai.md) |
| **Memory, teardown, installers, file associations** | [`docs/memory.md`](docs/memory.md), [`docs/packaging.md`](docs/packaging.md), [`docs/release-notes.md`](docs/release-notes.md) |

## Project & reference checkout

mareader2 rewrites [mareader](https://github.com/codewiththiha/mareader) natively
in Rust (`egui` + `wgpu`, `hayro` PDF, `parley` EPUB). Parity is **functional**
([`docs/adr/0005-functional-parity.md`](docs/adr/0005-functional-parity.md)),
tracked in `parity/mareader-features.toml` (`cargo xtask parity`). Rebuild from
user goals and edge cases rather than porting web layouts or workarounds
([`docs/porting.md`](docs/porting.md)); grep `../mareader` (`MAREADER_DIR`)
before asserting what mareader does.

## Assets

Allowed SPDX licences only: `MIT`, `ISC`, `BSD-2-Clause`, `BSD-3-Clause`,
`Apache-2.0`, `OFL-1.1`, `CC0-1.0`, `CC-BY-4.0`, or contributor-original. Every
shipped/embedded asset has an `ATTRIBUTION.toml` entry with SHA-256 (`cargo xtask
assets`). Stock icons are build-compiled Lucide geometry behind
`crates/ui-egui/src/icons/` ([`docs/adr/0004-lucide-icons.md`](docs/adr/0004-lucide-icons.md));
never bundle system fonts or unclear-origin assets.

## Never crash

Every PDF, EPUB, settings file, drag payload, and keystroke is untrusted:

- No `unwrap`, `expect`, `panic!`, `unreachable!`, or `todo!` in non-test code
  unless provably infallible with a justifying comment.
- Use `.get(..)` and char-boundary string slicing on input-derived indices; use
  checked/saturating arithmetic and guard `0`, `NaN`, and `±Inf` (`f32::NAN.clamp`
  stays `NaN`). Cap input-sized allocations and recursion depth.
- Workspace denies `unsafe_code` outside five owner-audited files enforced by
  `cargo xtask unsafe` (`apps/mareader/src/{traffic_lights,open_files}.rs`,
  `crates/speech/src/mac_voices.rs`, `crates/memory/src/lib.rs`,
  `crates/nn-core/src/simd.rs`). Every crash fix adds a regression test.

## Layering & the eight engine-first laws

`cargo xtask layers`, `wasm`, and `trapped` enforce [`docs/architecture.md`](docs/architecture.md):

1. **One owner:** `engine::Session` (L5) owns all durable state; `ui-egui` (L6)
   owns only window-ephemeral `UiState`, and only `ui-egui` draws.
2. **One door:** State mutates only via `Session::execute(&mut self, Command)`
   (`execute_id`); `Session` exposes no public mutable fields or `_mut()`.
3. **Every command registered:** Exhaustive `Command::id()` row in `engine::SPECS`.
4. **Two enums:** `engine::Command` for app state; `ui_egui::UiCommand` for
   chrome-only actions (`ui-egui` never matches over `engine::Command`).
5. **No toolkit below L6:** L0–L5 and `apps/mareader-cli` never depend on or
   name `egui`, `eframe`, `egui_kittest`, `winit`, `wgpu`, or `rfd`. Every
   L0–L5 crate, `ui-egui`, and `mareader-web` compile for `wasm32-unknown-unknown`
   (`assist` is the sole declared exemption).
6. **The machine is a trait:** OS seams cross `engine::Host`.
7. **Results leave as events:** `Session::drain() -> Vec<Event>`.
8. **The engine saves itself:** Atomic `settings.json` / `session.json` writes.

## Core shape, test, doc & commit invariants

Full rules in [`docs/guides/shape-and-tests.md`](docs/guides/shape-and-tests.md)
and [`docs/guides/ci-and-commits.md`](docs/guides/ci-and-commits.md):

- **Split by responsibility, reuse first:** Search [`docs/reuse.md`](docs/reuse.md)
  before adding helpers. Compose UI onto `crates/ui-egui/src/shared/` and
  `<feature>/shared/`. Place new responsibilities in focused domain modules
  rather than appending unrelated logic to open facades (`app.rs`, `lib.rs`).
- **800-line modularity review (non-blocking):** `python3 tools/shape_check.py
  --dups` blocks duplicate 5+-line function bodies and flags touched `src/`
  files over **800 production lines** (inline `#[cfg(test)] mod tests` excluded).
  Keep cohesive single-purpose modules intact; when a file mixes purposes,
  extract the concern **together with** its inline unit tests into a submodule.
- **Inline unit tests & strict comments:** Keep unit tests inline in `#[cfg(test)]
  mod tests` (never `*_tests.rs`); integration suites use `autotests = false` +
  `tests/main.rs`. Respect `comment_check.py` (`<= 4`-line `///`, `<= 1`-line /
  `15`-word `//`) and `doc_check.py` (lean docs `<= 150` lines for entrypoints
  and `docs/guides/*.md`, valid cross-links).
- **Commits & gates:** Conventional commits `<= 50` chars (`commit_check.py`),
  body required past 50 changed lines; never weaken tests or edit `.github/workflows/`.

## Gates

Choose execution mode first via `python3 tools/ci.py mode`
([`docs/guides/ci-and-commits.md`](docs/guides/ci-and-commits.md)):

```sh
cargo fmt --all --check
cargo clippy -p <crate> -j 2 --all-targets -- -D warnings
cargo test -p <crate> -j 2
cargo xtask layers && cargo xtask wasm && cargo xtask trapped
cargo xtask ui-commands --check && cargo xtask panel-commands && cargo xtask z-order
cargo xtask parity && cargo xtask assets && cargo xtask comments
python3 tools/shape_check.py --dups && python3 tools/doc_check.py
```
