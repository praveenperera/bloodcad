//! Gears, racks, worms, planetary gears and step drives

use bloodcad::{
    Angle, BevelGears, BevelOptions, Follow, Gear, GearDrive, GearHand, GearMesh, GearOptions,
    GivesWay, Length, PlanetaryGears, PlanetaryOptions, PlanetarySet, PlanetarySetOptions,
    Quantity, Result, StepDrive, StepDriveOptions, ToothLean, ToothPlane, ToothStress, Torque,
    TrainStress, Undercut, WormGears, WormOptions,
};

use super::{Describe, counted};
use crate::host::{List, Opaque, Registry};

/// Reads a wish that has a usual value
fn or<T>(wish: Option<T>, usual: T) -> T {
    wish.unwrap_or(usual)
}

impl Describe for ToothLean {
    fn describe(&self) -> String {
        match self {
            Self::Straight => "Straight".into(),
            Self::Helical { by, hand } => format!("Helical({}, {hand:?})", Quantity::from(*by)),
            Self::Herringbone { by, hand } => {
                format!("Herringbone({}, {hand:?})", Quantity::from(*by))
            }
        }
    }
}

impl Describe for Gear {
    fn describe(&self) -> String {
        let options = self.options();
        format!(
            "Gear(teeth: {}, module: {})",
            options.teeth,
            Quantity::from(options.module)
        )
    }
}

impl Describe for GearDrive {
    fn describe(&self) -> String {
        format!("GearDrive(contact: {})", self.contact)
    }
}

impl Describe for BevelGears {
    fn describe(&self) -> String {
        format!("BevelGears(contact: {})", self.drive.contact)
    }
}

impl Describe for WormGears {
    fn describe(&self) -> String {
        format!("WormGears(reduction: {})", self.reduction)
    }
}

impl Describe for PlanetaryGears {
    fn describe(&self) -> String {
        format!(
            "PlanetaryGears(planets: {}, reduction: {})",
            self.planet_places.len(),
            self.reduction
        )
    }
}

impl Describe for PlanetarySet {
    fn describe(&self) -> String {
        format!("PlanetarySet(gap: {})", Quantity::from(self.gap))
    }
}

impl Describe for StepDrive {
    fn describe(&self) -> String {
        "StepDrive".into()
    }
}

impl Opaque for ToothLean {}
impl Opaque for Gear {}
impl Opaque for GearDrive {}
impl Opaque for BevelGears {}
impl Opaque for WormGears {}
impl Opaque for PlanetaryGears {}
impl Opaque for PlanetarySet {}
impl Opaque for StepDrive {}

pub(super) fn register(all: &mut Registry) {
    teeth(all);
    pairs(all);
    drives(all);
    planets(all);
    steps(all);
}

#[expect(
    clippy::too_many_arguments,
    reason = "each is a named parameter of a call"
)]
fn tooth(
    teeth: usize,
    module: Length,
    backlash: Length,
    lean: Option<ToothLean>,
    shift: Option<f64>,
    pressure_angle: Option<Angle>,
    measured: Option<ToothPlane>,
    root_clearance: Option<f64>,
    tip_cut: Option<f64>,
    undercut: Option<Undercut>,
) -> GearOptions {
    let usual = GearOptions::new(teeth, module, backlash);
    GearOptions {
        lean: or(lean, usual.lean),
        shift: or(shift, usual.shift),
        pressure_angle: or(pressure_angle, usual.pressure_angle),
        measured: or(measured, usual.measured),
        root_clearance: or(root_clearance, usual.root_clearance),
        tip_cut: or(tip_cut, usual.tip_cut),
        undercut: or(undercut, usual.undercut),
        ..usual
    }
}

