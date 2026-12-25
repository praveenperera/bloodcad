//! Gears whose flanks are involutes, and what runs with them

mod drives;
mod fault;
mod planets;
mod step_drive;

use feruscad_kernel::{
    self as kernel, AtLeast, AtMost, ExternalGearOptions, GearGeometry, GearHand, GearKind,
    GearSpec, InternalGearOptions, Teeth, Tolerance, ToothPlane,
};
use feruscad_units::{Angle, Length, Quantity};

use crate::fault::{Fault, FaultCode, Result};
use crate::place::Move;
use crate::solid::Solid;

pub(crate) use drives::in_place;
pub use drives::{BevelGears, BevelOptions, Follow, GearDrive, WormGears, WormOptions};
pub use planets::{
    PlanetaryGears, PlanetaryOptions, PlanetarySet, PlanetarySetOptions, ToothStress, TrainStress,
};
pub use step_drive::{StepDrive, StepDriveOptions};

/// The thinnest rim between teeth and a hole or an outside, which is two lines of a 0.4 mm nozzle
const LEAST_RIM_MM: f64 = 0.8;

fn least_rim() -> Length {
    Length::mm(LEAST_RIM_MM)
}

/// How the teeth of a gear run along its axis
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum ToothLean {
    /// A spur gear
    #[default]
    Straight,
    /// Teeth that wind around the axis. They run more quietly, but push the gears sideways
    Helical {
        /// Against the axis, above 0 and up to 60 degrees
        by: Angle,
        /// The way they lean
        hand: GearHand,
    },
    /// Teeth that turn back at half the thickness, so nothing pushes sideways
    Herringbone {
        /// Against the axis, above 0 and up to 60 degrees
        by: Angle,
        /// The way that the lower half leans
        hand: GearHand,
    },
}

impl ToothLean {
    /// The same lean the other way, as gears side by side need it
    #[must_use]
    pub fn mirrored(self) -> Self {
        match self {
            Self::Straight => Self::Straight,
            Self::Helical { by, hand } => Self::Helical {
                by,
                hand: hand.other(),
            },
            Self::Herringbone { by, hand } => Self::Herringbone {
                by,
                hand: hand.other(),
            },
        }
    }

    fn teeth(self) -> Teeth {
        match self {
            Self::Straight => Teeth::Straight,
            Self::Helical { by, hand } => Teeth::Helical {
                degrees: by.in_degrees(),
                hand,
            },
            Self::Herringbone { by, hand } => Teeth::Herringbone {
                degrees: by.in_degrees(),
                hand,
            },
        }
    }
}

/// What happens to a gear with so few teeth that the tool for its spaces cuts into the flanks
///
/// Its teeth are thinner at the foot, and touch those of the other gear for a shorter time
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Undercut {
    /// The gear is refused, with the shift and the number of teeth that would not lose anything
    #[default]
    Refused,
    /// The gear is made as it is
    Allowed,
}

/// The size of the teeth of a gear. Two gears mesh when module, pressure angle and lean are alike
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GearOptions {
    /// How many teeth, 4 or more
    pub teeth: usize,
    /// The size of a tooth. A gear without a lean is as many modules wide as it has teeth, up to
    /// the middle of the teeth, and one module more to each tip
    pub module: Length,
    /// The gap on either side of a tooth between two gears that both ask for it. Half of it is
    /// taken off this gear, along the pitch circle
    pub backlash: Length,
    /// How steep the flanks are, usually 20 degrees
    pub pressure_angle: Angle,
    /// Where the module and the pressure angle of leaning teeth are measured
    pub measured: ToothPlane,
    /// How the teeth run along the axis
    pub lean: ToothLean,
    /// Moves the teeth out by this many modules. It keeps a gear with few teeth from an undercut,
    /// and changes the distance between two gears
    pub shift: f64,
    /// How much deeper than the tips of the other gear the spaces are, in modules
    pub root_clearance: f64,
    /// How much shorter than one module the teeth are at the tip, in modules
    pub tip_cut: f64,
    /// Whether the feet of the teeth may lose a part of their flanks
    pub undercut: Undercut,
}

