# Verification: local mode and CI mode

> **Index:** [`AGENTS.md`](../AGENTS.md) · [`Docs map`](README.md) · **Related:** [`guides/ci-and-commits.md`](guides/ci-and-commits.md) · [`development.md`](development.md) · [`memory.md`](memory.md) · [`packaging.md`](packaging.md)

Every change is proven by the same gates (AGENTS.md, "Gates"): format,
clippy, tests, the xtask checks, and a look at the result. What differs
between machines is **where** they run. Neither mode is fixed: an agent
chooses per session, and the user can override the choice at any time.

| | Local mode | CI mode |
|---|---|---|
| Builds and tests | on this machine | on GitHub Actions |
| Verdict | the local gates | `python3 tools/ci.py watch` |
| Screenshots | `cargo run -p mareader-ui-egui --example shot` | `python3 tools/ci.py shots` |
| Browser preview | `tools/web.sh --serve` | `python3 tools/ci.py web` |
| Memory budgets | `cargo run -p mareader-ui-egui --example memory -- BOOK` | `python3 tools/ci.py memory --ref BRANCH` |
| Kokoro parity | none (needs the 650 MB model and builds) | `python3 tools/ci.py kokoro --ref BRANCH` |
| Piper parity | none (needs six voices and onnxruntime) | `python3 tools/ci.py piper --ref BRANCH` |
| Kitten parity | none (needs four builds and onnxruntime) | `python3 tools/ci.py kitten --ref BRANCH` |
| Other languages' phonemes | none (needs espeak-ng) | `python3 tools/ci.py ipa --ref BRANCH` |
| Chinese phonemes | none (needs misaki) | `python3 tools/ci.py hanzi --ref BRANCH` |
| System voices | none (Linux CI has no speech) | `python3 tools/ci.py system --ref BRANCH` |
| Installers | `cargo packager --release`, then `tools/check-installers.sh target/release` | `python3 tools/ci.py installers` |
| Polls CI | no | yes, until the verdict |

## Why two modes

A capable workstation builds the workspace in minutes and keeps its cache.
A sandbox does neither. The one this repository is developed in has 2 GB of
RAM and 2 cores, and its build cache is lost at every reset. Measured there
on 2026-10-14:

| | Time |
|---|---|
| Cold build of the gates, after a reset (one compiler at a time) | 30–35 min |
| CI, push to a green verdict (Rust / test median; 2026-11-10, see "CI time") | 15.2 min plus queue |
| CI, push to a red Gate job (median Gate time, before digest) | 15.5 s |
| `tools/ci.py shots`, dispatch to PNGs on disk | 70–85 s |
| `tools/ci.py web`, dispatch to the preview on disk (cold wasm build) | 2.5 min |
| `tools/ci.py cache restore` (lint builds, 1.2 GB at 7–17 MB/s, then unpack; 2026-10-27) | 2–3.5 min |
| The first local clippy after that restore (`-p mareader-ui-egui --all-targets`) | 28 s |
| The full local gates right after a restore (nothing compiles) | 11 s |
| `tools/ci.py cache build`, seeded from the previous cache | 2.5 min, plus changed crates |
| `tools/ci.py cache build --cold`, from nothing | 13.5 min |

So on such a machine the gates belong in CI, and on a workstation polling CI
is a waste: the same checks already passed locally.

## Choosing a mode

Highest precedence first:

1. **The user's words.** "Use CI", "use the workflow" or "don't build
   locally" mean CI mode, even on a fast machine. "Build locally" or "run the
   tests here" mean local mode, even on a slow one. The choice stands for the
   session, or until the user changes it.
2. **`MAREADER_VERIFY=local`, `cache` or `ci`** in the environment: a
   standing preference for a machine.
