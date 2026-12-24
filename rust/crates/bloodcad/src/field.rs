//! Steps that work on a grid of samples, for what exact steps refuse
//!
//! Whatever such a step makes is rounded by its cells. The solid knows by how much, and a check that
//! needs it more exact gives no answer

use std::sync::Arc;

use bloodcad_kernel::{
    self as kernel, CellLimit, FieldError, FieldErrorKind, Implicit as KernelShape, Mesh,
    ThinParts, ThinSpot, V3,
};
use bloodcad_units::Length;

use crate::face::Faces;
use crate::fault::{Fault, FaultCode, FaultPlace, Result, coded};
use crate::implicit::{Implicit, endless};
use crate::point::Point3;
use crate::solid::Solid;

/// How finely a step samples a shape
///
/// Walls, bars and gaps need two cells, and sharp edges are rounded by up to 0.9 of one. Half the
/// cell takes 8 times the memory
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sampling(pub(crate) kernel::Sampling);

impl Sampling {
    /// 48 cells along the longest side
    pub const STANDARD: Self = Self(kernel::Sampling::STANDARD);

    /// Cells of one size
    pub fn cell(size: Length) -> Result<Self> {
        let made = kernel::Sampling::cell(size.in_mm());
        made.on_grid("sampling").map(Self)
    }

    /// This many cells along the longest side of the shape
    pub fn across(cells: usize) -> Result<Self> {
        kernel::Sampling::across(cells)
            .on_grid("sampling")
            .map(Self)
    }
}

/// How the seam between two solids is filled
#[derive(Clone, Debug)]
pub struct Blend {
    radius: Length,
    cell: Option<Length>,
    flat: Option<Faces>,
}

impl Blend {
    /// Fills the seam as a ball of this radius would leave it, on cells of a tenth of the radius
    pub fn of(radius: Length) -> Self {
        Self {
            radius,
            cell: None,
            flat: None,
        }
    }

    /// The same on cells of another size, up to a quarter of the radius
    #[must_use]
    pub fn on_cells(self, size: Length) -> Self {
        Self {
            cell: Some(size),
            ..self
        }
    }

    /// The same with flat faces that stay free, such as the top of a post beside a wall. The
    /// filling ends in their planes
    #[must_use]
    pub fn beside(self, faces: impl Into<Faces>) -> Self {
        Self {
            flat: Some(faces.into()),
            ..self
        }
    }
}

impl Solid {
    pub(crate) fn from_kernel(made: kernel::Solid) -> Self {
        Self(Arc::new(made))
    }

    /// Grows it by a distance and rounds its outer edges, or shrinks it for one below zero
    pub fn voxel_offset(&self, distance: Length, sampling: Sampling) -> Result<Self> {
        let made = self.0.voxel_offset(distance.in_mm(), sampling.0);
        made.on_grid("voxel offset").map(Self::from_kernel)
    }

    /// Hollows it and leaves a wall that goes inward. The cavity is sealed, so cut an opening
    pub fn voxel_shell(&self, wall: Length, sampling: Sampling) -> Result<Self> {
        let made = self.0.voxel_shell(wall.in_mm(), sampling.0);
        made.on_grid("voxel shell").map(Self::from_kernel)
    }

    /// Everything in either solid
    pub fn voxel_join(&self, other: &Self, sampling: Sampling) -> Result<Self> {
        let made = kernel::voxel_union(&self.0, &other.0, sampling.0);
        made.on_grid("voxel join").map(Self::from_kernel)
    }

    /// What is left of it without the other
    pub fn voxel_cut(&self, tool: &Self, sampling: Sampling) -> Result<Self> {
        let made = kernel::voxel_cut(&self.0, &tool.0, sampling.0);
        made.on_grid("voxel cut").map(Self::from_kernel)
    }

    /// Everything that is in both
    pub fn voxel_common(&self, other: &Self, sampling: Sampling) -> Result<Self> {
        let made = kernel::voxel_intersect(&self.0, &other.0, sampling.0);
        made.on_grid("voxel common part").map(Self::from_kernel)
    }

    /// Replaces its inside by a lattice and keeps a closed wall around it
    pub fn infilled(&self, lattice: &Implicit, wall: Length, sampling: Sampling) -> Result<Self> {
        let made = self.0.infilled(&lattice.0, wall.in_mm(), sampling.0);
        made.on_grid("infill").map(Self::from_kernel)
    }

