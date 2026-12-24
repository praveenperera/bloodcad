//! Holes with the shape of a drawing through the wall below a surface

use super::error::{DetailError, DetailErrorKind};
use super::stretch::MOST_OF_RADIUS;
use super::tool::{Floor, Tool};
use crate::error::ShapeError;
use crate::profile::Profile;
use crate::skin::turned::triangle_middle;
use crate::skin::{Base, Skin, Span, Unrolled, segment_near};
use crate::solid::Solid;
use crate::tolerance::{SPECK, Tolerance};

/// The depth of the first look below the surface, in mm. Each further one goes twice as deep
const FIRST_LOOK: f64 = 2.0;

/// The farthest that a tool goes on behind the wall, in mm
const BEHIND_WALL: f64 = 1.0;

impl Solid {
    /// Cuts a drawing through the wall below a surface, such as a slot into a tube
    ///
    /// The hole has the size of the drawing on the surface and goes in square to it. So it gets
    /// narrower on the way into a tube, and wider from a hole outwards. Each area of the drawing
    /// ends in the first space behind its wall, and leaves what comes after. The walls of the hole
    /// get the numbers of [`engraved`](Self::engraved). An area with a hole in it leaves a loose
    /// piece
    ///
    /// Fails with `TooDeep` when there is material as far as the axis, where a hole would meet
    /// itself. Use [`cut`](Self::cut) with an [`extrude`](crate::extrude) for a hole across a whole
    /// part
    pub fn pierced(
        &self,
        drawing: &[Profile],
        on: &Skin,
        tolerance: Tolerance,
    ) -> Result<Self, DetailError> {
        let on = on.fitting(drawing, tolerance)?;
        let crest = on.clear(tolerance);
        // a shallow cut tells whether the whole drawing lies on the face. A flat face has no facets
        // to get below, so the cut stays above the other side of any sheet that can be printed
        let shallow = if on.base.is_flat() {
            10.0 * SPECK
        } else {
            crest
        };
        let down_to = |depth: f64| Span {
            low: -depth,
            high: crest,
        };
        let foot = on.tool(drawing, down_to(shallow), tolerance)?;
        foot.engrave(self, Floor::Whole)?;
        on.check_way(self, &foot)?;
        let parts = drawing
            .iter()
            .map(|p| {
                let depth = self.wall_below(p, &on, crest, tolerance)?;
                on.wrap(p, down_to(depth), tolerance)
            })
            .collect::<Result<Vec<_>, _>>()?;
        let tool = Tool::of(&parts)?;
        let left = tool.engrave(self, Floor::Open)?;
        if Tool::shows(&tool.lows, &left, self) {
            return Err(DetailErrorKind::Blocked.at(tool.spot_inside(&tool.lows, self)));
        }
        Ok(left)
    }

    /// The depth at which one area of a drawing has left the wall and met nothing else
    fn wall_below(
        &self,
        area: &Profile,
        on: &Skin,
        crest: f64,
        tolerance: Tolerance,
    ) -> Result<f64, DetailError> {
        let middle = on.place(area.loops()[0].bounds().center(), 0.0);
        let most = on.deepest(self, area, tolerance)?;
        let mut look = FIRST_LOOK.min(most);
        // the deepest look so far, and the least depth at which no hole can be made
        let (mut seen, mut folds) = (0.0, f64::INFINITY);
        loop {
            let heights = Span {
                low: -look,
                high: crest,
            };
            let hole = match on.wrap(area, heights, tolerance) {
                Ok(hole) => hole,
                // near the axis or the center the sides of a hole meet. How near depends on the
                // drawing, and the wall can end long before that
                Err(e) if matches!(e.kind, DetailErrorKind::TooDeep | DetailErrorKind::TooFine) => {
                    if look - seen <= crest {
                        return Err(DetailErrorKind::TooDeep.at(middle));
                    }
                    folds = look;
                    look = f64::midpoint(seen, look);
                    continue;
                }
                Err(e) => return Err(e),
            };
            seen = look;
            let shared = Tool::of(&[hole])?.shared(self)?;
            // the end of the wall, and the nearest material behind it
            let (mut end, mut next, mut place) = (0.0_f64, look, middle);
            for body in shared.bodies()? {
                let mut all = Span::EMPTY;
                let mut top = middle;
                for t in body.triangles() {
                    let corners = body.triangle(t);
                    let own = on.base.heights(corners, all.low);
                    if own.high > all.high {
                        top = triangle_middle(corners);
                    }
                    all = all.join(own);
                }
                if all.high >= -(on.sag + SPECK) {
                    end = end.max(-all.low);
                } else if -all.high < next {
                    next = -all.high;
                    place = top;
                }
            }
            if next - end >= 2.0 * crest && end < look - crest {
                return Ok(end + ((next - end) / 2.0).min(BEHIND_WALL));
            }
            if next < look {
                return Err(DetailErrorKind::Blocked.at(place));
            }
            if look >= most {
                return Err(DetailErrorKind::TooDeep.at(middle));
            }
            look = if 2.0 * look < folds {
                (2.0 * look).min(most)
            } else if folds - look > crest {
                f64::midpoint(look, folds)
            } else {
                return Err(DetailErrorKind::TooDeep.at(middle));
            };
        }
    }
}

impl Skin {
    /// How deep a drawing can go at most: past the whole part, or nearly to the axis
    fn deepest(
        &self,
        part: &Solid,
        area: &Profile,
        tolerance: Tolerance,
    ) -> Result<f64, ShapeError> {
        let past = part
            .points()
            .iter()
            .fold(0.0_f64, |past, &p| past.max(-self.base.height_of(p)))
            + 2.0 * BEHIND_WALL;
        Ok(match &self.base {
            Base::Ball(ball) if ball.side > 0.0 => MOST_OF_RADIUS * ball.radius,
            Base::Unrolls(Unrolled::Cylinder { radius, side, .. }) if *side > 0.0 => {
                MOST_OF_RADIUS * radius
            }
            Base::Unrolls(shape @ Unrolled::Cone { sin, cos, side, .. }) if *side > 0.0 => {
                let mut least = f64::INFINITY;
                for l in area.region(tolerance)?.loops() {
                    for (&p, &q) in l.iter().zip(l.iter().cycle().skip(1)) {
                        let near = segment_near(shape.unrolled(p), shape.unrolled(q));
                        least = least.min(near.len());
                    }
                }
                MOST_OF_RADIUS * least * sin / cos
            }
            Base::Turned(shape) => {
                let region = area.region(tolerance)?;
                let along = region.loops()[0].iter().map(|&p| shape.turn.vector(p).y);
                past.min(shape.room_below(Span::of(along)))
            }
            Base::Ball(_) | Base::Unrolls(_) => past,
        })
    }
}
