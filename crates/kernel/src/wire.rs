//! Chains of curves in space: the ways that sweeps follow, the outlines of lofts and the loops of
//! patches

mod curve;
mod function;

use std::f64::consts::TAU;

use crate::affine::Affine;
use crate::bounds::Bounds;
use crate::curve::{Curve, MEET};
use crate::error::{
    Place, ShapeError,
    ShapeErrorKind::{
        self, Apart, Degenerate, Nothing, OutOfReach, Singular, StraightArc, TooFine,
    },
};
use crate::path::{Ends, Loop, Path, circle_arc, slopes_through};
use crate::plane::{Direction, Plane};
use crate::tolerance::{MOST_POINTS, MOST_TRIANGLES, REACH, SPECK, Tolerance};
use crate::trig::sin_cos;
use crate::vector::{ORIGIN, V3, v2, v3};

pub use curve::SpaceCurve;

/// A chain of curves in space, open or closed, such as the way along which a profile is swept
///
/// Every curve starts exactly where the last one ends. A wire is never empty and never shorter than
/// 0.00002 mm, and all of it lies within [`REACH`], also between the points that make it. Only a
/// [`Loop`] near the end of the reach can leave it, on a plane that lies there too
#[derive(Clone, Debug, PartialEq)]
pub struct Wire {
    curves: Vec<SpaceCurve>,
}

/// Where a round curve lies in space
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TurnOptions {
    /// The center, or the middle of the lower end of a helix
    pub at: V3,
    /// The line through it that the curve goes around, counterclockwise seen from its tip
    pub axis: Direction,
    /// The direction of the first half axis, where the curve starts
    ///
    /// When left out it is along z for the axes x and y, and along x for z. The opposite axis turns
    /// it around. For a slanted axis it lies square to the coordinate that the axis has least of
    pub x: Option<Direction>,
}

impl Default for TurnOptions {
    fn default() -> Self {
        Self {
            at: ORIGIN,
            axis: Direction::Z,
            x: None,
        }
    }
}

impl TurnOptions {
    fn plane(self) -> Result<Plane, ShapeError> {
        if let Some(x) = self.x {
            return Plane::new(self.at, x, self.axis);
        }
        let n = self.axis.vector();
        let (a, b, c) = (n.x.abs(), n.y.abs(), n.z.abs());
        let x = if b <= a && b <= c {
            let x = v3(n.z, 0.0, -n.x);
            if a > c { v3(-n.z, 0.0, n.x) } else { x }
        } else if a <= b && a <= c {
            let x = v3(0.0, n.z, -n.y);
            if b > c { v3(0.0, -n.z, n.y) } else { x }
        } else if a > b {
            v3(-n.y, n.x, 0.0)
        } else {
            v3(n.y, -n.x, 0.0)
        };
        Plane::new(self.at, Direction::new(x)?, self.axis)
    }
}

/// The way that a helix turns as it climbs
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Hand {
    /// Counterclockwise seen from the tip of its axis, as common screws do
    #[default]
    Right,
    /// Clockwise
    Left,
}

fn all_in_reach(points: &[V3]) -> Result<(), ShapeError> {
    if points.iter().all(|p| p.is_in_reach()) {
        Ok(())
    } else {
        Err(OutOfReach.into())
    }
}

/// An error of a sketch with its place on the plane
fn in_space(e: ShapeError, plane: Plane) -> ShapeError {
    match e.place {
        Some(Place::Sketch(p)) => e.kind.at(plane.to_world(p)),
        Some(Place::Space(_)) | None => e,
    }
}

impl Wire {
    /// Refuses curves that leave the reach anywhere on their way, or are shorter than a speck
    /// together. There is at least one
    fn checked(curves: Vec<SpaceCurve>) -> Result<Self, ShapeError> {
        let is_within = |b: Bounds| b.low.is_in_reach() && b.high.is_in_reach();
        if !curves.iter().all(|c| is_within(c.bounds())) {
            return Err(OutOfReach.into());
        }
        let mut length = 0.0;
        let is_long = curves.iter().any(|c| {
            length += c.length();
            length > SPECK
        });
        if !is_long {
            return Err(Degenerate.at(curves[0].from_point()));
        }
        Ok(Self { curves })
    }

    fn of(curve: SpaceCurve) -> Result<Self, ShapeError> {
        Self::checked(vec![curve])
    }

