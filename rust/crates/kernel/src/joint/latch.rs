//! A spring arm in front of a box, whose nose keeps a lid shut

mod arm;
mod change;
mod seat;

use std::f64::consts::PI;
use std::sync::Arc;

use super::shape::{boxed, held, shifted, slide_in};
use super::size::{
    JOINT_GAP, JOINT_OPEN, JOINT_SLANT, JOINT_WALL, angle_between, joined, size_between, size_from,
};
use super::spring::{Spring, SpringShape, bent};
use super::{Gives, Joint, JointError, JointForced, JointHalf};
use crate::placement::Placement;
use crate::plane::Direction;
use crate::solid::Solid;
use crate::trig::tan;
use crate::vector::v3;
use seat::SeatedLatch;

pub(super) use arm::Arm;
pub use change::LatchChange;
pub(super) use seat::Latched;

/// The sizes of a latch and of the lid that it holds
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SnapLatchSizes {
    /// From where the arm leaves the wall to its nose
    pub length: f64,
    /// How thick the arm is in the direction in which it bends
    pub thickness: f64,
    /// From the bed to the top of the shut lid
    pub height: f64,
    /// How thick the lid is at its edge
    pub lid: f64,
    /// How far the nose reaches over the lid
    pub grip: f64,
}

/// What the data sheet of a filament says about a part that springs
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpringMaterial {
    /// The share by which the material may stretch each time. 0.02 is 2 percent
    pub allowed_strain: f64,
    /// How stiff the material is: its Young's modulus in MPa, which are N per mm²
    pub modulus: f64,
}

/// A spring arm in front of a box, whose nose reaches over the edge of a flat lid
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SnapLatchSpec {
    /// From where the arm leaves the wall to its nose
    pub length: f64,
    /// How thick the arm is in the direction in which it bends
    pub thickness: f64,
    /// From the bed to the top of the shut lid
    pub height: f64,
    /// How thick the lid is at its edge
    pub lid: f64,
    /// How far the nose reaches over the lid
    pub grip: f64,
    /// The share by which the material may stretch each time, from its data sheet. 0.02 is 2 percent
    pub allowed_strain: f64,
    /// How stiff the material is, from its data sheet: its Young's modulus in MPa, which are N per
    /// mm²
    pub modulus: f64,
    /// The gap between the nose and the shut lid, and how far the nose clears the lid on its way
    pub clearance: f64,
    /// The gap between the arm and the wall. Both print at once, so it has to stay open
    pub gap: f64,
    /// How long the nose is along the arm
    pub nose: f64,
    /// The slope of the nose under a lid that comes down, in degrees against its way
    pub lead: f64,
    /// How far the end of the arm goes on past the nose and away from the box, so that a finger fits
    /// behind it
    pub tab: f64,
    /// The least force in N at the end of the tab that opens it. A softer arm opens on its own when
    /// something catches on it
    pub least_force: f64,
    /// The most force in N that opens it, which a finger has to give right behind the nose
    pub most_force: f64,
}

impl SnapLatchSpec {
    /// A nose of 6 mm with a slope of 45 degrees, a tab of 8 mm, a gap of 0.2 mm over the lid and
    /// one of 0.4 mm beside the wall, and 1 to 10 N to open it
    pub fn new(sizes: SnapLatchSizes, material: SpringMaterial) -> Self {
        Self {
            length: sizes.length,
            thickness: sizes.thickness,
            height: sizes.height,
            lid: sizes.lid,
            grip: sizes.grip,
            allowed_strain: material.allowed_strain,
            modulus: material.modulus,
            clearance: 0.2,
            gap: 0.4,
            nose: 6.0,
            lead: 45.0,
            tab: 8.0,
            least_force: 1.0,
            most_force: 10.0,
        }
    }

    /// Where the arm ends
    fn end(&self) -> f64 {
        self.length + self.nose + self.tab
    }

    /// How far the nose has to go out of the way
    fn out(&self) -> f64 {
        self.grip + self.clearance
    }
}

