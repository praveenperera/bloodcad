//! Coverage of a verification over model inputs.

use feruscad_units::Quantity;

/// The allowed values of one input in a region.
#[derive(Clone, Debug, PartialEq)]
pub enum InputDomain {
    /// Inclusive whole-number bounds.
    Whole {
        /// First value.
        low: i64,
        /// Last value.
        high: i64,
    },
    /// Quantity bounds in the same units. The upper bound is inclusive.
    Continuous {
        /// Lower bound.
        low: Quantity,
        /// Whether the lower bound belongs to this region.
        includes_low: bool,
        /// Upper bound.
        high: Quantity,
    },
    /// The truth values allowed in this region.
    Truth(Vec<bool>),
    /// Cases of a closed enum.
    Choices(Vec<String>),
    /// Bounds on the length of a text, in characters.
    Text {
        /// Shortest text.
        low: usize,
        /// Longest text.
        high: usize,
    },
    /// A file held at its declared default.
    Fixed(String),
}

/// A product of input domains, in declaration order.
pub type Region = Vec<(String, InputDomain)>;

/// Values for one build, in declaration order and with units where needed.
pub type Assignment = Vec<(String, String)>;

/// What interval arithmetic could establish about a scalar condition or operation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GuardVerdict {
    /// Every value in the region satisfies the condition if evaluated.
    Holds,
    /// Every value in the region falsifies the condition if evaluated.
    Violates,
    /// The range crosses a limit, the expression may fail, or it cannot be bounded.
    Open,
}

/// An interval answer for a condition in the source.
#[derive(Clone, Debug)]
pub struct GuardBound {
    /// Line where the condition begins.
    pub line: usize,
    /// The condition or expression as written.
    pub condition: String,
    /// What holds over the entire region.
    pub verdict: GuardVerdict,
}

/// A reason from a concrete build or geometry check.
#[derive(Clone, Debug)]
pub struct PointProblem {
    /// Diagnostic code or requirement ID.
    pub code: String,
    /// Explanation at the concrete inputs.
    pub reason: String,
}

/// The outcome of checking one concrete assignment.
#[derive(Debug)]
pub enum PointCheck {
    /// The build and its requirements passed.
    Passed,
    /// The build or a requirement failed.
    Failed(Vec<PointProblem>),
    /// A limit or indeterminate check prevented a verdict.
    Open(Vec<PointProblem>),
}

/// A concrete build that failed or had no verdict.
#[derive(Debug)]
pub struct Witness {
    /// The inputs used for the build.
    pub inputs: Assignment,
    /// Reasons from the build and its checks.
    pub problems: Vec<PointProblem>,
}

/// The evidence attached to one region of input space.
#[derive(Debug)]
pub struct Coverage {
    /// The input domains of this region.
    pub region: Region,
    /// Successful concrete checks in this region.
    pub samples: usize,
    /// Symbolic bounds on the model's guards.
    pub guards: Vec<GuardBound>,
}

/// Coverage with a reason that checking could not finish.
#[derive(Debug)]
pub struct OpenRegion {
    /// The region and evidence collected so far.
    pub coverage: Coverage,
    /// Why the check is open.
    pub reason: String,
    /// Concrete checks that could not reach a verdict.
    pub undecided: Vec<Witness>,
}

/// Coverage with one or more concrete counterexamples.
#[derive(Debug)]
pub struct FailedRegion {
    /// The region and evidence collected so far.
    pub coverage: Coverage,
    /// Counterexamples in this region.
    pub counterexamples: Vec<Witness>,
    /// Concrete checks that could not reach a verdict.
    pub undecided: Vec<Witness>,
    /// Why sampling stopped early, if it did.
    pub stopped: Option<String>,
}

/// A partition of the declared input space.
#[derive(Debug, Default)]
pub struct RangeReport {
    /// Regions checked exhaustively.
    pub proven: Vec<Coverage>,
    /// Continuous regions with successful samples and no unresolved scalar guards.
    pub sampled: Vec<Coverage>,
    /// Regions with a concrete counterexample.
    pub failed: Vec<FailedRegion>,
    /// Regions for which checks could not finish.
    pub open: Vec<OpenRegion>,
    /// How many distinct assignments were built.
    pub builds: usize,
}

impl RangeReport {
    /// Whether the whole input space has been verified.
    pub fn all_proven(&self) -> bool {
        !self.proven.is_empty()
            && self.sampled.is_empty()
            && self.failed.is_empty()
            && self.open.is_empty()
    }
}
