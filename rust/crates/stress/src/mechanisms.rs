//! Assemblies and mechanisms, judged by places and shapes that are known from how they were made

mod boxes;
mod gears;
mod mated;
mod motions;
mod trees;

use mated::MateRun;
use motions::{ArmCase, KnobCase, RailCase, SledCase, SwingCase};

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
    pub const ALL: [Self; 19] = [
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
        }
    }
}
