//! Round bars between points, alone and joined into frames and trusses

mod error;
mod plan;

use std::f64::consts::PI;

use crate::error::{ShapeError, ShapeErrorKind};
use crate::plane::Direction;
use crate::primitive::{RoundOptions, cylinder};
use crate::solid::Solid;
use crate::tolerance::Tolerance;
use crate::trig::{atan2, hypot};
use crate::vector::V3;

use error::FrameErrorKind::{CutOff, Nothing};
pub use error::{FrameError, FrameErrorKind};
use plan::Plan;

/// How thick the bars of a frame are, in mm
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BarRadius<'a> {
    /// All of them alike
    Even(f64),
    /// One for each bar, in their order
    Each(&'a [f64]),
}

/// Into how many pieces a frame may fall
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FrameBodies {
    /// It has to hang together
    #[default]
    One,
    /// Any number, for example posts that a plate joins later
    Several,
}

/// Options of a [`frame`]
#[derive(Clone, Copy, Debug, Default)]
pub struct FrameOptions<'a> {
    /// The radius of all balls. Without one, each ball is a seventh larger than the thickest bar
    /// that it joins
    pub ball: Option<f64>,
    /// Keep only what lies inside of this solid
    pub trim: Option<&'a Solid>,
    /// Whether the result may have several bodies
    pub bodies: FrameBodies,
    /// How closely the facets follow the bars and balls
    pub tolerance: Tolerance,
}

/// A round bar with flat ends whose middle line runs from one point to another
///
/// [`cylinder`] takes a height and a direction instead. Fails with `Degenerate` if the points are in
/// the same place
pub fn rod(from: V3, to: V3, radius: f64, tolerance: Tolerance) -> Result<Solid, ShapeError> {
    let way = to - from;
    let options = RoundOptions {
        at: from,
        axis: Direction::new(way)?,
        tolerance,
        ..RoundOptions::default()
    };
    cylinder(radius, way.len(), options)
}

/// How far a bar leans from upright, in degrees from 0 to 90
///
/// A bar prints without supports if this is at most the limit of the printer for overhangs, often 45
/// to 50, and if its lower end stands on something. One that hangs from its upper end starts in the
/// air, which [`air_starts`](Solid::air_starts) finds
pub fn rod_lean(from: V3, to: V3) -> Result<f64, ShapeError> {
    let v = Direction::new(to - from)?.vector();
    Ok(atan2(hypot(v.x, v.y), v.z.abs()) * 180.0 / PI)
}

/// Joins round bars between points into one solid, with a ball around each point
///
/// `bars` are pairs of numbers of points, from 0. Bars may cross each other. The facets come from the
/// tolerance, as for a [`cylinder`]
pub fn frame(
    points: &[V3],
    bars: &[(usize, usize)],
    radius: BarRadius,
    options: &FrameOptions,
) -> Result<Solid, FrameError> {
    let plan = Plan::new(points, bars, radius)?;
    let pieces = plan.pieces(options.ball, options.tolerance)?;
    let made = Solid::join_all(&pieces.iter().collect::<Vec<_>>())?;
    let has_to_hold = options.bodies == FrameBodies::One;
    // bars without a common point may still cross, which only the solid shows
    let may_be_apart = has_to_hold && !plan.is_linked();
    let Some(room) = options.trim else {
        if may_be_apart {
            plan.check_joined(&made)?;
        }
        return Ok(made);
    };
    let trimmed = made.intersect(room).map_err(|e| match e.kind {
        ShapeErrorKind::Nothing => Nothing.into(),
        _ => FrameError::from(e),
    })?;
    if !has_to_hold {
        return Ok(trimmed);
    }
    let bodies = trimmed.bodies()?;
    let [first, rest @ ..] = bodies.as_slice() else {
        return Err(Nothing.into());
    };
    if rest.is_empty() {
        return Ok(trimmed);
    }
    if may_be_apart {
        plan.check_joined(&made)?;
    }
    let least = rest.iter().fold(first, |least, b| {
        if b.volume() < least.volume() {
            b
        } else {
            least
        }
    });
    Err(CutOff.at(least.bounds().center()))
}
