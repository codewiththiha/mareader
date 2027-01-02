// Tinted page/fill quad; shaders prepend LINEAR and noise.wgsl.

// LINEAR marks targets that encode sRGB.

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) tint: vec4<f32>,
    @location(2) at: vec2<f32>,
    @location(3) line: f32,
    @location(4) shape: vec3<f32>,
    @location(5) round: vec4<f32>,
    @location(6) page_rect: vec4<f32>,
    @location(7) knock: vec4<f32>,
};

// `rect`: clip corners; `overlay`: in units; `shape`, `round`: the mask.
@vertex
fn vs(
    @builtin(vertex_index) i: u32,
    @location(0) rect: vec4<f32>,
    @location(1) tint: vec4<f32>,
    @location(2) overlay: vec4<f32>,
    @location(3) line: f32,
    @location(4) shape: vec3<f32>,
    @location(5) round: vec4<f32>,
    @location(6) page_rect: vec4<f32>,
    @location(7) knock: vec4<f32>,
) -> VsOut {
    let corner = vec2<f32>(f32(i & 1u), f32(i >> 1u));
    var out: VsOut;
    out.pos = vec4<f32>(mix(rect.xy, rect.zw, corner), 0.0, 1.0);
    out.uv = corner;
    out.tint = tint;
    out.at = mix(overlay.xy, overlay.zw, corner);
    out.line = line;
    out.shape = shape;
    out.round = round;
    out.page_rect = page_rect;
    out.knock = knock;
    return out;
}

@group(0) @binding(0) var page: texture_2d<f32>;
@group(0) @binding(1) var filtered: sampler;

// The backdrop picture under the page whites, when `paper.w` says so.
@group(2) @binding(0) var backdrop: texture_2d<f32>;
@group(2) @binding(1) var backdrop_sampler: sampler;
@group(2) @binding(2) var ground_tex: texture_2d<f32>;

// A `PageTone`. `mode`: op count, blend, texture, grain blend.
struct Tone {
    rows: array<vec4<f32>, 21>,
    paper: vec4<f32>,
    mode: vec4<u32>,
    stroke: vec4<f32>,
    grain: vec4<f32>,
    // x: the texture's opacity; yzw: a book's ink.
    params: vec4<f32>,
    shadow: vec4<f32>,
    outline: vec4<f32>,
    dim: vec4<f32>,
};
@group(1) @binding(0) var<uniform> tone: Tone;

// CSS filter functions, clamping after each, in sRGB terms.
fn filter_chain(c: vec3<f32>) -> vec3<f32> {
    var out = c;
    for (var i = 0u; i < min(tone.mode.x, 7u); i++) {
        let r = tone.rows[i * 3u];
        let g = tone.rows[i * 3u + 1u];
        let b = tone.rows[i * 3u + 2u];
        let m = vec3<f32>(dot(r.xyz, out) + r.w, dot(g.xyz, out) + g.w, dot(b.xyz, out) + b.w);
        out = clamp(m, vec3<f32>(0.0), vec3<f32>(1.0));
    }
    return out;
}

fn soft_light(b: f32, s: f32) -> f32 {
    if (s <= 0.5) {
        return b - (1.0 - 2.0 * s) * b * (1.0 - b);
    }
    var d = sqrt(b);
    if (b <= 0.25) {
        d = ((16.0 * b - 12.0) * b + 4.0) * b;
    }
    return b + (2.0 * s - 1.0) * (d - b);
}

// W3C blend modes: 1 multiply, 2 screen, 3 soft light; 4 recolours.
fn blend(b: vec3<f32>, s: vec3<f32>) -> vec3<f32> {
    switch tone.mode.y {
        case 1u: { return b * s; }
        case 2u: { return b + s - b * s; }
        default: {
            return vec3<f32>(soft_light(b.r, s.r), soft_light(b.g, s.g), soft_light(b.b, s.b));
        }
    }
}

// Box-filtered cover of strokes `w` wide every `pitch`; `fw` is a pixel.
fn band(x: f32, w: f32, pitch: f32, fw: f32) -> f32 {
    let d = x - floor(x / pitch) * pitch;
    let lo = d - fw * 0.5;
    let hi = d + fw * 0.5;
    var cover = 0.0;
    for (var k = -1; k <= 1; k++) {
        let s = f32(k) * pitch;
        cover += max(0.0, min(hi, s + w) - max(lo, s));
    }
    return min(cover / max(fw, 1e-4), 1.0);
}

