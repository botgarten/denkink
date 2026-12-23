// Flattened strokes in a shared arena. Appended to capsule.wgsl, whose fragment stages it uses.
// Points are relative to an origin per stroke, so that they keep their precision at deep zoom.

struct LodCamera {
    // Zoom, times rotation and scale for a selection. Column-major.
    linear: vec4<f32>,
    // Center of the view in world space, as a sum of two floats.
    center_hi: vec2<f32>,
    center_lo: vec2<f32>,
    size: vec2<f32>,
    // Always 0, which the compiler does not know.
    zero: vec2<u32>,
    // x: colors are for dark paper.
    mode: vec4<u32>,
}

@group(0) @binding(0) var<uniform> lod_camera: LodCamera;
@group(0) @binding(1) var<storage, read> lod_points: array<vec2<f32>>;
// Stroke of each point. The upper bit marks a point that only shows its neighbour where the
// stroke continues; the piece it belongs to is stored elsewhere.
@group(0) @binding(2) var<storage, read> lod_stroke: array<u32>;
// Width bits, rgba8, origin.
@group(0) @binding(3) var<storage, read> lod_styles: array<vec4<u32>>;

const GHOST = 0x80000000u;


// Compact format of the coarse levels: two 16 bit offsets from the origin in steps of 1/16 px at
// the level's largest zoom, or larger ones for a huge stroke. The stroke index shares its word with
// the exponent of the steps.
const STROKE = 0x03ffffffu;

struct LodPoint {
    position: vec2<f32>,
    // Stroke, exponent and ghost bit.
    tag: u32,
}

fn exact_point(i: u32) -> LodPoint {
    return LodPoint(lod_points[i], lod_stroke[i]);
}

@group(0) @binding(1) var<storage, read> compact_points: array<u32>;

fn compact_point(i: u32) -> LodPoint {
    let tag = lod_stroke[i];
    let word = compact_points[i];
    let steps = vec2<f32>(vec2(word & 0xffffu, word >> 16u)) - 32768.0;
    // 2^-exponent / 16, with the exponent stored plus 16: the exponent bits of a float.
    let step = bitcast<f32>((127u + 12u - ((tag >> 26u) & 31u)) << 23u);
    return LodPoint(steps * step, tag);
}

// Metal compiles with fast math, where a sum may be computed in any order. Then a small difference
// of large numbers is lost. It cannot move anything past this.
fn fixed(v: vec2<f32>) -> vec2<f32> {
    return bitcast<vec2<f32>>(bitcast<vec2<u32>>(v) ^ lod_camera.zero);
}

// `share`: the part of the stroke's width that this segment reaches.
fn lod_quad(corner: u32, before: LodPoint, a: LodPoint, b: LodPoint, after: LodPoint, share: f32) -> Varyings {
    var out: Varyings;
    if a.tag != b.tag || (a.tag & GHOST) != 0u {
        out.position = vec4(2.0, 2.0, 0.0, 1.0);
        return out;
    }
    let style = lod_styles[a.tag & STROKE];
    let linear = mat2x2(lod_camera.linear.xy, lod_camera.linear.zw);
    let prev = select(vec2(0.0), linear * fixed(a.position - before.position), (before.tag & INDEX) == a.tag);
    let next = select(vec2(0.0), linear * fixed(after.position - b.position), (after.tag & INDEX) == a.tag);
    let origin = bitcast<vec2<f32>>(style.zw);
    let from_center = fixed(fixed(origin - lod_camera.center_hi) - lod_camera.center_lo);
    let start = linear * fixed(from_center + a.position)
        + lod_camera.size * 0.5;
    out = line_quad(corner, start, linear * fixed(b.position - a.position), prev, next,
        bitcast<f32>(style.x) * 0.5 * share * length(linear[0]), lod_camera.size);
    out.color = style.y;
    if lod_camera.mode.x == 1u {
        let c = vec3<f32>(vec3(style.y, style.y >> 8u, style.y >> 16u) & vec3(255u)) / 255.0;
        let d = vec3<u32>(round(clamp(on_dark(c), vec3(0.0), vec3(1.0)) * 255.0));
        out.color = d.r | (d.g << 8u) | (d.b << 16u) | (style.y & 0xff000000u);
    }
    return out;
}

// Four vertices per segment, joined by a shared index buffer. That is faster than an instance of
// four vertices each. An instance is a chunk of up to 32 segments, given by its first point and its
// length, so that one draw call covers any number of strokes. Segments start at 1, so that there is
// always a point before the first one.
@vertex
fn vs_lod(@builtin(vertex_index) v: u32, @location(0) chunk: vec2<u32>) -> Varyings {
    if (v >> 2u) >= chunk.y { return outside(); }
    let i = chunk.x + (v >> 2u);
    return lod_quad(v & 3u, exact_point(i - 1u), exact_point(i), exact_point(i + 1u), exact_point(i + 2u), 1.0);
}

@vertex
fn vs_lod_compact(@builtin(vertex_index) v: u32, @location(0) chunk: vec2<u32>) -> Varyings {
    if (v >> 2u) >= chunk.y { return outside(); }
    let i = chunk.x + (v >> 2u);
    return lod_quad(v & 3u, compact_point(i - 1u), compact_point(i), compact_point(i + 1u), compact_point(i + 2u), 1.0);
}

fn outside() -> Varyings {
    var out: Varyings;
    out.position = vec4(2.0, 2.0, 0.0, 1.0);
    return out;
}

// The light around a line: the same quads, but wider.
const HALO = 5.0;
const LIGHT = 0.55;

@vertex
fn vs_lod_halo(@builtin(vertex_index) v: u32, @location(0) chunk: vec2<u32>) -> Varyings {
    if (v >> 2u) >= chunk.y { return outside(); }
    let i = chunk.x + (v >> 2u);
    return lod_quad(v & 3u, exact_point(i - 1u), exact_point(i), exact_point(i + 1u), exact_point(i + 2u), HALO);
}

@vertex
fn vs_lod_compact_halo(@builtin(vertex_index) v: u32, @location(0) chunk: vec2<u32>) -> Varyings {
    if (v >> 2u) >= chunk.y { return outside(); }
    let i = chunk.x + (v >> 2u);
    return lod_quad(v & 3u, compact_point(i - 1u), compact_point(i), compact_point(i + 1u), compact_point(i + 2u), HALO);
}

// Strongest at the line and gone at `radius`.
fn light(d: f32, radius: f32) -> f32 {
    let t = clamp((1.0 - d / max(radius, 1e-6)) * HALO / (HALO - 1.0), 0.0, 1.0);
    return LIGHT * t * t;
}

// Like fs_mask: the largest one of all segments counts, which is the one of the nearest.
@fragment
fn fs_halo_mask(in: Varyings) -> @location(0) vec4<f32> {
    let t = clamp(dot(in.position.xy - in.start, in.seg) / max(dot(in.seg, in.seg), 1e-12), 0.0, 1.0);
    let c = light(distance(in.position.xy - in.start, in.seg * t), in.radius);
    return vec4(0.0, 0.0, 0.0, c * premultiplied(in.color).a);
}