    /// Curves in their order. The start of each one moves onto the end of the last, from which rounding may
    /// keep it. The caller gives at least one
    pub(crate) fn chained(
        curves: impl IntoIterator<Item = SpaceCurve>,
    ) -> Result<Self, ShapeError> {
        // a list that is handed over is changed in place, without a second one
        let mut chain: Vec<SpaceCurve> = curves.into_iter().collect();
        for i in 1..chain.len() {
            chain[i] = chain[i].started_at(chain[i - 1].to_point());
        }
        Self::checked(chain)
    }

    /// Straight line between two points
    pub fn line(from: V3, to: V3) -> Result<Self, ShapeError> {
        Self::lines(&[from, to])
    }

    /// Straight lines from point to point. Repeat the first point at the end to close the wire
    pub fn lines(points: &[V3]) -> Result<Self, ShapeError> {
        if points.len() < 2 {
            return Err(Degenerate.into());
        }
        all_in_reach(points)?;
        let line = |w: &[V3]| {
            let [from, to] = [w[0], w[1]];
            if (to - from).len() <= SPECK {
                Err(Degenerate.at(to))
            } else {
                Ok(SpaceCurve::Line { from, to })
            }
        };
        let curves = points.windows(2).map(line).collect::<Result<_, _>>()?;
        Self::checked(curves)
    }

    /// Circular arc through three points
    pub fn arc_through(from: V3, middle: V3, to: V3) -> Result<Self, ShapeError> {
        all_in_reach(&[from, middle, to])?;
        let a = middle - from;
        let b = to - from;
        if a.len() <= SPECK || b.len() <= SPECK || (to - middle).len() <= SPECK {
            return Err(Degenerate.at(to));
        }
        let up = a.cross(b);
        if up.len() <= 1e-9 * a.len() * b.len() {
            return Err(StraightArc.at(middle));
        }
        let plane = Plane::new(from, Direction::new(a)?, Direction::new(up)?)?;
        let flat = Curve::arc_through(v2(0.0, 0.0), plane.to_local(middle), plane.to_local(to))
            .map_err(|e| in_space(e, plane))?;
        Self::of(flat.in_plane(plane, from, to))
    }

    /// Circular arc that leaves a point in a direction
    pub fn tangent_arc(from: V3, leave: Direction, to: V3) -> Result<Self, ShapeError> {
        all_in_reach(&[from, to])?;
        let way = to - from;
        if way.len() <= SPECK {
            return Err(Degenerate.at(to));
        }
        let up = leave.vector().cross(way);
        if up.len() <= 1e-9 * way.len() {
            return Err(StraightArc.at(to));
        }
        let plane = Plane::new(from, leave, Direction::new(up)?)?;
        // the way out runs along sketch x, so the center lies on sketch y
        let chord = plane.to_local(to);
        let side = 2.0 * v2(1.0, 0.0).left().dot(chord);
        let center = v2(1.0, 0.0).left() * (chord.dot(chord) / side);
        let flat = circle_arc(v2(0.0, 0.0), chord, center, side < 0.0);
        Self::of(flat.in_plane(plane, from, to))
    }

    /// Full circle around an axis
    pub fn circle(radius: f64, options: TurnOptions) -> Result<Self, ShapeError> {
        Self::ellipse(radius, radius, options)
    }

    /// Full ellipse around an axis
    pub fn ellipse(rx: f64, ry: f64, options: TurnOptions) -> Result<Self, ShapeError> {
        Self::ellipse_arc(rx, ry, 0.0, 360.0, options)
    }

    /// Part of an ellipse between two angles in degrees, counterclockwise when the second one is
    /// larger
    pub fn ellipse_arc(
        rx: f64,
        ry: f64,
        from: f64,
        to: f64,
        options: TurnOptions,
    ) -> Result<Self, ShapeError> {
        let plane = options.plane()?;
        let flat = Curve::ellipse_arc(v2(0.0, 0.0), rx, ry, from, to, 0.0)
            .map_err(|e| in_space(e, plane))?;
        Self::of(flat.on(plane))
    }

