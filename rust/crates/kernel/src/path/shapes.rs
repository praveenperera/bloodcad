//! Ready-made outlines beyond the plain ones, and loops from finished curves

use super::pen::{EllipseOptions, toward};
use super::{Loop, Path, circle_arc, few_enough, in_reach, radians};
use crate::curve::{Curve, MEET};
use crate::error::{
    ShapeError,
    ShapeErrorKind::{Apart, BadAngle, Degenerate, Nothing, OutOfReach, StraightArc, TooFine},
};
use crate::tolerance::{JOIN, MOST_POINTS, REACH, Tolerance};
use crate::trig::sin_cos_degrees;
use crate::vector::{V2, v2};

impl Loop {
    /// Rectangle with four elliptical corners, centered on the origin
    ///
    /// `rx` and `ry` are the half axes of a corner along x and y, at most half of the sides
    pub fn soft_rectangle(width: f64, height: f64, rx: f64, ry: f64) -> Result<Self, ShapeError> {
        let is_in_reach = width.abs() <= REACH && height.abs() <= REACH;
        if !is_in_reach {
            return Err(OutOfReach.into());
        }
        let fits = rx > JOIN && ry > JOIN && 2.0 * rx <= width + JOIN && 2.0 * ry <= height + JOIN;
        if !fits {
            return Err(Degenerate.into());
        }
        let x = width / 2.0;
        let y = height / 2.0;
        let mut p = Path::start(v2((rx - x).min(0.0), -y))?;
        // each side runs to the next corner, unless the corners leave nothing of it
        let sides = [
            (v2((x - rx).max(0.0), -y), v2(x, (ry - y).min(0.0))),
            (v2(x, (y - ry).max(0.0)), v2((x - rx).max(0.0), y)),
            (v2((rx - x).min(0.0), y), v2(-x, (y - ry).max(0.0))),
            (v2(-x, (ry - y).min(0.0)), v2((rx - x).min(0.0), -y)),
        ];
        for (side, corner) in sides {
            if (side - p.last).len() > JOIN {
                p.line_to(side)?;
            }
            p.ellipse_to(
                corner,
                rx,
                ry,
                EllipseOptions {
                    counterclockwise: true,
                    ..EllipseOptions::default()
                },
            )?;
        }
        p.close()
    }

    /// Sector of a circle around the origin, counterclockwise from one angle in degrees to the
    /// other. Angles count from +x
    ///
    /// From 288 to 25 it goes over 0. With an `inner` radius above 0 it is a piece of a ring
    /// instead of a pie. For a whole turn, take [`Loop::circle`], as equal angles are refused
    pub fn sector(radius: f64, from: f64, to: f64, inner: f64) -> Result<Self, ShapeError> {
        let is_in_reach = radius <= REACH && from.abs() <= REACH && to.abs() <= REACH;
        if !is_in_reach {
            return Err(OutOfReach.into());
        }
        let sweep = if to < from {
            to - from + 360.0
        } else {
            to - from
        };
        let has_size = sweep > 0.0 && sweep < 360.0 && inner >= 0.0 && radius > inner + JOIN;
        if !has_size {
            return Err(Degenerate.into());
        }
        let (first, last) = (toward(from), toward(to));
        // the ends of a nearly whole turn must not fall together
        if radius * (first - last).len() <= JOIN
            || inner > 0.0 && inner * (first - last).len() <= JOIN
        {
            return Err(Degenerate.into());
        }
        let turn = radians(sweep);
        let mut curves = vec![
            Curve::Line {
                from: first * inner,
                to: first * radius,
            },
            sector_arc(radius, first, last, turn),
            Curve::Line {
                from: last * radius,
                to: last * inner,
            },
        ];
        if inner > 0.0 {
            curves.push(sector_arc(inner, last, first, -turn));
        }
        Ok(Self { curves })
    }

    /// Regular polygon around the origin with its first corner above it, `radius` away
    ///
    /// With a `sagitta` the sides become arcs. Their middles move out by that much, or in when
    /// negative. A hexagon that is `w` wide between its flat sides, such as a nut, has the radius
    /// `w / 2.0 / sin_cos_degrees(30.0).1`
    pub fn polysides(radius: f64, sides: usize, sagitta: f64) -> Result<Self, ShapeError> {
        let is_in_reach = radius <= REACH && sagitta.abs() <= REACH;
        if !is_in_reach {
            return Err(OutOfReach.into());
        }
        if sides < 3 || radius <= JOIN {
            return Err(Degenerate.into());
        }
        if !few_enough(sides) {
            return Err(TooFine.into());
        }
        let corners: Vec<V2> = (0..sides)
            .map(|i| toward(90.0 + 360.0 * i as f64 / sides as f64) * radius)
            .collect();
        if sagitta == 0.0 {
            return Self::polygon(&corners);
        }
        let mut p = Path::start(corners[0])?;
        // the inside is on the left, so outward is a negative height
        for i in 1..=sides {
            p.sagitta_arc_to(corners[i % sides], -sagitta)?;
        }
        p.close()
    }

