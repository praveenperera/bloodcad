//! What a model hears when a detail does not fit, and the search for a size that does

use feruscad_kernel::{
    DetailError, DetailErrorKind, Room, ShapeErrorKind, ShapeErrorKind::OverBudget, SkinErrorKind,
};
use feruscad_units::{Length, Quantity};

use crate::fault::{Fault, FaultCode, Result, coded};

/// The sizes that a fault recommends are whole steps of so many mm
pub(super) const SIZE_STEP: f64 = 0.01;

/// What the kernel answers
pub(super) type Made<T> = std::result::Result<T, DetailError>;

/// Which way a detail goes from the surface
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Way {
    Out,
    In,
}

/// A step that puts a detail on a face
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Step {
    Raise,
    Engrave,
    Pierce,
    RaiseAlong,
    EngraveAlong,
    Line,
    Grip { all_open: bool },
    RaiseTexture,
    EngraveTexture,
    RaiseFreeTexture,
    EngraveFreeTexture,
    Inlay,
    InlayAlong,
}

/// What a detail is made of, for a hint that names it
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Drawing,
    Inlay,
    Grip,
    Texture,
    /// On a free surface, which has no axis
    FreeTexture,
}

impl Step {
    fn name(self) -> &'static str {
        match self {
            Self::Raise => "raise",
            Self::Engrave => "engrave",
            Self::Pierce => "cut through a wall",
            Self::RaiseAlong => "raise along",
            Self::EngraveAlong => "engrave along",
            Self::Line => "lay a line on a face",
            Self::Grip { .. } => "grip",
            Self::RaiseTexture | Self::RaiseFreeTexture => "raise a texture",
            Self::EngraveTexture | Self::EngraveFreeTexture => "engrave a texture",
            Self::Inlay => "inlay",
            Self::InlayAlong => "inlay along",
        }
    }

    fn way(self) -> Way {
        match self {
            Self::Raise | Self::RaiseAlong | Self::RaiseTexture | Self::RaiseFreeTexture => {
                Way::Out
            }
            Self::Engrave
            | Self::Pierce
            | Self::EngraveAlong
            | Self::Line
            | Self::Grip { .. }
            | Self::EngraveTexture
            | Self::EngraveFreeTexture
            | Self::Inlay
            | Self::InlayAlong => Way::In,
        }
    }

    fn kind(self) -> Kind {
        match self {
            Self::Raise
            | Self::Engrave
            | Self::Pierce
            | Self::RaiseAlong
            | Self::EngraveAlong
            | Self::Line => Kind::Drawing,
            Self::Grip { .. } => Kind::Grip,
            Self::RaiseTexture | Self::EngraveTexture => Kind::Texture,
            Self::RaiseFreeTexture | Self::EngraveFreeTexture => Kind::FreeTexture,
            Self::Inlay | Self::InlayAlong => Kind::Inlay,
        }
    }

    /// Makes a detail, or says which height or depth would have worked
    pub(super) fn at_depth<T>(self, asked: Length, make: impl Fn(f64) -> Made<T>) -> Result<T> {
        self.at_depth_over(Length::mm(0.0), asked, make)
    }

    /// The same for a detail that has to be deeper than `over`, as an inlay with a lip
    pub(super) fn at_depth_over<T>(
        self,
        over: Length,
        asked: Length,
        make: impl Fn(f64) -> Made<T>,
    ) -> Result<T> {
        use DetailErrorKind as Error;
        let e = match make(asked.in_mm()) {
            Ok(made) => return Ok(made),
            Err(e) => e,
        };
        let could_fit = match e.kind {
            Error::OffFace | Error::TooDeep | Error::AreasMeet => true,
            // a step past an open end, or deep grooves side by side, clear at a smaller depth
            Error::Blocked
            | Error::Shape(ShapeErrorKind::Tangled | ShapeErrorKind::SelfCrossing) => {
                self.kind() == Kind::Grip
            }
            _ => false,
        };
        let most = if could_fit {
            most_that_works(over, asked, make).map_err(|e| self.fault(e))?
        } else {
            None
        };
        let Some(most) = most else {
            return Err(self.fault(e));
        };
        // less would have worked, so all of the detail lies on the face, and something is wrong only
        // at the other end of it
        let (fault, hint) = match (e.kind, self.way()) {
            (Error::OffFace, Way::In) => (
                placed(
                    Fault::new(
                        FaultCode::ThroughWall,
                        self.name(),
                        "the cut comes out on another side of the part",
                    ),
                    e,
                ),
                "use a smaller depth, and leave enough of the wall to print",
            ),
            (Error::Blocked, Way::In) if self.kind() == Kind::Grip => (
                placed(
                    Fault::new(
                        FaultCode::Blocked,
                        self.name(),
                        "the grooves run into a step that is lower than they are deep",
                    ),
                    e,
                ),
                "use a smaller depth, or end the band before the step",
            ),
            (Error::OffFace, Way::Out) => (
                self.fault(DetailError {
                    kind: Error::Blocked,
                    ..e
                }),
                "use a smaller height",
            ),
            (_, Way::Out) => (self.fault(e), "use a smaller height"),
            (_, Way::In) => (
                self.fault(e),
                "use a smaller depth, and leave enough of the wall to print",
            ),
        };
        Err(fault.measured(asked, most).hint(hint))
    }

    /// Names the step, the place and the size that fits
    pub(super) fn fault(self, e: DetailError) -> Fault {
        let (code, hint) = self.code_and_hint(e.kind);
        let fault = placed(Fault::new(code, self.name(), e.kind.to_string()), e);
        let fault = match e.room {
            Some(Room::Length { found, most } | Room::Reach { found, most }) => {
                // one step less where it is a whole one, so that the number itself works
                let works = steps_below(most) * SIZE_STEP;
                fault.measured(Length::mm(found), Length::mm(works))
            }
            Some(Room::Depth { found, least }) => {
                let works = steps_above(least) * SIZE_STEP;
                fault.measured(Length::mm(found), Length::mm(works))
            }
            Some(Room::Triangles { found, most }) => fault.measured(
                Quantity::number(found as f64),
                Quantity::number(most as f64),
            ),
            Some(Room::Stretch { found, most }) => {
                fault.measured(Quantity::number(found), Quantity::number(most))
            }
            None => fault,
        };
        match hint {
            Some(hint) => fault.hint(hint),
            None => fault,
        }
    }

    fn code_and_hint(self, kind: DetailErrorKind) -> (FaultCode, Option<&'static str>) {
        use DetailErrorKind as Error;
        match kind {
            Error::Shape(kind) => coded(kind),
            Error::Skin(SkinErrorKind::NoDirection) => (
                FaultCode::ParallelDirections,
                Some(match self.kind() {
                    Kind::FreeTexture => {
                        "let the texture go around the surface where that ends in a point, or keep it away from there"
                    }
                    _ => "let the up direction of the skin run along the axis of the part",
                }),
            ),
            Error::Skin(_) if self.kind() == Kind::FreeTexture => (
                FaultCode::NotFound,
                Some("give the height at which the face of the part lies in front of the surface"),
            ),
            // a model has its skin before it draws on it
            Error::Skin(_) => (FaultCode::NotFound, None),
            Error::BadDepth => (
                FaultCode::BadSize,
                Some("give a height or a depth above zero, and one that shows on the facets"),
            ),
            Error::OverlapsItself => (
                FaultCode::OverlapsItself,
                Some(match self.kind() {
                    Kind::Drawing | Kind::Inlay | Kind::Grip => {
                        "make the drawing shorter, or keep it away from the tip of a cone"
                    }
                    Kind::Texture | Kind::FreeTexture => {
                        "make the texture smaller, or let it go all the way around the part"
                    }
                }),
            ),
            Error::TooDeep => (
                FaultCode::DetailTooDeep,
                (self == Self::Line).then_some("keep the line away from the tip of the cone"),
            ),
            Error::OffFace => (
                FaultCode::OffFace,
                Some(match self.kind() {
                    Kind::Drawing => {
                        "move the drawing or make it smaller, so that all of it lies on the face"
                    }
                    Kind::Inlay => {
                        "move the drawing or make it smaller, so that all of it lies on the face, and the lip around it too"
                    }
                    Kind::Grip if matches!(self, Self::Grip { all_open: true }) => {
                        "make the band shorter, or keep it away from holes, grooves around the part and hollows"
                    }
                    Kind::Grip => {
                        "make the band shorter, or leave its end open where it passes the end of the part"
                    }
                    Kind::Texture | Kind::FreeTexture => {
                        "make the texture smaller, so that all of it lies on the face. An engraved one with an open end has to pass the end of the part"
                    }
                }),
            ),
            Error::Blocked => (
                FaultCode::Blocked,
                Some(match self.kind() {
                    Kind::Drawing | Kind::Inlay => {
                        "move the drawing away from the step or the narrow space there"
                    }
                    Kind::Grip | Kind::Texture | Kind::FreeTexture => {
                        "end it before the step or the narrow space there"
                    }
                }),
            ),
            Error::StartsInside => (
                FaultCode::Blocked,
                Some("lay the plane in front of the surface that the drawing is to land on"),
            ),
            Error::TooSteep => (
                FaultCode::TooSteep,
                Some(match self.kind() {
                    Kind::Drawing | Kind::Inlay | Kind::Grip => {
                        "make the drawing smaller, or place it where the surface faces it"
                    }
                    Kind::Texture | Kind::FreeTexture => {
                        "make the texture smaller, or let it go all the way around"
                    }
                }),
            ),
            Error::AreasMeet => (
                FaultCode::AreasMeet,
                Some("move the areas apart, or join them into one"),
            ),
            Error::Loose => (
                FaultCode::LoosePiece,
                Some(
                    "make the lip narrower, or leave wider bridges between the parts of the drawing",
                ),
            ),
            Error::BadNozzle => (FaultCode::OutOfRange, None),
            Error::CannotClose => (
                FaultCode::CannotClose,
                Some(match self.kind() {
                    Kind::FreeTexture => "make the rows of the surface rings, or give a width",
                    _ => "choose a face that turns around an axis, such as a cylinder",
                }),
            ),
            Error::Creased => (
                FaultCode::Creased,
                Some("end the texture before the edge, or give each smooth piece its own"),
            ),
            Error::BadPitch => (
                FaultCode::BadPitch,
                Some("use a smaller pitch above zero, or a wider part"),
            ),
            Error::BadBand => (
                FaultCode::BadBand,
                Some(
                    "make the band longer than its two ends together, and shorter than the way around",
                ),
            ),
            Error::BadLean => (
                FaultCode::OutOfRange,
                Some("lean the grooves by 5 to 85 degrees, or use straight ones"),
            ),
            Error::BadTexture => (
                FaultCode::BadSize,
                Some(
                    "give sizes above zero, at least one copy, and a fade of up to half of the width and of the height",
                ),
            ),
            Error::TooFine => (
                FaultCode::TooFine,
                Some(match self.kind() {
                    Kind::Drawing | Kind::Inlay => "use a simpler or a smaller drawing",
                    Kind::Grip => "use a larger pitch",
                    Kind::Texture | Kind::FreeTexture => {
                        "use larger cells or a smaller texture, or allow more triangles"
                    }
                }),
            ),
        }
    }
}

