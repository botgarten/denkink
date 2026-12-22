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

// Upper bit of the instance index: the second draw of a stroke in the depth variant.
const EDGE_PASS = 0x80000000u;
const INDEX = 0x7fffffffu;

struct Varyings {
    @builtin(position) position: vec4<f32>,
    // px. A pixel's place relative to it is computed from its exact position: interpolated over a
    // quad that is 30,000 px wide, it was off by a third of a px.
    @location(0) @interpolate(flat) start: vec2<f32>,
    @location(1) @interpolate(flat) seg: vec2<f32>,     // start to end
    @location(2) @interpolate(flat) prev: vec2<f32>,    // previous point to start, 0 = none
    @location(3) @interpolate(flat) next: vec2<f32>,    // end to next point, 0 = none
    @location(4) @interpolate(flat) radius: f32,
    @location(5) @interpolate(flat) color: u32,         // rgba8; small, because L has 50 million vertices
    @location(6) @interpolate(flat) edge_pass: u32,
}

// By hand: rune's Metal translator does not know unpack4x8unorm.
fn premultiplied(rgba8: u32) -> vec4<f32> {
    let rgba = vec4(rgba8, rgba8 >> 8u, rgba8 >> 16u, rgba8 >> 24u) & vec4(255u);
    let c = vec4<f32>(rgba) / 255.0;
    return vec4(c.rgb * c.a, c.a);
}

// The quad of one segment. All arguments in px; `prev` and `next` are 0 at the stroke's ends.
fn line_quad(corner: u32, start: vec2<f32>, seg: vec2<f32>, prev: vec2<f32>, next: vec2<f32>,
        radius: f32, size: vec2<f32>) -> Varyings {
    var out: Varyings;
    out.seg = seg;
    out.prev = prev;
    out.next = next;
    out.radius = radius;
    let reach = radius + 0.5;
    let len = length(seg);
    let dir = select(vec2(1.0, 0.0), seg / len, len > 0.0);
    // The start belongs to the previous segment. The end only needs the outer wedge of the bend.
    let before = select(reach, 0.0, any(prev != vec2(0.0)));
    var after = reach;
    let next_len = length(next);
    if next_len > 0.0 {
        let n = next / next_len;
        if dot(dir, n) > 0.0 {
            after = reach * abs(dir.x * n.y - dir.y * n.x);
        }
    }
    // Quads that only touch leave out a pixel now and then, because their corners are rounded.
    let overlap = 0.05 + reach * 1e-4;
    let along = select(-before - overlap, len + after + overlap, (corner & 1u) == 1u);
    let across = select(-reach, reach, (corner & 2u) == 2u);
    out.start = start;
    let px = start + dir * along + vec2(-dir.y, dir.x) * across;
    out.position = vec4(px / size * vec2(2.0, -2.0) + vec2(-1.0, 1.0), 0.0, 1.0);
    return out;
}

