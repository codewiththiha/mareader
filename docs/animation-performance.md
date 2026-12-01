# Animation performance

> **Index:** [`AGENTS.md`](../AGENTS.md) · [`Docs map`](README.md) · **Related:** [`design.md`](design.md) · [`design/icon-audit-and-benchmarks.md`](design/icon-audit-and-benchmarks.md) · [`memory.md`](memory.md) · [`adr/0004-lucide-icons.md`](adr/0004-lucide-icons.md)

> **Status:** generated resting and part-atlas implementation; release measurement pending · **Last updated:** 2026-11-07

This document answers two separate questions:

1. Does Mareader's current animated-icon provider use a lot of CPU?
2. How should icon and ordinary UI animation be implemented efficiently in a
   native egui application?

The answer comes from the current Mareader implementation and egui 0.36.2.
It is an architectural assessment, not a measured CPU result. A number such
as “10% CPU” or “massive”
would require the release-build measurements specified below.

## Short answer

Mareader's previous animated-icon path did **avoidable CPU work**, but the
source alone does not prove it used “a lot” of CPU on a particular machine.

Before the generated-atlas replacement, each uncached icon sample:

1. evaluates the pack's timeline;
2. builds a new SVG string;
3. parses it into a new `usvg::Tree`;
4. CPU-rasterises it through resvg/tiny-skia;
5. constructs an RGBA `ColorImage`; and
6. uploads a GPU texture.

A normal 15–18 point icon uses a small canvas, usually 26–62 device pixels at
1–2× scale. A run lasts 0.42–0.84 seconds and targets 25–51 stable 60 Hz
samples. The first run for one pack and device size may therefore do 25–51
parse/raster/upload operations; a warmed run reuses those textures. Several
cold live icons multiply the raster work, although their repaint requests
coalesce into the same egui passes.

Cold SVG production was much heavier than interpolating a number and painting
a few egui shapes. The generated part atlas removes parsing from runtime,
performs bounded cold raster work on one native worker, uploads one texture and
then paints source-ordered mesh cells. Whether the change is noticeable on a
particular machine still requires a release profile.

## Implementation status

The runtime-SVG replacement is implemented across
`crates/animated-icons` and `crates/ui-egui/src/icons/anim.rs`:

- the 104 source SVG/timeline declarations are build-script input only;
- generated typed paths, ordered layers and animated-part ancestry are the
  runtime representation;
- time is quantised to stable 60 Hz samples and repaints target the exact next
  sample or landing deadline;
- tight, deduplicated layer-state variants are packed into one neutral-white
  texture per pack and device-pixel side;
- the UI emits those cells as source-ordered quads in one egui mesh, tinting at
  draw time;
- each authored top-level part is one atomic generated layer, so nested opacity
  is baked exactly without a whole-frame representation;
- every pack and DPI bucket must fit its generated part atlas below 8 MiB;
- native cold generation uses one bounded worker; wasm/threadless generation is
  synchronous; and
- the context-local byte-accounted LRU remains capped at 8 MiB and 512 entries,
  with the generated resting glyph visible while an atlas is pending or unavailable.

The generated renderer and ordered compositor have exhaustive source-parity
coverage at the UI's DPI buckets. Release CPU, RSS, upload and driver
measurements are still required before claiming a performance magnitude.

> **Representation audit & benchmarks:** Detailed evaluation of SVG/tessellation/atlas
> options, `egui` internals, and acceptance tests lives in
> [`design/icon-audit-and-benchmarks.md`](design/icon-audit-and-benchmarks.md).

## Recommended icon architecture

Keep the current public provider, trigger policy, stable layout, generated
resting fallback and finite run semantics. Change only how an active frame is
supplied.

### Phase 0: measure the current path

Add an opt-in native diagnostic, disabled in normal builds, that records:

- total app CPU frame time from `eframe::Frame::info().cpu_usage`;
- time in timeline evaluation, SVG construction, usvg parse, resvg raster and
  texture update separately;
- active icon count and raster/upload count per pass;
- `Context::repaint_causes()` when the app does not settle;
- cache hits, misses, bytes and evictions after a cache exists.

Measure a release build in CI/native jobs and on at least one hardware-GPU
machine. Workloads:

