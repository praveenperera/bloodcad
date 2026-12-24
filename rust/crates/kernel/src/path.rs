//! Outlines: an open [`Path`] that grows curve by curve, and the closed [`Loop`] that it ends as

mod corner;
mod pen;
mod shapes;
mod tidy;

use std::f64::consts::{FRAC_PI_2, PI, TAU};

use crate::affine::Affine2;
use crate::bounds::Bounds2;
use crate::curve::Curve;
use crate::error::{
    ShapeError,
    ShapeErrorKind::{BadInset, BadMirror, Degenerate, OutOfReach, Singular, StraightArc},
};
use crate::tolerance::{JOIN, MOST_POINTS, REACH, Tolerance, is_off, whole_steps};
use crate::trig::atan2;
use crate::vector::{V2, v2};

pub use corner::{Corner, CornerCut};
pub use pen::{Arrival, EllipseOptions, SmoothOptions, toward};
pub use shapes::polyside_inner_radius;

/// An open chain of curves under construction
#[derive(Clone, Debug, PartialEq)]
pub struct Path {
    first: V2,
    last: V2,
    curves: Vec<Curve>,
}

/// A closed chain of curves. It may still cross itself until it is part of a
/// [`Profile`](crate::Profile)
#[derive(Clone, Debug, PartialEq)]
pub struct Loop {
    curves: Vec<Curve>,
}

/// Where a rectangle sits
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RectanglePosition {
    /// The corner with the least x and y
    Corner(V2),
    /// The middle
    Center(V2),
}

impl Default for RectanglePosition {
    fn default() -> Self {
        Self::Center(v2(0.0, 0.0))
    }
}

impl RectanglePosition {
    fn low(self, size: V2) -> V2 {
        match self {
            Self::Corner(at) => at,
            Self::Center(at) => at - size * 0.5,
        }
    }
}

/// An arc of a circle from one point to another around its center
pub(crate) fn circle_arc(from: V2, to: V2, center: V2, clockwise: bool) -> Curve {
    let a = from - center;
    let b = to - center;
    let angle = atan2(a.cross(b), a.dot(b));
    // measuring from the start point keeps that point exact
    Curve::Arc {
        from,
        to,
        center,
        u: a,
        v: a.left(),
        start: 0.0,
        sweep: turned(angle, !clockwise),
    }
}

/// The same angle as a turn in one direction, up to a whole one
fn turned(angle: f64, counterclockwise: bool) -> f64 {
    if counterclockwise {
        if angle <= 0.0 { angle + TAU } else { angle }
    } else if angle >= 0.0 {
        angle - TAU
    } else {
        angle
    }
}

/// Fails unless the point is a number in reach
fn in_reach(p: V2) -> Result<V2, ShapeError> {
    if p.is_in_reach() {
        Ok(p)
    } else {
        Err(OutOfReach.into())
    }
}

/// The direction with length one
pub(crate) fn unit(v: V2) -> Result<V2, ShapeError> {
    let v = in_reach(v)?;
    if v.len() <= 1e-12 {
        Err(Degenerate.into())
    } else {
        Ok(v * (1.0 / v.len()))
    }
}

impl Path {
    /// Begins a chain
    pub fn start(at: V2) -> Result<Self, ShapeError> {
        let at = in_reach(at)?;
        Ok(Self {
            first: at,
            last: at,
            curves: Vec::new(),
        })
    }

    /// Straight line to `to`
    pub fn line_to(&mut self, to: V2) -> Result<&mut Self, ShapeError> {
        let to = in_reach(to)?;
        if (to - self.last).len() <= JOIN {
            return Err(Degenerate.in_sketch(to));
        }
        Ok(self.follow(Curve::Line {
            from: self.last,
            to,
        }))
    }

    /// Circular arc through `middle` to `to`
    pub fn arc_through(&mut self, middle: V2, to: V2) -> Result<&mut Self, ShapeError> {
        let (middle, to) = (in_reach(middle)?, in_reach(to)?);
        let a = middle - self.last;
        let b = to - self.last;
        if a.len() <= JOIN || b.len() <= JOIN || (to - middle).len() <= JOIN {
            return Err(Degenerate.in_sketch(to));
        }
        let d = 2.0 * a.cross(b);
        if d.abs() <= 1e-9 * a.len() * b.len() {
            return Err(StraightArc.in_sketch(middle));
        }
        let aa = a.dot(a);
        let bb = b.dot(b);
        let center = self.last + v2((b.y * aa - a.y * bb) / d, (a.x * bb - b.x * aa) / d);
        Ok(self.follow(circle_arc(self.last, to, center, d < 0.0)))
    }

