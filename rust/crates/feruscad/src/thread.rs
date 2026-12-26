//! Screw threads

use feruscad_kernel::{self as kernel, Hand, Tolerance};
use feruscad_units::{Angle, Length};

use crate::fault::{Fault, FaultCode, Result};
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

/// The clearance of a [`ThreadSize`] that leaves this gap between the flanks, measured square to them
///
/// `half_angle` is the angle of a flank to a plane across the axis: 30 degrees for an ISO thread, 15 for
/// a trapezoidal one and 14.5 for ACME. Steeper flanks need less of it, as the clearance is the gap
/// over the sine of the angle. [`ThreadSize::with_flank_gap`] finds the angle by itself
///
/// ```
/// use feruscad::{degrees, mm, thread_flank_clearance};
///
/// let clearance = thread_flank_clearance(mm(0.15), degrees(30.0))?;
/// assert!((clearance - mm(0.3)).abs() < mm(1e-12));
/// # Ok::<(), feruscad::Fault>(())
/// ```
pub fn thread_flank_clearance(gap: Length, half_angle: Angle) -> Result<Length> {
    let step = "flank clearance of a thread";
    if !(gap >= Length::ZERO && gap.is_finite()) {
        let reason = "the gap between the flanks is 0 mm or more";
        return Err(Fault::new(FaultCode::OutOfRange, step, reason).measured(gap, Length::ZERO));
    }
    let (least, most) = (Angle::degrees(1.0), Angle::degrees(89.0));
    if !(half_angle >= least && half_angle <= most) {
        let reason = "the flank of a thread leans by 1 to 89 degrees";
        let limit = if half_angle > most { most } else { least };
        return Err(Fault::new(FaultCode::BadAngle, step, reason).measured(half_angle, limit));
    }
    Ok(gap / half_angle.sin())
}

impl ThreadSize {
    /// A thread whose flanks keep this gap, measured square to them. Give the same size and options to
    /// [`Solid::threaded_rod`] and to [`Solid::thread_cutter`], and both fit
    ///
    /// ```
    /// use feruscad::{ThreadOptions, ThreadSize, mm};
    ///
    /// let m12 = ThreadSize { diameter: mm(12.0), pitch: mm(1.75), length: mm(10.0), clearance: mm(0.0) };
    /// let loose = m12.with_flank_gap(mm(0.1), &ThreadOptions::default())?;
    /// assert!((loose.clearance - mm(0.2)).abs() < mm(1e-9));
    /// # Ok::<(), feruscad::Fault>(())
    /// ```
    pub fn with_flank_gap(self, gap: Length, options: &ThreadOptions) -> Result<Self> {
        let clearance = thread_flank_clearance(gap, options.half_angle(self.pitch)?)?;
        Ok(Self { clearance, ..self })
    }
}

impl ThreadOptions {
    /// The angle of a flank to a plane across the axis, which is 30 degrees unless there is a `depth`
    pub fn half_angle(&self, pitch: Length) -> Result<Angle> {
        let refused = |reason: &str| {
            let step = "flank of a thread";
            Err(Fault::new(FaultCode::BadSize, step, reason))
        };
        let is_size = |own: Length| own > Length::ZERO && own.is_finite();
        if !is_size(pitch) {
            return refused("the pitch is above 0 mm");
        }
        // a flat that is no number is in no range either
        let is_flat = |own: f64| (0.0..1.0).contains(&own);
        if !(is_flat(self.crest) && is_flat(self.root) && self.crest + self.root < 1.0) {
            return refused("the flats at the crest and the root leave something of the pitch");
        }
        let Some(depth) = self.depth else {
            // the depth follows the flats, so that the flanks stay those of ISO
            return Ok(Angle::degrees(30.0));
        };
        if !is_size(depth) {
            return refused("the depth is above 0 mm");
        }
        let run = pitch * ((1.0 - self.crest - self.root) / 2.0);
        Ok(Angle::atan2(run, depth))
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
