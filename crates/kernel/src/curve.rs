//! The edges of a sketch: lines, arcs of circles and ellipses, and cubic Beziers, kept exact until
//! a solid is made

mod arcs;
mod meet;
mod nearest;

use std::f64::consts::{PI, TAU};

use crate::affine::Affine2;
use crate::bounds::Bounds2;
use crate::error::{ShapeError, ShapeErrorKind};
use crate::tolerance::{REACH, Tolerance, longest_reach, whole_steps};
use crate::trig::{acos, atan2, hypot, sin, sin_cos};
use crate::vector::{V2, v2};

pub(crate) use meet::MEET;
pub use meet::Shared;
pub use nearest::OnCurve;

/// One edge of a sketch, kept exact until a solid is made
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Curve {
    /// A straight line
    #[expect(missing_docs, reason = "both ends")]
    Line { from: V2, to: V2 },
    /// Part of a circle or ellipse: `center + u cos t + v sin t`, from `start` through `sweep`
    /// radians
    #[expect(missing_docs, reason = "the formula above has them")]
    Arc {
        from: V2,
        to: V2,
        center: V2,
        u: V2,
        v: V2,
        start: f64,
        sweep: f64,
    },
    /// Cubic Bezier that leaves towards `a` and arrives from `b`
    #[expect(missing_docs, reason = "both ends and the two control points")]
    Bezier { from: V2, a: V2, b: V2, to: V2 },
}

/// What a curve looks like
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[expect(missing_docs, reason = "the names say it")]
pub enum CurveKind {
    Line,
    Circle,
    Ellipse,
    Bezier,
}

/// Weights and places of a five point Gauss rule on 0 to 1
pub(crate) const GAUSS: [(f64, f64); 5] = [
    (0.5, 0.284_444_444_444_444_44),
    (0.230_765_344_947_158_45, 0.239_314_335_249_683_24),
    (0.769_234_655_052_841_5, 0.239_314_335_249_683_24),
    (0.046_910_077_030_668, 0.118_463_442_528_094_54),
    (0.953_089_922_969_332, 0.118_463_442_528_094_54),
];

impl Curve {
    /// Where the curve starts
    pub fn from_point(self) -> V2 {
        match self {
            Self::Line { from, .. } | Self::Arc { from, .. } | Self::Bezier { from, .. } => from,
        }
    }

    /// Where the curve ends
    pub fn to_point(self) -> V2 {
        match self {
            Self::Line { to, .. } | Self::Arc { to, .. } | Self::Bezier { to, .. } => to,
        }
    }

    /// What the curve looks like
    pub fn kind(self) -> CurveKind {
        match self {
            Self::Line { .. } => CurveKind::Line,
            Self::Arc { u, v, .. } if is_round(u, v) => CurveKind::Circle,
            Self::Arc { .. } => CurveKind::Ellipse,
            Self::Bezier { .. } => CurveKind::Bezier,
        }
    }

    pub(crate) fn is_line(self) -> bool {
        matches!(self, Self::Line { .. })
    }

    /// The same curve in the other direction
    #[must_use]
    pub fn reversed(self) -> Self {
        match self {
            Self::Line { from, to } => Self::Line { from: to, to: from },
            Self::Arc {
                from,
                to,
                center,
                u,
                v,
                start,
                sweep,
            } => Self::Arc {
                from: to,
                to: from,
                center,
                u,
                v,
                start: start + sweep,
                sweep: -sweep,
            },
            Self::Bezier { from, a, b, to } => Self::Bezier {
                from: to,
                a: b,
                b: a,
                to: from,
            },
        }
    }

    /// The point at `t` from 0 to 1. Both ends return the stored points
    pub fn at(self, t: f64) -> V2 {
        if t <= 0.0 {
            self.from_point()
        } else if t >= 1.0 {
            self.to_point()
        } else {
            self.raw(t)
        }
    }

    /// The point at `t` by the formula, also at both ends and beyond them
    pub(crate) fn raw(self, t: f64) -> V2 {
        match self {
            Self::Line { from, to } => from + (to - from) * t,
            Self::Arc {
                center,
                u,
                v,
                start,
                sweep,
                ..
            } => {
                let (s, k) = sin_cos(start + sweep * t);
                center + u * k + v * s
            }
            Self::Bezier { from, a, b, to } => blossom([from, a, b, to], t, t, t),
        }
    }