    /// Keeps the part of a lattice that is inside of it, without a wall around
    pub fn latticed(&self, lattice: &Implicit, sampling: Sampling) -> Result<Self> {
        let lattice: &KernelShape = &lattice.0;
        let made = self.0.latticed(lattice, sampling.0);
        made.on_grid("lattice").map(Self::from_kernel)
    }

    /// Joins two solids and fills the seam between them round. Everything away from the seam stays
    /// as exact as it was
    pub fn blend(&self, other: &Self, how: &Blend) -> Result<Self> {
        let how = kernel::Blend {
            radius: how.radius.in_mm(),
            cell: how.cell.map(Length::in_mm),
            flat: how.flat.as_ref().map(|f| &*f.0),
        };
        let made = self.0.blend(&other.0, how);
        made.on_grid("blend").map(Self::from_kernel)
    }

    /// Builds a solid from triangles with holes, or that are doubled, turned around or pass through
    /// each other
    ///
    /// Models from scans nearly always have parts that are too thin for the cells.
    /// [`ThinParts::LeaveOut`] goes on without them, and nothing tells where they were
    pub fn voxel_repair(
        triangles: impl IntoIterator<Item = [Point3; 3]>,
        sampling: Sampling,
        thin: ThinParts,
    ) -> Result<Self> {
        let places: Vec<[V3; 3]> = triangles.into_iter().map(|t| t.map(V3::from)).collect();
        let made = Mesh::from_places(&places)
            .map_err(FieldError::from)
            .and_then(|m| m.voxel_repair(sampling.0, thin));
        made.on_grid("voxel repair").map(Self::from_kernel)
    }

    /// How far a grid or [`Solid::with_fewer_triangles`] may have put a point of the surface off, which
    /// is zero if none had a part in it. This leaves out how facets follow a curve
    pub fn grid_error(&self) -> Length {
        Length::mm(self.0.most_grid_error())
    }
}

/// Adds the name of the step to an error from a grid
pub(crate) trait InGridStep<T> {
    fn on_grid(self, step: &str) -> Result<T>;
}

impl<T> InGridStep<T> for std::result::Result<T, FieldError> {
    fn on_grid(self, step: &str) -> Result<T> {
        self.map_err(|e| {
            let fault = of_field(step, e.kind);
            match e.place {
                Some(p) => fault.at(FaultPlace::Space(p.into())),
                None => fault,
            }
        })
    }
}

/// The fault for an error from a grid, with the nearest size that works where one is known
fn of_field(step: &str, kind: FieldErrorKind) -> Fault {
    use FieldErrorKind as Kind;
    let plain = |code: FaultCode| Fault::new(code, step, kind.to_string());
    match kind {
        Kind::Shape(e) => {
            let (code, hint) = coded(e);
            hint.into_iter().fold(plain(code), Fault::hint)
        }
        Kind::Apart => plain(FaultCode::NoSeam)
            .hint("let the solids cross, or use `join` for two that only touch"),
        Kind::NotFlat => plain(FaultCode::NotFlat),
        Kind::BadSize => plain(FaultCode::BadSize),
        Kind::BadRange => plain(FaultCode::OutOfRange),
        Kind::BadSpine => plain(FaultCode::BadPath),
        Kind::Stretched => {
            plain(FaultCode::Stretched).hint("scale by one factor, or stretch the solid instead")
        }
        Kind::BadSampling | Kind::LeavesGrid | Kind::DifferentGrids => plain(FaultCode::BadCells),
        Kind::TooManySamples(CellLimit { cell, fits }) => match fits {
            Some(fits) => plain(FaultCode::TooManyCells)
                .measured(Length::mm(cell), Length::mm(fits))
                .hint("use larger cells, or work on a smaller part"),
            None => plain(FaultCode::TooManyCells).hint("work on a smaller part"),
        },
        Kind::Unbounded => endless(step, kind.to_string()),
        Kind::TooThin(ThinSpot { cell, thickness }) => {
            let fault = plain(FaultCode::TooThin);
            let hint = "use smaller cells, or make the wall, bar or gap at least two cells thick";
            match thickness {
                Some(found) => fault.measured(Length::mm(found), Length::mm(2.0 * cell)),
                None => fault,
            }
            .hint(hint)
        }
        Kind::Nothing => plain(FaultCode::NothingLeft),
        Kind::EmptyMesh => plain(FaultCode::EmptyList),
        Kind::Tangled => plain(FaultCode::Tangled).hint("change the size of the cells a little"),
    }
}
