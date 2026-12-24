//! Why a shape cannot be built on a grid

use std::fmt;

use crate::budget::Limit;
use crate::error::{Place, ShapeError, ShapeErrorKind};
use crate::vector::V3;
use crate::works::AtLeast;

/// Why the engine refuses a shape on a grid, and where, if that is known
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FieldError {
    /// What is wrong
    pub kind: FieldErrorKind,
    /// The place that shows it
    pub place: Option<V3>,
}

/// What is wrong with a shape given by distances, a lattice or a field
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FieldErrorKind {
    /// An exact step before or after the grid refused
    Shape(ShapeErrorKind),
    /// Two solids whose surfaces do not meet, so there is no seam to blend
    Apart,
    /// A face that has to stay flat beside a blend and is not
    NotFlat,
    /// A size, radius, distance or factor that is not a number, not above zero or beyond
    /// [`REACH`](crate::REACH)
    BadSize,
    /// A clamp whose lower limit is above the upper one, or a value that must stay above zero and
    /// may not
    BadRange,
    /// A sweep path with fewer than two separate points, more than 10,000, or a point out of reach
    BadSpine,
    /// A map that stretches or shears, so distances would no longer be distances
    Stretched,
    /// A cell below 0.01 mm, no cells, no empty cell around the shape, or cells above a quarter of
    /// the radius of a blend or above half of the thickness of a wall
    BadSampling,
    /// A grid of more samples than [`MOST_SAMPLES`](crate::MOST_SAMPLES). For a blend that is the
    /// number of places near the seam, and the box around it has a limit of its own
    TooManySamples(CellLimit),
    /// A shape without end, such as a lattice or a half space. Give it bounds or intersect it with
    /// a part
    Unbounded,
    /// Material at the rim of the grid, so the surface would be cut open there. Use more padding
    LeavesGrid,
    /// Two fields that were not sampled on the same grid
    DifferentGrids,
    /// A wall, strut or gap too thin for the cells. Use smaller cells
    ///
    /// Faces that meet at less than about 8 degrees are such a wall at any size of cells
    TooThin(ThinSpot),
    /// An operation that leaves no material on the grid, or a shell whose walls leave no cavity
    Nothing,
    /// A mesh without triangles
    EmptyMesh,
    /// A cell whose surface cannot be split into triangles that stay apart. Change the cell size a
    /// little
    Tangled,
}

/// A grid that would need too many samples
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CellLimit {
    /// The size of cell that was asked for, in mm
    pub cell: f64,
    /// A size just above the smallest one that has room, if any has
    pub fits: Option<f64>,
}

/// Something that falls between the samples of a grid
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ThinSpot {
    /// The size of the cells in mm
    pub cell: f64,
    /// How thick it is in mm, if one number tells
    pub thickness: Option<f64>,
}

impl FieldErrorKind {
    /// The error at a place
    pub(crate) fn at(self, place: V3) -> FieldError {
        FieldError {
            kind: self,
            place: Some(place),
        }
    }
}

impl From<FieldErrorKind> for FieldError {
    fn from(kind: FieldErrorKind) -> Self {
        Self { kind, place: None }
    }
}

impl From<Limit> for FieldError {
    fn from(limit: Limit) -> Self {
        ShapeError::from(limit).into()
    }
}

impl From<ShapeError> for FieldError {
    fn from(e: ShapeError) -> Self {
        let place = match e.place {
            Some(Place::Space(p)) => Some(p),
            Some(Place::Sketch(_)) | None => None,
        };
        Self {
            kind: FieldErrorKind::Shape(e.kind),
            place,
        }
    }
}

impl From<ShapeErrorKind> for FieldError {
    fn from(kind: ShapeErrorKind) -> Self {
        FieldErrorKind::Shape(kind).into()
    }
}

impl fmt::Display for FieldErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            Self::Shape(e) => return e.fmt(f),
            Self::Apart => "the surfaces of the two solids do not meet, so there is no seam",
            Self::NotFlat => "only a flat face can stay free beside a blend",
            Self::BadSize => {
                "a size or distance is not a number, not above zero or larger than 1 km"
            }
            Self::BadRange => {
                "the lower limit of a value is above the upper one, or not above zero where it must be"
            }
            Self::BadSpine => {
                "a sweep path needs from 2 to 10,000 separate points, all within 1 km of the origin"
            }
            Self::Stretched => "a map stretches or shears a shape that is given by distances",
            Self::BadSampling => {
                "the cells are smaller than 0.01 mm or too coarse for the size, or there are none"
            }
            Self::TooManySamples(CellLimit { cell, fits }) => {
                write!(
                    f,
                    "cells of {cell} mm need more samples than a grid may have"
                )?;
                return match fits {
                    Some(fits) => write!(f, ", and cells of {} mm fit", AtLeast(*fits)),
                    None => f.write_str(", and no larger size that is allowed here fits either"),
                };
            }
            Self::Unbounded => "the shape has no end, so it needs bounds",
            Self::LeavesGrid => "there is material at the rim of the grid",
            Self::DifferentGrids => "the two fields were not sampled on the same grid",
            Self::TooThin(ThinSpot { cell, thickness }) => {
                f.write_str("a wall, bar or gap")?;
                if let Some(thickness) = thickness {
                    write!(f, " of {thickness} mm")?;
                }
                return write!(f, " is too thin for cells of {cell} mm");
            }
            Self::Nothing => "nothing is left on the grid",
            Self::EmptyMesh => "the mesh has no triangles",
            Self::Tangled => "the surface in a cell cannot be split into triangles that stay apart",
        };
        f.write_str(text)
    }
}

impl fmt::Display for FieldError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.kind.fmt(f)?;
        match self.place {
            Some(p) => write!(f, ", near ({}, {}, {})", p.x, p.y, p.z),
            None => Ok(()),
        }
    }
}

impl std::error::Error for FieldError {}
