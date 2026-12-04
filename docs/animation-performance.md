# Animation performance

> **Index:** [`AGENTS.md`](../AGENTS.md) · [`Docs map`](README.md) · **Related:** [`design.md`](design.md) · [`design/surfaces-and-motion.md`](design/surfaces-and-motion.md) · [`memory.md`](memory.md) · [`adr/0004-lucide-icons.md`](adr/0004-lucide-icons.md)

Active architecture and frame-scheduling rules for stock animated icons
(`crates/animated-icons`, `crates/ui-egui/src/icons/`), immediate-mode UI
transitions (`crates/ui-egui/src/shared/motion.rs`) and the shared motion
engine (`crates/choreo`, `crates/ui-egui/src/shared/engine.rs`).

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
- **Numeric interpolation over stable layout:** Prefer the engine's
  `follow_bool`/`follow_linear` (`BoolFollow`/`Follow`) and `motion::slide` over
  stable rectangles and cheap painter geometry rather than rebuilding heavy
  layouts or uploading per-frame textures.
- **Respect the master motion switch:** Route durations through `motion::secs`
  so turning off Animations (or OS reduced-motion) snaps immediately to the
  resting state.
- **One motion engine as L0 data, `egui` only for pass state & wakes:**
  `mareader-choreo` owns the keyframe model — `Timeline → Track → Key` sampled
  into a `Frame` with a `Mask`, nineteen channels (opacity, offset, scale,
  rotation, blur, brightness, tint, ring, sweep, deform, four corners), the
  `Ease` family, anchors and parametric shape morph, `Recipe`/`Effect` presets,
  the optional intro/idle/outro `Life`, the retargetable `Follow`, and the
  `BoolFollow` rate envelope.
  `appearance::choreo` is a facade over it; `shared::engine` binds it to
  `egui::Context` pass lifetimes, `motion::secs` gating and repaint wakes
  (`30 Hz` while floating satellites are visible; `0 Hz` when settled or
  hidden). `cargo xtask trapped` keeps toolkit-free files out of
  `crates/ui-egui/src`.
- **Special-case budgets:** `crossfade.rs` uploads a single cached viewport
  snapshot during look/pane transitions and samples its fade from a `Recipe`
  timeline; `loading_mark.rs` repaints continuously only while visible, its hops
  and breath sampled from engine tracks and `Idle::Pulse`; the AI glow (`glow.rs`)
  rides the engine's `BoolFollow` rate follower for its fade and open envelopes. Steady
  `whole = 1.0` focus rings (`focus_ring.rs`) request zero frames once settled,
  build multi-line contours and wipe metrics on parked background threads
  (`focus_ring/workers.rs`), and pace active wipe intros and close fade-outs at
  `60 Hz`.

## The motion engine's cost model (`mareader-choreo`)

- **Allocation-free evaluation:** sampling a `Life` or `Timeline` puts nothing
  on the heap. A unit test scans the evaluation modules for heap patterns
  (`vec!`, `String`, `format!`, `collect`, `Box`/`Arc`/`Rc`); a curve or channel
  that allocates per sample fails the suite.
- **The `moving` flag is the only repaint contract:** the adapter asks for
  another frame while a subject moves, schedules `30 Hz` wakes for a visible
  idle drift, and asks for nothing once settled or hidden. The engine itself
  never touches `egui::Context`.
- **Never on the UI thread:** the engine keeps no clock (callers pass `now`),
  starts no threads, does no I/O and allocates nothing on the sampling path;
  painting and wake scheduling belong to the adapter.
- **Budgets are enforced, not aspirational:** `examples/choreo_perf.rs` fails
  (exit 1) when a moving subject costs more than `5 µs` to sample, the engine
  adds more than `166 µs` over the maths it replaced, a front-end frame passes
  `16.67 ms`, the engine's share passes `1 %` of a 60 Hz frame, or 400,000
  samples grow the heap past `4 MiB`.

Measured on the CI runner (Apple M4, release, `choreo_perf`, 2026-12-04,
pipeline `3151420553`):

| Measure | Measured | Budget |
|---|---|---|
| Engine sample of a moving subject | 44 ns | 5,000 ns |
| What the engine adds over the maths it replaced | 36 ns | 166,666 ns |
| A front-end frame with a moving subject | 1,688 ns | 16,666,667 ns |
| The engine's part of a 60 Hz frame | 4 ppm | 10,000 ppm |
| Heap after 400,000 samples | 0.02 MiB | 4 MiB |
