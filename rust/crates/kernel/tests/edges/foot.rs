//! The round at the foot of a stem on a bar, integrated over the path of its ball

use std::f64::consts::TAU;

use bloodcad_kernel::trig::{atan2, cos, sin};
use bloodcad_kernel::{V3, v3};

/// The center of a ball that touches a bar around x and a stem along z that it carries
fn ball_at(bar: f64, stem: f64, r: f64, phi: f64) -> V3 {
    let y = (stem + r) * sin(phi);
    let z = -((bar + r) * (bar + r) - y * y).sqrt();
    v3((stem + r) * cos(phi), y, z)
}

/// How far a ray runs until it hits a circle around the origin
fn first_hit([x, y]: [f64; 2], [dx, dy]: [f64; 2], radius: f64) -> f64 {
    let a = dx * dx + dy * dy;
    let b = x * dx + y * dy;
    let under = b * b - a * (x * x + y * y - radius * radius);
    if under < 0.0 || a < 1e-12 {
        1e9
    } else {
        (-b - under.sqrt()) / a
    }
}

/// The volume that a ball of radius `r` leaves between a bar around x and a stem along z,
/// integrated over the path of the ball without any facet
///
/// In the plane square to the path, rays from the center of the ball run on until they hit the bar
/// or the stem
pub(crate) fn round_at_crossing(bar: f64, stem: f64, r: f64) -> f64 {
    let (around, rays) = (360, 400);
    let step = TAU / f64::from(around);
    let mut total = 0.0;
    for i in 0..around {
        let phi = f64::from(i) * step;
        let at = |more: f64| ball_at(bar, stem, r, phi + more);
        let c = at(0.0);
        let speed = (at(1e-3) - at(-1e-3)) * 500.0;
        let bend = (at(1e-3) + at(-1e-3) - c * 2.0) * 1e6;
        let way = speed.unit();
        // how the unit direction of the path changes
        let turn = (bend - way * bend.dot(way)) * (1.0 / speed.len());
        let a = v3(0.0, -c.y, -c.z).unit();
        let b = v3(-c.x, -c.y, 0.0).unit();
        let angle = atan2(a.cross(b).len(), a.dot(b));
        for k in 0..rays {
            let t = (f64::from(k) + 0.5) / f64::from(rays);
            let d = (a * sin((1.0 - t) * angle) + b * sin(t * angle)) * (1.0 / sin(angle));
            let far =
                first_hit([c.y, c.z], [d.y, d.z], bar).min(first_hit([c.x, c.y], [d.x, d.y], stem));
            let slice = speed.len() * (far * far - r * r) / 2.0
                - d.dot(turn) * (far * far * far - r * r * r) / 3.0;
            total += slice * step * angle / f64::from(rays);
        }
    }
    total
}
