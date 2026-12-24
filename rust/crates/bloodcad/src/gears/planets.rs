//! Planetary gears: a sun, planets around it and a ring

use bloodcad_kernel::{
    self as kernel, GearWarning, GivesWay, PlanetaryBase, PlanetaryFault, PlanetaryGearOptions,
    PlanetarySetSpec, PlanetarySpec, RingWall, ToothPlane,
};
use bloodcad_units::{Angle, Length, Pressure, Quantity, Torque};

use super::{
    Gear, GearOptions, ToothLean, Undercut, check_backlash, check_bore, check_contact, check_rim,
    check_teeth, check_undercut, least_rim,
};
use crate::assembly::Assembly;
use crate::fault::{Fault, FaultCode, Result};
use crate::motion::Motion;
use crate::part::Part;
use crate::place::Move;
use crate::solid::Solid;

/// The size of a planetary gear. The ring gets the teeth and the shift that fit the others
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlanetaryOptions {
    /// The teeth of the gear in the middle
    pub sun_teeth: usize,
    /// The teeth of each planet
    pub planet_teeth: usize,
    /// How many planets, two or more. Sun and ring together need a number of teeth that divides by
    /// it
    pub planets: usize,
    /// The size of a tooth
    pub module: Length,
    /// The thickness of all gears
    pub thickness: Length,
    /// The material of the ring behind the spaces between its teeth
    pub rim: Length,
    /// How steep the flanks are
    pub pressure_angle: Angle,
    /// Where the module and the pressure angle of leaning teeth are measured
    pub measured: ToothPlane,
    /// How the teeth of the sun run. Planets and ring lean the other way
    pub lean: ToothLean,
    /// Moves the teeth of the sun out by so many modules
    pub sun_shift: f64,
    /// Moves the teeth of the planets out by so many modules
    pub planet_shift: f64,
    /// How much shorter than one module all teeth are at the tip, in modules
    pub tip_cut: f64,
    /// What changes where the tips of the ring would run into the feet of the planets
    pub gives_way: GivesWay,
    /// Whether the feet of sun and planets may lose a part of their flanks
    pub undercut: Undercut,
    /// The hole in the sun
    pub sun_bore: Option<Length>,
    /// The hole in each planet
    pub planet_bore: Option<Length>,
}

impl PlanetaryOptions {
    /// Straight teeth at 20 degrees without shifts and holes
    ///
    /// `teeth` are those of the sun and of each planet
    pub fn new(
        teeth: [usize; 2],
        planets: usize,
        module: Length,
        thickness: Length,
        rim: Length,
    ) -> Self {
        let [sun_teeth, planet_teeth] = teeth;
        Self {
            sun_teeth,
            planet_teeth,
            planets,
            module,
            thickness,
            rim,
            pressure_angle: Angle::degrees(20.0),
            measured: ToothPlane::Normal,
            lean: ToothLean::Straight,
            sun_shift: 0.0,
            planet_shift: 0.0,
            tip_cut: 0.0,
            gives_way: GivesWay::RingTips,
            undercut: Undercut::Refused,
            sun_bore: None,
            planet_bore: None,
        }
    }

    fn train(&self, step: &str) -> Result<PlanetarySpec> {
        check_teeth(step, self.sun_teeth)?;
        check_teeth(step, self.planet_teeth)?;
        if self.planets < 2 {
            let fault = Fault::new(FaultCode::BadCount, step, "it needs two planets or more");
            let count = Quantity::number(self.planets as f64);
            return Err(fault.measured(count, Quantity::number(2.0)));
        }
        check_rim(step, self.rim, || {
            format!("make the rim {} or more", least_rim())
        })?;
        Ok(PlanetarySpec {
            plane: self.measured,
            pressure_angle: self.pressure_angle.in_degrees(),
            sun_shift: self.sun_shift,
            planet_shift: self.planet_shift,
            tip_cut: self.tip_cut,
            lean: self.lean.teeth(),
            ..PlanetarySpec::new(
                self.module.in_mm(),
                self.sun_teeth,
                self.planet_teeth,
                self.planets,
            )
        })
    }

    /// Makes gears that go together after printing. `backlash` is the gap on either side of a
    /// tooth. With a torque on the sun, the answer tells how much the teeth bend
    pub fn make(&self, backlash: Length, torque: Option<Torque>) -> Result<PlanetaryGears> {
        let step = "planetary gear";
        check_backlash(step, backlash)?;
        let made = kernel::planetary_gear(PlanetaryGearOptions {
            gives_way: self.gives_way,
            backlash: backlash.in_mm(),
            // what fits planets that sit where the sun puts them
            ring_shift: self.sun_shift + 2.0 * self.planet_shift,
            ring_wall: Some(RingWall::Rim(self.rim.in_mm())),
            sun_bore: self.sun_bore.map(Length::in_mm),
            planet_bore: self.planet_bore.map(Length::in_mm),
            torque: torque.map(Torque::in_newton_meters),
            ..PlanetaryGearOptions::new(self.train(step)?, self.thickness.in_mm())
        })
        .map_err(|e| Fault::of_gear(step, e))?;
        self.checked(step, made)
    }

