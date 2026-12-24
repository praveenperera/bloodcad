//! Planes and axes for mates, read from the faces and edges of a solid

use std::collections::HashSet;
use std::f64::consts::PI;

use super::{MateError, MateGeometry};
use crate::chosen::{ChosenEdges, ChosenFaces};
use crate::ids::Triangle;
use crate::plane::{Axis, Direction, Plane};
use crate::solid::Solid;
use crate::tolerance::SPECK;
use crate::trig::{atan2, cos, sin};
use crate::vector::{ORIGIN, V3};

/// How far a corner may be off a flat face, a line or a circle and still belong to it, in mm
const MATE_FLAT: f64 = 1e-4;
/// How far unit normals may lean and still count as square to an axis
const MATE_EVEN: f64 = 1e-5;
/// How far neighboring facets or pieces of an edge may turn and still count as round, in radians.
/// This is a circle of 12 pieces, and the little on top is for rounding. The corners of a box lie
/// on a circle too
const MATE_TURN: f64 = 30.001 * PI / 180.0;

impl Solid {
    /// The plane of a flat face or the axis of a cylinder, for a mate
    ///
    /// The plane goes through the middle of its area. The axis goes through the middle of its
    /// length, and points to the positive side of the world axis that it follows most. For a cone,
    /// choose one of its rims. A cylinder needs facets that turn by at most 30 degrees, and all
    /// chosen faces have to belong to it
    pub fn mate_faces(&self, faces: &ChosenFaces) -> Result<MateGeometry, MateError> {
        let triangles = faces.triangles_on(self)?;
        if let Some(plane) = self.plane_of(triangles)? {
            return Ok(MateGeometry::Flat(plane));
        }
        self.axis_of(triangles).map(MateGeometry::Line)
    }

    /// The plane that all triangles lie in, through the middle of their area
    fn plane_of(&self, triangles: &[Triangle]) -> Result<Option<Plane>, MateError> {
        // the largest triangle has the most accurate normal
        let larger = |best: Triangle, t: Triangle| {
            if self.normal(t).len() > self.normal(best).len() {
                t
            } else {
                best
            }
        };
        let largest = triangles.iter().copied().fold(triangles[0], larger);
        let normal = self.normal(largest).unit();
        let on = self.triangle(largest)[0];
        let (mut sum, mut weight) = (ORIGIN, 0.0);
        for &t in triangles {
            let size = self.normal(t).len();
            let corners = self.triangle(t).map(|p| p - on);
            if self.normal(t).dot(normal) <= 0.0
                || corners.iter().any(|p| normal.dot(*p).abs() > MATE_FLAT)
            {
                return Ok(None);
            }
            sum = corners.iter().fold(sum, |sum, &p| sum + p * (size / 3.0));
            weight += size;
        }
        let middle = on + sum * (1.0 / weight);
        Ok(Some(Plane::facing(middle, Direction::of_unit(normal))?))
    }

    /// The axis of the cylinder that all triangles lie on
    fn axis_of(&self, triangles: &[Triangle]) -> Result<Axis, MateError> {
        let seams = self.bent_seams(triangles)?;
        let longest = seams.iter().fold(ORIGIN, |best, [from, to]| {
            let along = *to - *from;
            if along.len() > best.len() {
                along
            } else {
                best
            }
        });
        if longest.len() <= MATE_FLAT {
            return Err(MateError::NoPlaneOrAxis);
        }
        let axis = positive(longest.unit());
        let leans = |&t: &Triangle| {
            let n = self.normal(t);
            n.dot(axis).abs() > MATE_EVEN * n.len() + SPECK * SPECK
        };
        if triangles.iter().any(leans) {
            return Err(MateError::NoPlaneOrAxis);
        }
        let flat = |p: V3| p - axis * axis.dot(p);
        let points: Vec<V3> = seams.iter().flatten().map(|&p| flat(p)).collect();
        let circle = Circle::through(&points)?;
        // a flat wall that runs into a round one leaves the circle, and a cut ends within a facet
        let corners = || triangles.iter().flat_map(|&t| self.triangle(t));
        let least = circle.radius * cos(MATE_TURN);
        let is_off = |p: V3| {
            let from = p - circle.center;
            let out = (from - axis * axis.dot(from)).len();
            out > circle.radius + MATE_FLAT || out < least
        };
        if corners().any(is_off) {
            return Err(MateError::NoPlaneOrAxis);
        }
        let heights = || corners().map(|p| axis.dot(p));
        let low = heights().fold(f64::INFINITY, f64::min);
        let high = heights().fold(f64::NEG_INFINITY, f64::max);
        Ok(Axis {
            through: circle.center + axis * ((low + high) / 2.0),
            direction: Direction::of_unit(axis),
        })
    }

