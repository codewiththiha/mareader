# CLAUDE.md

Quick-start entrypoint for coding agents. Binding rules and the full task-to-doc
routing table live in [`AGENTS.md`](AGENTS.md); the complete documentation tree
lives in [`docs/README.md`](docs/README.md).

## Session start (`MUST` execute in order)

1. Read [`AGENTS.md`](AGENTS.md), then read every guide/spec required for your
   task from `AGENTS.md`'s routing table (`docs/guides/*.md` and domain specs).
2. Read [`ROADMAP.md`](ROADMAP.md) for current status and consult
   [`docs/reuse.md`](docs/reuse.md) before adding any helper, widget, or test
   fixture.
3. Run `python3 tools/ci.py mode` before any `cargo` command (`local`, `cache`,
   or `ci` workflow details in [`docs/guides/ci-and-commits.md`](docs/guides/ci-and-commits.md)).
4. Ensure git hooks are armed (`python3 tools/commit_check.py --status` and
   `tools/hooks/pre-push`); see [`docs/development.md`](docs/development.md) for
   workspace layout, CLI commands, and the `shot` look-loop.

## Non-negotiable reminders

- **Never crash on untrusted input:** no non-test `unwrap`/`expect`/`panic!`, no
  unchecked indexing or non-char-boundary slicing, no unapproved `unsafe`.
- **Engine-first (`L0..L7`):** durable state lives in `engine::Session` behind
  `Command` (`engine::SPECS`); only `crates/ui-egui` draws (`UiCommand` for
  chrome); L0–L5 + `ui-egui` + `mareader-web` stay `wasm32`-clean.
- **Modularity & tests ([`docs/guides/shape-and-tests.md`](docs/guides/shape-and-tests.md)):**
  plan modules by responsibility; keep unit tests inline in `#[cfg(test)] mod
  tests` (`autotests = false` + `tests/main.rs` for integration suites); when
  `shape_check.py` flags `> 800` production lines, keep cohesive units intact or
  extract a distinct concern **together with** its inline unit tests.
- **Lean, cross-linked docs:** keep `AGENTS.md`, `CLAUDE.md`, `ROADMAP.md`,
  `docs/README.md`, and `docs/guides/*.md` `<= 150` lines and run
  `python3 tools/doc_check.py` whenever editing Markdown docs.
