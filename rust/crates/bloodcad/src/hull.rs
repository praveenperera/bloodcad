//! Solids around others, sums of solids, and solids from flat faces

use bloodcad_kernel::{self as kernel, HullError, Id, PointId, Table, V3};
use bloodcad_units::Length;

use crate::fault::{Fault, FaultCode, InStep, Result};
use crate::place::Plane;
use crate::point::Point3;
use crate::solid::Solid;

/// How far a corner may lie off the plane of its face
const FLAT_ENOUGH_MM: f64 = 0.001;

/// What lies on each side of a plane. None where nothing does
#[derive(Clone, Debug)]
pub struct Halves {
    /// The side that the plane faces
    pub front: Option<Solid>,
    /// The side behind it
    pub back: Option<Solid>,
}

/// Hulls, sums, halves and solids from faces
impl Solid {
    /// The smallest solid without dents around several solids
    ///
    /// Curved faces take part with their facets, so the hull is as exact as the solids are
    pub fn hull(solids: &[Self]) -> Result<Self> {
        kernel::Solid::hull_of(solids.iter().map(|s| &*s.0)).around("hull")
    }

    /// The smallest solid without dents around points
    pub fn hull_of_points(points: &[Point3]) -> Result<Self> {
        let points: Vec<V3> = points.iter().map(|&p| p.into()).collect();
        kernel::Solid::hull_of_points(&points).around("hull of points")
    }

    /// Whether it has no dents
    pub fn is_convex(&self) -> bool {
        self.0.is_convex()
    }

    /// Everything that a tool covers while its origin moves through the solid, which is called a
    /// Minkowski sum
    ///
    /// A ball rounds every outer edge, and a block grows the solid along the axes. The solid may
    /// have any shape, although one with dents takes long. The tool may have none
    pub fn grown_by(&self, tool: &Self) -> Result<Self> {
        self.0.minkowski(&tool.0).around("Minkowski sum")
    }

    /// A solid from points and flat faces with any number of corners each
    ///
    /// Every face lists its corners by their number in `points`, counterclockwise seen from outside,
    /// or all faces the other way. Faces may have dents
    pub fn polyhedron(points: &[Point3], faces: &[Vec<usize>]) -> Result<Self> {
        let points: Table<PointId, V3> = points.iter().map(|&p| p.into()).collect();
        // any number past the last point is as wrong as the first one, which always fits
        let known = |&corner: &usize| PointId::new(corner.min(points.len()));
        let faces: Vec<Vec<PointId>> = faces
            .iter()
            .map(|face| face.iter().map(known).collect())
            .collect();
        kernel::Solid::polyhedron(&points, &faces, FLAT_ENOUGH_MM)
            .step("polyhedron")
            .map(Self::from_kernel)
    }

    /// Cuts it along a plane and keeps both sides
    ///
    /// For pieces of a part that a printer makes, a [`Seam`](crate::Seam) also adds the joints
    pub fn halved(&self, by: Plane) -> Result<Halves> {
        let kernel::Halves { front, back } = self.0.halved(by.0).step("halves")?;
        Ok(Halves {
            front: front.map(Self::from_kernel),
            back: back.map(Self::from_kernel),
        })
    }
}

trait Around {
    fn around(self, step: &str) -> Result<Solid>;
}

impl Around for std::result::Result<kernel::Solid, HullError> {
    fn around(self, step: &str) -> Result<Solid> {
        self.map(Solid::from_kernel).map_err(|e| {
            let plain = |code| Fault::new(code, step, e.to_string());
            match e {
                HullError::Shape(e) => Fault::of_shape(step, e),
                HullError::Empty => plain(FaultCode::EmptyList),
                HullError::Flat => plain(FaultCode::Degenerate).hint(format!(
                    "give one of them more than {} of height",
                    Length::mm(kernel::SPECK)
                )),
                HullError::NotConvex => plain(FaultCode::BadOptions)
                    .hint("add several tools without dents one after the other, and join the sums"),
            }
        })
    }
}
