//! `cad/surface.blood`, with `outward_beside` of `feature_pick.blood` and `height_over` of `round_faces.blood`

use crate::math::{ORIGIN, V2, V3, atan2, v2};
use crate::plane::{Affine, Affine2, sides_of};
use crate::tolerance::LEVEL;
use crate::trig::{cos, sin, sin_cos_degrees};
use std::f64::consts::PI;

/// A line in space with a direction
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Axis {
    pub through: V3,
    pub direction: V3,
}

/// One edge of a sketch
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Curve {
    Line { from: V2, to: V2 },
    Arc { from: V2, to: V2, center: V2, u: V2, v: V2, start: f64, sweep: f64 },
    Bezier { from: V2, a: V2, b: V2, to: V2 },
}

impl Curve {
    /// The same curve run the other way
    pub fn reversed(self) -> Curve {
        match self {
            Curve::Line { from, to } => Curve::Line { from: to, to: from },
            Curve::Arc { from, to, center, u, v, start, sweep } => {
                Curve::Arc { from: to, to: from, center, u, v, start: start + sweep, sweep: -sweep }
            }
            Curve::Bezier { from, a, b, to } => Curve::Bezier { from: to, a: b, b: a, to: from },
        }
    }
}

/// The exact shape that the triangles of a face follow, and the side its material is on
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Surface {
    Flat { through: V3, outward: V3 },
    Cylinder { axis: Axis, radius: f64, hollow: bool },
    Cone { axis: Axis, degrees: f64, hollow: bool },
    Sphere { center: V3, radius: f64, hollow: bool },
    Torus { axis: Axis, ring_radius: f64, tube_radius: f64, hollow: bool },
    Turned { axis: Axis, curve: Curve, off: f64 },
    Free,
    Unknown { degrees: f64, within: f64, flat: bool },
}

impl Surface {
    /// The same surface with the material on its other side, as a cut leaves it
    pub fn flipped(self) -> Surface {
        match self {
            Surface::Flat { through, outward } => Surface::Flat { through, outward: ORIGIN.minus(outward) },
            Surface::Cylinder { axis, radius, hollow } => Surface::Cylinder { axis, radius, hollow: !hollow },
            Surface::Cone { axis, degrees, hollow } => Surface::Cone { axis, degrees, hollow: !hollow },
            Surface::Sphere { center, radius, hollow } => Surface::Sphere { center, radius, hollow: !hollow },
            Surface::Torus { axis, ring_radius, tube_radius, hollow } => {
                Surface::Torus { axis, ring_radius, tube_radius, hollow: !hollow }
            }
            Surface::Turned { axis, curve, off } => Surface::Turned { axis, curve: curve.reversed(), off: -off },
            Surface::Free => Surface::Free,
            Surface::Unknown { .. } => self,
        }
    }

    /// The surface after a move. One that is no longer of its kind becomes free
    pub fn moved(self, m: &Affine) -> Surface {
        self.moved_exactly(m).unwrap_or(Surface::Free)
    }

    fn moved_exactly(self, m: &Affine) -> Option<Surface> {
        Some(match self {
            Surface::Flat { through, outward } => {
                let (x, y) = sides_of(outward);
                let normal = m.vector(x).cross(m.vector(y)).unit();
                Surface::Flat {
                    through: m.point(through),
                    outward: if m.mirrors() { normal.times(-1.0) } else { normal },
                }
            }
            Surface::Cylinder { axis, radius, hollow } => {
                let (across, _) = m.stretch_around(axis.direction)?;
                Surface::Cylinder { axis: m.axis(axis), radius: radius * across, hollow }
            }
            Surface::Cone { axis, degrees, hollow } => {
                let (across, along) = m.stretch_around(axis.direction)?;
                let (s, c) = sin_cos_degrees(degrees);
                Surface::Cone { axis: m.axis(axis), degrees: atan2(s * across, c * along) * 180.0 / PI, hollow }
            }
            Surface::Sphere { center, radius, hollow } => {
                Surface::Sphere { center: m.point(center), radius: radius * m.even_stretch()?, hollow }
            }
            Surface::Torus { axis, ring_radius, tube_radius, hollow } => {
                let k = m.even_stretch()?;
                Surface::Torus {
                    axis: m.axis(axis),
                    ring_radius: ring_radius * k,
                    tube_radius: tube_radius * k,
                    hollow,
                }
            }
            Surface::Turned { axis, curve, off } => {
                let (across, along) = m.stretch_around(axis.direction)?;
                if off != 0.0 && (across - along).abs() > 1e-9 * across {
                    return None;
                }
                let scale = Affine2 { x: v2(across, 0.0), y: v2(0.0, along), origin: v2(0.0, 0.0) };
                Surface::Turned { axis: m.axis(axis), curve: curve.moved(&scale), off: off * across }
            }
            Surface::Free => Surface::Free,
            Surface::Unknown { degrees, within, flat } => {
                Surface::Unknown { degrees, within: within * m.most_stretch(), flat }
            }
        })
    }

