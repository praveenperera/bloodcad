//! Which way up a part prints best

mod better;
mod choice;
mod sides;
mod steadiness;
mod words;

use super::grid::{Facing, SUPPORT_CELLS, SupportGrid};
use super::{AirStart, BedFit, LayerHeight, OverhangAngle, OverhangPlace, PrintRoom};
use crate::affine::Affine;
use crate::bounds::Bounds;
use crate::budget::{Limit, Watched, step};
use crate::inspect_error::{InspectError, InspectErrorKind::BadNumber};
use crate::plane::Direction;
use crate::solid::Solid;
use crate::threads::map_all;
use crate::tolerance::REACH;
use crate::trig::asin;
use crate::vector::{ORIGIN, V3, v3};

use steadiness::{Standing, Steadiness};

pub use better::BetterDirection;
pub use choice::{DirectionGain, DirectionStep, DirectionTest, PrintDirections};

/// Something to compare directions by, among those that fit the printer and stand
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PrintGoal {
    /// The least room to fill with support
    LeastSupport,
    /// The fewest places that start in the air between sides too steep to hang
    FewestStarts,
    /// Layers that lie along the loads that the caller named. Without loads it decides nothing
    AlongLayers,
    /// The largest area on the bed
    MostContact,
    /// The lowest part, which has the fewest layers and prints soonest
    Lowest,
}

impl PrintGoal {
    /// Every goal, in the order in which they count when the caller names none
    pub const ALL: [Self; 5] = [
        Self::LeastSupport,
        Self::FewestStarts,
        Self::AlongLayers,
        Self::MostContact,
        Self::Lowest,
    ];
}

/// What the choice of a print direction goes by. The defaults suit a nozzle of 0.4 mm and layers of
/// 0.2 mm in a printer with 256 mm of room each way
#[derive(Clone, Debug, PartialEq)]
pub struct DirectionRules {
    /// The room of the printer
    pub room: PrintRoom,
    /// Free space around the part on the bed, in mm
    pub margin: f64,
    /// What hangs and needs support
    pub overhang: OverhangAngle,
    /// The height of a layer, for the places that start in the air
    pub layer: LayerHeight,
    /// The least area on the bed that holds a part, in mm²
    pub least_contact: f64,
    /// A part that falls over when it leans by less than this does not stand, in degrees
    pub least_lean: f64,
    /// Directions in which the part is pulled or bent apart, as the part lies now
    ///
    /// A print breaks most easily between its layers. Name the stress inside the part: a hook
    /// pulled down bends along its back
    pub loads: Vec<Direction>,
    /// What matters most, then what matters next. The goals left out follow in the order of
    /// [`PrintGoal::ALL`]
    pub goals: Vec<PrintGoal>,
}

impl Default for DirectionRules {
    fn default() -> Self {
        Self {
            room: PrintRoom::USUAL,
            margin: 5.0,
            overhang: OverhangAngle(45.0),
            layer: LayerHeight(0.2),
            least_contact: 25.0,
            least_lean: 5.0,
            loads: Vec::new(),
            goals: Vec::new(),
        }
    }
}

impl DirectionRules {
    fn check(&self) -> Result<(), InspectError> {
        let is_good = (0.0..=90.0).contains(&self.least_lean)
            && (0.0..=REACH * REACH).contains(&self.least_contact)
            && (0.0..=REACH).contains(&self.margin);
        if is_good {
            Ok(())
        } else {
            Err(BadNumber.into())
        }
    }

    /// The goals in the order in which they count, each of them once
    fn all_goals(&self) -> Vec<PrintGoal> {
        let mut out: Vec<PrintGoal> = Vec::with_capacity(PrintGoal::ALL.len());
        for &goal in self.goals.iter().chain(&PrintGoal::ALL) {
            if !out.contains(&goal) {
                out.push(goal);
            }
        }
        out
    }
}

