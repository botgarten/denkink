// Puts cached tiles on the screen.

struct Quad {
    rect: vec4<f32>,    // px: left, top, width, height
    layer: u32,
    exact: u32,         // 1: one texel per pixel, no filtering
}

@group(0) @binding(0) var pages: texture_2d_array<f32>;
@group(0) @binding(1) var smooth_sampler: sampler;
@group(1) @binding(0) var<uniform> size: vec4<f32>;
@group(1) @binding(1) var<storage, read> quads: array<Quad>;

struct Out {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) @interpolate(flat) layer: u32,
    @location(2) @interpolate(flat) exact: u32,
}

@vertex
fn vs(@builtin(vertex_index) corner: u32, @builtin(instance_index) i: u32) -> Out {
    let q = quads[i];
    var out: Out;
    out.uv = vec2(f32(corner & 1u), f32(corner >> 1u));
    let px = q.rect.xy + q.rect.zw * out.uv;
    out.position = vec4(px / size.xy * vec2(2.0, -2.0) + vec2(-1.0, 1.0), 0.0, 1.0);
    out.layer = q.layer;
    out.exact = q.exact;
    return out;
}

@fragment
fn fs(in: Out) -> @location(0) vec4<f32> {
    // Alpha 0: translucent strokes on top collect their coverage there.
    if in.exact == 1u {
        let texel = vec2<i32>(in.uv * vec2<f32>(textureDimensions(pages)));
        return vec4(textureLoad(pages, texel, in.layer, 0).rgb, 0.0);
    }
    return vec4(textureSampleLevel(pages, smooth_sampler, in.uv, in.layer, 0.0).rgb, 0.0);
}
