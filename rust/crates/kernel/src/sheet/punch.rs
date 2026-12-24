//! Holes with the outline of a drawing

use std::f64::consts::PI;

use super::Sheet;
use crate::affine::Affine;
use crate::curve::MEET;
use crate::drawing::CornerJoin;
use crate::error::{
    ShapeError,
    ShapeErrorKind::{BadAngle, BadSize, Nothing},
};
use crate::solid::Solid;
use crate::tolerance::{REACH, Tolerance};
use crate::trig::tan;

/// How deep a hole goes, and how its walls stand
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PunchOptions {
    /// Depth in mm, or all the way through when left out
    pub depth: Option<f64>,
    /// How far the walls lean inward on the way down, in degrees. The hole gets narrower, or wider
    /// when negative, as a dovetail needs
    pub draft: f64,
    /// How walls that part at a corner go around it, as in [`Drawing::offset`](crate::Drawing::offset).
    /// These are the corners that point into the hole, or out of it when it gets wider
    pub join: CornerJoin,
    /// How closely facets follow round walls
    pub tolerance: Tolerance,
}

impl Default for PunchOptions {
    fn default() -> Self {
        Self {
            depth: None,
            draft: 0.0,
            join: CornerJoin::Round,
            tolerance: Tolerance::STANDARD,
        }
    }
}

impl Solid {
    /// Cuts the drawing into the solid, from the plane of the sheet against its normal
    ///
    /// The material above the plane stays. With a draft every wall leans by the same angle, so at each
    /// depth the hole is its outline offset inward, or outward when the draft is negative. Rounded
    /// corners and short edges may end on the way down. Without a depth, the bottom is the farthest
    /// corner of the solid below the sheet
    ///
    /// Fails with `Nothing` when the hole or an arm of it closes up above the bottom, and with
    /// `Touching` when it would come apart or a post in it would reach its wall. In a hole that gets
    /// wider the same holds for the posts in it and for the material between its arms. Beveled and
    /// mitered corners can also fail with `Unclear` once a short wall beside them has ended
    pub fn punch(&self, sheet: &Sheet, options: &PunchOptions) -> Result<Self, ShapeError> {
        let &PunchOptions {
            depth,
            draft,
            join,
            tolerance,
        } = options;
        let is_draft = draft.abs() < 89.0;
        if !is_draft {
            return Err(BadAngle.into());
        }
        let depth = match depth {
            Some(d) => d,
            None => self.depth_below(sheet, draft == 0.0)?,
        };
        let is_depth = depth > MEET && depth <= REACH;
        if !is_depth {
            return Err(BadSize.into());
        }
        if draft == 0.0 {
            return self.cut(&sheet.extrude(-depth, tolerance)?);
        }
        let lean = tan(draft * PI / 180.0);
        let place = Affine::onto(sheet.plane());
        let mut rest = self.clone();
        for p in sheet.drawing().profiles() {
            let tool = p.drafted(depth, lean, join, tolerance)?;
            rest = rest.cut(&tool.moved(place)?)?;
        }
        Ok(rest)
    }

    /// A little more than the way from the sheet down to the farthest corner
    fn depth_below(&self, sheet: &Sheet, is_upright: bool) -> Result<f64, ShapeError> {
        let (from, n) = (sheet.plane().origin(), sheet.plane().normal().vector());
        let depths = self.points().iter().map(|&p| (from - p).dot(n));
        let far = depths.fold(0.0, f64::max);
        if far <= MEET {
            return Err(Nothing.into());
        }
        // leaning walls may meet soon after they leave the solid
        Ok(far + if is_upright { 1.0 } else { 0.01 })
    }
}