    fn checked(&self, step: &str, made: kernel::PlanetaryGear) -> Result<PlanetaryGears> {
        let of = |name: &str| format!("{name} of a {step}");
        for (gear, bore, name) in [
            (&made.sun, self.sun_bore, "sun"),
            (&made.planet, self.planet_bore, "planet"),
        ] {
            let root = Length::mm(2.0 * gear.geometry.root_radius());
            check_bore(&of(name), bore, root)?;
            if self.undercut == Undercut::Refused {
                check_undercut(&of(name), &gear.geometry)?;
            }
        }
        check_contact(&of("sun"), made.sun_contact)?;
        check_contact(&of("ring"), made.ring_contact)?;
        let layout = &made.layout;
        let stress = made.stress.map(|s| TrainStress {
            sun: s.sun.into(),
            planet: s.planet.into(),
            ring: s.ring.into(),
            ignores_shift: made.warnings.contains(&GearWarning::StressIgnoresShift),
        });
        let gear = |g: &kernel::Gear| self.gear(g);
        Ok(PlanetaryGears {
            planet_places: layout
                .planet_placements()
                .iter()
                .map(|p| Move(p.placement.map()))
                .collect(),
            ring_place: Move(made.ring_placement.map()),
            center_distance: Length::mm(layout.center_distance()),
            reduction: layout.reduction(),
            sun_contact: made.sun_contact,
            ring_contact: made.ring_contact,
            gap: Length::mm(made.gap.max(0.0)),
            stress,
            sun: gear(&made.sun),
            planet: gear(&made.planet),
            ring: gear(&made.ring),
            made,
        })
    }

    fn gear(&self, made: &kernel::Gear) -> Gear {
        let spec = made.geometry.spec();
        let is_sun = spec.teeth == self.sun_teeth && spec.lean == self.lean.teeth();
        Gear {
            solid: Solid::from_kernel(made.solid.clone()),
            geometry: made.geometry,
            thickness: self.thickness,
            options: GearOptions {
                pressure_angle: self.pressure_angle,
                measured: self.measured,
                lean: if is_sun {
                    self.lean
                } else {
                    self.lean.mirrored()
                },
                shift: spec.shift,
                root_clearance: spec.clearance,
                tip_cut: spec.tip_cut,
                undercut: self.undercut,
                ..GearOptions::new(
                    spec.teeth,
                    self.module,
                    Length::mm(2.0 * spec.flank_thinning),
                )
            },
        }
    }
}

/// How much the teeth of one gear bend under a load
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ToothStress {
    /// The stress at the foot of a tooth, as if one straight tooth took the whole load
    pub bending: Pressure,
    /// How much of it comes from the hollow at the foot, as a factor
    pub concentration: f64,
}

impl From<kernel::ToothStress> for ToothStress {
    fn from(s: kernel::ToothStress) -> Self {
        Self {
            bending: Pressure::mpa(s.bending),
            concentration: s.concentration,
        }
    }
}

/// The bending of all gears of a planetary gear, by the formula of Lewis
///
/// It compares sizes with each other. It is no promise that a printed tooth holds, which also
/// depends on the material, the layers and the heat
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct TrainStress {
    /// The gear in the middle
    pub sun: ToothStress,
    /// Each planet
    pub planet: ToothStress,
    /// The ring
    pub ring: ToothStress,
    /// The gears have shifts, which the formula leaves out. They change it by about 5% for each 0.1
    pub ignores_shift: bool,
}

/// A sun, its planets and a ring that run together
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct PlanetaryGears {
    /// The gear in the middle
    pub sun: Gear,
    /// One planet around the origin. All are alike
    pub planet: Gear,
    /// The ring around them
    pub ring: Gear,
    /// Where each planet goes
    pub planet_places: Vec<Move>,
    /// The turn that brings the teeth of the ring between those of the planets
    pub ring_place: Move,
    /// From the axis of the sun to that of a planet
    pub center_distance: Length,
    /// The turns of the sun for one turn of the planets around it, while the ring stands still
    pub reduction: f64,
    /// How many teeth of sun and planet touch on average
    pub sun_contact: f64,
    /// How many teeth of planet and ring touch on average
    pub ring_contact: f64,
    /// How close two gears come to each other over a whole turn. The facets of round teeth take up
    /// to 0.02 mm of it
    pub gap: Length,
    /// Only with a torque
    pub stress: Option<TrainStress>,
    made: kernel::PlanetaryGear,
}

impl PlanetaryGears {
    /// The gears in motion while the sun turns from one angle to another, with the parts `sun`,
    /// `planet-1` and so on, and `ring`
    ///
    /// Add your own parts to see whether they stay clear too. Those that you add as still are fixed to
    /// `base`, such as a housing to the ring. The others take the move of what they are fixed to: with
    /// the ring still, the carrier turns once while the sun turns `reduction` times. What is proven
    /// holds for that range and no farther. [`PlanetaryGears::check`] is enough for the gears alone
    pub fn motion(&self, base: PlanetaryBase, from: Angle, to: Angle) -> Result<Motion<Angle>> {
        self.made
            .motion(base, from.in_degrees(), to.in_degrees())
            .map(|m| Motion::of_kernel(m, [from, to]))
            .map_err(|e| Fault::of_motion::<Angle>(e, Length::ZERO))
    }

