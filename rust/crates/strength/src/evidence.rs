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
    /// Whether somebody read it there for this profile
    pub read: Reading,
}

/// Whether somebody saw a value in its document
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Reading {
    /// Somebody read it there on this day
    On(Date),
    /// Somebody looked on this day and could not find or read it. It may still count against a part, and
    /// none holds by it
    NotFound(Date),
    /// Nobody has looked yet. It counts like one that was not found
    NotCompared,
}

impl fmt::Display for Reading {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::On(day) => write!(f, "read {day}"),
            Self::NotFound(day) => write!(f, "not found there on {day}"),
            Self::NotCompared => f.write_str("not compared with it by anybody"),
        }
    }
}

impl fmt::Display for Source {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self {
            document,
            place,
            revision,
            read,
        } = self;
        write!(f, "{document}, revision {revision}, {place}, {read}")
    }
}

/// What a source means by the number behind `±`
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Meaning {
    /// The standard deviation of the bars
    StandardDeviation,
    /// The standard error of the average, which is less than the bars differ
    StandardError,
    /// Half of the way from the lowest to the highest bar
    HalfRange,
    /// The range that holds the average with a confidence of 95 %, which is less than the bars differ
    Confidence95,
}

impl fmt::Display for Meaning {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::StandardDeviation => "standard deviation",
            Self::StandardError => "standard error",
            Self::HalfRange => "half of the range",
            Self::Confidence95 => "95 % confidence",
        })
    }
}

/// The number behind `±`
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Spread<Q> {
    /// As published
    pub by: Q,
    /// What the source says that it is
    pub means: Known<Meaning>,
}

impl<Q> Spread<Q> {
    /// The number if it tells how far the bars lie apart, which it is taken to do if the source says
    /// nothing about it. The error of an average is less than that
    pub fn of_bars(&self) -> Option<&Q> {
        match self.means {
            Known::NotSaid | Known::Is(Meaning::StandardDeviation | Meaning::HalfRange) => {
                Some(&self.by)
            }
            Known::Is(Meaning::StandardError | Meaning::Confidence95) => None,
        }
    }
}

/// What several bars gave
#[derive(Clone, Debug, PartialEq)]
pub enum Values<Q> {
    /// Only the average is published
    Average {
        /// The average
        of: Positive<Q>,
        /// The number after `±`
        spread: Known<Spread<Q>>,
        /// The bar that broke first
        weakest: Known<Positive<Q>>,
    },
    /// The value of each bar. Never empty in a [`Profile`](crate::Profile)
    Each(Vec<Positive<Q>>),
    /// One number, and the source does not say whether it is an average
    Unnamed(Positive<Q>),
}

impl fmt::Display for Values<Pressure> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Average {
                of,
                spread,
                weakest,
            } => {
                write!(f, "average {}", of.get())?;
                if let Known::Is(spread) = spread {
                    write!(f, " ± {}", spread.by)?;
                }
                match weakest {
                    Known::Is(weakest) => write!(f, ", weakest {}", weakest.get()),
                    Known::NotSaid => Ok(()),
                }
            }
            Self::Each(bars) => {
                let bars: Vec<String> = bars.iter().map(|b| b.get().to_string()).collect();
                f.write_str(&bars.join(", "))
            }
            Self::Unnamed(one) => write!(f, "{}, and nobody says of what", one.get()),
        }
    }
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
    /// The source does not say which. Its values may lower what a part is known to take in every
    /// direction, and carry none
    NotSaid,
}

impl fmt::Display for Pulled {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::InLayers(Known::Is(LineWay::Along)) => "along its lines",
            Self::InLayers(Known::Is(LineWay::Crossed)) => "in the layers, with crossed lines",
            Self::InLayers(Known::Is(LineWay::Square)) => "in the layers, square to the lines",
            Self::InLayers(Known::NotSaid) => "in the layers, with lines that nobody describes",
            Self::AcrossLayers => "across the layers",
            Self::NotSaid => "in a direction that nobody names",
        })
    }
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

    /// What both sides say about each setting. The filling is not among them, as it has a rule of its
    /// own
    fn both<'a>(&'a self, other: &'a Self) -> [(&'a Known<String>, &'a Known<String>); 6] {
        [
            (&self.nozzle, &other.nozzle),
            (&self.bed, &other.bed),
            (&self.speed, &other.speed),
            (&self.layer, &other.layer),
            (&self.fan, &other.fan),
            (&self.walls, &other.walls),
        ]
    }

    /// Whether they name no setting
    pub fn is_silent(&self) -> bool {
        *self == Self::NOT_SAID
    }

    /// Whether these bars were printed in the way that is asked for: each setting that `asked` names is
    /// the same here
    pub(crate) fn is_way(&self, asked: &Self) -> bool {
        let each = self.both(asked);
        each.iter()
            .all(|(own, asked)| asked.said().is_none() || own == asked)
    }

    /// Whether a setting that both name differs, so that these bars were printed in another way for sure
    pub(crate) fn is_other_way(&self, asked: &Self) -> bool {
        let each = self.both(asked);
        let differs = |a: &Known<String>, b: &Known<String>| matches!((a, b), (Known::Is(a), Known::Is(b)) if a != b);
        each.iter().any(|(own, asked)| differs(own, asked))
    }
}

