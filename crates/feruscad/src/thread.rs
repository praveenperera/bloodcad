//! Screw threads

use feruscad_kernel::{self as kernel, Hand, Tolerance};
use feruscad_units::Length;

use crate::fault::Result;
use crate::solid::Solid;
use crate::sweep::SweptStep;

/// The sizes of a screw thread
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ThreadSize {
    /// The nominal size, across the crests, such as 8 mm for M8
    pub diameter: Length,
    /// The way up of each turn, such as 1.25 mm for M8. Printed threads work best with 1.5 mm or
    /// more
    pub pitch: Length,
    /// The length of the rod or of the hole
    pub length: Length,
    /// The gap between a printed rod and its hole, from crest to groove on each side
    ///
    /// The rod gives up half of it and the cutter adds the other half, so that both fit when given
    /// the same value. Between the flanks of an ISO thread the gap is half as wide. Facets do not
    /// take any of it
    pub clearance: Length,
}

/// The shape of a screw thread
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ThreadOptions {
    /// The flat at the crest, as a part of the pitch
    pub crest: f64,
    /// The flat at the bottom of the groove, as a part of the pitch
    pub root: f64,
    /// The height of the ridge. When left out, the flanks are those of an ISO thread, which meet at
    /// 60 degrees
    pub depth: Option<Length>,
    /// The way it turns as it climbs
    pub hand: Hand,
    /// Slopes both ends by 45 degrees over the depth of the thread, so that a nut finds its way
    pub lead_in: bool,
}

impl Default for ThreadOptions {
    fn default() -> Self {
        let kernel::ThreadOptions {
            crest,
            root,
            hand,
            lead_in,
            ..
        } = kernel::ThreadOptions::default();
        Self {
            crest,
            root,
            depth: None,
            hand,
            lead_in,
        }
    }
}

/// Only the ridge of a thread, to join to a rod or to cut from a hole
///
/// The ridge winds on a wall, and all sizes count at that wall. The flanks go on for 0.3 mm inside
/// the wall, so that both join
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RidgeOptions {
    /// The height of the tooth. 0.6 of the pitch when left out
    pub depth: Option<Length>,
    /// Half the width of the tooth at the wall. When left out, as much as leaves 0.16 of the pitch
    /// between the turns inside the wall
    pub half_width: Option<Length>,
    /// Half the width of a flat crest. Zero gives a sharp edge
    pub crest: Length,
    /// The way it turns as it climbs
    pub hand: Hand,
    /// Points the tooth at the axis, to cut an internal thread
    pub inward: bool,
}

/// Screw threads
impl Solid {
    /// A threaded rod that stands on the origin
    pub fn threaded_rod(size: ThreadSize, options: &ThreadOptions) -> Result<Self> {
        kernel::threaded_rod(size.into(), &options.into()).swept("threaded rod")
    }

    /// The solid to cut from a part for a threaded hole, standing on the origin
    ///
    /// It reaches 1% of the pitch past both ends, so that a cut through a part of the same height
    /// leaves no skin. With a lead-in the mouth of the hole is as wide as the thread is deep
    pub fn thread_cutter(size: ThreadSize, options: &ThreadOptions) -> Result<Self> {
        kernel::thread_cutter(size.into(), &options.into()).swept("thread cutter")
    }

    /// The ridge of a thread on a round wall of this radius
    ///
    /// The middle of the tooth starts on the x axis at the ground and climbs to `height`. Both ends
    /// are cut off flat, in a plane through the axis
    pub fn thread_ridge(
        radius: Length,
        pitch: Length,
        height: Length,
        options: &RidgeOptions,
    ) -> Result<Self> {
        let mm = Length::in_mm;
        let options = kernel::RidgeOptions {
            depth: options.depth.map(mm),
            half_width: options.half_width.map(mm),
            crest: mm(options.crest),
            hand: options.hand,
            inward: options.inward,
            tolerance: Tolerance::STANDARD,
        };
        kernel::thread_ridge(mm(radius), mm(pitch), mm(height), &options).swept("thread ridge")
    }
}

impl From<ThreadSize> for kernel::ThreadSize {
    fn from(size: ThreadSize) -> Self {
        Self {
            diameter: size.diameter.in_mm(),
            pitch: size.pitch.in_mm(),
            length: size.length.in_mm(),
            clearance: size.clearance.in_mm(),
        }
    }
}

impl From<&ThreadOptions> for kernel::ThreadOptions {
    fn from(options: &ThreadOptions) -> Self {
        Self {
            crest: options.crest,
            root: options.root,
            depth: options.depth.map(Length::in_mm),
            hand: options.hand,
            lead_in: options.lead_in,
            tolerance: Tolerance::STANDARD,
        }
    }
}