    /// Whether two faces lie on one surface with the material on the same side
    pub fn is_flush_with(self, b: Surface) -> bool {
        match (self, b) {
            (Surface::Flat { through, outward }, Surface::Flat { through: other, outward: facing }) => {
                outward.minus(facing).len() <= 1e-9 && other.minus(through).dot(outward).abs() <= LEVEL
            }
            (
                Surface::Cylinder { axis, radius, hollow },
                Surface::Cylinder { axis: other, radius: size, hollow: inside },
            ) => hollow == inside && (radius - size).abs() <= LEVEL && axis.is_along(other),
            (
                Surface::Cone { axis, degrees, hollow },
                Surface::Cone { axis: other, degrees: angle, hollow: inside },
            ) => {
                hollow == inside
                    && (degrees - angle).abs() <= 1e-7
                    && other.through.minus(axis.through).len() <= LEVEL
                    && other.direction.minus(axis.direction).len() <= 1e-9
            }
            (
                Surface::Sphere { center, radius, hollow },
                Surface::Sphere { center: other, radius: size, hollow: inside },
            ) => hollow == inside && (radius - size).abs() <= LEVEL && other.minus(center).len() <= LEVEL,
            (
                Surface::Torus { axis, ring_radius, tube_radius, hollow },
                Surface::Torus { axis: other, ring_radius: ring, tube_radius: tube, hollow: inside },
            ) => {
                hollow == inside
                    && (ring_radius - ring).abs() <= LEVEL
                    && (tube_radius - tube).abs() <= LEVEL
                    && other.through.minus(axis.through).len() <= LEVEL
                    && axis.direction.cross(other.direction).len() <= 1e-9
            }
            (Surface::Turned { axis, curve, off }, Surface::Turned { axis: other, curve: next, off: away }) => {
                (off - away).abs() <= LEVEL
                    && other.through.minus(axis.through).len() <= LEVEL
                    && other.direction.minus(axis.direction).len() <= 1e-9
                    && [0.0, 0.25, 0.5, 0.75, 1.0].iter().all(|&t| curve.at(t).minus(next.at(t)).len() <= LEVEL)
                    && curve.kind() == next.kind()
            }
            _ => false,
        }
    }

    /// The exact way out of the material near a point, where the surface has one
    pub(crate) fn outward_beside(self, p: V3) -> Option<V3> {
        let (out, hollow) = match self {
            Surface::Flat { outward, .. } => (outward, false),
            Surface::Cylinder { axis, hollow, .. } => (squared(p.minus(axis.through), axis.direction), hollow),
            Surface::Cone { axis, degrees, hollow } => {
                let angle = degrees * PI / 180.0;
                let from = squared(p.minus(axis.through), axis.direction);
                if from.len() < 1e-9 {
                    return None;
                }
                (from.unit().times(cos(angle)).minus(axis.direction.times(sin(angle))), hollow)
            }
            Surface::Sphere { center, hollow, .. } => (p.minus(center), hollow),
            Surface::Torus { axis, ring_radius, hollow, .. } => {
                let from = p.minus(axis.through);
                (from.minus(squared(from, axis.direction).unit().times(ring_radius)), hollow)
            }
            Surface::Turned { axis, curve, .. } => {
                let place = axis.seen(p);
                let away = squared(p.minus(axis.through), axis.direction);
                let heading = curve.heading(curve.nearest(place).t);
                let out = v2(heading.y, -heading.x);
                if place.x < 1e-9 && out.x.abs() > 1e-6 {
                    return None;
                }
                let aside = if place.x < 1e-9 { ORIGIN } else { away.unit().times(out.x) };
                (axis.direction.times(out.y).plus(aside), false)
            }
            Surface::Free | Surface::Unknown { .. } => return None,
        };
        if out.len() < 1e-9 { None } else { Some(out.unit().times(if hollow { -1.0 } else { 1.0 })) }
    }

    /// How far a point lies outside of the surface
    pub(crate) fn height_over(self, p: V3) -> Option<f64> {
        let (over, hollow) = match self {
            Surface::Flat { through, outward } => (p.minus(through).dot(outward), false),
            Surface::Cylinder { axis, radius, hollow } => {
                (squared(p.minus(axis.through), axis.direction).len() - radius, hollow)
            }
            Surface::Cone { axis, degrees, hollow } => {
                let from = p.minus(axis.through);
                let (up, along) = sin_cos_degrees(degrees);
                (squared(from, axis.direction).len() * along - from.dot(axis.direction) * up, hollow)
            }
            Surface::Sphere { center, radius, hollow } => (p.minus(center).len() - radius, hollow),
            Surface::Torus { axis, ring_radius, tube_radius, hollow } => {
                let from = p.minus(axis.through);
                (from.minus(squared(from, axis.direction).unit().times(ring_radius)).len() - tube_radius, hollow)
            }
            Surface::Turned { axis, curve, off } => {
                let place = axis.seen(p);
                let near = curve.nearest(place);
                let heading = curve.heading(near.t);
                (place.minus(near.at).dot(v2(heading.y, -heading.x)) - off, false)
            }
            Surface::Free | Surface::Unknown { .. } => return None,
        };
        Some(if hollow { -over } else { over })
    }
}

/// The part of a vector that is square to a direction
pub(crate) fn squared(v: V3, along: V3) -> V3 {
    v.minus(along.times(v.dot(along)))
}

impl Axis {
    fn is_along(self, b: Axis) -> bool {
        let between = b.through.minus(self.through);
        self.direction.cross(b.direction).len() <= 1e-9 && between.cross(self.direction).len() <= LEVEL
    }
    /// Distance from the axis and place along it
    fn seen(self, p: V3) -> V2 {
        let arm = p.minus(self.through);
        let along = arm.dot(self.direction);
        v2(arm.minus(self.direction.times(along)).len(), along)
    }
}
