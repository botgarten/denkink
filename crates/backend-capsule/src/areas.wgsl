// What is inside of a line, and hatching. Appended to theme.wgsl. Edges are smooth because every corner
// can be pushed outward by some pixels, whatever the zoom.

struct AreaCamera {
    linear: vec4<f32>,
    center_hi: vec2<f32>,
    center_lo: vec2<f32>,
    size: vec2<f32>,
    zero: vec2<u32>,
    // x: colors are for dark paper.
    mode: vec4<u32>,
}

@group(0) @binding(0) var<uniform> area_camera: AreaCamera;

struct AreaCorner {
    @location(0) at: vec2<f32>,     // from the origin
    @location(1) outward: vec2<f32>,
    @location(2) shape: vec2<f32>,  // which side of a line, and half its width. 0: a face and its edge
    @location(3) origin: vec2<f32>,
    @location(4) color: vec4<f32>,
}

struct AreaShown {
    @builtin(position) position: vec4<f32>,
    @location(0) aside: f32,        // px from the middle of the line
    @location(1) radius: f32,
    @location(2) color: vec4<f32>,
}

fn area_kept(v: vec2<f32>) -> vec2<f32> {
    return bitcast<vec2<f32>>(bitcast<vec2<u32>>(v) ^ area_camera.zero);
}

@vertex
fn vs_area(c: AreaCorner) -> AreaShown {
    let linear = mat2x2(area_camera.linear.xy, area_camera.linear.zw);
    let scale = length(area_camera.linear.xy);
    let from_center = area_kept(area_kept(c.origin - area_camera.center_hi) - area_camera.center_lo);
    let radius = select(0.5, c.shape.y * scale, c.shape.y > 0.0);
    let aside = c.shape.x * (radius + 0.5);
    let px = linear * area_kept(from_center + c.at) + area_camera.size * 0.5
        + linear * c.outward / scale * aside;
    var out: AreaShown;
    out.position = vec4(px / area_camera.size * vec2(2.0, -2.0) + vec2(-1.0, 1.0), 0.0, 1.0);
    out.aside = aside;
    out.radius = radius;
    out.color = c.color;
    if area_camera.mode.x == 1u { out.color = vec4(on_dark(c.color.rgb), c.color.a); }
    return out;
}

@fragment
fn fs_area(in: AreaShown) -> @location(0) vec4<f32> {
    let d = abs(in.aside);
    let c = clamp(min(in.radius, d + 0.5) - max(-in.radius, d - 0.5), 0.0, 1.0) * in.color.a;
    return vec4(in.color.rgb * c, c);
}