impl GearOptions {
    /// Straight teeth at 20 degrees without a shift, with spaces that are 0.25 modules deeper than
    /// the tips of the other gear
    pub fn new(teeth: usize, module: Length, backlash: Length) -> Self {
        Self {
            teeth,
            module,
            backlash,
            pressure_angle: Angle::degrees(20.0),
            measured: ToothPlane::Normal,
            lean: ToothLean::Straight,
            shift: 0.0,
            root_clearance: 0.25,
            tip_cut: 0.0,
            undercut: Undercut::Refused,
        }
    }

    fn spec(&self) -> GearSpec {
        GearSpec {
            teeth: self.teeth,
            module: self.module.in_mm(),
            plane: self.measured,
            pressure_angle: self.pressure_angle.in_degrees(),
            shift: self.shift,
            clearance: self.root_clearance,
            flank_thinning: self.backlash.in_mm() / 2.0,
            tip_cut: self.tip_cut,
            foot_relief: 0.0,
            lean: self.lean.teeth(),
        }
    }

    /// The circles of the gear, if nothing is wrong with its teeth
    fn geometry(&self, kind: GearKind, step: &str) -> Result<GearGeometry> {
        check_teeth(step, self.teeth)?;
        // the kernel also takes a gear off that has more material, which is no gap
        check_backlash(step, self.backlash)?;
        let geometry = GearGeometry::new(self.spec(), kind).map_err(|e| Fault::of_gear(step, e))?;
        if self.undercut == Undercut::Refused {
            check_undercut(step, &geometry)?;
        }
        Ok(geometry)
    }
}

/// Refuses a number of teeth that no gear can have
fn check_teeth(step: &str, teeth: usize) -> Result<()> {
    if teeth >= 4 {
        return Ok(());
    }
    let fault = Fault::new(FaultCode::BadTeeth, step, "a gear needs at least 4 teeth");
    Err(fault.measured(Quantity::number(teeth as f64), Quantity::number(4.0)))
}

fn check_backlash(step: &str, backlash: Length) -> Result<()> {
    if backlash >= Length::ZERO {
        return Ok(());
    }
    let fault = Fault::new(
        FaultCode::OutOfRange,
        step,
        "the backlash has to be 0 or more",
    );
    Err(fault.measured(backlash, Length::ZERO))
}

/// The most teeth that the search for a gear without an undercut tries. A flatter pressure angle
/// needs more
const MOST_TEETH: usize = 400;

/// Refuses a gear whose feet lose a part of the flanks, and tells what would not
fn check_undercut(step: &str, geometry: &GearGeometry) -> Result<()> {
    // up to a rounding
    let missing = geometry.undercut();
    if missing <= 1e-9 {
        return Ok(());
    }
    let spec = geometry.spec();
    let needed = AtLeast(spec.shift + missing);
    let fault = Fault::new(
        FaultCode::Undercut,
        step,
        format!(
            "{} teeth are so few that their feet lose a part of the flanks",
            spec.teeth
        ),
    )
    .at_least(Quantity::number(spec.shift), Quantity::number(needed.0))
    .hint(format!("give the gear a shift of {needed} modules"));
    let enough = (spec.teeth..MOST_TEETH).find(|&teeth| {
        GearGeometry::new(GearSpec { teeth, ..spec }, geometry.kind())
            .is_ok_and(|g| g.undercut() <= 1e-9)
    });
    let fault = match enough {
        Some(teeth) => fault.hint(format!("or use {teeth} teeth")),
        None => fault,
    };
    Err(fault.hint("or allow it with `Undercut::Allowed`, if the gear only has to turn by hand"))
}

