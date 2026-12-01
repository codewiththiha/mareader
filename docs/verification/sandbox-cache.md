# Verification: Sandbox Lint Cache, Tokens, and Real-Machine Checks

> **Index:** [`AGENTS.md`](../../AGENTS.md) · [`Docs map`](../README.md) · **Parent:** [`docs/verification.md`](../verification.md) · **Related:** [`remote-and-tts-parity.md`](remote-and-tts-parity.md) · [`../guides/ci-and-commits.md`](../guides/ci-and-commits.md) · [`../packaging.md`](../packaging.md)

## The sandbox cache

After a sandbox reset, local mode would start with a 30-minute cold build.
`python3 tools/ci.py cache restore` instead downloads a build that CI made
and unpacks it here. The build covers what the sandbox runs locally:
clippy on the workspace and on wasm, plus the xtask gates. It ships the
toolchain too. `python3 tools/ci.py cache build` refreshes it, and
`--full` adds the test binaries and the `shot` example for local mode.

**Use it only when it is needed.** Each step costs minutes:

- **Restore** only on a cold machine (after a reset) when local work is
  wanted: local mode, or CI mode's hybrid loop. In plain CI mode nothing
  compiles locally, so skip it. A warm machine never needs it.
- **Build** rarely by hand. CI's `Cache / sandbox` job already starts a
  cache build after every green push, and keeps the newest two caches
  ("CI time"). Build by hand only when `restore` finds no live cache, or
  when a commit that never went green must be cached. An older cache is
  still worth restoring: dependencies are reused, and only crates edited
  since then recompile.
- **`--cold`** only to move to a new toolchain or to drop accumulated
  leftovers. The cache ships its own compiler, so it keeps the one it was
  first built with until then.

- **What is inside.** The `rustup` toolchain (with the wasm and macOS
  targets, clippy and rustfmt), the cargo registry and the `target-mr`
  directory, packed with zstd. The artifact is kept for 30 days. With
  `--full`, `target-mr` holds every test binary: 23 GB unpacked and
  5.6 GB to download (2026-10-27), against 7 GB and 1.7 GB on 2026-10-14.
  That is why the sandbox's default cache builds lint only.
- **Why a build takes minutes, not 13.** Normal CI jobs start from
  GitHub's saved build and only compile our crates. That saved build sits
  at other paths with other settings, so cargo cannot reuse it here. A
  cold cache build therefore compiles all ~300 crates on one machine. A
  normal cache build instead downloads the previous cache inside GitHub
  (100 MB/s, about 30 s), compiles only what changed, and repacks.
- **Why `target-mr` sometimes starts afresh.** Cargo never deletes a stale
  artifact. It names a dependency's files by version, so a lock change
  leaves the old files behind: one seed across 612 commits carried 1.1 GB
  of them. The seed step therefore keeps the toolchain and the registry,
  but drops `target-mr` when `Cargo.lock` or the build set (lint or full)
  differs from the cached one. That build takes 12–17 min on a runner,
  and nobody waits for it. A workspace crate keeps its file names across
  edits, so the other refreshes do not grow the cache.
- **Why it can be reused.** Cargo keys its cache on absolute paths, the
  compiler version and the build profile. So the CI job clones the repo to
  `/home/user/mareader2` and uses `/home/user/.cache/{rustup,cargo,target-mr}`
  with `capped.sh`'s profile (`debug = 0`). It builds with the toolchain it
  then ships.
- **Incremental compilation stays on.** It is part of the profile hash, and
  the runner turns it off (`CARGO_INCREMENTAL=0`). With it off, every
  workspace crate rebuilt after a restore, though no dependency did. The
  job sets `CARGO_INCREMENTAL=1` to match cargo's default here.
- **Why nothing recompiles.** Cargo also compares file times. The cache
  records every tracked file's time. `restore`, and the next cache build's
  seed step, give each file that is unchanged since the cached commit its
  recorded time back. So only crates edited since then recompile.
- **When to use it.** A fresh sandbox where the user wants local mode, or
  CI mode with a warm cache for the hybrid loop. A stale cache still works:
  only what changed recompiles. Past about 30 commits, though, that is
  most of the workspace, and `restore` says so. Lint in CI then.
- **Limits.**
  - It fits only a machine with this exact layout (x86_64 Linux, the paths
    above); anywhere else, cargo would rebuild from scratch.
  - It refuses to overwrite an existing cache unless you pass `--force`.
  - It needs about 4× the archive size in free disk while unpacking.
  - It installs `zstd` with `sudo apt-get` if it is missing.

GitHub's own build caches (`actions/cache`, `Swatinem/rust-cache`) cannot
be downloaded outside a runner; `gh` has no command for it. That is why the
cache travels as a workflow artifact.

## The token

- **Reads need no token.** This repository is public, so `watch` and
  `mode` work without one, at 60 API requests an hour.
- **Other commands need one.** Dispatching (`shots`, `web`, `cache build`)
  and downloading artifacts need a token with Actions read and write and
  Contents read.
- **How to pass it.** Set `$GITHUB_TOKEN` or `$GH_TOKEN`, or pass
  `--token-file PATH` before the subcommand. The tool never writes the token
  anywhere. Never commit it, and mask it in any output you paste.

## Troubleshooting

- **"is not on GitHub: push it first."** Shots, web and cache work from
  pushed commits only. Push the work branch first.
- **"no workflow runs appeared."** The push may have touched only `docs/`,
  which CI ignores, or the branch name may not match a `<type>/` prefix.
- **HTTP 403 when dispatching.** The token lacks Actions write, or it has
  expired.
- **`--offline` says "failed to download" after a restore.** The cache
  leaves out the `.crate` archives, and cargo wants them even with the
  sources unpacked. Run `cargo fetch` once, which takes about 3 s. A
  private git dependency needs the token for that fetch.
- **Restore says files "already exist."** The machine is already warm. Pass
  `--force` only if the cache there is broken.
- **Crates recompile after a restore.** Run `cargo build -v`. A "Dirty"
  line names a stale file or setting. A crate compiling with no "Dirty"
  line has a new hash: compare its JSON under `target-mr/debug/.fingerprint/`
  with the restored one. A differing `profile` field means a profile
  setting differs, as `CARGO_INCREMENTAL` once did. If all dependencies
  recompile instead, the paths or the toolchain differ; `restore` prints
  the cached `rustc`.

## What only a real machine can check

Headless tests prove Mareader asks for the right thing: a caption click,
a drag on the empty bar, a press on a frameless edge each send their
window command (`crates/ui-egui/tests/chrome.rs`). Whether the system then
moves, resizes or closes the window is eframe's and the OS's, so the
owner checks these on real machines before 1.0:

| Check | Where | How |
| --- | --- | --- |
| Drag the empty title bar; double-click it | every OS | the window follows; it maximises and restores |
| Resize from each edge and corner | Windows; Linux on Wayland and X11 | the cursor changes, the window resizes |
| Caption buttons | Windows; GNOME | minimise, maximise and restore, close |
| Traffic lights | macOS | sit in the bar at x 20, slide with the sidebar |
| Open from the file manager | every OS, installed | the book opens in the running window |

**2026-10-17, macOS:** the owner ran the Mac rows on a real Mac with an
installed build: the bar drags and double-clicks, the traffic lights sit
in the bar and slide with the sidebar, and books open from Finder into
the running window. All passed. Each installer's launch is also checked
in CI on every OS (`docs/packaging.md` section Installers from CI).