    /// Screw line that climbs by `pitch` per turn along its axis
    pub fn helix(
        pitch: f64,
        height: f64,
        radius: f64,
        hand: Hand,
        options: TurnOptions,
    ) -> Result<Self, ShapeError> {
        let sizes = [pitch, height, radius];
        if !sizes.iter().all(|&s| s <= REACH) {
            return Err(OutOfReach.into());
        }
        if !sizes.iter().all(|&s| s > SPECK) {
            return Err(Degenerate.at(options.at));
        }
        let turns = height / pitch;
        if turns > MOST_POINTS as f64 {
            return Err(TooFine.into());
        }
        let plane = options.plane()?;
        let u = plane.x().vector() * radius;
        let v = plane.y().vector()
            * match hand {
                Hand::Right => radius,
                Hand::Left => -radius,
            };
        let rise = plane.normal().vector() * (pitch / TAU);
        // one curve per turn, so that every one of them gets enough facets
        let count = (turns - 1e-9).ceil().max(1.0) as usize;
        let mut from = options.at + u;
        let mut curves = Vec::with_capacity(count);
        for i in 0..count {
            let start = TAU * i as f64;
            let sweep = if i + 1 == count {
                TAU * turns - start
            } else {
                TAU
            };
            let (s, k) = sin_cos(start + sweep);
            let to = options.at + u * k + v * s + rise * (start + sweep);
            all_in_reach(&[to])?;
            curves.push(SpaceCurve::Turn {
                from,
                to,
                center: options.at,
                u,
                v,
                rise,
                start,
                sweep,
            });
            from = to;
        }
        Self::checked(curves)
    }

    /// Bezier curve with its control points, the first and last of which it reaches
    ///
    /// Up to four points give the exact curve. With more it follows cubic pieces within 0.00001 mm
    pub fn bezier(points: &[V3]) -> Result<Self, ShapeError> {
        let [first, .., last] = *points else {
            return Err(Degenerate.into());
        };
        all_in_reach(points)?;
        let way = points
            .windows(2)
            .fold(0.0, |sum, w| sum + (w[1] - w[0]).len());
        if way <= SPECK {
            return Err(Degenerate.at(first));
        }
        match *points {
            [from, to] => Self::line(from, to),
            [from, middle, to] => Self::of(SpaceCurve::Bezier {
                from,
                a: from + (middle - from) * (2.0 / 3.0),
                b: to + (middle - to) * (2.0 / 3.0),
                to,
            }),
            [from, a, b, to] => Self::of(SpaceCurve::Bezier { from, a, b, to }),
            _ => {
                let mut count = 2;
                while count <= 1024 {
                    let (curves, worst) = cubics_along(points, count);
                    if worst <= 1e-5 {
                        return Self::checked(curves);
                    }
                    count *= 2;
                }
                Err(TooFine.at(last))
            }
        }
    }

    /// Smooth curve through all points in their order
    pub fn through(points: &[V3]) -> Result<Self, ShapeError> {
        Self::smooth(points, Ends::Open)
    }

    /// Smooth closed curve through at least three points, which goes on without a corner from the
    /// last one to the first
    pub fn ring_through(points: &[V3]) -> Result<Self, ShapeError> {
        let all: Vec<V3> = points.iter().chain(points.first()).copied().collect();
        Self::smooth(&all, Ends::Closed)
    }

    fn smooth(points: &[V3], ends: Ends) -> Result<Self, ShapeError> {
        let slopes = slopes_through(points, ends)?;
        let curves = points
            .windows(2)
            .zip(slopes.windows(2))
            .map(|(p, s)| {
                let third = (p[1] - p[0]).len() / 3.0;
                SpaceCurve::Bezier {
                    from: p[0],
                    a: p[0] + s[0] * third,
                    b: p[1] - s[1] * third,
                    to: p[1],
                }
            })
            .collect();
        Self::checked(curves)
    }

