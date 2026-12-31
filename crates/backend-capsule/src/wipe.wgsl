// Covers everything with nothing, or says of all of it that nothing shines through: only alpha is written.

@vertex
fn vs_wipe(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let p = vec2(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4(p * 2.0 - 1.0, 0.0, 1.0);
}

@fragment
fn fs_wipe() -> @location(0) vec4<f32> {
    return vec4(0.0);
}

@fragment
fn fs_cover() -> @location(0) vec4<f32> {
    return vec4(1.0);
}
