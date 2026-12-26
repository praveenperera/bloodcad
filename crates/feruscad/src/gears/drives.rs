//! Two parts with teeth that run together: racks, bevel gears and worms

use feruscad_kernel::{
    self as kernel, BevelSpec, GearHand, PartMove, RackSpec, WormSizes, WormSpec,
};
use feruscad_units::{Angle, Length};

use super::{
    Gear, ToothLean, Undercut, check_backlash, check_bore, check_contact, check_rim, check_teeth,
    check_undercut, least_rim,
};
use crate::assembly::Assembly;
use crate::fault::{Fault, FaultCode, Result};
use crate::motion::Motion;
use crate::part::Part;
use crate::place::{Axis, Direction, Move};
use crate::solid::Solid;

/// How a part follows the first one, for each turn or degree that this one turns around z
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Follow {
    /// It turns, counterclockwise as seen from the tip of the axis
    Turn {
        /// The axis, which stays where it is
        around: Axis,
        /// Turns for each turn of the first part. Below zero it turns the other way
        ratio: f64,
    },
    /// It slides
    Slide {
        /// The way that it goes
        along: Direction,
        /// How far for each whole turn of the first part
        per_turn: Length,
    },
}

impl From<PartMove> for Follow {
    fn from(by: PartMove) -> Self {
        match by {
            PartMove::Turn { around, ratio } => Self::Turn {
                around: Axis {
                    through: around.through.into(),
                    direction: Direction(around.direction),
                },
                ratio,
            },
            PartMove::Slide { along, ratio } => Self::Slide {
                along: Direction(along),
                per_turn: Length::mm(ratio * 360.0),
            },
        }
    }
}

/// Two parts with teeth that run together
///
/// Both solids lie the way they print, on z = 0
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct GearDrive {
    /// A gear around the z axis, which stays where it is
    pub first: Solid,
    /// What it moves
    pub second: Solid,
    /// Where the second part goes, with a tooth in a space of the first
    pub place: Move,
    /// How the second part follows
    pub follow: Follow,
    /// How many teeth touch on average. From 1.2 on the drive runs evenly
    pub contact: f64,
    made: kernel::GearDrive,
}

impl GearDrive {
    fn of(drive: kernel::GearDrive, step: &str) -> Result<Self> {
        check_contact(step, drive.contact)?;
        Ok(Self {
            place: Move(drive.place.map()),
            follow: drive.follow.into(),
            contact: drive.contact,
            first: Solid::from_kernel(drive.first.clone()),
            second: Solid::from_kernel(drive.second.clone()),
            made: drive,
        })
    }

    /// The drive in motion while the first part turns from one angle to another, with the parts
    /// `first` and `second`
    ///
    /// Add your own parts to see whether they stay clear too. What is proven holds for that range and
    /// no farther, so give all that the drive does in use: a whole turn where nothing stops it, and
    /// for a rack the way that it travels, which [`GearDrive::turn_for`] tells as a turn.
    /// [`GearDrive::check`] is enough for the teeth alone
    pub fn motion(&self, from: Angle, to: Angle) -> Result<Motion<Angle>> {
        self.made
            .motion(from.in_degrees(), to.in_degrees())
            .map(|m| Motion::of_kernel(m, [from, to]))
            .map_err(|e| Fault::of_motion::<Angle>(e, Length::ZERO))
    }

    /// How far the first part turns while the second one slides so far, such as a rack. It fails for
    /// a second part that turns
    pub fn turn_for(&self, travel: Length) -> Result<Angle> {
        self.made
            .turn_for(travel.in_mm())
            .map(Angle::degrees)
            .ok_or_else(|| {
                let reason = "the second part of this drive turns, so it does not travel";
                Fault::new(FaultCode::BadOptions, "drive", reason)
            })
    }

    /// Proves that the teeth keep this gap while they pass each other, for all of them
    ///
    /// It says nothing about parts beside the drive. For these, add them to
    /// [`GearDrive::motion`] with the range that the drive has in use
    pub fn check(&self, gap: Length) -> Result<()> {
        let checked = self.made.check(gap.in_mm());
        checked.map_err(|e| Fault::of_motion::<Angle>(e, gap))
    }

    /// Both parts in place, named after the drive, such as `lift-first` and `lift-second`
    pub fn assembly(&self, name: &str) -> Result<Assembly> {
        in_place(
            name,
            &[
                ("first", &self.first, Move::NONE),
                ("second", &self.second, self.place),
            ],
        )
    }
}

/// Parts in their places, with names that start with that of the group
pub(crate) fn in_place(name: &str, parts: &[(&str, &Solid, Move)]) -> Result<Assembly> {
    parts
        .iter()
        .try_fold(Assembly::group(name)?, |all, (own, solid, place)| {
            let part = Part::new(&format!("{name}-{own}"), solid)?;
            all.with(Assembly::of(&part)?.with_place(*place)?)
        })
}

