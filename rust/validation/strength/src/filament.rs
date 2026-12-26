//! What is known about a filament, and what a load may be judged by
//!
//! These are the rules that a solver promises to follow, written here a second time from their text alone. So where a
//! solver reads evidence in another way, both cannot be right

use crate::Trouble;
use crate::words::{Words, rows, short};

/// A filament by its names. `None` means that nobody said it
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Filament {
    /// Who makes it
    pub maker: String,
    /// The line of products
    pub line: String,
    /// The grade or revision
    pub grade: Option<String>,
    /// The variant or color
    pub variant: Option<String>,
}

/// In which direction a bar was pulled
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    /// In the layers, with crossed lines as in the parts
    Along,
    /// In the layers, with all lines along the pull. No bar takes more
    Straight,
    /// In the layers, and the source does not say how the lines ran
    Lying,
    /// Across the layers
    Across,
    /// The source does not say
    Unsaid,
}

/// How a specimen was made
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Made {
    /// Printed
    Printed,
    /// Molded, or cut from bulk
    Bulk,
    /// The source does not say
    Unsaid,
}

/// How far from the mean single bars lay
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Scatter {
    /// The weakest of so many single bars
    Weakest(f64),
    /// The standard deviation of the bars, or half of their range
    Deviation(f64),
    /// How well the mean is known, which tells nothing about single bars
    ErrorOfMean(f64),
    /// A number behind a plus and minus, without a word on what it means
    PlusMinus(f64),
    /// The source does not say
    Unsaid,
}

/// What was done to a print beyond resting in a room
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Treatment {
    /// Nothing
    No,
    /// It was annealed or the like
    Was(String),
    /// The source does not say
    Unsaid,
}

/// How much water is in a print
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Water {
    /// It was dried
    Dry,
    /// It took water from the air
    Damp,
}

/// What a row says
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fact {
    /// Bars broke at this stress in a short pull
    Strength {
        /// The mean, in MPa
        mean: f64,
        /// Around it
        scatter: Scatter,
        /// How many bars
        bars: Option<usize>,
    },
    /// Bars hung under a load that stayed
    Creep {
        /// In MPa
        stress: f64,
        /// How long
        hours: f64,
        /// Whether one broke at the end of this time. None did otherwise
        broke: bool,
    },
}

/// One row of evidence
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    /// What was found
    pub fact: Fact,
    /// The direction of the pull
    pub direction: Direction,
    /// How the bars were made
    pub made: Made,
    /// The temperature of the test, if the source gives it itself
    pub celsius: Option<f64>,
    /// The standard of the test. Some say how warm a laboratory is
    pub method: Option<String>,
    /// Heat treatment or the like after the print
    pub treated: Treatment,
    /// How much water was in the bars. None if nobody says it
    pub water: Option<Water>,
    /// How much of the inside was plastic, in percent. None if nobody says it
    pub filled: Option<f64>,
    /// How fast the bars were printed, in mm/s. None if nobody says it. It stands for all settings of a print
    pub speed: Option<f64>,
    /// Whether somebody saw the value in its document
    pub found: bool,
    /// The filament of the bars
    pub of: Filament,
}

/// What a user wants to know, beside the part and its loads
#[derive(Clone, Debug, PartialEq)]
pub struct Need {
    /// The filament of the part
    pub filament: Filament,
    /// How many times more it has to bear
    pub safety: f64,
    /// The hours that the load stays. None for a short one
    pub stays: Option<f64>,
    /// The temperature
    pub celsius: f64,
    /// What is done to the part after the print. None if nothing is
    pub treated: Option<String>,
    /// Whether the part takes water. None if nobody says it
    pub water: Option<Water>,
    /// How fast the part prints, in mm/s. None if nobody says it
    pub speed: Option<f64>,
}

