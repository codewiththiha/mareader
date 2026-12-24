# Native egui UI, Resource Teardown, and Visual Review

> **Index:** [`AGENTS.md`](../../AGENTS.md) · [`Docs map`](../README.md) · **Related:** [`docs/design.md`](../design.md) · [`docs/ui-layers.md`](../ui-layers.md) · [`docs/reuse.md`](../reuse.md) · [`docs/memory.md`](../memory.md) · [`docs/animation-performance.md`](../animation-performance.md)

Binding rules for immediate-mode `egui` code, GPU/worker lifecycle, and visual
verification. Read alongside [`docs/architecture.md`](../architecture.md)
(section *How the app is built in egui*) and [`docs/design.md`](../design.md).

## egui, natively

Write immediate-mode egui code, never web-framework reactive wrappers:

- **Plain structs, single source of truth:** Durable state lives in
  `engine::Session` (and L0–L3 domain types); `MareaderApp` pairs `session` with
  window-ephemeral `UiState`. No signals, stores, observers, effects, or mirrored
  state; `egui::Memory` holds only transient widget state.
- **Views are pure functions of state:** Views read state and push
  `engine::Command` (`Session::execute`) or `ui_egui::UiCommand`
  (`MareaderApp::apply`). Buttons, menus, shortcuts, drops, and `mareader-cli`
  all dispatch the same registered engine commands.
- **Compose onto `egui` containers and `crate::shared`:** Use `Panel`, `Popup`,
  `Area`, `ScrollArea::show_rows`, `Sides`, `dnd_*`, and
  `crates/ui-egui/src/shared/` (`buttons`, `segmented`, `tab_bar`, `pickers`,
  `cascade`, `menus`, `popovers`, `forms`, `input_field`, `checkbox`, `fold`,
  `feedback`, `MultiSelect`, `scroll`, `text`; indexed in
  [`docs/reuse.md`](../reuse.md)). Every custom widget carries an AccessKit label.
- **Modals & stacking tiers:** Every modal uses `modal::Dialog` or
  `modal::ConfirmAlert` (never raw `Modal::new`, enforced by test). `Dialog` limits width by `.width(w)` and hugs the content's height, with room-capped internal scrolls. Every
  floating surface declares a semantic `z_order::Tier` enforced by
  `cargo xtask z-order` ([`docs/ui-layers.md`](../ui-layers.md)).
- **Theme via `Tokens`:** Apply `Tokens` to `Style` and `Visuals` once per
  appearance change ([`docs/design.md`](../design.md) *How the theme works*).
  Views never hardcode colours or sizes. Appearance changes apply on the next
  frame via page-pass uniforms without re-rendering pages.
- **Shared document & motion discipline:** Panes share one `Arc<Document>`, one
  tile cache, and one worker pool ([`docs/adr/0006-one-document-many-views.md`](../adr/0006-one-document-many-views.md)).
  Hover is instant; animations go through `motion::secs` so the Animations
  switch turns them off ([`docs/animation-performance.md`](../animation-performance.md)).
- **Never block the UI thread:** I/O, parsing, raster, and scans run on workers
  reporting over channels with `request_repaint`. No per-frame/per-scroll logs.

## Resource & memory rules

Full budgets and milestone measurements live in [`docs/memory.md`](../memory.md):

- **Explicit owner & teardown:** Textures, render jobs, worker threads, caches,
  file watchers, and timers must release on `Drop`. Closing a pane or document
  frees its page textures, tiles, document handle, and search index.
- **Generation-stamped channel edges:** Worker results carry `(doc_id,
  generation, zoom)`; stale results are dropped at the channel edge before GPU
  upload.
- **Guaranteed wakes & zero idle frames:** Every deferral schedules a wake
  (`request_repaint_after`, channel send, timer). An idle window renders `0`
  frames.
- **No low-res PDF placeholders & bounded caches:** PDF pages stay blank until
  full-resolution raster arrives. Every cache is bounded by bytes or entries.
  Record measured memory claims (what, how, workload, before/after, limits) in
  [`docs/memory.md`](../memory.md).

## Visual look-loop & interaction tests

- **Look at every UI change, never assume:** Render with
  `cargo run -p mareader-ui-egui --example shot -- OUT.png key=value…`
  (keys documented in [`docs/development.md`](../development.md) *The look
  loop*; in CI mode use `python3 tools/ci.py shots`). Inspect the PNG against
  [`docs/design.md`](../design.md) across light, dark, one tint, wide/narrow
  sizes, and each affected platform's chrome (`mac`, `windows`, `gnome`).
- **Test interactions with `egui_kittest`:** Exercise hover, click, and keyboard
  via AccessKit labels at 60 fps (`with_step_dt(1.0 / 60.0)`) in
  `crates/ui-egui/tests/` (`tests/main.rs`) or isolated widget tests via
  `testing::ui_harness`.
