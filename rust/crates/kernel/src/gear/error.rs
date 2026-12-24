//! Why a gear or a gear train cannot exist

use std::fmt;

use crate::error::{ShapeError, ShapeErrorKind};
use crate::works::AtLeast;

/// A gear or gear train that cannot exist
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum GearError {
    /// A gear needs four teeth
    TooFewTeeth,
    /// A train needs two planets
    TooFewPlanets,
    /// A module that is not above 0
    BadModule,
    /// A pressure angle outside 0 to 90 degrees
    BadPressureAngle,
    /// A helix angle outside 0 to 60 degrees, where 0 is allowed only as [`Teeth::Straight`](crate::Teeth::Straight)
    BadHelix,
    /// A profile shift that is not finite
    BadShift,
    /// A root clearance below 0
    BadClearance,
    /// A tip cut below 0 modules
    BadTipCut,
    /// A foot relief below 0 modules, or one for a ring, whose teeth have no feet to hollow
    BadFootRelief,
    /// A thinning that is not finite, a backlash below 0, or a gap below 0.2 mm in a set that
    /// prints in place
    BadBacklash,
    /// A thickness that is not above 0
    BadThickness,
    /// A bore diameter that is not above 0
    BadBore,
    /// A wall that is not above 0
    BadWall,
    /// A torque that is not above 0
    BadTorque,
    /// The flanks of a tooth, or of the space between ring teeth, meet before the outer circle
    PointedTooth,
    /// The space between the teeth closes above the inner circle, or a rack that cuts it would
    /// need a sharper tip
    ClosedRoot,
    /// The undercuts on both sides of a tooth meet, so it would fall off
    CutOffTooth,
    /// A worm that is not above 0 mm long or wide, or too thin for its threads
    BadWorm,
    /// Axes that do not lean to each other by 10 to 170 degrees, or a wheel that would be nearly
    /// flat
    BadShaftAngle,
    /// Bevel teeth that are not above 0 mm long, or longer than half the way to the tip of the cone
    BadFace,
    /// Nothing is left of the involute, because the outer circle lies inside the base circle or the
    /// undercut
    NoFlank,
    /// The bore would cut into the teeth
    BoreTooLarge {
        /// The diameter in mm at which it reaches them
        most: f64,
    },
    /// The ring would end inside its own tooth spaces
    WallTooThin {
        /// The wall in mm that ends where they do
        least: f64,
    },
    /// No pressure angle lets gears with these shifts mesh
    ShiftOutOfRange,
    /// Gears with another module, pressure angle, helix angle or hand do not mesh
    Mismatch,
    /// Two rings, or a ring with too few teeth for the gear inside
    NoMesh,
    /// The tips of two gears side by side run into the feet of each other
    TeethTooTall {
        /// How many modules shorter the teeth of both have to be, for
        /// [`GearSpec::tip_cut`](crate::GearSpec::tip_cut), if any height works
        tip_cut: Option<f64>,
    },
    /// The tips of a gear and of the ring around it run into each other, as the ring has only a few
    /// more teeth
    RingTooSmall {
        /// The least number of teeth of a ring that works, if there is one close by
        teeth: Option<usize>,
    },
    /// The flanks of the ring of a train press on those of the planets, which sit where the sun puts
    /// them
    RingTooTight {
        /// The profile shift of the ring that fits, in modules
        shift: f64,
    },
    /// No foot of the planets makes room for the teeth of the ring. Give all teeth a `tip_cut`, or
    /// let the ring give way
    RingTooTall,
    /// The gap of a set that prints in place does not fit between the tips and the roots
    ShallowRoot {
        /// The [`GearSpec::clearance`](crate::GearSpec::clearance) that they need
        clearance: f64,
    },
    /// A planetary set that prints in place without
    /// [`Teeth::Herringbone`](crate::Teeth::Herringbone), whose gears would fall out
    FallsOut,
    /// Twice the teeth of sun and planet do not divide evenly among the planets
    UnevenPlanets,
    /// The tips of neighboring planets touch
    PlanetsCollide,
    /// The solid of the gear cannot be made
    Shape(ShapeError),
}

impl From<ShapeError> for GearError {
    fn from(e: ShapeError) -> Self {
        Self::Shape(e)
    }
}

