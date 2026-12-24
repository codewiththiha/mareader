# Documentation Map

> **Index:** [`AGENTS.md`](../AGENTS.md) · [`CLAUDE.md`](../CLAUDE.md) · [`ROADMAP.md`](../ROADMAP.md) · [`README.md`](../README.md)

Structured index of the repository knowledge base. Entrypoints and operating
guides (`AGENTS.md`, `CLAUDE.md`, `ROADMAP.md`, `docs/README.md`,
`docs/guides/*.md`) stay `<= 150` lines; domain specs stay `<= 400` lines and
route deeper sub-topics or historical audits into domain subfolders (`design/`,
`epub/`, `library/`, `study/`, `assist/`, `memory/`, `verification/`). Validate
all sizes and cross-links with `python3 tools/doc_check.py`.

## 1. Binding agent operating guides (`docs/guides/`)

| Guide | When to read |
|---|---|
| [`guides/shape-and-tests.md`](guides/shape-and-tests.md) | Modularity, 800-prod-line review, Clippy lints, two-tier `shared/` reuse, inline unit tests, parity & comment rules |
| [`guides/ui-and-resources.md`](guides/ui-and-resources.md) | Immediate-mode `egui` laws, `Tokens`, `modal::Dialog`, `z_order`, resource teardown, `shot` & `egui_kittest` |
| [`guides/ci-and-commits.md`](guides/ci-and-commits.md) | `local`/`cache`/`ci` modes, quick vs full CI, cache env, `<= 50`-char commits, end-to-end goals, release notes & DoD |

## 2. Architecture, reuse & contributor onboarding

| Document | Scope |
|---|---|
| [`architecture.md`](architecture.md) | `L0..L7` crate layering, engine-first session model, immediate-mode `egui` flow, texture page pipeline & threads |
| [`reuse.md`](reuse.md) | Shared-code & widget catalog (`crates/ui-egui/src/shared/`, `<feature>/shared/`, engine helpers, test harnesses) |
| [`development.md`](development.md) | Workspace crate map, CLI/xtask commands, adding a `Command` / `UiCommand`, and the headless `shot` look-loop |
| [`porting.md`](porting.md) | Rebuilding features from `../mareader` user outcomes, what not to port, and crate/concept mapping |
| [`adr/`](adr/0007-engine-first.md) | ADRs: [`0001` egui/wgpu](adr/0001-egui-wgpu-native.md), [`0002` parley](adr/0002-epub-via-parley.md), [`0003` page textures](adr/0003-pages-are-textures.md), [`0004` Lucide](adr/0004-lucide-icons.md), [`0005` parity](adr/0005-functional-parity.md), [`0006` shared doc](adr/0006-one-document-many-views.md), [`0007` engine-first](adr/0007-engine-first.md), [`0008` corner follow-ups](adr/0008-corner-follow-ups.md), [`0009` pack format](adr/0009-pack-format.md) |

## 3. UI, design system, z-order & animation

| Document | Scope |
|---|---|
| [`design.md`](design.md) | Design principles, `Tokens` theme system, colour/type/metrics, plus sub-specs in [`design/chrome-and-overlays.md`](design/chrome-and-overlays.md) and [`design/surfaces-and-motion.md`](design/surfaces-and-motion.md) |
| [`ui-layers.md`](ui-layers.md) | Semantic `z_order::Tier` stacking model and `cargo xtask z-order` invariants |
| [`animation-performance.md`](animation-performance.md) | Generated resting/part-atlas Lucide icon architecture, `egui` reactive motion scheduling, and the `mareader-choreo` engine's cost model |
| [`guides/full-width-scroll.md`](guides/full-width-scroll.md) | One full-width scroll container per page with the centred column inside it: anatomy, the fixed-header shape, and the `advance_cursor_after_rect` trap |

## 4. Reading formats, layout & navigation

| Document | Scope |
|---|---|
| [`pdf.md`](pdf.md) | Malformed/truncated/encrypted PDF handling, text extraction, and paragraph joining |
| [`epub.md`](epub.md) | EPUB pipeline, typography, view modes, hostile-book bounds, and [`epub/text-and-overlays.md`](epub/text-and-overlays.md) |
| [`epub-layout.md`](epub-layout.md) | Publisher CSS cascade, box model, designed chapters, pane-sized pages, and reader overrides |
| [`epub-support.md`](epub-support.md) | EPUB 3.3 conformance matrix, CSS/SVG/fonts, and [`epub/scripts-and-media.md`](epub/scripts-and-media.md) (RTL, CJK vertical, MathML, media/TTS) |
| [`search.md`](search.md) | Lazy full-text search index, hyphen/ligature folding, keyboard-only navigation, and auto-scroll |
| [`thumbnails.md`](thumbnails.md) | Thumbnail multi-page picking, batch page-AI actions, AI glow, and hard-word list extraction |
| [`showcase/README.md`](showcase/README.md) | Bundled public-domain sample PDF/EPUB books used in screenshots and manual checks |

## 5. Library, sync, study tools & AI

| Document | Scope |
|---|---|
| [`pack.md`](library/pack.md) | The `.mrbk` pack: zip layout, `mareader.json`, version policy, and what import reuses from the drop flow |
| [`library.md`](library.md) | `crates/library` SQLite model & overview, linked to [`library/ingestion-and-covers.md`](library/ingestion-and-covers.md), [`library/shelves-and-search.md`](library/shelves-and-search.md), [`library/home-and-grid.md`](library/home-and-grid.md), and [`library/ai-organizer.md`](library/ai-organizer.md) |
| [`sync.md`](sync.md) | Hybrid logical clocks, deterministic content IDs, SQLite tombstones, and multi-device merge design |
| [`study.md`](study.md) | Marks, highlighters, offline/AI dictionary, CEFR vocabulary, linked to [`study/marks-and-notes.md`](study/marks-and-notes.md), [`study/dictionary-and-vocab.md`](study/dictionary-and-vocab.md), and [`study/reader-and-space.md`](study/reader-and-space.md) |
| [`study-mode.md`](study-mode.md) | Proactive/reactive vocabulary rules & session engine, linked to [`study/reader-and-space.md`](study/reader-and-space.md) |
| [`assist.md`](assist.md) | `crates/assist` provider/task seam, keys, retries, and [`assist/queue-and-workflows.md`](assist/queue-and-workflows.md) |
| [`page-ai.md`](page-ai.md) | Whole-page Summarize/Translate/Simplify, continuous mode, page-result rendering, and persistence |
| [`selection-ai.md`](selection-ai.md) | Selection/page skill menus, custom skills, background runs, and temporary answer cards |

## 6. Memory, verification, packaging & releases

| Document | Scope |
|---|---|
| [`memory.md`](memory.md) | Active RSS/cache budgets, teardown rules, and measured milestone baselines (`examples/memory.rs`) |
| [`verification.md`](verification.md) | `local`/`cache`/`ci` modes, quick/full profiles, cache budget & CI timing, linked to [`verification/remote-and-tts-parity.md`](verification/remote-and-tts-parity.md) and [`verification/sandbox-cache.md`](verification/sandbox-cache.md) |
| [`packaging.md`](packaging.md) | `cargo-packager` installers, OS file associations, single-instance handoff, and macOS `FMBridge` |
| [`release-notes.md`](release-notes.md) | `docs/releases/v<version>.md` `## Summary` markers and in-app updater behavior (`releases/v0.0.1..v0.0.8.md`) |