/// Refuses a rim that a nozzle cannot print or that breaks at once
fn check_rim(step: &str, rim: Length, hint: impl FnOnce() -> String) -> Result<()> {
    // a size that fits exactly may miss by a rounding
    let is_enough = rim >= least_rim() - Length::mm(1e-9);
    if is_enough {
        return Ok(());
    }
    let reason = "the rim between the teeth and the other side is too thin";
    let fault = Fault::new(FaultCode::ThinRim, step, reason);
    Err(fault.measured(rim, least_rim()).hint(hint()))
}

/// Refuses a hole through a gear whose teeth start at this diameter, unless a rim is left
fn check_bore(step: &str, bore: Option<Length>, teeth_at: Length) -> Result<()> {
    let Some(bore) = bore else {
        return Ok(());
    };
    check_rim(step, (teeth_at - bore) / 2.0, || {
        let most = teeth_at - least_rim() * 2.0;
        if most > Length::ZERO {
            let most = Length::mm(AtMost(most.in_mm()).number());
            format!("the widest hole that leaves enough is {most} wide")
        } else {
            "this gear is too small for a hole".into()
        }
    })
}

/// A gear, or a ring with teeth inside
///
/// It stands on z = 0 around the z axis, with a tooth on x. A ring has a space there
#[derive(Clone, Debug)]
pub struct Gear {
    solid: Solid,
    geometry: GearGeometry,
    options: GearOptions,
    thickness: Length,
}

impl Gear {
    /// A gear with teeth that point out, and a hole through its middle if it has a bore
    pub fn external(
        options: &GearOptions,
        thickness: Length,
        bore: Option<Length>,
    ) -> Result<Self> {
        let geometry = options.geometry(GearKind::External, "gear")?;
        check_bore("gear", bore, Length::mm(2.0 * geometry.root_radius()))?;
        let how = ExternalGearOptions {
            bore: bore.map(Length::in_mm),
            tolerance: Tolerance::STANDARD,
        };
        let made = kernel::external_gear(options.spec(), thickness.in_mm(), how);
        Self::of(made, options, thickness)
    }

    /// A ring with teeth that point in. `rim` is the material behind the spaces between them
    ///
    /// Use [`ring_around`](Self::ring_around) for one that runs with a gear, as it often needs
    /// shorter teeth
    pub fn ring(options: &GearOptions, thickness: Length, rim: Length) -> Result<Self> {
        let geometry = options.geometry(GearKind::Internal, "ring gear")?;
        check_rim("ring gear", rim, || {
            format!("make the rim {} or more", least_rim())
        })?;
        let how = InternalGearOptions {
            wall: Some(geometry.root_radius() - geometry.pitch_radius() + rim.in_mm()),
            tolerance: Tolerance::STANDARD,
        };
        let made = kernel::internal_gear(options.spec(), thickness.in_mm(), how);
        Self::of(made, options, thickness)
    }

    fn of(
        made: std::result::Result<kernel::Gear, kernel::GearError>,
        options: &GearOptions,
        thickness: Length,
    ) -> Result<Self> {
        let made = made.map_err(|e| Fault::of_gear("gear", e))?;
        Ok(Self {
            solid: Solid::from_kernel(made.solid),
            geometry: made.geometry,
            options: *options,
            thickness,
        })
    }

    /// Another gear for this one, with teeth of the same size that lean the other way
    ///
    /// It has no shift. For one with a shift, change the options and make it with
    /// [`external`](Self::external)
    pub fn mate(&self, teeth: usize, bore: Option<Length>) -> Result<Self> {
        let options = GearOptions {
            teeth,
            lean: self.options.lean.mirrored(),
            shift: 0.0,
            ..self.options
        };
        Self::external(&options, self.thickness, bore)
    }

