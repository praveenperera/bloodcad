//! Rounds and flats on the edges of random shapes

use std::fmt;

use bloodcad_kernel::{
    ChamferSize, EdgeError, EdgeRound, FaceReach, FilletStop, InspectError, ShapeError, Solid,
    SweepError, Tolerance, V3,
};

pub mod ball;
pub mod corners;
pub mod family;
pub mod feet;
pub mod leaning;
pub mod lids;
pub mod plain;
pub mod posts;
pub mod refusals;
pub mod rolled;
pub mod slabs;
pub mod verdict;
pub mod way;

/// What the edges of a case get
#[derive(Clone, Debug)]
pub enum EdgeWork {
    /// The same radius for all
    Round(f64),
    /// A radius for each place
    Each(Vec<f64>),
    /// A radius that changes along the edges
    Varying(Vec<FilletStop>),
    /// The same flat on both faces
    Flat(f64),
    /// A flat with one width on the face at this place and another one across
    Uneven {
        /// Along the face at `face`
        on: f64,
        /// Along the other face
        across: f64,
        /// A place on the reference face
        face: V3,
    },
}

/// A solid with work to do on some of its edges
#[derive(Clone, Debug)]
pub struct EdgeCase {
    /// What it is, for a report
    pub name: String,
    /// The solid before the work
    pub solid: Solid,
    /// A place on each edge
    pub places: Vec<V3>,
    /// What the edges get
    pub work: EdgeWork,
}

impl EdgeCase {
    /// The solid with the work done, in facets of the usual size
    pub fn made(&self) -> Result<Solid, CaseError> {
        self.made_to(Tolerance::STANDARD)
    }

    /// The solid with the work done
    pub fn made_to(&self, tolerance: Tolerance) -> Result<Solid, CaseError> {
        let s = &self.solid;
        let all = || s.edges_at(&self.places);
        Ok(match &self.work {
            EdgeWork::Round(radius) => s.fillet(&all()?, *radius, tolerance)?,
            EdgeWork::Each(radii) => {
                let rounds: Vec<EdgeRound> = self
                    .places
                    .iter()
                    .zip(radii)
                    .map(|(&p, &radius)| {
                        Ok(EdgeRound {
                            edges: s.edges_at(&[p])?,
                            radius,
                        })
                    })
                    .collect::<Result<_, InspectError>>()?;
                s.fillet_each(&rounds, tolerance)?
            }
            EdgeWork::Varying(stops) => s.fillet_varying(&all()?, stops, tolerance)?,
            EdgeWork::Flat(size) => s.chamfer(&all()?, ChamferSize::Even(*size), None)?,
            EdgeWork::Uneven { on, across, face } => {
                let size = ChamferSize::Uneven {
                    on: *on,
                    across: *across,
                };
                s.chamfer(
                    &all()?,
                    size,
                    Some(&s.faces_at(&[*face], FaceReach::Smooth)?),
                )?
            }
        })
    }
}

/// Why a case of these families could not be judged
#[derive(Clone, Debug)]
pub enum CaseError {
    /// A shape of the case itself
    Shape(ShapeError),
    /// A place that is on no edge or face
    Pick(InspectError),
    /// A round or flat that the case is made of
    Edge(EdgeError),
    /// A sweep that the case is made of
    Sweep(SweepError),
}

impl From<ShapeError> for CaseError {
    fn from(e: ShapeError) -> Self {
        Self::Shape(e)
    }
}

impl From<InspectError> for CaseError {
    fn from(e: InspectError) -> Self {
        Self::Pick(e)
    }
}

impl From<EdgeError> for CaseError {
    fn from(e: EdgeError) -> Self {
        Self::Edge(e)
    }
}

impl From<SweepError> for CaseError {
    fn from(e: SweepError) -> Self {
        Self::Sweep(e)
    }
}

impl fmt::Display for CaseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Shape(e) => e.fmt(f),
            Self::Pick(e) => e.fmt(f),
            Self::Edge(e) => e.fmt(f),
            Self::Sweep(e) => e.fmt(f),
        }
    }
}

impl std::error::Error for CaseError {}

/// A block around a place
fn block_at(size: V3, center: V3) -> Result<Solid, ShapeError> {
    bloodcad_kernel::block(size, bloodcad_kernel::BoxPosition::Center(center))
}