impl fmt::Display for PrintSettings {
    /// All that is named, such as `0.2 mm layers, 60 mm/s`
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut said: Vec<String> = Vec::new();
        for (known, before, after) in [
            (&self.layer, "layers of ", ""),
            (&self.speed, "", ""),
            (&self.nozzle, "nozzle at ", ""),
            (&self.bed, "bed at ", ""),
            (&self.fan, "fan ", ""),
            (&self.walls, "", " walls"),
        ] {
            said.extend(known.said().map(|what| format!("{before}{what}{after}")));
        }
        if let Known::Is(filled) = self.filled_percent {
            said.push(format!("{filled}% full"));
        }
        if said.is_empty() {
            return f.write_str("settings not said");
        }
        f.write_str(&said.join(", "))
    }
}

/// What was done to a print beyond drying it before and leaving it in the air of a room
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Treated {
    /// Nothing
    No,
    /// It was annealed or changed in another way, in these words
    Was(String),
}

impl fmt::Display for Treated {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::No => f.write_str("not treated"),
            Self::Was(how) => f.write_str(how),
        }
    }
}

/// How much water is in a print
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Water {
    /// It was dried and stays dry
    Dry,
    /// It took water from the air or lay in it
    Damp,
}

impl fmt::Display for Water {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Dry => "dry",
            Self::Damp => "damp",
        })
    }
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
    /// The values of all but a load that stayed
    pub fn values(&self) -> Option<&Values<Pressure>> {
        match self {
            Self::Strength(_, values)
            | Self::Stiffness(_, values)
            | Self::BendingStrength(_, values)
            | Self::BendingStiffness(_, values) => Some(values),
            Self::Endured(..) => None,
        }
    }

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
    /// The product line of the profile, in the words of its maker, who names no color
    TheLine {
        /// As the source names it
        grade: Known<String>,
        /// The revision of the recipe, as the source names it
        revision: Known<String>,
    },
    /// One spool of the line, in this color or variant
    ThisLine {
        /// As the source names it
        variant: Known<String>,
        /// As the source names it
        grade: Known<String>,
        /// The revision of the recipe, as the source names it
        revision: Known<String>,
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
    /// What was done to the bars before the test, in the words of the source
    pub conditioning: Known<String>,
    /// Whether that changed the plastic. `No` only if the source tells all that was done
    pub treated: Known<Treated>,
    /// How much water was in them
    pub water: Known<Water>,
    /// How warm the bars were in the test
    pub temperature: Known<Temperature>,
    /// How many bars. Fewer than three do not show how far bars lie apart
    pub bars: Known<u32>,
}

impl fmt::Display for Measurement {
    /// What was measured, the values, and the source
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let what = match &self.property {
            Property::Strength(..) => "strength",
            Property::Stiffness(..) => "stiffness",
            Property::BendingStrength(..) => "strength in a bend",
            Property::BendingStiffness(..) => "stiffness in a bend",
            Property::Endured(..) => "load that stayed",
        };
        write!(f, "{what} {}: ", self.property.pulled())?;
        match &self.property {
            Property::Endured(_, test) => {
                let ended = match test.outcome {
                    Outcome::Held => "held",
                    Outcome::Broke => "broke after",
                };
                let hours = test.time.get().in_minutes() / 60.0;
                write!(f, "{} {ended} {hours:.4} hours", test.stress.get())?;
            }
            other => {
                if let Some(values) = other.values() {
                    write!(f, "{values}")?;
                }
            }
        }
        write!(f, ". {}", self.source)
    }
}