    /// Circular arc to `to` that leaves in the direction of the previous curve
    pub fn tangent_arc_to(&mut self, to: V2) -> Result<&mut Self, ShapeError> {
        let to = in_reach(to)?;
        let heading = self.curves.last().ok_or(Degenerate)?.heading(1.0);
        let chord = to - self.last;
        if chord.len() <= JOIN {
            return Err(Degenerate.in_sketch(to));
        }
        let side = 2.0 * heading.left().dot(chord);
        if side.abs() <= 1e-9 * chord.len() {
            return Err(StraightArc.in_sketch(to));
        }
        let center = self.last + heading.left() * (chord.dot(chord) / side);
        Ok(self.follow(circle_arc(self.last, to, center, side < 0.0)))
    }

    /// Adds a finished curve that starts at the pen
    fn follow(&mut self, c: Curve) -> &mut Self {
        self.last = c.to_point();
        self.curves.push(c);
        self
    }

    /// Closes the chain, with a line if the ends are apart
    pub fn close(mut self) -> Result<Loop, ShapeError> {
        if (self.first - self.last).len() > JOIN {
            self.line_to(self.first)?;
        }
        // a lone Bezier can end where it starts and still go around an area
        let is_empty = match &self.curves[..] {
            [] => true,
            [only] => only.swept().abs() <= 1e-9,
            _ => false,
        };
        if is_empty {
            Err(Degenerate.in_sketch(self.first))
        } else {
            Ok(Loop {
                curves: self.curves,
            })
        }
    }

    /// Closes the chain with its mirror image across the line through both ends
    pub fn close_mirrored(mut self) -> Result<Loop, ShapeError> {
        let axis = self.last - self.first;
        if self.curves.is_empty() || axis.len() <= JOIN {
            return Err(BadMirror.in_sketch(self.first));
        }
        let mirror = mirror_at(self.first, axis * (1.0 / axis.len()));
        let back: Vec<Curve> = self
            .curves
            .iter()
            .rev()
            .map(|c| c.moved(mirror).reversed())
            .collect();
        self.curves.extend(back);
        Ok(Loop {
            curves: self.curves,
        })
    }
}

/// Mirrors at the line through a point along a unit direction
pub(crate) fn mirror_at(through: V2, d: V2) -> Affine2 {
    // columns of the reflection 2 d dᵀ - 1
    let x = v2(2.0 * d.x * d.x - 1.0, 2.0 * d.x * d.y);
    let y = v2(2.0 * d.x * d.y, 2.0 * d.y * d.y - 1.0);
    let turned = Affine2 {
        x,
        y,
        origin: v2(0.0, 0.0),
    }
    .vector(through);
    Affine2 {
        x,
        y,
        origin: through - turned,
    }
}

impl Loop {
    pub(crate) fn of_curves(curves: Vec<Curve>) -> Self {
        Self { curves }
    }

    /// The curves in order, each starting where the last one ends
    pub fn curves(&self) -> &[Curve] {
        &self.curves
    }

    /// Moves, turns, mirrors or stretches the loop
    pub fn moved(&self, m: Affine2) -> Result<Self, ShapeError> {
        if !(m.x.is_in_reach() && m.y.is_in_reach() && m.origin.is_in_reach()) {
            return Err(OutOfReach.into());
        }
        let keeps_an_area = m.x.cross(m.y).abs() > 1e-9 * m.x.len() * m.y.len();
        if !keeps_an_area {
            return Err(Singular.into());
        }
        let curves: Vec<Curve> = self.curves.iter().map(|c| c.moved(m)).collect();
        for c in &curves {
            in_reach(c.from_point())?;
        }
        Ok(Self { curves })
    }

    /// Straight lines from point to point, and from the last back to the first
    pub fn polygon(points: &[V2]) -> Result<Self, ShapeError> {
        let [first, rest @ ..] = points else {
            return Err(Degenerate.into());
        };
        if rest.len() < 2 {
            return Err(Degenerate.in_sketch(*first));
        }
        let mut p = Path::start(*first)?;
        for &to in rest {
            p.line_to(to)?;
        }
        p.close()
    }

    /// Rectangle with sides along x and y
    pub fn rectangle(
        width: f64,
        height: f64,
        position: RectanglePosition,
    ) -> Result<Self, ShapeError> {
        let has_size = width > JOIN && height > JOIN;
        if !has_size {
            return Err(Degenerate.into());
        }
        let low = position.low(v2(width, height));
        let high = low + v2(width, height);
        Self::polygon(&[low, v2(high.x, low.y), high, v2(low.x, high.y)])
    }