    /// Regular polygon around the origin that stands on one of its sides, `across` from flat to flat
    ///
    /// With an odd number of sides no two of them face each other. There `across` is twice the way
    /// from the origin to a side, which is the diameter of the largest circle that fits
    pub fn regular(across: f64, sides: usize) -> Result<Self, ShapeError> {
        let is_in_reach = across <= REACH;
        if !is_in_reach {
            return Err(OutOfReach.into());
        }
        if sides < 3 || across <= JOIN {
            return Err(Degenerate.into());
        }
        if !few_enough(sides) {
            return Err(TooFine.into());
        }
        let turn = 180.0 / sides as f64;
        let (_, to_side) = sin_cos_degrees(turn);
        // counted from the foot in halves of a side. Every quarter takes the numbers of the first, so
        // that opposite sides are exactly parallel
        let corner = |i: usize| {
            let halves = 2 * i + 1;
            let from_foot = halves.min(2 * sides - halves);
            let from_axis = from_foot.min(sides - from_foot);
            let (sin, cos) = sin_cos_degrees(turn * from_axis as f64);
            let x = if halves > sides { -sin } else { sin };
            let y = if from_foot > from_axis { cos } else { -cos };
            v2(x, y) * (across / 2.0 / to_side)
        };
        Self::polygon(&(0..sides).map(corner).collect::<Vec<_>>())
    }

    /// The place on the outline nearest to a point
    pub fn nearest(&self, p: V2) -> crate::OnCurve {
        let places = self.curves.iter().map(|c| c.nearest(p));
        places
            .reduce(|best, on| {
                if on.distance < best.distance {
                    on
                } else {
                    best
                }
            })
            .expect("a loop has a curve")
    }

    /// Whether the edges of two loops touch or cross. A loop that lies inside of another one does not
    /// meet it
    pub fn meets(&self, other: &Self) -> bool {
        let is_met = |a: Curve| other.curves.iter().any(|&b| !a.meets(b).is_empty());
        self.curves.iter().any(|&a| is_met(a))
    }

    /// Points along the loop that keep straight lines between them within the tolerance
    ///
    /// They run counterclockwise, and the last one is not a copy of the first
    pub fn points(&self, tolerance: Tolerance) -> Result<Vec<V2>, ShapeError> {
        let facets: Vec<usize> = self.curves().iter().map(|c| c.facets(tolerance)).collect();
        // each count is at most one more than the limit, so the sum cannot overflow
        if facets.iter().sum::<usize>() > MOST_POINTS {
            return Err(TooFine.into());
        }
        Ok(self.sample(&facets))
    }

    /// A loop out of finished curves, each starting where the last one ends
    ///
    /// Ends may be 0.00002 mm apart, and the curves then move to meet
    pub fn from_curves(curves: &[Curve]) -> Result<Self, ShapeError> {
        let path = Path::from_curves(curves)?;
        if (path.last - path.first).len() > MEET {
            return Err(Apart.in_sketch(path.last));
        }
        path.close()
    }
}

/// Radius of the largest circle around the origin that fits into [`Loop::polysides`]
pub fn polyside_inner_radius(radius: f64, sides: usize, sagitta: f64) -> Result<f64, ShapeError> {
    let l = Loop::polysides(radius, sides, sagitta)?;
    if l.winds_around(v2(0.0, 0.0)).unwrap_or(0) == 0 {
        return Err(Degenerate.into());
    }
    Ok(l.nearest(v2(0.0, 0.0)).distance)
}

fn sector_arc(radius: f64, from: V2, to: V2, sweep: f64) -> Curve {
    let u = from * radius;
    Curve::Arc {
        from: u,
        to: to * radius,
        center: v2(0.0, 0.0),
        u,
        v: u.left(),
        start: 0.0,
        sweep,
    }
}

