# Verification: local mode and CI mode

> **Index:** [`AGENTS.md`](../AGENTS.md) · [`Docs map`](README.md) · **Related:** [`guides/ci-and-commits.md`](guides/ci-and-commits.md) · [`development.md`](development.md) · [`memory.md`](memory.md) · [`packaging.md`](packaging.md)

Every change is proven by the same gates ([`AGENTS.md`](../AGENTS.md) *Gates*):
formatting, Clippy, unit/integration tests, `cargo xtask` checks, Python static
checks (`shape_check`, `doc_check`, `comment_check`, `commit_check`), and visual
shots on UI changes. What differs between machines is **where** they execute.

## Choosing a mode (`python3 tools/ci.py mode`)

| Mode | When selected | Local work | Remote CI work |
|---|---|---|---|
| `local` | `>= 8 GiB` RAM, `>= 4` cores, `>= 10 GiB` free disk | Scoped `fmt`, `clippy -p <crate> -j 2`, `test -p <crate> -j 2`, `xtask`, `shot` | `ci.py final` before merge |
| `cache` | Low-RAM x86_64 Linux + GitHub token + `>= 6 GiB` free disk | `fmt` + scoped `clippy` over restored lint cache (`ci.py cache restore`) | Quick gate on push (`ci.py watch`), then `final` |
| `ci` | No local Rust toolchain, low disk, or non-Linux sandbox | Fast Python checks (`shape_check`, `doc_check`, `comment_check`, `commit_check`) | Quick gate (`ci.py watch`), `ci.py shots`, then `final` |

Explicit user instructions override `MAREADER_VERIFY`, which overrides hardware
detection. In `ci` mode, push branches named `<type>/<slug>` so the quick
profile triggers automatically; newer pushes cancel superseded runs on the same
branch.

## Quick and full

| | Quick | Full |
|---|---|---|
| Runs on | Push to `<type>/<slug>` branch | Pull requests, `main`, schedule, `[ci full]` in head commit, or `python3 tools/ci.py final` |
| Jobs | `Plan / profile`, `Check / fmt, clippy, test` | Quick jobs plus `Rust / wasm`, `Build / each commit`, `Build / macos-latest`, `Build / windows-latest` |
| Failure behavior | Runs every step in `Check` to completion so one push reports all lint, compile, test, and xtask failures at once | Waits for every job across all platforms and prints a full digest |
| Driver | `python3 tools/ci.py watch` (`--detach` / `--tail`) | `python3 tools/ci.py final` |

## Cache budget

GitHub Actions provides a `10 GB` cache budget per repository (7-day idle
expiry, LRU eviction past `10 GB`). Active caches cover `linux` (`Check` on
`main` and active branches), `wasm`, `macos-latest`, and `windows-latest`
(`main` only), cached `.deb` packages, and remote voice-model weights.
`.github/workflows/cache-gc.yml` deletes caches on branch/PR close and sweeps
dead refs and any `sccache/*` entries daily (`never` add `sccache` or commit-SHA
cache keys).

## CI time

Key invariants keeping the quick loop around `5–9 min` on warm GitHub caches:

- **Cached apt packages (`.github/actions/apt`):** Every Linux workflow installs
  system packages via `.github/actions/apt` (never bare `apt-get`), avoiding
  `4–29 min` Ubuntu mirror stalls except on runner-image cache misses.
- **Line-table debug info:** CI sets `CARGO_PROFILE_DEV_DEBUG=line-tables-only`
  across `Check`, `shots`, and `memory` so test binaries link faster while
  preserving file:line panic backtraces and sharing build artifacts.
- **Background sandbox cache refresh:** `Cache / sandbox` packs the `~1.2–1.6
  GiB` lint build asynchronously after green pushes without delaying `watch`.
- **Docs-only fast path on GitHub:** Markdown-only edits (`docs/**`, `*.md`)
  skip heavy Rust compile jobs in `.github/workflows/ci.yml` while `doc_check`
  and `comment_check` validate prose and links.

## Remote CI jobs, voice parity, and sandbox cache (`docs/verification/`)

| Sub-document | Topics covered |
|---|---|
| [`verification/remote-and-tts-parity.md`](verification/remote-and-tts-parity.md) | On-demand CI screenshots, web preview, memory runs, and Kokoro/Piper/Kitten/phoneme/system-voice parity jobs |
| [`verification/sandbox-cache.md`](verification/sandbox-cache.md) | Restorable sandbox lint cache (`ci_cache.py`), token setup, troubleshooting, and real-machine checks |