1. idle for ten seconds;
2. one click-owned run;
3. a title-bar hover sweep with the maximum expected overlap;
4. View-menu footer and Zoom runs;
5. Animations off;
6. software rendering or a low-end adapter where available.

Record median, p95 and maximum CPU frame time, process CPU, frames produced,
SVG rasters, uploads and cache bytes. Do not call an optimization successful
from FPS alone: a 60 Hz app can still waste most of a core.

### Phase 1: quantised, context-local frame cache

Use a fixed frame index rather than arbitrary floating time:

```text
FrameKey = (pack id, device-pixel side bucket, frame index)
```

At 60 samples per second, the current timelines need about 25–51 frames. The
index's timestamp is the timestamp passed to `frame_svg`, so cache identity and
rendered content cannot disagree. Frames stay neutral white and are tinted when
painted, so theme, hover and disabled colours do not multiply cache entries.

On a miss, the first implementation uses the existing synchronous raster path.
On a hit, it only selects a cached `TextureHandle`. Replaying a warmed icon then
performs no SVG parse, CPU raster or texture upload.

The cache must:

- be owned by the UI/egui context, never global across renderers;
- have an explicit byte cap and entry cap;
- account for RGBA bytes and texture lifetime;
- evict least-recently-drawn entries first;
- never evict an entry used in the current or previous pass;
- remove a whole obsolete size bucket after DPI/zoom changes settle;
- expose deterministic hit/miss/eviction counters for tests; and
- be explicitly cleared with the UI owner or context.

This is the smallest low-risk change and preserves pixel output. Its limit is
that the first run at a new size still pays every miss on the UI thread.

### Phase 2: one lazy whole-frame atlas per pack and size

Once quantisation is stable, pack the frames of one `(pack, side)` into one
texture and draw the selected frame by UV rectangle. Even the longest current
run fits in a small grid: 51 cells fit in an 8×7 atlas. At a common 62-pixel
cell that is about 496×434 pixels, under 1 MiB RGBA.

Build the atlas away from the UI pass:

1. enqueue only the pack and size that is actually requested;
2. rasterise frames on a bounded worker;
3. publish results with pack, size and cache generation;
4. wake egui when pixels are ready;
5. upload with a per-pass count/byte budget; and
6. reject a stale result after eviction, DPI change or cache teardown.

The first run can use the current per-frame path for missing cells while the
worker warms the atlas, so interaction never waits. Later runs change
only UVs. Frequently visible title-bar packs may be warmed during an already
scheduled idle pass, but all 104 packs must not be generated eagerly.

A single atlas handle also avoids a large number of tiny texture objects. The
cache's byte admission is checked before building; if an unusually large
192-pixel atlas cannot fit, the provider keeps the generated resting glyph or uses the
bounded current-frame path instead of evicting visible atlases back and forth.

This remains the lowest-risk next slice and the visual/performance control for
the representation spike. It should not become an eager all-pack asset: the
representation audit shows why whole frames waste memory for the 198 parts
whose coverage does not change.

### Phase 3: generated part scenes and atlas-mesh composition

Once the worker and atlas lifecycle are proven, replace runtime SVG templates
with the generated typed geometry and part-atlas compositor described above.
Reuse one tile for each stable-coverage part; give only the 32 path/stroke parts
quantised variants. Paint ordered mesh runs grouped by atlas page, applying
current transforms, opacity and tint to each quad.

Treat each authored top-level part as an atomic generated scene. That keeps
nested transforms and opacity isolation inside its cropped tile, so rotation,
skew and overlap do not require full-frame cells. Try retained vector meshes
only if measured texture savings justify a custom round-cap/round-join stroker
and scale-aware antialiasing cache.

### Why not a custom GPU renderer first

A wgpu atlas shader could use alpha-only textures and part transforms, but it
adds backend integration, device-loss handling, multiple viewport ownership,
software-renderer behavior and more test surface. Standard egui images and UVs
already remove parse/raster/upload work from warmed runs. Use a custom pass only
if measurements show texture memory or egui image submission is then the
bottleneck.

## Efficient ordinary UI animation

Mareader's ordinary motion is already mostly on egui's efficient path. The
numeric interpolator is unlikely to be the bottleneck; the risk is uncached
work elsewhere in each full UI pass or a repaint request that never settles.
Optimize those call sites only after repaint-cause and scoped timing evidence.

### Keep layout stable

