# Animation performance

> **Index:** [`AGENTS.md`](../AGENTS.md) · [`Docs map`](README.md) · **Related:** [`design.md`](design.md) · [`design/surfaces-and-motion.md`](design/surfaces-and-motion.md) · [`memory.md`](memory.md) · [`adr/0004-lucide-icons.md`](adr/0004-lucide-icons.md)

Active architecture and frame-scheduling rules for stock animated icons
(`crates/animated-icons`, `crates/ui-egui/src/icons/`) and immediate-mode UI
transitions (`crates/ui-egui/src/shared/motion.rs`).

## Stock icon architecture (`crates/animated-icons` + `ui_egui::icons`)

1. **Build-compiled Lucide geometry, zero runtime SVG parsing:**
   `crates/animated-icons/build.rs` compiles 104 Lucide-derived icon packs and
   keyframe/spring motion specs into typed Bézier paths, nested scenes, and
   source-ordered layers (`src/source.rs`). Neither `usvg` nor `egui-lucide` is
   used for stock glyphs at runtime.
2. **Independent resting cache (`4 MiB` / `512` textures):**
   Idle, disabled, pending, failed, and completed states call `raster_resting`,
   evaluating only the canonical first sample into a tightly cropped
   neutral-white RGBA quad tinted at draw time. Idle icons never allocate a
   full timeline atlas.
3. **Bounded part-atlas cache (`8 MiB`, max `192 px` side):**
   Active animations (`icons/anim.rs::advance`) lazily build a deduplicated,
   cropped RGBA part atlas with `tiny-skia` on a worker thread (keeping the
   resting glyph visible until ready) and draw each frame's parts in one `egui`
   mesh + texture pass. Group opacity and round-cap/join stroke semantics are
   preserved before tinting.
4. **Static-SVG exceptions:**
   Provider logos, voice-engine marks, and the custom `"AI"` mark remain static
   SVGs served through stable `bytes://` URIs cached by `egui`.

## Ordinary UI animation (`crates/ui-egui/src/shared/motion.rs`)

- **Reactive sleeping by default:** `eframe` renders `0` frames while idle.
  `Context::request_repaint_after` schedules exact frame deadlines (`GIF`/ atlas
  steps, read-aloud meters at `20–30 Hz`, film-grain steps); use
  `Context::repaint_causes()` to diagnose any surface that fails to settle.
- **Numeric interpolation over stable layout:** Prefer `animate_bool_with_time`,
  `animate_value_with_time`, and `motion::slide` over stable rectangles and
  cheap painter geometry rather than rebuilding heavy layouts or uploading
  per-frame textures.
- **Respect the master motion switch:** Route durations through `motion::secs`
  so turning off Animations (or OS reduced-motion) snaps immediately to the
  resting state.
- **Pure curves as L0 data, `egui` only for pass state & wakes:** Curve math,
  damped springs, staggered intros, and incommensurate harmonic drift live as
  toolkit-free data in `mareader_appearance::choreo` (`cargo xtask trapped`
  keeps toolkit-free files out of `crates/ui-egui/src`); `shared::choreo` adds
  only `egui::Context` pass tracking, `motion::secs` gating, and repaint wakes
  (`30 Hz` while floating satellites are visible; `0 Hz` when settled or hidden).
- **Keyframe stages as the animation engine (`mareader_appearance::timeline`):**
  video-editor timelines — `Key`/`Track` channels over a `Frame` (offset, scale,
  rotate, alpha, blur, brightness, tint, deform) with baked `Easing` presets —
  assemble into optional intro/idle/outro `Stage`s; `Presence<T>` retains a
  closed surface's snapshot so its outro can still paint, and drops it the
  moment the outro ends. The L6 driver (`shared/stage.rs`) stores presence in
  `ctx.data`, wakes `60 Hz` only while entering or exiting, snaps instantly
  when `motion` is off, and applies each pose as one layer transform plus
  `multiply_opacity` — the recall popup is the first consumer.
- **Special-case budgets:** `crossfade.rs` uploads a single cached viewport
  snapshot during look/pane transitions; `loading_mark.rs` repaints continuously
  only while visible on screen; steady `whole = 1.0` focus rings (`focus_ring.rs`)
  request zero frames once settled, build multi-line contours and wipe metrics
  on parked background threads (`focus_ring/workers.rs`), and pace active wipe
  intros and close fade-outs at `60 Hz`.
