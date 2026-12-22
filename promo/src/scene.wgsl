// Everything in the film is one of these: a line with round ends, a sheet, or a picture.
struct Frame { size: vec2<f32>, pad: vec2<f32> }
@group(0) @binding(0) var<uniform> frame: Frame;
@group(0) @binding(1) var atlas: texture_2d<f32>;
@group(0) @binding(2) var smooth_: sampler;

struct One {
    @location(0) ab: vec4<f32>,
    @location(1) cd: vec4<f32>,
    @location(2) w: vec4<f32>,
    @location(3) data: vec4<f32>, // radii or size and rounding, then the kind
    @location(4) color: vec4<f32>,
    @location(5) uv: vec4<f32>,
}
struct Out {
    @builtin(position) at: vec4<f32>,
    @location(0) p: vec2<f32>,
    @location(1) @interpolate(flat) ab: vec4<f32>,
    @location(2) @interpolate(flat) data: vec4<f32>,
    @location(3) @interpolate(flat) color: vec4<f32>,
    @location(4) uv: vec2<f32>,
    @location(5) @interpolate(flat) box: vec4<f32>,
}

fn light(c: vec3<f32>) -> vec3<f32> {
    return select(pow((c + 0.055) / 1.055, vec3(2.4)), c / 12.92, c <= vec3(0.04045));
}

@vertex
fn vs(@builtin(vertex_index) i: u32, o: One) -> Out {
    var out: Out;
    let s = vec2<f32>(f32(i & 1u), f32(i >> 1u));
    out.ab = o.ab;
    out.data = o.data;
    out.color = vec4(light(o.color.rgb), o.color.a);
    out.box = o.uv;
    let kind = o.data.w;
    var p: vec2<f32>;
    var w = 1.0;
    if kind < 0.5 || kind > 2.5 {
        let a = o.ab.xy;
        let b = o.ab.zw;
        var d = b - a;
        let l = length(d);
        if l < 1e-4 { d = vec2(1.0, 0.0); } else { d = d / l; }
        let n = vec2(-d.y, d.x);
        var r = max(o.data.x, o.data.y) + 1.5;
        if kind > 2.5 { r = max(o.data.x, o.data.y) * 3.2 + 1.5; }
        p = mix(a - d * r, b + d * r, s.x) + n * r * (s.y * 2.0 - 1.0);
        out.uv = vec2(0.0);
    } else {
        let top = mix(o.ab.xy, o.ab.zw, s.x);
        let low = mix(o.cd.zw, o.cd.xy, s.x);
        p = mix(top, low, s.y);
        w = mix(mix(o.w.x, o.w.y, s.x), mix(o.w.w, o.w.z, s.x), s.y);
        out.uv = s;
    }
    out.p = p;
    out.at = vec4((p / frame.size * vec2(2.0, -2.0) + vec2(-1.0, 1.0)) * w, 0.0, w);
    return out;
}

@fragment
fn fs(in: Out) -> @location(0) vec4<f32> {
    let kind = in.data.w;
    if kind < 0.5 || kind > 2.5 {
        let a = in.ab.xy;
        let d = in.ab.zw - a;
        let q = in.p - a;
        let h = clamp(dot(q, d) / max(dot(d, d), 1e-6), 0.0, 1.0);
        let r = mix(in.data.x, in.data.y, h);
        let away = length(q - d * h);
        if kind > 2.5 {
            let f = exp(-away * away / max(r * r, 1e-4) * 1.1);
            return vec4(in.color.rgb * in.color.a * f, 0.0);
        }
        // Thinner than a pixel, it gets paler instead.
        let thin = min(r * 2.0, 1.0);
        let c = clamp(max(r, 0.5) + 0.5 - away, 0.0, 1.0) * thin * in.color.a;
        return vec4(in.color.rgb * c, c);
    }
    let size = in.data.xy;
    let p = in.uv * size;
    let one = max(fwidth(p), vec2(1e-5));
    let r = in.data.z;
    let q = abs(p - size * 0.5) - size * 0.5 + r;
    let away = length(max(q, vec2(0.0))) + min(max(q.x, q.y), 0.0) - r;
    let c = clamp(0.5 - away / max(one.x, one.y), 0.0, 1.0);
    var color = in.color;
    if kind > 1.5 {
        let t = textureSampleLevel(atlas, smooth_, mix(in.box.xy, in.box.zw, in.uv), 0.0);
        color = vec4(t.rgb * color.rgb, t.a * color.a);
    }
    let k = color.a * c;
    return vec4(color.rgb * k, k);
}