3. **Detection:** `python3 tools/ci.py mode` prints a recommendation, its
   reasons and the next commands. It picks local mode with at least 8 GiB of
   RAM (or cgroup limit), 4 cores and 10 GiB of free disk. Otherwise it picks
   cache mode when the sandbox cache fits: x86_64 Linux, a token, and 6 GiB
   free under `/home/user/.cache`. Failing that, CI mode.

State the mode and the reason in the first report of a session, so the user
can overrule it, e.g. "CI mode: 1.9 GiB RAM, 2 cores".

On a low-end machine, local mode still works; it is just slow. The first
build takes about half an hour. Run every cargo command through the
machine's memory cap, one compiler at a time. In the sandbox, a restored
cache cuts that first build down (see "The sandbox cache" below).

## Local mode

- Run the gates in AGENTS.md before each commit, and take shots with the
  `shot` example.
- Push when green. **Do not poll CI.** It runs the same checks, so its answer
  is almost always green, and waiting on it wastes the round.
- CI also builds on macOS and Windows, which a Linux machine cannot run
  locally. Glance at it with `python3 tools/ci.py watch --once` at the start
  of the next session, or before a release; a red result there is a real
  bug.

## CI mode

The loop, per change:

1. **Run the cheap checks locally.** They compile nothing:
   - `python3 tools/comment_check.py <files>`;
   - `python3 tools/commit_check.py --range origin/main..HEAD`;
   - `cargo fmt --all --check`, if a toolchain is installed (rustfmt only
     parses).
2. **Commit on a `<type>/<slug>` branch and push it.** CI runs on pushes to
   those branches (`feat/`, `fix/`, `perf/`, `refactor/`, `docs/`, `test/`,
   `build/`, `ci/`, `chore/`), so `main` only ever takes green commits.
3. **Watch the quick verdict:** run `python3 tools/ci.py watch`. A branch
   push runs one job, `Check` (see "Quick and full"). It stops at the
   first red job and prints the failing step: the command, its output and
   the error. Exit code 0 means green, 1 red, 2 still running. On a long
   wait, use `--detach` and read progress later with `watch --tail`; stop it
   with `watch --stop`.
4. **Red:** fix it in a new commit, push, and watch again. Never re-run a
   green run, and never re-run a red one hoping it turns green.
5. **Final:** when the slice is done, run `python3 tools/ci.py final`. It
   dispatches the full profile and waits for every job. Only a green final
   (or a green pull-request run) may merge.
6. **Green final:** merge into `main`, either by fast-forward
   (`git push origin HEAD:main`) or through a PR, then delete the branch. CI
   runs again on `main` for the same commit; there is no need to wait for it.
7. **Look at the result:** run `python3 tools/ci.py shots` for any visible
   change, at the four zooms ("Review every update").

What CI covers, against the local gates:

| Gate | CI job | Profile |
|---|---|---|
| `cargo fmt --all --check`, shape, comments, commit subjects | Check | quick and full |
| `cargo clippy --workspace --all-targets -D warnings` | Check | quick and full |
| `cargo test --workspace --no-fail-fast` (lavapipe for GPU tests) | Check | quick and full |
| `cargo xtask layers`, `trapped`, `parity`, `assets`, `unsafe` | Check | quick and full |
| `cargo xtask wasm` | Rust / wasm | full |
| every commit builds alone (`--locked`) | Build / each commit | full |
| clippy on macOS, with and without default features | Build / macos-latest | full |
| native macOS and Windows builds | Build / macos-latest, windows-latest | full |

**Hybrid.** In CI mode on a machine whose cache is warm, one targeted local
command is fine for a tight loop (for example
`cargo test -p mareader-ui-egui some_test`, under the memory cap). The gates
still come from CI. A restored sandbox cache holds lint builds only, so a
local test first needs `cache build --full`.

**Superseded runs.** A newer push to the same branch cancels the older run.
`watch` reports that run as superseded, not red; watch the branch head
instead.

## Quick and full (2026-11-11)

The dev loop waits on one job; the merge waits on all of them.