    /// Joins wires end to end, in any order
    ///
    /// The first wire keeps its way and others are turned round where needed. Where several wires
    /// could go on, the earliest one does, so wires that are in order stay so. Ends may be 0.00002 mm
    /// apart
    pub fn joined<'a>(wires: impl IntoIterator<Item = &'a Self>) -> Result<Self, ShapeError> {
        let mut left: Vec<&Self> = wires.into_iter().collect();
        if left.is_empty() {
            return Err(Nothing.into());
        }
        let count = left.iter().map(|w| w.curves.len()).sum();
        let first = left.remove(0);
        // wires after the first one, and those before it from its start backward. Only the result is a
        // copy of their curves, as all of them together can fill the memory
        let mut after = vec![(first, Way::Onward)];
        let mut before: Vec<(&Self, Way)> = Vec::new();
        let (mut start, mut end) = (first.first_place(), first.last_place());
        while !left.is_empty() {
            if let Some((w, way)) = next_wire(&mut left, end) {
                after.push((w, way));
                end = w.far_place(way);
            } else if let Some((w, way)) = next_wire(&mut left, start) {
                before.push((w, way));
                start = w.far_place(way);
            } else {
                return Err(Apart.at(end));
            }
        }
        let mut curves = Vec::with_capacity(count);
        for (w, way) in before.into_iter().rev() {
            match way {
                Way::Onward => curves.extend(w.curves.iter().rev().map(|c| c.reversed())),
                // turned round twice, as that shows in the last digits of the angles of an arc
                Way::Backward => curves.extend(w.curves.iter().map(|c| c.reversed().reversed())),
            }
        }
        for (w, way) in after {
            match way {
                Way::Onward => curves.extend_from_slice(&w.curves),
                Way::Backward => curves.extend(w.curves.iter().rev().map(|c| c.reversed())),
            }
        }
        Self::chained(curves)
    }

    /// Where the wire ends when it is run through this way
    fn far_place(&self, way: Way) -> V3 {
        match way {
            Way::Onward => self.last_place(),
            Way::Backward => self.first_place(),
        }
    }

    /// The curves in order
    pub fn curves(&self) -> &[SpaceCurve] {
        &self.curves
    }

    /// Where the wire starts
    pub fn first_place(&self) -> V3 {
        self.curves[0].from_point()
    }

    /// Where the wire ends
    pub fn last_place(&self) -> V3 {
        self.curves[self.curves.len() - 1].to_point()
    }

    /// Whether the wire ends where it starts
    pub fn is_closed(&self) -> bool {
        (self.first_place() - self.last_place()).len() <= MEET
    }

    /// Length in mm
    pub fn length(&self) -> f64 {
        self.curves.iter().fold(0.0, |sum, c| sum + c.length())
    }

    /// The same wire in the other direction
    #[must_use]
    pub fn reversed(&self) -> Self {
        Self {
            curves: self.curves.iter().rev().map(|c| c.reversed()).collect(),
        }
    }

    /// The curve at a share of the length, and the place on it
    fn spot(&self, share: f64) -> Result<(SpaceCurve, f64), ShapeError> {
        if !(0.0..=1.0).contains(&share) {
            return Err(OutOfReach.into());
        }
        let mut left = share * self.length();
        let last = self.curves.len() - 1;
        for (i, &c) in self.curves.iter().enumerate() {
            let n = c.length();
            if left > n && i < last {
                left -= n;
                continue;
            }
            if left >= n {
                return Ok((c, 1.0));
            }
            // the length grows steadily along the curve, so halving finds the place
            let (mut low, mut high) = (0.0, 1.0);
            for _ in 0..50 {
                let mid = 0.5 * (low + high);
                if c.length_between(0.0, mid) < left {
                    low = mid;
                } else {
                    high = mid;
                }
            }
            return Ok((c, 0.5 * (low + high)));
        }
        Ok((self.curves[last], 1.0))
    }

    /// The point at a share of the length, from 0 at the start to 1 at the end
    pub fn at(&self, share: f64) -> Result<V3, ShapeError> {
        self.spot(share).map(|(c, t)| c.at(t))
    }

    /// The direction of travel at a share of the length
    pub fn tangent(&self, share: f64) -> Result<Direction, ShapeError> {
        self.spot(share).map(|(c, t)| c.tangent(t))
    }

    /// Points along the wire that keep straight lines between them within the tolerance
    ///
    /// The first point of a closed wire comes again at the end
    pub fn points(&self, tolerance: Tolerance) -> Result<Vec<V3>, ShapeError> {
        let mut out = vec![self.first_place()];
        for c in &self.curves {
            let n = c.facets(tolerance);
            if n > MOST_POINTS || out.len() + n > MOST_TRIANGLES {
                return Err(TooFine.at(c.from_point()));
            }
            out.extend((1..=n).map(|i| c.at(i as f64 / n as f64)));
        }
        Ok(out)
    }

    /// Moves, turns, mirrors or stretches the wire
    pub fn moved(&self, m: Affine) -> Result<Self, ShapeError> {
        let curves: Vec<SpaceCurve> = self.curves.iter().map(|c| c.moved(m)).collect();
        let is_in_reach = curves.iter().all(|c| {
            let places = [c.from_point(), c.at(0.5), c.to_point()];
            places.iter().all(|p| p.is_in_reach())
        });
        if is_in_reach && m.flattens() {
            return Err(Singular.into());
        }
        // a shrunk wire keeps every curve that it had
        let is_lost =
            |(old, new): &(&SpaceCurve, &SpaceCurve)| old.length() > SPECK && new.length() <= SPECK;
        let lost = self.curves.iter().zip(&curves).find(is_lost);
        match lost {
            Some((_, new)) if is_in_reach => Err(Degenerate.at(new.from_point())),
            _ => Self::checked(curves),
        }
    }

    /// The curves of a sketch on a plane. The sketch is not empty
    pub(crate) fn on_plane(curves: &[Curve], plane: Plane) -> Result<Self, ShapeError> {
        Self::checked(curves.iter().map(|c| c.on(plane)).collect())
    }

    /// The box along the axes around the wire, found from its points within the tolerance
    pub fn bounds(&self, tolerance: Tolerance) -> Result<Bounds, ShapeError> {
        Ok(Bounds::of(&self.points(tolerance)?))
    }
}

