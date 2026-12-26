//! The formulas behind implicit shapes

use std::sync::Arc;

use super::graded::Graded;
use super::lattice::{LatticeSurface, LatticeWall, strut_distance};
use super::sweep::SweepPath;
use crate::affine::Affine;
use crate::bounds::Bounds;
use crate::tolerance::REACH;
use crate::trig::hypot;
use crate::vector::{ORIGIN, V3, v3};

/// One step in the making of a shape
#[derive(Debug)]
pub(super) enum Node {
    Ball {
        radius: f64,
    },
    /// A box grown by `round`, which rounds its edges
    Block {
        half: V3,
        round: f64,
    },
    Cylinder {
        radius: f64,
        half: f64,
    },
    /// Its base lies at `-half` and its tip at `half`
    Cone {
        radius: f64,
        half: f64,
    },
    Capsule {
        from: V3,
        to: V3,
        radius: f64,
    },
    Ring {
        radius: f64,
        tube: f64,
    },
    HalfSpace {
        normal: V3,
        height: f64,
    },
    Sweep {
        path: SweepPath,
        profile: Arc<Node>,
    },
    Periodic {
        surface: LatticeSurface,
        period: Graded,
        wall: LatticeWall,
    },
    Struts {
        period: f64,
        radius: Graded,
    },
    /// Joins at `blend` zero, and otherwise fills the corner between the shapes over that width
    Union {
        a: Arc<Node>,
        b: Arc<Node>,
        blend: Graded,
    },
    Intersection {
        a: Arc<Node>,
        b: Arc<Node>,
        blend: f64,
    },
    Not {
        inner: Arc<Node>,
    },
    Offset {
        inner: Arc<Node>,
        by: Graded,
    },
    /// A wall on both sides of the surface
    Onion {
        inner: Arc<Node>,
        half: Graded,
    },
    /// `back` leads from the moved shape to the original, which is `scale` times smaller
    Moved {
        inner: Arc<Node>,
        by: Affine,
        back: Affine,
        scale: f64,
    },
}

impl Node {
    /// Holds every place with a value below `level`, if there is an end to them
    ///
    /// An offset asks for a level above zero. The box of the shape is not enough for that, since
    /// the values at the corners of an intersection fall behind the distance
    pub(super) fn reach(&self, level: f64) -> Option<Bounds> {
        let has_end = level <= REACH;
        if !has_end {
            return None;
        }
        let by = level.max(0.0);
        let around_origin = |half: V3, by: f64| {
            let all = Bounds {
                low: half * -1.0,
                high: half,
            };
            Some(all.grown(by))
        };
        match self {
            &Self::Ball { radius } => around_origin(v3(radius, radius, radius), by),
            &Self::Block { half, round } => around_origin(half, round + by),
            &(Self::Cylinder { radius, half } | Self::Cone { radius, half }) => {
                around_origin(v3(radius, radius, half), by)
            }
            &Self::Capsule { from, to, radius } => Some(Bounds::of(&[from, to]).grown(radius + by)),
            &Self::Ring { radius, tube } => {
                around_origin(v3(radius + tube, radius + tube, tube), by)
            }
            Self::HalfSpace { .. }
            | Self::Periodic { .. }
            | Self::Struts { .. }
            | Self::Not { .. } => None,
            Self::Sweep { path, profile } => {
                let b = profile.reach(level)?;
                let far = hypot(
                    b.low.x.abs().max(b.high.x.abs()),
                    b.low.y.abs().max(b.high.y.abs()),
                );
                Some(path.bounds().grown(hypot(far, by)))
            }
            Self::Union { a, b, blend } => {
                // a blend lowers the value by up to a quarter of its width
                let level = level + blend.high() / 4.0;
                Some(a.reach(level)?.join(b.reach(level)?))
            }
            Self::Intersection { a, b, .. } => match (a.reach(level), b.reach(level)) {
                (Some(p), Some(q)) => Some(Bounds {
                    low: p.low.high(q.low),
                    high: p.high.low(q.high),
                }),
                (p, q) => p.or(q),
            },
            Self::Offset { inner, by } => inner.reach(level + by.high()),
            Self::Onion { inner, half } => inner.reach(level + half.high()),
            Self::Moved {
                inner, by, scale, ..
            } => Some(moved_box(inner.reach(level / scale)?, *by)),
        }
    }