/// Why a row or a filament does not carry an answer
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Gap {
    /// Nobody measured it
    Missing,
    /// The bars were of another product
    OtherProduct,
    /// They were of another variant of the product, or the grade differs or is not said
    OtherVariant,
    /// They were not printed, or nobody says it
    NotPrinted,
    /// Nobody says how they were pulled, or how their lines ran and what the layers take
    NoDirection,
    /// Nobody saw the value in its document
    NotFound,
    /// A mean alone, or fewer than three bars
    NoScatter,
    /// They were tested colder than the part will be, or nobody says how warm
    Colder,
    /// They were treated after the print in another way than the part, or nobody says it
    Treated,
    /// The part is damp, and the bars were not or nobody says it
    Drier,
    /// No bar hung as long
    Shorter,
    /// Bars printed in the way of the part, or in one of those that are known, did not hang as long
    OtherPrint,
    /// The part takes more than the bars showed
    TooWeak,
}

/// How many bars make a weakest one that means anything
const ENOUGH_BARS: usize = 3;
/// How many bars a standard for pulls asks for, where a source does not say how many there were
const USUAL_BARS: usize = 5;
/// How much weaker than the mean a single bar may be
const SPREAD: f64 = 1.5;

/// What makes one way of printing out of all bars of which the same is said
#[derive(Clone, Copy, Debug, PartialEq)]
struct Way {
    speed: Option<f64>,
    filled: Option<f64>,
    water: Option<Water>,
}

/// What the bars were like that are good enough to carry an answer, or that the part is like
#[derive(Clone, Copy)]
struct Carried {
    warmth: f64,
    is_hollow: bool,
    is_damp: bool,
}

impl Row {
    /// Whether it is known that the bars were of this product and of no other color or grade
    fn is_of(&self, asked: &Filament) -> Result<(), Gap> {
        let own = &self.of;
        if own.maker != asked.maker || own.line != asked.line {
            return Err(Gap::OtherProduct);
        }
        // a value of the line without a variant stands for all of its colors. A variant with something else in it than its
        // line is no color, and a catalog has to send the line as another product to it
        if own.grade != asked.grade || (own.variant.is_some() && own.variant != asked.variant) {
            return Err(Gap::OtherVariant);
        }
        Ok(())
    }

    /// Whether it may be the same stuff, in this color or in another one
    fn may_be_of(&self, asked: &Filament) -> bool {
        let own = &self.of;
        let fits = |own: &Option<String>, asked: &Option<String>| {
            own.is_none() || asked.is_none() || own == asked
        };
        own.maker == asked.maker && own.line == asked.line && fits(&own.grade, &asked.grade)
    }

    /// How warm the bars were, by the source or by the standard that it names
    fn warmth(&self) -> Option<f64> {
        let method = self.method.as_deref();
        let by_standard = method
            .is_some_and(|own| AT_23.contains(&own))
            .then_some(23.0);
        self.celsius.or(by_standard)
    }

    /// Why bars like these do not speak for a part, whatever way they were pulled. None if they do
    fn gap(&self, need: &Need) -> Option<Gap> {
        if let Err(gap) = self.is_of(&need.filament) {
            return Some(gap);
        }
        if !self.found {
            return Some(Gap::NotFound);
        }
        if self.made != Made::Printed {
            return Some(Gap::NotPrinted);
        }
        if !self.is_treated_like(need) {
            return Some(Gap::Treated);
        }
        if need.water == Some(Water::Damp) && self.water != Some(Water::Damp) {
            return Some(Gap::Drier);
        }
        if self.warmth().is_none_or(|own| own < need.celsius) {
            return Some(Gap::Colder);
        }
        None
    }

    /// How the bars were printed
    fn way(&self) -> Way {
        Way {
            speed: self.speed,
            filled: self.filled,
            water: self.water,
        }
    }

    /// Whether the bars went through the same after the print as the part will
    fn is_treated_like(&self, need: &Need) -> bool {
        match (&self.treated, &need.treated) {
            (Treatment::No, None) => true,
            (Treatment::Was(own), Some(asked)) => own == asked,
            _ => false,
        }
    }

    /// Whether what these bars took lowers what a part takes for a pull in this direction, good enough for it or not
    fn counts_against(&self, need: &Need, direction: Direction, carried: Carried) -> bool {
        if !self.may_be_of(&need.filament) {
            return false;
        }
        // nobody confirmed anything that stands beside such a value either
        if !self.found {
            return true;
        }
        // layers take no more than lines do, but lines may take more than layers
        if direction != Direction::Across && self.direction == Direction::Across {
            return false;
        }
        // damp bars take less than a dry part would. So do warmer ones and those with hollows, but where some of them speak
        // for the part, the others speak against it
        let is_warmer = self.warmth().is_some_and(|own| own > carried.warmth);
        let is_wetter =
            !carried.is_damp && need.water == Some(Water::Dry) && self.water == Some(Water::Damp);
        let is_hollow = !carried.is_hollow
            && self.made == Made::Printed
            && self.filled.is_some_and(|own| own < 100.0);
        !is_warmer && !is_wetter && !is_hollow
    }