// A dot centred in each `pitch` cell, solid to `r0`, gone at `r1`.
fn spot(p: vec2<f32>, pitch: f32, r0: f32, r1: f32, fw: f32) -> f32 {
    let r = length(p - (floor(p / pitch) + 0.5) * pitch);
    return clamp((r1 + fw * 0.5 - r) / (r1 - r0 + fw), 0.0, 1.0);
}

// feTurbulence-like octaves, 0..1, tiling every 180 units, minified to grey.
fn turbulence(p: vec2<f32>, fw: f32, seed: u32) -> f32 {
    let q = p * 0.65;
    let n = value_noise(q, 117, seed) + 0.5 * value_noise(q * 2.0, 234, seed + 7u);
    let g = clamp((n + 1.0) * 0.5, 0.0, 1.0);
    return mix(g, 0.5, clamp(fw * 0.65 - 0.5, 0.0, 1.0));
}

// The grain: noise blended into its tint, as `OverlayPattern::grain_layer`.
fn grain_layer(g: f32, n: f32) -> vec4<f32> {
    let tint = tone.grain.rgb;
    let ab = tone.grain.a;
    let ai = 0.055 * n;
    var mixed = tint * g;
    if (tone.mode.w == 2u) {
        mixed = tint + vec3<f32>(g) - tint * g;
    }
    let a = ai + ab * (1.0 - ai);
    if (a <= 0.0) {
        return vec4<f32>(0.0);
    }
    let src = (1.0 - ab) * vec3<f32>(g) + ab * mixed;
    return vec4<f32>((ai * src + ab * (1.0 - ai) * tint) / a, a);
}

// Texture modes: 1 paper1, 2 paper2, 3 lined, 4 grid, 5 dotted.
fn overlay_layer(p: vec2<f32>, fw: vec2<f32>, line: f32) -> vec4<f32> {
    let ink = tone.stroke;
    let f = max(fw.x, fw.y);
    switch tone.mode.z {
        case 1u: {
            return grain_layer(turbulence(p, f, 1u), turbulence(p, f, 2u));
        }
        case 2u: {
            let fiber_p = vec2<f32>(p.x * 1.8 + sin(p.y * 0.15) * 4.0, p.y * 0.35);
            let fn1 = value_noise(fiber_p * 0.75, 117, 3u) + 0.6 * value_noise(fiber_p * 1.5, 234, 11u);
            let fibers = clamp((fn1 + 1.0) * 0.5, 0.0, 1.0);
            let cloud = turbulence(p * 0.3, f * 0.3, 4u);
            let raw = 0.5 * fibers + 0.5 * cloud;
            let g = clamp((raw - 0.5) * 1.4 + 0.5, 0.0, 1.0);
            let n = clamp(0.6 * turbulence(p, f, 2u) + 0.4 * fibers, 0.0, 1.0);
            return grain_layer(g, n);
        }
        case 3u: {
            return vec4<f32>(ink.rgb, ink.a * band(p.y, line, 26.0, fw.y));
        }
        case 4u: {
            let h = ink.a * band(p.y, line, 26.0, fw.y);
            let v = ink.a * band(p.x, line, 26.0, fw.x);
            return vec4<f32>(ink.rgb, 1.0 - (1.0 - h) * (1.0 - v));
        }
        case 5u: {
            return vec4<f32>(ink.rgb, ink.a * spot(p, 8.0, 1.0, 1.5, f));
        }
        default: {
            return vec4<f32>(0.0);
        }
    }
}

// How far a colour's grey may move toward the middle, making room for hue.
const HUE_SHIFT: f32 = 0.1;
// Themes with less contrast than this, as dim, mute hues to match.
const FULL_HUE: f32 = 0.5;

fn least(v: vec3<f32>) -> f32 {
    return min(min(v.x, v.y), v.z);
}