/// A latch for the front wall of your own box, from [`snap_latch`]
///
/// The arm is drawn in place: the box stands on z = 0 behind y = 0, the outer face of its front wall,
/// and the arm runs along +x from x = 0. The edge of the shut lid is above that face
#[derive(Clone, Debug)]
pub struct SnapLatch {
    /// The arm with its foot, which reaches 0.4 mm into your wall. The foot goes on for 2 thicknesses
    /// toward -x
    pub arm: Solid,
    /// The arm as far out as the lid needs it, pulled at the end of its tab
    pub pulled: Solid,
    /// Arm and lid with a piece of wall, to check or to print as a trial. [`Joint::bend`] is how
    /// much the arm stretches
    pub joint: Joint,
    /// What it takes at the nose to pull the arm out of the way of the lid, in N
    pub force: f64,
    /// What it takes at the end of the tab, in N. A finger that pulls between the two needs a force
    /// between both
    pub tab_force: f64,
    /// How hard the lid can push up before the arm twists out of its way, in N. It is a careful
    /// estimate
    pub hold: f64,
    /// How far the end of the tab swings out when a finger pulls there. Leave that much room in front
    /// of it
    pub swing: f64,
    proof: SeatedLatch,
}

impl SnapLatch {
    /// The sizes and limits that it was made with
    pub fn spec(&self) -> SnapLatchSpec {
        self.proof.shape.spec
    }
}

/// Shear is this much softer than pull in plastics, whose Poisson's ratio is about 0.35
const SHEAR: f64 = 2.7;
/// How far an edge may reach out level without support
const LEDGE: f64 = 1.0;
/// How far the foot of the arm reaches into the wall, and how far it ends below the rim, on which the
/// lid may rest
const INTO: f64 = 0.4;
/// How much of the foot has to be on the wall, as a share. An edge of the box may be beveled there
const ROOTED: f64 = 0.8;

/// A latch that is opened often, for a box with a flat lid on any hinge
///
/// The lid pushes the nose aside as it comes down, and the arm springs back over it. The underside of
/// the nose is flat, so shaking does not open it. A finger behind the tab pulls the arm away from the
/// box. The arm stands on the bed beside the wall and bends sideways, so its layers run along it, and
/// the lid prints flat, in one piece with the box or on its own. [`Joint::with_latch`] adds it to a
/// hinge and checks both together
///
/// Strain and force are those of a straight beam, as in [`snap_fit`](super::snap_fit). The wall is
/// taken as stiff
pub fn snap_latch(spec: SnapLatchSpec) -> Result<SnapLatch, JointError> {
    let (t, c, gap) = (spec.thickness, spec.clearance, spec.gap);
    let (long, high) = (spec.length, spec.height);
    size_from("clearance", c, JOINT_GAP)?;
    size_from("gap", gap, JOINT_OPEN.max(c))?;
    size_from("thickness", t, JOINT_WALL)?;
    size_from("lid", spec.lid, JOINT_WALL)?;
    size_from("nose", spec.nose, 2.0 * JOINT_WALL)?;
    size_from("tab", spec.tab, 3.0)?;
    angle_between("lead", spec.lead, 10.0, 60.0)?;
    // a slope of 45 degrees that keeps the gap to the edge of the lid leaves this much more of the
    // nose level
    let slack = c * (JOINT_SLANT - 1.0);
    size_between("grip", spec.grip, 0.0, LEDGE - slack)?;
    joined(spec.grip)?;
    let under = high + c;
    let top = under + JOINT_WALL / 2.0 + (spec.grip + gap) / tan(spec.lead * PI / 180.0);
    // the wall ends below the lid, and still has to hold half of the arm
    size_from("height", high, top - high + 2.0 * (spec.lid + c + INTO))?;
    let rim = high - spec.lid - c;
    // a shorter arm does not bend like a beam
    size_from("length", long, 3.0 * t)?;
    let is_stiffness = spec.modulus > 0.0 && spec.modulus <= 1e6;
    if !is_stiffness {
        return Err(JointError::BadSize { name: "modulus" });
    }
    let is_range =
        spec.least_force >= 0.0 && spec.least_force < spec.most_force && spec.most_force <= 1e6;
    if !is_range {
        return Err(JointError::BadSize { name: "force" });
    }
    let out = spec.out();
    let strain = 1.5 * t * out / (long * long);
    let bend = bent(out, strain, spec.allowed_strain)?;
    let force = spec.modulus * top * t * t * t * out / (4.0 * long * long * long);
    // the same beam pushed farther out has to give way by the same at the nose
    let tab_force = force * 2.0 * long / (3.0 * (long + spec.nose + spec.tab) - long);
    for f in [tab_force, force] {
        if !(spec.least_force..=spec.most_force).contains(&f) {
            return Err(JointError::WrongForce {
                force: f,
                least: spec.least_force,
                most: spec.most_force,
            });
        }
    }
    // the lid pushes up beside the middle of the arm, and that turns the nose out by its grip
    let aside = spec.grip / 2.0 + gap + t / 2.0;
    let hold = spec.grip * spec.modulus * t * t * t / (3.0 * SHEAR * aside * long);

    let end = spec.end();
    let shape = Arm::new(spec, top, rim - INTO, slack)?;
    let (arm, pulled) = (shape.with_nose(0.0, end)?, shape.with_nose(out, end)?);

    let foot = 2.0 * t;
    let (deep, wide) = (INTO + 8.0, foot + long + spec.nose + 2.0);
    let wall = boxed(v3(wide, deep, rim), v3(-foot, 0.0, 0.0))?;
    let lid = boxed(v3(wide, deep, spec.lid), v3(-foot, 0.0, 0.0))?;
    let place = shifted(0.0, 0.0, high - spec.lid);
    let still = Joint::of(wall.union(&arm)?, lid, place, c);
    let z = Direction::Z;
    let joint = Joint {
        bend: Some(bend),
        way_in: vec![slide_in(place, z.reversed(), top - rim + 1.0)],
        gives: Gives::Springs {
            forced: JointForced {
                first: Arc::new(wall.union(&pulled)?),
                second: Arc::clone(&still.second),
            },
            spring: Spring {
                half: JointHalf::First,
                shape: SpringShape::Arm(Box::new(shape.clone())),
            },
        },
        holds: held([z, z.reversed()], c + 0.05),
        ..still
    };
    // the way of the end of a beam that is pushed there until it gives way by `out` at the nose
    let swing = 2.0 * out * end * end * end / (long * long * (3.0 * end - long));
    let proof = SeatedLatch {
        shape,
        place: Placement::STILL,
        arm: arm.clone(),
        root: boxed(v3(foot, INTO, rim - INTO), v3(-foot, 0.0, 0.0))?,
        tip: v3(long + spec.nose / 2.0, spec.grip, under),
        out: Direction::Y.reversed(),
    };
    Ok(SnapLatch {
        arm,
        pulled,
        joint,
        force,
        tab_force,
        hold,
        swing,
        proof,
    })
}