| | Quick | Full |
|---|---|---|
| Runs on | a push to a `<type>/<slug>` branch | pull requests, `main`, the schedule, `[ci full]` in the head commit, `ci.py final` |
| Jobs | `Plan / profile`, `Check / fmt, clippy, test` | those, plus `Rust / wasm`, `Build / each commit`, `Build / macos-latest`, `Build / windows-latest` |
| Stops | when Check ends; every step runs past a failure | when every job ends |
| Command | `python3 tools/ci.py watch` | `python3 tools/ci.py final` |

Why the loop was slow, measured from the GitHub API on 2026-11-11 over
the 25 runs on `refactor/engine-g2-reducer`:

- **No Rust cache existed.** `GET /actions/caches?key=v0-rust` returned 0
  entries; the repository held 15,316 caches using 10.74 GB of its 10 GB.
  15,310 were `sccache/*` entries from the deleted
  `refactor/ipa-rule-engine` branch. They evicted main's caches (LRU). Work
  branches could not save their own (`save-if` on main only), and main's
  env differed anyway. So every job compiled all ~300 dependencies at
  `opt-level = 2`: `rust-cache` restored in 0–8 s (a miss), Windows
  `cargo build` took 24 min, `cargo test` 13.7 min, and green runs took
  19–25 min from push to verdict.
- **Cache GC never ran.** `delete` and `schedule` triggers fire only from
  the default branch, and `cache-gc.yml` existed only on work branches.
  Its `--limit 1000` would also have left 14,000 entries.
- **The sandbox cache trailed the work.** It was rebuilt only after a green
  push to `main`, last on 2026-11-07 at `bf2cd85`, 32 commits behind the
  branch, which is past `restore`'s 30-commit staleness line.
- **One failure per round.** `cargo test` stopped at the first failing
  binary, and lint and test were separate jobs, each stopping at its first
  failing step.

The fixes: one quick job whose steps all run; Check saves its cache on
pushes; Cache GC runs from `main`; and the sandbox cache follows every green
push.

First measurements on the branch, 2026-11-12: the cold quick gate (its first
push, seeding `linux`) took 20.4 min; the next push, warm, took **5.0 min**,
inside the 6–9 min estimate. The sandbox cache job took 11.7 min seeded and
published a 1.61 GiB artifact; restoring it here took 3.9 min (1652 MB at
8.1 MB/s) and the first scoped clippy after it took 1.1 min. A final on a
warm Windows cache is still unmeasured.

## Cache budget

GitHub keeps 10 GB of Actions caches per repository and evicts the least
recently used beyond that; an entry unused for 7 days expires. What CI
needs, roughly: `linux` (Check, main and one or two branches), `wasm`,
macOS and Windows (main only), apt `.deb`s, and the voice-model caches of
the Remote tasks. Cache GC deletes caches of deleted branches and closed
pull requests at once, and sweeps dead refs and any `sccache/*` key
daily, 700 deletions per run (GITHUB_TOKEN allows 1,000 requests an hour).
Until GC runs from `main`, the owner can clear the leftovers once with
`gh cache delete --all -R codewiththiha/mareader2`; the next push to
`main` rebuilds the caches CI needs.

## CI time (before 2026-11-11)

Measured on 2026-11-10 from the **20 most recent completed CI workflow runs**,
then available from 2026-11-10 04:05 through 12:50 UTC. Each cell is the median
of that job's executed attempts; skipped and cancelled attempts are excluded,
so `n` varies. These are job durations, not push-to-verdict promises: queueing,
cache state and parallel jobs still determine wall-clock time. The current
critical path is `Rust / test`, with a 15.2-minute median.