// Preserve hue within the ink-to-paper greys; the paper may be a picture pixel.
fn recolour(s: vec3<f32>, paper: vec3<f32>) -> vec3<f32> {
    let luma = vec3<f32>(0.2126, 0.7152, 0.0722);
    let g = clamp(dot(s, luma), 0.0, 1.0);
    let span = abs(dot(paper - tone.params.yzw, luma));
    let off = (s - vec3<f32>(g)) * clamp(span / FULL_HUE, 0.25, 1.0);
    var base = mix(tone.params.yzw, paper, g);
    let lo = -least(off + base);
    let hi = least(vec3<f32>(1.0) - off - base);
    base += vec3<f32>(clamp(min(max(0.0, lo), hi), -HUE_SHIFT, HUE_SHIFT));
    let tiny = vec3<f32>(1e-4);
    let up = select(vec3<f32>(1.0), (vec3<f32>(1.0) - base) / max(off, tiny), off > tiny);
    let down = select(vec3<f32>(1.0), base / max(-off, tiny), off < -tiny);
    let k = clamp(min(least(up), least(down)), 0.0, 1.0);
    return clamp(base + off * k, vec3<f32>(0.0), vec3<f32>(1.0));
}

// The pane picture cover-cropped into the sheet, by its aspect.
fn cover_uv(uv: vec2<f32>, page_aspect: f32) -> vec2<f32> {
    let dim = vec2<f32>(textureDimensions(backdrop));
    let img_aspect = dim.x / max(dim.y, 1.0);
    if (img_aspect > page_aspect) {
        let k = page_aspect / img_aspect;
        return vec2<f32>(mix((1.0 - k) * 0.5, 1.0 - (1.0 - k) * 0.5, uv.x), uv.y);
    }
    let k = img_aspect / page_aspect;
    return vec2<f32>(uv.x, mix((1.0 - k) * 0.5, 1.0 - (1.0 - k) * 0.5, uv.y));
}

// Texels away at which paper shows around a glyph, for its local ground.
const KNOCK_RING: f32 = 10.0;

// The far ring, for thick strokes whose cores hide the ground.
const KNOCK_RING_FAR: f32 = 36.0;

// A tap's colour at a texel offset, for the local ground estimate.
fn knock_tap(uv: vec2<f32>, off: vec2<f32>) -> vec3<f32> {
    let p = textureSampleLevel(page, filtered, uv + off, 0.0);
    return p.rgb / max(p.a, 1e-4);
}

// How far two colours sit, worst channel: paper-likeness of a ground.
fn knock_diff(a: vec3<f32>, b: vec3<f32>) -> f32 {
    let d = abs(a - b);
    return max(max(d.x, d.y), d.z);
}

// Known paper selects the nearest ring colour in either direction.
fn knock_tap_pick(local: vec3<f32>, tap: vec3<f32>, paper: vec3<f32>, known: bool) -> vec3<f32> {
    if (!known) {
        return max(local, tap);
    }
    if (knock_diff(tap, paper) < knock_diff(local, paper)) {
        return tap;
    }
    return local;
}

// Unknown paper keeps the conservative brightest-texel fallback.
fn knock_ring(uv: vec2<f32>, step: vec2<f32>, paper: vec3<f32>, known: bool) -> vec3<f32> {
    var local = knock_tap(uv, vec2<f32>(step.x, 0.0));
    local = knock_tap_pick(local, knock_tap(uv, vec2<f32>(-step.x, 0.0)), paper, known);
    local = knock_tap_pick(local, knock_tap(uv, vec2<f32>(0.0, step.y)), paper, known);
    local = knock_tap_pick(local, knock_tap(uv, vec2<f32>(0.0, -step.y)), paper, known);
    local = knock_tap_pick(local, knock_tap(uv, vec2<f32>(step.x, step.y)), paper, known);
    local = knock_tap_pick(local, knock_tap(uv, vec2<f32>(-step.x, step.y)), paper, known);
    local = knock_tap_pick(local, knock_tap(uv, vec2<f32>(step.x, -step.y)), paper, known);
    local = knock_tap_pick(local, knock_tap(uv, vec2<f32>(-step.x, -step.y)), paper, known);
    return local;
}

// Known paper detects ground differences in both directions.
fn knock_found(local: vec3<f32>, raw: vec3<f32>, known: bool) -> bool {
    if (!known) {
        return max(max(local.x - raw.x, local.y - raw.y), local.z - raw.z) > 0.004;
    }
    return knock_diff(local, raw) > 0.004;
}

