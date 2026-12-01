# Animated Icon Representation Audit and Acceptance Tests

> **Index:** [`AGENTS.md`](../../AGENTS.md) · [`Docs map`](../README.md) · **Parent:** [`docs/animation-performance.md`](../animation-performance.md) · **Related:** [`../design.md`](../design.md) · [`surfaces-and-motion.md`](surfaces-and-motion.md) · [`../memory.md`](../memory.md)

## Mareader's current paths

### Animated icons

`crates/ui-egui/src/icons/anim.rs::advance` owns one finite run per icon and widget.
It selects a quantised sample and asks the context-local cache for the pack and
device-pixel side. A hit selects that frame's ordered atlas cells and paints
all of their quads through one egui mesh and texture. A miss queues one lazy
atlas build on native targets (or builds synchronously where threads are not
available), keeps the generated resting glyph visible, and requests a repaint when the
result is published.

`crates/animated-icons/build.rs` converts the build-only declarations into typed
Bézier geometry, exact nested scenes and flat source-ordered layers. Runtime
code rasterises transformed layer states directly with tiny-skia, deduplicates
identical states, crops transparent margins, and deterministically packs the
variants. Runtime SVG parsing and string construction are absent.

The resting path is cached independently:

- generated resting glyphs use `raster_resting` over generated typed geometry and a
  context-local 4 MiB/512-texture cache keyed by pack and physical side;
- each miss evaluates only the canonical first sample and uploads one tightly
  cropped neutral-white texture, never the complete animation atlas;
- Mareader's custom static SVGs use stable `bytes://` URIs; and
- `egui-lucide` is no longer a dependency.

The repeated work is confined to active pack frames.

### Ordinary UI animation

`crates/ui-egui/src/shared/motion.rs` turns the application's master motion setting into
`Style::animation_time` and `motion::secs`. Most fades, slides, lifts and morphs
use `Context::animate_bool_with_time` or `animate_value_with_time`, then paint
interpolated egui geometry.

In egui 0.36.2 these helpers keep only small numeric state in
`AnimationManager` and request another repaint while the result has not landed.
They do not parse SVGs or upload textures. They still cause the immediate-mode
UI to lay out and paint another pass, so expensive work elsewhere in the pass
must be cached.

Special cases have their own costs:

- `crossfade.rs` captures and uploads one viewport image, then fades that cached
  image;
- `loading_mark.rs` repaints continuously while visible;
- read-aloud meters and progress request bounded 20–30 Hz updates where that is
  enough;
- film grain schedules only the next grain step and uses the page's GPU pass.

## What egui itself provides

The relevant behavior was checked against tag `0.36.2`, the exact version in
Mareader's `Cargo.lock`.

### Reactive scheduling

`Context::request_repaint()` asks for one immediate follow-up pass. Multiple
calls coalesce. `request_repaint_after` keeps only the earliest deadline and can
be pre-empted by input or another earlier request. An idle reactive eframe app
sleeps.

This means a visible animation necessarily updates the whole immediate-mode
UI, but it does not require a permanent loop. CPU efficiency comes from making
each pass cheap and asking for passes only while a visible value can change.

`Context::repaint_causes()` records caller locations and is the first diagnostic
for an application that will not settle. `eframe::Frame::info().cpu_usage`
reports the previous frame's CPU time, including app logic, egui layout,
tessellation and rendering but excluding the vsync wait.

### Native numeric animation

`animate_bool*` and `animate_value_with_time` are the preferred path for
opacity, translation, scale, colour mixing, panel height and other numeric UI
motion. The value is frame-rate independent and the helper requests another
pass only while it is between endpoints.

The official toggle example allocates one stable rectangle, interpolates one
number, and paints its track and knob. This is the shape ordinary Mareader UI
motion should keep: stable layout plus cheap painter changes.

### Image and SVG caching

The 0.36.2 SVG loader caches `ColorImage`s by stable URI and size hint. The
default texture loader caches the corresponding `TextureHandle`s. If one URI is
seen at several sizes, variants not used in the current or previous pass are
removed.

This is excellent for static SVGs. Giving every animation frame a unique SVG
URI would not solve Mareader's problem: each frame is different, so it would
still be parsed and rasterised once, and an unbounded URI stream would become a
cache problem.

### Animated images