    /// The least that a single bar has to be taken for, and whether that rests on more than a mean
    fn least(&self) -> Option<(f64, Result<(), Gap>)> {
        let Fact::Strength {
            mean,
            scatter,
            bars,
        } = self.fact
        else {
            return None;
        };
        let enough = |own: bool| if own { Ok(()) } else { Err(Gap::NoScatter) };
        let (low, is_known) = match scatter {
            Scatter::Weakest(one) => (one, enough(bars.is_none_or(|n| n >= ENOUGH_BARS))),
            Scatter::Deviation(own) => (
                mean - 3.0 * own,
                enough(bars.is_none_or(|n| n >= ENOUGH_BARS)),
            ),
            // it may be the error of the mean, and then the bars lie further apart by the root of their number
            Scatter::PlusMinus(own) => {
                let count = bars.unwrap_or(USUAL_BARS) as f64;
                (
                    mean - 3.0 * own * count.sqrt(),
                    enough(bars.is_none_or(|n| n >= ENOUGH_BARS)),
                )
            }
            Scatter::ErrorOfMean(_) | Scatter::Unsaid => (mean, Err(Gap::NoScatter)),
        };
        // a spread that goes past zero leaves nothing that a single bar is sure to take. A wider one is never better
        if low <= 0.0 {
            return Some((0.0, Err(Gap::NoScatter)));
        }
        Some((low.min(mean / SPREAD), is_known))
    }
}

/// The most that a short pull in this direction may come to, in MPa
fn short_limit(rows: &[Row], need: &Need, direction: Direction) -> Result<f64, Gap> {
    let mut why = Gap::Missing;
    let mut carried = Carried {
        warmth: need.celsius,
        is_hollow: false,
        is_damp: false,
    };
    // from the bars that were pulled in this way and are good enough
    let mut best = |ways: &[Direction]| {
        let mut out: Option<f64> = None;
        for row in rows.iter().filter(|row| ways.contains(&row.direction)) {
            let Some((low, is_known)) = row.least() else {
                continue;
            };
            match row.gap(need).map_or(is_known, Err) {
                Ok(()) => {
                    out = Some(out.map_or(low, |own| own.min(low)));
                    carried.warmth = carried
                        .warmth
                        .max(row.warmth().unwrap_or(f64::NEG_INFINITY));
                    carried.is_hollow |= row.filled != Some(100.0);
                    // bars of which nobody says it are taken for damp
                    carried.is_damp |= row.water != Some(Water::Dry);
                }
                Err(gap) => why = why.max(gap),
            }
        }
        out
    };
    let mut own = best(&[direction]);
    if own.is_none()
        && direction == Direction::Along
        && let Some(lying) = best(&[Direction::Straight, Direction::Lying])
    {
        // lines that ran along the pull, or may have, say nothing without what the layers take
        match short_limit(rows, need, Direction::Across) {
            Ok(across) => own = Some(across.min(lying)),
            Err(gap) => why = why.max(gap),
        }
    }
    let Some(own) = own else {
        let is_unsaid = rows.iter().any(|row| row.direction == Direction::Unsaid);
        return Err(if is_unsaid {
            why.max(Gap::NoDirection)
        } else {
            why
        });
    };
    let against = rows
        .iter()
        .filter(|row| row.counts_against(need, direction, carried));
    // what is good enough is a limit in any case, also when the bars had hollows
    Ok(against
        .filter_map(|row| Some(row.least()?.0))
        .fold(own, f64::min))
}

