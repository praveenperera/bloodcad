//! Finds the curve of a turned face, and the faces that go on smoothly beyond its ends

use std::f64::consts::{PI, TAU};

use super::super::{LEAST_RADIUS, SkinError, SkinErrorKind, Span, upright};
use super::{CurveSpot, SMOOTH, Turned, bends_of, triangle_middle, turn_to, turned_line};
use crate::affine::Affine2;
use crate::curve::{Curve, MEET, by_place};
use crate::faces::FaceNumber;
use crate::ids::{Table, Triangle};
use crate::plane::{Axis, Direction};
use crate::solid::Solid;
use crate::surface::Surface;
use crate::tolerance::{LEVEL, SPECK};
use crate::trig::{atan2, cos, sin, sin_cos_degrees};
use crate::vector::{ORIGIN, V2, V3, v2};

/// The curve of a turned face with the material on its left, and how far to its right the face lies
#[derive(Clone, Copy)]
struct FaceCurve {
    curve: Curve,
    off: f64,
}

/// The distance of a point from the axis, and its place along it
pub(crate) fn seen_from(axis: Axis, p: V3) -> V2 {
    let at = axis.view(p);
    v2(at.out, at.along)
}

/// The range around `start` that some ranges cover without a gap
pub(crate) fn covered_around(mut spans: Vec<Span>, start: f64) -> Span {
    let mut covered = Span::at(start);
    spans.sort_by(|a, b| by_place(&a.low, &b.low));
    for x in &spans {
        if x.low <= covered.high + LEVEL {
            covered.high = covered.high.max(x.high);
        }
    }
    spans.sort_by(|a, b| by_place(&b.high, &a.high));
    for x in &spans {
        if x.high >= covered.low - LEVEL {
            covered.low = covered.low.min(x.low);
        }
    }
    covered
}

/// Whether a line from inside of a ball meets one of its facets, or an edge of it
fn is_hit_from(center: V3, way: V3, t: [V3; 3]) -> bool {
    let turns = [0, 1, 2].map(|k| (t[k] - center).cross(t[(k + 1) % 3] - center).dot(way));
    let least = LEVEL * way.len();
    let same = turns.iter().all(|&x| x >= -least) || turns.iter().all(|&x| x <= least);
    same && (triangle_middle(t) - center).dot(way) > 0.0
}

impl Surface {
    /// How far a round surface lies from a place beside an axis. `None` for one that does not run
    /// around the axis
    fn gap_beside(self, axis: Axis, p: V2) -> Option<f64> {
        match self {
            Self::Cylinder {
                axis: own, radius, ..
            } => own.is_along(axis).then(|| (p.x - radius).abs()),
            Self::Cone {
                axis: own, degrees, ..
            } => own.is_along(axis).then(|| {
                let (sine, cosine) = sin_cos_degrees(degrees);
                let along = (p.y - seen_from(axis, own.through).y)
                    * own.direction.vector().dot(axis.direction.vector());
                (p.x * cosine - along * sine).abs()
            }),
            Self::Sphere { center, radius, .. } => {
                let c = seen_from(axis, center);
                (c.x <= LEVEL).then(|| ((p - v2(0.0, c.y)).len() - radius).abs())
            }
            Self::Torus {
                axis: own,
                ring_radius,
                tube_radius,
                ..
            } => own.is_along(axis).then(|| {
                let middle = v2(ring_radius, seen_from(axis, own.through).y);
                ((p - middle).len() - tube_radius).abs()
            }),
            // its curve has ends, which tell
            Self::Turned { axis: own, .. } => own.is_along(axis).then_some(0.0),
            Self::Flat { .. } | Self::Free | Self::Unknown { .. } => None,
        }
    }
}

impl Solid {
    /// The corners of a triangle beside an axis, and the pole of a ball below it, which it reaches
    /// to as well
    pub(crate) fn corners_beside(&self, axis: Axis, t: Triangle) -> Vec<V2> {
        let c = self.triangle(t);
        let mut out = c.map(|p| seen_from(axis, p)).to_vec();
        if let Surface::Sphere { center, radius, .. } = self.faces().surfaces[self.faces().of[t]] {
            for way in [1.0, -1.0] {
                let pole = axis.direction.vector() * (way * radius);
                if is_hit_from(center, pole, c) {
                    out.push(seen_from(axis, center + pole));
                }
            }
        }
        out
    }