    /// A ring that runs around this gear, with teeth that are as long as the feet of this gear allow
    pub fn ring_around(&self, teeth: usize, rim: Length) -> Result<Self> {
        let full = GearOptions {
            teeth,
            ..self.options
        };
        let geometry = full.geometry(GearKind::Internal, "ring gear")?;
        let mesh = kernel::mesh_gears(&self.geometry, &geometry, self.thickness.in_mm())
            .map_err(|e| Fault::of_pair("ring gear", e, &full))?;
        let options = GearOptions {
            tip_cut: full.tip_cut + mesh.tip_cut,
            ..full
        };
        Self::ring(&options, self.thickness, rim)
    }

    /// The gear as a solid
    pub fn solid(&self) -> &Solid {
        &self.solid
    }

    /// The size of its teeth
    pub fn options(&self) -> GearOptions {
        self.options
    }

    /// The circle that rolls on that of the other gear, if neither has a shift
    pub fn pitch_diameter(&self) -> Length {
        Length::mm(2.0 * self.geometry.pitch_radius())
    }

    /// Across the tips of the teeth, which is the outside of a gear and the opening of a ring
    pub fn tip_diameter(&self) -> Length {
        Length::mm(2.0 * self.geometry.tip_radius())
    }

    /// Across the bottom of the spaces between the teeth
    pub fn root_diameter(&self) -> Length {
        Length::mm(2.0 * self.geometry.root_radius())
    }

    /// Puts another gear beside this one, or a ring around it, and proves that both turn together
    /// without touching anywhere but on their flanks
    ///
    /// Refuses gears that do not belong together, whose tips run into each other, or that lose
    /// touch between two teeth
    pub fn mesh(&self, other: &Self) -> Result<GearMesh> {
        let step = "pair of gears";
        let turns_back = matches!(self.options.lean, ToothLean::Herringbone { .. });
        if turns_back && self.thickness != other.thickness {
            let reason = "teeth that turn back at half the thickness need gears that are as thick";
            let fault = Fault::new(FaultCode::BadPair, step, reason);
            return Err(fault.measured(other.thickness, self.thickness));
        }
        let thickness = self.thickness.min(other.thickness);
        let m = kernel::mesh_gears(&self.geometry, &other.geometry, thickness.in_mm())
            .map_err(|e| Fault::of_pair(step, e, &other.options))?;
        if m.tip_cut > 0.0 {
            let cut = other.options.tip_cut;
            let fault = Fault::new(
                FaultCode::TeethCollide,
                step,
                "the tips of the ring run into the feet of the gear inside",
            );
            return Err(fault
                .at_least(Quantity::number(cut), Quantity::number(cut + m.tip_cut))
                .hint("make the ring with `ring_around`, or give it this `tip_cut`"));
        }
        check_contact(step, m.contact)?;
        Ok(GearMesh {
            place: Move(m.place.map()),
            center_distance: Length::mm(m.center_distance),
            contact: m.contact,
            gap: Length::mm(m.gap.max(0.0)),
            ratio: m.follow.ratio(),
        })
    }
}

/// Refuses teeth that let go of each other before the next ones touch
fn check_contact(step: &str, contact: f64) -> Result<()> {
    if contact >= 1.0 {
        return Ok(());
    }
    let fault = Fault::new(
        FaultCode::LosesTouch,
        step,
        "the teeth let go of each other before the next ones touch, so the gears stop and knock",
    );
    Err(fault
        .measured(Quantity::number(contact), Quantity::number(1.0))
        .hint("use more teeth, a smaller pressure angle, or teeth that lean"))
}

/// How two gears run together
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct GearMesh {
    /// Where the second gear goes while the first stays, with a tooth in a space
    pub place: Move,
    /// Between both axes
    pub center_distance: Length,
    /// How many teeth touch on average. From 1.2 on the gears run evenly
    pub contact: f64,
    /// How close the gears come to each other over a whole turn, square to the teeth. It is the play
    /// between the flanks, unless a tip passes the foot of the other gear closer than that. The
    /// facets of round teeth take up to 0.02 mm of it
    pub gap: Length,
    /// How far the second gear turns for one turn of the first. Below zero it turns the other way
    pub ratio: f64,
}
