//! Pieces of a second material that lie in a part, flush with its surface
//!
//! An inlay is what a part and a tool have in common, and the body is the part without the tool. Both
//! come from the same tool, so they share one surface and leave no gap

mod column;
mod floor;

use super::check_depth;
use super::error::{DetailError, DetailErrorKind};
use super::landing::Landing;
use super::tool::{Floor, REACH_OUT, Tool, faces_behind};
use crate::drawing::{CornerJoin, Drawing};
use crate::error::ShapeErrorKind::BadSize;
use crate::ids::{Id, Triangle};
use crate::plane::Plane;
use crate::profile::Profile;
use crate::side::PointSide;
use crate::skin::turned::triangle_middle;
use crate::skin::{Skin, Span};
use crate::solid::Solid;
use crate::tolerance::{SPECK, Tolerance};
use floor::{Below, check_inlay};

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
struct Shape {
    /// The drawing that shows
    shown: Drawing,
    depth: f64,
    foot: Option<Foot>,
}

/// The drawing of a lip, and where it begins
struct Foot {
    wide: Drawing,
    below: f64,
}

impl Shape {
    fn new(shown: &Drawing, depth: f64, lip: Option<InlayLip>) -> Result<Self, DetailError> {
        check_depth(depth)?;
        let foot = lip.map(|l| l.under(shown, depth)).transpose()?;
        Ok(Self {
            shown: shown.clone(),
            depth,
            foot,
        })
    }

    /// The shape of each area of the floor on its own
    fn areas(&self) -> Result<Vec<Self>, DetailError> {
        let area = |floor: &Profile| {
            let floor = Drawing::from(floor.clone());
            let Some(foot) = &self.foot else {
                return Ok(Self {
                    shown: floor,
                    depth: self.depth,
                    foot: None,
                });
            };
            // a lip can join several areas that show
            let is_over = |p: &&Profile| {
                let first = p.loops()[0].curves()[0].from_point();
                floor.side_of(first) == PointSide::Inside
            };
            let shown = self.shown.profiles().iter().filter(is_over);
            Ok(Self {
                shown: Drawing::checked(shown.cloned().collect())?,
                depth: self.depth,
                foot: Some(Foot {
                    wide: floor,
                    below: foot.below,
                }),
            })
        };
        self.widest().profiles().iter().map(area).collect()
    }

    /// The drawing of the floor
    fn widest(&self) -> &Drawing {
        self.foot.as_ref().map_or(&self.shown, |f| &f.wide)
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
            return between(&self.shown, Span { low, high });
        };
        let top = -foot.below;
        let lower = between(&foot.wide, Span { low, high: top })?;
        // it ends inside of the lip, where no two floors meet
        let middle = -(self.depth + foot.below) / 2.0;
        let upper = between(&self.shown, Span { low: middle, high })?;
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

/// Where the floor of an inlay lies
struct Room<'a> {
    part: &'a Solid,
    plane: Plane,
    most_stretch: f64,
    tolerance: Tolerance,
}

impl Room<'_> {
    /// The tool for a shape whose areas land at these places. All of them share one floor
    fn tool(&self, shape: &Shape, below: &mut Below) -> Result<Tool, DetailError> {
        let floor = below.trimmed()?;
        shape.tool(REACH_OUT, |d, heights| {
            floor.column(d, self.plane, heights, self.tolerance)
        })
    }

    fn below(&self, shape: &Shape) -> Result<Below<'_>, DetailError> {
        let Self {
            part,
            plane,
            most_stretch,
            tolerance,
        } = *self;
        Below::new(
            part,
            shape.widest(),
            plane,
            shape.depth,
            most_stretch,
            tolerance,
        )
    }

    /// The tool for a shape, given where each area of its floor lands
    ///
    /// A floor goes on beside its area as far as the surface does, and there it can lie under
    /// another area that lands higher up, such as on a shelf. Then each area gets a floor of its own
    fn tools(&self, shape: &Shape, landed: &[Landing]) -> Result<Tool, DetailError> {
        let mut below = self.below(shape)?;
        below.keep_around(landed)?;
        if !below.keeps_hidden(landed) {
            return self.tool(shape, &mut below);
        }
        let mut tools = Vec::with_capacity(landed.len());
        for (area, landing) in shape.areas()?.iter().zip(landed) {
            let own = std::slice::from_ref(landing);
            let mut below = self.below(area)?;
            below.bar_hidden(own);
            below.keep_around(own)?;
            tools.push(self.tool(area, &mut below)?);
        }
        Tool::side_by_side(tools)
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
    /// The drawing lies on `plane` and falls onto the first surface below it, as in
    /// [`raised_along`](Self::raised_along). The sides go on straight in that direction, and the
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
        let under = |d: &Drawing| self.landed(d.profiles(), plane, most_stretch, tolerance);
        let landed = under(shape.widest())?.areas;
        // the drawing itself can lie on several pieces of the surface where the wide one lies on one
        if shape.foot.is_some() {
            under(drawing)?;
        }
        let room = Room {
            part: self,
            plane,
            most_stretch,
            tolerance,
        };
        let made = room.tools(&shape, &landed)?.inlay(self)?;
        check_inlay(self, &made.inlay, &landed)?;
        Ok(made)
    }
}