The built-in GIF/WebP widget decodes frames, stores their durations, selects an
already-loaded frame, and schedules the exact deadline at which the next frame
is due. It does not request a fixed high-frequency loop between two identical
frames. That is the right scheduling model for quantised icon frames too.

### FrameCache

`egui::cache::FrameCache` retains the result of an expensive computation while
it is requested in consecutive frames and evicts it after it goes unused. It is
useful for frame-local calculations such as syntax highlighting. A texture
cache with an explicit byte budget and lifecycle is a better fit for icon
frames because animations should survive gaps between runs and because
Mareader's resource rules require a hard bound.

## Representation audit: beyond runtime SVG

The current frame cache makes replay cheap, but its source representation is
still an SVG template with holes. A cold sample constructs XML, asks usvg to
parse it, asks resvg/tiny-skia to rasterise the whole icon, copies straight RGBA
pixels and uploads a texture. The useful replacement boundary is therefore the
whole cold-production path, not just the XML parser.

The comparisons below are architectural expectations, not release-profile
results. They narrow the prototype to measure; they do not establish the size
of the current cost.

### What the pack actually requires

A source audit of all declarations in `animated-icons/src/source.rs` found:

- 104 packs, 269 independently animated parts and 336 path elements;
- 56 packs whose parts only transform, fade or stay still;
- 5 packs that use both path length and path offset;
- 34 packs that change stroke width;
- 198 of 269 parts whose pixel coverage does not otherwise change, leaving 71
  parts that need path/stroke variants; and
- 3,240 whole-icon samples if every pack is expanded at 60 Hz, with 26–41
  samples per pack.

The path source is compact: the 336 `d` attributes contain 1,385 commands and
4,353 numeric operands. Geometry remains build-only typed data rather than a
runtime vector asset bundle. Stroke fidelity and dynamic tessellation remain
the harder questions for a pure-vector alternative.

All current strokes inherit round caps and round joins from the SVG root.
Independent parts may translate, rotate, scale non-uniformly, flip, skew and
fade. The largest authored scale key is 2×. Opacity belongs to the whole part,
so overlapping shapes inside one part must be composited before that opacity is
applied. These details prevent a single transformed whole-icon image or a
naive list of translucent painter shapes from matching every frame.

### Candidate comparison

| Representation | Expected warmed CPU | Memory and uploads | Semantic and visual coverage | DPI and renderer fit | Assessment |
|---|---|---|---|---|---|
| Generated epaint paths | Timeline evaluation plus curve flattening and tessellation each pass | Very little persistent memory; ordinary mesh upload with the rest of egui | Transforms and tint are natural. Reveal, offset, stroke width, round joins/caps and part-level compositing need new code | Resolution independent and standard egui | Best pure-vector experiment, not a drop-in replacement |
| Retained epaint meshes | Very low for transform/opacity-only parts; dynamic topology needs variants | Bounded geometry, no icon textures | Good for 198 stable-coverage parts. The other 71 need retessellation or quantised meshes | Standard egui, but antialias feathering is scale-sensitive | Good second prototype if texture memory becomes the limiting cost |
| Raster part atlas drawn as egui meshes | A few affine transforms, UVs and colours per visible part | One or a few bounded RGBA pages per active size; no warmed-frame upload | Preserves group opacity and round-stroke semantics; hard properties use variants for only 71 parts | Size-bucketed, but uses ordinary egui textures and meshes | **Best practical target** |
| Whole-frame sprite atlas | Lowest: select one UV rectangle | Highest raster memory; one upload while an atlas is prepared | Every authored effect is baked exactly | Size-bucketed and standard egui | Lowest-risk control and per-pack fallback |
| Icon or frame font | Low after glyph rasterisation | Competes with egui text in its shared RGBA font atlas | One glyph cannot transform parts independently; full frames require 3,240 glyphs per size | Font rasterisation handles DPI, but arbitrary part rotation/skew is absent | Reject for animated packs |
| SDF/MSDF plus custom shader | Very low draw cost after preparation | Compact scalable fields and quads | Tint, opacity, transforms and some width changes are natural; path progress needs another parameter field or variants | Excellent scale range, but requires an egui-wgpu callback/pipeline and fallback work | Later specialist option, not the first replacement |

A full-frame set for all packs at only one 62-pixel device size is about
47.5 MiB of raw RGBA; at the 192-pixel cap it is about 455.6 MiB. Compression
helps distribution, not resident GPU texture bytes. This confirms that any
sprite design must remain lazy and byte-capped rather than becoming one eager
application atlas.

