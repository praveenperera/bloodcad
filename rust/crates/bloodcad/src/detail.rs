//! Drawings on the faces of a solid: raised, engraved and cut through the wall

use std::sync::Arc;

use bloodcad_kernel::{
    self as kernel, DetailError, DetailErrorKind, MOST_STRETCH, Room, ShapeErrorKind::OverBudget,
    Tolerance,
};
use bloodcad_units::{Length, Quantity};

use crate::drawing::Drawing;
use crate::fault::{Fault, FaultCode, Result, coded};
use crate::place::{Direction, Plane};
use crate::point::{Point2, Point3};
use crate::solid::Solid;

/// The sizes that a fault recommends are whole steps of so many mm
const SIZE_STEP: f64 = 0.01;

/// A place on a face where a flat drawing lies
///
/// The origin of the drawing is at the place, its x runs to the right for a reader in front of the
/// face, and its y runs up. A cylinder and a cone bend the drawing like a sheet of paper, so all
/// lengths stay. A ball keeps the distance and the direction of each point from the place, and any
/// other face that turns around an axis keeps lengths along its side and around the place. It fits
/// the solid that it was made from and everything made from that one, so several drawings can share
/// it
#[derive(Clone, Debug, PartialEq)]
pub struct Skin(Arc<kernel::Skin>);

impl Skin {
    pub(crate) fn of_kernel(skin: &kernel::Skin) -> Self {
        Self(Arc::new(skin.clone()))
    }

    /// The place on the part for a point of the drawing, at a height over the surface
    pub fn place(&self, at: impl Into<Point2>, height: Length) -> Point3 {
        self.0.place(at.into().into(), height.in_mm()).into()
    }

    /// The point of the drawing for a place, straight under it on the surface
    pub fn point(&self, place: impl Into<Point3>) -> Point2 {
        self.0.point(place.into().into()).into()
    }

    /// The length of one turn around the part at the origin. `None` on a flat face and on a ball
    ///
    /// A drawing that runs around the part has to be shorter
    pub fn turn_length(&self) -> Option<Length> {
        self.0.turn_length().map(Length::mm)
    }
}

/// How a drawing falls onto a part: straight along the normal of a plane, against its direction
///
/// A plane does for one, with a stretch of up to 1.25
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Projection {
    plane: Plane,
    most_stretch: f64,
}

impl From<Plane> for Projection {
    fn from(plane: Plane) -> Self {
        Self {
            plane,
            most_stretch: MOST_STRETCH,
        }
    }
}

impl Projection {
    /// The same for a surface that leans more. A line of the drawing may get so many times as long,
    /// and the detail so many times as thin
    pub fn with_stretch(self, most: f64) -> Result<Self> {
        let is_stretch = most.is_finite() && most >= 1.0;
        if !is_stretch {
            let reason = format!("a stretch of {most} is not a number from 1 on");
            return Err(Fault::new(FaultCode::OutOfRange, "projection", reason)
                .measured(Quantity::number(most), Quantity::number(1.0)));
        }
        Ok(Self {
            most_stretch: most,
            ..self
        })
    }
}

/// A solid with a drawing that fell onto it
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct Projected {
    /// The part with the drawing
    pub solid: Solid,
    /// How many times as long a line gets where the surface leans the most. 1 where it faces the
    /// drawing
    pub longest_stretch: f64,
    /// The least height or depth, measured square to the surface
    pub least_depth: Length,
}

impl Projected {
    fn of_kernel(p: kernel::Projected) -> Self {
        Self {
            solid: Solid(Arc::new(p.solid)),
            longest_stretch: p.longest_stretch,
            least_depth: Length::mm(p.least_depth),
        }
    }
}

type Made<T> = std::result::Result<T, DetailError>;

/// Which way a detail goes from the surface
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Way {
    Out,
    In,
}

