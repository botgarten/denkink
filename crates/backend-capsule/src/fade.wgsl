// The picture as it was, which goes away over the new one.

struct Fade {
    rect: vec4<f32>,    // px: left, top, width, height
    size: vec2<f32>,
    // 0 all of it is there, 1 it is gone.
    gone: f32,
    // Above 0: it goes from the upper left to the lower right corner of a box, with an edge this soft.
    soft: f32,
    area: vec4<f32>,    // px: left, top, width, height
}

@group(0) @binding(0) var fade_page: texture_2d_array<f32>;
@group(0) @binding(1) var fade_sampler: sampler;
@group(1) @binding(0) var<uniform> fade: Fade;

struct FadeOut {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

@vertex
fn vs_fade(@builtin(vertex_index) corner: u32) -> FadeOut {
    var out: FadeOut;
    out.uv = vec2(f32(corner & 1u), f32(corner >> 1u));
    let px = fade.rect.xy + fade.rect.zw * out.uv;
    out.position = vec4(px / fade.size * vec2(2.0, -2.0) + vec2(-1.0, 1.0), 0.0, 1.0);
    return out;
}

@fragment
fn fs_fade(in: FadeOut) -> @location(0) vec4<f32> {
    let c = textureSampleLevel(fade_page, fade_sampler, in.uv, 0, 0.0).rgb;
    var a = 1.0 - fade.gone;
    if fade.soft > 0.0 {
        let at = (in.position.xy - fade.area.xy) / max(fade.area.zw, vec2(1.0));
        let way = clamp((at.x + at.y) * 0.5, 0.0, 1.0);
        let front = fade.gone * (1.0 + fade.soft) - fade.soft;
        a = smoothstep(front, front + fade.soft, way);
    }
    return vec4(c * a, a);
}
