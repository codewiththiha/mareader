struct VertexOut {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

struct BackdropParams {
    opacity: vec4<f32>,
    /// Source rectangle as min.xy, size.xy in full-window UV coordinates.
    source: vec4<f32>,
    /// Destination rectangle in the same coordinates.
    destination: vec4<f32>,
    /// Kernel spacing in full-window pixels; x is the radius multiplier.
    blur: vec4<f32>,
};

@group(0) @binding(0) var source: texture_2d<f32>;
@group(0) @binding(1) var source_sampler: sampler;
@group(0) @binding(2) var<uniform> params: BackdropParams;

@vertex
fn vs(@builtin(vertex_index) index: u32) -> VertexOut {
    let positions = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(3.0, -1.0),
        vec2<f32>(-1.0, 3.0),
    );
    let position = positions[index];
    var out: VertexOut;
    out.position = vec4<f32>(position, 0.0, 1.0);
    out.uv = position * vec2<f32>(0.5, -0.5) + vec2<f32>(0.5, 0.5);
    return out;
}

@fragment
fn blur_fs(in: VertexOut) -> @location(0) vec4<f32> {
    let dimensions = vec2<f32>(textureDimensions(source));
    // Card captures request a wider kernel; the modal dimmer keeps its
    // original radius through the same per-capture parameter.
    let step = params.blur.x / dimensions;
    let weights = array<f32, 5>(1.0, 4.0, 6.0, 4.0, 1.0);
    var color = vec4<f32>(0.0);
    for (var y = -2; y <= 2; y += 1) {
        for (var x = -2; x <= 2; x += 1) {
            let weight = weights[u32(x + 2)] * weights[u32(y + 2)];
            let uv = in.uv + vec2<f32>(f32(x), f32(y)) * step;
            color += textureSample(source, source_sampler, uv) * weight;
        }
    }
    return color / 256.0;
}

fn painted_uv(in: VertexOut) -> vec2<f32> {
    let destination_size = max(params.destination.zw, vec2<f32>(0.000001));
    let local = (in.uv - params.destination.xy) / destination_size;
    return params.source.xy + local * params.source.zw;
}

@fragment
fn paint_fs(in: VertexOut) -> @location(0) vec4<f32> {
    let color = textureSample(source, source_sampler, painted_uv(in));
    // egui's alpha blending then fades both the blurred colour and its alpha
    // with the same choreo opacity as the card and its contents.
    return vec4<f32>(color.rgb, color.a * params.opacity.x);
}
