//! Parts that get longer or shorter where they run straight

use bloodcad_kernel::{self as kernel, InspectError, StretchError, StretchErrorKind};
use bloodcad_units::Length;

use crate::face::Faces;
use crate::fault::{Fault, FaultCode, FaultPlace, Result, coded};
use crate::place::Plane;
use crate::solid::Solid;

impl Solid {
    /// Moves everything in front of a plane by a distance and fills the gap, so that a part gets
    /// longer and its holes and rounds keep their size
    ///
    /// A distance below zero takes a slab of that thickness out behind the plane. The part has to
    /// run straight there. Faces keep their names
    pub fn stretched(&self, at: Plane, by: Length) -> Result<Self> {
        let made = self.0.stretched(at.0, by.in_mm());
        made.map(Self::from_kernel).map_err(|e| of_stretch(e, by))
    }

    /// Moves a flat face along the way it looks, together with the rounds and holes beside it, up
    /// to the nearest place behind it where the part runs straight
    ///
    /// For a distance below zero, the fault says how much can go away at most
    pub fn stretched_at(&self, face: impl Into<Faces>, by: Length) -> Result<Self> {
        let made = self.0.stretched_at(&face.into().0, by.in_mm());
        made.map(Self::from_kernel).map_err(|e| of_stretch(e, by))
    }
}

fn of_stretch(e: StretchError, by: Length) -> Fault {
    use StretchErrorKind as Kind;
    let plain = |code: FaultCode| Fault::new(code, STEP, e.kind.to_string());
    let fault = match e.kind {
        Kind::BadSize => plain(FaultCode::BadSize),
        Kind::Missed => plain(FaultCode::Missed).hint("move the plane into the part"),
        Kind::NotStraight => {
            plain(FaultCode::NotStraight).hint("choose a plane between the holes, rounds and steps")
        }
        Kind::NotFlat => plain(FaultCode::NotFlat),
        // the slab goes away as a whole, so the numbers are both below zero
        Kind::TooLarge { most } if most > kernel::SPECK => {
            plain(FaultCode::NotStraight).measured(by, Length::mm(-most))
        }
        Kind::TooLarge { .. } => plain(FaultCode::NotStraight),
        Kind::Faces(kind) => Fault::of_inspect(STEP, InspectError { kind, place: None }),
        Kind::Shape(kind) => {
            let (code, hint) = coded(kind);
            hint.into_iter().fold(plain(code), Fault::hint)
        }
    };
    match e.place {
        Some(p) => fault.at(FaultPlace::Space(p.into())),
        None => fault,
    }
}

const STEP: &str = "stretch";
