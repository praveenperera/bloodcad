//! Assemblies and mechanisms, judged by places and shapes that are known from how they were made

mod boxes;
mod mated;
mod trees;

use mated::MateRun;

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
    pub const ALL: [Self; 6] = [
        Self::Chains,
        Self::Loops,
        Self::Linkages,
        Self::Torn,
        Self::Trees,
        Self::Axes,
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
        }
    }
}
