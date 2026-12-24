//! Drawings, grips and textures on the faces of a solid

mod fault;
mod free;
mod grip;
mod inlay;
mod nozzle;
mod texture;

use std::sync::Arc;

use bloodcad_kernel::{self as kernel, DetailErrorKind, MOST_STRETCH, Tolerance};
use bloodcad_units::{Length, Quantity};

use crate::drawing::{Drawing, Loop};
use crate::fault::{Fault, FaultCode, Result};
use crate::path::Path;
use crate::place::{Direction, Plane};
use crate::point::{Point2, Point3};
use crate::solid::Solid;
use crate::wire::Wire;
use fault::{Made, Step};

pub use free::FreeSkin;
pub use grip::{Grip, GripEnd, GripPattern, Gripped};
pub use inlay::{Inlaid, Inlay, InlayFit, InlayLip};
pub use kernel::{PrintedFace, ReliefPrint};
pub use nozzle::{DrawnWidth, GripPrint, Legibility, Nozzle, TexturePrint};
pub use texture::{HeightMap, OpenEnds, Texture, TextureSpan, Textured, WholeSkin};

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

    /// The radius for [`TextOptions::bend`](crate::TextOptions::bend) that keeps a line of text level
    /// around a cone, where a straight line climbs away from the edge of the part. `None` on other
    /// faces, and where the text does not stand upright on the cone
    ///
    /// Leave the text at its start, which then lies at the place
    pub fn bend(&self) -> Option<Length> {
        self.0.bend().map(Length::mm)
    }

    /// The length of one turn around the part at the origin. `None` on a flat face and on a ball
    ///
    /// A drawing that runs around the part has to be shorter
    pub fn turn_length(&self) -> Option<Length> {
        self.0.turn_length().map(Length::mm)
    }
}

/// Lines on faces
impl Path {
    /// Lays it on a face, where it bends as a drawing does. A slanted line on a cylinder becomes a
    /// screw line, and may go around several times
    pub fn on_skin(&self, on: &Skin) -> Result<Wire> {
        line(self.0.on_skin(&on.0))
    }
}

/// Outlines on faces
impl Loop {
    /// Lays it on a face as a closed wire, where it bends as a drawing does
    pub fn on_skin(&self, on: &Skin) -> Result<Wire> {
        line(self.0.loops()[0].on_skin(&on.0))
    }
}

fn line(made: Made<kernel::Wire>) -> Result<Wire> {
    made.map(Wire).map_err(|e| Step::Line.fault(e))
}

/// How a drawing falls onto a part: straight along the normal of a plane, against its direction
///
/// The fall starts at the plane. Each area lands on the first surface below it, and what lies over
/// the plane does not count, so a plane between a roof and a floor puts the drawing on the floor. A
/// plane inside of the material is refused, and so is an area that would land on two pieces of
/// surface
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
        Step::Raise
            .at_depth(height, |mm| {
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
        Step::Engrave
            .at_depth(depth, |mm| {
                self.0.engraved(areas, &on.0, mm, Tolerance::STANDARD)
            })
            .map(|s| Self(Arc::new(s)))
    }

    /// Cuts a drawing through the wall below a face, such as a slot into a tube
    ///
    /// It goes in square to the face and ends in the first space behind the wall, so the far side
    /// of a tube stays whole
    pub fn pierced(&self, drawing: &Drawing, on: &Skin) -> Result<Self> {
        let made = self
            .0
            .pierced(drawing.0.profiles(), &on.0, Tolerance::STANDARD);
        made.map(|s| Self(Arc::new(s))).map_err(|e| {
            let fault = Step::Pierce.fault(e);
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
        Step::RaiseAlong
            .at_depth(height, |mm| {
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
        Step::EngraveAlong
            .at_depth(depth, |mm| {
                self.0
                    .engraved_along(areas, plane.0, mm, most_stretch, Tolerance::STANDARD)
            })
            .map(Projected::of_kernel)
    }
}
