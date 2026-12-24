//! Faces, edges and corners of a solid

use std::fmt;
use std::sync::Arc;

use bloodcad_kernel::{self as kernel, EdgeKind};
use bloodcad_units::{Angle, Area, Length};

use crate::bounds::Bounds3;
use crate::place::{Axis, Direction, Plane};
use crate::point::Point3;

/// The exact surface that a face follows. `hollow` means that the material lies around it, as in a
/// hole
#[derive(Clone, Copy, Debug, PartialEq)]
#[expect(missing_docs, reason = "the variants explain their fields")]
pub enum Surface {
    /// A plane that faces away from the material
    Flat(Plane),
    /// The axis runs either way
    Cylinder {
        axis: Axis,
        radius: Length,
        hollow: bool,
    },
    /// The axis starts at the tip and runs into the cone. `half_angle` is between axis and side
    Cone {
        axis: Axis,
        half_angle: Angle,
        hollow: bool,
    },
    /// All points at one distance from the center
    Sphere {
        center: Point3,
        radius: Length,
        hollow: bool,
    },
    /// A tube around a circle, with the radius of its middle line and that of the tube
    Torus {
        axis: Axis,
        ring: Length,
        tube: Length,
        hollow: bool,
    },
    /// A curve turned around an axis, such as the side of a vase
    Turned { axis: Axis },
    /// Any other shape. Only the triangles tell where it is
    Free,
}

impl From<kernel::Axis> for Axis {
    fn from(a: kernel::Axis) -> Self {
        Self {
            through: a.through.into(),
            direction: Direction(a.direction),
        }
    }
}

impl From<kernel::Surface> for Surface {
    fn from(s: kernel::Surface) -> Self {
        match s {
            kernel::Surface::Flat { through, outward } => {
                // a face lies in reach, so the origin of its plane does too
                Plane::facing(through, Direction(outward)).map_or(Self::Free, Self::Flat)
            }
            kernel::Surface::Cylinder {
                axis,
                radius,
                hollow,
            } => Self::Cylinder {
                axis: axis.into(),
                radius: Length::mm(radius),
                hollow,
            },
            kernel::Surface::Cone {
                axis,
                degrees,
                hollow,
            } => Self::Cone {
                axis: axis.into(),
                half_angle: Angle::degrees(degrees),
                hollow,
            },
            kernel::Surface::Sphere {
                center,
                radius,
                hollow,
            } => Self::Sphere {
                center: center.into(),
                radius: Length::mm(radius),
                hollow,
            },
            kernel::Surface::Torus {
                axis,
                ring_radius,
                tube_radius,
                hollow,
            } => Self::Torus {
                axis: axis.into(),
                ring: Length::mm(ring_radius),
                tube: Length::mm(tube_radius),
                hollow,
            },
            kernel::Surface::Turned { axis, .. } => Self::Turned { axis: axis.into() },
            kernel::Surface::Free | kernel::Surface::Unknown { .. } => Self::Free,
        }
    }
}

/// One face of a solid
///
/// It belongs to the solid that it was found on, and every other one refuses it
#[derive(Clone, Debug)]
pub struct Face(pub(crate) Arc<kernel::Face>);

impl Face {
    pub(crate) fn of_kernel(f: &kernel::Face) -> Self {
        Self(Arc::new(f.clone()))
    }

    pub(crate) fn kernel(&self) -> &kernel::Face {
        &self.0
    }

    /// The surface that it follows
    pub fn surface(&self) -> Surface {
        self.0.surface().into()
    }

    /// Its area
    pub fn area(&self) -> Area {
        Area::mm2(self.0.area())
    }

    /// Its balance point as a thin sheet. On a round face it lies off the surface
    pub fn center(&self) -> Point3 {
        self.0.center().into()
    }

    /// The smallest box around it
    pub fn bounds(&self) -> Bounds3 {
        Bounds3(self.0.bounds())
    }

    /// The mean direction away from the material
    ///
    /// A face that goes all the way around a line and leaves it free has none, such as the side of a
    /// whole cylinder, the shoulder of a bottle or a rounded rim. A cap over the line has one, such
    /// as a dome
    pub fn outward(&self) -> Option<Direction> {
        self.0.outward().map(Direction)
    }