    /// The curve that makes a face around an axis. `None` for a face that does not run around it
    ///
    /// The surfaces without ends reach as far as the triangles of the face around `near`, a place on
    /// it
    fn turned_curve(&self, f: FaceNumber, axis: Axis, near: V2) -> Option<FaceCurve> {
        let surface = self.faces().surfaces[f];
        let on_axis = |own: Axis| own.is_along(axis).then_some(own);
        if let Surface::Turned {
            axis: own,
            curve,
            off,
        } = surface
        {
            let own = on_axis(own)?;
            let up = axis.direction.vector();
            let shift = (own.through - axis.through).dot(up);
            // seen from the other end of the axis, the material changes sides
            let curve = if own.direction.vector().dot(up) < 0.0 {
                let over = Affine2 {
                    x: v2(1.0, 0.0),
                    y: v2(0.0, -1.0),
                    origin: v2(0.0, shift),
                };
                curve.moved(over).reversed()
            } else {
                curve.moved(Affine2::shift(0.0, shift))
            };
            return Some(FaceCurve { curve, off });
        }
        let flat: Vec<Vec<V2>> = self
            .triangles()
            .filter(|&t| self.faces().of[t] == f)
            .map(|t| self.corners_beside(axis, t))
            .collect();
        if flat.is_empty() {
            return None;
        }
        let curve = match surface {
            Surface::Sphere {
                center,
                radius,
                hollow,
            } => {
                let away = (center - axis.through).cross(axis.direction.vector()).len();
                if away > LEVEL {
                    return None;
                }
                circle_below(&flat, near, seen_from(axis, center), radius, hollow)
            }
            Surface::Torus {
                axis: own,
                ring_radius,
                tube_radius,
                hollow,
            } => {
                let own = on_axis(own)?;
                let along = (own.through - axis.through).dot(axis.direction.vector());
                circle_below(&flat, near, v2(ring_radius, along), tube_radius, hollow)
            }
            Surface::Cylinder {
                axis: own,
                radius,
                hollow,
            } => {
                on_axis(own)?;
                line_below(&flat, near, v2(radius, 0.0), v2(0.0, 1.0), hollow)?
            }
            Surface::Cone {
                axis: own,
                degrees,
                hollow,
            } => {
                let own = on_axis(own)?;
                let (sine, cosine) = sin_cos_degrees(degrees);
                let opens = own.direction.vector().dot(axis.direction.vector()) > 0.0;
                let way = v2(sine, if opens { cosine } else { -cosine });
                // the material lies on the left of a line that rises
                let from = seen_from(axis, own.through);
                line_below(&flat, near, from, way, hollow == opens)?
            }
            _ => return None,
        };
        Some(FaceCurve { curve, off: 0.0 })
    }

    /// The surface around a place on a face, with the faces that go on smoothly beyond its ends.
    /// Also tells which faces those are
    pub(crate) fn turned_at(
        &self,
        face: FaceNumber,
        axis: Axis,
        at: V3,
        up: Direction,
    ) -> Result<(Turned, Table<FaceNumber, bool>), SkinError> {
        let place = seen_from(axis, at);
        let is_off_axis = place.x > LEAST_RADIUS;
        if !is_off_axis {
            return Err(SkinErrorKind::NoDirection.at(at));
        }
        let own_curve = self
            .turned_curve(face, axis, place)
            .ok_or(SkinErrorKind::CannotUnroll.at(at))?;
        let mut line = turned_line(own_curve.curve, own_curve.off);
        let own = Span {
            low: line[0].s,
            high: line[line.len() - 1].s,
        };
        let mut used = Table::filled(self.face_count(), false);
        used[face] = true;
        let mut more = true;
        while more {
            more = false;
            for f in used.ids() {
                if !used[f]
                    && let Some(longer) = self.gone_on(&line, f, axis)
                {
                    line = longer;
                    used[f] = true;
                    more = true;
                }
            }
        }
        let (first, last) = (line[0], line[line.len() - 1]);
        let closes =
            (first.at - last.at).len() <= MEET && turn_to(last.way, first.way).abs() <= SMOOTH;
        let direction = axis.direction.vector();
        let mut shape = Turned {
            through: axis.through,
            out: (at - (axis.through + direction * place.y)).unit(),
            around: ORIGIN,
            up: direction,
            radius: place.x,
            bends: bends_of(&line),
            line,
            own,
            lap: closes.then_some(last.s - first.s),
            surface: self.faces().surfaces[face],
            turn: Affine2::shift(0.0, 0.0),
        };
        let start = shape.nearest(place).s;
        for p in &mut shape.line {
            p.s -= start;
        }
        // a face that closes has no ends
        let is_whole = shape.lap.is_some_and(|all| own.length() >= all - LEVEL);
        shape.own = if is_whole {
            Span {
                low: f64::NEG_INFINITY,
                high: f64::INFINITY,
            }
        } else {
            Span {
                low: own.low - start,
                high: own.high - start,
            }
        };
        shape.around = shape.up.cross(shape.out);
        let here = shape.spot(0.0);
        shape.radius = here.at.x;
        let along = shape.out * here.way.x + shape.up * here.way.y;
        shape.turn = upright(up.vector().dot(shape.around), up.vector().dot(along), at)?;
        Ok((shape, used))
    }

