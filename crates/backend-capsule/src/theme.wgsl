// Colors on dark paper. Tiles are always drawn for white paper, and changed on their way to the
// screen. What is drawn directly is changed at once.

const PAPER = vec3<f32>(0.105, 0.11, 0.125);

// Light becomes dark and the other way round, while the hue stays. Doing it twice changes nothing.
fn turned(c: vec3<f32>) -> vec3<f32> {
    return c + 1.0 - max(max(c.r, c.g), c.b) - min(min(c.r, c.g), c.b);
}

fn on_dark(c: vec3<f32>) -> vec3<f32> {
    return PAPER + turned(c) * (0.965 - PAPER);
}

// What has to be in a tile, so that `on_dark` makes it this color.
fn before_dark(c: vec3<f32>) -> vec3<f32> {
    return turned(clamp((c - PAPER) / (0.965 - PAPER), vec3(0.0), vec3(1.0)));
}
