# Local Vello 0.5 compatibility patch

Upstream: `epaint` 0.38.1, from crates.io and
https://github.com/emilk/egui/tree/main/crates/epaint (MIT OR Apache-2.0).

Epaint 0.38.1 requests `vello_cpu 0.4`, leaving a second renderer generation
in Mareader's graph. This vendored copy changes only that requirement to
`0.5`, so egui, Hayro, and Mareader's direct renderer use the same patched
Vello CPU crate. The used RenderContext, glyph-run, Pixmap, Kurbo, and Peniko
APIs are retained by Vello 0.5; Epaint's existing `color_fonts` feature enables
`vello_cpu/text`. GitLab CI validates the egui renderer and UI tests.
