//! The edges of a wire: lines, turns around an axis and cubic Beziers in space

use crate::affine::Affine;
use crate::bounds::Bounds;
use crate::curve::{GAUSS, arc_places, quadratic_zeros};
use crate::plane::Direction;
use crate::tolerance::{Tolerance, whole_steps};
use crate::trig::{acos, atan2, hypot, sin_cos};
use crate::vector::{ORIGIN, V3};

/// One edge in space, kept exact until a solid is made
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SpaceCurve {
    /// A straight line
    #[expect(missing_docs, reason = "both ends")]
    Line { from: V3, to: V3 },
    /// Part of a circle, ellipse or helix: `center + u cos t + v sin t + rise t`, from `start`
    /// through `sweep` radians
    #[expect(missing_docs, reason = "the formula above has them")]
    Turn {
        from: V3,
        to: V3,
        center: V3,
        u: V3,
        v: V3,
        rise: V3,
        start: f64,
        sweep: f64,
    },
    /// Cubic Bezier that leaves towards `a` and arrives from `b`
    #[expect(missing_docs, reason = "both ends and the two control points")]
    Bezier { from: V3, a: V3, b: V3, to: V3 },
}

impl SpaceCurve {
    /// Where the curve starts
    pub fn from_point(self) -> V3 {
        match self {
            Self::Line { from, .. } | Self::Turn { from, .. } | Self::Bezier { from, .. } => from,
        }
    }

    /// Where the curve ends
    pub fn to_point(self) -> V3 {
        match self {
            Self::Line { to, .. } | Self::Turn { to, .. } | Self::Bezier { to, .. } => to,
        }
    }

    pub(crate) fn is_line(self) -> bool {
        matches!(self, Self::Line { .. })
    }

    /// The point at `t` from 0 to 1. Both ends return the stored points
    pub fn at(self, t: f64) -> V3 {
        if t <= 0.0 {
            return self.from_point();
        }
        if t >= 1.0 {
            return self.to_point();
        }
        match self {
            Self::Line { from, to } => from + (to - from) * t,
            Self::Turn {
                center,
                u,
                v,
                rise,
                start,
                sweep,
                ..
            } => {
                let angle = start + sweep * t;
                let (s, k) = sin_cos(angle);
                center + u * k + v * s + rise * angle
            }
            Self::Bezier { from, a, b, to } => {
                let r = 1.0 - t;
                from * (r * r * r)
                    + a * (3.0 * r * r * t)
                    + b * (3.0 * r * t * t)
                    + to * (t * t * t)
            }
        }
    }

    /// First derivative by `t`
    pub(crate) fn velocity(self, t: f64) -> V3 {
        match self {
            Self::Line { from, to } => to - from,
            Self::Turn {
                u,
                v,
                rise,
                start,
                sweep,
                ..
            } => {
                let (s, k) = sin_cos(start + sweep * t);
                (v * k - u * s + rise) * sweep
            }
            Self::Bezier { from, a, b, to } => {
                let r = 1.0 - t;
                (a - from) * (3.0 * r * r) + (b - a) * (6.0 * r * t) + (to - b) * (3.0 * t * t)
            }
        }
    }

    /// Second derivative by `t`
    pub(crate) fn bend(self, t: f64) -> V3 {
        match self {
            Self::Line { .. } => ORIGIN,
            Self::Turn {
                u, v, start, sweep, ..
            } => {
                let (s, k) = sin_cos(start + sweep * t);
                (u * k + v * s) * (-sweep * sweep)
            }
            Self::Bezier { from, a, b, to } => {
                (b - a * 2.0 + from) * (6.0 * (1.0 - t)) + (to - b * 2.0 + a) * (6.0 * t)
            }
        }
    }

    /// Direction of travel at `t`
    pub fn tangent(self, t: f64) -> Direction {
        let v = self.velocity(t);
        // a Bezier stands still where control points coincide, so look a little further along
        let v = if v.len() > 1e-12 {
            v
        } else if t < 0.5 {
            self.at(t + 1e-4) - self.at(t)
        } else {
            self.at(t) - self.at(t - 1e-4)
        };
        Direction::new(v).unwrap_or(Direction::X)
    }

