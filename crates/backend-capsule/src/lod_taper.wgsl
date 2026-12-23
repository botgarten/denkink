// Variable width with levels of detail. Appended to capsule.wgsl, taper.wgsl and lod.wgsl.

// Width factor of each point in the arena, two unorm16 per word.
@group(0) @binding(4) var<storage, read> lod_width: array<u32>;

fn lod_width_at(i: u32) -> f32 {
    return f32((lod_width[i >> 1u] >> ((i & 1u) * 16u)) & 0xffffu) / 65535.0;
}

fn tapered(v: Varyings, share: vec2<f32>, widest: f32) -> TaperVaryings {
    // `v.radius` is the one at the wider end.
    return TaperVaryings(v.position, v.start, v.seg, v.prev, v.next, share * (v.radius / widest), v.color);
}

fn tapered_outside() -> TaperVaryings {
    var out: TaperVaryings;
    out.position = vec4(2.0, 2.0, 0.0, 1.0);
    return out;
}

@vertex
fn vs_lod_taper(@builtin(vertex_index) v: u32, @location(0) chunk: vec2<u32>) -> TaperVaryings {
    if (v >> 2u) >= chunk.y { return tapered_outside(); }
    let i = chunk.x + (v >> 2u);
    let share = vec2(lod_width_at(i), lod_width_at(i + 1u));
    let widest = max(max(share.x, share.y), 1e-4);
    return tapered(lod_quad(v & 3u, exact_point(i - 1u), exact_point(i), exact_point(i + 1u),
        exact_point(i + 2u), widest), share, widest);
}

@vertex
fn vs_lod_compact_taper(@builtin(vertex_index) v: u32, @location(0) chunk: vec2<u32>) -> TaperVaryings {
    if (v >> 2u) >= chunk.y { return tapered_outside(); }
    let i = chunk.x + (v >> 2u);
    let share = vec2(lod_width_at(i), lod_width_at(i + 1u));
    let widest = max(max(share.x, share.y), 1e-4);
    return tapered(lod_quad(v & 3u, compact_point(i - 1u), compact_point(i), compact_point(i + 1u),
        compact_point(i + 2u), widest), share, widest);
}

fn lod_taper_share(i: u32) -> vec2<f32> {
    return vec2(lod_width_at(i), lod_width_at(i + 1u)) * HALO;
}

@vertex
fn vs_lod_halo_taper(@builtin(vertex_index) v: u32, @location(0) chunk: vec2<u32>) -> TaperVaryings {
    if (v >> 2u) >= chunk.y { return tapered_outside(); }
    let i = chunk.x + (v >> 2u);
    let share = lod_taper_share(i);
    let widest = max(max(share.x, share.y), 1e-4);
    return tapered(lod_quad(v & 3u, exact_point(i - 1u), exact_point(i), exact_point(i + 1u),
        exact_point(i + 2u), widest), share, widest);
}

@vertex
fn vs_lod_compact_halo_taper(@builtin(vertex_index) v: u32, @location(0) chunk: vec2<u32>) -> TaperVaryings {
    if (v >> 2u) >= chunk.y { return tapered_outside(); }
    let i = chunk.x + (v >> 2u);
    let share = lod_taper_share(i);
    let widest = max(max(share.x, share.y), 1e-4);
    return tapered(lod_quad(v & 3u, compact_point(i - 1u), compact_point(i), compact_point(i + 1u),
        compact_point(i + 2u), widest), share, widest);
}

@fragment
fn fs_halo_taper_mask(in: TaperVaryings) -> @location(0) vec4<f32> {
    let t = clamp(dot(in.position.xy - in.start, in.seg) / max(dot(in.seg, in.seg), 1e-12), 0.0, 1.0);
    let c = light(distance(in.position.xy - in.start, in.seg * t), mix(in.radii.x, in.radii.y, t));
    return vec4(0.0, 0.0, 0.0, c * premultiplied(in.color).a);
}