/// The most that a pull may come to that stays for so many hours, by the bars that hung
fn lasting_limit(rows: &[Row], need: &Need, direction: Direction, asked: f64) -> Result<f64, Gap> {
    let mut why = Gap::Missing;
    // the best test of each way of printing
    let mut ways: Vec<(Way, f64)> = vec![];
    for row in rows.iter().filter(|row| row.direction == direction) {
        let Fact::Creep {
            stress,
            hours,
            broke: false,
        } = row.fact
        else {
            continue;
        };
        if let Some(gap) = row.gap(need) {
            why = why.max(gap);
        } else if hours < asked {
            why = why.max(Gap::Shorter);
        } else if need.speed.is_some() && need.speed != row.speed {
            why = why.max(Gap::OtherPrint);
        } else if let Some(way) = ways.iter_mut().find(|way| way.0 == row.way()) {
            way.1 = way.1.max(stress / SPREAD);
        } else {
            ways.push((row.way(), stress / SPREAD));
        }
    }
    let Some(own) = ways.iter().map(|way| way.1).reduce(f64::min) else {
        return Err(why);
    };
    // any source that names a way of printing shows that parts are printed so, whatever else is wrong with it. It differs
    // where both name the setting, and what one of the two leaves out is no difference. The filling is no such setting:
    // the question says that the part is solid, so nobody has to guess it
    let is_untested = |row: &Row| {
        let differs =
            |way: &Way| way.speed.is_some() && row.speed.is_some() && way.speed != row.speed;
        row.may_be_of(&need.filament)
            && row.made != Made::Bulk
            && ways.iter().all(|way| differs(&way.0))
    };
    if need.speed.is_none() && rows.iter().any(is_untested) {
        return Err(Gap::OtherPrint);
    }
    Ok(own)
}

/// The careful end of the least under which a bar broke within the time, be it sooner, colder, warmer or after a treatment
fn one_broke(rows: &[Row], need: &Need, direction: Direction, asked: f64) -> Option<f64> {
    let all = rows.iter().filter_map(|row| {
        let Fact::Creep {
            stress,
            hours,
            broke: true,
        } = row.fact
        else {
            return None;
        };
        let is_ruled_out = need.speed.is_some() && row.speed.is_some() && need.speed != row.speed;
        // a bar that broke speaks against the part however warm or damp it was, and with hollows too
        let any = Carried {
            warmth: f64::INFINITY,
            is_hollow: true,
            is_damp: true,
        };
        (row.counts_against(need, direction, any) && hours <= asked && !is_ruled_out)
            .then_some(stress / SPREAD)
    });
    all.reduce(f64::min)
}

/// The most that a pull in this direction may come to in MPa, before the safety, or why nothing holds by what is known
pub fn limit(rows: &[Row], need: &Need, direction: Direction) -> Result<f64, Gap> {
    let short = short_limit(rows, need, direction)?;
    let Some(asked) = need.stays else {
        return Ok(short);
    };
    let lasting = lasting_limit(rows, need, direction, asked)?;
    let broke = one_broke(rows, need, direction, asked).unwrap_or(f64::INFINITY);
    Ok(short.min(lasting).min(broke))
}

/// Whether a pull of so many MPa in a direction may be said to hold, or why not
pub fn may_hold(rows: &[Row], need: &Need, direction: Direction, pull: f64) -> Result<(), Gap> {
    let pull = pull * need.safety;
    // a bar that broke speaks against the part, whatever else is missing
    if let Some(asked) = need.stays
        && one_broke(rows, need, direction, asked).is_some_and(|broke| pull > broke)
    {
        return Err(Gap::TooWeak);
    }
    if pull <= limit(rows, need, direction)? {
        Ok(())
    } else {
        Err(Gap::TooWeak)
    }
}

/// The mean strength in a direction, by the weakest row that speaks for it. A part that takes more breaks more often than
/// not
pub fn mean_end(rows: &[Row], need: &Need, direction: Direction) -> Option<f64> {
    // without its hollows, colder or dry a bar would have taken more, so such a test never breaks a part
    let own = rows.iter().filter(|row| {
        let is_warmer = row.warmth().is_some_and(|own| own > need.celsius);
        let is_wetter = need.water != Some(Water::Damp) && row.water == Some(Water::Damp);
        row.direction == direction
            && row.gap(need).is_none()
            && row.filled == Some(100.0)
            && !is_warmer
            && !is_wetter
    });
    own.filter_map(|row| match row.fact {
        Fact::Strength { mean, .. } => Some(mean),
        Fact::Creep { .. } => None,
    })
    .reduce(f64::min)
}