Allocate the final control rectangle once. Animate paint inside it (opacity,
position, scale, colour, underline width), not the surrounding layout unless the
layout change itself carries meaning. This prevents clipping, text movement and
extra reflow. The icon provider's padded fixed box and the formula-bar target
height are examples of explicit geometry.

### Use egui interpolation and painter primitives

Prefer `animate_bool_with_time`, `animate_value_with_time`, easing, `lerp`, and
`Painter` shapes for fades, lifts, tracks, knobs, glows and simple morphs. They
are native egui, carry reduced-motion behavior through `motion::secs`, and
avoid texture work.

### Schedule what can visibly change

- Smooth movement: `request_repaint()` while it is actually moving, allowing
  eframe/vsync to pace it.
- Deliberately capped motion: `request_repaint_after` at the chosen rate.
- Quantised image frames: request the exact next frame deadline.
- Timers and grace periods: request only the remaining deadline.
- Worker work: no polling loop; the worker calls `request_repaint()` when a
  result enters the channel.

A call from one subsystem repaints the whole egui viewport, so independent
requests coalesce. Increasing each subsystem's requested rate does not create
independent partial frames; it only shortens the global deadline.

### Cull and stop

An animation schedules nothing when its widget is not built or its rectangle is
not visible. Continuous indicators run only while their underlying operation is
active. Minimized, unfocused, occluded and software-rendered cases should
suppress nonessential looping motion or use a lower-power rate where the host
exposes that state. Finite runs remain based on elapsed time, not frame count,
so returning to a window cannot leave a control halfway through its motion. The
system reduced-motion setting and Mareader's Animations switch still land
directly on the end state.

### Cache every expensive dependency

During an active animation, assume the surrounding view may run at display
rate. Therefore:

- virtualise long rows with `ScrollArea::show_rows`;
- key and cache document layout, raster pages, syntax highlighting and galleys;
- send viewport commands only when the value changes;
- avoid file I/O, parsing, image decode and document scans in a view function;
- reuse texture handles when pixels change;
- use atlases for many small images;
- cap expensive misses and uploads per pass; and
- keep stale-but-valid output visible until its replacement arrives.

### Match quality to the visual

A progress waveform is readable at 30 Hz. A caret blink needs only its next
transition deadline. A short positional transition benefits from display-rate
updates. Icon frames may remain at 60 samples per second, but 30 samples should
be evaluated in visual CI as a low-power mode rather than assumed equivalent.

## Decision and implementation

Mareader remains a reactive native egui application. Ordinary UI motion keeps
egui interpolation and painter geometry. Animated icons retain the same
interaction, timing, layout, headroom, tint and generated-resting fallback
contract, while the active path uses generated geometry plus ordered part-atlas
mesh composition.

The ownership boundary is deliberate:

- `mareader-animated-icons` is a toolkit-free L0 crate. Its build script alone
  reads the 104 declarative SVG/timeline packs and emits typed geometry, nested
  scene groups, source-ordered layers and timelines into `OUT_DIR`.
- Layer variants bake the quantised transform, path coverage, width and opacity
  state before tight alpha cropping. Equal states of a layer reuse one atlas
  cell. The deterministic packer admits no texture above 8 MiB.
- `mareader-ui-egui` owns semantic `Icon` → pack-id mapping, trigger policy, lazy
  worker publication, the byte-accounted LRUs and egui mesh construction.
  `raster_resting` evaluates only time zero and supplies one cropped texture per
  requested stock pack and physical side under a separate 4 MiB bound.
  Animation cells are appended in source paint order and share one texture and
  one mesh.
- Each authored top-level part is an atomic generated scene. Nested opacity,
  transforms, path coverage and width changes are baked together in that part's
  cropped variants; no whole-frame atlas representation exists.
- Tests compare every quantised frame of all 104 packs with the original SVG
  renderer at 1×, 1.25×, 2× and the 192 px ceiling, then reconstruct every
  atlas frame from its ordered cells and compare it with the direct generated
  frame. Every one-frame resting crop is likewise reconstructed on its 24-unit
  canvas and compared with the canonical first SVG sample.

Release measurement is still required before claiming a CPU or memory
magnitude. The implementation avoids trading runtime parsing for eager or
unbounded storage and leaves retained-vector or custom-shader work contingent
on measured need.
