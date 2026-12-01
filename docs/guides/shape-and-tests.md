# Shape, Modularity, Reuse, Testing, and Comments

> **Index:** [`AGENTS.md`](../../AGENTS.md) · [`Docs map`](../README.md) · **Related:** [`docs/reuse.md`](../reuse.md) · [`docs/architecture.md`](../architecture.md) · [`ui-and-resources.md`](ui-and-resources.md) · [`ci-and-commits.md`](ci-and-commits.md)

Binding rules for file organization, UI/code reuse, testing, parity evidence,
and comments. Read alongside [`docs/reuse.md`](../reuse.md) before editing Rust
or Markdown files.

## Modularization and the 800-line review

- **Split by responsibility, not line count:** Separate types/models,
  state/session rules, I/O and persistence, format parsing, and UI components
  once a module takes on more than one job. Agents copy the nearest file's
  shape: place new responsibilities in focused domain modules (`shared/`,
  `chrome/`, `reading/`, or `<feature>/`) rather than appending unrelated logic
  to open facades (`app.rs`, `lib.rs`, `mod.rs`).
- **800-line modularity review (advisory, non-blocking):** `python3
  tools/shape_check.py --dups` flags touched `src/` files over **800 production
  lines** (inline `#[cfg(test)] mod tests` is excluded; `--review` lists all):
  - **Cohesive single purpose → keep intact:** Keep adding in place when the
    file owns one job (e.g., a parser or phonetic table) and splitting would
    expose private internals via `pub(super)` or hurt unit-test locality.
  - **Mixed purposes → split code AND its unit tests together:** Extract a
    self-contained concern into `foo/<concern>.rs` **along with its `#[test]`
    cases** in `<concern>.rs`'s own inline `#[cfg(test)] mod tests`. Never evict
    unit tests alone or chop arbitrary trailing lines into an overflow shard.
- **Plan module layout first:** Outline module tree, crate layer (`L0..L7`), and
  interfaces before multi-file work. Keep `foo.rs` as facade with private
  children under `foo/` (`pub(super)` at most). Avoid `utils`, `helpers`,
  `misc`, or `common` module names (except `tests/common/mod.rs`). Move-only
  commits never alter signatures or behavior.
- **Structural linters:** `cargo clippy --workspace --all-targets -- -D warnings`
  enforces `cognitive_complexity` (`<= 25`), `too_many_arguments` (`<= 7`), and
  widget-bypass lints (`clippy.toml`); `cargo xtask` enforces `layers`, `wasm`,
  `trapped`, `panel-commands`, `ui-commands`, `z-order`, `parity`, and `unsafe`.

## Reuse before writing

- Search existing helpers and [`docs/reuse.md`](../reuse.md) first; record the
  search in commit bodies (`> 50` changed lines) and index new shared helpers in
  `docs/reuse.md` in the same commit. Extract on the second real caller; delete
  dead code, forwarding-only wrappers, and invariant-free single-field types.
- **Two-tier UI sharing (`crates/ui-egui/src`):** cross-feature widgets live in
  `crates/ui-egui/src/shared/` (never naming feature state); single-feature
  shared helpers live in `crates/ui-egui/src/<feature>/shared/` composing
  strictly downward onto `crate::shared` (promote on the second feature caller).
- **Non-UI & test sharing:** shared core code lives in the lowest shared crate
  (new L0 crates require owner approval); unit fixtures live in
  `src/test_support.rs` (`testing::ui_harness` in `ui-egui`); integration
  fixtures live in `tests/common/mod.rs` or `tests/support/mod.rs`; voice parity
  helpers live in `tools/parity-kit`. `shape_check.py --dups` blocks duplicate
  5+-line function bodies across production and test code.

## Testing, parity, and four-zoom review

- **One home per module's unit tests:** Keep unit tests inline in `#[cfg(test)]
  mod tests` inside their owning `.rs` file—never split across inline and
  external files, and never create `*_tests.rs` (`cargo xtask trapped`). Use
  top-level `tests/` with `autotests = false` and a single `tests/main.rs`
  binary for public-API integration suites.
- **Disciplined verification:** Prove bug-fix tests fail before the fix. Cover
  document lifecycle edges (open → use → close, close mid-render, rapid reopen,
  reader ↔ library, multi-pane, stale channel drops). Reuse mareader's edge-case
  tests where behavior matches. Never weaken assertions to pass a gate.
- **Honest parity (`parity/mareader-features.toml`):** `shipped` requires a real
  `path::test_fn` citation plus `command = "<id>"` or `ui_only = true`;
  `partial` and `dropped` explain what is missing or why in `notes`. Update
  citations in the same commit whenever tests or features move.
- **Review every update at four zooms:** *Clause* (`get()`, char boundaries,
  `0`/`1`-based pages, pt vs px) → *Function* (total on empty/zero/max/malformed)
  → *File* (single truth, minimal `pub`, accurate docs) → *Project* (layers,
  teardown, idle frames, parity, [`docs/design.md`](../design.md)).

## Docs and comments

- **Rust docs (`///` and `//!`):** State contracts; first line is one sentence
  `<= 80` cols; block `<= 4` lines including module docs. State invariants,
  units, failure cases, ordering, and at most one example. Public core items
  need a first line; private functions `< 10` lines get at most one; docs never
  exceed the item documented. `comment-check: allow` is reviewer-visible.
- **Line comments (`//`):** At most `1` line, `80` cols, and `15` words, with no
  allow marker. Budget: `1` `//` per `25` added Rust lines (floor `2`), max `3`
  per function (`tools/comment_budget.py`). State constraints code cannot show;
  no narration, history, dividers, commented-out code, `TODO`, or `FIXME`.
  Run `tools/comment_check.py --self-test` when changing scanner rules.
- **Markdown docs:** Keep `AGENTS.md`, `CLAUDE.md`, `ROADMAP.md`, `README.md`,
  `docs/README.md`, `docs/guides/*.md`, `docs/adr/*.md`, and crate `README.md`s
  `<= 150` lines and domain docs `<= 380` lines in their domain folder, with
  bidirectional links and `#anchors` verified by `tools/doc_check.py`.