impl From<ShapeErrorKind> for GearError {
    fn from(e: ShapeErrorKind) -> Self {
        Self::Shape(e.into())
    }
}

impl fmt::Display for GearError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            Self::TooFewTeeth => "a gear needs four teeth",
            Self::TooFewPlanets => "a train needs two planets",
            Self::BadModule => "the module has to be above 0",
            Self::BadPressureAngle => "the pressure angle has to be between 0 and 90 degrees",
            Self::BadHelix => "the helix angle has to be above 0 and at most 60 degrees",
            Self::BadShift => "the profile shift is not a number",
            Self::BadClearance => "the root clearance has to be 0 or more",
            Self::BadTipCut => "the tip cut has to be 0 or more",
            Self::BadFootRelief => "the foot relief has to be 0 or more, and 0 for a ring",
            Self::BadBacklash => {
                "the backlash has to be 0 or more, and 0.2 mm in a set that prints in place"
            }
            Self::BadThickness => "the thickness has to be above 0",
            Self::BadBore => "the bore has to be above 0",
            Self::BadWall => "the wall has to be above 0",
            Self::BadTorque => "the torque has to be above 0",
            Self::PointedTooth => "the flanks of a tooth meet before its tip",
            Self::ClosedRoot => "the space between the teeth closes above the root",
            Self::CutOffTooth => {
                "the undercuts on both sides of a tooth meet, so it would fall off"
            }
            Self::BadWorm => {
                "a worm has to be above 0 mm long and wide, and thick enough for its threads"
            }
            Self::BadShaftAngle => {
                "the axes have to lean to each other by 10 to 170 degrees, and neither wheel may \
                 be nearly flat"
            }
            Self::BadFace => {
                "bevel teeth have to be above 0 mm long, and at most half the way to the tip of \
                 the cone"
            }
            Self::NoFlank => "nothing is left of the involute",
            Self::BoreTooLarge { most } => {
                return write!(f, "a bore of {} mm cuts into the teeth", AtLeast(*most));
            }
            Self::WallTooThin { least } => {
                return write!(
                    f,
                    "the ring ends inside its own tooth spaces, which are {least} mm deep outside \
                     of the pitch circle",
                    least = AtLeast(*least)
                );
            }
            Self::ShiftOutOfRange => "no pressure angle lets gears with these shifts mesh",
            Self::Mismatch => {
                "gears with another module, pressure angle, helix angle or hand do not mesh"
            }
            Self::NoMesh => "two rings, or a ring with too few teeth for the gear inside",
            Self::TeethTooTall { tip_cut: Some(cut) } => {
                return write!(
                    f,
                    "the tips of the teeth run into the feet of the other gear. Make the teeth of \
                     both {cut} modules shorter",
                    cut = AtLeast(*cut)
                );
            }
            Self::TeethTooTall { tip_cut: None } => {
                "the tips of the teeth run into the feet of the other gear at any height. Give the \
                 gears more teeth or a profile shift"
            }
            Self::RingTooSmall { teeth: Some(least) } => {
                return write!(
                    f,
                    "the tips of the gear run into those of the ring, which needs {least} teeth"
                );
            }
            Self::RingTooSmall { teeth: None } => {
                "the tips of the gear run into those of the ring. Make the teeth of both shorter"
            }
            Self::RingTooTight { shift } => {
                return write!(
                    f,
                    "the teeth of the ring press on the planets, which need a ring shift of \
                     {shift} modules",
                    shift = AtLeast(*shift)
                );
            }
            Self::RingTooTall => {
                "no foot of the planets makes room for the teeth of the ring. Give all teeth a tip \
                 cut, or let the ring give way"
            }
            Self::ShallowRoot { clearance } => {
                return write!(
                    f,
                    "the gap does not fit between the tips and the roots, which need a clearance \
                     of {clearance} modules",
                    clearance = AtLeast(*clearance)
                );
            }
            Self::FallsOut => "only herringbone teeth hold a set together that prints in place",
            Self::UnevenPlanets => {
                "twice the teeth of sun and planet do not divide evenly among the planets"
            }
            Self::PlanetsCollide => "the tips of neighboring planets touch",
            Self::Shape(e) => return e.fmt(f),
        };
        f.write_str(text)
    }
}

impl std::error::Error for GearError {}