impl Path {
    /// An open path out of finished curves, to carry on with the pen
    pub fn from_curves(curves: &[Curve]) -> Result<Self, ShapeError> {
        let first = curves.first().ok_or(Nothing)?;
        let mut p = Self::start(first.from_point())?;
        for (i, c) in curves.iter().enumerate() {
            c.check()?;
            if (c.from_point() - p.last).len() > MEET {
                return Err(Apart.in_sketch(c.from_point()));
            }
            // the last curve ends exactly at the start when it comes that close
            let is_home = i + 1 == curves.len() && (c.to_point() - p.first).len() <= MEET;
            let to = if is_home { p.first } else { c.to_point() };
            p.follow(c.pinned(p.last, to))?;
        }
        Ok(p)
    }
}

impl Curve {
    /// Fails unless the numbers of the curve are usable and agree with each other
    pub(crate) fn check(self) -> Result<(), ShapeError> {
        let (start_point, end_point) = (self.from_point(), self.to_point());
        self.if_in_reach().ok_or(OutOfReach)?;
        let is_good = match self {
            Self::Line { from, to } => (to - from).len() > JOIN,
            Self::Arc { u, v, sweep, .. } => {
                let turns = sweep.abs() > 1e-9 && sweep.abs() <= std::f64::consts::TAU + 1e-9;
                if !turns {
                    return Err(BadAngle.in_sketch(start_point));
                }
                if u.cross(v).abs() <= 1e-9 * u.len() * v.len()
                    || u.len() <= JOIN
                    || v.len() <= JOIN
                {
                    return Err(Degenerate.in_sketch(start_point));
                }
                if (self.raw(0.0) - start_point).len() > MEET
                    || (self.raw(1.0) - end_point).len() > MEET
                {
                    return Err(Apart.in_sketch(start_point));
                }
                true
            }
            Self::Bezier { from, a, b, to } => {
                (a - from).len() + (b - a).len() + (to - b).len() > JOIN
            }
        };
        if is_good {
            Ok(())
        } else {
            Err(Degenerate.in_sketch(start_point))
        }
    }

    /// Part of an ellipse from one angle to another, or all of it from 0 to 360
    ///
    /// Angles are in degrees from its first half axis, which itself is turned by `rotation`. A
    /// second angle below the first runs clockwise
    pub fn ellipse_arc(
        center: V2,
        rx: f64,
        ry: f64,
        from: f64,
        to: f64,
        rotation: f64,
    ) -> Result<Self, ShapeError> {
        let is_in_reach = center.is_in_reach()
            && v2(rx, ry).is_in_reach()
            && from.abs() <= REACH
            && rotation.abs() <= REACH;
        if !is_in_reach {
            return Err(OutOfReach.into());
        }
        if rx <= JOIN || ry <= JOIN {
            return Err(Degenerate.in_sketch(center));
        }
        let turn = to - from;
        let turns = turn.abs() > 1e-6 && turn.abs() <= 360.0;
        if !turns {
            return Err(BadAngle.in_sketch(center));
        }
        let u = toward(rotation) * rx;
        let v = toward(rotation).left() * ry;
        let a = toward(from);
        let b = toward(to);
        let arc = Self::Arc {
            from: center + u * a.x + v * a.y,
            to: center + u * b.x + v * b.y,
            center,
            u,
            v,
            start: radians(from),
            sweep: radians(turn),
        };
        arc.if_in_reach().ok_or(OutOfReach.into())
    }

    /// Circular arc from one point through another to a third
    ///
    /// Points so close to one line that the center of their circle is out of reach count as straight
    pub fn arc_through(from: V2, middle: V2, to: V2) -> Result<Self, ShapeError> {
        let (from, middle, to) = (in_reach(from)?, in_reach(middle)?, in_reach(to)?);
        let a = middle - from;
        let b = to - from;
        if a.len() <= JOIN || b.len() <= JOIN || (to - middle).len() <= JOIN {
            return Err(Degenerate.in_sketch(to));
        }
        let d = 2.0 * a.cross(b);
        if d.abs() <= 1e-9 * a.len() * b.len() {
            return Err(StraightArc.in_sketch(middle));
        }
        let aa = a.dot(a);
        let bb = b.dot(b);
        let center = from + v2((b.y * aa - a.y * bb) / d, (a.x * bb - b.x * aa) / d);
        let arc = circle_arc(from, to, center, d < 0.0);
        arc.if_in_reach().ok_or(StraightArc.in_sketch(middle))
    }

    /// A full circle as one curve
    pub fn circle(center: V2, radius: f64) -> Result<Self, ShapeError> {
        Self::ellipse_arc(center, radius, radius, 0.0, 360.0, 0.0)
    }
}
