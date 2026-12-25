//! Lines on the faces of a part: a path or a loop of a drawing as a wire that bends with the surface

use super::error::{DetailError, DetailErrorKind};
use crate::curve::Curve;
use crate::error::ShapeErrorKind;
use crate::path::{Loop, Path};
use crate::skin::{Base, LEAST_RADIUS, Skin, Unrolled};
use crate::tolerance::{JOIN, MOST_POINTS};
use crate::trig::{atan2, hypot, sin_cos, tan};
use crate::vector::{ORIGIN, V2, V3, v2};
use crate::wire::{SpaceCurve, Wire};

/// The largest distance between a wire and the drawing that it follows, in mm, at the places that
/// are looked at. Between them it can be a third more
const SLACK: f64 = 1e-5;

/// How far around the surface one piece of a wire may go, in radians
const MOST_TURN: f64 = 0.5;

/// The shortest piece of a curve, as a share of it
const LEAST_PIECE: f64 = 1e-6;

/// How far to both sides of a place its speed is measured, in mm
///
/// That is exact to a millionth of the speed on any radius that a drawing fits
const SPEED_STEP: f64 = 1e-3;

impl Path {
    /// The path as a wire on a face, which bends with the surface as a drawing does
    ///
    /// A straight line along a cylinder stays straight, across it it becomes a circle, and between
    /// them a helix, also for more than one turn. The curves keep to 0.00002 mm of the surface. On a
    /// cylinder, a cone or a ball they stay on that surface beyond its end, and do not go over to a
    /// smooth neighbor as a drawing can. On other turned faces they do, and go on straight from the
    /// last one
    pub fn on_skin(&self, on: &Skin) -> Result<Wire, DetailError> {
        if self.curves().is_empty() {
            let place = on.place(self.place(), 0.0);
            return Err(ShapeErrorKind::Degenerate.at(place).into());
        }
        on.wire(self.curves())
    }
}

impl Loop {
    /// The loop as a closed wire on a face, as [`Path::on_skin`]
    pub fn on_skin(&self, on: &Skin) -> Result<Wire, DetailError> {
        on.wire(self.curves())
    }
}

impl Curve {
    /// A length that the curve does not exceed
    fn longest_way(self) -> f64 {
        match self {
            Self::Line { from, to } => (to - from).len(),
            Self::Arc { u, v, sweep, .. } => hypot(u.len(), v.len()) * sweep.abs(),
            Self::Bezier { from, a, b, to } => (a - from).len() + (b - a).len() + (to - b).len(),
        }
    }

    /// Points whose hull holds the whole curve
    fn hull(self) -> Vec<V2> {
        match self {
            Self::Line { from, to } => vec![from, to],
            Self::Arc {
                from,
                to,
                center,
                u,
                v,
                start,
                sweep,
            } => {
                if sweep.abs() > 2.0 {
                    let r = hypot(u.len(), v.len());
                    return [(r, r), (-r, r), (-r, -r), (r, -r)]
                        .map(|(x, y)| center + v2(x, y))
                        .to_vec();
                }
                // the place where the tangents at both ends meet
                let (s, c) = sin_cos(start);
                vec![from, from + (v * c - u * s) * tan(sweep / 2.0), to]
            }
            Self::Bezier { from, a, b, to } => vec![from, a, b, to],
        }
    }
}

/// The place of a side next to the origin
fn nearest_to_origin(p: V2, q: V2) -> V2 {
    let along = q - p;
    let long = along.dot(along);
    if long > 0.0 {
        p + along * (-p.dot(along) / long).clamp(0.0, 1.0)
    } else {
        // a curve that ends where it starts has no side between its ends
        p
    }
}

impl Unrolled {
    /// Whether a point lies this close to the line behind the tip of a cone, where the angle jumps
    fn is_behind(&self, p: V2, near: f64) -> bool {
        matches!(self, Self::Cone { .. }) && p.y <= 0.0 && p.x.abs() <= near
    }
}

impl Base {
    /// An angle that the curve does not exceed on its way around the surface, in radians
    ///
    /// The way along a cylinder or towards the tip of a cone does not count, however long it is
    fn most_turn(&self, c: Curve) -> f64 {
        let shape = match self {
            Self::Unrolls(shape) => shape,
            Self::Ball(ball) => return c.longest_way() / ball.radius,
            Self::Turned(turned) => return c.longest_way() * turned.sharpest_turn(),
        };
        let hull: Vec<V2> = c.hull().into_iter().map(|p| shape.unrolled(p)).collect();
        let first = hull[0];
        let mut turns = (0.0_f64, 0.0_f64);
        for &p in &hull {
            let turn = match *shape {
                Unrolled::Flat(_) => return 0.0,
                Unrolled::Cylinder { radius, .. } => (p.x - first.x) / radius,
                Unrolled::Cone { sin, .. } => {
                    // a hull that reaches a quarter turn to one side could hold the tip
                    let is_ahead = first.dot(p) > 0.0;
                    if !is_ahead {
                        return f64::INFINITY;
                    }
                    atan2(first.cross(p), first.dot(p)) / sin
                }
            };
            turns = (turns.0.min(turn), turns.1.max(turn));
        }
        turns.1 - turns.0
    }

    /// Distance from the axis or the center at a point of the drawing
    fn radius_near(&self, p: V2) -> f64 {
        match self {
            Self::Unrolls(shape) => shape.radius_at(shape.unrolled(p), 0.0),
            Self::Ball(ball) => ball.radius,
            Self::Turned(shape) => shape.radius_at(shape.turn.vector(p).y, 0.0),
        }
    }

