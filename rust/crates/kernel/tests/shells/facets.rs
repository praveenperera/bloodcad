//! Tall facets of rounded corners, which a wall may not twist

use std::f64::consts::PI;

use bloodcad_kernel::trig::{atan2, cos, hypot, sin_cos, tan};
use bloodcad_kernel::{
    Affine, Loop, ORIGIN, Profile, RectanglePosition, RingOptions, Solid, V3, extrude, sphere, v3,
};

use super::support::{STANDARD, faces_at, sound, stood};

/// A block with rounded upright edges
fn soft_block(width: f64, depth: f64, radius: f64, height: f64) -> Solid {
    let outline = Loop::rounded_rectangle(width, depth, radius, RectanglePosition::default());
    let outline = Profile::new(outline.unwrap()).unwrap();
    extrude(&outline, height, STANDARD).unwrap()
}

/// The solid with a round at the edge that goes through a place
fn round(s: &Solid, place: V3, radius: f64) -> Solid {
    let edge = s.edges_at(&[place]).unwrap();
    s.fillet(&edge, radius, STANDARD).unwrap()
}

/// The upright edges of a part at (`x`, `y`) and its mirror images
struct Corners {
    x: f64,
    y: f64,
    radius: f64,
    /// How many even facets each of them has
    facets: u32,
}

impl Corners {
    /// How many tall facets there are, and how far they are from the planes of even ones
    fn facets(&self, s: &Solid) -> (usize, f64) {
        let step = 0.5 * PI / f64::from(self.facets);
        let (mut count, mut worst) = (0, 0.0_f64);
        for t in s.triangles() {
            let c = s
                .triangle(t)
                .map(|p| v3(p.x.abs() - self.x, p.y.abs() - self.y, p.z));
            let is_off =
                |p: &V3| (hypot(p.x, p.y) - self.radius).abs() > 0.02 || p.x < -1e-6 || p.y < -1e-6;
            let high = c.iter().fold(f64::MIN, |z, p| z.max(p.z));
            let low = c.iter().fold(f64::MAX, |z, p| z.min(p.z));
            if c.iter().any(is_off) || high - low < 1.0 {
                continue;
            }
            count += 1;
            let middle = c[0] + c[1] + c[2];
            let turn = ((atan2(middle.y, middle.x) / step).floor() + 0.5) * step;
            let (across, along) = sin_cos(turn);
            let far = self.radius * cos(0.5 * step);
            for p in c {
                worst = worst.max((p.x * along + p.y * across - far).abs());
            }
        }
        (count, worst)
    }
}

/// A Boolean may merge what is closer than this
const SPECK: f64 = 2e-5;

#[test]
fn stay_flat_under_a_dome() {
    let options = RingOptions {
        at: v3(0.0, 0.0, -110.0),
        ..RingOptions::default()
    };
    let upright = soft_block(90.0, 60.0, 12.0, 50.0);
    let domed = upright.intersect(&sphere(150.0, options).unwrap()).unwrap();
    let rim = (150.0_f64 * 150.0 - 30.0 * 30.0).sqrt() - 110.0;
    let part = round(&domed, v3(0.0, -30.0, rim), 6.0);
    let made = sound(part.shell(&faces_at(&part, &[ORIGIN]), 2.0, STANDARD));
    let corners = Corners {
        x: 33.0,
        y: 18.0,
        radius: 10.0,
        facets: 20,
    };
    let (count, off) = corners.facets(&made);
    assert!(count > 160 && off < SPECK, "{count} {off}");
}

#[test]
fn stay_flat_under_a_sloped_top_with_a_round() {
    let above = Affine::shift(v3(-50.0, -50.0, 0.0))
        .then(Affine::turn_x(17.0))
        .then(Affine::shift(v3(0.0, 0.0, 20.0)));
    let above = stood(100.0, 100.0, 40.0).moved(above).unwrap();
    let sloped = soft_block(40.0, 30.0, 8.0, 30.0).cut(&above).unwrap();
    let low = 20.0 - 15.0 * tan(17.0_f64.to_radians());
    let part = round(&sloped, v3(0.0, -15.0, low), 2.0);
    let open = faces_at(&part, &[ORIGIN]);
    let made = [
        (part.shell_around(&open, 2.0, STANDARD), 10.0),
        (part.shell(&open, 2.0, STANDARD), 6.0),
    ];
    for (made, radius) in made {
        let corners = Corners {
            x: 12.0,
            y: 7.0,
            radius,
            facets: 16,
        };
        let (count, off) = corners.facets(&sound(made));
        assert!(count > 100 && off < SPECK, "{radius}: {count} {off}");
    }
}