impl Gear {
    /// This gear with a straight rack that it moves along y
    ///
    /// The rack starts at y = 0 and ends in the middle of a space, so that racks go on end to end.
    /// `rim` is the material behind the spaces between its teeth
    pub fn rack(&self, teeth: usize, rim: Length) -> Result<GearDrive> {
        let step = "rack";
        check_rim(step, rim, || {
            format!("make the rim {} or more", least_rim())
        })?;
        let o = &self.options;
        let spec = RackSpec {
            plane: o.measured,
            pressure_angle: o.pressure_angle.in_degrees(),
            // a rack stands against the gear, so its teeth lean the same way in space
            lean: o.lean.teeth(),
            clearance: o.root_clearance,
            flank_thinning: o.backlash.in_mm() / 2.0,
            body: Some(rim.in_mm()),
            ..RackSpec::new(teeth, o.module.in_mm())
        };
        let gear = kernel::Gear {
            solid: self.solid.kernel().clone(),
            geometry: self.geometry,
        };
        let drive = kernel::gear_rack(spec, self.thickness.in_mm())
            .and_then(|rack| kernel::mesh_rack(&gear, &rack))
            .map_err(|e| Fault::of_gear(step, e))?;
        GearDrive::of(drive, step)
    }
}

/// The size of two bevel gears, whose axes meet
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BevelOptions {
    /// The teeth of the first gear, which turns the second
    pub teeth: usize,
    /// The teeth of the second
    pub mate_teeth: usize,
    /// The size of a tooth at the wide end
    pub module: Length,
    /// How long the teeth are, along the cone. A third of the way to its tip or less is usual
    pub tooth_length: Length,
    /// The gap on either side of a tooth at the wide end
    pub backlash: Length,
    /// Between the axes, from 10 to 170 degrees
    pub shaft_angle: Angle,
    /// How steep the flanks are
    pub pressure_angle: Angle,
    /// Makes the teeth of the first gear longer and thicker by so many modules, and those of the
    /// second shorter and thinner. It helps a small first gear
    pub shift: f64,
    /// How much deeper than the tips of the other gear the spaces are, in modules
    pub root_clearance: f64,
    /// The body below the teeth, or two modules. A gear that is narrower than 45 degrees has none,
    /// as it stands on its teeth
    pub base: Option<Length>,
    /// The hole in the first gear
    pub bore: Option<Length>,
    /// The hole in the second gear
    pub mate_bore: Option<Length>,
}

/// Two bevel gears that run together
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct BevelGears {
    /// The gears
    pub drive: GearDrive,
    /// How wide the pitch cone of each gear is, from its axis
    pub cones: [Angle; 2],
    /// How high above the bed the axes meet, for each gear the way it prints
    pub apex: [Length; 2],
}

impl BevelOptions {
    /// Axes at a right angle and teeth at 20 degrees, without holes
    pub fn new(
        teeth: usize,
        mate_teeth: usize,
        module: Length,
        tooth_length: Length,
        backlash: Length,
    ) -> Self {
        Self {
            teeth,
            mate_teeth,
            module,
            tooth_length,
            backlash,
            shaft_angle: Angle::degrees(90.0),
            pressure_angle: Angle::degrees(20.0),
            shift: 0.0,
            root_clearance: 0.25,
            base: None,
            bore: None,
            mate_bore: None,
        }
    }

    /// Makes both gears. The corners of each shape the feet of the other, so few teeth get thin feet,
    /// which `shift` helps
    pub fn make(&self) -> Result<BevelGears> {
        let step = "bevel gears";
        check_teeth(step, self.teeth)?;
        check_teeth(step, self.mate_teeth)?;
        check_backlash(step, self.backlash)?;
        let mm = |x: Option<Length>| x.map(Length::in_mm);
        let spec = BevelSpec {
            shaft_angle: self.shaft_angle.in_degrees(),
            pressure_angle: self.pressure_angle.in_degrees(),
            shift: self.shift,
            clearance: self.root_clearance,
            flank_thinning: self.backlash.in_mm() / 2.0,
            base: mm(self.base),
            bore: mm(self.bore),
            mate_bore: mm(self.mate_bore),
            ..BevelSpec::new(
                self.teeth,
                self.mate_teeth,
                self.module.in_mm(),
                self.tooth_length.in_mm(),
            )
        };
        let made = kernel::bevel_gears(spec).map_err(|e| Fault::of_gear(step, e))?;
        for (bore, widest) in [self.bore, self.mate_bore]
            .into_iter()
            .zip(made.widest_bores)
        {
            check_bore(step, bore, Length::mm(widest))?;
        }
        Ok(BevelGears {
            drive: GearDrive::of(made.drive, step)?,
            cones: made.cone_angles.map(Angle::degrees),
            apex: made.apex.map(Length::mm),
        })
    }
}