### Why plain epaint paths are not yet parity-safe

`PathShape`, cubic and quadratic Bézier shapes make generated vector data
possible without SVG. Epaint can also retain an untextured coloured `Mesh`, and
mesh vertices can be transformed or recoloured before submission. This avoids
XML, CPU image rasterisation and icon texture uploads.

Epaint 0.36.2 nevertheless differs from the pack contract in important ways:

- `PathShape` fill supports convex polygons only;
- its ordinary open stroke has no selectable round cap (the tessellator says a
  circular end would be future work);
- joins are mitered or cut at sharp corners, not SVG round joins;
- adding separate circles to imitate round caps/joins over-blends translucent
  parts instead of applying opacity to their composited result;
- path length and offset require flattening each Bézier, retaining cumulative
  arc lengths and cutting one or more visible intervals; and
- transforming a retained antialiased mesh also scales its one-pixel feather,
  so a reusable mesh needs a size/scale bucket or retessellation.

A generated stroker, or a library such as lyon, can close the cap/join and
triangulation gaps. That is real renderer work and needs all-frame visual tests;
it should not be hidden inside a claim that `PathShape` is an equivalent SVG
replacement.

### Why a font is the wrong cache

A conventional icon font works well for static icons. It does not expose the
parts of a glyph to egui, and egui text does not apply an arbitrary affine
transform to each outline. Encoding every quantised whole frame as a glyph
would instead add 3,240 glyphs for one sampling rate before size and DPI
variants.

Egui's font texture is a context-shared RGBA atlas. It is recreated after its
fill passes the atlas threshold and is not governed by Mareader's 8 MiB icon
budget. Animated frame glyphs would therefore move icon memory into the text
cache, increase atlas pressure and still fail to exploit the 198 parts whose
coverage is stable.

### Recommended representation: generated parts in a raster atlas mesh

The practical design is a hybrid: typed generated vector data is the source,
tiny-skia produces neutral-white **part** coverage off the UI thread, and a
normal egui `Mesh` composites atlas tiles at paint time.

1. Extend the pack generator to emit typed paths, rectangles, circles, lines,
   paint flags, part/static-layer membership and source paint order. SVG remains
   build and parity-test input; no XML enters the runtime library.
2. For the 233 stable-coverage parts, rasterise one cropped tile per device-size
   bucket. Preserve a transparent gutter for linear sampling. Parts that can
   grow are prepared at a resolution sufficient for their audited maximum
   scale, or get a coarse scale bucket.
3. For the 71 path/stroke-changing parts, rasterise deduplicated quantised
   variants. Tiny-skia already represents immutable Bézier paths and supports
   round caps, round joins and stroke dashes, so this can preserve the current
   reveal/offset/width semantics without parsing an SVG document.
4. Pack ready tiles into one or a few context-local pages. Publish worker pixels
   to the UI, admit them under the existing byte budget, then use
   `TextureHandle::set_partial` with a per-pass upload budget.
5. Build textured mesh runs in source paint order, splitting a run whenever its
   atlas page changes. Each part contributes four vertices; apply the same
   pivoted affine order as `moves`, put its opacity and current tint in the
   vertex colour, and select its tile with UVs.
6. Keep an authored top-level part atomic when nested opacity or overlap cannot
   be split safely. Its transformed states remain cropped part cells, not
   whole-frame cells.

For the 56 packs without path/stroke changes, this replaces 1,779 possible
whole-frame cells with 146 reusable part cells, plus any static layer. Across
the 48 harder packs, only 71 parts need frame variants; the other 52 parts stay
reusable. Cropped packing matters more than raw cell counts, and all pages must
still be lazy: an upper bound that gives every hard part one full-size tile for
every frame is 2,192 variant cells before trimming.

The compositor retains the strongest properties of both approaches:
software-rasterised round-stroke coverage and group opacity, ordinary backend-neutral
egui submission, independent-part animation, paint-time tinting and almost no
warmed hot-path work. Its trade-off is raster size bucketing. Rotation, skew
and downsampling can also differ slightly from vector rasterisation, so
oversampling and visual thresholds must be measured rather than assumed.

### Proof-of-concept plan

Build the experiment behind the existing provider, not as a second public icon
API:

1. Emit typed geometry for a representative set: `cpu` (13 parts),
   `folder-open` (skew), `circle-alert` (2× scale), `book-open-text` (four path
   parts), `baseline` (path and stroke width), and `palette` (filled dots and
   part compositing).
