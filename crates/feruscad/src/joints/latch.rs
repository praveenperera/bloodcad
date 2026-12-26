//! A spring latch for a hinged lid

use feruscad_kernel as kernel;
use feruscad_units::{Angle, Force, Length, Pressure};

use super::JointPair;
use crate::digest::{Digested, Digester};
use crate::fault::{Fault, Result};
use crate::name::Name;
use crate::part::Part;
use crate::report::{Answer, AnswerKey, Basis, Limits, Subject, Verdict};
use crate::require::Requirement;
use crate::solid::Solid;
use crate::text::tidy;

/// The sizes that a latch has to be given, and those of the lid that it holds
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SnapLatchSizes {
    /// From where the arm leaves the wall to its nose
    pub length: Length,
    /// How thick the arm is in the direction in which it bends
    pub thickness: Length,
    /// From the bed to the top of the shut lid
    pub height: Length,
    /// How thick the lid is at its edge
    pub lid: Length,
    /// How far the nose reaches over the lid
    pub grip: Length,
}

/// What the data sheet of a filament says about a part that springs
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpringMaterial {
    /// The share by which the material may stretch each time. 0.02 is 2 percent
    pub allowed_strain: f64,
    /// How stiff the material is: its Young's modulus
    pub modulus: Pressure,
}

/// A spring arm in front of a box, whose nose reaches over the edge of a flat lid
///
/// The lid pushes the nose aside as it comes down, and the arm springs back over it. A finger behind
/// the tab pulls it away again. The arm stands on the bed beside the wall and bends sideways, so its
/// layers run along it. [`JointPair::with_latch`] adds it to a hinge and checks both together
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SnapLatchOptions {
    /// Those that you have to give
    pub sizes: SnapLatchSizes,
    /// What it is printed from
    pub material: SpringMaterial,
    /// The gap between the nose and the shut lid, and how far the nose clears the lid on its way
    pub clearance: Length,
    /// The gap between the arm and the wall, 0.2 mm or more, as both print at once
    pub gap: Length,
    /// How long the nose is along the arm
    pub nose: Length,
    /// The slope of the nose under a lid that comes down, against its way
    pub lead: Angle,
    /// How far the end of the arm goes on past the nose and away from the box, so that a finger fits
    /// behind it
    pub tab: Length,
    /// The least force at the end of the tab that opens it. A softer arm opens on its own when
    /// something catches on it
    pub least_force: Force,
    /// The most force that opens it, which a finger has to give right behind the nose
    pub most_force: Force,
}

/// A latch for the front wall of your own box
///
/// The arm is drawn in place: the box stands on z = 0 behind y = 0, the outer face of its front wall,
/// and the arm runs along x from x = 0. The edge of the shut lid is above that face
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct SnapLatch {
    /// The arm with its foot, which reaches 0.4 mm into your wall. The foot goes on for 2 thicknesses
    /// toward -x
    pub arm: Solid,
    /// The arm as far out as the lid needs it, pulled at the end of its tab
    pub pulled: Solid,
    /// Arm and lid with a piece of wall, to check or to print as a trial. Its
    /// [`bend`](JointPair::bend) tells how far the nose goes aside
    pub joint: JointPair,
    /// What it takes at the nose to pull the arm out of the way of the lid. A finger that pulls
    /// between nose and tab needs a force between this and `tab_force`
    pub force: Force,
    /// What it takes at the end of the tab
    pub tab_force: Force,
    /// How hard the lid can push up before the arm twists out of its way. It is a careful estimate
    /// for a solid part of the given stiffness, and no promise about a print
    pub hold: Force,
    /// How far the end of the tab swings out when a finger pulls there. Leave that much room in front
    /// of it
    pub swing: Length,
    /// The least and the most force that may open it
    limits: [Force; 2],
    pub(super) made: kernel::SnapLatch,
}

/// The forces of a latch that a part has
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct LatchRule {
    pub(crate) part: Name,
    /// The least and the most force at the tab
    limits: [Force; 2],
    tab: Force,
    nose: Force,
    hold: Force,
}

