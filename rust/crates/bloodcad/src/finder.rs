//! Descriptions of faces, edges and corners

use std::fmt;

use bloodcad_kernel::{self as kernel, FaceName};
use bloodcad_units::{Angle, Area, Length};

use crate::face::{Corner, Edge, Face};
use crate::place::{Direction, Plane};
use crate::point::Point3;

macro_rules! finders {
    ($($(#[$doc:meta])* $name:ident($inner:ident) over $part:ident, $(#[$make_doc:meta])* $make:ident;)+) => {$(
        $(#[$doc])*
        ///
        /// Every call narrows it, so all conditions have to hold. It holds no solid, so a model can
        /// use it at every size
        #[derive(Clone, Debug, Default)]
        pub struct $name(pub(crate) kernel::$inner);

        $(#[$make_doc])*
        pub fn $make() -> $name {
            $name::default()
        }

        impl $name {
            /// What fits at least one of the finders too
            #[must_use]
            pub fn any_of(self, others: impl IntoIterator<Item = Self>) -> Self {
                Self(self.0.any_of(others.into_iter().map(|f| f.0).collect()))
            }

            /// What does not fit the other one
            #[must_use]
            pub fn not(self, other: Self) -> Self {
                Self(self.0.not(other.0))
            }

            /// What fits both
            #[must_use]
            pub fn and(self, other: Self) -> Self {
                Self(self.0.and(other.0))
            }

            /// What fits this one or the other one
            #[must_use]
            pub fn or(self, other: Self) -> Self {
                Self(self.0.or(other.0))
            }

            /// What lies wholly in a box between any two opposite corners
            #[must_use]
            pub fn within(self, a: impl Into<Point3>, b: impl Into<Point3>) -> Self {
                Self(self.0.within(a.into().into(), b.into().into()))
            }

            /// Those whose nearest place is this far from a point. A distance of zero finds those
            /// that go through it
            #[must_use]
            pub fn at_distance(self, distance: Length, from: impl Into<Point3>) -> Self {
                Self(self.0.at_distance(distance.in_mm(), from.into().into()))
            }

            /// Those of a list
            #[must_use]
            pub fn among<'a>(self, list: impl IntoIterator<Item = &'a $part>) -> Self {
                Self(self.0.among(list.into_iter().map($part::kernel)))
            }
        }

        /// What it asks for, in words
        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                self.0.fmt(f)
            }
        }
    )+};
}

finders! {
    /// A description of faces, as `faces().flat().facing(Direction::Z)`
    FaceFinder(FaceFinder) over Face,
    /// All faces, to narrow down
    faces;
    /// A description of edges, as `edges().round().with_radius(mm(3.0))`
    EdgeFinder(EdgeFinder) over Edge,
    /// All edges, to narrow down
    edges;
    /// A description of corners, as `corners().at((mm(1.0), mm(2.0), mm(3.0)))`
    CornerFinder(VertexFinder) over Corner,
    /// All corners, to narrow down
    corners;
}

impl FaceFinder {
    /// Faces in one plane
    #[must_use]
    pub fn flat(self) -> Self {
        Self(self.0.flat())
    }

    /// Faces that are not flat
    #[must_use]
    pub fn round(self) -> Self {
        Self(self.0.round())
    }

    /// Parts of a cylinder, such as the wall of a hole
    #[must_use]
    pub fn cylinder(self) -> Self {
        Self(self.0.cylinder())
    }

    /// Parts of a cone
    #[must_use]
    pub fn cone(self) -> Self {
        Self(self.0.cone())
    }

    /// Parts of a ball
    #[must_use]
    pub fn sphere(self) -> Self {
        Self(self.0.sphere())
    }

    /// Parts of a ring with a round tube, such as a rounded rim
    #[must_use]
    pub fn torus(self) -> Self {
        Self(self.0.torus())
    }

    /// Pieces of the faces with this name. Several names find the faces that have all of them
    #[must_use]
    pub fn named(self, name: &FaceName) -> Self {
        Self(self.0.named(name.clone()))
    }

    /// Faces that look along a direction
    ///
    /// A round face counts by its mean direction. One that goes all the way around a line and leaves it
    /// free, such as the shoulder of a bottle or a rounded rim, has none and never fits
    #[must_use]
    pub fn facing(self, way: Direction) -> Self {
        self.facing_up_to(way, Angle::ZERO)
    }

    /// Faces that look along a direction, up to an angle off
    #[must_use]
    pub fn facing_up_to(self, way: Direction, off: Angle) -> Self {
        Self(self.0.facing(way.0, off.in_degrees()))
    }

    /// Faces that look along a direction or against it
    #[must_use]
    pub fn along(self, way: Direction) -> Self {
        Self(self.0.in_direction(way.0, 0.0))
    }