fn teeth(all: &mut Registry) {
    all.case::<ToothLean, _, _>("Straight", "a spur gear", [], || ToothLean::Straight);
    all.case::<ToothLean, _, _>(
        "Helical",
        "teeth that wind around the axis, by up to 60 degrees against it. They run more quietly, but push the gears sideways",
        ["by", "hand"],
        |by: Angle, hand: GearHand| ToothLean::Helical { by, hand },
    );
    all.case::<ToothLean, _, _>(
        "Herringbone",
        "teeth that turn back at half the thickness, so nothing pushes sideways. `hand` is the way that the lower half leans",
        ["by", "hand"],
        |by: Angle, hand: GearHand| ToothLean::Herringbone { by, hand },
    );
    all.case::<GearHand, _, _>(
        "Right",
        "teeth that wind like the thread of a usual screw",
        [],
        || GearHand::Right,
    );
    all.case::<GearHand, _, _>(
        "Left",
        "teeth that wind the other way, as on the mate of a right-handed gear",
        [],
        || GearHand::Left,
    );
    all.case::<ToothPlane, _, _>(
        "Normal",
        "the module is that square to the teeth, so a gear grows wider as its teeth lean more",
        [],
        || ToothPlane::Normal,
    );
    all.case::<ToothPlane, _, _>(
        "Transverse",
        "the module is that in a level cut, so a gear is as many modules wide as it has teeth, however far they lean",
        [],
        || ToothPlane::Transverse,
    );
    all.case::<Undercut, _, _>(
        "Refused",
        "a gear whose teeth would lose a part of their feet is an error, which says what helps",
        [],
        || Undercut::Refused,
    );
    all.case::<Undercut, _, _>(
        "Allowed",
        "a gear with few teeth may have thin feet",
        [],
        || Undercut::Allowed,
    );
    all.function(
        "gear",
        "a gear that stands on the ground around z, with a tooth on x, as in `gear(teeth: 20, module: 2mm, backlash: 0.2mm, thickness: 6mm)?`. Without a lean it is as many modules wide as it has teeth, up to the middle of the teeth. `backlash` is the gap on either side of a tooth, and half of it is taken off this gear. `shift` moves the teeth out by so many modules, which saves a gear with few teeth",
        ["!teeth", "!module", "!backlash", "!thickness", "!bore", "!lean", "!shift", "!pressure_angle", "!measured", "!root_clearance", "!tip_cut", "!undercut"],
        |teeth: i64, module: Length, backlash: Length, thickness: Length, bore: Option<Length>, lean: Option<ToothLean>, shift: Option<f64>, pressure_angle: Option<Angle>, measured: Option<ToothPlane>, root_clearance: Option<f64>, tip_cut: Option<f64>, undercut: Option<Undercut>| {
            let options = tooth(counted("gear", teeth)?, module, backlash, lean, shift, pressure_angle, measured, root_clearance, tip_cut, undercut);
            Gear::external(&options, thickness, bore)
        },
    );
    all.function(
        "ring_gear",
        "a ring with teeth that point in, around z. `rim` is the material behind the spaces between them. For one that runs with a gear, `gear.ring_around(teeth: 60, rim: 4mm)?` takes the size of the teeth from it and shortens them where they have to be",
        ["!teeth", "!module", "!backlash", "!thickness", "!rim", "!lean", "!shift", "!pressure_angle", "!measured", "!root_clearance", "!tip_cut", "!undercut"],
        |teeth: i64, module: Length, backlash: Length, thickness: Length, rim: Length, lean: Option<ToothLean>, shift: Option<f64>, pressure_angle: Option<Angle>, measured: Option<ToothPlane>, root_clearance: Option<f64>, tip_cut: Option<f64>, undercut: Option<Undercut>| {
            let options = tooth(counted("ring gear", teeth)?, module, backlash, lean, shift, pressure_angle, measured, root_clearance, tip_cut, undercut);
            Gear::ring(&options, thickness, rim)
        },
    );
    all.function(
        "mate",
        "another gear for this one, with teeth of the same size that lean the other way. It has no shift",
        ["gear", "!teeth", "!bore"],
        |gear: Gear, teeth: i64, bore: Option<Length>| gear.mate(counted("gear", teeth)?, bore),
    );
    all.function(
        "ring_around",
        "a ring that runs around this gear, with teeth as long as the feet of this gear allow. `rim` is the material behind the spaces between them",
        ["gear", "!teeth", "!rim"],
        |gear: Gear, teeth: i64, rim: Length| gear.ring_around(counted("ring", teeth)?, rim),
    );
    all.function(
        "solid",
        "it as a solid, around z",
        ["gear"],
        |gear: Gear| gear.solid().clone(),
    );
    all.function("teeth", "how many teeth it has", ["gear"], |gear: Gear| {
        gear.options().teeth as i64
    });
    all.function(
        "pitch_diameter",
        "the circle that rolls on that of the other gear, if neither has a shift",
        ["gear"],
        |gear: Gear| gear.pitch_diameter(),
    );
    all.function(
        "tip_diameter",
        "across the tips of the teeth, which is the outside of a gear and the opening of a ring",
        ["gear"],
        |gear: Gear| gear.tip_diameter(),
    );
    all.function(
        "root_diameter",
        "across the bottom of the spaces between the teeth",
        ["gear"],
        |gear: Gear| gear.root_diameter(),
    );
}