/// `MAKER | LINE | GRADE | VARIANT`, with a `-` for what nobody said
impl Filament {
    fn parse(text: &str) -> Option<Self> {
        let all: Vec<&str> = text.split('|').map(str::trim).collect();
        let [maker, line, grade, variant] = all[..] else {
            return None;
        };
        if [maker, line]
            .iter()
            .any(|own| own.is_empty() || *own == "-")
        {
            return None;
        }
        let known = |own: &str| (own != "-" && !own.is_empty()).then(|| own.to_owned());
        Some(Self {
            maker: maker.into(),
            line: line.into(),
            grade: known(grade),
            variant: known(variant),
        })
    }
    /// The same text again
    pub fn text(&self) -> String {
        let known = |own: &Option<String>| own.clone().unwrap_or_else(|| "-".into());
        format!(
            "{} | {} | {} | {}",
            self.maker,
            self.line,
            known(&self.grade),
            known(&self.variant)
        )
    }
}

/// A question about a filament: what is needed, what is known, and which words are right
#[derive(Clone, Debug, PartialEq)]
pub struct Evidence {
    /// What the user wants
    pub need: Need,
    /// All rows of the profile
    pub rows: Vec<Row>,
}

impl Evidence {
    /// Reads the lines `filament NAMES`, `safety N`, `at N`, `stays HOURS`, `treated HOW`, `water dry` or `water damp`, and
    /// rows such as
    /// `strength across mean 40 weakest 35 bars 5 printed at 23 of NAMES` or
    /// `creep along 12 survived 1000 printed at 23 of NAMES`
    /// Behind the temperature may stand `treated HOW` or `treated unsaid`, `dry` or `damp`, and `filled PERCENT` or
    /// `filled unsaid`, `speed N` in mm/s, and `unfound` for a value that nobody saw in its document. Without them the
    /// bars were full and nothing was done to them. The speed of the part is a line `speed N`. `by STANDARD` in place of the
    /// temperature is for a source that names only the standard, with `-` for each space
    pub fn parse(text: &str) -> Result<Self, Trouble> {
        let (mut filament, mut safety, mut celsius, mut stays) = (None, None, None, None);
        let (mut treated, mut water, mut speed) = (None, None, None);
        let mut own = vec![];
        for mut row in rows(text) {
            match row.word()? {
                "filament" => filament = Some(names(&mut row)?),
                "safety" => safety = Some(row.above("a safety")?),
                "at" => celsius = Some(row.number()?),
                "stays" => stays = Some(row.above("hours")?),
                "treated" => treated = Some(row.word()?.to_owned()),
                "speed" => speed = Some(row.above("a speed in mm/s")?),
                "water" if row.takes("dry") => water = Some(Water::Dry),
                "water" if row.takes("damp") => water = Some(Water::Damp),
                "strength" => own.push(row_of(&mut row, true)?),
                "creep" => own.push(row_of(&mut row, false)?),
                _ => return Err(row.wrong("a line about a filament")),
            }
            row.end()?;
        }
        let (Some(filament), Some(safety), Some(celsius)) = (filament, safety, celsius) else {
            let why = "a question needs the lines filament, safety and at";
            return Err(Trouble::Unreadable(why.into()));
        };
        let need = Need {
            filament,
            safety,
            stays,
            celsius,
            treated,
            water,
            speed,
        };
        Ok(Self { need, rows: own })
    }