    /// First derivative by `t`
    pub(crate) fn velocity(self, t: f64) -> V2 {
        match self {
            Self::Line { from, to } => to - from,
            Self::Arc {
                u, v, start, sweep, ..
            } => {
                let (s, k) = sin_cos(start + sweep * t);
                (v * k - u * s) * sweep
            }
            Self::Bezier { from, a, b, to } => {
                let p = (a - from) * ((1.0 - t) * (1.0 - t));
                let q = (b - a) * (2.0 * t * (1.0 - t));
                (p + q + (to - b) * (t * t)) * 3.0
            }
        }
    }

    /// Second derivative by `t`
    pub(crate) fn bend(self, t: f64) -> V2 {
        match self {
            Self::Line { .. } => v2(0.0, 0.0),
            Self::Arc {
                u, v, start, sweep, ..
            } => {
                let (s, k) = sin_cos(start + sweep * t);
                (u * k + v * s) * (-sweep * sweep)
            }
            Self::Bezier { from, a, b, to } => {
                let p = (b - a * 2.0 + from) * (1.0 - t);
                (p + (to - b * 2.0 + a) * t) * 6.0
            }
        }
    }

    /// Unit direction of travel at `t`
    pub fn heading(self, t: f64) -> V2 {
        let d = self.velocity(t);
        if d.len() > 1e-12 {
            return d * (1.0 / d.len());
        }
        // a Bezier stands still where control points coincide, so look a little further along
        let step = if t < 0.5 {
            self.raw(t + 1e-4) - self.raw(t)
        } else {
            self.raw(t) - self.raw(t - 1e-4)
        };
        if step.len() > 0.0 {
            step * (1.0 / step.len())
        } else {
            v2(1.0, 0.0)
        }
    }

    /// How fast the heading turns to the left at `t`, in radians per mm
    pub(crate) fn curvature(self, t: f64) -> f64 {
        let v = self.velocity(t);
        let n = v.len();
        if n > 1e-12 {
            v.cross(self.bend(t)) / (n * n * n)
        } else {
            0.0
        }
    }

    /// The piece between two places on the curve. `t0` has to lie before `t1`
    pub fn trimmed(self, t0: f64, t1: f64) -> Result<Self, ShapeError> {
        if t0 >= 0.0 && t0 < t1 && t1 <= 1.0 {
            Ok(self.piece(t0, t1))
        } else {
            Err(ShapeErrorKind::Degenerate.into())
        }
    }

    pub(crate) fn piece(self, t0: f64, t1: f64) -> Self {
        if t0 <= 0.0 && t1 >= 1.0 {
            return self;
        }
        let from = self.at(t0);
        let to = self.at(t1);
        match self {
            Self::Line { .. } => Self::Line { from, to },
            Self::Arc {
                center,
                u,
                v,
                start,
                sweep,
                ..
            } => Self::Arc {
                from,
                to,
                center,
                u,
                v,
                start: start + sweep * t0,
                sweep: sweep * (t1 - t0),
            },
            Self::Bezier {
                from: f,
                a,
                b,
                to: t,
            } => {
                let poles = [f, a, b, t];
                Self::Bezier {
                    from,
                    a: blossom(poles, t0, t0, t1),
                    b: blossom(poles, t0, t1, t1),
                    to,
                }
            }
        }
    }

    /// Cuts the curve at the given places, in any order. Places at or beyond the ends are ignored
    pub fn split(self, places: &[f64]) -> Vec<Self> {
        let mut cuts = places.to_vec();
        cuts.sort_by(by_place);
        let mut out = Vec::with_capacity(cuts.len() + 1);
        let mut last = 0.0;
        for t in cuts {
            if t > last + 1e-12 && t < 1.0 - 1e-12 {
                out.push(self.piece(last, t));
                last = t;
            }
        }
        out.push(self.piece(last, 1.0));
        out
    }

    /// The curve if all of its numbers are within [`REACH`], also those that no point of it shows,
    /// such as the center of an arc
    pub(crate) fn if_in_reach(self) -> Option<Self> {
        let is_in_reach = match self {
            Self::Line { from, to } => from.is_in_reach() && to.is_in_reach(),
            Self::Arc {
                from,
                to,
                center,
                u,
                v,
                start,
                ..
            } => [from, to, center, u, v].iter().all(|p| p.is_in_reach()) && start.abs() <= REACH,
            Self::Bezier { from, a, b, to } => [from, a, b, to].iter().all(|p| p.is_in_reach()),
        };
        is_in_reach.then_some(self)
    }

    /// Moves, turns, mirrors or stretches the curve
    pub(crate) fn moved(self, m: Affine2) -> Self {
        match self {
            Self::Line { from, to } => Self::Line {
                from: m.point(from),
                to: m.point(to),
            },
            Self::Arc {
                from,
                to,
                center,
                u,
                v,
                start,
                sweep,
            } => Self::Arc {
                from: m.point(from),
                to: m.point(to),
                center: m.point(center),
                u: m.vector(u),
                v: m.vector(v),
                start,
                sweep,
            },
            Self::Bezier { from, a, b, to } => Self::Bezier {
                from: m.point(from),
                a: m.point(a),
                b: m.point(b),
                to: m.point(to),
            },
        }
    }

