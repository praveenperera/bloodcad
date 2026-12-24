//! What is missing for an answer

use std::fmt;

use bloodcad_kernel::V3;
use bloodcad_units::Length;

use crate::evidence::{Known, LineWay, PrintSettings, Source, Temperature, Treated, Water};
use crate::question::Lasts;

/// Evidence that a question needs
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Need {
    /// How much printed bars take in the plane of their layers, with lines that run this way
    InLayers(LineWay),
    /// How much pull bars take from layer to layer
    AcrossLayers,
    /// How much printed bars carry in the plane of their layers for this long
    InLayersFor(LineWay, Lasts),
    /// How much bars carry from layer to layer for this long
    AcrossLayersFor(Lasts),
    /// How stiff printed bars are
    Stiffness,
    /// How stiff they are at most, from bars that are known to be no softer than the part
    StiffestPossible,
    /// How far the bars of a test lie apart: the value of each of at least three, or a `±`
    Spread,
    /// How much of the stiffness is left after this long
    StiffnessAfter(Lasts),
}

pub(crate) fn way(lines: LineWay) -> &'static str {
    match lines {
        LineWay::Along => "lines along the pull",
        LineWay::Crossed => "crossed lines",
        LineWay::Square => "lines square to the pull",
    }
}

impl fmt::Display for Need {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InLayers(lines) => write!(f, "strength of printed bars with {}", way(*lines)),
            Self::AcrossLayers => {
                f.write_str("strength between layers, from bars that printed standing up")
            }
            Self::InLayersFor(lines, lasts) => write!(
                f,
                "creep test of printed bars with {} that took {lasts}",
                way(*lines)
            ),
            Self::AcrossLayersFor(lasts) => write!(
                f,
                "creep test of the layers, from bars that printed standing up, that took {lasts}"
            ),
            Self::Stiffness => f.write_str("stiffness of printed bars"),
            Self::StiffestPossible => f.write_str(
                "the most that the stiffness may be, from bars that are known to be no softer than the part",
            ),
            Self::Spread => {
                f.write_str("the value of each of at least three bars, or how far they lie apart")
            }
            Self::StiffnessAfter(lasts) => {
                write!(f, "stiffness of printed bars after a load of {lasts}")
            }
        }
    }
}

/// Why a measurement of the right kind is not enough
#[derive(Clone, Debug, PartialEq)]
pub enum Unfit {
    /// It is of another product
    OtherProduct(String),
    /// It is of another color or variant, or the source does not say of which
    OtherVariant {
        /// What prints
        asked: Known<String>,
        /// What was tested
        tested: Known<String>,
    },
    /// It is of another grade of the line, or the source does not say of which
    OtherGrade {
        /// What prints
        asked: Known<String>,
        /// What was tested
        tested: Known<String>,
    },
    /// It is of another revision of the recipe, or only one side names one
    OtherRevision {
        /// What prints
        asked: Known<String>,
        /// What was tested
        tested: Known<String>,
    },
    /// The bars were not printed, or the source does not say that they were
    NotPrinted,
    /// The lines ran another way, or the source does not say how
    OtherLines(Known<LineWay>),
    /// The bars were colder than the part will be, or the source does not say how warm they were
    TooCold {
        /// How warm the part gets
        asked: Temperature,
        /// How warm the bars were
        tested: Known<Temperature>,
    },
    /// The bars were not as warm as the part gets, in either direction, or the source does not say it
    OtherHeat {
        /// How warm the part gets
        asked: Temperature,
        /// How warm the bars were
        tested: Known<Temperature>,
    },
    /// So many percent of the inside of the bars were filled, and not all of it
    NotSolid(u8),
    /// Something was done to the bars after the print that is not done to the part, or the other way
    /// around, or the source does not say it
    OtherTreatment {
        /// What is done to the part
        asked: Treated,
        /// What was done to the bars
        tested: Known<Treated>,
    },
    /// The bars were dry and the part is not, or the source does not say it
    OtherWater {
        /// The part
        asked: Water,
        /// The bars
        tested: Known<Water>,
    },
    /// The bars were printed in another way than the one that was named for the part, or the source
    /// does not say it
    OtherWay(PrintSettings),
    /// The bars were printed in this way, in which none is known to have held for so long, and the part may
    /// be printed in it too
    NeverHeldSoLong(PrintSettings),
    /// The source does not say which way the bars were pulled, seen from their layers
    NoDirection,
    /// The bars were pulled in their layers. What holds layers together takes no more than that
    InLayers,
    /// Nobody could find or read it in the document that is named for it
    NotFound,
    /// The source does not say whether the number is an average
    NoStatistic,
    /// Nobody says how far the bars lie apart
    NoSpread,
    /// The bars lie so far apart that some may have carried nothing
    NothingSure,
    /// The test was shorter than the load stays
    TooShort,
    /// The bars broke
    Broke,
}