    /// The same lines again
    pub fn text(&self) -> String {
        let Need {
            filament,
            safety,
            stays,
            celsius,
            treated,
            water,
            speed,
        } = &self.need;
        let mut out = format!(
            "filament {}\nsafety {}\nat {}\n",
            filament.text(),
            short(*safety),
            short(*celsius)
        );
        if let Some(hours) = stays {
            out += &format!("stays {}\n", short(*hours));
        }
        if let Some(own) = treated {
            out += &format!("treated {own}\n");
        }
        if let Some(own) = water {
            out += &format!("water {}\n", own.text());
        }
        if let Some(own) = speed {
            out += &format!("speed {}\n", short(*own));
        }
        for row in &self.rows {
            let direction = match row.direction {
                Direction::Along => "along",
                Direction::Straight => "straight",
                Direction::Lying => "lying",
                Direction::Across => "across",
                Direction::Unsaid => "unsaid",
            };
            out += &match row.fact {
                Fact::Strength {
                    mean,
                    scatter,
                    bars,
                } => {
                    let scatter = match scatter {
                        Scatter::Weakest(one) => format!(" weakest {}", short(one)),
                        Scatter::Deviation(own) => format!(" deviation {}", short(own)),
                        Scatter::ErrorOfMean(own) => format!(" error {}", short(own)),
                        Scatter::PlusMinus(own) => format!(" plus-minus {}", short(own)),
                        Scatter::Unsaid => String::new(),
                    };
                    let bars = bars.map_or(String::new(), |n| format!(" bars {n}"));
                    format!("strength {direction} mean {}{scatter}{bars}", short(mean))
                }
                Fact::Creep {
                    stress,
                    hours,
                    broke,
                } => {
                    let end = if broke { "broke" } else { "survived" };
                    format!("creep {direction} {} {end} {}", short(stress), short(hours))
                }
            };
            out += match row.made {
                Made::Printed => " printed",
                Made::Bulk => " bulk",
                Made::Unsaid => "",
            };
            if let Some(own) = row.celsius {
                out += &format!(" at {}", short(own));
            }
            if let Some(own) = &row.method {
                out += &format!(" by {own}");
            }
            match &row.treated {
                Treatment::No => {}
                Treatment::Was(own) => out += &format!(" treated {own}"),
                Treatment::Unsaid => out += " treated unsaid",
            }
            if let Some(own) = row.water {
                out += &format!(" {}", own.text());
            }
            match row.filled {
                Some(100.0) => {}
                Some(own) => out += &format!(" filled {}", short(own)),
                None => out += " filled unsaid",
            }
            if let Some(own) = row.speed {
                out += &format!(" speed {}", short(own));
            }
            if !row.found {
                out += " unfound";
            }
            out += &format!(" of {}\n", row.of.text());
        }
        out
    }
}

impl Water {
    fn text(self) -> &'static str {
        match self {
            Self::Dry => "dry",
            Self::Damp => "damp",
        }
    }
}

/// The standards whose own temperature is that of a laboratory
const AT_23: [&str; 4] = ["ISO-527", "ISO-178", "D638", "D790"];

fn names(row: &mut Words) -> Result<Filament, Trouble> {
    let text = row.rest();
    Filament::parse(&text).ok_or_else(|| {
        Trouble::Unreadable(format!(
            "`{text}` is not of the form maker | line | grade | variant"
        ))
    })
}