    /// The same curve with its ends moved by next to nothing, so that it meets its neighbors
    /// exactly
    pub(crate) fn pinned(self, from: V2, to: V2) -> Self {
        match self {
            Self::Line { .. } => Self::Line { from, to },
            Self::Arc {
                center,
                u,
                v,
                start,
                sweep,
                ..
            } => Self::Arc {
                from,
                to,
                center,
                u,
                v,
                start,
                sweep,
            },
            Self::Bezier {
                from: f,
                a,
                b,
                to: t,
            } => Self::Bezier {
                from,
                a: a + (from - f),
                b: b + (to - t),
                to,
            },
        }
    }

    /// Twice the area between the curve and the origin, by Green's theorem
    pub(crate) fn swept(self) -> f64 {
        match self {
            Self::Line { from, to } => from.cross(to),
            Self::Arc {
                from,
                to,
                u,
                v,
                sweep,
                ..
            } => from.cross(to) + u.cross(v) * (sweep - sin(sweep)),
            Self::Bezier { from, a, b, to } => {
                (6.0 * from.cross(a)
                    + 3.0 * from.cross(b)
                    + from.cross(to)
                    + 3.0 * a.cross(b)
                    + 3.0 * a.cross(to)
                    + 6.0 * b.cross(to))
                    / 10.0
            }
        }
    }

    /// Length between two places on the curve
    pub(crate) fn length_between(self, t0: f64, t1: f64) -> f64 {
        if matches!(self.kind(), CurveKind::Line | CurveKind::Circle) {
            return self.velocity(0.5).len() * (t1 - t0);
        }
        let steps = 64;
        let h = (t1 - t0) / f64::from(steps);
        let mut sum = 0.0;
        for i in 0..steps {
            for (place, weight) in GAUSS {
                sum += weight * self.velocity(t0 + (f64::from(i) + place) * h).len();
            }
        }
        sum * h
    }

    /// Length in mm
    pub fn length(self) -> f64 {
        self.length_between(0.0, 1.0)
    }

    /// Places strictly inside the curve where it runs at a right angle to `n`
    fn turning_places(self, n: V2) -> Vec<f64> {
        let mut found = match self {
            Self::Line { .. } => Vec::new(),
            Self::Arc {
                u, v, start, sweep, ..
            } => {
                let first = atan2(v.dot(n), u.dot(n));
                let mut found = arc_places(start, sweep, first);
                found.extend(arc_places(start, sweep, first + PI));
                found
            }
            Self::Bezier { from, a, b, to } => {
                let p = (a - from).dot(n);
                let q = (b - a).dot(n);
                let r = (to - b).dot(n);
                quadratic_zeros(p, 2.0 * (q - p), p - 2.0 * q + r)
            }
        };
        found.retain(|&t| t > 0.0 && t < 1.0);
        found
    }

    /// The smallest box that holds the curve
    pub fn bounds(self) -> Bounds2 {
        let ends = Bounds2::around(self.from_point()).with(self.to_point());
        let across = self
            .turning_places(v2(1.0, 0.0))
            .into_iter()
            .chain(self.turning_places(v2(0.0, 1.0)));
        across.fold(ends, |b, t| b.with(self.raw(t)))
    }

    /// Facets that keep the curve within the tolerance
    pub(crate) fn facets(self, tolerance: Tolerance) -> usize {
        match self {
            Self::Line { .. } => 1,
            // `u` and `v` need not be the axes of the ellipse, so either may be shorter than its
            // radius
            Self::Arc { u, v, sweep, .. } => {
                tolerance.facets(longest_reach(u.dot(u), v.dot(v), u.dot(v)), sweep.abs())
            }
            Self::Bezier { .. } => self.even_facets(tolerance),
        }
    }

    /// Facets of equal steps along `t` for a curve with changing curvature
    fn even_facets(self, tolerance: Tolerance) -> usize {
        let mut most: f64 = 1.0;
        for i in 0..=32 {
            let t = f64::from(i) / 32.0;
            let v = self.velocity(t);
            let a = self.bend(t);
            // the gap of a chord over a step h is at most h² |a| / 8
            most = most.max((a.len() / (8.0 * tolerance.chord)).sqrt());
            // the turn per facet matters only for facets that anyone can see
            let speed = v.len();
            if speed > 1e-12 {
                let rate = v.cross(a).abs() / (speed * speed);
                most = most.max((rate / tolerance.step).min(speed / tolerance.chord));
            }
        }
        whole_steps((most - 1e-9).ceil())
    }

