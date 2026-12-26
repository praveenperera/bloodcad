//! The feet of teeth: the root that a rack cuts, and the round corners of a ring

#[cfg(test)]
mod tests;

use std::f64::consts::{FRAC_PI_2, PI};

use super::{GearError, GearGeometry, turning_point};
use crate::error::{ShapeError, ShapeErrorKind::TooFine};
use crate::tolerance::{MOST_POINTS, SPECK, Tolerance};
use crate::trig::{acos, atan, atan2, cos, hypot, sin, sin_cos, tan};
use crate::vector::{V2, v2};

/// How the flanks of a gear run into its root circle
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Foot {
    /// An external gear has the root that a rack leaves when it rolls along the pitch circle
    Cut(Cutter),
    /// A rack cannot cut a ring. Its tooth spaces get round corners with this radius, around a point
    /// at this angle from the middle of the space
    Rounded { radius: f64, angle: f64 },
    /// The involute of an external gear reaches the root circle, as the rack went so deep that all
    /// of its rounding lies inside the core
    Bare,
}

/// The rounded tip of a rack tooth that cuts the space between two gear teeth
///
/// Sizes are in a cut square to the teeth, with `v = 0` on the line that rolls along the pitch
/// circle, and the rack tooth in the middle of the space at `u = 0` when it points at the axis of
/// the gear
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Cutter {
    round: f64,
    /// The center of the rounding
    u: f64,
    v: f64,
    /// The cosine of the helix angle. A cut across the axis shows the rack wider by its inverse
    lean: f64,
    pitch: f64,
    /// Half the angle from tooth to tooth
    space: f64,
    /// The angles around the rounding, from the tip of the rack, where the root circle ends and
    /// where the involute takes over. The first is above 0 only if the rack reaches into the core
    pub(super) first: f64,
    pub(super) last: f64,
}

/// A point of the root, seen from the axis of the gear with the middle of the space along y
#[derive(Clone, Copy)]
pub(super) struct Mark {
    pub(super) at: V2,
    normal: V2,
    turn: f64,
}

impl Mark {
    /// Where the tangents of two points of a curve meet
    fn corner(self, b: Self) -> V2 {
        let det = self.normal.x * b.normal.y - self.normal.y * b.normal.x;
        let p = self.normal.x * self.at.x + self.normal.y * self.at.y;
        let q = b.normal.x * b.at.x + b.normal.y * b.at.y;
        v2(
            (p * b.normal.y - q * self.normal.y) / det,
            (q * self.normal.x - p * b.normal.x) / det,
        )
    }
}

/// The point at an angle in radians
pub(crate) fn polar(radius: f64, angle: f64) -> V2 {
    let (s, c) = sin_cos(angle);
    v2(radius * c, radius * s)
}

/// A corner of a flank or a foot as its distance from the axis and its angle from the middle of
/// the tooth
#[derive(Clone, Copy, Debug)]
pub(super) struct Seen {
    pub(super) radius: f64,
    pub(super) angle: f64,
}

impl Seen {
    pub(super) fn at(radius: f64, angle: f64) -> Self {
        Self { radius, angle }
    }
}

impl Cutter {
    /// Rounds the tip of a rack as far as its flank still cuts one module deep, or fully if it is
    /// narrow
    ///
    /// A tip that keeps a gap from the flank is nearest to a point deeper on it, so the flank also
    /// reaches that point unless the involute ends before. The other gear counts with the same
    /// thinning
    ///
    /// `space` is the width of the tooth space on the pitch circle. With a `foot_relief`, the rack
    /// goes deeper than the root circle
    pub(super) fn of(g: &GearGeometry, space: f64) -> Result<Self, GearError> {
        let s = g.spec;
        let (sine, cosine) = sin_cos(g.square);
        let lean = cos(g.helix);
        let depth = g.pitch - g.root + s.foot_relief * s.module;
        let tip = space * lean / 2.0 - depth * tan(g.square);
        let has_tip = tip > SPECK;
        if !has_tip {
            return Err(GearError::ClosedRoot);
        }
        let gap = 2.0 * s.flank_thinning.max(0.0) * lean * cosine;
        // the rack undercuts the tooth where its flank reaches below this
        let slope = tan(g.square) / lean;
        let end = g.pitch * slope * slope / (1.0 + slope * slope);
        let flank = depth - s.clearance * s.module;
        let room = depth - (flank + gap * sine).min(end.max(flank));
        let round = (room.max(0.0) / (1.0 - sine)).min(tip * cosine / (1.0 - sine));
        let u = tip + round * tan(g.square) - round / cosine;
        let mut c = Self {
            round,
            lean,
            pitch: g.pitch,
            // a flat tip too narrow to see is none
            u: if u > SPECK { u } else { 0.0 },
            v: round - depth,
            space: PI / s.count(),
            first: 0.0,
            last: FRAC_PI_2 - g.square,
        };
        if s.foot_relief != 0.0 {
            c.first = turning_point(0.0, c.last, |a| {
                c.mark(a).at.len() < g.pitch - (g.pitch - g.root)
            });
        }
        Ok(c)
    }