    /// Proves that all gears keep this gap while they turn, for all of their teeth
    ///
    /// It says nothing about parts beside them. For these, add them to [`PlanetaryGears::motion`] with
    /// the range that the gears have in use
    pub fn check(&self, gap: Length) -> Result<()> {
        let checked = self.made.check(gap.in_mm());
        checked.map_err(|e| Fault::of_motion::<Angle>(e, gap))
    }

    /// All gears in place, named after the group, such as `slow-sun`, `slow-planet-1` and
    /// `slow-ring`
    pub fn assembly(&self, name: &str) -> Result<Assembly> {
        let part = |own: &str, gear: &Gear, place: Move| -> Result<Assembly> {
            let part = Part::new(&format!("{name}-{own}"), gear.solid())?;
            Assembly::of(&part)?.with_place(place)
        };
        let mut all = Assembly::group(name)?.with(part("sun", &self.sun, Move::NONE)?)?;
        for (i, place) in self.planet_places.iter().enumerate() {
            all = all.with(part(&format!("planet-{}", i + 1), &self.planet, *place)?)?;
        }
        all.with(part("ring", &self.ring, self.ring_place)?)
    }
}

/// The size of a planetary gear that prints in one piece, with all gears in their places
///
/// Its teeth are herringbone, so nothing falls out
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlanetarySetOptions {
    /// The gears. Their teeth have to be [`ToothLean::Herringbone`], up to 45 degrees
    pub gears: PlanetaryOptions,
    /// The gap that must not fuse. Most printers need 0.2 to 0.4 mm
    pub gap: Length,
    /// The extra depth of all spaces between teeth in modules. Without it they are as deep as the
    /// gap needs
    pub root_clearance: Option<f64>,
}

/// A planetary gear that prints in one piece
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct PlanetarySet {
    /// The gears and their places
    pub gears: PlanetaryGears,
    /// The gap that all gears keep over a whole turn, with their facets
    pub gap: Length,
    /// How far a planet or the sun can move along its axis until the teeth stop it
    pub play: Length,
    made: kernel::PlanetarySet,
}

impl PlanetarySetOptions {
    /// Gears with this gap between them
    pub fn new(gears: PlanetaryOptions, gap: Length) -> Self {
        Self {
            gears,
            gap,
            root_clearance: None,
        }
    }

    /// Makes the gears. Where a corner would come closer than the gap, they get more play
    pub fn make(&self) -> Result<PlanetarySet> {
        let step = "planetary set";
        let g = &self.gears;
        let train = g.train(step)?;
        let least = Length::mm(LEAST_GAP_MM);
        if self.gap < least {
            let fault = Fault::new(
                FaultCode::OutOfRange,
                step,
                "gears that print in place fuse with so small a gap",
            );
            return Err(fault.measured(self.gap, least));
        }
        let made = kernel::print_in_place_planetary(PlanetarySetSpec {
            clearance: self.root_clearance,
            gives_way: g.gives_way,
            ring_wall: Some(RingWall::Rim(g.rim.in_mm())),
            sun_bore: g.sun_bore.map(Length::in_mm),
            planet_bore: g.planet_bore.map(Length::in_mm),
            ..PlanetarySetSpec::new(train, g.thickness.in_mm(), self.gap.in_mm())
        })
        .map_err(|e| Fault::of_gear(step, e))?;
        let (gap, play) = (Length::mm(made.gap), Length::mm(made.play));
        let gears = g.checked(step, made.train.clone())?;
        Ok(PlanetarySet {
            gears,
            gap,
            play,
            made,
        })
    }
}

/// The smallest gap that does not fuse if both sides print at once
const LEAST_GAP_MM: f64 = 0.2;

impl PlanetarySet {
    /// Proves that the gears keep their gap while they turn, and that their teeth hold the sun and
    /// the planets in the ring
    pub fn check(&self) -> Result<()> {
        let slips = |parts| {
            let reason = "the teeth let the gears slide out along their axes";
            Fault::new(FaultCode::NoHold, parts, reason)
                .hint("make the gears thicker, or let their teeth lean more")
        };
        self.made.check().map_err(|e| match e {
            PlanetaryFault::Motion(e) => Fault::of_motion::<Angle>(e, self.gap),
            PlanetaryFault::SunSlips => slips("sun, planet"),
            PlanetaryFault::PlanetsSlip => slips("planet, ring"),
        })
    }

    /// All gears in place as one part that falls into its gears once it is printed
    pub fn part(&self, name: &str) -> Result<Part> {
        let g = &self.gears;
        let planets = g.planet_places.iter().map(|p| (&g.planet, *p));
        let gears: Vec<Solid> = [(&g.sun, Move::NONE), (&g.ring, g.ring_place)]
            .into_iter()
            .chain(planets)
            .map(|(gear, place)| gear.solid().moved(place))
            .collect::<Result<_>>()?;
        Part::new(name, &Solid::join_all(&gears)?)?.with_pieces(gears.len())
    }
}