    /// The value at a place
    pub(super) fn at(&self, p: V3) -> f64 {
        match self {
            Self::Ball { radius } => p.len() - radius,
            Self::Block { half, round } => {
                let q = v3(p.x.abs() - half.x, p.y.abs() - half.y, p.z.abs() - half.z);
                q.high(ORIGIN).len() + q.x.max(q.y).max(q.z).min(0.0) - round
            }
            Self::Cylinder { radius, half } => capped(hypot(p.x, p.y) - radius, p.z.abs() - half),
            &Self::Cone { radius, half } => cone_distance(hypot(p.x, p.y), p.z, radius, half),
            &Self::Capsule { from, to, radius } => (p - nearest_on(p, from, to).0).len() - radius,
            Self::Ring { radius, tube } => hypot(hypot(p.x, p.y) - radius, p.z) - tube,
            Self::HalfSpace { normal, height } => p.dot(*normal) - height,
            Self::Sweep { path, profile } => {
                let (at, end) = path.local(p);
                capped(profile.at(at), end)
            }
            Self::Periodic {
                surface,
                period,
                wall,
            } => surface.wall_at(p, period, wall),
            Self::Struts { period, radius } => strut_distance(p, *period) - radius.at(p),
            Self::Union { a, b, blend } => blended_low(a.at(p), b.at(p), blend.at(p)),
            Self::Intersection { a, b, blend } => -blended_low(-a.at(p), -b.at(p), *blend),
            Self::Not { inner } => -inner.at(p),
            Self::Offset { inner, by } => inner.at(p) - by.at(p),
            Self::Onion { inner, half } => inner.at(p).abs() - half.at(p),
            Self::Moved {
                inner, back, scale, ..
            } => inner.at(back.point(p)) * scale,
        }
    }
}

/// The box around all corners of a box after a move
fn moved_box(b: Bounds, by: Affine) -> Bounds {
    let ends = [b.low, b.high];
    (0..8)
        .map(|k| {
            let corner = v3(ends[k & 1].x, ends[k >> 1 & 1].y, ends[k >> 2].z);
            by.point(corner)
        })
        .fold(Bounds::NONE, Bounds::with)
}

/// The nearer value, lowered where both are within `blend` of each other
fn blended_low(a: f64, b: f64, blend: f64) -> f64 {
    let is_blended = blend > 0.0;
    if !is_blended {
        return a.min(b);
    }
    let h = (blend - (a - b).abs()).max(0.0) / blend;
    a.min(b) - h * h * blend / 4.0
}

/// Distance in a half plane where `x` is measured from the side and `y` from the end of a straight
/// body
fn capped(x: f64, y: f64) -> f64 {
    hypot(x.max(0.0), y.max(0.0)) + x.max(y).min(0.0)
}

/// The nearest place on a segment, and how far along it lies from 0 to 1
pub(super) fn nearest_on(p: V3, a: V3, b: V3) -> (V3, f64) {
    let d = b - a;
    let size = d.dot(d);
    let t = if size > 0.0 {
        ((p - a).dot(d) / size).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (a + d * t, t)
}

/// The distance to a cone. `out` is the distance from the axis
fn cone_distance(out: f64, z: f64, radius: f64, half: f64) -> f64 {
    let p = v3(out, 0.0, z);
    let rim = v3(radius, 0.0, -half);
    let base = (p - v3(out.min(radius), 0.0, -half)).len();
    let side = (p - nearest_on(p, rim, v3(0.0, 0.0, half)).0).len();
    let is_within = z > -half && out * 2.0 * half < radius * (half - z);
    if is_within {
        -base.min(side)
    } else {
        base.min(side)
    }
}
