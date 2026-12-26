//! Step drives, whose wheel moves on by even steps and stands still between them

mod play;
#[cfg(test)]
mod tests;

use std::f64::consts::{FRAC_PI_2, PI};

use crate::affine::{Affine, Affine2};
use crate::assembly::{Assembly, AssemblyError};
use crate::error::ShapeError;
use crate::joint::{
    JOINT_FACET, JOINT_GAP, JOINT_HOLD, JOINT_WALL, JointError, overlap, size_between, size_from,
};
use crate::motion::{Motion, MotionError, PartMove, PartPath};
use crate::path::{Loop, Path, RectanglePosition};
use crate::placement::Placement;
use crate::plane::Axis;
use crate::primitive::{RoundOptions, cylinder};
use crate::profile::Profile;
use crate::solid::Solid;
use crate::sweep::extrude;
use crate::tolerance::Tolerance;
use crate::trig::{acos, atan2, cos, sin, sin_cos_degrees};
use crate::vector::{v2, v3};

/// A crank with a pin, and the wheel that it moves on by one step for each of its turns
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GenevaSpec {
    /// How many turns of the crank move the wheel around once, 3 to 24
    pub steps: usize,
    /// From the axis of the crank to that of the wheel
    pub distance: f64,
    /// Diameter of the pin
    pub pin: f64,
    /// Of the wheel. The pin reaches into it for all but `gap`
    pub thickness: f64,
    /// The gap on each side of the pin in its slot
    pub clearance: f64,
    /// The gap everywhere else: around the disk that holds the wheel, at the end of a slot, and
    /// between wheel and arm. The wheel has more play with a larger one
    pub gap: f64,
    /// The least material between a slot and the hollow beside it, at the rim of the wheel
    pub wall: f64,
    /// Of the arm that joins the pin to the disk
    pub arm_thickness: f64,
    /// Makes the arm a bar with round ends. By default it is as wide as the disk, which hangs over a
    /// narrower one and needs supports there
    pub arm_width: Option<f64>,
    /// Diameter of the hole for the axle of the crank
    pub crank_bore: Option<f64>,
    /// Diameter of the hole for the axle of the wheel
    pub wheel_bore: Option<f64>,
    /// Curves are finer than this where a gap needs it
    pub tolerance: Tolerance,
}

impl GenevaSpec {
    /// A wheel of 6 mm on an arm of 4 mm, with gaps of 0.2 mm and walls of 2.4 mm
    pub fn new(steps: usize, distance: f64, pin: f64) -> Self {
        Self {
            steps,
            distance,
            pin,
            thickness: 6.0,
            clearance: 0.2,
            gap: 0.2,
            wall: 2.4,
            arm_thickness: 4.0,
            arm_width: None,
            crank_bore: None,
            wheel_bore: None,
            tolerance: Tolerance::STANDARD,
        }
    }
}

/// The two parts of a step drive, also known as a Geneva drive
///
/// Both stand on z = 0 the way they print, without supports unless `arm_width` is set. Turn the
/// whole drive over to have the arm above the wheel
#[derive(Clone, Debug)]
pub struct GenevaDrive {
    /// Turns around z. The arm lies on the bed, and the pin points up at -x, away from the wheel
    pub crank: Solid,
    /// Turns around z, with a hollow for the disk of the crank at -x
    pub wheel: Solid,
    /// Where the wheel goes, above the arm and beside the disk
    pub place: Placement,
    steps: usize,
}