    /// The edges between two of the triangles that lean against each other
    ///
    /// Only an edge between two facets lies on the curved surface itself. Others may come from a
    /// cut. Fails where facets turn too far to be round
    fn bent_seams(&self, triangles: &[Triangle]) -> Result<Vec<[V3; 2]>, MateError> {
        let chosen: HashSet<Triangle> = triangles.iter().copied().collect();
        let mut seams = Vec::new();
        for h in triangles.iter().flat_map(|t| t.sides()) {
            let beside = self.pair()[h].triangle();
            if !chosen.contains(&beside) {
                continue;
            }
            let [own, other] = [h.triangle(), beside].map(|t| self.normal(t).unit());
            let bend = own.cross(other).len();
            if bend <= MATE_EVEN {
                continue;
            }
            if atan2(bend, own.dot(other)) > MATE_TURN {
                return Err(MateError::NoPlaneOrAxis);
            }
            seams.push([self.corner(h), self.corner(h.after())]);
        }
        Ok(seams)
    }

    /// The axis along a straight edge or through a round one, for a mate
    ///
    /// The axis goes through the middle of the edge or circle, and points to the positive side of
    /// the world axis that it follows most. A round edge needs pieces that turn by at most 30
    /// degrees
    pub fn mate_edges(&self, edges: &ChosenEdges) -> Result<MateGeometry, MateError> {
        let sides = edges.sides_on(self)?;
        let pieces = || {
            sides
                .iter()
                .map(|&h| [self.corner(h), self.corner(h.after())])
        };
        let longest = pieces().map(|[p, q]| (q - p).len()).fold(0.0, f64::max);
        let points: Vec<V3> = pieces().flatten().collect();
        let a = farthest(&points, points[0]);
        let b = farthest(&points, a);
        let along = (b - a).unit();
        let is_straight = points
            .iter()
            .all(|&p| along.cross(p - a).len() <= MATE_FLAT);
        let (through, direction) = if is_straight {
            ((a + b) * 0.5, along)
        } else {
            let circle = Circle::through(&points)?;
            if longest > 2.0 * circle.radius * sin(MATE_TURN / 2.0) + MATE_FLAT {
                return Err(MateError::NoPlaneOrAxis);
            }
            (circle.center, circle.normal)
        };
        Ok(MateGeometry::Line(Axis {
            through,
            direction: Direction::of_unit(positive(direction)),
        }))
    }
}

/// The direction or its opposite, whichever has a positive largest part
fn positive(v: V3) -> V3 {
    let largest = if v.x.abs() >= v.y.abs() && v.x.abs() >= v.z.abs() {
        v.x
    } else if v.y.abs() >= v.z.abs() {
        v.y
    } else {
        v.z
    };
    if largest < 0.0 { v * -1.0 } else { v }
}

fn farthest(points: &[V3], from: V3) -> V3 {
    points.iter().fold(points[0], |best, &p| {
        if (p - from).len() > (best - from).len() {
            p
        } else {
            best
        }
    })
}

/// A circle that all points of a list lie on
struct Circle {
    center: V3,
    normal: V3,
    radius: f64,
}

impl Circle {
    fn through(points: &[V3]) -> Result<Self, MateError> {
        let a = farthest(points, points[0]);
        let u = farthest(points, a) - a;
        // the point farthest off the line between the first two leaves the least room for rounding
        let v = points.iter().map(|&p| p - a).fold(ORIGIN, |best, p| {
            if u.cross(p).len() > u.cross(best).len() {
                p
            } else {
                best
            }
        });
        let n = u.cross(v);
        if n.len() <= MATE_FLAT * u.len() {
            return Err(MateError::NoPlaneOrAxis);
        }
        let to_center = (v * u.dot(u) - u * v.dot(v)).cross(n) * (0.5 / n.dot(n));
        let circle = Self {
            center: a + to_center,
            normal: n.unit(),
            radius: to_center.len(),
        };
        let is_off = |&p: &V3| {
            let from = p - circle.center;
            (from.len() - circle.radius).abs() > MATE_FLAT
                || from.dot(circle.normal).abs() > MATE_FLAT
        };
        if points.iter().any(is_off) {
            return Err(MateError::NoPlaneOrAxis);
        }
        Ok(circle)
    }
}