fn pairs(all: &mut Registry) {
    all.open::<GearMesh>();
    all.function(
        "mesh",
        "puts another gear beside this one, or a ring around it, and proves that both turn without touching anywhere but on their flanks. `large.solid().moved(small.mesh(large)?.place)?` is the second gear in its place",
        ["gear", "other"],
        |gear: Gear, other: Gear| gear.mesh(&other),
    )
    .in_order();
    all.function(
        "rack",
        "this gear with a straight rack that it moves along y. The rack starts at y = 0 and ends in the middle of a space, so that racks go on end to end",
        ["gear", "!teeth", "!rim"],
        |gear: Gear, teeth: i64, rim: Length| gear.rack(counted("rack", teeth)?, rim),
    );
}

fn drives(all: &mut Registry) {
    all.open::<Follow>();
    all.function(
        "first",
        "the gear around z, which stays where it is",
        ["drive"],
        |drive: GearDrive| drive.first,
    );
    all.function(
        "second",
        "what it moves, the way it prints on the ground",
        ["drive"],
        |drive: GearDrive| drive.second,
    );
    all.function(
        "place",
        "where the second part goes, with a tooth in a space of the first",
        ["drive"],
        |drive: GearDrive| drive.place,
    );
    all.function(
        "follow",
        "how the second part follows the first",
        ["drive"],
        |drive: GearDrive| drive.follow,
    );
    all.function(
        "contact",
        "how many teeth touch on average. From 1.2 on it runs evenly",
        ["drive"],
        |drive: GearDrive| drive.contact,
    );
    all.function(
        "assembly",
        "both parts in their places, named after the drive, such as `lift-first` and `lift-second`",
        ["drive", "name"],
        |drive: GearDrive, name: String| drive.assembly(&name),
    );

    all.function(
        "bevel_gears",
        "two gears whose axes meet, at a right angle unless `shaft_angle` says something else. `module` is the size of a tooth at the wide end, and `tooth_length` runs along the cone, up to about a third of the way to its tip",
        ["!teeth", "!mate_teeth", "!module", "!tooth_length", "!backlash", "!shaft_angle", "!bore", "!mate_bore", "!base", "!shift", "!pressure_angle", "!root_clearance"],
        |teeth: i64, mate_teeth: i64, module: Length, tooth_length: Length, backlash: Length, shaft_angle: Option<Angle>, bore: Option<Length>, mate_bore: Option<Length>, base: Option<Length>, shift: Option<f64>, pressure_angle: Option<Angle>, root_clearance: Option<f64>| {
            let (teeth, mate_teeth) = (counted("bevel gears", teeth)?, counted("bevel gears", mate_teeth)?);
            let usual = BevelOptions::new(teeth, mate_teeth, module, tooth_length, backlash);
            BevelOptions {
                shaft_angle: or(shaft_angle, usual.shaft_angle),
                shift: or(shift, usual.shift),
                pressure_angle: or(pressure_angle, usual.pressure_angle),
                root_clearance: or(root_clearance, usual.root_clearance),
                bore,
                mate_bore,
                base,
                ..usual
            }
            .make()
        },
    );
    all.function(
        "drive",
        "both gears and how they run",
        ["bevels"],
        |bevels: BevelGears| bevels.drive,
    );
    all.function(
        "cones",
        "how wide the pitch cone of each gear is, from its axis",
        ["bevels"],
        |bevels: BevelGears| List(bevels.cones.to_vec()),
    );
    all.function(
        "apex",
        "how high above the bed the axes meet, for each gear the way it prints",
        ["bevels"],
        |bevels: BevelGears| List(bevels.apex.to_vec()),
    );

    all.function(
        "worm_gears",
        "a worm and the wheel that it turns, for light loads. `worm_diameter` is that of the middle of its threads. The wheel moves on by `starts` teeth for each turn of the worm, which is one if nothing else is said",
        ["!wheel_teeth", "!module", "!backlash", "!worm_diameter", "!worm_length", "!wheel_thickness", "!starts", "!hand", "!worm_bore", "!wheel_bore", "!pressure_angle", "!measured", "!root_clearance", "!undercut"],
        |wheel_teeth: i64, module: Length, backlash: Length, worm_diameter: Length, worm_length: Length, wheel_thickness: Length, starts: Option<i64>, hand: Option<GearHand>, worm_bore: Option<Length>, wheel_bore: Option<Length>, pressure_angle: Option<Angle>, measured: Option<ToothPlane>, root_clearance: Option<f64>, undercut: Option<Undercut>| {
            let size = [worm_diameter, worm_length];
            let usual = WormOptions::new(counted("worm", wheel_teeth)?, module, backlash, size, wheel_thickness);
            WormOptions {
                starts: starts.map_or(Ok(usual.starts), |starts| counted("worm", starts))?,
                hand: or(hand, usual.hand),
                pressure_angle: or(pressure_angle, usual.pressure_angle),
                measured: or(measured, usual.measured),
                root_clearance: or(root_clearance, usual.root_clearance),
                undercut: or(undercut, usual.undercut),
                worm_bore,
                wheel_bore,
                ..usual
            }
            .make()
        },
    );
    all.function(
        "drive",
        "the wheel as its first part, and the worm as its second",
        ["worm"],
        |worm: WormGears| worm.drive,
    );
    all.function(
        "reduction",
        "the turns of the worm for one turn of the wheel",
        ["worm"],
        |worm: WormGears| worm.reduction,
    );
    all.function(
        "lead_angle",
        "how steep the threads are. Below about 5 degrees the wheel can hardly turn the worm",
        ["worm"],
        |worm: WormGears| worm.lead_angle,
    );
    all.function(
        "halves",
        "the worm in two halves that lie on their cut and print without supports",
        ["worm"],
        |worm: WormGears| worm.halves().map(|halves| List(halves.into())),
    );
}