/// One way to lay a solid on the bed, with everything that was measured
#[derive(Clone, Debug, PartialEq)]
pub struct PrintDirection {
    /// The direction of the solid, as it was given, that points away from the bed
    pub up: Direction,
    /// Lays the solid on the bed at z = 0 with its middle at x = y = 0. When it only fits the bed
    /// after a turn around the vertical axis, that turn is included
    pub lay: Affine,
    /// Whether the solid was given lying this way
    pub is_present: bool,
    /// Area on the bed, in mm²
    pub contact: f64,
    /// Area that [`Solid::overhang`] counts, in mm², also for short bridges, which print without
    /// support
    pub overhang: f64,
    /// Where it hangs once the part lies on the bed, the largest place first
    pub places: Vec<OverhangPlace>,
    /// [`Solid::support_volume`], in mm³
    pub support: f64,
    /// Where the part starts in the air, as [`Solid::air_starts`] finds it, the largest first.
    /// Those that hang are among `places` too
    pub starts: Vec<AirStart>,
    /// The height of the part, in mm
    pub height: f64,
    /// How far the center of gravity lies inside of the outline around everything that touches the
    /// bed, in mm. Negative when it lies outside
    ///
    /// Of several bodies, this is the one that falls over first. A body that does not touch the bed
    /// rests on support, and does not count
    pub margin: f64,
    /// How far the part can lean before it falls over, in degrees. Negative when it falls at once
    pub lean: f64,
    /// Whether it fits the printer. `lay` has the turn of [`BedFit::FitsTurned`] in it already
    pub fit: BedFit,
    /// The angle between the layers and the worst of the loads, in degrees. At 0 the load runs
    /// along the layers, and at 90 it pulls them apart. `None` without loads
    pub load_angle: Option<f64>,
}

impl PrintDirection {
    /// Whether the part fits the printer this way
    pub fn fits(&self) -> bool {
        self.fit.fits()
    }

    /// How far `lay` turns the part around the vertical axis because it does not fit the bed
    /// otherwise, in degrees. `None` when it fits without that, or not at all
    pub fn bed_turn(&self) -> Option<f64> {
        match self.fit {
            BedFit::FitsTurned { degrees } => Some(degrees),
            BedFit::Fits | BedFit::TooWide | BedFit::TooTall { .. } => None,
        }
    }

    /// How many places start in the air and are no overhang, so that `support` leaves them out
    pub fn steep_starts(&self) -> usize {
        self.starts.iter().filter(|a| a.is_steep()).count()
    }

    fn stands(&self, least_lean: f64) -> bool {
        let (margin, lean) = (self.margin, self.lean);
        Steadiness { margin, lean }.stands(least_lean)
    }
}

/// Turns `up` to the vertical. A solid whose sides run along the axes keeps doing so
fn turned_up(up: V3) -> Affine {
    let side = if up.x.abs() < 0.9 {
        v3(1.0, 0.0, 0.0)
    } else {
        v3(0.0, 1.0, 0.0)
    };
    let x = (side - up * side.dot(up)).unit();
    let y = up.cross(x);
    Affine {
        x: v3(x.x, y.x, up.x),
        y: v3(x.y, y.y, up.y),
        z: v3(x.z, y.z, up.z),
        origin: ORIGIN,
    }
}

/// The angle between a load and the layers of a part with this direction up, in degrees
fn angle_to_layers(load: Direction, up: Direction) -> f64 {
    asin(load.vector().dot(up.vector()).abs().min(1.0)).to_degrees()
}

impl Solid {
    /// Compares ways to lay a solid on the bed: as it lies now, on each of its large flat faces,
    /// and on each large face of its convex hull
    ///
    /// The choice goes in steps, and each one keeps the directions that are about as good as the
    /// best of those left:
    /// 1. It fits the printer
    /// 2. It stands without falling over
    /// 3. It has the least contact that the rules ask for
    /// 4. The goals, in the order of the caller: support within 1 % of the volume of the part, the
    ///    number of places that start in the air and do not hang, loads within 5 degrees, contact
    ///    within 10 %, and the height
    ///
    /// When nothing passes step 1, all directions stay. When nothing passes step 2 or 3, those stay
    /// that come closest. Of several that are left at the end, the present one wins. Otherwise the
    /// goals decide once more, with next to no room for what is about as good. The solid does not
    /// need to lie on the bed
    ///
    /// It knows shapes only. It has no numbers for strength, and does not see that a bridge needs no
    /// support
    ///
    /// Fails with `BadNumber` for a rule without sense, and with `OutOfReach` for a part so long
    /// that it cannot stand up within [`REACH`](crate::REACH)
    pub fn print_directions(
        &self,
        rules: &DirectionRules,
    ) -> Result<PrintDirections, InspectError> {
        let parts = Laying::new(self, rules)?;
        let all = parts.near.upward_choices()?;
        let measured = map_all(&all, |&up| {
            let (laid, there) = parts.laid(up)?;
            parts.measured(&laid, &there, SUPPORT_CELLS, f64::INFINITY)
        })?;
        let mut found: Vec<PrintDirection> = Vec::with_capacity(all.len());
        for way in measured {
            found.extend(way?);
        }
        found[0].is_present = true;
        let volume = parts.near.volume();
        Ok(PrintDirections::ranked(found, rules.clone(), volume))
    }
}