/// The first count of whole steps that is more than a size, such as a depth that does not show yet
pub(super) fn steps_above(size: f64) -> f64 {
    let steps = (size / SIZE_STEP).floor() + 1.0;
    // 0.29 mm are a hair less than 29 steps
    if steps * SIZE_STEP > size {
        steps
    } else {
        steps + 1.0
    }
}

/// The last count of whole steps that is less than a size
pub(super) fn steps_below(size: f64) -> f64 {
    let steps = (size / SIZE_STEP).ceil() - 1.0;
    if steps * SIZE_STEP < size {
        steps
    } else {
        steps - 1.0
    }
}

/// The largest height or depth between both that has been made without a fault. Fails only when the
/// budget is used up
fn most_that_works<T>(
    over: Length,
    asked: Length,
    make: impl Fn(f64) -> Made<T>,
) -> Made<Option<Length>> {
    let made = |steps: f64| match make(steps * SIZE_STEP) {
        Err(e) if matches!(e.kind, DetailErrorKind::Shape(OverBudget(_))) => Err(e),
        other => Ok(other),
    };
    let works = |steps: f64| made(steps).map(|made| made.is_ok());
    let first = steps_above(over.in_mm());
    // the facets of a coarse part hide the first few
    let mut least = match made(first)? {
        Ok(_) => first,
        Err(DetailError {
            room: Some(Room::Depth { least, .. }),
            ..
        }) => steps_above(least),
        Err(_) => return Ok(None),
    };
    let mut most = (asked.in_mm() / SIZE_STEP).ceil();
    let has_room = least < most;
    if !has_room || (least > first && !works(least)?) {
        return Ok(None);
    }
    while most - least > 1.0 {
        let middle = ((least + most) / 2.0).floor();
        if works(middle)? {
            least = middle;
        } else {
            most = middle;
        }
    }
    Ok(Some(Length::mm(least * SIZE_STEP)))
}