#[expect(
    clippy::too_many_arguments,
    reason = "each is a named parameter of a call"
)]
fn train(
    sun_teeth: i64,
    planet_teeth: i64,
    planets: i64,
    module: Length,
    thickness: Length,
    rim: Length,
    lean: Option<ToothLean>,
    sun_bore: Option<Length>,
    planet_bore: Option<Length>,
    sun_shift: Option<f64>,
    planet_shift: Option<f64>,
    pressure_angle: Option<Angle>,
    measured: Option<ToothPlane>,
    tip_cut: Option<f64>,
    gives_way: Option<GivesWay>,
    undercut: Option<Undercut>,
) -> Result<PlanetaryOptions> {
    let count = |teeth| counted("planetary gears", teeth);
    let teeth = [count(sun_teeth)?, count(planet_teeth)?];
    let usual = PlanetaryOptions::new(teeth, count(planets)?, module, thickness, rim);
    Ok(PlanetaryOptions {
        lean: or(lean, usual.lean),
        sun_shift: or(sun_shift, usual.sun_shift),
        planet_shift: or(planet_shift, usual.planet_shift),
        pressure_angle: or(pressure_angle, usual.pressure_angle),
        measured: or(measured, usual.measured),
        tip_cut: or(tip_cut, usual.tip_cut),
        gives_way: or(gives_way, usual.gives_way),
        undercut: or(undercut, usual.undercut),
        sun_bore,
        planet_bore,
        ..usual
    })
}