    /// The same curve in the other direction
    #[must_use]
    pub fn reversed(self) -> Self {
        match self {
            Self::Line { from, to } => Self::Line { from: to, to: from },
            Self::Turn {
                from,
                to,
                center,
                u,
                v,
                rise,
                start,
                sweep,
            } => Self::Turn {
                from: to,
                to: from,
                center,
                u,
                v,
                rise,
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

    /// Places strictly inside of the curve where it runs at a right angle to an axis
    fn turning_places(self, along: impl Fn(V3) -> f64) -> Vec<f64> {
        let mut found = match self {
            Self::Line { .. } => Vec::new(),
            Self::Turn {
                u,
                v,
                rise,
                start,
                sweep,
                ..
            } => {
                // it moves by `v cos t - u sin t + rise`, which is a single wave and the rise
                let (u, v, rise) = (along(u), along(v), along(rise));
                let wave = hypot(u, v);
                let stands_still = rise.abs() < wave;
                if stands_still {
                    let (first, away) = (atan2(-u, v), acos(-rise / wave));
                    let mut found = arc_places(start, sweep, first + away);
                    found.extend(arc_places(start, sweep, first - away));
                    found
                } else {
                    Vec::new()
                }
            }
            Self::Bezier { from, a, b, to } => {
                let p = along(a - from);
                let q = along(b - a);
                let r = along(to - b);
                quadratic_zeros(p, 2.0 * (q - p), p - 2.0 * q + r)
            }
        };
        found.retain(|&t| t > 0.0 && t < 1.0);
        found
    }

    /// The smallest box along the axes that holds the curve
    pub(crate) fn bounds(self) -> Bounds {
        let ends = Bounds::of(&[self.from_point(), self.to_point()]);
        let axes: [fn(V3) -> f64; 3] = [|p| p.x, |p| p.y, |p| p.z];
        axes.into_iter()
            .flat_map(|along| self.turning_places(along))
            .fold(ends, |b, t| b.with(self.at(t)))
    }

    /// Length between two places on the curve
    pub(crate) fn length_between(self, t0: f64, t1: f64) -> f64 {
        let steps = if self.is_line() { 1 } else { 32 };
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

    /// Facets of equal steps along `t` that keep the curve within the tolerance
    pub(crate) fn facets(self, tolerance: Tolerance) -> usize {
        if self.is_line() {
            return 1;
        }
        let mut most: f64 = 1.0;
        for i in 0..=32 {
            let t = f64::from(i) / 32.0;
            let v = self.velocity(t);
            let a = self.bend(t);
            most = most.max((a.len() / (8.0 * tolerance.chord)).sqrt());
            let speed = v.len();
            if speed > 1e-12 {
                let turns = v.cross(a).len() / (speed * speed * tolerance.step);
                most = most.max(turns.min(speed / tolerance.chord));
            }
        }
        whole_steps((most - 1e-9).ceil())
    }

    /// Moves, turns, mirrors or stretches the curve
    pub(crate) fn moved(self, m: Affine) -> Self {
        match self {
            Self::Line { from, to } => Self::Line {
                from: m.point(from),
                to: m.point(to),
            },
            Self::Turn {
                from,
                to,
                center,
                u,
                v,
                rise,
                start,
                sweep,
            } => Self::Turn {
                from: m.point(from),
                to: m.point(to),
                center: m.point(center),
                u: m.vector(u),
                v: m.vector(v),
                rise: m.vector(rise),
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

    /// The same curve with its start moved by next to nothing, so that it meets the one before
    /// exactly
    pub(crate) fn started_at(self, at: V3) -> Self {
        let mut out = self;
        let (Self::Line { from, .. } | Self::Turn { from, .. } | Self::Bezier { from, .. }) =
            &mut out;
        *from = at;
        out
    }
}