/// Which way a wire is run through
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Way {
    /// From its start to its end
    Onward,
    /// From its end to its start
    Backward,
}

/// Takes the first of the wires that are left with an end at the place, and the way in which it starts
/// there
fn next_wire<'a>(left: &mut Vec<&'a Wire>, at: V3) -> Option<(&'a Wire, Way)> {
    let is_near = |p: V3| (p - at).len() <= MEET;
    let k = left
        .iter()
        .position(|w| is_near(w.first_place()) || is_near(w.last_place()))?;
    let w = left.remove(k);
    let way = if is_near(w.first_place()) {
        Way::Onward
    } else {
        Way::Backward
    };
    Some((w, way))
}

/// `count` cubics that touch the Bezier curve of any degree at their ends, and how far they leave
/// it between them
fn cubics_along(poles: &[V3], count: usize) -> (Vec<SpaceCurve>, f64) {
    let h = 1.0 / count as f64;
    let mut curves = Vec::with_capacity(count);
    let mut worst: f64 = 0.0;
    let (mut from, mut leave) = pole_at(poles, 0.0);
    for i in 1..=count {
        let (at, arrive) = pole_at(poles, i as f64 * h);
        let c = SpaceCurve::Bezier {
            from,
            a: from + leave * (h / 3.0),
            b: at - arrive * (h / 3.0),
            to: at,
        };
        for k in [0.25, 0.5, 0.75] {
            let (p, _) = pole_at(poles, ((i - 1) as f64 + k) * h);
            worst = worst.max((c.at(k) - p).len());
        }
        curves.push(c);
        (from, leave) = (at, arrive);
    }
    (curves, worst)
}

/// The place on a Bezier curve of any degree, and how fast it moves there
fn pole_at(poles: &[V3], t: f64) -> (V3, V3) {
    let mix = |a: V3, b: V3| a * (1.0 - t) + b * t;
    let mut row = poles.to_vec();
    while row.len() > 2 {
        row = row.windows(2).map(|w| mix(w[0], w[1])).collect();
    }
    (
        mix(row[0], row[1]),
        (row[1] - row[0]) * (poles.len() - 1) as f64,
    )
}

impl Curve {
    /// The curve in space, with its ends at the given places
    fn in_plane(self, plane: Plane, from: V3, to: V3) -> SpaceCurve {
        let m = Affine::onto(plane);
        match self {
            Self::Line { .. } => SpaceCurve::Line { from, to },
            Self::Arc {
                center,
                u,
                v,
                start,
                sweep,
                ..
            } => SpaceCurve::Turn {
                from,
                to,
                center: m.point(center.at_height(0.0)),
                u: m.vector(u.at_height(0.0)),
                v: m.vector(v.at_height(0.0)),
                rise: ORIGIN,
                start,
                sweep,
            },
            Self::Bezier { a, b, .. } => SpaceCurve::Bezier {
                from,
                a: m.point(a.at_height(0.0)),
                b: m.point(b.at_height(0.0)),
                to,
            },
        }
    }

    fn on(self, plane: Plane) -> SpaceCurve {
        self.in_plane(
            plane,
            plane.to_world(self.from_point()),
            plane.to_world(self.to_point()),
        )
    }
}

impl Path {
    /// The path as a wire on a plane
    pub fn on(&self, plane: Plane) -> Result<Wire, ShapeError> {
        if self.curves().is_empty() {
            return Err(ShapeErrorKind::Degenerate.at(plane.to_world(self.place())));
        }
        Wire::on_plane(self.curves(), plane)
    }
}

impl Loop {
    /// The loop as a closed wire on a plane
    pub fn on(&self, plane: Plane) -> Wire {
        Wire {
            curves: self.curves().iter().map(|c| c.on(plane)).collect(),
        }
    }
}
