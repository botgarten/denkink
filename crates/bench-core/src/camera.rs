//! Camera paths. Pure functions of the frame index.

use crate::{WORLD_H, WORLD_W};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scenario {
    Static,
    Pan,
    Zoom,
    ZoomedOut,
    Append,
    /// 64x to 4096x at the center of the world. Not part of the comparison of backends.
    ZoomInDeep,
}

impl Scenario {
    pub const ALL: [Scenario; 6] = [
        Self::Static,
        Self::Pan,
        Self::Zoom,
        Self::ZoomedOut,
        Self::Append,
        Self::ZoomInDeep,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Static => "static",
            Self::Pan => "pan",
            Self::Zoom => "zoom",
            Self::ZoomedOut => "zoomed-out",
            Self::Append => "append",
            Self::ZoomInDeep => "zoom-in-deep",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|x| x.name() == s)
    }

    pub fn frames(self) -> usize {
        match self {
            Self::Static | Self::ZoomedOut => 300,
            Self::Pan | Self::Append => 600,
            Self::Zoom => 1200,
            Self::ZoomInDeep => 361,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    /// World point in the middle of the target.
    pub center: [f64; 2],
    pub zoom: f64,
}

impl Camera {
    pub fn world_to_px(&self, w: u32, h: u32) -> [f64; 6] {
        let z = self.zoom;
        [
            z,
            0.0,
            0.0,
            z,
            f64::from(w) / 2.0 - self.center[0] * z,
            f64::from(h) / 2.0 - self.center[1] * z,
        ]
    }

    /// Visible world rectangle `[x0, y0, x1, y1]`.
    pub fn view(&self, w: u32, h: u32) -> [f64; 4] {
        let (hw, hh) = (
            f64::from(w) / 2.0 / self.zoom,
            f64::from(h) / 2.0 / self.zoom,
        );
        [
            self.center[0] - hw,
            self.center[1] - hh,
            self.center[0] + hw,
            self.center[1] + hh,
        ]
    }
}

/// Precomputed camera paths for one target size.
pub struct Cameras {
    pan: Vec<[f64; 2]>,
}

const PAN_ZOOM: f64 = 4.0;
const PAN_PX: f64 = 20.0;

impl Cameras {
    pub fn new(w: u32, h: u32) -> Self {
        // Lissajous curve (3:2) whose view stays inside the world, walked at constant speed.
        let ax = (WORLD_W - f64::from(w) / PAN_ZOOM).max(0.0) / 2.0;
        let ay = (WORLD_H - f64::from(h) / PAN_ZOOM).max(0.0) / 2.0;
        let at = |t: f64| {
            [
                WORLD_W / 2.0 + ax * libm::sin(3.0 * t),
                WORLD_H / 2.0 + ay * libm::sin(2.0 * t),
            ]
        };
        let step = PAN_PX / PAN_ZOOM;
        let n = Scenario::Pan.frames();
        let mut pan = Vec::with_capacity(n);
        let (mut t, mut prev, mut acc) = (0.0, at(0.0), 0.0);
        pan.push(prev);
        while pan.len() < n && ax > 0.0 && ay > 0.0 {
            t += 1e-5;
            let p = at(t);
            acc += libm::hypot(p[0] - prev[0], p[1] - prev[1]);
            prev = p;
            if acc >= step {
                acc -= step;
                pan.push(p);
            }
        }
        pan.resize(n, prev);
        Self { pan }
    }

    pub fn at(&self, scenario: Scenario, frame: usize) -> Camera {
        let mid = [WORLD_W / 2.0, WORLD_H / 2.0];
        match scenario {
            Scenario::Static | Scenario::Append => Camera {
                center: mid,
                zoom: 1.0,
            },
            Scenario::ZoomedOut => Camera {
                center: mid,
                zoom: 1.0 / 16.0,
            },
            Scenario::ZoomInDeep => Camera {
                center: mid,
                zoom: libm::exp2(frame as f64 / 60.0 + 6.0),
            },
            Scenario::Pan => Camera {
                center: self.pan[frame % self.pan.len()],
                zoom: PAN_ZOOM,
            },
            Scenario::Zoom => {
                // 10 doublings up, 10 down, 60 frames each.
                let f = (frame % 1200) as f64;
                let up = if f <= 600.0 { f } else { 1200.0 - f };
                Camera {
                    center: mid,
                    zoom: libm::exp2(up / 60.0 - 4.0),
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zoom_range() {
        let c = Cameras::new(2560, 1600);
        assert_eq!(c.at(Scenario::Zoom, 0).zoom, 1.0 / 16.0);
        assert_eq!(c.at(Scenario::Zoom, 600).zoom, 64.0);
        assert_eq!(c.at(Scenario::Zoom, 660).zoom, 32.0);
    }

    #[test]
    fn pan_speed_and_bounds() {
        let c = Cameras::new(2560, 1600);
        for f in 0..600 {
            let cam = c.at(Scenario::Pan, f);
            let v = cam.view(2560, 1600);
            assert!(
                v[0] >= -1e-6 && v[1] >= -1e-6 && v[2] <= WORLD_W + 1e-6 && v[3] <= WORLD_H + 1e-6
            );
            if f > 0 {
                let p = c.at(Scenario::Pan, f - 1);
                let d = (cam.center[0] - p.center[0]).hypot(cam.center[1] - p.center[1]) * 4.0;
                assert!((d - 20.0).abs() < 0.3, "frame {f}: {d} px");
            }
        }
    }

    #[test]
    fn transform_maps_center_to_center() {
        let cam = Camera {
            center: [100.0, 50.0],
            zoom: 8.0,
        };
        let m = cam.world_to_px(2560, 1600);
        assert_eq!([m[0] * 100.0 + m[4], m[3] * 50.0 + m[5]], [1280.0, 800.0]);
    }
}
