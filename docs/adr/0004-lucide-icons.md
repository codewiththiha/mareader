# ADR 0004: generated Lucide geometry behind the icon facade

> **Index:** [`AGENTS.md`](../../AGENTS.md) · [`Docs map`](../README.md) · **Related:** [`../design.md`](../design.md) · [`../animation-performance.md`](../animation-performance.md)

- **Status:** accepted, 2026-10-13; amended, 2026-11-07
- **Context:** Mareader needs a consistent ISC/MIT-compatible icon set, semantic
  names in UI code, exact continuity between idle and animated states, and zero
  runtime XML/SVG parsing or idle atlas overhead.
- **Rejected alternative:** Runtime wrapper crates such as `egui-lucide` or
  per-frame runtime `usvg` parsing duplicate outline data, parse XML at runtime,
  or drift visually from animated glyphs.
- **Decision:**
  - UI code names icons by semantic role (`ui_egui::icons::Icon`); only
    `ui_egui::icons::pack` maps roles to generated glyph ids.
  - `mareader-animated-icons` owns build-compiled Lucide 1.34.0 geometry
    (`build.rs` → typed paths and timelines; declarative SVG is build/test input
    only).
  - Idle icons call `raster_resting` into a context-local `4 MiB` / `512`-entry
    cropped white texture cache tinted at draw time; active animations lazily
    build bounded `8 MiB` part atlases.
  - Provider logos, voice-engine marks, and the custom `"AI"` mark remain the
    sole static-SVG exceptions.
- **Consequences:**
  - Resting and animated icons share one geometry source with zero runtime XML
    parsing; Lucide's `ISC` attribution remains in `ATTRIBUTION.toml` because
    its outlines are compiled into the binary.
