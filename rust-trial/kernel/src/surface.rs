//! `cad/surface.blood` and `cad/curve.blood`, only what a Boolean does with surfaces

use crate::math::{ORIGIN, V2, V3};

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
    fn reversed(self) -> Curve {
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
}
