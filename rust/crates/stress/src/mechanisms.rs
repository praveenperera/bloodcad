//! Assemblies and mechanisms, judged by places and shapes that are known from how they were made

mod boxes;
mod gears;
mod joints;
mod mated;
mod motions;
mod trees;

pub use joints::JointKind;
use joints::LeanCase;

use mated::MateRun;
use motions::{
    ArmCase, DentCase, GapCase, HubCase, JoinCase, KnobCase, RailCase, SledCase, StackCase,
    StillCase, SwingCase,
};

/// A family of mechanisms
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mechanism {
    /// Parts that hang on each other one after the other, by mates of all kinds
    Chains,
    /// Parts that hold each other in any order and direction
    Loops,
    /// A crank, a rod and a rocker on a frame
    Linkages,
    /// Chains with one mate that contradicts the others
    Torn,
    /// Boxes in a tree, on their way to the printer and close to each other
    Trees,
    /// Planes and axes of a leaning plate with a bore
    Axes,
    /// Gears and rings of all sizes, some of which cannot exist
    Gears,
    /// Two gears side by side, or one in a ring
    Meshes,
    /// A gear beside a rack
    Racks,
    /// Two gears whose axes meet
    Bevels,
    /// A worm and its wheel, whole and in halves
    Worms,
    /// A sun, planets and their ring
    Trains,
    /// Planetary sets that print together
    Sets,
    /// A crank that moves a wheel by steps
    Steps,
    /// A block with thin fins on a long floor with thin walls
    Rails,
    /// An arm that turns over a floor with thin posts
    Arms,
    /// Two boxes that turn and slide in any way
    Swings,
    /// A sled on thin feet that goes over thin ribs
    Sleds,
    /// A round knob with a key in a hole with thin posts around it
    Knobs,
    /// Two boxes that stand still or move alike, in each other in every way
    Stills,
    /// A box that passes others with about the gap that is asked for
    Gaps,
    /// Loose parts that hold each other and slide over ribs and holes
    Stacks,
    /// A loose wheel on a turning pin with a flat
    Hubs,
    /// A pin that goes into the tip of a dent or the bottom of a groove
    Dents,
    /// Joined parts that move alike, or not quite
    Joins,
    /// Ball joints with parts of their own on both halves
    Leans,
    /// Joints of random sizes
    Joints(JointKind),
    /// The proofs of such joints, as they are and with a bar or a cut of their own
    Checked(JointKind),
}

/// What came out of one case
#[derive(Clone, Debug, Default)]
pub struct MechanismVerdict {
    /// Why the engine gave no result, where it may
    pub refused: Option<String>,
    /// How many things were compared with the truth
    pub compared: usize,
    /// What is wrong
    pub faults: Vec<String>,
}

impl MechanismVerdict {
    /// Compares a thing with the truth
    fn check(&mut self, holds: bool, fault: impl FnOnce() -> String) {
        self.compared += 1;
        if !holds {
            self.faults.push(fault());
        }
    }
}

impl Mechanism {
    /// Every family
    pub const ALL: [Self; 46] = [
        Self::Chains,
        Self::Loops,
        Self::Linkages,
        Self::Torn,
        Self::Trees,
        Self::Axes,
        Self::Gears,
        Self::Meshes,
        Self::Racks,
        Self::Bevels,
        Self::Worms,
        Self::Trains,
        Self::Sets,
        Self::Steps,
        Self::Rails,
        Self::Arms,
        Self::Swings,
        Self::Sleds,
        Self::Knobs,
        Self::Stills,
        Self::Gaps,
        Self::Stacks,
        Self::Hubs,
        Self::Dents,
        Self::Joins,
        Self::Leans,
        Self::Joints(JointKind::Hinges),
        Self::Joints(JointKind::Flaps),
        Self::Joints(JointKind::Lids),
        Self::Joints(JointKind::Hooks),
        Self::Joints(JointKind::Slides),
        Self::Joints(JointKind::Balls),
        Self::Joints(JointKind::Lugs),
        Self::Joints(JointKind::Jars),
        Self::Joints(JointKind::Pockets),
        Self::Joints(JointKind::Latches),
        Self::Checked(JointKind::Hinges),
        Self::Checked(JointKind::Flaps),
        Self::Checked(JointKind::Lids),
        Self::Checked(JointKind::Hooks),
        Self::Checked(JointKind::Slides),
        Self::Checked(JointKind::Balls),
        Self::Checked(JointKind::Lugs),
        Self::Checked(JointKind::Jars),
        Self::Checked(JointKind::Pockets),
        Self::Checked(JointKind::Latches),
    ];