/// A solid that is laid on the bed in one way after another
struct Laying<'a> {
    /// Takes the solid to the origin
    home: Affine,
    /// The solid around the origin
    near: Solid,
    bodies: Vec<Standing>,
    rules: &'a DirectionRules,
}

/// One way to lay a solid, with what a single look at each of its points tells
#[derive(Clone, Copy)]
struct Laid {
    up: Direction,
    /// From around the origin to the bed
    lay: Affine,
    fit: BedFit,
    contact: f64,
    steadiness: Steadiness,
}

impl Laid {
    /// Whether it only fits the bed after a turn there
    fn is_turned(&self) -> bool {
        matches!(self.fit, BedFit::FitsTurned { .. })
    }

    /// Whether it passes the steps of the choice that come before the goals
    fn passes(&self, rules: &DirectionRules) -> bool {
        self.fit.fits()
            && self.steadiness.stands(rules.least_lean)
            && self.contact >= rules.least_contact
    }
}

impl<'a> Laying<'a> {
    fn new(s: &Solid, rules: &'a DirectionRules) -> Result<Self, InspectError> {
        rules.check()?;
        // a turn around a far origin could take the solid out of reach
        let home = Affine::shift(ORIGIN - s.bounds().center());
        let near = s.moved(home)?;
        let bodies = near.bodies()?.into_iter().map(Standing::of).collect();
        Ok(Self {
            home,
            near,
            bodies,
            rules,
        })
    }

    /// Asks for each pass over the whole part once, before it begins
    fn pass(&self) -> Result<(), Limit> {
        step(self.near.triangle_count())
    }

    /// Lays the solid down, and gives it as it lies there
    fn laid(&self, up: Direction) -> Result<(Laid, Solid), InspectError> {
        let mut turn = turned_up(up.vector());
        let turned = |by: Affine| self.near.points().map(|&p| by.point(p));
        let mut points = turned(turn);
        let fit = self.rules.room.fit_of(&points, self.rules.margin)?;
        if let BedFit::FitsTurned { degrees } = fit {
            turn = turn.then(Affine::turn_z(degrees));
            points = turned(turn);
        }
        let around = Bounds::of(&points);
        let middle = around.center();
        let lay = turn.then(Affine::shift(v3(-middle.x, -middle.y, -around.low.z)));
        self.pass()?;
        let there = self.near.moved(lay)?;
        self.pass()?;
        let laid = Laid {
            up,
            lay,
            fit,
            contact: there.bed_contact(),
            steadiness: Steadiness::of_all(&self.bodies, lay),
        };
        Ok((laid, there))
    }

    /// Measures the rest of one way, the support with so many cells along the part. `None` when it
    /// needs more support than `most`, in mm³
    fn measured(
        &self,
        laid: &Laid,
        there: &Solid,
        cells: f64,
        most: f64,
    ) -> Result<Option<PrintDirection>, InspectError> {
        let rules = self.rules;
        self.pass()?;
        let grid = SupportGrid::at_pace::<Watched>(there, Facing::Up, cells)?;
        let hanging = there.hanging(rules.overhang);
        self.pass()?;
        let support = grid.room_below::<Watched>(&hanging, most)?;
        if support > most {
            return Ok(None);
        }
        let places = there.places_of(&hanging);
        let &Laid {
            up,
            lay,
            fit,
            contact,
            steadiness: Steadiness { margin, lean },
        } = laid;
        Ok(Some(PrintDirection {
            up,
            lay: self.home.then(lay),
            is_present: false,
            contact,
            overhang: there.area_of(&hanging),
            places,
            support,
            starts: there.starts_over::<Watched>(&grid, &hanging, rules.layer)?,
            height: there.bounds().high.z,
            margin,
            lean,
            fit,
            load_angle: rules
                .loads
                .iter()
                .map(|&load| angle_to_layers(load, up))
                .reduce(f64::max),
        }))
    }
}