@vertex
fn vs(@builtin(vertex_index) corner: u32, @builtin(instance_index) instance: u32) -> Varyings {
    var out: Varyings;
    let i = instance & INDEX;
    let id = stroke_of[i];
    if stroke_of[i + 1u] != id {
        // The gap between two strokes in a merged draw.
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
    let radius = bitcast<f32>(style.x) * 0.5 * length(camera.linear.xy);
    out = line_quad(corner, linear * p0 + camera.offset, linear * (p1 - p0), prev, next, radius,
        camera.size);
    out.color = style.y;
    out.position.z = f32(id + 1u) / 16777216.0;
    out.edge_pass = instance & EDGE_PASS;
    return out;
}

fn segment_distance(q: vec2<f32>, seg: vec2<f32>) -> f32 {
    let t = clamp(dot(q, seg) / dot(seg, seg), 0.0, 1.0);
    return distance(q, seg * t);
}

// Overlap of the pixel's extent with the stroke's width; exact for a straight edge along
// the pixel grid, and proportional to the width for strokes thinner than a pixel.
fn coverage(d: f32, radius: f32) -> f32 {
    return clamp(min(radius, d + 0.5) - max(-radius, d - 0.5), 0.0, 1.0);
}

// Two neighbours judge a pixel between them from separately rounded inputs. Without this
// margin (px) both can decline it, which leaves a hole. The other way round, both draw it, which is
// harmless for opaque strokes.
fn margin(radius: f32) -> f32 {
    return 0.005 + radius * 2e-5;
}

// Distance to the segment and position along it (0 to 1), or a negative distance if a neighbouring
// segment draws this pixel. `radius` is the largest one of the segment.
fn owned_distance(q: vec2<f32>, seg: vec2<f32>, prev: vec2<f32>, next: vec2<f32>, radius: f32) -> vec2<f32> {
    const OTHER = vec2(-1.0, 0.0);
    let has_prev = any(prev != vec2(0.0));
    let has_next = any(next != vec2(0.0));
    let len2 = max(dot(seg, seg), 1e-12);
    let t = dot(q, seg) / len2;
    let near = clamp(t, 0.0, 1.0);
    let d = distance(q, seg * near);
    if d >= radius + 0.5 { return OTHER; }
    // The previous segment's quad covers its own margin.
    if t <= 0.0 && has_prev { return OTHER; }
    if t >= 1.0 && has_next && dot(q - seg, next) > margin(radius) * length(next) { return OTHER; }
    if t > 0.0 && t < 1.0 {
        // Unless the stroke turns by more than 90 degrees, a neighbour lies beyond the joint, so it
        // is at least as far away as the joint is along this segment.
        let d2 = d * d;
        if has_prev && (t * t * len2 <= d2 || dot(prev, seg) < 0.0) {
            if d >= segment_distance(q + prev, prev) + margin(radius) { return OTHER; }
        }
        if has_next && ((1.0 - t) * (1.0 - t) * len2 <= d2 || dot(next, seg) < 0.0) {
            if d > segment_distance(q - seg, next) + margin(radius) { return OTHER; }
        }
    }
    return vec2(d, near);
}

// Coverage, or 0 if a neighbouring segment draws this pixel.
fn owned_coverage(in: Varyings) -> f32 {
    let o = owned_distance(in.position.xy - in.start, in.seg, in.prev, in.next, in.radius);
    if o.x < 0.0 { return 0.0; }
    return coverage(o.x, in.radius);
}

// Opaque strokes, and translucent ones in the plain variant.
@fragment
fn fs(in: Varyings) -> @location(0) vec4<f32> {
    let c = owned_coverage(in);
    if c <= 0.0 { return vec4(0.0); }
    return premultiplied(in.color) * c;
}

// Depth variant. A stroke is drawn twice: first the pixels it covers fully, then its edge. The
// depth test (greater) lets each stroke touch a pixel once.
@fragment
fn fs_depth(in: Varyings) -> @location(0) vec4<f32> {
    let c = owned_coverage(in);
    if in.edge_pass == 0u {
        let t = clamp(dot(in.position.xy - in.start, in.seg) / max(dot(in.seg, in.seg), 1e-12), 0.0, 1.0);
        if coverage(distance(in.position.xy - in.start, in.seg * t), in.radius) < 0.999 { discard; }
        return premultiplied(in.color);
    }
    if c <= 0.0 || c >= 0.999 { discard; }
    return premultiplied(in.color) * c;
}

// Coverage variant, first draw: the largest coverage of the stroke goes to the target's alpha
// channel (blend operation max). The canvas is opaque, so that channel is free.
@fragment
fn fs_mask(in: Varyings) -> @location(0) vec4<f32> {
    let t = clamp(dot(in.position.xy - in.start, in.seg) / max(dot(in.seg, in.seg), 1e-12), 0.0, 1.0);
    let c = coverage(distance(in.position.xy - in.start, in.seg * t), in.radius);
    return vec4(0.0, 0.0, 0.0, c * premultiplied(in.color).a);
}

// Second draw: blends the color by the stored coverage and resets it to 0. Where segments
// overlap, the second one finds 0 and changes nothing.
@fragment
fn fs_cover(in: Varyings) -> @location(0) vec4<f32> {
    let c = premultiplied(in.color);
    return vec4(c.rgb / c.a, 0.0);
}