/// Drawings on its faces
impl Solid {
    /// Finds the face at a place, up to 0.1 mm away, to lay a drawing onto it. `up` is the direction
    /// where the y of the drawing points, or as near to it as the face allows
    ///
    /// Works on flat faces and on all that turn around an axis: cylinders, cones, balls, rings and
    /// the sides of a vase, from outside and in a hole
    pub fn skin_at(&self, at: impl Into<Point3>, up: Direction) -> Result<Skin> {
        let found = self.0.skin_at(at.into().into(), up.0);
        let other = "drop the drawing onto the face along a direction instead";
        found
            .map(|s| Skin(Arc::new(s)))
            .map_err(|e| self.skin_fault("place on a face", e, other))
    }

    /// Raises a drawing from a face. The height is the same everywhere, square to the face
    ///
    /// All areas that belong together go into one call, which keeps them apart
    pub fn raised(&self, drawing: &Drawing, on: &Skin, height: Length) -> Result<Self> {
        let areas = drawing.0.profiles();
        at_depth("raise", Way::Out, height, |mm| {
            self.0.raised(areas, &on.0, mm, Tolerance::STANDARD)
        })
        .map(|s| Self(Arc::new(s)))
    }

    /// Engraves a drawing into a face. The depth is the same everywhere, square to the face
    ///
    /// The floor has to stay whole. A cut that comes out on another side is refused with the
    /// deepest one that does not
    pub fn engraved(&self, drawing: &Drawing, on: &Skin, depth: Length) -> Result<Self> {
        let areas = drawing.0.profiles();
        at_depth("engrave", Way::In, depth, |mm| {
            self.0.engraved(areas, &on.0, mm, Tolerance::STANDARD)
        })
        .map(|s| Self(Arc::new(s)))
    }

    /// Cuts a drawing through the wall below a face, such as a slot into a tube
    ///
    /// It goes in square to the face and ends in the first space behind the wall, so the far side
    /// of a tube stays whole
    pub fn pierced(&self, drawing: &Drawing, on: &Skin) -> Result<Self> {
        let step = "cut through a wall";
        let made = self
            .0
            .pierced(drawing.0.profiles(), &on.0, Tolerance::STANDARD);
        made.map(|s| Self(Arc::new(s))).map_err(|e| {
            let fault = detail_fault(step, e);
            match e.kind {
                DetailErrorKind::TooDeep => fault
                    .hint("there is no space behind it. Cut a long solid out of the part instead"),
                _ => fault,
            }
        })
    }

    /// Raises a drawing that falls onto a part of any shape. The height is along the fall
    ///
    /// Seen from the plane the drawing keeps its outline
    pub fn raised_along(
        &self,
        drawing: &Drawing,
        by: impl Into<Projection>,
        height: Length,
    ) -> Result<Projected> {
        let Projection {
            plane,
            most_stretch,
        } = by.into();
        let areas = drawing.0.profiles();
        at_depth("raise along", Way::Out, height, |mm| {
            self.0
                .raised_along(areas, plane.0, mm, most_stretch, Tolerance::STANDARD)
        })
        .map(Projected::of_kernel)
    }

    /// Engraves a drawing that falls onto a part of any shape. The depth is along the fall
    ///
    /// Seen from the plane the drawing keeps its outline
    pub fn engraved_along(
        &self,
        drawing: &Drawing,
        by: impl Into<Projection>,
        depth: Length,
    ) -> Result<Projected> {
        let Projection {
            plane,
            most_stretch,
        } = by.into();
        let areas = drawing.0.profiles();
        at_depth("engrave along", Way::In, depth, |mm| {
            self.0
                .engraved_along(areas, plane.0, mm, most_stretch, Tolerance::STANDARD)
        })
        .map(Projected::of_kernel)
    }
}

