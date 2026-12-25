//! Which way up a part prints best

use bloodcad_kernel::{self as kernel, DirectionRules, InspectErrorKind, PrintRoom, REACH};
use bloodcad_units::{Angle, Area, Length, Volume};

use crate::bounds::Bounds3;
use crate::checks::OVERHANG_DEGREES;
use crate::fault::{Fault, FaultCode, InStep, Result};
use crate::part::LEAST_CONTACT;
use crate::place::{Direction, Move};
use crate::printer::Printer;
use crate::solid::Solid;

pub use bloodcad_kernel::{DirectionGain, PrintGoal};

const STEP: &str = "print directions";

/// What the choice of a way up goes by, next to the printer
///
/// The defaults are those of the checks of a design: faces within 40 degrees of level hang over, and
/// a part needs 10 mm² on the bed
#[derive(Clone, Debug, PartialEq)]
pub struct DirectionOptions {
    /// Directions in which the part is pulled or bent apart, as it lies now
    ///
    /// A print breaks most easily between its layers. Name the stress inside the part: a shelf bends
    /// its bracket along both legs, and a hook that is pulled down bends along its back
    pub loads: Vec<Direction>,
    /// What matters most, then what matters next. The goals left out follow in the order of
    /// [`PrintGoal::ALL`]
    pub goals: Vec<PrintGoal>,
    /// Faces that look down and lie less than this from level need support
    pub overhang: Angle,
    /// The least area on the bed that holds the part
    pub least_contact: Area,
    /// A part that falls over when it leans by less than this does not stand
    pub least_lean: Angle,
    /// Free space around the part on the bed
    pub margin: Length,
}

impl Default for DirectionOptions {
    fn default() -> Self {
        Self {
            loads: Vec::new(),
            goals: Vec::new(),
            overhang: Angle::degrees(OVERHANG_DEGREES),
            least_contact: Area::mm2(LEAST_CONTACT),
            least_lean: Angle::degrees(5.0),
            margin: Length::ZERO,
        }
    }
}

impl DirectionOptions {
    fn rules(&self, printer: &Printer) -> Result<DirectionRules> {
        let within = |name: &str, x: f64, most: f64, shown: String| {
            if (0.0..=most).contains(&x) {
                return Ok(x);
            }
            let reason = format!("{name} cannot be {shown}");
            Err(Fault::new(FaultCode::OutOfRange, STEP, reason))
        };
        let Self {
            loads,
            goals,
            overhang,
            least_contact,
            least_lean,
            margin,
        } = self;
        let bed = printer.bed();
        let [width, depth, height] = [bed.width, bed.depth, bed.height].map(|x| x.in_mm());
        Ok(DirectionRules {
            room: PrintRoom::new(width, depth, height).step(STEP)?,
            margin: within("`margin`", margin.in_mm(), REACH, margin.to_string())?,
            overhang: kernel::OverhangAngle::new(overhang.in_degrees()).step(STEP)?,
            layer: printer.thin_layer(),
            least_contact: within(
                "`least_contact`",
                least_contact.in_mm2(),
                REACH * REACH,
                least_contact.to_string(),
            )?,
            least_lean: within(
                "`least_lean`",
                least_lean.in_degrees(),
                90.0,
                least_lean.to_string(),
            )?,
            loads: loads.iter().map(|load| load.0).collect(),
            goals: goals.clone(),
        })
    }
}

/// One way to lay a part on the bed, with everything that was measured
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct PrintDirection {
    /// The direction of the part that points away from the bed
    pub up: Direction,
    /// Lays the part on the bed at z = 0 with its middle at x = y = 0, for
    /// [`Part::with_print`](crate::Part::with_print). When the part only fits the bed after a turn
    /// around the vertical axis, that turn is included
    pub lay: Move,
    /// Whether the part was given lying this way
    pub is_present: bool,
    /// Whether it fits the printer this way
    pub fits: bool,
    /// How far `lay` turns it around the vertical axis because it does not fit the bed otherwise.
    /// `None` when it fits without that, or not at all
    pub bed_turn: Option<Angle>,
    /// Area on the bed
    pub contact: Area,
    /// Area that hangs over, also of short bridges, which print without support
    pub overhang: Area,
    /// The boxes around the places that hang over once the part lies on the bed, the largest first
    pub places: Vec<Bounds3>,
    /// Room straight below everything that hangs over, down to the bed or to the part itself. A
    /// slicer fills only a part of it
    pub support: Volume,
    /// The boxes around the places that start in the air between sides too steep to hang over, the
    /// longest first. `support` leaves them out
    pub starts: Vec<Bounds3>,
    /// The height of the part
    pub height: Length,
    /// How far the center of gravity lies inside of the outline around everything that touches the
    /// bed. Negative when it lies outside. Of several bodies, this is the one that falls over first
    pub margin: Length,
    /// How far the part can lean before it falls over. Negative when it falls at once
    pub lean: Angle,
    /// The angle between the layers and the worst of the loads. At 0 the load runs along the layers,
    /// and at 90 degrees it pulls them apart. `None` without loads
    pub load_angle: Option<Angle>,
}

