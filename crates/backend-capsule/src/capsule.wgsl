// One instance per stroke segment. A pixel's coverage comes from its distance to the segment.
//
// Neighbouring segments of a stroke overlap around their shared point. To blend every pixel only
// once, a segment draws a pixel only if neither of its two neighbours is closer. Along a smooth
// stroke exactly one segment satisfies that, even when segments are much shorter than a pixel.

struct Camera {
    linear: vec4<f32>,  // column-major 2x2
    offset: vec2<f32>,
    size: vec2<f32>,
}

@group(0) @binding(0) var<uniform> camera: Camera;
@group(0) @binding(1) var<storage, read> points: array<vec2<f32>>;
@group(0) @binding(2) var<storage, read> stroke_of: array<u32>;   // per point
@group(0) @binding(3) var<storage, read> strokes: array<vec2<u32>>; // width bits, rgba8

struct Varyings {
    @builtin(position) position: vec4<f32>,
    @location(0) q: vec2<f32>,                          // px, relative to the segment start
    @location(1) @interpolate(flat) seg: vec2<f32>,     // start to end
    @location(2) @interpolate(flat) prev: vec2<f32>,    // previous point to start, 0 = none
    @location(3) @interpolate(flat) next: vec2<f32>,    // end to next point, 0 = none
    @location(4) @interpolate(flat) radius: f32,
    @location(5) @interpolate(flat) color: vec4<f32>,   // premultiplied
}

@vertex
fn vs(@builtin(vertex_index) corner: u32, @builtin(instance_index) i: u32) -> Varyings {
    var out: Varyings;
    let id = stroke_of[i];
    if stroke_of[i + 1u] != id {
        // The gap between two strokes in a merged draw.
        out.position = vec4(2.0, 2.0, 0.0, 1.0);
        return out;
    }
    let linear = mat2x2(camera.linear.xy, camera.linear.zw);
    let p0 = points[i];
    let p1 = points[i + 1u];
    out.seg = linear * (p1 - p0);
    if i > 0u && stroke_of[max(i, 1u) - 1u] == id {
        out.prev = linear * (p0 - points[i - 1u]);
    }
    if stroke_of[i + 2u] == id {
        out.next = linear * (points[i + 2u] - p1);
    }
    let style = strokes[id];
    out.radius = bitcast<f32>(style.x) * 0.5 * length(camera.linear.xy);
    let c = unpack4x8unorm(style.y);
    out.color = vec4(c.rgb * c.a, c.a);

    let reach = out.radius + 0.5;
    let len = length(out.seg);
    let dir = select(vec2(1.0, 0.0), out.seg / len, len > 0.0);
    // The start belongs to the previous segment. The end only needs the outer wedge of the bend.
    let before = select(reach, 0.0, any(out.prev != vec2(0.0)));
    var after = reach;
    let next_len = length(out.next);
    if next_len > 0.0 {
        let n = out.next / next_len;
        if dot(dir, n) > 0.0 {
            after = reach * abs(dir.x * n.y - dir.y * n.x);
        }
    }
    let along = select(-before, len + after, (corner & 1u) == 1u);
    let across = select(-reach, reach, (corner & 2u) == 2u);
    out.q = dir * along + vec2(-dir.y, dir.x) * across;
    let px = linear * p0 + camera.offset + out.q;
    out.position = vec4(px / camera.size * vec2(2.0, -2.0) + vec2(-1.0, 1.0), 0.0, 1.0);
    return out;
}

fn segment_distance(q: vec2<f32>, seg: vec2<f32>) -> f32 {
    let t = clamp(dot(q, seg) / dot(seg, seg), 0.0, 1.0);
    return distance(q, seg * t);
}

@fragment
fn fs(in: Varyings) -> @location(0) vec4<f32> {
    let has_prev = any(in.prev != vec2(0.0));
    let has_next = any(in.next != vec2(0.0));
    let t = dot(in.q, in.seg) / max(dot(in.seg, in.seg), 1e-12);
    let d = distance(in.q, in.seg * clamp(t, 0.0, 1.0));
    var owned = true;
    if t <= 0.0 {
        owned = !has_prev;
    } else if t >= 1.0 {
        owned = !has_next || dot(in.q - in.seg, in.next) <= 0.0;
    } else {
        if has_prev { owned = d < segment_distance(in.q + in.prev, in.prev); }
        if has_next { owned = owned && d <= segment_distance(in.q - in.seg, in.next); }
    }
    // Overlap of the pixel's extent with the stroke's width; exact for a straight edge along
    // the pixel grid, and proportional to the width for strokes thinner than a pixel.
    let coverage = clamp(min(in.radius, d + 0.5) - max(-in.radius, d - 0.5), 0.0, 1.0);
    return in.color * select(0.0, coverage, owned);
}
