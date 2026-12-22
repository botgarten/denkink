// Images among the strokes. Appended to theme.wgsl.

struct ImageCamera {
    linear: vec4<f32>,
    center_hi: vec2<f32>,
    center_lo: vec2<f32>,
    size: vec2<f32>,
    zero: vec2<u32>,
    // x: colors are for dark paper. y: images in tiles that are shown on dark paper.
    mode: vec4<u32>,
}

@group(0) @binding(0) var<uniform> camera: ImageCamera;
@group(1) @binding(0) var picture: texture_2d<f32>;
@group(1) @binding(1) var picture_sampler: sampler;

struct Corner {
    @location(0) at: vec2<f32>,     // from the origin
    @location(1) uv: vec2<f32>,
    @location(2) origin: vec2<f32>,
}

struct Shown {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

fn kept(v: vec2<f32>) -> vec2<f32> {
    return bitcast<vec2<f32>>(bitcast<vec2<u32>>(v) ^ camera.zero);
}

@vertex
fn vs_image(c: Corner) -> Shown {
    let linear = mat2x2(camera.linear.xy, camera.linear.zw);
    let from_center = kept(kept(c.origin - camera.center_hi) - camera.center_lo);
    let px = linear * kept(from_center + c.at) + camera.size * 0.5;
    var out: Shown;
    out.position = vec4(px / camera.size * vec2(2.0, -2.0) + vec2(-1.0, 1.0), 0.0, 1.0);
    out.uv = c.uv;
    return out;
}

@fragment
fn fs_image(in: Shown) -> @location(0) vec4<f32> {
    let texel = textureSample(picture, picture_sampler, in.uv);
    // Turned edges are smooth.
    let px = max(fwidth(in.uv), vec2(1e-12));
    let inside = min(in.uv, 1.0 - in.uv) / px + 0.5;
    let edge = clamp(min(inside.x, inside.y), 0.0, 1.0);
    var c = texel.rgb;
    if camera.mode.y == 1u {
        c = before_dark(c / max(texel.a, 1e-4)) * texel.a;
    }
    return vec4(c, texel.a) * edge;
}