/// The size of a worm and the wheel that it turns
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WormOptions {
    /// The teeth of the wheel
    pub wheel_teeth: usize,
    /// The threads of the worm. The wheel moves on by so many teeth for each turn
    pub starts: usize,
    /// The size of a tooth
    pub module: Length,
    /// The gap on either side of a tooth, along the worm
    pub backlash: Length,
    /// The middle of the threads of the worm. A thicker worm turns the wheel with less force
    pub worm_diameter: Length,
    /// The length of the worm
    pub worm_length: Length,
    /// The thickness of the wheel
    pub wheel_thickness: Length,
    /// Where the module and the pressure angle are measured. Tables of worms give both across the
    /// axis of the wheel, which is `ToothPlane::Transverse`
    pub measured: kernel::ToothPlane,
    /// How steep the flanks are
    pub pressure_angle: Angle,
    /// The way in which the threads and the teeth wind
    pub hand: GearHand,
    /// How much deeper than the tips of the other part the spaces are, in modules
    pub root_clearance: f64,
    /// The hole in the worm
    pub worm_bore: Option<Length>,
    /// The hole in the wheel
    pub wheel_bore: Option<Length>,
    /// Whether the feet of the wheel may lose a part of their flanks
    pub undercut: Undercut,
    /// Whether the teeth of the wheel grow toward its faces and wrap around the worm in a round
    /// throat. More of each tooth is in reach, but the teeth still touch in points. Such a wheel only
    /// goes in from the side of the worm
    pub throated: bool,
}

/// A worm with its wheel, for light loads, as the teeth touch in points
///
/// The wheel is the first part of the drive. The threads of the worm hang over, so it needs supports,
/// unless it prints as [`halves`](Self::halves)
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct WormGears {
    /// The wheel and the worm
    pub drive: GearDrive,
    /// The turns of the worm for one turn of the wheel
    pub reduction: f64,
    /// How steep the threads are. Below about 5 degrees the wheel can hardly turn the worm
    pub lead_angle: Angle,
    made: kernel::WormDrive,
}

impl WormOptions {
    /// One right-handed thread at 20 degrees, with a wheel of `wheel_thickness`
    ///
    /// The worm is `size` thick in the middle of its threads, and then so long
    pub fn new(
        wheel_teeth: usize,
        module: Length,
        backlash: Length,
        size: [Length; 2],
        wheel_thickness: Length,
    ) -> Self {
        let [worm_diameter, worm_length] = size;
        Self {
            wheel_teeth,
            starts: 1,
            module,
            backlash,
            worm_diameter,
            worm_length,
            wheel_thickness,
            measured: kernel::ToothPlane::Normal,
            pressure_angle: Angle::degrees(20.0),
            hand: GearHand::Right,
            root_clearance: 0.25,
            worm_bore: None,
            wheel_bore: None,
            undercut: Undercut::Refused,
            throated: false,
        }
    }

    /// Makes the worm and its wheel
    pub fn make(&self) -> Result<WormGears> {
        let step = "worm drive";
        check_teeth(step, self.wheel_teeth)?;
        check_backlash(step, self.backlash)?;
        let sizes = WormSizes {
            worm_diameter: self.worm_diameter.in_mm(),
            worm_length: self.worm_length.in_mm(),
            wheel_thickness: self.wheel_thickness.in_mm(),
        };
        let spec = WormSpec {
            starts: self.starts,
            plane: self.measured,
            pressure_angle: self.pressure_angle.in_degrees(),
            hand: self.hand,
            clearance: self.root_clearance,
            flank_thinning: self.backlash.in_mm() / 2.0,
            worm_bore: self.worm_bore.map(Length::in_mm),
            wheel_bore: self.wheel_bore.map(Length::in_mm),
            throated: self.throated,
            ..WormSpec::new(self.wheel_teeth, self.module.in_mm(), sizes)
        };
        let root = self.worm_diameter - self.module * (2.0 * (1.0 + self.root_clearance));
        check_bore(step, self.worm_bore, root)?;
        let made = kernel::worm_drive(spec).map_err(|e| Fault::of_gear(step, e))?;
        check_bore(
            step,
            self.wheel_bore,
            Length::mm(2.0 * made.wheel.root_radius()),
        )?;
        if self.undercut == Undercut::Refused {
            check_undercut(step, &made.wheel)?;
        }
        Ok(WormGears {
            drive: GearDrive::of(made.drive.clone(), step)?,
            reduction: made.reduction(),
            lead_angle: Angle::degrees(made.lead_angle),
            made,
        })
    }
}

impl WormGears {
    /// The worm in two halves that lie on their cut and print without supports, to glue or clamp on
    /// a shaft. The hole gets a roof that prints
    pub fn halves(&self) -> Result<[Solid; 2]> {
        let halves = self.made.worm_halves();
        halves
            .map(|h| h.map(Solid::from_kernel))
            .map_err(|e| Fault::of_gear("halves of a worm", e))
    }
}

impl ToothLean {
    /// The way in which the teeth lean, if they do
    pub fn hand(self) -> Option<GearHand> {
        match self {
            Self::Straight => None,
            Self::Helical { hand, .. } | Self::Herringbone { hand, .. } => Some(hand),
        }
    }
}
