//! What came of a question

use std::fmt;
use std::sync::Arc;

use bloodcad_kernel::V3;
use bloodcad_units::{Force, Length};

use crate::bend::EVENS;
use crate::decide::{Findings, Range, Safety, Verdict, decide};
use crate::evidence::{Known, LineWay, PrintSettings, Source, Temperature, Treated, Water};
use crate::gap::{Gap, UnfitData, way};
use crate::limit::{Limit, Stiffness};
use crate::profile::{Profile, ProfileKind};
use crate::question::{Lasts, Lines, Question, Stacked};
use crate::warning::Warning;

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
    /// Nobody said which way is up, so the worst of all directions counts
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
    /// The load stays, and these are the ways of printing for which somebody tested that. Nobody named
    /// the one of the part, so the lowest of them counts
    TestedWays(Vec<PrintSettings>),
    /// The part prints in this way, as somebody named it
    PrintsThisWay(PrintSettings),
    /// A bar broke under a load that stayed, and was printed in another way than the one that was named
    /// for the part
    SetAside(Source),
    /// A bar broke under a load that stayed, and its test differed from the part in these ways. It counts
    /// against the part all the same, as bars that held under the same conditions would count for it
    BrokeUnlikeThePart(UnfitData),
    /// The numbers are of the product line, and not of this color
    MeasuredOnTheLine,
    /// The weakest bar is not published. It is taken to be no weaker than the average divided by 1.5,
    /// and than the average without three times the `±`
    WeakestBarNotKnown,
    /// The source does not say how many bars it pulled. They are taken to be at least three, as fewer
    /// do not show how far bars lie apart
    BarsNotCounted,
    /// The source does not say what its `±` means. The worse of two readings counts: how far the bars
    /// lie apart, and the error of the average of so many
    SpreadNotExplained {
        /// How many bars
        bars: u32,
        /// Whether the source says that number. ISO 527 asks for at least five
        is_said: bool,
    },
    /// The bars had hollows, or nobody says that they had none. Without any they take no less
    BarsNotSolid(Known<u8>),
    /// The source names no temperature, and this standard sets the one of the laboratory
    HeatByStandard(String),
    /// The lines of the bars ran along the pull or in an unknown way, so the strength across the layers
    /// counts too
    LinesNotLikeThePart(Known<LineWay>),
    /// Several tests differ in how the bars were printed. The lowest counts, which is of bars like this
    LowestOfSeveral(PrintSettings),
    /// A test that no part holds by lowers what this one is known to take, for these reasons. Settling
    /// them could settle the question
    LoweredBy(UnfitData),
    /// A test of bars that were pulled in their layers, or in a direction that nobody names, lowers what
    /// is known for a pull across the layers. That stays so, whatever the source would name
    LoweredAcrossBy(UnfitData),
    /// How much water the part takes
    Water(Water),
    /// What is done to the part after the print
    Treated(String),
    /// Beside a sharp inner edge, the stress at this distance from it counts, as bars with notches in their
    /// layers tell
    EvensOutOver(Length),
    /// A sharp inner edge at this place pulls layers apart the most. Nobody has published how layers bear
    /// that, so ten times the stress beside it counts
    EdgeAcrossNotMeasured {
        /// The place, in the coordinates of the solid, in mm
        at: V3,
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
                f.write_str("nobody said which way is up, so the worst of all directions counts")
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
            Self::TestedWays(ways) => {
                let ways: Vec<String> = ways.iter().map(PrintSettings::to_string).collect();
                write!(
                    f,
                    "nobody named how it prints. Loads that stay were tested with: {}",
                    ways.join("; ")
                )
            }
            Self::PrintsThisWay(way) => write!(f, "it prints with {way}"),
            Self::BrokeUnlikeThePart(data) => {
                write!(f, "bars that broke count, although they were not like the part: {data}")
            }
            Self::SetAside(source) => write!(
                f,
                "bars that broke under a load that stayed are set aside, as they were printed in another way than you named: {source}"
            ),
            Self::MeasuredOnTheLine => f.write_str("measured on the line, not on this color"),
            Self::WeakestBarNotKnown => f.write_str(
                "the weakest bar is not published, so it is the average divided by 1.5, or less three times the ± if that is lower",
            ),
            Self::BarsNotCounted => f.write_str(
                "the source does not say how many bars it pulled, so they are taken to be three or more",
            ),
            Self::SpreadNotExplained { bars, is_said } => {
                write!(
                    f,
                    "the source does not say what its ± means. It is read as how far the bars lie apart, and as the error of the average of {bars} bars"
                )?;
                if !is_said {
                    f.write_str(", which is how many ISO 527 asks for, as the source names no number")?;
                }
                f.write_str(". The worse of both counts")
            }
            Self::BarsNotSolid(filled) => match filled {
                Known::Is(filled) => write!(
                    f,
                    "the bars were {filled}% full, and a full one takes no less"
                ),
                Known::NotSaid => f.write_str(
                    "nobody says how full the bars were, and a full one takes no less",
                ),
            },
            Self::HeatByStandard(standard) => write!(
                f,
                "the bars were at {}, by the standard {standard} and not said",
                Temperature::ROOM
            ),
            Self::LinesNotLikeThePart(lines) => {
                match lines {
                    Known::Is(lines) => write!(f, "the bars had {}", way(*lines))?,
                    Known::NotSaid => f.write_str("how the lines of the bars ran is not said")?,
                }
                f.write_str(", so the strength across the layers counts")
            }
            Self::LowestOfSeveral(settings) => {
                write!(f, "the lowest of several tests counts, from bars with {settings}")
            }
            Self::LoweredBy(data) => {
                write!(f, "a test that carries no answer lowers the limit. Settling this could settle it: {data}")
            }
            Self::LoweredAcrossBy(data) => write!(
                f,
                "so low a value counts against the layers, whichever way its bars lay: {data}. Bars that you print standing up with your own settings would tell"
            ),
            Self::Water(Water::Dry) => f.write_str("the part stays dry"),
            Self::Water(Water::Damp) => f.write_str("the part takes water"),
            Self::Treated(how) => write!(f, "after the print, the part gets: {how}"),
            Self::EvensOutOver(far) => write!(
                f,
                "beside a sharp inner edge, the stress {far} away from it counts, as in broken bars with notches in their layers"
            ),
            Self::EdgeAcrossNotMeasured { at } => write!(
                f,
                "the sharp inner edge at ({:.1}, {:.1}, {:.1}) pulls layers apart, and nobody has measured how layers bear that, so ten times the stress beside it counts. A rounding there helps, or to print the part so that the load does not pull its layers apart",
                at.x, at.y, at.z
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
    conclusion: Conclusion,
    findings: Findings,
    profile: Arc<Profile>,
    safety: Safety,
    weakest: Option<Weakest>,
    moves: Option<Range>,
    takes: Option<f64>,
    limits: Vec<Limit>,
    stiffness: Option<Stiffness>,
    assumptions: Vec<Assumption>,
}

/// A verdict with what is missing for a better one. `Holds` has no place for a gap
#[derive(Clone, Debug)]
enum Conclusion {
    Holds,
    Fails(Vec<Gap>),
    NotClear(Vec<Gap>),
    NotSupported(Vec<Gap>),
}

impl Conclusion {
    fn new(verdict: Verdict, gaps: Vec<Gap>) -> Self {
        match verdict {
            Verdict::Holds if gaps.is_empty() => Self::Holds,
            // a gap beside it would mean that something was overlooked
            Verdict::Holds | Verdict::NotSupported => Self::NotSupported(gaps),
            Verdict::Fails => Self::Fails(gaps),
            Verdict::NotClear => Self::NotClear(gaps),
        }
    }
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
    pub(crate) stiffness: Option<Stiffness>,
    pub(crate) gaps: Vec<Gap>,
    /// Where a sharp inner edge pulls layers apart the most, if that is what they bear worst
    pub(crate) edge_across: Option<V3>,
}

impl Numbers {
    /// With all lines one way, both limits are the same one and lack the same
    pub(crate) fn add_gap(&mut self, gap: Gap) {
        if !self.gaps.contains(&gap) {
            self.gaps.push(gap);
        }
    }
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
        // what the numbers of the filament stand for goes before what is taken for granted of any part
        let stiffness = numbers.stiffness.iter().flat_map(Stiffness::assumptions);
        let told = numbers
            .limits
            .iter()
            .flat_map(Limit::assumptions)
            .chain(stiffness);
        for told in told {
            if !assumptions.contains(told) {
                assumptions.push(told.clone());
            }
        }
        // for which ways of printing it holds has to be read first
        assumptions
            .sort_by_key(|a| !matches!(a, Assumption::TestedWays(_) | Assumption::Generic(_)));
        if q.most_move().is_some() {
            assumptions.push(Assumption::MovesWithoutSafety);
        }
        let service = q.service();
        assumptions.push(Assumption::Service(service.lasts, service.warmest));
        if !service.way.is_silent() {
            assumptions.push(Assumption::PrintsThisWay(service.way.clone()));
        }
        if let Treated::Was(how) = &service.treated {
            assumptions.push(Assumption::Treated(how.clone()));
        }
        match (&service.water, q.profile().takes_water()) {
            (Known::Is(water), _) => assumptions.push(Assumption::Water(*water)),
            (Known::NotSaid, Some(_)) => assumptions.push(Assumption::Water(Water::Damp)),
            (Known::NotSaid, None) => {}
        }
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
        let edge = numbers.edge_across;
        assumptions.extend(edge.map(|at| Assumption::EdgeAcrossNotMeasured { at }));
        assumptions.extend([
            Assumption::EvensOutOver(Length::mm(EVENS)),
            Assumption::Elastic,
            Assumption::PrintedLikeTheBars,
            Assumption::NothingBroken,
        ]);
        Self {
            conclusion: Conclusion::new(decide(findings), numbers.gaps),
            findings,
            profile: q.profile().clone(),
            safety: q.safety(),
            weakest: numbers.weakest,
            moves: numbers.moves,
            takes: numbers.takes,
            limits: numbers.limits,
            stiffness: numbers.stiffness,
            assumptions,
        }
    }

    /// Whether it holds
    pub fn verdict(&self) -> Verdict {
        match self.conclusion {
            Conclusion::Holds => Verdict::Holds,
            Conclusion::Fails(_) => Verdict::Fails,
            Conclusion::NotClear(_) => Verdict::NotClear,
            Conclusion::NotSupported(_) => Verdict::NotSupported,
        }
    }

    /// What the verdict follows from
    pub fn findings(&self) -> Findings {
        self.findings
    }

    /// The filament that it is about
    pub fn profile(&self) -> &Arc<Profile> {
        &self.profile
    }

    /// What has to be shown with the verdict, whatever it says: that the spool may be another plastic, or that the
    /// numbers are in doubt
    pub fn warnings(&self) -> &[Warning] {
        self.profile.warnings()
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

    /// The stiffness that counted, with its measurements
    pub fn stiffness(&self) -> Option<&Stiffness> {
        self.stiffness.as_ref()
    }

    /// What the answer takes for granted
    pub fn assumptions(&self) -> &[Assumption] {
        &self.assumptions
    }

    /// What is missing for a full answer
    pub fn gaps(&self) -> &[Gap] {
        match &self.conclusion {
            Conclusion::Holds => &[],
            Conclusion::Fails(gaps)
            | Conclusion::NotClear(gaps)
            | Conclusion::NotSupported(gaps) => gaps,
        }
    }
}
