// Colors on dark paper. Everything is drawn in the colors that it has there: what can be seen through
// would not mix with images otherwise.

const PAPER = vec3<f32>(0.0667, 0.0745, 0.11);

// Light becomes dark and the other way round, while the hue stays. Doing it twice changes nothing.
fn turned(c: vec3<f32>) -> vec3<f32> {
    return c + 1.0 - max(max(c.r, c.g), c.b) - min(min(c.r, c.g), c.b);
}

fn on_dark(c: vec3<f32>) -> vec3<f32> {
    return PAPER + turned(c) * (0.965 - PAPER);
}