| Job | Median | Executed attempts |
|---|---:|---:|
| Gate / no compiler | 15.5 s | 18 |
| Rust / lint | 5 min 14 s | 7 |
| Rust / test | 15 min 11 s | 7 |
| Build / macos-latest | 16 min 41 s | 5 |
| Build / windows-latest | 24 min 12 s | 5 |
| Gate / shape + fmt + changed crates (former job) | 3 min 38 s | 2 |
| Check / macos-latest (former job) | 5 min 8 s | 2 |
| Check / windows-latest (former job) | 7 min 7 s | 2 |

What made a change take an hour or more, and the fix for each:

- **The Ubuntu mirror stalled.** In 7 of the 16 runs, `apt-get update &&
  install` hung for 4–29 min in one job, and that job set the verdict
  (15–36 min). Shots stalled the same way. **Fix:** `.github/actions/apt`
  installs cached `.deb` files, keyed on the runner image and the package
  list. It asks the mirror only on a miss: once per new image, with
  timeouts and retries. Every apt install in `ci.yml` and `remote.yml`
  goes through it. Add a package through its `packages` input, never with
  a bare `apt-get`.
- **The sandbox cache was stale.** It was refreshed only by hand, and had
  fallen 612 commits behind. After each reset, the first local clippy took
  12–14 min instead of under one. **Fix:** CI's last job,
  `Cache / sandbox`, starts a cache build after every green push. It takes
  2–8 min on a runner, and nobody waits for it: `watch` gives its verdict
  without that job. The cache holds lint builds only (1.2 GB, not 5.6), so
  a reset now costs a 2–3.5 min restore and a 28 s first clippy. The cache job then deletes all but the newest
  two caches. `cache restore` warns when the cache it unpacked is more than
  30 commits behind. The cache job's wasm lint only warns: the browser
  preview is best-effort, and it once failed every refresh unnoticed.
- **Full debug info.** Every test binary linked full DWARF for the
  workspace crates. CI now builds with
  `CARGO_PROFILE_DEV_DEBUG=line-tables-only`, and `cargo test` fell from
  6.6 min to 4.3–5.5 min. A panic's backtrace still names files and
  lines. The shots and memory jobs set the same, so they
  still reuse the test job's build cache.
- **Prose-only pushes.** Changes to `docs/` and the top-level `*.md` files
  (AGENTS.md, README.md) skip CI.

Checked, and left alone:

- **Other workflows.** `Remote` and `Installers` run only when dispatched.
  They never queue ahead of CI, and a newer push cancels an older CI run.
- **The macOS and Windows builds.** They run in parallel and finish before
  the test job, so they add no time.
- **Testing only the crates that changed.** Almost every change touches
  `mareader-ui-egui`, the top crate, which nearly every test builds.
- **More sharing of the GitHub cache.** Workspace crates still compile in
  each job, because a fresh checkout gives every source file a new time.
  Only the dependencies come from the cache, and they restore in under a
  minute.

The fastest loop, per change:

1. **Lint locally only with a warm cache.** After a restore that is not
   stale, `cargo clippy` takes about 30 s. With a stale cache, or none,
   skip it: CI's lint job answers in about 2 min.
2. **Push, then start `watch` and the change's `shots` together.** Shots
   build from the same commit and do not wait for CI.
3. **A red job ends the watch at once,** with its digest. Fix it, push, and
   watch again.

Expect about 7–9 min per cycle, from push to a green verdict and shots.
Changing the cache key (the toolchain, `Cargo.lock`, or a `CARGO_*`
variable in a workflow) makes the next run rebuild every dependency once,
taking about 20 min.

## Remote CI jobs, voice parity, and sandbox cache (`docs/verification/`)

| Sub-document | Topics covered |
|---|---|
| [`verification/remote-and-tts-parity.md`](verification/remote-and-tts-parity.md) | On-demand CI screenshots, web preview, memory runs, and Kokoro/Piper/Kitten/phoneme/system-voice parity jobs |
| [`verification/sandbox-cache.md`](verification/sandbox-cache.md) | Restorable sandbox lint cache (`ci_cache.py`), token setup, troubleshooting, and real-machine checks |
