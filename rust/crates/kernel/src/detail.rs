//! Surface detail: drawings raised from a face, engraved into it or cut through the wall below it
//!
//! A detail is a solid that reaches a little into the part or out of it, and a Boolean joins the
//! two. Face numbers then prove that no piece of it hangs in the air or breaks through

mod cells;
mod cone;
mod error;
mod grip;
mod heights;
mod inlay;
mod landing;
mod lean;
mod net;
mod nozzle;
mod places;
mod project;
mod stretch;
mod strips;
mod texture;
mod through;
mod tool;
mod whole;

pub use error::{DetailError, DetailErrorKind, Room};
pub use grip::{Grip, GripEnd, GripOptions, GripPattern, Groove};
pub use heights::{HeightMap, HeightMapError};
pub use inlay::{Inlay, InlayLip};
pub use nozzle::{GripPrint, Legibility, Nozzle, PrintedFace, ReliefPrint, TexturePrint};
pub use project::Projected;
pub use stretch::MOST_STRETCH;
pub use texture::{
    FreeSkin, Texture, TextureEnd, TextureOptions, TextureScale, TextureShape, TextureSpan,
};
pub use whole::WholeSkin;

use std::f64::consts::TAU;

use crate::error::ShapeError;
use crate::profile::Profile;
use crate::skin::{Base, Skin, Span, Unrolled};
use crate::solid::Solid;
use crate::tolerance::{REACH, SPECK, Tolerance};
use crate::vector::{V2, V3, v2};
use tool::{Floor, REACH_OUT, Tool};

/// The least gap between the ends of a detail that goes around the part, in mm
const LEAST_GAP: f64 = 0.001;

/// How much of a turn areas that go around a part together leave free, in radians
const LEAST_TURN: f64 = 1e-4;

/// How much of a turn a drawing can take at most, where the circle around the axis is the smallest
fn most_turn(thinnest: f64) -> f64 {
    TAU - LEAST_TURN.max(LEAST_GAP / thinnest)
}

/// Refuses a depth that is no depth
fn check_depth(depth: f64) -> Result<(), DetailError> {
    let is_depth = depth > SPECK && depth <= REACH;
    if !is_depth {
        return Err(DetailErrorKind::BadDepth.into());
    }
    Ok(())
}

/// All corners of a drawing as it becomes facets
fn corners_of(drawing: &[Profile], tolerance: Tolerance) -> Result<Vec<V2>, ShapeError> {
    let mut out = Vec::new();
    for p in drawing {
        out.extend(p.region(tolerance)?.loops().iter().flatten());
    }
    Ok(out)
}

impl Skin {
    /// The skin for a drawing, which can go on to the smooth neighbors of the face
    fn fitting(&self, drawing: &[Profile], tolerance: Tolerance) -> Result<Self, ShapeError> {
        let Some(wide) = self.neighbors() else {
            return Ok(self.clone());
        };
        let corners = corners_of(drawing, tolerance)?;
        let along = corners.iter().map(|&q| wide.shape.turn.vector(q).y);
        Ok(self.reaching(Span::of(along)))
    }

    /// How far a tool has to reach past the surface to lie clear of all its facets
    fn clear(&self, tolerance: Tolerance) -> f64 {
        self.sag + tolerance.chord + REACH_OUT
    }

    /// Whether a triangle of a part lies on the surface, as far as its facets can
    fn is_near(&self, t: [V3; 3]) -> bool {
        let far = t
            .iter()
            .fold(0.0_f64, |far, &p| far.max(self.base.height_of(p).abs()));
        far <= self.sag + SPECK
    }

    /// Refuses a tool that meets more of the part than the surface itself, such as a step above the
    /// surface or a cavity below it
    fn check_way(&self, part: &Solid, tool: &Tool) -> Result<(), DetailError> {
        tool.check_way(part, |t| self.is_near(t), |_| false)
    }