2. Produce three comparable paths: current full-frame SVG, whole-frame atlas,
   and part-atlas mesh. Add a direct epaint mesh version of one simple stroke
   pack to measure the best non-raster alternative rather than estimating it.
3. Compare every quantised sample at 1×, 1.25×, 2× and the 192-pixel cap. Record
   differing-pixel count, maximum channel error and a saved diff image; inspect
   round corners, group opacity, reveal endpoints and rotated/upscaled parts.
4. In a release native run, record UI-thread frame time, worker preparation
   time, raster count, texture-upload calls/bytes, mesh vertices and resident
   cache bytes. Test one active icon, the maximum expected overlap and replay.
5. Expand the generator and visual test to all 104 packs only after the six-pack
   spike meets its quality and memory thresholds.

Success means a warmed transform-only run performs no SVG construction, XML
parse, full-icon raster or texture upload; one or a few ordered atlas-page mesh
runs carry the visible parts; cache ownership and bytes remain context-local
and bounded; and any unsupported or unadmitted case still paints the generated
resting glyph.

## Acceptance tests for an optimized provider

Behavior and layout:

- one provider still owns generated resting glyphs and animated frames;
- no-run, unmapped, disabled and reduced-motion states draw the generated
  resting glyph;
- one initiating event produces one finite run;
- a mid-run event queues at most one replay;
- the final frame is the generated resting image;
- fixed glyph geometry does not clip or shift layout;
- closing a popup stops that widget from scheduling frames.

Cache and work:

- the first quantised frame has one miss and its replay is a hit;
- two widgets asking for the same pack, side and frame share cached pixels;
- a warmed full run performs zero SVG parses, rasters and uploads;
- a warmed part-atlas run performs no SVG construction or full-icon raster and
  emits only ordered mesh runs for its atlas pages;
- cache bytes never exceed the configured admission bound;
- current/previous-pass entries are not evicted into repaint thrash;
- DPI change makes the correct size without retaining unbounded old sizes;
- worker results after cache generation/owner teardown are dropped;
- an idle settled window has no icon-animation repaint cause.

Visual parity:

- compare current and cached frames at start, end, extrema and segment
  boundaries for every pack;
- before removing SVG for a pack, compare every quantised part-atlas sample with
  the current full-frame renderer;
- inspect 1×, 1.25× and 2× output plus the 192-pixel cap;
- keep the existing nearest-announcement, footer-slot and unclipped-frame
  regressions; and
- use remote native screenshots, not the browser preview, for final evidence.

Performance evidence:

- publish current versus optimized release measurements for all Phase 0
  workloads;
- report UI-thread frame time and raster/upload counts, not only FPS;
- report cache peak bytes and evictions;
- identify renderer, scale, operating system and CPU; and
- record known limits in `docs/memory.md` when a cache budget is introduced.

## Approaches to avoid

- Do not move the same parse/raster/upload loop to a different icon API and call
  it caching.
- Do not create a unique egui image URI for every arbitrary timestamp.
- Do not build all packs, sizes and DPI variants eagerly.
- Do not use an unbounded global texture map.
- Do not let background prefetch occupy every worker or outrank visible work.
- Do not continuously request repaints for an idle timer or completed run.
- Do not replace cheap numeric UI motion with video, GIF or SVG frames.
- Do not assume a single GPU transform can express stroke drawing and
  independent-part animation.
- Do not add a second static icon provider; the generated resting renderer
  remains the one stock resting path.

## Primary references

- [egui 0.36.2 `Context`](https://docs.rs/egui/0.36.2/egui/struct.Context.html)
  for repaint coalescing, deadlines and repaint causes.
- [egui cache module](https://docs.rs/egui/0.36.2/egui/cache/index.html) for
  immediate-mode computation caching and generation eviction.
- [epaint 0.36.2 `PathShape`](https://docs.rs/epaint/0.36.2/epaint/struct.PathShape.html)
  and [`Mesh`](https://docs.rs/epaint/0.36.2/epaint/struct.Mesh.html) for the
  native vector/triangle capabilities and convex-fill limit.
- [tiny-skia 0.11.4 `Stroke`](https://docs.rs/tiny-skia/0.11.4/tiny_skia/struct.Stroke.html)
  for direct round-cap, round-join and dash rasterisation without an SVG tree.
