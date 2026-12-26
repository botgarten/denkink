// The way between two views that have no way in common: the old picture rushes past, and the new one comes to rest.
// Appended to theme.wgsl.

struct Warp {
    size: vec2<f32>,
    // 1 into the depth, -1 out of it, 0 nothing moves and one picture only gives way to the other.
    way: f32,
    // How much of the way is done, 0 to 1.
    at: f32,
    // How fast it goes, 0 to 1.
    speed: f32,
    dark: u32,
    // Pixels per point.
    scale: f32,
}

@group(0) @binding(0) var old_page: texture_2d_array<f32>;
@group(0) @binding(1) var old_sampler: sampler;
@group(1) @binding(0) var new_page: texture_2d_array<f32>;
@group(1) @binding(1) var new_sampler: sampler;
@group(2) @binding(0) var<uniform> warp: Warp;

// How many times what is seen doubles on the way.
const DOUBLES = 4.5;
// Over how many doublings a point is drawn out at full speed.
const BLUR = 1.1;
const TAPS = 20.0;
// The same where both are seen.
const TAPS_BOTH = 11.0;
const RAYS = 150.0;
const TURN = 6.2831853;

struct WarpOut {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

@vertex
fn vs_warp(@builtin(vertex_index) corner: u32) -> WarpOut {
    var out: WarpOut;
    out.uv = vec2(f32(corner & 1u), f32(corner >> 1u));
    out.position = vec4(out.uv * vec2(2.0, -2.0) + vec2(-1.0, 1.0), 0.0, 1.0);
    return out;
}

fn warp_paper() -> vec3<f32> {
    return select(vec3(1.0), PAPER, warp.dark == 1u);
}

fn chance(p: vec2<f32>) -> f32 {
    let q = fract(p * vec2(0.1031, 0.1030));
    let r = q + dot(q, q.yx + 33.33);
    return fract((r.x + r.y) * r.x);
}

// Neighbors differ evenly from each other, so what is drawn out looks smooth and not like sand.
fn even(px: vec2<f32>) -> f32 {
    return fract(52.9829189 * fract(dot(px, vec2(0.06711056, 0.00583715))));
}

// Beside a picture its edge goes on, away from the middle, like everything else that is drawn out here.
fn within(uv: vec2<f32>) -> vec2<f32> {
    let away = uv - 0.5;
    let beyond = max(abs(away.x), abs(away.y)) * 2.0;
    return 0.5 + away / max(beyond, 1.0);
}

fn picture(second: bool, uv: vec2<f32>) -> vec3<f32> {
    if second { return textureSampleLevel(new_page, new_sampler, uv, 0, 0.0).rgb; }
    return textureSampleLevel(old_page, old_sampler, uv, 0, 0.0).rgb;
}

// A picture that is `zoom` times as large as it is, drawn out along the way over so many doublings.
fn rushing(second: bool, uv: vec2<f32>, zoom: f32, out: f32, jitter: f32, most: f32) -> vec3<f32> {
    if out < 0.004 { return picture(second, within((uv - 0.5) / zoom + 0.5)); }
    let paper = warp_paper();
    let taps = clamp(ceil(out * 110.0), 5.0, most);
    var sum = vec3(0.0);
    var all = 0.0;
    for (var i = 0.0; i < taps; i += 1.0) {
        let part = (i + jitter) / taps - 0.5;
        let c = picture(second, within((uv - 0.5) / (zoom * exp2(part * out)) + 0.5));
        // Thin lines would get lost between so much paper.
        let ink = abs(c - paper);
        let w = 0.2 + max(max(ink.r, ink.g), ink.b);
        sum += c * w;
        all += w;
    }
    return sum / all;
}

// Fine lines that rush by, also where nothing is drawn. How strong they are.
fn rays(p: vec2<f32>, half: f32) -> f32 {
    let r = length(p);
    let turn = (atan2(p.y, p.x) / TURN + 0.5) * RAYS;
    let ray = floor(turn);
    let own = chance(vec2(ray, 7.0));
    if own > 0.4 { return 0.0; }
    let other = chance(vec2(ray, 31.0));
    let far = r / half;
    // It is as wide as a line of a pen when it leaves the window.
    let away = abs(fract(turn) - 0.2 - 0.6 * other) / RAYS * TURN * r;
    let line = clamp(warp.scale * (0.2 + 0.7 * far) + 0.5 - away, 0.0, 1.0);
    // They fly outwards into the depth, and are drawn into the middle on the way out.
    let flown = warp.way * warp.at * DOUBLES * (0.5 + other);
    var along = fract(log2(max(far, 0.001)) * 0.45 - flown + other * 5.0);
    if warp.way < 0.0 { along = 1.0 - along; }
    let head = smoothstep(0.35, 0.85, along) * (1.0 - smoothstep(0.93, 1.0, along));
    return line * head * smoothstep(0.12, 0.6, far) * (0.5 + own);
}

// How much of the inner picture is seen here: it is in an opening with a soft edge, which has grown beyond the view before
// the picture fills it, so no straight edge is ever seen.
fn inside(uv: vec2<f32>, zoom: f32) -> f32 {
    let wide = zoom * mix(1.0, 2.7, smoothstep(0.08, 0.7, zoom));
    // 1 in the corners of the view.
    let away = length(uv - 0.5) * 1.41421356;
    return 1.0 - smoothstep(0.45 * wide, wide, away);
}

// Both pictures. The view that is deeper lies small in the middle of the other one. On the way into the depth it grows out
// of there, while what was seen rushes past on all sides. On the way out, what was seen becomes a point in the middle,
// and the other one closes around it.
fn both(in: WarpOut) -> vec3<f32> {
    let jitter = even(floor(in.position.xy));
    if warp.way == 0.0 {
        // Where nothing moves, there is nothing else to see than that one gives way.
        return mix(picture(false, in.uv), picture(true, in.uv), warp.at);
    }
    let deeper = warp.way > 0.0;
    // How far it is from the view above to the one that is deeper.
    let depth = select(1.0 - warp.at, warp.at, deeper);
    let outer = exp2(depth * DOUBLES);
    let inner = exp2((depth - 1.0) * DOUBLES);
    // A small dot from the start would be a hole in the picture.
    let there = smoothstep(0.06, 0.3, depth);
    let share = inside(in.uv, inner) * there;
    let out = BLUR * warp.speed;
    let most = select(TAPS, TAPS_BOTH, share > 0.0 && share < 1.0);
    var c = vec3(0.0);
    if share < 1.0 { c += rushing(!deeper, in.uv, outer, out, jitter, most) * (1.0 - share); }
    // What is far away does not rush.
    if share > 0.0 { c += rushing(deeper, in.uv, inner, out * 0.45, jitter, most) * share; }
    return c;
}

// With the lines on top.
fn with_rays(picture: vec3<f32>, uv: vec2<f32>) -> vec4<f32> {
    var c = picture;
    let px = uv * warp.size;
    let shine = warp.speed * abs(warp.way);
    if shine > 0.01 {
        let dark = warp.dark == 1u;
        let ray = rays(px - warp.size * 0.5, length(warp.size) * 0.5) * shine;
        let ink = select(vec3(0.149, 0.463, 1.0), vec3(0.62, 0.77, 1.0), dark);
        c = mix(c, ink, ray * select(0.45, 0.6, dark));
    }
    return vec4(c, 1.0);
}

@fragment
fn fs_warp(in: WarpOut) -> @location(0) vec4<f32> {
    return with_rays(both(in), in.uv);
}

// What is drawn out has no fine details, so it is computed smaller.
@fragment
fn fs_smear(in: WarpOut) -> @location(0) vec4<f32> {
    return vec4(both(in), 1.0);
}

// `old_page` is what `fs_smear` has painted.
@fragment
fn fs_over(in: WarpOut) -> @location(0) vec4<f32> {
    return with_rays(picture(false, in.uv), in.uv);
}
