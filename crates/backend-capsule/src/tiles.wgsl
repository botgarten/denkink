// Puts cached tiles on the screen, with the pattern of the paper below what is drawn. Appended to
// theme.wgsl.

struct Quad {
    rect: vec4<f32>,    // px: left, top, width, height
    layer: u32,
    exact: u32,         // 1: one texel per pixel, no filtering. 2: empty paper
}

struct Screen {
    size: vec2<f32>,
    dark: u32,
    pattern: u32,       // 0 none, 1 dots, 2 lines, 3 squares
    // Of the pattern, px: where it begins and how far it is to the next one. In between, a finer one
    // fades in.
    start: vec2<f32>,
    step: f32,
    finer: f32,
    // Half the width of a line, px.
    line: f32,
}

@group(0) @binding(0) var pages: texture_2d_array<f32>;
@group(0) @binding(1) var smooth_sampler: sampler;
@group(1) @binding(0) var<uniform> screen: Screen;
@group(1) @binding(1) var<storage, read> quads: array<Quad>;

struct Out {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) @interpolate(flat) layer: u32,
    @location(2) @interpolate(flat) exact: u32,
}

@vertex
fn vs(@builtin(vertex_index) corner: u32, @builtin(instance_index) i: u32) -> Out {
    let q = quads[i];
    var out: Out;
    out.uv = vec2(f32(corner & 1u), f32(corner >> 1u));
    let px = q.rect.xy + q.rect.zw * out.uv;
    out.position = vec4(px / screen.size * vec2(2.0, -2.0) + vec2(-1.0, 1.0), 0.0, 1.0);
    out.layer = q.layer;
    out.exact = q.exact;
    return out;
}

// How much of a pixel the pattern covers, whose lines are `step` px apart.
fn pattern(px: vec2<f32>, step: f32) -> f32 {
    let away = abs(fract((px - screen.start) / step + 0.5) - 0.5) * step;
    if screen.pattern == 1u {
        return clamp(screen.line * 2.0 + 0.5 - length(away), 0.0, 1.0);
    }
    let lines = clamp(screen.line + 0.5 - away, vec2(0.0), vec2(1.0));
    if screen.pattern == 2u { return lines.y; }
    return max(lines.x, lines.y);
}

fn paper() -> vec3<f32> {
    return select(vec3(1.0), PAPER, screen.dark == 1u);
}

// The alpha of a tile says where something is drawn that looks like paper.
fn on_paper(tile: vec4<f32>, px: vec2<f32>) -> vec4<f32> {
    let ink = tile.rgb;
    if screen.pattern == 0u { return vec4(ink, 0.0); }
    // Only where nothing is drawn.
    let dark = screen.dark == 1u;
    let away = abs(ink - paper());
    let far = max(max(away.r, away.g), away.b) * select(1.0, 1.16, dark);
    let empty = (1.0 - smoothstep(0.0, 0.1, far)) * (1.0 - tile.a);
    if empty <= 0.0 { return vec4(ink, 0.0); }
    var p = pattern(px, screen.step);
    // Lines to write on keep their distance.
    if screen.finer > 0.0 && screen.pattern != 2u {
        p = max(p, pattern(px, screen.step * 0.5) * screen.finer);
    }
    let strength = select(0.17, 0.42, screen.pattern == 1u);
    return vec4(mix(ink, select(vec3(0.0), vec3(0.965), dark), p * empty * strength), 0.0);
}

@fragment
fn fs(in: Out) -> @location(0) vec4<f32> {
    // Alpha 0: translucent strokes on top collect their coverage there.
    if in.exact == 1u {
        let texel = vec2<i32>(in.uv * vec2<f32>(textureDimensions(pages)));
        return on_paper(textureLoad(pages, texel, in.layer, 0), in.position.xy);
    }
    if in.exact == 2u { return on_paper(vec4(paper(), 0.0), in.position.xy); }
    return on_paper(textureSampleLevel(pages, smooth_sampler, in.uv, in.layer, 0.0), in.position.xy);
}
