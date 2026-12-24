//! Lines through a solid, which tell where it is open and where something stands in the way

use std::f64::consts::PI;

use bloodcad_kernel::trig::{cos, sin};
use bloodcad_kernel::{Axis, Solid, V3, v3};

/// The directions across an axis and along it, by which a [`Sight`] counts
#[derive(Clone, Copy)]
pub(super) struct Frame {
    through: V3,
    x: V3,
    y: V3,
    z: V3,
}

impl Frame {
    pub(super) fn around(axis: Axis) -> Self {
        let z = axis.direction.vector();
        let far = if z.x.abs() <= z.y.abs() && z.x.abs() <= z.z.abs() {
            v3(1.0, 0.0, 0.0)
        } else if z.y.abs() <= z.z.abs() {
            v3(0.0, 1.0, 0.0)
        } else {
            v3(0.0, 0.0, 1.0)
        };
        let x = far.cross(z).unit();
        Self {
            through: axis.through,
            x,
            y: z.cross(x),
            z,
        }
    }

    /// A place as seen from the axis: x and y across it, and z along it
    pub(super) fn view(self, p: V3) -> V3 {
        let d = p - self.through;
        v3(d.dot(self.x), d.dot(self.y), d.dot(self.z))
    }
}

/// The triangles of a solid that come close to an axis, with their places as [`Frame::view`] has them
pub(super) struct Sight {
    triangles: Vec<[V3; 3]>,
}

/// A place where a line passes the surface, `at` mm from its start, into the material or out of it
#[derive(Clone, Copy)]
pub(super) struct Pass {
    at: f64,
    enters: bool,
}

/// The places where one line passes the surface, in their order
pub(super) struct Passes(Vec<Pass>);

/// Along the axis
const AHEAD: V3 = v3(0.0, 0.0, 1.0);

/// Lines beside each other by this much do not run along the edges that lie in round numbers
pub(super) const ASIDE: V3 = v3(7.31e-5, 3.77e-5, 0.0);

/// A place across the axis
pub(super) fn across(angle: f64, far: f64) -> V3 {
    v3(far * cos(angle), far * sin(angle), 0.0)
}

impl Sight {
    /// The triangles that come closer to the axis than `radius`
    pub(super) fn along(solid: &Solid, frame: Frame, radius: f64) -> Self {
        let near = |t: [V3; 3]| {
            let seen = t.map(|p| frame.view(p));
            let (low, high) = (
                seen[0].low(seen[1]).low(seen[2]),
                seen[0].high(seen[1]).high(seen[2]),
            );
            let is_near =
                low.x <= radius && low.y <= radius && high.x >= -radius && high.y >= -radius;
            is_near.then_some(seen)
        };
        Self {
            triangles: solid.places().filter_map(near).collect(),
        }
    }

    /// Where a line passes the surface. `way` has a length of one
    pub(super) fn passes(&self, from: V3, way: V3) -> Passes {
        let pass = |&[a, b, c]: &[V3; 3]| {
            let (u, v) = (b - a, c - a);
            let n = u.cross(v);
            let slope = n.dot(way);
            if slope.abs() <= 1e-12 * n.len() {
                return None;
            }
            let d = from - a;
            let q = d.cross(way);
            let (i, j) = (-v.dot(q) / slope, u.dot(q) / slope);
            (i >= 0.0 && j >= 0.0 && i + j <= 1.0).then(|| Pass {
                at: -n.dot(d) / slope,
                enters: slope < 0.0,
            })
        };
        let mut out: Vec<Pass> = self.triangles.iter().filter_map(pass).collect();
        out.sort_by(|a, b| a.at.total_cmp(&b.at));
        Passes(out)
    }

    /// Where a line along the axis passes the surface, that starts at this place across it
    pub(super) fn ahead(&self, from: V3) -> Passes {
        self.passes(from, AHEAD)
    }

    /// At how many angles there is material this far from the axis and at this place along it
    pub(super) fn count_at(&self, angles: &[f64], far: f64, along: f64) -> usize {
        let is_there = |&&a: &&f64| self.ahead(across(a, far)).is_filled(along);
        angles.iter().filter(is_there).count()
    }

    /// Whether something stands closer to the axis than `reach` at this place along it, with room all
    /// around it
    pub(super) fn stands_at(&self, along: f64, reach: f64) -> bool {
        (0..6).any(|k| {
            let way = across(0.0371 + f64::from(k) * PI / 6.0, 1.0);
            let from = ASIDE + v3(0.0, 0.0, along);
            self.passes(from, way).stands_between(-reach, reach)
        })
    }
}

impl Passes {
    /// The same line seen from its other end
    pub(super) fn backward(self) -> Self {
        let turned = |p: &Pass| Pass {
            at: -p.at,
            enters: !p.enters,
        };
        Self(self.0.iter().rev().map(turned).collect())
    }

    /// Whether there is material at a place of the line
    fn is_filled(&self, at: f64) -> bool {
        let before = self.0.iter().take_while(|p| p.at < at);
        before.fold(0, |depth, p| depth + if p.enters { 1 } else { -1 }) > 0
    }

    /// How far it is from a place of the line to the next material. `None` when nothing follows
    pub(super) fn free_after(&self, at: f64) -> Option<f64> {
        if self.is_filled(at) {
            return Some(0.0);
        }
        let next = self.0.iter().find(|p| p.at >= at && p.enters)?;
        Some(next.at - at)
    }

    /// Whether something stands between two places of the line, with room on both sides of it
    fn stands_between(&self, from: f64, to: f64) -> bool {
        let mut inside = self.0.iter().filter(|p| p.at > from && p.at < to);
        inside.any(|p| p.enters) && inside.any(|p| !p.enters)
    }
}
