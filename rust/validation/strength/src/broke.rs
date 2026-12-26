//! Bars and parts that others printed and broke, against the rules that turn a stress into a word
//!
//! A bar that broke at a load is the only witness that a "holds" at this load is wrong. It says nothing about the sums
//! of a solver, since the pull here comes from the reference

use crate::Trouble;
use crate::answer::{Measure, Range};
use crate::case::{Case, Push};
use crate::judge::{Band, Known};
use crate::point::point;
use crate::words::{Words, digits, rows};

/// A mean says little about a single bar. This is how much weaker one may be
pub const SPREAD: f64 = 1.5;
/// So many times the scatter around a mean a single bar may lie below it
pub const SCATTER: f64 = 3.0;
/// How far a load has to stay below the careful end if nobody states anything else
pub const SAFETY: f64 = 2.0;

/// What a source has to do with the rule for limits
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Role {
    /// The rule comes from these rows, so they cannot prove it
    Chose,
    /// Known before the rule, without a part in it
    Seen,
    /// Looked at only after the rule was written down
    Tests,
}

/// Where a load comes from
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    /// The source prints it
    Printed,
    /// Read off a plot, so less exact than its digits
    Plotted,
    /// From a stress that the source prints
    WorkedOut,
}

/// How the printed lines run from one layer to the next
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Lines {
    /// They cross, so a layer is about as strong in all directions
    Crossed,
    /// Nobody says it, and a check takes them for crossed
    Unsaid,
    /// In every layer the same way. Across them such a part is as weak as across its layers
    OneWay,
}

/// What was done to the bars
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Done {
    /// Pulled apart. What was left beside the notch, in mm2
    Pulled(f64),
    /// Bent, which pulls hard at one side only
    Bent,
}

/// How far below its mean a bar may lie by a scatter that nobody explains, with as many bars as a standard for pulls asks
/// for
fn widest(scatter: f64) -> f64 {
    SCATTER * scatter * 5f64.sqrt()
}

/// The tensile strength of the own plain bars of a source, in MPa
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Strength {
    /// The mean
    pub mean: f64,
    /// The weakest single bar
    pub weakest: Option<f64>,
    /// The scatter around the mean, as the source gives it
    pub scatter: Option<f64>,
}

impl Strength {
    /// The lowest of what the weakest bar bears, of the mean over `SPREAD`, and of the mean less `SCATTER` times the
    /// scatter where no single bars are known. No source here explains its scatter, so it may be the error of the mean, and
    /// then the bars lie further apart by the root of their number
    pub fn careful(self) -> f64 {
        let scatter = self.scatter.map(|own| self.mean - widest(own));
        let known = self.weakest.or(scatter).unwrap_or(f64::INFINITY);
        known.min(self.mean / SPREAD)
    }
}

/// The loads that broke the bars of one row
#[derive(Clone, Debug, PartialEq)]
pub enum Loads {
    /// Of each bar
    Each(Vec<f64>),
    /// Only a mean, which hides the weak ones
    Mean(f64),
}

/// Bars of one kind from one source
#[derive(Clone, Debug, PartialEq)]
pub struct Broke {
    /// The case with the shape, or none for a plain bar
    pub case: Option<String>,
    /// The plastic
    pub plastic: String,
    /// The source
    pub source: String,
    /// What it has to do with the rule
    pub role: Role,
    /// Where the loads come from
    pub origin: Origin,
    /// Pulled or bent
    pub done: Done,
    /// How much stronger the measured section is than the drawn one
    pub real: f64,
    /// How the lines run
    pub lines: Lines,
    /// The strength that a part is judged by: along the layers, or across them where all lines run one way
    pub judged_by: Option<Strength>,
    /// The loads in N
    pub loads: Loads,
}

fn one_of<T: Copy>(row: &mut Words, all: &[(&str, T)]) -> Result<T, Trouble> {
    let word = row.word()?;
    match all.iter().find(|one| one.0 == word) {
        Some(own) => Ok(own.1),
        None => {
            let names: Vec<_> = all.iter().map(|one| one.0).collect();
            Err(row.wrong(&names.join(" or ")))
        }
    }
}

fn maybe(row: &mut Words) -> Result<Option<f64>, Trouble> {
    if row.takes("-") {
        return Ok(None);
    }
    row.above("a number or -").map(Some)
}