impl SnapLatch {
    /// Says in the report of a design what it takes to open this latch of a part
    ///
    /// [`SnapLatchOptions::make`] refuses one that takes less or more than its limits, so the answer
    /// holds. It is for the person who reads it, and says nothing about the lid:
    /// [`JointPair::check`] proves that the latch holds that
    pub fn in_part(&self, part: &Part) -> Requirement {
        Requirement::of_latch(LatchRule {
            part: part.name().clone(),
            limits: self.limits,
            tab: Force::newtons(self.made.tab_force),
            nose: Force::newtons(self.made.force),
            hold: Force::newtons(self.made.hold),
        })
    }
}

impl Digested for LatchRule {
    fn digest_into(&self, d: &mut Digester) {
        let Self {
            part,
            limits,
            tab,
            nose,
            hold,
        } = self;
        d.all(&[part, limits, tab, nose, hold]);
    }
}

impl LatchRule {
    pub(crate) fn key(&self) -> AnswerKey {
        AnswerKey {
            subject: Subject::Latch,
            parts: vec![self.part.clone()],
            detail: None,
        }
    }

    pub(crate) fn answer(&self) -> Answer {
        let [least, most] = self.limits;
        let is_right = (least..=most).contains(&self.tab);
        let verdict = if is_right {
            Verdict::Holds(Basis::Proof)
        } else {
            Verdict::Fails(Basis::Proof)
        };
        let newtons = |x: Force| Force::newtons(tidy((x.in_newtons() * 10.0).round() / 10.0));
        let text = format!(
            "at the end of its tab opens it, and {} at its nose. The lid may push up with {}",
            newtons(self.nose),
            newtons(self.hold)
        );
        self.key().apply(Answer {
            measured: Some(Force::newtons(tidy(self.tab.in_newtons())).into()),
            limits: Some(Limits::Between(least.into(), most.into())),
            assumptions: vec![
                "the arm is a solid beam of the given stiffness, and the part has it as it was made".into(),
            ],
            ..Answer::new(Subject::Latch, verdict, text)
        })
    }
}

impl SnapLatchOptions {
    /// A nose of 6 mm with a slope of 45 degrees, a tab of 8 mm, a gap of 0.2 mm over the lid and one
    /// of 0.4 mm beside the wall, and 1 to 10 N to open it
    pub fn new(sizes: SnapLatchSizes, material: SpringMaterial) -> Self {
        Self {
            sizes,
            material,
            clearance: Length::mm(0.2),
            gap: Length::mm(0.4),
            nose: Length::mm(6.0),
            lead: Angle::degrees(45.0),
            tab: Length::mm(8.0),
            least_force: Force::newtons(1.0),
            most_force: Force::newtons(10.0),
        }
    }

    /// Makes the latch
    pub fn make(&self) -> Result<SnapLatch> {
        let kind = "snap latch";
        let made = kernel::snap_latch(kernel::SnapLatchSpec {
            length: self.sizes.length.in_mm(),
            thickness: self.sizes.thickness.in_mm(),
            height: self.sizes.height.in_mm(),
            lid: self.sizes.lid.in_mm(),
            grip: self.sizes.grip.in_mm(),
            allowed_strain: self.material.allowed_strain,
            modulus: self.material.modulus.in_mpa(),
            clearance: self.clearance.in_mm(),
            gap: self.gap.in_mm(),
            nose: self.nose.in_mm(),
            lead: self.lead.in_degrees(),
            tab: self.tab.in_mm(),
            least_force: self.least_force.in_newtons(),
            most_force: self.most_force.in_newtons(),
        });
        let made = made.map_err(|e| Fault::of_joint(kind, e))?;
        Ok(SnapLatch {
            arm: Solid::from_kernel(made.arm.clone()),
            pulled: Solid::from_kernel(made.pulled.clone()),
            joint: JointPair {
                kind,
                made: made.joint.clone(),
            },
            force: Force::newtons(made.force),
            tab_force: Force::newtons(made.tab_force),
            hold: Force::newtons(made.hold),
            swing: Length::mm(made.swing),
            limits: [self.least_force, self.most_force],
            made,
        })
    }
}