    /// Ellipse with its axes on x and y, split in quarters
    ///
    /// The curve is exact, as in all outlines. What makes a solid of it, such as
    /// [`extrude`](crate::extrude), takes the tolerance
    pub fn ellipse(rx: f64, ry: f64) -> Result<Self, ShapeError> {
        in_reach(v2(rx, ry))?;
        if rx <= JOIN || ry <= JOIN {
            return Err(Degenerate.into());
        }
        let ends = [v2(rx, 0.0), v2(0.0, ry), v2(-rx, 0.0), v2(0.0, -ry)];
        let quarter = |i: usize| Curve::Arc {
            from: ends[i],
            to: ends[(i + 1) % 4],
            center: v2(0.0, 0.0),
            u: v2(rx, 0.0),
            v: v2(0.0, ry),
            start: i as f64 * FRAC_PI_2,
            sweep: FRAC_PI_2,
        };
        Ok(Self {
            curves: (0..4).map(quarter).collect(),
        })
    }

    /// Circle around the origin
    pub fn circle(radius: f64) -> Result<Self, ShapeError> {
        Self::ellipse(radius, radius)
    }

    /// Rectangle with four circular corners. A radius of 0 gives sharp corners
    ///
    /// A corner position is that of the corner which the sides would meet in without the rounds
    pub fn rounded_rectangle(
        width: f64,
        height: f64,
        radius: f64,
        position: RectanglePosition,
    ) -> Result<Self, ShapeError> {
        if is_off(radius) {
            return Self::rectangle(width, height, position);
        }
        let around = Self::rounded_around(width, height, radius)?;
        let by = position.low(v2(width, height)) + v2(width / 2.0, height / 2.0);
        if by.x == 0.0 && by.y == 0.0 {
            Ok(around)
        } else {
            around.moved(Affine2::shift(by.x, by.y))
        }
    }

    fn rounded_around(width: f64, height: f64, radius: f64) -> Result<Self, ShapeError> {
        let is_round = radius > JOIN;
        if !is_round {
            return Err(Degenerate.into());
        }
        // corners that use up a side leave no line there
        let has_sides = width > 2.0 * radius + JOIN && height > 2.0 * radius + JOIN;
        if !has_sides {
            return Self::soft_rectangle(width, height, radius, radius);
        }
        let x = width / 2.0;
        let y = height / 2.0;
        let mut p = Path::start(v2(radius - x, -y))?;
        p.line_to(v2(x - radius, -y))?
            .tangent_arc_to(v2(x, radius - y))?;
        p.line_to(v2(x, y - radius))?
            .tangent_arc_to(v2(x - radius, y))?;
        p.line_to(v2(radius - x, y))?
            .tangent_arc_to(v2(-x, y - radius))?;
        p.line_to(v2(-x, radius - y))?
            .tangent_arc_to(v2(radius - x, -y))?;
        p.close()
    }

    /// Length of the way around, in mm
    pub fn length(&self) -> f64 {
        self.curves.iter().map(|c| c.length()).sum()
    }

    /// The smallest box along the sketch axes
    pub fn bounds(&self) -> Bounds2 {
        let mut boxes = self.curves.iter().map(|c| c.bounds());
        let first = boxes.next().expect("a loop has a curve");
        boxes.fold(first, Bounds2::join)
    }

    /// Exact enclosed area, positive for a counterclockwise loop
    pub fn area(&self) -> f64 {
        self.curves.iter().fold(0.0, |twice, c| twice + c.swept()) / 2.0
    }

    pub(crate) fn reversed(&self) -> Self {
        Self {
            curves: self.curves.iter().rev().map(|c| c.reversed()).collect(),
        }
    }