impl fmt::Display for Unfit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::OtherProduct(name) => write!(f, "it is of another product, {name}"),
            Self::OtherVariant { asked, tested } => {
                write!(f, "it is of variant {tested}, and this one is {asked}")
            }
            Self::OtherGrade { asked, tested } => {
                write!(f, "it is of grade {tested}, and this one is {asked}")
            }
            Self::OtherRevision { asked, tested } => {
                write!(f, "it is of revision {tested}, and this one is {asked}")
            }
            Self::NotPrinted => f.write_str("nothing says that the bars were printed"),
            Self::OtherLines(lines) => match lines {
                Known::Is(lines) => write!(f, "the bars had {}", way(*lines)),
                Known::NotSaid => f.write_str("the source does not say how the lines ran"),
            },
            Self::NotSolid(filled) => write!(f, "the bars were filled to {filled}%"),
            Self::TooCold { asked, tested } | Self::OtherHeat { asked, tested } => write!(
                f,
                "the part gets as warm as {asked}, and the bars were at {tested}"
            ),
            Self::OtherTreatment { asked, tested } => {
                write!(
                    f,
                    "after the print, the bars were: {tested}. The part: {asked}"
                )
            }
            Self::OtherWater { asked, tested } => {
                write!(f, "water in the bars: {tested}. In the part: {asked}")
            }
            Self::OtherWay(settings) => {
                write!(
                    f,
                    "the bars were not printed in the way that was named: {settings}"
                )
            }
            Self::NeverHeldSoLong(settings) => write!(
                f,
                "the bars were printed with {settings}, in which none held so long, and the part may be \
                 printed like that"
            ),
            Self::NoDirection => f.write_str(
                "the source does not say whether the bars were pulled along or across their layers",
            ),
            Self::InLayers => f.write_str(
                "the bars were pulled in their layers, and between layers a part takes no more",
            ),
            Self::NotFound => f.write_str("nobody has found it in its source"),
            Self::NoSpread => f.write_str("nothing says how far the bars may lie apart"),
            Self::NothingSure => {
                f.write_str("the bars lie so far apart that they leave no strength that is sure")
            }
            Self::NoStatistic => {
                f.write_str("the source does not say whether the number is an average")
            }
            Self::TooShort => f.write_str("the test was shorter"),
            Self::Broke => f.write_str("the bars broke"),
        }
    }
}

/// A measurement of the right kind that cannot be used, with every reason
#[derive(Clone, Debug, PartialEq)]
pub struct UnfitData {
    /// Where it was read
    pub source: Source,
    /// Why it is not enough. Never empty
    pub reasons: Vec<Unfit>,
}

impl fmt::Display for UnfitData {
    /// The source, and each reason
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.source)?;
        self.reasons.iter().try_for_each(|r| write!(f, ", {r}"))
    }
}

/// What the model does not cover
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Beyond {
    /// Something in the part, or all of it, can move away freely
    Loose,
    /// A load or a hold touches no surface
    NothingThere,
    /// A place that somebody named lies off the surface
    OffSurface {
        /// The place
        at: V3,
        /// How far off it is
        off: Length,
    },
    /// A wall that is thinner than two printed lines
    ThinWall {
        /// How thick it is
        wall: Length,
        /// What the model needs
        least: Length,
        /// Where
        at: V3,
    },
    /// The part bends so far that it gets another shape
    LargeBend {
        /// How far some piece of it may turn, in degrees
        turns: f64,
        /// Up to where the model holds
        most: f64,
    },
    /// The part may jump aside under a push
    Buckling {
        /// At how many times the load, as computed
        times: f64,
    },
}

impl fmt::Display for Beyond {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Loose => f.write_str("something in the part can move away freely"),
            Self::NothingThere => f.write_str("a load or a hold touches nothing"),
            Self::OffSurface { at, off } => write!(
                f,
                "{:.2}, {:.2}, {:.2} lies {off:.2} off the surface",
                at.x, at.y, at.z
            ),
            Self::ThinWall { wall, least, at } => write!(
                f,
                "a wall of {wall:.2} at {:.1}, {:.1}, {:.1} is thinner than the {least:.2} that the model needs",
                at.x, at.y, at.z
            ),
            Self::LargeBend { turns, most } => write!(
                f,
                "a piece of the part turns by up to {turns:.0} degrees with the safety, and beyond {most:.0} it carries in another way"
            ),
            Self::Buckling { times } => write!(
                f,
                "the part may jump aside at {times:.1} times this load, as a thin rod does that is pushed along its length"
            ),
        }
    }
}

/// Why a question has no full answer
#[derive(Clone, Debug, PartialEq)]
pub enum Gap {
    /// There is no evidence for something that the answer needs
    Evidence {
        /// What is missing
        need: Need,
        /// What the profile has of this kind, and why it is not enough
        unfit: Vec<UnfitData>,
    },
    /// The model does not cover it
    Model(Beyond),
}

impl fmt::Display for Gap {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Evidence { need, unfit } => {
                write!(f, "missing: {need}")?;
                for data in unfit {
                    write!(f, ". {} is not enough: ", data.source)?;
                    for (i, reason) in data.reasons.iter().enumerate() {
                        let between = if i == 0 { "" } else { ", " };
                        write!(f, "{between}{reason}")?;
                    }
                }
                Ok(())
            }
            Self::Model(beyond) => beyond.fmt(f),
        }
    }
}