    /// Whether both are the same face of equal solids
    pub fn is_same(&self, other: &Self) -> bool {
        self.0.is_same(&other.0)
    }
}

/// What it is and where
impl fmt::Display for Face {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// The curve that an edge follows
#[derive(Clone, Copy, Debug, PartialEq)]
#[expect(missing_docs, reason = "the variants explain their fields")]
pub enum EdgeShape {
    /// On one line
    Straight { along: Direction },
    /// Part of a circle, or a whole one
    Round {
        center: Point3,
        axis: Direction,
        radius: Length,
        whole: bool,
    },
    /// Any other curve
    Curved,
}

/// One edge of a solid, where two faces meet
///
/// It belongs to the solid that it was found on, and every other one refuses it
#[derive(Clone, Debug)]
pub struct Edge(Arc<kernel::Edge>);

impl Edge {
    pub(crate) fn of_kernel(e: &kernel::Edge) -> Self {
        Self(Arc::new(e.clone()))
    }

    pub(crate) fn kernel(&self) -> &kernel::Edge {
        &self.0
    }

    /// The curve that it follows
    pub fn shape(&self) -> EdgeShape {
        match self.0.kind() {
            EdgeKind::Straight { along } => EdgeShape::Straight {
                along: Direction(along),
            },
            EdgeKind::Round {
                center,
                axis,
                radius,
                whole,
            } => EdgeShape::Round {
                center: center.into(),
                axis: Direction(axis),
                radius: Length::mm(radius),
                whole,
            },
            EdgeKind::Curved => EdgeShape::Curved,
        }
    }

    /// Its length
    pub fn length(&self) -> Length {
        Length::mm(self.0.length())
    }

    /// The angle through the material: 90 degrees on a box, 270 between a wall and a floor
    pub fn angle(&self) -> Angle {
        Angle::degrees(self.0.angle())
    }

    /// Its balance point as a thin wire
    pub fn center(&self) -> Point3 {
        self.0.center().into()
    }

    /// Where it starts. A closed one starts anywhere
    pub fn start(&self) -> Point3 {
        self.0.start().into()
    }

    /// Where it ends, which is where it starts for a closed one
    pub fn end(&self) -> Point3 {
        self.0.end().into()
    }

    /// Whether it has no ends, as the rim of a cylinder
    pub fn is_closed(&self) -> bool {
        self.0.is_closed()
    }

    /// Whether both are the same edge of equal solids
    pub fn is_same(&self, other: &Self) -> bool {
        self.0.is_same(&other.0)
    }
}

/// What it is and where
impl fmt::Display for Edge {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// A corner of a solid, where edges end
#[derive(Clone, Copy, Debug)]
pub struct Corner(kernel::Vertex);

impl Corner {
    pub(crate) fn of_kernel(c: &kernel::Vertex) -> Self {
        Self(*c)
    }

    pub(crate) fn kernel(&self) -> &kernel::Vertex {
        &self.0
    }

    /// Its place
    pub fn at(&self) -> Point3 {
        self.0.at().into()
    }

    /// Whether both are the same corner of equal solids
    pub fn is_same(&self, other: &Self) -> bool {
        self.0.is_same(&other.0)
    }
}

/// Where it is
impl fmt::Display for Corner {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// Faces that a step works on. Never empty
#[derive(Clone, Debug, PartialEq)]
pub struct Faces(pub(crate) Arc<kernel::ChosenFaces>);

/// Edges that a step works on, such as those to round. Never empty
#[derive(Clone, Debug, PartialEq)]
pub struct Edges(pub(crate) Arc<kernel::ChosenEdges>);

impl From<&Face> for Faces {
    fn from(f: &Face) -> Self {
        Self(Arc::new(f.0.chosen()))
    }
}

impl From<&Faces> for Faces {
    fn from(faces: &Faces) -> Self {
        faces.clone()
    }
}

impl From<&Edge> for Edges {
    fn from(e: &Edge) -> Self {
        Self(Arc::new(e.0.chosen()))
    }
}
