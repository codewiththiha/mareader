struct VertexOut {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@group(0) @binding(0) var source: texture_2d<f32>;
@group(0) @binding(1) var source_sampler: sampler;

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
    let step = 4.0 / dimensions;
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

@fragment
fn paint_fs(in: VertexOut) -> @location(0) vec4<f32> {
    return textureSample(source, source_sampler, in.uv);
}
