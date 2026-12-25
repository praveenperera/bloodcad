//! A drive that turns a wheel by even steps, also known as a Geneva drive

use feruscad_kernel::{self as kernel, GenevaSpec};
use feruscad_units::{Angle, Length};

use super::in_place;
use crate::assembly::Assembly;
use crate::fault::{Fault, Result};
use crate::motion::Motion;
use crate::place::Move;
use crate::solid::Solid;

/// The size of a drive whose crank turns a wheel by one step in each turn, and holds it still in
/// between
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StepDriveOptions {
    /// How many turns of the crank move the wheel around once, 3 to 24
    pub steps: usize,
    /// Between the axes of crank and wheel
    pub distance: Length,
    /// How thick the pin is
    pub pin: Length,
    /// The gap on each side of the pin in its slot
    pub pin_gap: Length,
    /// The gap everywhere else: around the disk that holds the wheel, at the end of a slot, and
    /// between wheel and arm. The wheel has more play with a larger one
    pub gap: Length,
    /// The thickness of the wheel
    pub thickness: Length,
    /// The least material between a slot and the hollow beside it
    pub wall: Length,
    /// The thickness of the arm that joins the pin to the disk
    pub arm_thickness: Length,
    /// Makes the arm a bar with round ends. By default it is as wide as the disk, which would hang
    /// over a narrower one and need supports
    pub arm_width: Option<Length>,
    /// The hole for the axle of the crank
    pub crank_bore: Option<Length>,
    /// The hole for the axle of the wheel
    pub wheel_bore: Option<Length>,
}

/// The two parts of a step drive, the way they print
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct StepDrive {
    /// Turns around z. The arm lies on the bed, and the pin points up at -x, away from the wheel
    pub crank: Solid,
    /// Turns around z
    pub wheel: Solid,
    /// Where the wheel goes, above the arm and beside the disk
    pub place: Move,
    made: kernel::GenevaDrive,
}

impl StepDriveOptions {
    /// A wheel of 6 mm on an arm of 4 mm, with walls of 2.4 mm and `gap` everywhere
    pub fn new(steps: usize, distance: Length, pin: Length, gap: Length) -> Self {
        Self {
            steps,
            distance,
            pin,
            pin_gap: gap,
            gap,
            thickness: Length::mm(6.0),
            wall: Length::mm(2.4),
            arm_thickness: Length::mm(4.0),
            arm_width: None,
            crank_bore: None,
            wheel_bore: None,
        }
    }

    /// Makes the crank and the wheel
    pub fn make(&self) -> Result<StepDrive> {
        let mm = |x: Option<Length>| x.map(Length::in_mm);
        let made = kernel::geneva_drive(GenevaSpec {
            thickness: self.thickness.in_mm(),
            clearance: self.pin_gap.in_mm(),
            gap: self.gap.in_mm(),
            wall: self.wall.in_mm(),
            arm_thickness: self.arm_thickness.in_mm(),
            arm_width: mm(self.arm_width),
            crank_bore: mm(self.crank_bore),
            wheel_bore: mm(self.wheel_bore),
            ..GenevaSpec::new(self.steps, self.distance.in_mm(), self.pin.in_mm())
        })
        .map_err(|e| Fault::of_joint("step drive", e))?;
        Ok(StepDrive {
            crank: Solid::from_kernel(made.crank.clone()),
            wheel: Solid::from_kernel(made.wheel.clone()),
            place: Move(made.place.map()),
            made,
        })
    }
}

impl StepDrive {
    /// How far the wheel has turned once the crank has turned so far, both from the way they are
    /// made. It turns against the crank, so this is below zero for a crank that goes forward
    pub fn wheel_turn(&self, crank: Angle) -> Angle {
        Angle::degrees(self.made.wheel_turn(crank.in_degrees()))
    }

    /// The drive in motion while the crank turns from one angle to another, with the parts `crank` and
    /// `wheel`
    ///
    /// Add your own parts to see whether they stay clear too. What is proven holds for that range and
    /// no farther. The wheel is back where it began after as many turns of the crank as it has steps, so
    /// something that moves along with the wheel takes all of these. [`StepDrive::check`] is enough for
    /// the drive alone
    pub fn motion(&self, from: Angle, to: Angle) -> Result<Motion<Angle>> {
        self.made
            .motion(from.in_degrees(), to.in_degrees())
            .map(|m| Motion::of_kernel(m, [from, to]))
            .map_err(|e| Fault::of_motion::<Angle>(e, Length::ZERO))
    }

    /// Proves that crank and wheel keep this gap at every step
    ///
    /// It says nothing about parts beside the drive. For these, add them to
    /// [`StepDrive::motion`] with the range that the drive has in use
    pub fn check(&self, gap: Length) -> Result<()> {
        let checked = self.made.check(gap.in_mm());
        checked.map_err(|e| Fault::of_motion::<Angle>(e, gap))
    }

    /// Both parts in place, named after the drive, such as `counter-crank` and `counter-wheel`
    pub fn assembly(&self, name: &str) -> Result<Assembly> {
        in_place(
            name,
            &[
                ("crank", &self.crank, Move::NONE),
                ("wheel", &self.wheel, self.place),
            ],
        )
    }
}
