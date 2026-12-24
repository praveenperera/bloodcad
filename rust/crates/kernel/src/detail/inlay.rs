//! Pieces of a second material that lie in a part, flush with its surface
//!
//! An inlay is what a part and a tool have in common, and the body is the part without the tool. Both
//! come from the same tool, so they share one surface and leave no gap

mod column;
mod floor;

use super::check_depth;
use super::error::{DetailError, DetailErrorKind};
use super::tool::{Floor, REACH_OUT, Tool, faces_behind};
use crate::drawing::{CornerJoin, Drawing};
use crate::error::ShapeErrorKind::BadSize;
use crate::ids::{Id, Triangle};
use crate::plane::Plane;
use crate::skin::turned::triangle_middle;
use crate::skin::{Skin, Span};
use crate::solid::Solid;
use crate::tolerance::{SPECK, Tolerance};
use floor::Below;

/// A part made of two materials: the body with a room under its surface, and the piece that fills
/// this room
///
/// Together they have the outside of the part
#[derive(Clone, Debug)]
pub struct Inlay {
    /// The part without the room
    pub body: Solid,
    /// What fills the room
    pub inlay: Solid,
}

/// A lip under the surface that holds an inlay in the body. It goes down to the floor
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InlayLip {
    /// How much wider than the drawing it is all around, in mm
    pub width: f64,
    /// How far under the surface it begins, in mm
    pub below: f64,
}

/// What an inlay is made of below its surface
struct Shape<'a> {
    /// The drawing that shows
    shown: &'a Drawing,
    depth: f64,
    foot: Option<Foot>,
}

/// The drawing of a lip, and where it begins
struct Foot {
    wide: Drawing,
    below: f64,
}

impl<'a> Shape<'a> {
    fn new(shown: &'a Drawing, depth: f64, lip: Option<InlayLip>) -> Result<Self, DetailError> {
        check_depth(depth)?;
        let foot = lip.map(|l| l.under(shown, depth)).transpose()?;
        Ok(Self { shown, depth, foot })
    }

    /// The drawing of the floor
    fn widest(&self) -> &Drawing {
        self.foot.as_ref().map_or(self.shown, |f| &f.wide)
    }

    /// The tool for the inlay, out of one for each drawing between two heights. The one that shows
    /// goes up to `high`
    fn tool(
        &self,
        high: f64,
        between: impl Fn(&Drawing, Span) -> Result<Tool, DetailError>,
    ) -> Result<Tool, DetailError> {
        let low = -self.depth;
        let Some(foot) = &self.foot else {
            return between(self.shown, Span { low, high });
        };
        let top = -foot.below;
        let lower = between(&foot.wide, Span { low, high: top })?;
        // it ends inside of the lip, where no two floors meet
        let middle = -(self.depth + foot.below) / 2.0;
        let upper = between(self.shown, Span { low: middle, high })?;
        // the top of the lip counts as a floor, since it has to stay under the surface too
        let mut lows = faces_behind(&lower.lows, &upper.solid);
        lows.extend(faces_behind(&lower.highs, &upper.solid));
        Ok(Tool {
            solid: upper.solid.union(&lower.solid)?,
            lows,
            highs: upper.highs,
        })
    }
}

impl InlayLip {
    /// The lip for a drawing with a floor at a depth
    fn under(self, shown: &Drawing, depth: f64) -> Result<Foot, DetailError> {
        let is_between = self.below > SPECK && self.below < depth - SPECK;
        if !is_between {
            return Err(DetailErrorKind::BadDepth.into());
        }
        let is_wider = self.width > 0.0;
        if !is_wider {
            return Err(DetailErrorKind::Shape(BadSize).into());
        }
        Ok(Foot {
            wide: shown.offset(self.width, CornerJoin::Round)?,
            below: self.below,
        })
    }
}

impl Tool {
    /// Parts a solid into what lies in the tool and what does not
    fn inlay(&self, part: &Solid) -> Result<Inlay, DetailError> {
        let body = self.engrave(part, Floor::Whole)?;
        let pieces = body.bodies()?;
        if pieces.len() > part.bodies()?.len() {
            let volumes: Vec<f64> = pieces.iter().map(Solid::volume).collect();
            let least = (1..pieces.len()).fold(0, |least, i| {
                if volumes[i] < volumes[least] {
                    i
                } else {
                    least
                }
            });
            let place = triangle_middle(pieces[least].triangle(Triangle::new(0)));
            return Err(DetailErrorKind::Loose.at(place));
        }
        Ok(Inlay {
            body,
            inlay: self.shared(part)?,
        })
    }
}

impl Solid {
    /// Lays a drawing into a surface as a piece of its own, for a second material or color
    ///
    /// The inlay ends flush with the surface and is `depth` thick everywhere, measured square to the
    /// surface. It fits without a gap, for parts that a printer makes in one go. A lip under the
    /// surface, wider than the drawing, keeps it in the body. A part that the lip would cut loose is
    /// refused
    pub fn inlaid(
        &self,
        drawing: &Drawing,
        on: &Skin,
        depth: f64,
        lip: Option<InlayLip>,
        tolerance: Tolerance,
    ) -> Result<Inlay, DetailError> {
        let shape = Shape::new(drawing, depth, lip)?;
        let on = on.fitting(shape.widest().profiles(), tolerance)?;
        let tool = shape.tool(on.clear(tolerance), |d, heights| {
            on.tool(d.profiles(), heights, tolerance)
        })?;
        let made = tool.inlay(self)?;
        on.check_way(self, &tool)?;
        Ok(made)
    }

    /// Lays a drawing into any surface, such as a handle of a free shape. See
    /// [`inlaid`](Self::inlaid)
    ///
    /// The drawing lies on `plane` and falls onto the part against the normal of the plane, as in
    /// [`engraved_along`](Self::engraved_along). The sides go on straight in that direction, and the
    /// depth is even, measured square to each face. Below an edge the floors of both faces go on
    /// until they meet, so under a valley that corner lies farther from the edge itself than
    /// `depth`. More than `most_stretch` is refused
    pub fn inlaid_along(
        &self,
        drawing: &Drawing,
        plane: Plane,
        depth: f64,
        lip: Option<InlayLip>,
        most_stretch: f64,
        tolerance: Tolerance,
    ) -> Result<Inlay, DetailError> {
        let shape = Shape::new(drawing, depth, lip)?;
        let wide = shape.widest();
        let under = |d: &Drawing| self.patches_below(d.profiles(), plane, most_stretch, tolerance);
        let patches = under(wide)?.patches;
        // the drawing itself can lie on several pieces of the surface where the wide one lies on one
        if shape.foot.is_some() {
            under(drawing)?;
        }
        let mut below = Below::new(self, wide, plane, depth, most_stretch, tolerance)?;
        below.keep_around(&patches)?;
        let floor = below.trimmed()?;
        let tool = shape.tool(REACH_OUT, |d, heights| {
            floor.column(d, plane, heights, tolerance)
        })?;
        let made = tool.inlay(self)?;
        below.check_inlay(&made.inlay)?;
        Ok(made)
    }
}