    /// The name on the command line
    pub fn name(self) -> &'static str {
        match self {
            Self::Chains => "chains",
            Self::Loops => "loops",
            Self::Linkages => "linkages",
            Self::Torn => "torn",
            Self::Trees => "trees",
            Self::Axes => "axes",
            Self::Gears => "gears",
            Self::Meshes => "meshes",
            Self::Racks => "racks",
            Self::Bevels => "bevels",
            Self::Worms => "worms",
            Self::Trains => "trains",
            Self::Sets => "sets",
            Self::Steps => "steps",
            Self::Rails => "rails",
            Self::Arms => "arms",
            Self::Swings => "swings",
            Self::Sleds => "sleds",
            Self::Knobs => "knobs",
            Self::Stills => "stills",
            Self::Gaps => "gaps",
            Self::Stacks => "stacks",
            Self::Hubs => "hubs",
            Self::Dents => "dents",
            Self::Joins => "joins",
            Self::Leans => "leans",
            Self::Joints(kind) => kind.name(),
            Self::Checked(kind) => kind.checked_name(),
        }
    }

    /// Makes the mechanism of a seed and compares it with the truth
    pub fn judge(self, seed: u64) -> MechanismVerdict {
        match self {
            Self::Chains => MateRun::chain(seed).judge(),
            Self::Loops => MateRun::ring(seed).judge(),
            Self::Linkages => MateRun::linkage(seed).judge(),
            Self::Torn => MateRun::torn(seed).judge(),
            Self::Trees => trees::judge_tree(seed),
            Self::Axes => trees::judge_axes(seed),
            Self::Gears => gears::judge_gear(seed),
            Self::Meshes => gears::judge_mesh(seed),
            Self::Racks => gears::judge_rack(seed),
            Self::Bevels => gears::judge_bevel(seed),
            Self::Worms => gears::judge_worm(seed),
            Self::Trains => gears::judge_train(seed),
            Self::Sets => gears::judge_set(seed),
            Self::Steps => gears::judge_steps(seed),
            Self::Rails => RailCase::new(seed).judge(),
            Self::Arms => ArmCase::new(seed).judge(),
            Self::Swings => SwingCase::new(seed).judge(),
            Self::Sleds => SledCase::new(seed).judge(),
            Self::Knobs => KnobCase::new(seed).judge(),
            Self::Stills => StillCase::new(seed).judge(),
            Self::Gaps => GapCase::new(seed).judge(),
            Self::Stacks => StackCase::new(seed).judge(),
            Self::Hubs => HubCase::new(seed).judge(),
            Self::Dents => DentCase::new(seed).judge(),
            Self::Joins => JoinCase::new(seed).judge(),
            Self::Leans => match LeanCase::new(seed) {
                Ok(c) => c.judge(),
                Err(e) => MechanismVerdict {
                    faults: vec![e],
                    ..MechanismVerdict::default()
                },
            },
            Self::Joints(kind) => joints::judge_joint(kind, seed),
            Self::Checked(kind) => joints::judge_checked(kind, seed),
        }
    }

    /// A line for a seed that changes with any bit of the result
    pub fn digest(self, seed: u64) -> String {
        match self {
            Self::Chains => MateRun::chain(seed).digest(),
            Self::Loops => MateRun::ring(seed).digest(),
            Self::Linkages => MateRun::linkage(seed).digest(),
            Self::Torn => MateRun::torn(seed).digest(),
            Self::Trees => trees::digest_tree(seed),
            Self::Axes => trees::digest_axes(seed),
            Self::Gears => gears::digest_gear(seed),
            Self::Meshes => gears::digest_mesh(seed),
            Self::Racks => gears::digest_rack(seed),
            Self::Bevels => gears::digest_bevel(seed),
            Self::Worms => gears::digest_worm(seed),
            Self::Trains => gears::digest_train(seed),
            Self::Sets => gears::digest_set(seed),
            Self::Steps => gears::digest_steps(seed),
            Self::Rails => RailCase::new(seed).digest(),
            Self::Arms => ArmCase::new(seed).digest(),
            Self::Swings => SwingCase::new(seed).digest(),
            Self::Sleds => SledCase::new(seed).digest(),
            Self::Knobs => KnobCase::new(seed).digest(),
            Self::Stills => StillCase::new(seed).digest(),
            Self::Gaps => GapCase::new(seed).digest(),
            Self::Stacks => StackCase::new(seed).digest(),
            Self::Hubs => HubCase::new(seed).digest(),
            Self::Dents => DentCase::new(seed).digest(),
            Self::Joins => JoinCase::new(seed).digest(),
            Self::Leans => LeanCase::new(seed).map_or_else(|e| e, |c| c.digest()),
            Self::Joints(kind) => joints::digest_joint(kind, seed),
            Self::Checked(kind) => joints::digest_checked(kind, seed),
        }
    }
}