fn placed(fault: Fault, e: DetailError) -> Fault {
    match e.place {
        Some(place) => fault.at(place.into()),
        None => fault,
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use feruscad_kernel::{Limit, ShapeErrorKind};
    use feruscad_units::Length;

    use super::{DetailError, DetailErrorKind, most_that_works};

    #[test]
    fn the_search_for_a_depth_that_works_ends_with_the_budget() {
        let tries = Cell::new(0);
        let up_to = |most: f64, end: DetailErrorKind| {
            tries.set(0);
            most_that_works(Length::ZERO, Length::mm(5.0), |mm| {
                tries.set(tries.get() + 1);
                let kind = if mm <= most {
                    return Ok(());
                } else if tries.get() > 2 {
                    end
                } else {
                    DetailErrorKind::TooDeep
                };
                Err(DetailError {
                    kind,
                    place: None,
                    room: None,
                })
            })
        };
        let found = up_to(1.234, DetailErrorKind::TooDeep).unwrap();
        assert!((found.unwrap().in_mm() - 1.23).abs() < 1e-9);
        assert_eq!(tries.get(), 10);
        let over = DetailErrorKind::Shape(ShapeErrorKind::OverBudget(Limit::Time));
        assert_eq!(up_to(1.234, over).unwrap_err().kind, over);
        assert!(tries.get() < 5);
    }
}