    /// Flat faces whose direction is exactly this far from another one or its opposite
    #[must_use]
    pub fn at_angle(self, way: Direction, angle: Angle) -> Self {
        Self(self.0.at_angle(way.0, angle.in_degrees()))
    }

    /// Faces of this area, up to 0.001 mm2 off
    #[must_use]
    pub fn with_area(self, area: Area) -> Self {
        Self(self.0.with_area(area.in_mm2()))
    }

    /// Parts of a cylinder or ball of this radius, up to 0.001 mm off
    #[must_use]
    pub fn with_radius(self, radius: Length) -> Self {
        Self(self.0.with_radius(radius.in_mm()))
    }

    /// Faces that lie in a plane, whichever way they look
    #[must_use]
    pub fn on_plane(self, plane: Plane) -> Self {
        Self(self.0.on_plane(plane.0))
    }

    /// Faces that share an edge with a face that fits the other finder
    #[must_use]
    pub fn beside(self, other: Self) -> Self {
        Self(self.0.beside(other.0))
    }
}

impl EdgeFinder {
    /// Straight edges
    #[must_use]
    pub fn straight(self) -> Self {
        Self(self.0.straight())
    }

    /// Circles and parts of circles
    #[must_use]
    pub fn round(self) -> Self {
        Self(self.0.round())
    }

    /// Edges that are neither straight nor part of a circle
    #[must_use]
    pub fn curved(self) -> Self {
        Self(self.0.curved())
    }

    /// Edges without ends, such as the rim of a cylinder
    #[must_use]
    pub fn closed(self) -> Self {
        Self(self.0.closed())
    }

    /// Edges that stick out, as on a box
    #[must_use]
    pub fn convex(self) -> Self {
        Self(self.0.convex())
    }

    /// Inner edges, as between a wall and a floor
    #[must_use]
    pub fn concave(self) -> Self {
        Self(self.0.concave())
    }

    /// Edges that run along a direction or against it, measured at half their length
    #[must_use]
    pub fn along(self, way: Direction) -> Self {
        Self(self.0.in_direction(way.0, 0.0))
    }

    /// Edges at exactly this angle to a direction or its opposite, measured at half their length
    #[must_use]
    pub fn at_angle(self, way: Direction, angle: Angle) -> Self {
        Self(self.0.at_angle(way.0, angle.in_degrees()))
    }

    /// Edges of this length, up to 0.001 mm off
    #[must_use]
    pub fn with_length(self, length: Length) -> Self {
        Self(self.0.with_length(length.in_mm()))
    }

    /// Parts of a circle with this radius, up to 0.001 mm off
    #[must_use]
    pub fn with_radius(self, radius: Length) -> Self {
        Self(self.0.with_radius(radius.in_mm()))
    }

    /// Edges where the angle through the material lies between two angles, both included
    #[must_use]
    pub fn with_angle(self, from: Angle, to: Angle) -> Self {
        Self(self.0.with_angle(from.in_degrees(), to.in_degrees()))
    }

    /// Edges that lie in a plane
    #[must_use]
    pub fn on_plane(self, plane: Plane) -> Self {
        Self(self.0.on_plane(plane.0))
    }

    /// Edges of a face that fits
    #[must_use]
    pub fn beside(self, face: FaceFinder) -> Self {
        Self(self.0.beside(face.0))
    }

    /// Edges with a face that fits `one` on one side and a face that fits `other` on the other side
    #[must_use]
    pub fn between(self, one: FaceFinder, other: FaceFinder) -> Self {
        Self(self.0.between(one.0, other.0))
    }
}

impl CornerFinder {
    /// The corner at a place, up to 0.0001 mm off
    #[must_use]
    pub fn at(self, place: impl Into<Point3>) -> Self {
        Self(self.0.at(place.into().into()))
    }

    /// Corners of a face that fits
    #[must_use]
    pub fn beside(self, face: FaceFinder) -> Self {
        Self(self.0.beside(face.0))
    }
}

/// Which part comes first
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Order {
    /// The largest area or length
    Largest,
    /// The smallest area or length
    Smallest,
    /// The center farthest along a direction. `Farthest(Direction::Z)` gives the highest
    Farthest(Direction),
    /// The nearest to a point
    Nearest(Point3),
}

impl Order {
    pub(crate) fn kernel(self) -> kernel::FinderOrder {
        match self {
            Self::Largest => kernel::FinderOrder::Largest,
            Self::Smallest => kernel::FinderOrder::Smallest,
            Self::Farthest(way) => kernel::FinderOrder::Farthest(way.0),
            Self::Nearest(place) => kernel::FinderOrder::Nearest(place.into()),
        }
    }
}
