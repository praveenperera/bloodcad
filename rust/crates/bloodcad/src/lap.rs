//! Walls that are cut in two, with a tongue on one piece that lies under or over the other one

use bloodcad_kernel::{self as kernel, LapError, Tolerance};
use bloodcad_units::Length;

use crate::face::Faces;
use crate::fault::{Fault, FaultCode, FaultPlace, Result};
use crate::place::Plane;
use crate::solid::Solid;

/// The gaps between two pieces of a wall
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LapGaps {
    /// Between the tongue and the wall over it, for glue
    pub clearance: Length,
    /// At the cut
    pub cut: Length,
    /// At the end of the tongue
    pub tip: Length,
}

impl Default for LapGaps {
    /// 0.2 mm over the tongue, and 0.3 mm at the cut and at the end of the tongue
    fn default() -> Self {
        let kernel::LapGaps {
            clearance,
            cut,
            tip,
        } = kernel::LapGaps::STANDARD;
        Self {
            clearance: Length::mm(clearance),
            cut: Length::mm(cut),
            tip: Length::mm(tip),
        }
    }
}

/// Where a wall is cut in two, and the tongue that joins both pieces
#[derive(Clone, Debug)]
pub struct Lap {
    /// The cut. The piece behind it keeps the tongue, and the plane faces the other piece
    pub at: Plane,
    /// Where the tongue stops. On a bent wall, both planes go through its axis
    pub end: Plane,
    /// The side of the wall on which the tongue lies
    pub faces: Faces,
    /// How much of the wall the tongue has, from that side
    pub thickness: Length,
    /// The room around the tongue
    pub gaps: LapGaps,
}

/// Both pieces of a wall, in place
///
/// They have no direction to print in, since only you know that
#[derive(Clone, Debug)]
pub struct Lapped {
    /// Behind the cut, with the tongue
    pub back: Solid,
    /// In front of the cut, with the room for the tongue
    pub front: Solid,
}

/// Laps
impl Solid {
    /// Cuts a flat or bent wall in two, with a tongue on one piece that lies under or over the other
    /// one
    ///
    /// The tongue follows the faces that you choose, so it bends as the wall does. The gap to the
    /// wall over it is measured on the result, and so is the thickness of both. Glue holds the
    /// pieces together, as nothing else does
    pub fn split_lap(&self, lap: &Lap) -> Result<Lapped> {
        let made = self.0.split_lap(&kernel::LapSpec {
            at: lap.at.0,
            end: lap.end.0,
            faces: &lap.faces.0,
            thickness: lap.thickness.in_mm(),
            gaps: kernel::LapGaps {
                clearance: lap.gaps.clearance.in_mm(),
                cut: lap.gaps.cut.in_mm(),
                tip: lap.gaps.tip.in_mm(),
            },
            tolerance: Tolerance::STANDARD,
        });
        let kernel::LapPieces { back, front } = made.map_err(Fault::of_lap)?;
        Ok(Lapped {
            back: Self::from_kernel(back),
            front: Self::from_kernel(front),
        })
    }
}

impl Fault {
    fn of_lap(e: LapError) -> Self {
        let step = "lap";
        let plain = |code| Self::new(code, step, e.to_string());
        let place = |at: kernel::V3| FaultPlace::Space(at.into());
        match e {
            LapError::Shape(e) => Self::of_shape(step, e),
            LapError::Size(e) => Self::of_joint(step, e),
            LapError::FacesMissed => plain(FaultCode::Missed)
                .hint("choose the faces of the wall that the tongue lies on"),
            LapError::CutMissed => plain(FaultCode::Missed).hint("move the cut into the wall"),
            LapError::EndMissed => plain(FaultCode::Missed)
                .hint("use a shorter tongue, or choose the faces on both sides of its end"),
            LapError::PlanesMeet { at } => plain(FaultCode::BadOptions)
                .at(place(at))
                .hint("the end of the tongue belongs in front of the cut"),
            LapError::CannotFollow { at } => plain(FaultCode::BendTooTight)
                .at(place(at))
                .hint("cut the wall where it bends less"),
            LapError::Thin { at, size, least } => plain(FaultCode::TooThin)
                .at(place(at))
                .measured(Length::mm(size), Length::mm(least)),
            LapError::Tight { at, gap, least } => plain(FaultCode::TooClose)
                .at(place(at))
                .measured(Length::mm(gap), Length::mm(least)),
            LapError::Loose { at } => plain(FaultCode::LoosePiece).at(place(at)),
        }
    }
}