    /// Places where the curve passes the line through `o` along the unit vector `d`
    pub(crate) fn passes(self, o: V2, d: V2) -> Vec<f64> {
        match self {
            Self::Line { from, to } => {
                let a = d.cross(from - o);
                let b = d.cross(to - o);
                if (a > 0.0) == (b > 0.0) {
                    Vec::new()
                } else {
                    vec![a / (a - b)]
                }
            }
            Self::Arc {
                center,
                u,
                v,
                start,
                sweep,
                ..
            } => {
                let k = d.cross(center - o);
                let a = d.cross(u);
                let b = d.cross(v);
                let r = hypot(a, b);
                if k.abs() >= r {
                    return Vec::new();
                }
                let middle = atan2(b, a);
                let half = acos(-k / r);
                let mut out = arc_places(start, sweep, middle + half);
                out.extend(arc_places(start, sweep, middle - half));
                out
            }
            Self::Bezier { .. } => {
                // between two turning places the distance to the line only rises or only falls
                let mut stops = self.turning_places(d.left());
                stops.extend([0.0, 1.0]);
                stops.sort_by(by_place);
                let is_left = |t: f64| d.cross(self.raw(t) - o) > 0.0;
                let mut out = Vec::new();
                for w in stops.windows(2) {
                    let (mut low, mut high) = (w[0], w[1]);
                    let up = is_left(high);
                    if is_left(low) == up {
                        continue;
                    }
                    for _ in 0..60 {
                        let mid = 0.5 * (low + high);
                        if is_left(mid) == up {
                            high = mid;
                        } else {
                            low = mid;
                        }
                    }
                    out.push(0.5 * (low + high));
                }
                out
            }
        }
    }

    /// Whether an arc turns clockwise. A line does not turn, and a Bezier can do both
    pub(crate) fn turns_right(self) -> bool {
        match self {
            Self::Arc { u, v, sweep, .. } => u.cross(v) * sweep < 0.0,
            Self::Line { .. } | Self::Bezier { .. } => false,
        }
    }
}

/// Whether two half axes describe a circle
pub(crate) fn is_round(u: V2, v: V2) -> bool {
    let r = u.len();
    (v.len() - r).abs() <= 1e-9 * r && u.dot(v).abs() <= 1e-9 * r * r
}

/// The three-way blend of the control points of a Bezier. With three equal numbers it is the point
/// there
fn blossom([from, a, b, to]: [V2; 4], r: f64, s: f64, t: f64) -> V2 {
    let p = blend(from, a, r);
    let q = blend(a, b, r);
    let w = blend(b, to, r);
    blend(blend(p, q, s), blend(q, w, s), t)
}

pub(crate) fn blend(a: V2, b: V2, t: f64) -> V2 {
    a * (1.0 - t) + b * t
}

/// The places where `a + b t + c t²` is zero
pub(crate) fn quadratic_zeros(a: f64, b: f64, c: f64) -> Vec<f64> {
    if c.abs() <= 1e-14 * (a.abs() + b.abs()) {
        return if b == 0.0 { Vec::new() } else { vec![-a / b] };
    }
    let d = b * b - 4.0 * a * c;
    if d < 0.0 {
        return Vec::new();
    }
    // adding numbers of the same sign keeps the small root accurate
    let q = -0.5 * (b + if b >= 0.0 { d.sqrt() } else { -d.sqrt() });
    if q == 0.0 {
        vec![0.0]
    } else {
        vec![q / c, a / q]
    }
}

/// Where an arc passes an angle, as places from 0 to 1
pub(crate) fn arc_places(start: f64, sweep: f64, angle: f64) -> Vec<f64> {
    // the way from the start in the direction of travel, below one turn
    let way = if sweep >= 0.0 {
        (angle - start).rem_euclid(TAU)
    } else {
        (start - angle).rem_euclid(TAU)
    };
    let total = sweep.abs();
    let mut out = Vec::new();
    if way <= total {
        out.push(way / total);
    }
    // rounding can put the start itself just short of a full turn
    if TAU - way < 1e-9 {
        out.push((way - TAU) / total);
    }
    if way < 1e-9 && TAU - total < 1e-9 {
        out.push(1.0);
    }
    out
}

/// Orders places along a curve, where none is NaN
pub(crate) fn by_place(a: &f64, b: &f64) -> std::cmp::Ordering {
    a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal)
}

#[cfg(test)]
mod tests;