    /// The root point that the rounding touches where its normal is `around` from the tip of the
    /// rack
    ///
    /// The normal of a cut always goes through the point where the rack rolls on the gear
    pub(super) fn mark(&self, around: f64) -> Mark {
        let (s, k) = sin_cos(around);
        let (u, v) = (
            (self.u + self.round * s) / self.lean,
            self.v - self.round * k,
        );
        let slope = s / k * self.lean;
        let across = -v * slope;
        let turned = (across - u) / self.pitch;
        let (ts, tk) = sin_cos(turned);
        let (at, long) = (v2(across, self.pitch + v), hypot(1.0, slope));
        let normal = v2(slope / long, -1.0 / long);
        let turn = |p: V2| v2(p.x * tk - p.y * ts, p.x * ts + p.y * tk);
        Mark {
            at: turn(at),
            normal: turn(normal),
            turn: turned + atan(slope),
        }
    }

    /// Radius and angle from the middle of the tooth
    pub(super) fn seen(&self, at: V2) -> Seen {
        Seen::at(at.len(), self.space - atan2(at.x, at.y))
    }

    /// The angle of the point where the root circle ends, from the middle of the tooth
    pub(super) fn foot(&self) -> f64 {
        if self.first > 0.0 {
            self.seen(self.mark(self.first).at).angle
        } else {
            self.space - self.u / (self.lean * self.pitch)
        }
    }

    /// How deep the straight flank of the rack reaches below the line that it rolls on
    pub(super) fn straight(&self, square: f64) -> f64 {
        self.round * sin(square) - self.v
    }

    /// Half the width of an undercut tooth where it is thinnest, or less than 0 if the cuts from
    /// both sides meet
    fn waist(&self) -> f64 {
        // the root is hollow, so its normal turns past the line across the tooth only once
        let (s, k) = sin_cos(self.space);
        let at = turning_point(self.first, self.last, |a| {
            let normal = self.mark(a).normal;
            normal.x * s + normal.y * k < 0.0
        });
        let thinnest = self.seen(self.mark(at).at);
        thinnest.radius * sin(thinnest.angle)
    }

    /// The corners of a root of an external gear from the inside out, without the point on the root
    /// circle
    ///
    /// The root is hollow, so corners where the tangents of two points meet leave more room for the
    /// other gear
    pub(super) fn corners(&self, tolerance: Tolerance) -> Result<Vec<Seen>, ShapeError> {
        let first = self.mark(self.first);
        let end = self.mark(self.last);
        let sweep = end.turn - first.turn;
        // a rolled point bends with this radius at most, and the slanted rounding is an ellipse
        let rolled = self.pitch * (end.turn - atan(tan(self.last) * self.lean));
        let widest = hypot(rolled, self.v) + self.round / (self.lean * self.lean);
        let steps = tolerance.facets(widest, sweep);
        if steps > MOST_POINTS {
            return Err(TooFine.into());
        }
        // the touching points between two corners lie on one line with them, so only the last one
        // is a corner too
        let mut out = Vec::with_capacity(steps + 1);
        let mut last = first;
        for k in 1..=steps {
            let goal = first.turn + sweep * k as f64 / steps as f64;
            let next = if k == steps {
                end
            } else {
                self.mark(turning_point(self.first, self.last, |a| {
                    self.mark(a).turn < goal
                }))
            };
            out.push(self.seen(last.corner(next)));
            last = next;
        }
        out.push(self.seen(end.at));
        Ok(out)
    }
}