fn planets(all: &mut Registry) {
    all.case::<GivesWay, _, _>(
        "RingTips",
        "the teeth of the ring get shorter where they would run into the feet of the planets",
        [],
        || GivesWay::RingTips,
    );
    all.case::<GivesWay, _, _>(
        "InnerFeet",
        "all teeth keep their height, and the feet of the planets are hollowed instead",
        [],
        || GivesWay::InnerFeet,
    );
    all.open::<TrainStress>();
    all.open::<ToothStress>();
    all.function(
        "planetary_gears",
        "a sun, its planets and a ring that go together after printing. The ring gets the teeth that fit the others, and `rim` is the material behind them. With a `torque` on the sun, `stress` tells how much the teeth bend",
        ["!sun_teeth", "!planet_teeth", "!planets", "!module", "!backlash", "!thickness", "!rim", "!lean", "!sun_bore", "!planet_bore", "!sun_shift", "!planet_shift", "!pressure_angle", "!measured", "!tip_cut", "!gives_way", "!undercut", "!torque"],
        |sun_teeth: i64, planet_teeth: i64, planets: i64, module: Length, backlash: Length, thickness: Length, rim: Length, lean: Option<ToothLean>, sun_bore: Option<Length>, planet_bore: Option<Length>, sun_shift: Option<f64>, planet_shift: Option<f64>, pressure_angle: Option<Angle>, measured: Option<ToothPlane>, tip_cut: Option<f64>, gives_way: Option<GivesWay>, undercut: Option<Undercut>, torque: Option<Torque>| {
            train(sun_teeth, planet_teeth, planets, module, thickness, rim, lean, sun_bore, planet_bore, sun_shift, planet_shift, pressure_angle, measured, tip_cut, gives_way, undercut)?.make(backlash, torque)
        },
    );
    all.function(
        "sun",
        "the gear in the middle",
        ["gears"],
        |gears: PlanetaryGears| gears.sun,
    );
    all.function(
        "planet",
        "one planet around the origin. All are alike",
        ["gears"],
        |gears: PlanetaryGears| gears.planet,
    );
    all.function(
        "ring",
        "the ring around them",
        ["gears"],
        |gears: PlanetaryGears| gears.ring,
    );
    all.function(
        "planet_places",
        "where each planet goes",
        ["gears"],
        |gears: PlanetaryGears| List(gears.planet_places),
    );
    all.function(
        "ring_place",
        "the turn that brings the teeth of the ring between those of the planets",
        ["gears"],
        |gears: PlanetaryGears| gears.ring_place,
    );
    all.function(
        "center_distance",
        "from the axis of the sun to that of a planet",
        ["gears"],
        |gears: PlanetaryGears| gears.center_distance,
    );
    all.function(
        "reduction",
        "the turns of the sun for one turn of the planets around it, while the ring stands still",
        ["gears"],
        |gears: PlanetaryGears| gears.reduction,
    );
    all.function(
        "contact",
        "how many teeth touch on average, where fewer do: between sun and planet, or between planet and ring",
        ["gears"],
        |gears: PlanetaryGears| gears.sun_contact.min(gears.ring_contact),
    );
    all.function(
        "gap",
        "how close two gears come to each other over a whole turn",
        ["gears"],
        |gears: PlanetaryGears| gears.gap,
    );
    all.function(
        "stress",
        "how much the teeth bend, to compare sizes. It takes a `torque` in the call that makes the gears",
        ["gears"],
        |gears: PlanetaryGears| gears.stress,
    );
    all.function(
        "assembly",
        "all gears in their places, named after the group, such as `slow-sun`, `slow-planet-1` and `slow-ring`",
        ["gears", "name"],
        |gears: PlanetaryGears, name: String| gears.assembly(&name),
    );

    all.function(
        "planetary_set",
        "a planetary gear that prints in one piece, with all gears in their places. Its teeth are herringbone, so nothing falls out. `gap` must not fuse, which takes 0.2 to 0.4 mm on most printers. `set.part(\"gear\")?` is its part",
        ["!sun_teeth", "!planet_teeth", "!planets", "!module", "!gap", "!thickness", "!rim", "!lean", "!sun_bore", "!planet_bore", "!sun_shift", "!planet_shift", "!pressure_angle", "!measured", "!tip_cut", "!gives_way", "!undercut", "!root_clearance"],
        |sun_teeth: i64, planet_teeth: i64, planets: i64, module: Length, gap: Length, thickness: Length, rim: Length, lean: ToothLean, sun_bore: Option<Length>, planet_bore: Option<Length>, sun_shift: Option<f64>, planet_shift: Option<f64>, pressure_angle: Option<Angle>, measured: Option<ToothPlane>, tip_cut: Option<f64>, gives_way: Option<GivesWay>, undercut: Option<Undercut>, root_clearance: Option<f64>| {
            let gears = train(sun_teeth, planet_teeth, planets, module, thickness, rim, Some(lean), sun_bore, planet_bore, sun_shift, planet_shift, pressure_angle, measured, tip_cut, gives_way, undercut)?;
            PlanetarySetOptions { root_clearance, ..PlanetarySetOptions::new(gears, gap) }.make()
        },
    );
    all.function(
        "gears",
        "the gears and their places",
        ["set"],
        |set: PlanetarySet| set.gears,
    );
    all.function(
        "gap",
        "the gap that all gears keep over a whole turn, with their facets",
        ["set"],
        |set: PlanetarySet| set.gap,
    );
    all.function(
        "play",
        "how far a planet or the sun can move along its axis until the teeth stop it",
        ["set"],
        |set: PlanetarySet| set.play,
    );
    all.function(
        "part",
        "all gears as one part, which falls into its gears once it is printed",
        ["set", "name"],
        |set: PlanetarySet, name: String| set.part(&name),
    );
}

