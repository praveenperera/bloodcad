//! Grooves around a part, for a hand that turns it

use std::sync::Arc;

use feruscad_kernel::{self as kernel, Groove, Tolerance};
use feruscad_units::{Angle, Length};

use super::Skin;
use super::fault::Step;
use crate::fault::{Fault, FaultCode, Result};
use crate::solid::Solid;

/// How the grooves of a grip run, as seen from outside with the skin upright
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum GripPattern {
    /// Along the axis, like the edge of a coin
    Straight,
    /// Leaning to the right by 5 to 85 degrees, or to the left for a negative angle
    Diagonal(Angle),
    /// Leaning both ways, with a pyramid between the grooves. 30 degrees is common for knurled metal
    Diamond(Angle),
}

/// How a grip ends
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum GripEnd {
    /// The grooves get shallower and narrower over this length, until nothing is left of them
    RunOut(Length),
    /// The grooves run at full depth to the end of the band, for one that passes the end of the part
    Open,
}

/// The sizes of a grip
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grip {
    /// The way of the grooves
    pub pattern: GripPattern,
    /// From one groove to the next, measured around the part at the place. A whole number of grooves
    /// has to fit, so [`Gripped::pitch`] can differ a little
    pub pitch: Length,
    /// How deep the grooves are, square to the surface
    pub depth: Length,
    /// From end to end of the band along the surface, with the place in its middle
    pub length: Length,
    /// The end that the up direction of the skin points away from
    pub low: GripEnd,
    /// The end that it points to
    pub high: GripEnd,
}

impl Grip {
    /// A diamond pattern that leans by 30 degrees, with grooves of 0.6 mm every 2 mm. They run out
    /// over the last millimeter of the band
    pub fn new(length: Length) -> Self {
        let end = GripEnd::RunOut(Length::mm(1.0));
        Self {
            pattern: GripPattern::Diamond(Angle::degrees(30.0)),
            pitch: Length::mm(2.0),
            depth: Length::mm(0.6),
            length,
            low: end,
            high: end,
        }
    }

    /// The same with other ends
    #[must_use]
    pub fn ending(self, low: GripEnd, high: GripEnd) -> Self {
        Self { low, high, ..self }
    }

    fn options(&self, depth: f64) -> kernel::GripOptions {
        let end = |end: GripEnd| match end {
            GripEnd::RunOut(run) => kernel::GripEnd::RunOut(run.in_mm()),
            GripEnd::Open => kernel::GripEnd::Open,
        };
        kernel::GripOptions {
            pattern: match self.pattern {
                GripPattern::Straight => kernel::GripPattern::Straight,
                GripPattern::Diagonal(a) => kernel::GripPattern::Diagonal(a.in_degrees()),
                GripPattern::Diamond(a) => kernel::GripPattern::Diamond(a.in_degrees()),
            },
            pitch: self.pitch.in_mm(),
            depth,
            length: self.length.in_mm(),
            low: end(self.low),
            high: end(self.high),
        }
    }

    /// Refuses a band that is shorter than its ends
    fn check_ends(&self) -> Result<()> {
        let run = |end: GripEnd| match end {
            GripEnd::RunOut(run) => run,
            GripEnd::Open => Length::mm(0.0),
        };
        let ends = run(self.low) + run(self.high);
        if self.length < ends {
            let reason = "the grooves need a longer band to run out at both ends";
            return Err(Fault::new(FaultCode::BadBand, "grip", reason)
                .at_least(self.length, ends)
                .hint("make the band longer, or let the grooves run out faster"));
        }
        Ok(())
    }
}

/// A part with a grip, and the sizes that made the pattern close around it
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct Gripped {
    /// The part with the grooves in it
    pub solid: Solid,
    /// Grooves around the part, in each direction
    pub grooves: usize,
    /// From one groove to the next at the place
    pub pitch: Length,
    /// The same where the band is narrowest. On a cylinder it is the same everywhere
    pub narrowest_pitch: Length,
    /// The same where the band is widest
    pub widest_pitch: Length,
    /// How far the crests lie below the old surface. All of the band is cut anew, so no scraps of the
    /// old surface stay on them
    pub crest: Length,
    /// How far the grooves lean. A diamond changes it a little, so that whole rows fill the band
    pub lean: Angle,
    /// How far the steepest flank leans out over the layers below it when the part stands upright,
    /// with the up direction of the skin upwards
    pub overhang: Angle,
    pub(super) groove: Groove,
}

/// Grips
impl Solid {
    /// Cuts V-shaped grooves into a band around a cylinder, a cone or any other turned face, outside
    /// or in a hole
    ///
    /// Nothing stands out beyond the old surface, so the part still fits where it fitted before. The
    /// up direction of the skin has to run along the axis
    pub fn gripped(&self, on: &Skin, grip: Grip) -> Result<Gripped> {
        grip.check_ends()?;
        let all_open = grip.low == GripEnd::Open && grip.high == GripEnd::Open;
        let made = Step::Grip { all_open }.at_depth(grip.depth, |mm| {
            self.0.gripped(&on.0, grip.options(mm), Tolerance::STANDARD)
        })?;
        Ok(Gripped {
            groove: made.narrowest(),
            solid: Self(Arc::new(made.solid)),
            grooves: made.grooves,
            pitch: Length::mm(made.pitch),
            narrowest_pitch: Length::mm(made.narrowest_pitch),
            widest_pitch: Length::mm(made.widest_pitch),
            crest: Length::mm(made.crest),
            lean: Angle::degrees(made.degrees),
            overhang: Angle::degrees(made.overhang),
        })
    }
}
