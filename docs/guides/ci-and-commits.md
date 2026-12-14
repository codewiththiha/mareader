# CI Modes, Verification Profiles, Commits, and Releases

> **Index:** [`AGENTS.md`](../../AGENTS.md) · [`Docs map`](../README.md) · **Related:** [`docs/verification.md`](../verification.md) · [`docs/development.md`](../development.md) · [`docs/release-notes.md`](../release-notes.md) · [`shape-and-tests.md`](shape-and-tests.md)

Binding workflow rules for verification mode selection, CI caches, vertical
delivery, git history, release notes, and Definition of Done.

## Session start: choose where the gates run

Run `python3 tools/ci.py mode` before any `cargo` command (and after any sandbox
reset). Precedence: **(1)** explicit user instruction, **(2)**
`MAREADER_VERIFY=local|cache|ci`, **(3)** hardware/token auto-detection. State
the chosen mode and reason in your first report:

| Mode | Picked when | Compiles locally | Tests & runtime | Waits on |
|---|---|---|---|---|
| `local` | `>= 8 GiB` RAM, `>= 4` cores, `>= 10 GiB` disk | Scoped `-p <crate> -j 2` | Local | `ci.py final` before merge |
| `cache` | x86_64 Linux + token + `>= 6 GiB` free | `cargo fmt` + scoped `clippy` on restored cache | CI quick gate | Quick gate, then `final` |
| `ci` | Everything else | Nothing (run Python checks + `fmt` if installed) | CI quick gate | Quick gate, then `final` |

- **Cache mode setup:** Run `python3 tools/ci.py cache status`, `cache restore`
  (into `/home/user/.cache/{rustup,cargo,target-mr}` with repo at
  `/home/user/mareader2`), and `source /home/user/.cache/env.sh` in every shell
  so Cargo fingerprints match (`CARGO_INCREMENTAL=1`, `DEV_DEBUG=0`,
  `TEST_DEBUG=0`). If `> 30` commits stale or restore fails, fall back to `ci`.
- **CI mode setup:** Compile nothing locally. Run cheap gates (`shape_check.py
  --dups`, `doc_check.py`, `comment_check.py`, `commit_check.py`), push, and
  take screenshots via `python3 tools/ci.py shots` (never local wasm + browser).

## Quick vs full CI profiles & cache discipline

Details and benchmarks live in [`docs/verification.md`](../verification.md):

- **Quick** (every `<type>/<slug>` branch push): runs `Check / fmt, clippy,
  test` + xtask rules to completion so one push surfaces all failures at once.
  Watch with `python3 tools/ci.py watch` (`--detach` / `--tail`; never hand-roll
  API sleep loops). Read the full failure digest and fix everything in one push.
- **Full** (`main`, PRs, `[ci full]`, or `python3 tools/ci.py final`): adds
  `wasm`, `each commit`, `macos-latest`, and `windows-latest`. Run `final` once
  the slice is complete before merging to `main`.
- **Cache safety:** Install `tools/hooks/pre-push`. Never add `sccache` or key
  caches on commit SHAs; isolate `Cargo.lock`, toolchain, or `CARGO_*` changes
  in dedicated commits. Report warm quick gates exceeding `12 min`.

## Always checkable & concurrent work

- **Slice vertically:** Land end-to-end user-visible slices (model, command,
  view, test); `main` always runs on desktop (`cargo run -p mareader`).
  `tools/web.sh --serve 8080` is a best-effort preview—stub desktop-only APIs in
  `apps/mareader-web` rather than distorting desktop architecture.
- **Reachable states & honest UI:** Register engine actions in `engine::SPECS`
  and window-only states in `set_option` (`shot` / `?key=value`). Mark partial
  controls muted in UI and `partial` in `parity/mareader-features.toml`. Update
  [`ROADMAP.md`](../../ROADMAP.md) on major milestones.
- **Concurrent branches:** Scope branches to disjoint areas so `Cargo.toml` and
  `parity/mareader-features.toml` have one clear owner; separate move-only
  commits from behavior changes.

## Commits, pull requests, and release notes

- **Land on a branch, never straight on `main`.** Work happens on
  `<type>/<slug>`, is pushed, and comes in with `git merge --no-ff`, so every
  slice keeps one merge commit of its own. Delete the branch once it is in
  (`git branch -d`, and the remote one with `git push <remote> --delete`), and
  never force-push `main`: it takes no history rewrite, so a slice that landed
  directly there cannot be turned into a merge afterwards.
- **Conventional commits (`<= 50` chars):** `type(scope): summary` (`feat`,
  `fix`, `perf`, `refactor`, `docs`, `test`, `build`, `ci`, `chore`), imperative,
  lowercase, no trailing period. Enforced by `tools/commit_check.py` (`--install`
  for hook; PR titles must fit `<= 50` chars including ` (#NN)`).
- **Bisectable & credential-clean:** Every commit compiles standalone. Include a
  what/why/verification body when `> 50` lines change (`perf` commits record
  command, machine, before/after). Squash fixups before pushing; rewrite history
  only with `--force-with-lease`; never commit secrets or credentials.
- **Release notes ([`docs/release-notes.md`](../release-notes.md)):** Wrap
  `docs/releases/v<version>.md` user-facing `### New` / `### Fixes` bullets in
  `<!-- release-summary:start -->` / `<!-- release-summary:end -->`.

## Definition of done

1. Implemented, with `shot` visual inspection on every UI change.
2. Local/quick gates and full CI profile are green on the pushed SHA.
3. Docs (`design.md`, `architecture.md`, `reuse.md`, `memory.md`, parity ledger)
   match current behavior and pass `python3 tools/doc_check.py`.
4. Added comments pass `comment_check.py` and `comment_budget.py`.
5. Final summary states changes, verification, and any remaining limits/blockers.