fn steps(all: &mut Registry) {
    all.function(
        "step_drive",
        "a crank that turns a wheel by one step in each turn, and holds it still in between. `distance` is that between the axes, and `pin` the diameter of the pin of the crank. `gap` is everywhere but at the pin, which has `pin_gap` on each side",
        ["!steps", "!distance", "!pin", "!gap", "!pin_gap", "!thickness", "!wall", "!arm_thickness", "!arm_width", "!crank_bore", "!wheel_bore"],
        |steps: i64, distance: Length, pin: Length, gap: Length, pin_gap: Option<Length>, thickness: Option<Length>, wall: Option<Length>, arm_thickness: Option<Length>, arm_width: Option<Length>, crank_bore: Option<Length>, wheel_bore: Option<Length>| {
            let usual = StepDriveOptions::new(counted("step drive", steps)?, distance, pin, gap);
            StepDriveOptions {
                pin_gap: or(pin_gap, usual.pin_gap),
                thickness: or(thickness, usual.thickness),
                wall: or(wall, usual.wall),
                arm_thickness: or(arm_thickness, usual.arm_thickness),
                arm_width,
                crank_bore,
                wheel_bore,
                ..usual
            }
            .make()
        },
    );
    all.function(
        "crank",
        "turns around z. Its arm lies on the bed, and the pin points up at -x, away from the wheel",
        ["drive"],
        |drive: StepDrive| drive.crank,
    );
    all.function("wheel", "turns around z", ["drive"], |drive: StepDrive| {
        drive.wheel
    });
    all.function(
        "place",
        "where the wheel goes, above the arm and beside the disk",
        ["drive"],
        |drive: StepDrive| drive.place,
    );
    all.function(
        "wheel_turn",
        "how far the wheel has turned once the crank has turned so far. It turns against the crank",
        ["drive", "crank"],
        |drive: StepDrive, crank: Angle| drive.wheel_turn(crank),
    );
    all.function(
        "assembly",
        "both parts in their places, named after the drive, such as `counter-crank` and `counter-wheel`",
        ["drive", "name"],
        |drive: StepDrive, name: String| drive.assembly(&name),
    );
}