// The pixel's ground: nearby paper-like colour, else the known paper.
fn knock_bg(raw0: vec3<f32>, uv: vec2<f32>, paper: vec3<f32>, tol_in: f32) -> vec3<f32> {
    // A negative tolerance means the page's paper is not known yet.
    let known = tol_in > 0.0;
    let tol = abs(tol_in);
    let unit = 1.0 / max(vec2<f32>(textureDimensions(page)), vec2<f32>(1.0));
    let local = knock_ring(uv, unit * KNOCK_RING, paper, known);
    // No ground found: the known paper, or the pixel itself (no ink).
    var bg = select(raw0, paper, known);
    if (knock_found(local, raw0, known) && (!known || knock_diff(local, paper) <= tol)) {
        bg = local;
    } else {
        // A farther ring, when the near one finds no paper-like ground.
        let far = knock_ring(uv, unit * KNOCK_RING_FAR, paper, known);
        if (knock_found(far, raw0, known) && (!known || knock_diff(far, paper) <= tol)) {
            bg = far;
        }
    }
    return bg;
}

// Dark and light ink coverage share the existing dead zone.
fn knock_cov(centre: vec3<f32>, bg: vec3<f32>, tol: f32) -> f32 {
    let dark = clamp((bg - centre) / max(bg, vec3<f32>(1e-4)), vec3<f32>(0.0), vec3<f32>(1.0));
    let light = clamp((centre - bg) / max(vec3<f32>(1.0) - bg, vec3<f32>(1e-4)), vec3<f32>(0.0), vec3<f32>(1.0));
    let d = max(dark, light);
    var a = max(max(d.x, d.y), d.z);
    // Paper grain inside the dead zone counts as paper, not ink.
    let dead = tol * 0.35;
    return clamp((a - dead) / max(1.0 - dead, 1e-4), 0.0, 1.0);
}

// Smooth picture luminance behind a glyph, from the blurred copy.
fn ground_luma(uv: vec2<f32>) -> f32 {
    let luma = vec3<f32>(0.2126, 0.7152, 0.0722);
    let ground = textureSampleLevel(ground_tex, backdrop_sampler, uv, 0.0).rgb;
    let lit = dot(ground, luma);
    return mix(lit, dot(tone.dim.rgb, luma), clamp(tone.dim.w, 0.0, 1.0));
}

// Picture ground behind a pane, else the paper colour's own luma.
fn ground_pl(uv: vec2<f32>, aspect: f32, paper: vec3<f32>) -> f32 {
    if (textureDimensions(backdrop).x > 1u) {
        return ground_luma(cover_uv(uv, aspect));
    }
    return dot(paper, vec3<f32>(0.2126, 0.7152, 0.0722));
}

// Ink moved to a passing luminance, hue kept: scale to black/white.
fn repaint(ink: vec3<f32>, pl: f32) -> vec3<f32> {
    let luma = vec3<f32>(0.2126, 0.7152, 0.0722);
    let il = dot(ink, luma);
    // Separation from the ground, faded across the mid seam.
    let up = max(il, min(pl + 0.45, 1.0));
    let down = min(il, max(pl - 0.45, 0.0));
    let want = mix(up, down, smoothstep(0.44, 0.56, pl));
    var out = ink;
    if (want < il) {
        out = ink * (want / max(il, 1e-4));
    } else if (want > il) {
        let k = (1.0 - want) / max(1.0 - il, 1e-4);
        out = vec3<f32>(1.0) - (vec3<f32>(1.0) - ink) * k;
    }
    return clamp(out, vec3<f32>(0.0), vec3<f32>(1.0));
}

// Glyph coverage gathered in screen pixels for shadow and stroke.
fn shadow_field(
    tile_uv: vec2<f32>, pixel_uv: vec2<f32>, bg: vec3<f32>, tol: f32, ink_mode: bool,
    off: vec2<f32>, rad_px: f32, outline: bool,
) -> f32 {
    let step = max(pixel_uv, vec2<f32>(1e-6));
    let ctr = tile_uv - off * step;
    let rad = clamp(rad_px, 0.0, 16.0);
    var near = 0.0;
    var peak = 0.0;
    for (var k = 0; k < 8; k++) {
        let ang = f32(k) * 0.7853982;
        let dir = vec2<f32>(cos(ang), sin(ang));
        let tp = textureSampleLevel(page, filtered, ctr + dir * rad * step, 0.0);
        var coverage = tp.a;
        if (ink_mode) {
            let traw = tp.rgb / max(tp.a, 1e-4);
            // Alpha zero is cleared paper, not dark ink.
            coverage = tp.a * knock_cov(traw, bg, tol);
        }
        near += coverage;
        peak = max(peak, coverage);
    }
    return select(near * 0.125, peak, outline);
}

