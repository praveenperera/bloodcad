//! What came of a question

use std::fmt;
use std::sync::Arc;

use bloodcad_kernel::V3;
use bloodcad_units::{Force, Length};

use crate::decide::{Findings, Range, Safety, Verdict, decide};
use crate::evidence::Temperature;
use crate::gap::Gap;
use crate::limit::Limit;
use crate::profile::{Profile, ProfileKind};
use crate::question::{Lasts, Lines, Question, Stacked};

/// What gives first at a place
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Weakness {
    /// The plastic itself
    Plastic,
    /// One layer comes off the next
    Layers,
    /// The lines of the walls come apart side by side
    Walls,
}

impl fmt::Display for Weakness {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Plastic => "the plastic itself",
            Self::Layers => "between the layers",
            Self::Walls => "between the lines of the walls",
        })
    }
}

/// The place that is nearest to its limit
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Weakest {
    /// Where, in the coordinates of the solid, in mm
    pub at: V3,
    /// What gives there
    pub what: Weakness,
    /// The stress there under the load, without the safety, in MPa
    pub stress: Range,
    /// The share of the careful end of the limit that it uses, with the safety. Up to 1 holds
    pub uses: Range,
}

/// Something that an answer takes for granted
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum Assumption {
    /// The safety that counts, and whether somebody asked for it
    Safety {
        /// The factor
        times: Safety,
        /// Whether it is the usual one
        is_usual: bool,
    },
    /// The safety counts for what breaks, and not for how far the part moves
    MovesWithoutSafety,
    /// The filament is a mixture of several makers
    Generic(String),
    /// The numbers of the filament are the user's own
    UsersNumbers,
    /// Each layer has its lines across the one below
    CrossedLines,
    /// All lines run one way, so the limit of layers counts in every direction
    LinesOneWay,
    /// Nobody said which way is up, so the worst of x, y and z counts
    WorstStacking,
    /// How long the load stays, and how warm the part gets
    Service(Lasts, Temperature),
    /// The filling carries nothing
    HollowInside {
        /// The number of walls
        walls: u32,
        /// The share of the inside that is plastic
        filled: f64,
    },
    /// The plastic is as stiff across the layers as along them, and springs back
    Elastic,
    /// It is printed as well as the bars that were tested, and does not get much colder
    PrintedLikeTheBars,
    /// Nobody has printed a part and broken it to test this model
    NothingBroken,
}

impl fmt::Display for Assumption {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Safety { times, is_usual } => {
                write!(f, "safety {}", times.times())?;
                f.write_str(if *is_usual { " as usual" } else { "" })
            }
            Self::MovesWithoutSafety => {
                f.write_str("the safety is for what breaks, and not for how far the part moves")
            }
            Self::Generic(name) => write!(
                f,
                "{name} is a mixture of several makers, and no filament that anybody sells"
            ),
            Self::UsersNumbers => f.write_str("the numbers of the filament are your own"),
            Self::CrossedLines => f.write_str("each layer has its lines across the one below"),
            Self::LinesOneWay => f.write_str(
                "all lines run one way, so the limit of layers counts in every direction",
            ),
            Self::WorstStacking => {
                f.write_str("nobody said which way is up, so the worst of x, y and z counts")
            }
            Self::Service(lasts, warmest) => {
                write!(
                    f,
                    "the load stays for {lasts}, and the part gets no warmer than {warmest}"
                )
            }
            Self::HollowInside { walls, filled } => write!(
                f,
                "{walls} walls carry everything, and the filling of {:.0}% nothing",
                filled * 100.0
            ),
            Self::Elastic => f.write_str(
                "the plastic springs back, and is as stiff across the layers as along them",
            ),
            Self::PrintedLikeTheBars => {
                f.write_str("it is printed as well as the bars that were tested, and gets no colder than they were")
            }
            Self::NothingBroken => {
                f.write_str("nobody has printed parts and broken them to test this model")
            }
        }
    }
}