    /// The line with the curve of another face at one of its ends, where both meet smoothly
    fn gone_on(&self, line: &[CurveSpot], f: FaceNumber, axis: Axis) -> Option<Vec<CurveSpot>> {
        [true, false].into_iter().find_map(|forward| {
            let end = if forward {
                line[line.len() - 1]
            } else {
                line[0]
            };
            let gap = self.faces().surfaces[f].gap_beside(axis, end.at)?;
            let comes_by = gap <= MEET;
            if !comes_by {
                return None;
            }
            let next = self.turned_curve(f, axis, end.at)?;
            let mut added = turned_line(next.curve, next.off);
            let joint = if forward {
                added[0]
            } else {
                added[added.len() - 1]
            };
            if (joint.at - end.at).len() > MEET || turn_to(joint.way, end.way).abs() > SMOOTH {
                return None;
            }
            let shift = end.s - joint.s;
            for p in &mut added {
                p.s += shift;
            }
            Some(if forward {
                [line, &added[1..]].concat()
            } else {
                [&added, &line[1..]].concat()
            })
        })
    }
}

/// The part of a circle beside an axis that the triangles of a face cover around a place
fn circle_below(flat: &[Vec<V2>], near: V2, center: V2, radius: f64, hollow: bool) -> Curve {
    let zero = near - center;
    let mut spans = Vec::with_capacity(3 * flat.len());
    for c in flat {
        let first = turn_to(zero, c[0] - center);
        let span = c.iter().fold(Span::at(first), |span, &p| {
            span.with(first + turn_to(c[0] - center, p - center))
        });
        spans.extend([-1.0, 0.0, 1.0].map(|turns| span.moved(turns * TAU)));
    }
    let mut reach = covered_around(spans, 0.0);
    if reach.length() >= TAU - LEVEL {
        reach = Span { low: -PI, high: PI };
    }
    let start = atan2(zero.y, zero.x);
    let (from, to) = if hollow {
        (start + reach.high, start + reach.low)
    } else {
        (start + reach.low, start + reach.high)
    };
    let (u, v) = (v2(radius, 0.0), v2(0.0, radius));
    let at_angle = |a: f64| center + u * cos(a) + v * sin(a);
    Curve::Arc {
        from: at_angle(from),
        to: at_angle(to),
        center,
        u,
        v,
        start: from,
        sweep: to - from,
    }
}

/// The part of a straight line that the triangles of a face cover around a place, upwards along the
/// axis or away from the tip of a cone
fn line_below(flat: &[Vec<V2>], near: V2, from: V2, way: V2, hollow: bool) -> Option<Curve> {
    let spans = flat
        .iter()
        .map(|c| Span::of(c[..3].iter().map(|&p| (p - from).dot(way))))
        .collect();
    let reach = covered_around(spans, (near - from).dot(way));
    let line = Curve::Line {
        from: from + way * reach.low,
        to: from + way * reach.high,
    };
    (reach.length() > SPECK).then(|| if hollow { line.reversed() } else { line })
}