// The page filtered, blended over its paper, then textured.
fn themed(c: vec4<f32>, at: vec2<f32>, fw: vec2<f32>, line: f32, page_uv: vec2<f32>, page_aspect: f32, tile_uv: vec2<f32>, pixel_uv: vec2<f32>, span: vec2<f32>, knock: vec4<f32>) -> vec4<f32> {
    if (tone.mode.y == 0u && tone.paper.w <= 0.5) {
        return c;
    }
    var paper = tone.paper.rgb;
    // Only the sheet samples the picture; pages knock out over it.
    if (tone.paper.w > 0.5 && knock.w == 0.0) {
        paper = textureSample(backdrop, backdrop_sampler, cover_uv(page_uv, page_aspect)).rgb;
        paper = mix(paper, tone.dim.rgb, clamp(tone.dim.w, 0.0, 1.0));
    }
    let raw = c.rgb / max(c.a, 1e-5);
    var s = recolour(raw, paper);
    if (tone.mode.y != 4u) {
        s = blend(paper, filter_chain(raw));
    }
    // Alpha sentinels: -1 repaint, -3 shadow, -5 stroke, -7 none.
    let alpha_path = knock.w < -0.99 && knock.w == floor(knock.w);
    // Alpha glyphs repaint against the picture behind them.
    if (knock.w == -1.0) {
        s = repaint(s, ground_pl(page_uv, page_aspect, paper));
    }
    let base = mix(paper, s, c.a);
    let layer = overlay_layer(at, fw, line);
    let a = layer.a * tone.params.x;
    let rgb = base * (1.0 - a) + layer.rgb * a;
    if (tone.paper.w <= 0.5) {
        return vec4<f32>(rgb, 1.0);
    }
    // A -1 knock lets the raster's own alpha through, unknocked.
    if (knock.w != 0.0 && !alpha_path) {
        // Unmultiply: sharp coverage at level 0, softened by the mip centre.
        let p0 = textureSampleLevel(page, filtered, tile_uv, 0.0);
        let raw0 = p0.rgb / max(p0.a, 1e-4);
        // Readability bands ride past the tolerance; the sign stays.
        let kmag = abs(knock.w);
        let band = floor(kmag / 4.0);
        let tol = kmag - band * 4.0;
        let stol = select(-tol, tol, knock.w > 0.0);
        let bg = knock_bg(raw0, tile_uv, knock.rgb, stol);
        let sharp = knock_cov(raw0, bg, tol);
        let soft = knock_cov(raw, bg, tol) * c.a;
        let dim = vec2<f32>(textureDimensions(page));
        let mag = max(span.x / max(dim.x, 1.0), span.y / max(dim.y, 1.0));
        // A magnified coarse raster melts glyphs to bars; push mids down.
        let knee = smoothstep(0.28, 0.85, min(sharp, soft));
        let a = mix(min(sharp, soft), knee, smoothstep(1.5, 3.0, mag));
        let ink = clamp((rgb - paper * (1.0 - soft)) / max(soft, 1e-4), vec3<f32>(0.0), vec3<f32>(1.0));
        if (band == 2.0) {
            // Themed ink stays; a coloured outline carries it.
            let field = shadow_field(tile_uv, pixel_uv, bg, tol, true, vec2<f32>(0.0), tone.outline.w, true);
            let sa = clamp(field * 1.8 - a, 0.0, 1.0) * 0.95;
            return vec4<f32>(ink * a + tone.outline.rgb * sa * (1.0 - a), a + sa * (1.0 - a));
        }
        if (band == 1.0) {
            // Themed ink stays; a soft shadow carries it over the picture.
            let field = shadow_field(tile_uv, pixel_uv, bg, tol, true, vec2<f32>(1.5, 2.1), 3.4, false);
            let sa = clamp(field * 1.8 - a, 0.0, 1.0) * 0.95;
            return vec4<f32>(ink * a + tone.shadow.rgb * sa * (1.0 - a), a + sa * (1.0 - a));
        }
        if (band == 3.0) {
            return vec4<f32>(ink * a, a);
        }
        // Ink repaints off the smooth picture behind the glyph.
        let pl = ground_pl(page_uv, page_aspect, paper);
        let tuned = repaint(ink, pl);
        return vec4<f32>(tuned * a, a);
    }
    if (knock.w == -5.0) {
        // Alpha glyphs outline the same way; ink stays themed.
        let field = shadow_field(tile_uv, pixel_uv, vec3<f32>(0.0), 0.0, false, vec2<f32>(0.0), tone.outline.w, true);
        let sa = clamp(field * 1.8 - c.a, 0.0, 1.0) * 0.95;
        return vec4<f32>(rgb * c.a + tone.outline.rgb * sa * (1.0 - c.a), c.a + sa * (1.0 - c.a));
    }
    if (knock.w == -3.0) {
        // Alpha glyphs shadow the same way; their ink stays themed.
        let field = shadow_field(tile_uv, pixel_uv, vec3<f32>(0.0), 0.0, false, vec2<f32>(1.5, 2.1), 3.4, false);
        let sa = clamp(field * 1.8 - c.a, 0.0, 1.0) * 0.95;
        return vec4<f32>(rgb * c.a + tone.shadow.rgb * sa * (1.0 - c.a), c.a + sa * (1.0 - c.a));
    }
    return vec4<f32>(rgb * c.a, c.a);
}

