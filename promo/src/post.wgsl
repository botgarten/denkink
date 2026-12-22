struct Look {
    bloom: f32, split: f32, dark: f32, grain: f32,
    flash: vec4<f32>,
    seed: f32, level: f32, warp: f32, pad: f32,
}
@group(0) @binding(0) var one: texture_2d<f32>;
@group(0) @binding(1) var two: texture_2d<f32>;
@group(0) @binding(2) var smooth_: sampler;
@group(0) @binding(3) var<uniform> look: Look;

struct Out { @builtin(position) at: vec4<f32>, @location(0) uv: vec2<f32> }

@vertex
fn vs(@builtin(vertex_index) i: u32) -> Out {
    let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return Out(vec4(p * vec2(2.0, -2.0) + vec2(-1.0, 1.0), 0.0, 1.0), p);
}

@fragment
fn copy(in: Out) -> @location(0) vec4<f32> {
    return vec4(textureSampleLevel(one, smooth_, in.uv, 0.0).rgb, 1.0);
}

@fragment
fn down(in: Out) -> @location(0) vec4<f32> {
    let px = 1.0 / vec2<f32>(textureDimensions(one));
    var c = vec3(0.0);
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let w = f32((2 - abs(x)) * (2 - abs(y))) / 16.0;
            c += textureSampleLevel(one, smooth_, in.uv + vec2(f32(x), f32(y)) * px * 1.5, 0.0).rgb * w;
        }
    }
    return vec4(c, 1.0);
}

@fragment
fn up(in: Out) -> @location(0) vec4<f32> {
    let px = 1.0 / vec2<f32>(textureDimensions(one));
    var c = vec3(0.0);
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let w = f32((2 - abs(x)) * (2 - abs(y))) / 16.0;
            c += textureSampleLevel(one, smooth_, in.uv + vec2(f32(x), f32(y)) * px, 0.0).rgb * w;
        }
    }
    return vec4(c * 0.62, 1.0);
}

fn hash(p: vec2<f32>) -> f32 {
    var q = fract(vec3(p.xyx) * 0.1031);
    q += dot(q, q.yzx + 33.33);
    return fract((q.x + q.y) * q.z);
}

fn coded(c: vec3<f32>) -> vec3<f32> {
    return select(1.055 * pow(c, vec3(1.0 / 2.4)) - 0.055, c * 12.92, c <= vec3(0.0031308));
}

@fragment
fn last(in: Out) -> @location(0) vec4<f32> {
    let m = in.uv - 0.5;
    let r2 = dot(m, m);
    let uv = 0.5 + m * (1.0 + look.warp * (r2 - 0.25));
    let d = m * look.split * (0.3 + r2 * 2.5);
    var c = vec3(
        textureSampleLevel(one, smooth_, uv + d, 0.0).r,
        textureSampleLevel(one, smooth_, uv, 0.0).g,
        textureSampleLevel(one, smooth_, uv - d, 0.0).b,
    );
    c += textureSampleLevel(two, smooth_, uv, 0.0).rgb * look.bloom;
    c *= 1.0 - look.dark * smoothstep(0.12, 0.62, r2);
    c = mix(c, look.flash.rgb, look.flash.a) * look.level;
    var s = coded(clamp(c, vec3(0.0), vec3(1.0)));
    s += (hash(in.at.xy + look.seed * 61.7) - 0.5) * look.grain;
    return vec4(s, 1.0);
}
