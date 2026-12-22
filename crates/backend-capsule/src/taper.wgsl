// Variable width: the same renderer with a radius per point. Appended to capsule.wgsl.
//
// The radius runs linearly along the segment and is measured at a right angle to it. The exact
// hull of the two end discs is wider by a share of slope^2 / 2, where slope is the change of the
// radius per length: 0.04 % for the strokes here and 2 % for a radius that grows by 1 px per 5 px.

@group(0) @binding(4) var<storage, read> pressure: array<u32>;  // two unorm16 per word

struct TaperVaryings {
    @builtin(position) position: vec4<f32>,
    @location(0) @interpolate(flat) start: vec2<f32>,
    @location(1) @interpolate(flat) seg: vec2<f32>,
    @location(2) @interpolate(flat) prev: vec2<f32>,
    @location(3) @interpolate(flat) next: vec2<f32>,
    @location(4) @interpolate(flat) radii: vec2<f32>,   // at the start and at the end
    @location(5) @interpolate(flat) color: u32,
}

fn pressure_at(i: u32) -> f32 {
    return f32((pressure[i >> 1u] >> ((i & 1u) * 16u)) & 0xffffu) / 65535.0;
}

@vertex
fn vs_taper(@builtin(vertex_index) corner: u32, @builtin(instance_index) i: u32) -> TaperVaryings {
    var out: TaperVaryings;
    let id = stroke_of[i];
    if stroke_of[i + 1u] != id {
        out.position = vec4(2.0, 2.0, 0.0, 1.0);
        return out;
    }
    let linear = mat2x2(camera.linear.xy, camera.linear.zw);
    let p0 = points[i];
    let p1 = points[i + 1u];
    var prev = vec2(0.0);
    var next = vec2(0.0);
    if i > 0u && stroke_of[max(i, 1u) - 1u] == id {
        prev = linear * (p0 - points[i - 1u]);
    }
    if stroke_of[i + 2u] == id {
        next = linear * (points[i + 2u] - p1);
    }
    let style = strokes[id];
    let radii = vec2(pressure_at(i), pressure_at(i + 1u))
        * bitcast<f32>(style.x) * 0.5 * length(camera.linear.xy);
    let v = line_quad(corner, linear * p0 + camera.offset, linear * (p1 - p0), prev, next,
        max(radii.x, radii.y), camera.size);
    out.position = v.position;
    out.start = v.start;
    out.seg = v.seg;
    out.prev = prev;
    out.next = next;
    out.radii = radii;
    out.color = style.y;
    return out;
}

@fragment
fn fs_taper(in: TaperVaryings) -> @location(0) vec4<f32> {
    let o = owned_distance(in.position.xy - in.start, in.seg, in.prev, in.next, max(in.radii.x, in.radii.y));
    if o.x < 0.0 { return vec4(0.0); }
    return premultiplied(in.color) * coverage(o.x, mix(in.radii.x, in.radii.y, o.y));
}

@fragment
fn fs_taper_mask(in: TaperVaryings) -> @location(0) vec4<f32> {
    let t = clamp(dot(in.position.xy - in.start, in.seg) / max(dot(in.seg, in.seg), 1e-12), 0.0, 1.0);
    let c = coverage(distance(in.position.xy - in.start, in.seg * t), mix(in.radii.x, in.radii.y, t));
    return vec4(0.0, 0.0, 0.0, c * premultiplied(in.color).a);
}

@fragment
fn fs_taper_cover(in: TaperVaryings) -> @location(0) vec4<f32> {
    let c = premultiplied(in.color);
    return vec4(c.rgb / c.a, 0.0);
}