// Page-space uv and aspect for this fragment's quad.
fn page_space(in: VsOut) -> vec3<f32> {
    let uv = mix(in.page_rect.xy, in.page_rect.zw, in.uv);
    let ext = max(in.page_rect.zw - in.page_rect.xy, vec2<f32>(1e-4));
    let aspect = (in.shape.x / ext.x) / max(in.shape.y / ext.y, 1e-4);
    return vec3<f32>(uv, aspect);
}

// Rasters hold gamma-encoded, premultiplied colour.
fn to_target(c: vec4<f32>) -> vec4<f32> {
    if (!LINEAR || c.a <= 0.0) {
        return c;
    }
    let rgb = c.rgb / c.a;
    let low = rgb / 12.92;
    let high = pow((rgb + 0.055) / 1.055, vec3<f32>(2.4));
    return vec4<f32>(select(high, low, rgb <= vec3<f32>(0.04045)) * c.a, c.a);
}

// Cover by the rounded `round`; branch-free keeps derivatives uniform.
fn cover(uv: vec2<f32>, shape: vec3<f32>, round: vec4<f32>) -> f32 {
    let r = shape.z;
    let half = (round.zw - round.xy) * 0.5;
    let p = abs(uv * shape.xy - (round.xy + half)) - (half - r);
    let d = length(max(p, vec2<f32>(0.0))) + min(max(p.x, p.y), 0.0) - r;
    let c = clamp(0.5 - d / max(fwidth(d), 1e-4), 0.0, 1.0);
    return select(1.0, c, r > 0.0);
}

@fragment
fn fs(in: VsOut) -> @location(0) vec4<f32> {
    let fw = fwidth(in.at);
    let ps = page_space(in);
    let raw = textureSample(page, filtered, in.uv);
    let pixel_uv = fwidth(in.uv);
    let c = themed(raw, in.at, fw, in.line, ps.xy, ps.z, in.uv, pixel_uv, in.shape.xy, in.knock) * in.tint;
    return to_target(c) * cover(in.uv, in.shape, in.round);
}

// 4x4 pixel averaging limits shimmer in scrolled glass-strip text.
@fragment
fn fs_strip(in: VsOut) -> @location(0) vec4<f32> {
    let step = fwidth(in.uv) / 4.0;
    let fw = fwidth(in.at);
    var sum = vec4<f32>(0.0);
    for (var y = 0; y < 4; y++) {
        for (var x = 0; x < 4; x++) {
            let at = in.uv + (vec2<f32>(f32(x), f32(y)) - 1.5) * step;
            sum += textureSampleLevel(page, filtered, at, 0.0);
        }
    }
    let ps = page_space(in);
    let pixel_uv = fwidth(in.uv);
    let c = themed(sum / 16.0, in.at, fw, in.line, ps.xy, ps.z, in.uv, pixel_uv, in.shape.xy, in.knock) * in.tint;
    return to_target(c) * cover(in.uv, in.shape, in.round);
}