#[cfg(test)]
mod tests {
    use super::super::shape::boxed;
    use super::*;
    use crate::affine::Affine;
    use crate::joint::{HingeSizes, HingeSpec, print_in_place_hinge};
    use crate::vector::v3;

    #[test]
    fn an_arm_that_the_lid_pushes_reaches_a_hook_that_one_pulled_by_a_finger_does_not() {
        let sizes = SnapLatchSizes {
            length: 26.0,
            thickness: 1.6,
            height: 9.4,
            lid: 2.0,
            grip: 0.9,
        };
        let material = SpringMaterial {
            allowed_strain: 0.02,
            modulus: 2400.0,
        };
        let latch = snap_latch(SnapLatchSpec {
            tab: 30.0,
            least_force: 0.0,
            ..SnapLatchSpec::new(sizes, material)
        })
        .unwrap();
        let hinge = print_in_place_hinge(HingeSpec {
            wall: 2.2,
            knuckles: 5,
            clearance: 0.3,
            ..HingeSpec::new(HingeSizes {
                length: 92.0,
                pin: 8.0,
                leaf: 12.0,
                thickness: 2.0,
            })
        })
        .unwrap();
        // the bar in front of the arm, which hangs on the lid, 1.5 degrees before it is shut
        let t = hinge.travel().unwrap();
        let ajar = t.at(t.to).inverse().then(t.at(178.5));
        let hook = boxed(v3(16.0, 0.5, 1.0), v3(70.0, -102.68, 1.0))
            .unwrap()
            .moved(ajar.map())
            .unwrap();
        let there = Affine::shift(v3(12.0, -69.0, 3.0));
        let gap = |pushed_at: f64| {
            let arm = latch.proof.shape.with_nose(1.1, pushed_at).unwrap();
            arm.moved(there).unwrap().gap_to(&hook).unwrap()
        };
        assert_eq!(gap(26.0), None);
        assert!(gap(62.0).unwrap() > 0.2);
    }
}