/// The answer to a question, which only this crate makes
#[derive(Clone, Debug)]
pub struct Answer {
    verdict: Verdict,
    findings: Findings,
    profile: Arc<Profile>,
    safety: Safety,
    weakest: Option<Weakest>,
    moves: Option<Range>,
    takes: Option<f64>,
    limits: Vec<Limit>,
    assumptions: Vec<Assumption>,
    gaps: Vec<Gap>,
}

/// The numbers of an answer. The verdict is not among them, as it follows from the findings
#[derive(Clone, Debug, Default)]
pub(crate) struct Numbers {
    pub(crate) weakest: Option<Weakest>,
    /// In mm
    pub(crate) moves: Option<Range>,
    /// In N
    pub(crate) takes: Option<f64>,
    pub(crate) limits: Vec<Limit>,
    pub(crate) gaps: Vec<Gap>,
}

impl Answer {
    pub(crate) fn new(q: &Question, findings: Findings, numbers: Numbers) -> Self {
        let mut assumptions = Vec::new();
        // these two come first, so that nobody takes the numbers for those of a maker
        match q.profile().kind() {
            ProfileKind::Published(_) => {}
            ProfileKind::Users(_) => assumptions.push(Assumption::UsersNumbers),
            ProfileKind::Generic(name) => assumptions.push(Assumption::Generic(name.clone())),
        }
        assumptions.push(Assumption::Safety {
            times: q.safety(),
            is_usual: q.safety() == Safety::USUAL,
        });
        if q.most_move().is_some() {
            assumptions.push(Assumption::MovesWithoutSafety);
        }
        let service = q.service();
        assumptions.push(Assumption::Service(service.lasts, service.warmest));
        let print = q.print();
        assumptions.push(match print.lines {
            Lines::Crossed => Assumption::CrossedLines,
            Lines::OneWay => Assumption::LinesOneWay,
        });
        if print.stacked == Stacked::Unknown {
            assumptions.push(Assumption::WorstStacking);
        }
        if print.filled < 1.0 {
            assumptions.push(Assumption::HollowInside {
                walls: print.walls,
                filled: print.filled,
            });
        }
        assumptions.extend([
            Assumption::Elastic,
            Assumption::PrintedLikeTheBars,
            Assumption::NothingBroken,
        ]);
        // a gap beside it would mean that something was overlooked
        let verdict = match decide(findings) {
            Verdict::Holds if !numbers.gaps.is_empty() => Verdict::NotSupported,
            verdict => verdict,
        };
        Self {
            verdict,
            findings,
            profile: q.profile().clone(),
            safety: q.safety(),
            weakest: numbers.weakest,
            moves: numbers.moves,
            takes: numbers.takes,
            limits: numbers.limits,
            assumptions,
            gaps: numbers.gaps,
        }
    }

    /// Whether it holds
    pub fn verdict(&self) -> Verdict {
        self.verdict
    }

    /// What the verdict follows from
    pub fn findings(&self) -> Findings {
        self.findings
    }

    /// The filament that it is about
    pub fn profile(&self) -> &Arc<Profile> {
        &self.profile
    }

    /// The safety that counts
    pub fn safety(&self) -> Safety {
        self.safety
    }

    /// The place that is nearest to its limit, if there are numbers
    pub fn weakest(&self) -> Option<&Weakest> {
        self.weakest.as_ref()
    }

    /// How far the load moves the part when it comes, from the least to the most
    pub fn moves(&self) -> Option<[Length; 2]> {
        self.moves.map(|m| [m.low(), m.high()].map(Length::mm))
    }

    /// The load in the same places that the part is known to take, with the safety
    pub fn takes(&self) -> Option<Force> {
        self.takes.map(Force::newtons)
    }

    /// The limits that counted, with their measurements
    pub fn limits(&self) -> &[Limit] {
        &self.limits
    }

    /// What the answer takes for granted
    pub fn assumptions(&self) -> &[Assumption] {
        &self.assumptions
    }

    /// What is missing for a full answer
    pub fn gaps(&self) -> &[Gap] {
        &self.gaps
    }
}