fn row_of(row: &mut Words, is_strength: bool) -> Result<Row, Trouble> {
    let direction = match row.word()? {
        "along" => Direction::Along,
        "straight" => Direction::Straight,
        "lying" => Direction::Lying,
        "across" => Direction::Across,
        "unsaid" => Direction::Unsaid,
        _ => return Err(row.wrong("along, straight, lying, across or unsaid")),
    };
    let fact = if is_strength {
        row.want("mean")?;
        let mean = row.above("a strength in MPa")?;
        let scatter = if row.takes("deviation") {
            Scatter::Deviation(row.above("a strength in MPa")?)
        } else if row.takes("error") {
            Scatter::ErrorOfMean(row.above("a strength in MPa")?)
        } else if row.takes("weakest") {
            Scatter::Weakest(row.above("a strength in MPa")?)
        } else if row.takes("plus-minus") {
            Scatter::PlusMinus(row.above("a strength in MPa")?)
        } else {
            Scatter::Unsaid
        };
        let bars = if row.takes("bars") {
            let bars = row.count()?;
            if bars == 0 {
                return Err(row.wrong("at least one bar"));
            }
            Some(bars)
        } else {
            None
        };
        Fact::Strength {
            mean,
            scatter,
            bars,
        }
    } else {
        let stress = row.above("a stress in MPa")?;
        let broke = match row.word()? {
            "broke" => true,
            "survived" => false,
            _ => return Err(row.wrong("broke or survived")),
        };
        Fact::Creep {
            stress,
            hours: row.above("hours")?,
            broke,
        }
    };
    let made = if row.takes("printed") {
        Made::Printed
    } else if row.takes("bulk") {
        Made::Bulk
    } else {
        Made::Unsaid
    };
    let celsius = row.takes("at").then(|| row.number()).transpose()?;
    let method = if row.takes("by") {
        Some(row.word()?.to_owned())
    } else {
        None
    };
    let treated = if !row.takes("treated") {
        Treatment::No
    } else if row.takes("unsaid") {
        Treatment::Unsaid
    } else {
        Treatment::Was(row.word()?.to_owned())
    };
    let water = if row.takes("dry") {
        Some(Water::Dry)
    } else if row.takes("damp") {
        Some(Water::Damp)
    } else {
        None
    };
    let filled = if !row.takes("filled") {
        Some(100.0)
    } else if row.takes("unsaid") {
        None
    } else {
        Some(row.above("a share in percent")?)
    };
    let speed = if row.takes("speed") {
        Some(row.above("a speed in mm/s")?)
    } else {
        None
    };
    let found = !row.takes("unfound");
    row.want("of")?;
    Ok(Row {
        fact,
        direction,
        made,
        celsius,
        method,
        treated,
        water,
        filled,
        speed,
        found,
        of: names(row)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = "filament Acme | PLA Pro | - | red\nsafety 2\nat 23\nstays 1000\n\
        strength across mean 45 weakest 36 bars 5 printed at 23 of Acme | PLA Pro | - | -\n\
        creep across 30 survived 2000 printed at 25 of Acme | PLA Pro | - | -\n\
        creep across 35 broke 300 printed at 25 of Acme | PLA Pro | - | -\n";

    fn ask(text: &str, pull: f64) -> Result<(), Gap> {
        let own = Evidence::parse(text).unwrap();
        assert_eq!(Evidence::parse(&own.text()).unwrap(), own);
        may_hold(&own.rows, &own.need, Direction::Across, pull)
    }

    #[test]
    fn evidence_carries_up_to_its_careful_end() {
        assert_eq!(ask(TEXT, 9.9), Ok(()));
        // a bar hung on 30 MPa, and others may be weaker by the usual spread
        assert_eq!(ask(TEXT, 10.1), Err(Gap::TooWeak));
        assert_eq!(ask(TEXT, 13.0), Err(Gap::TooWeak));
        let short = TEXT.replace("stays 1000\n", "");
        // 45 over 1.5 is less than the weakest bar
        assert_eq!(ask(&short, 14.9), Ok(()));
        assert_eq!(ask(&short, 15.1), Err(Gap::TooWeak));
    }
    #[test]
    fn a_test_that_no_part_holds_by_speaks_against_it() {
        let short = TEXT.replace("stays 1000\n", "");
        for row in [
            "strength across mean 20 weakest 18 bars 5 printed at 10",
            "strength across mean 20 weakest 18 bars 2 printed at 23",
            "strength across mean 20 weakest 18 bars 5 printed at 23 treated unsaid",
            "strength across mean 20 printed at 23",
        ] {
            let more = format!("{short}{row} of Acme | PLA Pro | - | -\n");
            assert_eq!(ask(&more, 6.0), Ok(()), "{row}");
            assert_eq!(ask(&more, 7.0), Err(Gap::TooWeak), "{row}");
        }
        // with hollows a bar takes less than its plastic
        let more = format!(
            "{short}strength across mean 20 printed at 23 filled 20 of Acme | PLA Pro | - | -\n"
        );
        assert_eq!(ask(&more, 7.0), Ok(()));
        // the standard says how warm a laboratory is
        assert_eq!(
            ask(&short.replace("at 23 of", "by ISO-527 of"), 7.0),
            Ok(())
        );
        let warm = short.replace("\nat 23", "\ntreated annealed\nat 23");
        assert_eq!(ask(&warm, 7.0), Err(Gap::Treated));
        let both = warm.replace("at 23 of", "at 23 treated annealed of");
        assert_eq!(ask(&both, 7.0), Ok(()));
    }
    #[test]
    fn a_wider_scatter_is_never_better() {
        let short = TEXT.replace("stays 1000\n", "");
        let beside = |scatter: &str| {
            let row = format!("strength across mean 15 deviation {scatter} bars 5 printed at 23");
            let own =
                Evidence::parse(&format!("{short}{row} of Acme | PLA Pro | - | -\n")).unwrap();
            limit(&own.rows, &own.need, Direction::Across)
        };
        assert_eq!(beside("2"), Ok(9.0));
        assert_eq!(beside("4"), Ok(3.0));
        assert_eq!(beside("5"), Ok(0.0));
        assert_eq!(beside("6"), Ok(0.0));
        let none = TEXT.replace("weakest 36 bars 5", "plus-minus 10 bars 0");
        assert!(Evidence::parse(&none).is_err());
    }
    #[test]
    fn lines_along_the_pull_miss_what_the_layers_miss() {
        let short = TEXT.replace("stays 1000\n", "");
        let row =
            "strength straight mean 90 weakest 80 bars 5 printed at 23 of Acme | PLA Pro | - | -\n";
        let along = |across: &str| {
            let own = Evidence::parse(&format!(
                "{}{row}",
                short.replace("weakest 36 bars 5", across)
            ));
            let own = own.unwrap();
            limit(&own.rows, &own.need, Direction::Along)
        };
        assert_eq!(along("weakest 36 bars 5"), Ok(30.0));
        assert_eq!(along(""), Err(Gap::NoScatter));
    }
    #[test]
    fn a_filling_is_no_way_of_printing_that_nobody_tested() {
        let across = |more: &str| {
            let own =
                Evidence::parse(&format!("{TEXT}{more} of Acme | PLA Pro | - | -\n")).unwrap();
            limit(&own.rows, &own.need, Direction::Across)
        };
        let known = across("strength across mean 60 weakest 58 bars 5 printed at 23");
        assert!(known.is_ok());
        let hollow = "strength across mean 60 weakest 58 bars 5 printed at 23 filled 20";
        assert_eq!(across(hollow), known);
    }
    #[test]
    fn only_bars_as_cool_and_as_dry_as_the_part_break_it() {
        let short = TEXT.replace("stays 1000\n", "");
        let mean = |text: &str| {
            let own = Evidence::parse(text).unwrap();
            mean_end(&own.rows, &own.need, Direction::Across)
        };
        assert_eq!(mean(&short), Some(45.0));
        assert_eq!(mean(&short.replace("printed at 23", "printed at 40")), None);
        assert_eq!(
            mean(&short.replace("printed at 23", "printed at 23 damp")),
            None
        );
        let damp = short.replace("\nat 23", "\nat 23\nwater damp");
        let damp = damp.replace("printed at 23", "printed at 23 damp");
        assert_eq!(mean(&damp), Some(45.0));
    }
    #[test]
    fn each_gap_takes_the_answer_away() {
        for (from, to, gap) in [
            ("strength across", "strength unsaid", Gap::NoDirection),
            ("strength across", "strength along", Gap::Missing),
            ("bars 5 printed", "bars 5 bulk", Gap::NotPrinted),
            ("bars 5 printed", "bars 5", Gap::NotPrinted),
            ("bars 5", "bars 2", Gap::NoScatter),
            (" weakest 36 bars 5", "", Gap::NoScatter),
            ("survived 2000", "survived 999", Gap::Shorter),
            ("at 23\nstays", "at 24\nstays", Gap::Colder),
            (
                "printed at 23",
                "printed at 23 treated annealed",
                Gap::Treated,
            ),
            (
                "printed at 23",
                "printed at 23 treated unsaid",
                Gap::Treated,
            ),
            ("bars 5 printed at 23", "bars 5 printed", Gap::Colder),
            ("weakest 36 bars 5", "plus-minus 15", Gap::NoScatter),
            ("weakest 36 bars 5", "plus-minus 3 bars 2", Gap::NoScatter),
            ("stays 1000", "stays 1000\nwater damp", Gap::Drier),
            (
                "at 23 of Acme | PLA Pro | - | -",
                "at 23 of Acme | PLA | - | -",
                Gap::OtherProduct,
            ),
            (
                "at 23 of Acme | PLA Pro | - | -",
                "at 23 of Acme | PLA Pro | - | blue",
                Gap::OtherVariant,
            ),
        ] {
            let changed = TEXT.replacen(from, to, 1);
            assert_ne!(changed, TEXT, "{from}");
            assert_eq!(ask(&changed, 9.0), Err(gap), "{from}");
        }
    }
}