impl From<&kernel::PrintDirection> for PrintDirection {
    fn from(way: &kernel::PrintDirection) -> Self {
        let steep = way.starts.iter().filter(|start| start.is_steep());
        Self {
            up: Direction(way.up),
            lay: Move(way.lay),
            is_present: way.is_present,
            fits: way.fits(),
            bed_turn: way.bed_turn().map(Angle::degrees),
            contact: Area::mm2(way.contact),
            overhang: Area::mm2(way.overhang),
            places: way.places.iter().map(|p| Bounds3(p.bounds)).collect(),
            support: Volume::mm3(way.support),
            starts: steep.map(|start| Bounds3(start.bounds)).collect(),
            height: Length::mm(way.height),
            margin: Length::mm(way.margin),
            lean: Angle::degrees(way.lean),
            load_angle: way.load_angle.map(Angle::degrees),
        }
    }
}

/// The ways up that were compared, the best one first
///
/// [`Solid::print_directions`] makes it
#[derive(Clone, Debug, PartialEq)]
pub struct PrintDirections(kernel::PrintDirections);

impl PrintDirections {
    /// The way that won
    pub fn best(&self) -> PrintDirection {
        self.0.best().into()
    }

    /// The way in which the part was given
    pub fn present(&self) -> PrintDirection {
        self.0.present().into()
    }

    /// Every way, the best one first. The second one is the best when the first one is left out, and
    /// so on
    pub fn all(&self) -> Vec<PrintDirection> {
        self.0.all().iter().map(PrintDirection::from).collect()
    }

    /// The way that won, when turning the part is clearly worth it. `None` when the present one is
    /// about as good, or when the winner does not fit, stand and hold on to the bed either
    pub fn clearly_better(&self) -> Option<PrintDirection> {
        self.0.clearly_better().map(PrintDirection::from)
    }

    /// The first reason for [`clearly_better`](Self::clearly_better)
    pub fn clear_gain(&self) -> Option<DirectionGain> {
        self.0.clear_gain()
    }

    /// Says in words why the first one won, with the numbers that decided it
    pub fn why(&self) -> String {
        self.0.why()
    }

    /// Chooses once more by another measure of contact, such as that of a first layer that is made
    /// narrower
    ///
    /// `contact` gets each way. Those for which it gives `None` are left out, and the present one
    /// needs an answer, as the others are compared with it
    pub fn with_contact(
        &self,
        mut contact: impl FnMut(&PrintDirection) -> Option<Area>,
    ) -> Result<Self> {
        let made = self
            .0
            .with_contact(|way| contact(&way.into()).map(|area| area.in_mm2()));
        made.map(Self).map_err(|e| match e.kind {
            InspectErrorKind::NotFound => {
                let reason = "the way in which the part lies now has no contact to compare with";
                Fault::new(FaultCode::NotFound, STEP, reason)
            }
            _ => Fault::of_inspect(STEP, e),
        })
    }
}

impl Solid {
    /// Compares ways to lay the part on the bed: as it lies now, on each of its large flat faces, and
    /// on each large face of its convex hull
    ///
    /// The choice goes in steps, and each one keeps the ways that are about as good as the best of
    /// those left. The part has to fit the printer, to stand without falling over, and to have the
    /// least contact. Then the goals count, in their order. Of several that are left at the end, the
    /// present one wins
    ///
    /// It knows shapes only. It has no numbers for strength, and does not see that a bridge needs no
    /// support
    ///
    /// ```
    /// use bloodcad::{DirectionOptions, Point3, Printer, Solid, mm};
    ///
    /// # fn main() -> bloodcad::Result<()> {
    /// let post = Solid::cylinder(mm(4.0), mm(30.0), Point3::ORIGIN)?;
    /// let plate = Solid::block(mm(40.0), mm(40.0), mm(3.0), (mm(0.0), mm(0.0), mm(30.0)))?;
    /// let table = post.join(&plate)?;
    ///
    /// let ways = table.print_directions(&Printer::unmeasured(), &DirectionOptions::default())?;
    /// let best = ways.clearly_better().expect("it needs no support on its top");
    /// assert_eq!(best.up.z(), -1.0);
    /// assert!(best.places.is_empty());
    /// # Ok(())
    /// # }
    /// ```
    pub fn print_directions(
        &self,
        printer: &Printer,
        options: &DirectionOptions,
    ) -> Result<PrintDirections> {
        let ways = self.0.print_directions(&options.rules(printer)?);
        ways.map(PrintDirections)
            .map_err(|e| Fault::of_inspect(STEP, e))
    }
}