/// A drive that turns a wheel by even steps and holds it still between them
///
/// The pin moves the wheel while it is in a slot, which is less than half of each turn. Then the
/// disk of the crank lies in a hollow of the wheel and holds it. All other sizes come from the
/// number of steps, the distance and the pin
///
/// [`JointError::NoHold`] says that the disk does not reach into the wheel, or lets go before the pin
/// is in its slot. A smaller `gap` or `wall`, a thicker pin or a larger drive helps
pub fn geneva_drive(spec: GenevaSpec) -> Result<GenevaDrive, JointError> {
    let (c, gap, wall) = (spec.clearance, spec.gap, spec.wall);
    if !(3..=24).contains(&spec.steps) {
        return Err(JointError::BadSize { name: "steps" });
    }
    size_from("clearance", c, JOINT_GAP)?;
    size_from("gap", gap, JOINT_GAP)?;
    size_from("wall", wall, JOINT_WALL)?;
    // the pin ends one gap before the far side of the wheel, and has to reach into it
    size_from("thickness", spec.thickness, gap + JOINT_WALL)?;
    size_from("arm thickness", spec.arm_thickness, JOINT_WALL)?;
    size_from("distance", spec.distance, 1.0)?;
    // flat pieces of a coarse curve would use up the gaps
    let fine = Tolerance {
        chord: spec.tolerance.chord.min(gap.min(c) / 4.0),
        step: spec.tolerance.step,
    };
    let half = PI / spec.steps as f64;
    let (d, r, slot) = (spec.distance, spec.pin / 2.0, spec.pin / 2.0 + c);
    let (reach, rim) = (spec.reach(), d * cos(half));
    // the end of a slot is as deep as the pin gets, and leaves a wall to the slots beside it and to
    // the axle
    let deep = d - reach - gap;
    let axle = match spec.wheel_bore {
        Some(bore) => {
            size_from("wheel bore", bore, 1.0)?;
            bore / 2.0
        }
        None => 0.0,
    };
    let beside = deep * sin(half) - JOINT_WALL / 2.0 - c;
    let most = 2.0 * beside.min(deep - JOINT_WALL - c).max(0.0);
    size_between("pin", spec.pin, 2.0 * JOINT_WALL, most)?;
    let bore_beside = |most: f64| size_between("wheel bore", 2.0 * axle, 0.0, 2.0 * most);
    bore_beside(deep - slot - JOINT_WALL)?;
    let disk = reach - slot - wall - gap;
    size_from("disk", disk, 2.0 * JOINT_WALL)?;
    bore_beside(d - disk - gap - JOINT_WALL)?;

    // the disk holds only if it reaches in past the rim, so that the ends of the hollow meet it when
    // the wheel turns
    overlap(disk - (d - rim), JOINT_HOLD)?;
    // it lacks what the rim of the wheel needs while the pin is in a slot, so on the side of the pin
    let relief = spec.relief(disk) + gap;
    // the disk lets go when its end passes the line between both axes, and by then the pin has to be
    // in the slot
    let last =
        acos((disk * disk + d * d - relief * relief) / (2.0 * disk * d)).max(FRAC_PI_2 - half);
    let away = (reach * reach + d * d - 2.0 * reach * d * cos(last)).sqrt();
    overlap(rim + r - away, JOINT_HOLD)?;
    // with all the play that the wheel has, the pin still has to meet the edge of its slot with its
    // side, which turns the wheel back, and not with its front, which jams
    overlap(slot - spec.stray(disk, relief), (r / 4.0).max(JOINT_HOLD))?;
    // the hole stays in the full part of the disk
    if let Some(bore) = spec.crank_bore {
        let most = 2.0 * (disk.min(d - relief) - JOINT_WALL);
        size_between("crank bore", bore, 1.0, most)?;
    }
    if let Some(width) = spec.arm_width {
        // the arm goes on around the hole
        let around = spec.crank_bore.map_or(0.0, |bore| bore + 2.0 * JOINT_WALL);
        size_from("arm width", width, spec.pin.max(around))?;
    }

    let round = RoundOptions {
        tolerance: fine,
        ..RoundOptions::default()
    };
    let mut wheel = cylinder(rim, spec.thickness, round)?;
    let (low, tall) = (v3(0.0, 0.0, -1.0), spec.thickness + 2.0);
    let hollow = cylinder(
        disk + gap,
        tall,
        RoundOptions {
            at: v3(-d, 0.0, -1.0),
            ..round
        },
    )?;
    let through = RoundOptions { at: low, ..round };
    // the slot is open beyond the rim
    let long = rim - deep + 2.0 * slot + 1.0;
    let track = Loop::rounded_rectangle(long, 2.0 * slot, slot, RectanglePosition::default())?
        .moved(Affine2::shift(-(deep - slot + long / 2.0), 0.0))?;
    let track = extrude(&Profile::new(track)?, tall, fine)?
        .moved(Affine::shift(low).then(Affine::turn_z(180.0 / spec.steps as f64)))?;
    for i in 0..spec.steps {
        let turn = Affine::turn_z(360.0 * i as f64 / spec.steps as f64);
        wheel = wheel.cut(&hollow.moved(turn)?)?.cut(&track.moved(turn)?)?;
    }
    if axle > 0.0 {
        wheel = wheel.cut(&cylinder(axle + JOINT_FACET, tall, through)?)?;
    }

    let floor = spec.arm_thickness;
    let on = |at| RoundOptions { at, ..round };
    let moon = cylinder(disk, gap + spec.thickness, on(v3(0.0, 0.0, floor)))?.cut(&cylinder(
        relief,
        gap + tall,
        on(v3(-d, 0.0, floor - 1.0)),
    )?)?;
    let arm = match spec.arm_width {
        Some(width) => Loop::rounded_rectangle(
            reach + width,
            width,
            width / 2.0,
            RectanglePosition::default(),
        )?
        .moved(Affine2::shift(-reach / 2.0, 0.0))?,
        None => arm_around(disk, r + 2.0, reach)?,
    };
    let crank = moon.union(&extrude(&Profile::new(arm)?, floor, fine)?)?;
    // from within the arm to one gap before the far side of the wheel, so that it stays clear of a
    // plate there
    let pin = cylinder(
        r,
        floor / 2.0 + spec.thickness,
        on(v3(-reach, 0.0, floor / 2.0)),
    )?;
    let mut crank = crank.union(&pin)?;
    if let Some(bore) = spec.crank_bore {
        crank = crank.cut(&cylinder(
            bore / 2.0 + JOINT_FACET,
            floor + gap + tall,
            through,
        )?)?;
    }
    Ok(GenevaDrive {
        crank,
        wheel,
        place: Placement::of_rigid(Affine::shift(v3(d, 0.0, floor + gap))),
        steps: spec.steps,
    })
}

