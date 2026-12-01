# ADR 0002: EPUB via rbook + an XHTML subset + parley

> **Index:** [`AGENTS.md`](../../AGENTS.md) · [`Docs map`](../README.md) · **Related:** [`../epub.md`](../epub.md) · [`../epub-layout.md`](../epub-layout.md) · [`../architecture.md`](../architecture.md)

- **Status:** accepted, 2026-10-13
- **Context:** EPUB replaces `.txt`/`.md` and requires full typography control
  (families, size, weight, line height, paragraph margin, word/letter spacing,
  indent, justify, hyphenation, book layout, column alignment, and ink
  contrast) across every view mode while sharing the GPU appearance pipeline.
- **Alternatives rejected:**
  - **Browser engines** (webview, Servo, Blitz): heavy dependencies or alpha
    inline layout, and user typography overrides fight full browser cascades.
  - **`egui::LayoutJob` (`epaint`):** shapes with `harfrust` for UI chrome, but
    lacks word spacing, hyphenation, full bidi, and pagination control.
- **Decision:**
  - `rbook` (Apache-2.0) reads the container (OPF, spine, NCX/nav ToC, lazy
    resources); `html5ever` + our CSS engine lower XHTML into `reflow` blocks.
  - `parley` + `fontique` shape and break lines; `hypher` supplies embedded
    hyphenation points (with the typography pass drawing visible hyphens at
    soft-hyphen breaks); `vello_cpu` rasterises glyph runs directly from
    `parley`'s `peniko::FontData`.
  - Bundled OFL reading faces (`Literata`, `Inter`, `JetBrains Mono`,
    `STIX Two Math`) live in `ATTRIBUTION.toml`, supplemented by system fonts
    through `fontique`.
- **Consequences:** EPUB pages upload as RGBA coverage textures like PDF pages
  ([`0003-pages-are-textures.md`](0003-pages-are-textures.md)). Search,
  selection, and study marks use `parley` cluster geometry, and unsupported
  markup degrades gracefully to plain flow without crashing.