/// Makes a detail, or says which height or depth would have worked
fn at_depth<T>(step: &str, way: Way, asked: Length, make: impl Fn(f64) -> Made<T>) -> Result<T> {
    use DetailErrorKind as Kind;
    let e = match make(asked.in_mm()) {
        Ok(made) => return Ok(made),
        Err(e) => e,
    };
    let could_fit = matches!(e.kind, Kind::OffFace | Kind::TooDeep | Kind::AreasMeet);
    let most = if could_fit {
        most_that_works(asked, make).map_err(|e| detail_fault(step, e))?
    } else {
        None
    };
    let Some(most) = most else {
        return Err(detail_fault(step, e));
    };
    // less would have worked, so all of the drawing lies on the face, and something is wrong only
    // at the other end of the detail
    let fault = match (e.kind, way) {
        (Kind::OffFace, Way::In) => placed(
            Fault::new(
                FaultCode::ThroughWall,
                step,
                "the cut comes out on another side of the part",
            ),
            e,
        ),
        (Kind::OffFace, Way::Out) => detail_fault(
            step,
            DetailError {
                kind: Kind::Blocked,
                ..e
            },
        ),
        _ => detail_fault(step, e),
    };
    Err(fault.measured(asked, most).hint(match way {
        Way::Out => "use a smaller height",
        Way::In => "use a smaller depth, and leave enough of the wall to print",
    }))
}

/// The largest height or depth below `asked` that has been made without a fault. Fails only when the
/// budget is used up
fn most_that_works<T>(asked: Length, make: impl Fn(f64) -> Made<T>) -> Made<Option<Length>> {
    let at = |steps: f64| steps * SIZE_STEP;
    let works = |steps: f64| match make(at(steps)) {
        Ok(_) => Ok(true),
        Err(e) if matches!(e.kind, DetailErrorKind::Shape(OverBudget(_))) => Err(e),
        Err(_) => Ok(false),
    };
    let (mut least, mut most) = (1.0, (asked.in_mm() / SIZE_STEP).ceil());
    let has_room = least < most;
    if !has_room || !works(least)? {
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
    Ok(Some(Length::mm(at(least))))
}

fn placed(fault: Fault, e: DetailError) -> Fault {
    match e.place {
        Some(place) => fault.at(place.into()),
        None => fault,
    }
}

/// Names the step, the place and the size that fits
fn detail_fault(step: &str, e: DetailError) -> Fault {
    use DetailErrorKind as Kind;
    let (code, hint) = match e.kind {
        Kind::Shape(kind) => coded(kind),
        // a model has its skin before it draws on it
        Kind::Skin(_) => (FaultCode::NotFound, None),
        Kind::BadDepth => (
            FaultCode::BadSize,
            Some("give a height or a depth above zero"),
        ),
        Kind::OverlapsItself => (
            FaultCode::OverlapsItself,
            Some("make the drawing shorter, or keep it away from the tip of a cone"),
        ),
        Kind::TooDeep => (FaultCode::DetailTooDeep, None),
        Kind::OffFace => (
            FaultCode::OffFace,
            Some("move the drawing or make it smaller, so that all of it lies on the face"),
        ),
        Kind::Blocked => (
            FaultCode::Blocked,
            Some("move the drawing away from the step or the narrow space there"),
        ),
        Kind::TooSteep => (
            FaultCode::TooSteep,
            Some("make the drawing smaller, or place it where the surface faces it"),
        ),
        Kind::AreasMeet => (
            FaultCode::AreasMeet,
            Some("move the areas apart, or join them into one"),
        ),
        Kind::CannotClose => (FaultCode::CannotClose, None),
        Kind::TooFine => (
            FaultCode::TooFine,
            Some("use a simpler or a smaller drawing"),
        ),
    };
    let fault = placed(Fault::new(code, step, e.kind.to_string()), e);
    let fault = match e.room {
        Some(Room::Length { found, most } | Room::Reach { found, most }) => {
            // one step less where it is a whole one, so that the number itself works
            let works = ((most / SIZE_STEP).ceil() - 1.0) * SIZE_STEP;
            fault.measured(Length::mm(found), Length::mm(works))
        }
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

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use bloodcad_kernel::{Limit, ShapeErrorKind};
    use bloodcad_units::Length;

    use super::{DetailError, DetailErrorKind, most_that_works};

    #[test]
    fn the_search_for_a_depth_that_works_ends_with_the_budget() {
        let tries = Cell::new(0);
        let up_to = |most: f64, end: DetailErrorKind| {
            tries.set(0);
            most_that_works(Length::mm(5.0), |mm| {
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
