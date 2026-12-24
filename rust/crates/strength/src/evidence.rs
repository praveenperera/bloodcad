//! Measurements of a filament, each with where it comes from
//!
//! What a source does not say is [`Known::NotSaid`], and never a guess

use std::fmt;

use bloodcad_units::{Positive, Pressure, Time};

/// Something that a source says, or that it does not say
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Known<T> {
    /// It says so
    Is(T),
    /// It says nothing about it
    NotSaid,
}

impl<T> Known<T> {
    /// What it says, if it says anything
    pub fn said(&self) -> Option<&T> {
        match self {
            Self::Is(what) => Some(what),
            Self::NotSaid => None,
        }
    }
}

impl<T: fmt::Display> fmt::Display for Known<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Is(what) => what.fmt(f),
            Self::NotSaid => f.write_str("not said"),
        }
    }
}

/// A temperature, in degrees Celsius
#[derive(Clone, Copy, Debug, PartialEq, PartialOrd)]
pub struct Temperature(f64);

impl Temperature {
    /// The air in a laboratory, where most bars are pulled
    pub const ROOM: Self = Self(23.0);

    /// Nothing for what is no temperature, or none that plastic is used at
    pub fn celsius(degrees: f64) -> Option<Self> {
        (-100.0..=400.0).contains(&degrees).then_some(Self(degrees))
    }

    /// In degrees Celsius
    pub fn in_celsius(self) -> f64 {
        self.0
    }
}

impl fmt::Display for Temperature {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} °C", self.0)
    }
}

/// A day
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Date {
    year: u16,
    month: u8,
    day: u8,
}

impl Date {
    /// Nothing for a day that no month has
    pub fn new(year: u16, month: u8, day: u8) -> Option<Self> {
        let is_leap =
            year.is_multiple_of(4) && !year.is_multiple_of(100) || year.is_multiple_of(400);
        let days = match month {
            1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
            4 | 6 | 9 | 11 => 30,
            2 if is_leap => 29,
            2 => 28,
            _ => 0,
        };
        (1..=days)
            .contains(&day)
            .then_some(Self { year, month, day })
    }
}

impl fmt::Display for Date {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }
}

/// Where a measurement comes from
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Source {
    /// The name of the document
    pub document: String,
    /// Where it can be read
    pub place: String,
    /// Its version, or its own date
    pub revision: Known<String>,
    /// When somebody read it for this profile
    pub read_on: Date,
}

impl fmt::Display for Source {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self {
            document,
            place,
            revision,
            read_on,
        } = self;
        write!(
            f,
            "{document}, revision {revision}, {place}, read {read_on}"
        )
    }
}

/// What several bars gave
#[derive(Clone, Debug, PartialEq)]
pub enum Values<Q> {
    /// Only the average is published
    Average {
        /// The average
        of: Positive<Q>,
        /// The standard deviation, as published after `±`
        deviation: Known<Q>,
        /// The bar that broke first
        weakest: Known<Positive<Q>>,
    },
    /// The value of each bar. Never empty in a [`Profile`](crate::Profile)
    Each(Vec<Positive<Q>>),
    /// One number, and the source does not say whether it is an average
    Unnamed(Positive<Q>),
}

/// How the lines of a printed bar run, seen from the pull
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LineWay {
    /// All of them along the pull, where a print is the strongest
    Along,
    /// Each layer across the one below, as with 45 and -45 degrees
    Crossed,
    /// All of them square to the pull, so that it pulls the lines apart
    Square,
}

/// How a bar was pulled or bent, seen from its layers
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Pulled {
    /// In the plane of the layers, as with a bar that prints lying down
    InLayers(Known<LineWay>),
    /// Layer from layer, as with a bar that prints standing up
    AcrossLayers,
}

/// How a bar was printed. Fields that no limit depends on are here for the reader
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PrintSettings {
    /// How much of the inside is plastic, in percent. Only bars without hollows tell what the
    /// plastic takes
    pub filled_percent: Known<u8>,
    /// Heat of the nozzle, in °C as written, such as `190 - 230`
    pub nozzle: Known<String>,
    /// Heat of the bed
    pub bed: Known<String>,
    /// Speed
    pub speed: Known<String>,
    /// Height of a layer
    pub layer: Known<String>,
    /// How much of the fan was on
    pub fan: Known<String>,
    /// Number of walls
    pub walls: Known<String>,
}

impl PrintSettings {
    /// For a source that says nothing about them
    pub const NOT_SAID: Self = Self {
        filled_percent: Known::NotSaid,
        nozzle: Known::NotSaid,
        bed: Known::NotSaid,
        speed: Known::NotSaid,
        layer: Known::NotSaid,
        fan: Known::NotSaid,
        walls: Known::NotSaid,
    };
}

/// What was tested
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Specimen {
    /// A bar from a printer that melts lines of plastic
    Printed(PrintSettings),
    /// A molded bar, which has no lines and no layers
    Molded,
    /// The plastic itself, in a shape that the source does not name
    Bulk,
}

/// How a bar came out of a test with a load that stays
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Outcome {
    /// It had not broken when the test ended
    Held,
    /// It broke at the end of that time
    Broke,
}

/// A test with a load that stays
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Endured {
    /// The stress in the bar
    pub stress: Positive<Pressure>,
    /// How long
    pub time: Positive<Time>,
    /// How it ended. `Held` means every bar of the test
    pub outcome: Outcome,
}

/// What was measured
#[derive(Clone, Debug, PartialEq)]
pub enum Property {
    /// The pull at which bars broke, or the largest one before that
    Strength(Pulled, Values<Pressure>),
    /// The stiffness in a pull
    Stiffness(Pulled, Values<Pressure>),
    /// The largest stress in a bar that was bent. More than the same plastic takes in a pull, so
    /// it is never a limit
    BendingStrength(Pulled, Values<Pressure>),
    /// The stiffness in a bend
    BendingStiffness(Pulled, Values<Pressure>),
    /// A load that stayed
    Endured(Pulled, Endured),
}

impl Property {
    /// How the bars were pulled
    pub fn pulled(&self) -> &Pulled {
        match self {
            Self::Strength(pulled, _)
            | Self::Stiffness(pulled, _)
            | Self::BendingStrength(pulled, _)
            | Self::BendingStiffness(pulled, _)
            | Self::Endured(pulled, _) => pulled,
        }
    }
}

/// Which filament a measurement is of
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum WhoseData {
    /// The product line of the profile, in this grade and in this color or variant
    ThisLine {
        /// As the source names it
        variant: Known<String>,
        /// As the source names it
        grade: Known<String>,
    },
    /// Another product. It is there to be read, and never a limit
    Another(String),
}

/// One measurement, with everything that its source says about it
#[derive(Clone, Debug, PartialEq)]
pub struct Measurement {
    /// What was measured, and the values
    pub property: Property,
    /// Where it was read
    pub source: Source,
    /// Which filament was tested
    pub of: WhoseData,
    /// What was tested
    pub specimen: Known<Specimen>,
    /// The rules of the test, such as `ISO 527`
    pub method: Known<String>,
    /// Dried, annealed or aged before the test, in the words of the source
    pub conditioning: Known<String>,
    /// How warm the bars were in the test
    pub temperature: Known<Temperature>,
    /// How many bars
    pub bars: Known<u32>,
}