impl GearGeometry {
    /// Finds where the root of an external gear ends and the involute starts, which is farther out
    /// if the rack undercuts the tooth
    pub(super) fn joined(self, c: Cutter) -> Result<Self, GearError> {
        let below = c.straight(self.square);
        let sine = sin(self.angle);
        let start = self.pitch * sine - below / sine;
        let bare = || Self {
            flank_start: acos((self.base / self.root).min(1.0)),
            foot: Foot::Bare,
            ..self
        };
        if start >= 0.0 {
            return Ok(if hypot(start, self.base) <= self.root + SPECK {
                bare()
            } else {
                Self {
                    flank_start: atan(start / self.base),
                    foot: Foot::Cut(c),
                    ..self
                }
            });
        }
        // the root crosses the involute between the base circle and the end of the rounding
        let at_base = if c.mark(c.first).at.len() >= self.base {
            c.first
        } else {
            turning_point(c.first, c.last, |a| c.mark(a).at.len() < self.base)
        };
        let last = turning_point(at_base, c.last, |a| {
            let p = c.seen(c.mark(a).at);
            p.angle < self.half_angle(acos((self.base / p.radius).min(1.0)))
        });
        let end = c.seen(c.mark(last).at);
        if end.radius <= self.root + SPECK {
            return Ok(bare());
        }
        let cut = Cutter { last, ..c };
        let is_whole = cut.waist() > SPECK;
        if !is_whole {
            return Err(GearError::CutOffTooth);
        }
        if end.radius >= self.tip {
            return Err(GearError::NoFlank);
        }
        Ok(Self {
            flank_start: acos((self.base / end.radius).min(1.0)),
            foot: Foot::Cut(cut),
            ..self
        })
    }

    /// Rounds the corners of the tooth spaces of a ring as far as an involute of one module below
    /// the pitch circle remains, or until both corners meet
    ///
    /// A tip that keeps a gap from the flank is nearest to a point farther out on it, so the flank
    /// reaches that point too. The gear inside counts with the same thinning
    pub(super) fn rounded(self) -> Self {
        let needed = self.pitch + self.spec.module * (1.0 + self.spec.shift);
        let gap = 2.0 * self.spec.flank_thinning.max(0.0) * cos(self.angle);
        // the way from an involute to a point beside it runs along the string that unwinds from the
        // base circle
        let long = (needed * needed - self.base * self.base).max(0.0).sqrt() + gap;
        let beyond = self.root * self.root - self.base * self.base - long * long;
        let widest = if beyond > 0.0 {
            beyond / (2.0 * (self.root - long))
        } else {
            0.0
        };
        let radius = if self.corner_angle(widest) * self.root > SPECK {
            widest
        } else {
            turning_point(0.0, widest, |r| self.corner_angle(r) > 0.0)
        };
        // corners that meet leave nothing of the circle between them
        let angle = self.corner_angle(radius);
        let center = self.root - radius;
        let string = (center * center - self.base * self.base).max(0.0).sqrt();
        Self {
            foot: Foot::Rounded {
                radius,
                angle: if angle * self.root > SPECK {
                    angle
                } else {
                    0.0
                },
            },
            flank_end: atan((string + radius) / self.base),
            ..self
        }
    }

    /// The angle of the center of a rounding that touches the flank and the root circle of a ring
    fn corner_angle(&self, radius: f64) -> f64 {
        // moving a flank in by the radius is the same as turning it, as every offset of an involute
        // is one
        self.half_angle(acos((self.base / (self.root - radius)).min(1.0))) - radius / self.base
    }

    /// The corners from the end of the flank of a ring to its root circle, seen from the middle of
    /// the space
    pub(super) fn ring_corners(
        &self,
        radius: f64,
        angle: f64,
        tolerance: Tolerance,
    ) -> Result<Vec<Seen>, ShapeError> {
        let mut out = Vec::new();
        // without a rounding, the flank ends on the root circle
        if radius > SPECK {
            let center = polar(self.root - radius, angle);
            let end = polar(
                self.base / cos(self.flank_end),
                self.half_angle(self.flank_end),
            ) - center;
            let from = atan2(end.y, end.x);
            let steps = tolerance.facets(radius, from - angle);
            if steps > MOST_POINTS {
                return Err(TooFine.into());
            }
            let step = (from - angle) / steps as f64;
            for k in 0..steps {
                let p = center + polar(radius / cos(step / 2.0), from - (k as f64 + 0.5) * step);
                out.push(Seen::at(p.len(), atan2(p.y, p.x)));
            }
            out.push(Seen::at(self.root, angle));
        }
        Ok(out)
    }
}