impl Broke {
    /// Reads `published/broke.txt`, which explains its own lines
    pub fn parse(text: &str) -> Result<Vec<Self>, Trouble> {
        let mut out = vec![];
        let mut from: Option<(String, Role, Origin)> = None;
        for mut row in rows(text) {
            let first = row.word()?.to_owned();
            if first == "from" {
                let source = row.word()?.to_owned();
                let role = one_of(
                    &mut row,
                    &[
                        ("chose", Role::Chose),
                        ("seen", Role::Seen),
                        ("tests", Role::Tests),
                    ],
                )?;
                let origin = one_of(
                    &mut row,
                    &[
                        ("printed", Origin::Printed),
                        ("plotted", Origin::Plotted),
                        ("worked-out", Origin::WorkedOut),
                    ],
                )?;
                if row.rest().is_empty() {
                    return Err(row.wrong("the table or page"));
                }
                from = Some((source, role, origin));
                continue;
            }
            let Some((source, role, origin)) = from.clone() else {
                return Err(row.wrong("a source before this row"));
            };
            let case = (first != "-").then_some(first);
            let plastic = row.word()?.to_owned();
            let done = match row.word()? {
                "pulled" => Done::Pulled(row.above("an area")?),
                "bent" if case.is_some() => Done::Bent,
                _ => return Err(row.wrong("pulled, or bent with a case")),
            };
            row.want("real")?;
            let real = maybe(&mut row)?.unwrap_or(1.0);
            row.want("lines")?;
            let lines = one_of(
                &mut row,
                &[
                    ("crossed", Lines::Crossed),
                    ("unsaid", Lines::Unsaid),
                    ("one-way", Lines::OneWay),
                ],
            )?;
            row.want("own")?;
            let mean = maybe(&mut row)?;
            row.want("weakest")?;
            let weakest = maybe(&mut row)?;
            let scatter = if row.takes("plus-minus") {
                Some(row.above("a scatter")?)
            } else {
                None
            };
            if mean.is_none() && (weakest.is_some() || scatter.is_some()) {
                return Err(row.wrong("a mean beside the weakest bar or the scatter"));
            }
            if let (Some(mean), Some(scatter)) = (mean, scatter)
                && mean <= widest(scatter)
            {
                return Err(row.wrong("a scatter that leaves a weakest bar"));
            }
            row.want("across")?;
            let across = maybe(&mut row)?;
            row.takes("borrowed");
            let along = mean.map(|mean| Strength {
                mean,
                weakest,
                scatter,
            });
            let judged_by = match lines {
                Lines::Crossed | Lines::Unsaid => along,
                Lines::OneWay => across.map(|mean| Strength {
                    mean,
                    weakest: None,
                    scatter: None,
                }),
            };
            let loads = match row.word()? {
                "loads" => {
                    let mut all = vec![row.above("a load")?];
                    while row.next().is_some() {
                        all.push(row.above("a load")?);
                    }
                    Loads::Each(all)
                }
                "mean" => {
                    let load = row.above("a load")?;
                    row.want("of")?;
                    row.count()?;
                    Loads::Mean(load)
                }
                _ => return Err(row.wrong("loads or mean")),
            };
            row.end()?;
            out.push(Self {
                case,
                plastic,
                source,
                role,
                origin,
                done,
                real,
                lines,
                judged_by,
                loads,
            });
        }
        Ok(out)
    }

    /// The same by the range of a solver for its largest pull over the stiffness, asked with the load of the case
    pub fn by_answer(&self, case: &Case, most: Range) -> (f64, f64) {
        let each = case.stuff.stiffness / whole_load(case) / self.real;
        (most.from * each, most.to * each)
    }

    /// The largest pull in MPa for each N: the least that a right solver may find, and the most. `known` is there for a
    /// row with a case
    pub fn for_each_newton(&self, known: Option<&Known>) -> Option<(f64, f64)> {
        let (low, high) = match (known, self.done) {
            (Some(known), _) => pull_for_each_newton(known, self.lines)?,
            (None, Done::Pulled(area)) => (1.0 / area, 1.0 / area),
            (None, Done::Bent) => return None,
        };
        Some((low / self.real, high / self.real))
    }
}

/// By strain and by stress, 1 mm away from sharp lines and 0.25 mm away, and never less than the balance of forces.
/// Lines that run one way are judged by the limit across the layers, so there the pull across them counts as well
fn pull_for_each_newton(known: &Known, lines: Lines) -> Option<(f64, f64)> {
    let case = known.case;
    let pull = |measure: Measure| -> Option<Band> {
        let (along, across) = known.bands(measure);
        let (along, across) = (along?, across?);
        Some(match lines {
            Lines::Crossed | Lines::Unsaid => along,
            Lines::OneWay => Band {
                low: along.low.max(across.low),
                high: along.high.max(across.high),
            },
        })
    };
    let (strain, stress) = (pull(Measure::Strain)?, pull(Measure::Stress)?);
    let floor = match lines {
        Lines::Crossed | Lines::Unsaid => known.floor.0,
        Lines::OneWay => [known.floor.0, known.floor.1]
            .into_iter()
            .flatten()
            .reduce(f64::max),
    };
    let low = strain.low.min(stress.low).max(floor.unwrap_or(0.0));
    let high = strain.high.max(stress.high).max(low);
    let each = case.stuff.stiffness / whole_load(case);
    Some((low * each, high * each))
}