    /// Moves every edge `distance` to the inside, or to the outside when negative
    ///
    /// Keeps every edge, which [`loft`](crate::loft) needs. It supports corners between two lines
    /// and joints where both curves share a tangent, and fails when an edge disappears
    pub fn inset(&self, distance: f64) -> Result<Self, ShapeError> {
        let is_in_reach = distance.abs() <= REACH;
        if !is_in_reach {
            return Err(OutOfReach.into());
        }
        let d = if self.area() >= 0.0 {
            distance
        } else {
            -distance
        };
        let n = self.curves.len();
        let mut corners = Vec::with_capacity(n);
        for (i, after) in self.curves.iter().enumerate() {
            let before = self.curves[(i + n - 1) % n];
            let at = after.from_point();
            let a = before.heading(1.0);
            let b = after.heading(0.0);
            if runs_on(a, b) {
                corners.push(at + b.left() * d);
                continue;
            }
            // the miter solves m·a.left = m·b.left = d
            let k = 1.0 + a.dot(b);
            if !(before.is_line() && after.is_line()) || k <= 1e-6 {
                return Err(BadInset.in_sketch(at));
            }
            corners.push(at + (a.left() + b.left()) * (d / k));
        }
        let mut curves = Vec::with_capacity(n);
        for (i, c) in self.curves.iter().enumerate() {
            let from = corners[i];
            let to = corners[(i + 1) % n];
            let refused = Err(BadInset.in_sketch(c.from_point()));
            match *c {
                Curve::Line {
                    from: old_from,
                    to: old_to,
                } => {
                    if (to - from).dot(old_to - old_from) <= 0.0 || (to - from).len() <= JOIN {
                        return refused;
                    }
                    curves.push(Curve::Line { from, to });
                }
                Curve::Arc {
                    center,
                    u,
                    v,
                    start,
                    sweep,
                    ..
                } => {
                    let r = u.len();
                    if (v.len() - r).abs() > 1e-9 * r || u.dot(v).abs() > 1e-9 * r * r {
                        return refused;
                    }
                    let scale = if u.cross(v) * sweep > 0.0 {
                        (r - d) / r
                    } else {
                        (r + d) / r
                    };
                    if scale * r <= JOIN {
                        return refused;
                    }
                    curves.push(Curve::Arc {
                        from,
                        to,
                        center,
                        u: u * scale,
                        v: v * scale,
                        start,
                        sweep,
                    });
                }
                Curve::Bezier { .. } => return refused,
            }
        }
        Ok(Self { curves })
    }

    /// Facet count of every curve
    pub(crate) fn facets(&self, tolerance: Tolerance) -> Vec<usize> {
        let mut counts: Vec<usize> = self.curves.iter().map(|c| c.facets(tolerance)).collect();
        let n = counts.len();
        // two arcs that leave a thin tip side by side need facets of equal length, or the longer
        // ones cut across the shorter ones
        for i in 0..n {
            let k = (i + 1) % n;
            let (a, b) = (self.curves[i], self.curves[k]);
            if i == k || a.is_line() || b.is_line() || a.heading(1.0).dot(b.heading(0.0)) > -0.9 {
                continue;
            }
            let step = (a.length() / counts[i] as f64).min(b.length() / counts[k] as f64);
            for j in [i, k] {
                counts[j] =
                    counts[j].max(whole_steps((self.curves[j].length() / step - 1e-6).ceil()));
            }
        }
        // a sliver between two edges still needs a third point
        if counts == [1, 1] {
            for (count, c) in counts.iter_mut().zip(&self.curves) {
                if !c.is_line() {
                    *count = 2;
                }
            }
        }
        counts
    }

    /// `times` as many facets on every curve. A line needs no more than it has
    pub(crate) fn finer(&self, facets: &[usize], times: usize) -> Vec<usize> {
        facets
            .iter()
            .zip(&self.curves)
            .map(|(&n, c)| if c.is_line() { n } else { n * times })
            .collect()
    }

    pub(crate) fn sample(&self, facets: &[usize]) -> Vec<V2> {
        let along = |(c, &n): (&Curve, &usize)| {
            let c = *c;
            (0..n).map(move |k| c.at(k as f64 / n as f64))
        };
        self.curves.iter().zip(facets).flat_map(along).collect()
    }

    /// Whether curve `e` only continues the circle or ellipse of the curve before it
    pub(crate) fn goes_on(&self, e: usize) -> bool {
        let Some(before) = e.checked_sub(1) else {
            return false;
        };
        match (self.curves[before], self.curves[e]) {
            (
                Curve::Arc { center, u, v, .. },
                Curve::Arc {
                    center: next,
                    u: s,
                    v: t,
                    ..
                },
            ) => center == next && u == s && v == t,
            _ => false,
        }
    }

    /// Curve `e` with those after it that continue the same circle or ellipse
    pub(crate) fn whole_curve(&self, e: usize) -> Curve {
        let mut whole = self.curves[e];
        for i in (e + 1..self.curves.len()).take_while(|&i| self.goes_on(i)) {
            if let (
                Curve::Arc { to, sweep, .. },
                Curve::Arc {
                    to: end,
                    sweep: more,
                    ..
                },
            ) = (&mut whole, self.curves[i])
            {
                *to = end;
                *sweep += more;
            }
        }
        whole
    }
}

/// Whether two curves with these headings run into each other without a corner
pub(crate) fn runs_on(a: V2, b: V2) -> bool {
    a.cross(b).abs() <= 1e-7 && a.dot(b) > 0.0
}

/// Radians of an angle in degrees
fn radians(degrees: f64) -> f64 {
    degrees * PI / 180.0
}

/// Degrees of an angle in radians
fn degrees(radians: f64) -> f64 {
    radians * 180.0 / PI
}

/// Fails for more sides than a curve may have facets
fn few_enough(sides: usize) -> bool {
    sides <= MOST_POINTS
}
