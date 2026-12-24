//! What is missing for an answer

use std::fmt;

use bloodcad_kernel::V3;
use bloodcad_units::Length;

use crate::evidence::{Known, LineWay, Source, Temperature};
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
    /// How much of the stiffness is left after this long
    StiffnessAfter(Lasts),
}

fn way(lines: LineWay) -> &'static str {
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
    /// The bars were not printed, or the source does not say that they were
    NotPrinted,
    /// The bars had hollows, or the source does not say that they had none
    NotSolid(Known<u8>),
    /// The lines ran another way, or the source does not say how
    OtherLines(Known<LineWay>),
    /// The bars were colder than the part will be, or the source does not say how warm they were
    TooCold {
        /// How warm the part gets
        asked: Temperature,
        /// How warm the bars were
        tested: Known<Temperature>,
    },
    /// The source does not say whether the number is an average
    NoStatistic,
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
            Self::NotPrinted => f.write_str("nothing says that the bars were printed"),
            Self::NotSolid(filled) => {
                write!(
                    f,
                    "the bars have to be without hollows, and their filling is {filled}"
                )?;
                f.write_str(if filled.said().is_some() { "%" } else { "" })
            }
            Self::OtherLines(lines) => match lines {
                Known::Is(lines) => write!(f, "the bars had {}", way(*lines)),
                Known::NotSaid => f.write_str("the source does not say how the lines ran"),
            },
            Self::TooCold { asked, tested } => write!(
                f,
                "the part gets as warm as {asked}, and the bars were at {tested}"
            ),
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
