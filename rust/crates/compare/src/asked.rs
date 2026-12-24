//! What a comparison is asked to judge

use std::str::FromStr;

use serde::{Serialize, Serializer};

/// The word for what does not matter
const ANY: &str = "any";

/// The largest difference that still counts as the same
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Limit {
    /// It is measured and told, but not judged
    Any,
    /// At most this much, in the unit of what is measured
    Most(f64),
}

/// Whether two things have to be the same
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sameness {
    /// Differences are told, but not judged
    Any,
    /// Every difference counts
    Same,
}

/// How far apart the places are at which the distance of two surfaces is measured, in mm
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(transparent)]
pub struct Spacing(f64);

/// All that a comparison is asked to judge. There are no usual values for any of it
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Asked {
    /// The largest distance between the surfaces in either direction, in mm
    pub surface: Limit,
    /// How far apart the places are at which it is measured
    pub spacing: Spacing,
    /// The largest move of a side of the box around a body, in mm
    pub bounds: Limit,
    /// The move of the middle of the volume, in mm. A hole that moved moves it by the share that the hole has of the volume
    pub center: Limit,
    /// The change of the volume, in percent of the first one
    pub volume: Limit,
    /// The change of the area, in percent of the first one. It holds for painted areas too
    pub area: Limit,
    /// The largest move of a part on its plate, in mm
    pub pose: Limit,
    /// Names, filaments, supports, plates and all else that a slicer reads from a 3MF file
    pub settings: Sameness,
    /// The faces, names and colors in STEP files
    pub faces: Sameness,
    /// The bytes of every file, and which files there are
    pub bytes: Sameness,
}

/// An argument that is no limit
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum BadLimit {
    /// Neither a number nor the word for no limit
    #[error("this has to be a number of 0 or more, or `any` to measure without a verdict")]
    Number,
    /// Neither of the two words
    #[error("this has to be `same`, or `any` to tell differences without a verdict")]
    Word,
    /// Not above zero
    #[error("this has to be a number of mm above 0")]
    Spacing,
}

impl FromStr for Limit {
    type Err = BadLimit;

    fn from_str(text: &str) -> Result<Self, BadLimit> {
        if text == ANY {
            return Ok(Self::Any);
        }
        match text.parse::<f64>() {
            Ok(x) if x.is_finite() && x >= 0.0 => Ok(Self::Most(x)),
            _ => Err(BadLimit::Number),
        }
    }
}

impl FromStr for Sameness {
    type Err = BadLimit;

    fn from_str(text: &str) -> Result<Self, BadLimit> {
        match text {
            ANY => Ok(Self::Any),
            "same" => Ok(Self::Same),
            _ => Err(BadLimit::Word),
        }
    }
}

impl FromStr for Spacing {
    type Err = BadLimit;

    fn from_str(text: &str) -> Result<Self, BadLimit> {
        match text.parse::<f64>() {
            Ok(x) if x.is_finite() && x > 0.0 => Ok(Self(x)),
            _ => Err(BadLimit::Spacing),
        }
    }
}

impl Spacing {
    /// The distance in mm, which is above zero
    pub fn mm(self) -> f64 {
        self.0
    }
}

impl Serialize for Limit {
    fn serialize<S: Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Any => to.serialize_str(ANY),
            Self::Most(x) => to.serialize_f64(*x),
        }
    }
}

impl Serialize for Sameness {
    fn serialize<S: Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        to.serialize_str(match self {
            Self::Any => ANY,
            Self::Same => "same",
        })
    }
}