    /// Refuses a side of a drawing that reaches the tip of a cone or the line behind it, or too far
    /// around a ball
    fn check_side(&self, from: V2, to: V2) -> Result<(), DetailError> {
        match self {
            Self::Unrolls(shape) => {
                let (p, q) = (shape.unrolled(from), shape.unrolled(to));
                if shape.jumps(p, q) {
                    return Err(DetailErrorKind::OverlapsItself.at(shape.lifted(p)));
                }
                let inner = nearest_to_origin(p, q);
                let has_room = shape.radius_at(inner, 0.0) > LEAST_RADIUS;
                if matches!(shape, Unrolled::Cone { .. }) && !has_room {
                    return Err(DetailErrorKind::TooDeep.at(shape.lifted(inner)));
                }
                Ok(())
            }
            Self::Ball(ball) => ball.check_reach(&[from, to]),
            Self::Turned(shape) => shape.check_reach(&[from, to].map(|p| shape.turn.vector(p))),
        }
    }
}

/// A curve of a drawing without the step at an end that was moved onto its neighbor
///
/// An arc keeps its circle when that happens, for example where a Boolean cut it, and then its end
/// lies a little beside it: by up to 0.00006 mm in 62,000 arcs. No smooth piece follows such a
/// step, so the way is spread over the whole curve
#[derive(Clone, Copy)]
struct Followed {
    curve: Curve,
    /// How far the start and the end were moved
    moved: [V2; 2],
}

impl Followed {
    fn new(curve: Curve) -> Self {
        let way = |end: V2, t: f64| {
            let way = end - curve.raw(t);
            // rounding is no step
            if way.len() > JOIN { way } else { v2(0.0, 0.0) }
        };
        Self {
            curve,
            moved: [way(curve.from_point(), 0.0), way(curve.to_point(), 1.0)],
        }
    }

    fn at(self, t: f64) -> V2 {
        let p = self.curve.at(t);
        let [start, end] = self.moved;
        if t > 0.0 && t < 1.0 {
            p + start * (1.0 - t) + end * t
        } else {
            p
        }
    }

    fn velocity(self, t: f64) -> V2 {
        let [start, end] = self.moved;
        self.curve.velocity(t) + (end - start)
    }
}

/// A piece of a curve between two shares of it
#[derive(Clone, Copy)]
struct Piece {
    curve: Followed,
    from: f64,
    to: f64,
}

impl Skin {
    /// How fast the place on the surface moves along a curve of the drawing
    fn velocity(&self, c: Followed, t: f64) -> V3 {
        let v = c.velocity(t);
        let speed = v.len();
        let moves = speed > 1e-12;
        if !moves {
            return ORIGIN;
        }
        let step = v * (SPEED_STEP / speed);
        let p = c.at(t);
        (self.place(p + step, 0.0) - self.place(p - step, 0.0)) * (speed / (2.0 * SPEED_STEP))
    }

    fn wire(&self, curves: &[Curve]) -> Result<Wire, DetailError> {
        if let Base::Unrolls(Unrolled::Flat(plane)) = self.base {
            return Ok(Wire::on_plane(curves, plane)?);
        }
        let mut out = Vec::new();
        for &curve in curves {
            let whole = Piece {
                curve: Followed::new(curve),
                from: 0.0,
                to: 1.0,
            };
            self.follow(whole, &mut out)?;
        }
        Ok(Wire::chained(out)?)
    }

    /// Adds the curves that follow a piece of a drawing
    fn follow(&self, piece: Piece, out: &mut Vec<SpaceCurve>) -> Result<(), DetailError> {
        let Piece { curve, from, to } = piece;
        let (p, q) = (curve.at(from), curve.at(to));
        // a longer piece could go around the surface and still meet it at every place that is looked
        // at
        let is_short = self.base.most_turn(curve.curve.piece(from, to)) <= MOST_TURN;
        // only a line, or a short curve, stays close to the line between its ends
        if is_short || curve.curve.is_line() || self.base.radius_near(p) <= LEAST_RADIUS {
            self.base.check_side(p, q)?;
        }
        let (start, end) = (self.place(p, 0.0), self.place(q, 0.0));
        let third = (to - from) / 3.0;
        let bent = SpaceCurve::Bezier {
            from: start,
            a: start + self.velocity(curve, from) * third,
            b: end - self.velocity(curve, to) * third,
            to: end,
        };
        let is_close = |share: f64| {
            let wanted = self.place(curve.at(from + share * (to - from)), 0.0);
            (bent.at(share) - wanted).len() <= SLACK
        };
        if is_short && [0.2, 0.5, 0.7].into_iter().all(is_close) {
            out.push(bent);
            return Ok(());
        }
        if out.len() > MOST_POINTS || to - from < LEAST_PIECE {
            // a half that ends on the line behind the tip of a cone does not cross it, and never
            // fits
            if let Base::Unrolls(shape) = &self.base
                && shape.is_behind(shape.unrolled(p), (q - p).len() + 2.0 * SPEED_STEP)
            {
                return Err(DetailErrorKind::OverlapsItself.at(start));
            }
            return Err(DetailErrorKind::TooFine.at(start));
        }
        let middle = (from + to) / 2.0;
        self.follow(
            Piece {
                to: middle,
                ..piece
            },
            out,
        )?;
        self.follow(
            Piece {
                from: middle,
                ..piece
            },
            out,
        )
    }
}