    /// One area of a drawing as a solid between two heights over the surface
    fn wrap(
        &self,
        area: &Profile,
        heights: Span,
        tolerance: Tolerance,
    ) -> Result<Solid, DetailError> {
        match &self.base {
            Base::Unrolls(shape) => strips::wrap(shape, area, heights, tolerance),
            Base::Ball(ball) => cone::wrap(ball, area, heights, tolerance),
            Base::Turned(shape) => net::wrap(shape, area, heights, tolerance),
        }
    }

    /// A drawing as a tool between two heights over the surface
    fn tool(
        &self,
        drawing: &[Profile],
        heights: Span,
        tolerance: Tolerance,
    ) -> Result<Tool, DetailError> {
        let parts = drawing
            .iter()
            .map(|p| self.wrap(p, heights, tolerance))
            .collect::<Result<Vec<_>, _>>()?;
        self.check_turn(drawing, tolerance)?;
        Tool::of(&parts)
    }

    /// Refuses areas that go around the part together. Each leaves room for itself alone
    fn check_turn(&self, drawing: &[Profile], tolerance: Tolerance) -> Result<(), DetailError> {
        let mut turns = Span::EMPTY;
        let mut end = v2(0.0, 0.0);
        for q in corners_of(drawing, tolerance)? {
            let Some(sweep) = self.base.sweep(q) else {
                return Ok(());
            };
            if sweep > turns.high {
                end = q;
            }
            turns = turns.with(sweep);
        }
        if turns.length() >= TAU - LEAST_TURN {
            let e = DetailErrorKind::OverlapsItself.at(self.place(end, 0.0));
            let radius = match &self.base {
                Base::Unrolls(Unrolled::Cylinder { radius, .. }) => *radius,
                Base::Turned(shape) => shape.radius,
                // an angle on a cone is no length, as each height has its own
                Base::Unrolls(_) | Base::Ball(_) => return Err(e),
            };
            return Err(e.with_room(Room::Length {
                found: turns.length() * radius,
                most: (TAU - LEAST_TURN) * radius,
            }));
        }
        Ok(())
    }
}

impl Solid {
    /// Raises a drawing from a surface by `height`, measured square to the surface
    ///
    /// The outer face of each area gets [`END_FACE`](crate::END_FACE) and its walls
    /// [`FaceNumber::wall`](crate::FaceNumber::wall), all counted behind the faces of the part, one
    /// area of the drawing after the other
    pub fn raised(
        &self,
        drawing: &[Profile],
        on: &Skin,
        height: f64,
        tolerance: Tolerance,
    ) -> Result<Self, DetailError> {
        check_depth(height)?;
        let on = on.fitting(drawing, tolerance)?;
        // the foot has to lie in the material, and facets of the part and of the foot sag
        let heights = Span {
            low: -on.clear(tolerance),
            high: height,
        };
        let tool = on.tool(drawing, heights, tolerance)?;
        let all = tool.raise(self)?;
        on.check_way(self, &tool)?;
        Ok(all)
    }

    /// Engraves a drawing into a surface to `depth`, measured square to the surface
    ///
    /// The floor has to stay whole. Each one gets [`START_FACE`](crate::START_FACE) and its walls
    /// [`FaceNumber::wall`](crate::FaceNumber::wall), counted as in [`raised`](Self::raised)
    pub fn engraved(
        &self,
        drawing: &[Profile],
        on: &Skin,
        depth: f64,
        tolerance: Tolerance,
    ) -> Result<Self, DetailError> {
        check_depth(depth)?;
        let on = on.fitting(drawing, tolerance)?;
        // the facets of a hole stand out from its surface, and those of the tool sag towards the
        // part
        let heights = Span {
            low: -depth,
            high: on.clear(tolerance),
        };
        let tool = on.tool(drawing, heights, tolerance)?;
        let left = tool.engrave(self, Floor::Whole)?;
        on.check_way(self, &tool)?;
        Ok(left)
    }
}