/// All loads of a case grow together, and the stress with them. This is what they come to, in N
fn whole_load(case: &Case) -> f64 {
    case.loads
        .iter()
        .fold(point(0.0, 0.0, 0.0), |sum, (_, push)| match push {
            Push::Force(way) => sum + *way,
            Push::Pressure(_) | Push::Twist { .. } => sum,
        })
        .len()
}

/// What the rules would have said about some broken bars, each at the load that broke it
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Rate {
    /// So many times more than its load with a safety of 1 each bar bore, by the most that a right solver finds. Below 1
    /// it broke at a load that the rule allows
    pub bore: Vec<f64>,
    /// The same by the least
    pub at_least: Vec<f64>,
}

impl Rate {
    /// Adds the single bars of a row. Rows without an own strength say nothing, nor do those with a mean alone
    pub fn add(&mut self, row: &Broke, each: (f64, f64)) -> bool {
        let (Some(strength), Loads::Each(loads)) = (row.judged_by, &row.loads) else {
            return false;
        };
        for load in loads {
            self.bore.push(load * each.1 / strength.careful());
            self.at_least.push(load * each.0 / strength.careful());
        }
        true
    }

    /// How many bars broke at a load that gets a "holds" with a safety
    pub fn wrong(all: &[f64], safety: f64) -> usize {
        all.iter().filter(|bore| **bore * safety <= 1.0).count()
    }

    /// The least, the middle and the most of some numbers
    pub fn spread(all: &[f64]) -> String {
        let mut all = all.to_vec();
        all.sort_by(f64::total_cmp);
        match all.last() {
            None => "-".into(),
            Some(last) => {
                let middle = all[(all.len() - 1) / 2];
                [all[0], middle, *last]
                    .map(|one| digits(one, 2))
                    .join(" / ")
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = "from one tests printed Table 4
- PLA pulled 10 real 1 lines crossed own 60 weakest 30 across - loads 290 310 900
- PLA pulled 10 real 1 lines crossed own 60 weakest - plus-minus 5.3666 across - loads 230 250
- PLA pulled 10 real 1.1 lines one-way own 60 weakest 30 across 15 borrowed loads 99
from two chose plotted Figure 1
- PLA pulled 10 real - lines one-way own 60 weakest 30 across - loads 99
- PLA pulled 10 real - lines crossed own 60 weakest - across - mean 99 of 3";

    #[test]
    fn finds_bars_that_broke_at_an_allowed_load() {
        let rows = Broke::parse(TEXT).unwrap();
        let mut rate = Rate::default();
        let used: Vec<bool> = rows
            .iter()
            .map(|row| rate.add(row, row.for_each_newton(None).unwrap()))
            .collect();
        assert_eq!(used, [true, true, true, false, false]);
        // 29 of 30, 31 of 30, 90 of 30, 23 of 60 - 3 x 12 with 12 as 5.3666 times the root of five, 25 of the same, 9 of 15 / 1.5
        let wanted = [0.9667, 1.0333, 3.0, 0.9583, 1.0417, 0.9];
        for (own, wanted) in rate.bore.iter().zip(wanted) {
            assert!((own - wanted).abs() < 1e-3, "{own} is not {wanted}");
        }
        assert_eq!(rate.bore.len(), 6);
        assert_eq!(Rate::wrong(&rate.bore, 1.0), 3);
        assert_eq!(Rate::wrong(&rate.bore, SAFETY), 0);
        assert_eq!(Rate::spread(&rate.bore), "0.9 / 0.97 / 3");
    }

    #[test]
    fn refuses_what_it_does_not_understand() {
        for (old, new) in [
            ("tests", "proves"),
            ("Table 4", ""),
            ("lines crossed", "lines wavy"),
            ("own 60 weakest 30", "own - weakest 30"),
            ("loads 290 310 900", "loads"),
            ("- PLA pulled 10", "- PLA bent"),
            ("from one tests printed Table 4\n", ""),
        ] {
            let text = TEXT.replacen(old, new, 1);
            assert!(Broke::parse(&text).is_err(), "{old} as {new}");
        }
    }
}