/// The outline around the disk and the end of the arm, with both straight sides against the rounds
fn arm_around(disk: f64, boss: f64, reach: f64) -> Result<Loop, ShapeError> {
    let c = (disk - boss) / reach;
    let s = (1.0 - c * c).sqrt();
    let mut p = Path::start(v2(disk * c, -disk * s))?;
    p.arc_through(v2(disk, 0.0), v2(disk * c, disk * s))?
        .line_to(v2(boss * c - reach, boss * s))?
        .arc_through(v2(-boss - reach, 0.0), v2(boss * c - reach, -boss * s))?;
    p.close()
}

impl GenevaDrive {
    /// How far the wheel has turned around z, in degrees, once the crank has turned by `crank`
    /// degrees
    ///
    /// Both start at 0 as they are made, with the pin away from the wheel. A positive turn of the
    /// crank takes the wheel the other way, by 360 / steps for each whole turn
    pub fn wheel_turn(&self, crank: f64) -> f64 {
        let turns = (crank / 360.0).floor();
        let step = 360.0 / self.steps as f64;
        // the angle of the pin against the line from the crank to the wheel
        let angle = crank - 360.0 * turns - 180.0;
        let engaged = 90.0 - step / 2.0;
        let past = if angle <= -engaged {
            0.0
        } else if angle >= engaged {
            step
        } else {
            let reach = sin(PI / self.steps as f64);
            let (s, c) = sin_cos_degrees(angle);
            step / 2.0 + atan2(reach * s, 1.0 - reach * c) * 180.0 / PI
        };
        -(step * turns + past)
    }

    /// The drive in motion while the crank turns from one angle to another, in degrees, with the
    /// parts `crank` and `wheel`
    ///
    /// What is proven with it holds for that range and no farther. The wheel is back where it began
    /// after as many turns of the crank as it has steps, so with parts of your own that move along
    /// with the wheel it takes all of these. [`GenevaDrive::check`] is enough for the drive alone
    pub fn motion(&self, from: f64, to: f64) -> Result<Motion, MotionError> {
        let wheel = self.wheel.moved(self.place.map())?;
        let middle = self.place.map().origin.x;
        let [there, back] = [-middle, middle].map(|x| Affine::shift(v3(x, 0.0, 0.0)));
        // as close a look at each turn as at a single one
        let turns = ((to - from).abs() / 360.0).ceil().max(1.0) as u32;
        let path = PartPath::looked_at(turns, from, to, wheel.bounds(), |crank| {
            there
                .then(Affine::turn_z(self.wheel_turn(crank)))
                .then(back)
        })?;
        let turn = PartMove::Turn {
            around: Axis::default(),
            ratio: 1.0,
        };
        Motion::new(from, to)?
            .with_part("crank", self.crank.clone(), &[turn])?
            .with_path("wheel", wheel, path)
    }

    /// Proves that crank and wheel keep `gap` mm apart for a whole turn of the crank
    ///
    /// Every step of the wheel is the same, so more turns would show nothing new. That says nothing
    /// about parts beside the drive
    pub fn check(&self, gap: f64) -> Result<(), MotionError> {
        self.motion(0.0, 360.0)?.check_gap(gap)
    }

    /// Both parts in place, as an assembly that also knows how they print
    ///
    /// The names of the parts start with that of the drive, such as `counter-crank` and
    /// `counter-wheel`
    pub fn assembly(&self, name: &str) -> Result<Assembly, AssemblyError> {
        Assembly::new(name)?
            .with_child(Assembly::new(&format!("{name}-crank"))?.with_shape(self.crank.clone()))?
            .with_child(
                Assembly::new(&format!("{name}-wheel"))?
                    .with_shape(self.wheel.clone())
                    .with_placement(self.place),
            )
    }
}
