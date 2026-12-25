//! Points whose places follow from rules, such as distances and angles between them

mod solve;

use std::f64::consts::PI;
use std::fmt;

use crate::budget::Limit;
use crate::chosen::Mark;
use crate::error::ShapeError;
use crate::field::is_in_reach;
use crate::tolerance::SPECK;
use crate::trig::{atan2, sin_cos_degrees};
use crate::vector::{V2, v2};
use solve::{Conditions, moved_until_met, rank};

/// A point of a [`Sketch`]
///
/// It works in the sketch that made it and in one that began with the same guesses, where it means
/// the same point. Every other sketch refuses it
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pin {
    row: usize,
    mark: Mark,
}

/// A condition between points of a sketch. Lengths are in mm, angles in degrees
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SketchRule {
    /// The point lies there
    At {
        /// The point
        pin: Pin,
        /// Its place
        place: V2,
    },
    /// Both points have the same y
    #[expect(missing_docs, reason = "the two points")]
    Horizontal { a: Pin, b: Pin },
    /// Both points have the same x
    #[expect(missing_docs, reason = "the two points")]
    Vertical { a: Pin, b: Pin },
    /// The points are this far apart
    #[expect(missing_docs, reason = "the two points and the way between them")]
    Distance { a: Pin, b: Pin, length: f64 },
    /// `pin` lies on the endless line through `a` and `b`
    #[expect(missing_docs, reason = "the line above has them")]
    OnLine { pin: Pin, a: Pin, b: Pin },
    /// `a` is as far from `b` as `c` is from `d`
    #[expect(missing_docs, reason = "the line above has them")]
    EqualLength { a: Pin, b: Pin, c: Pin, d: Pin },
    /// The counterclockwise angle from the direction a-b to the direction c-d
    #[expect(missing_docs, reason = "the line above has them")]
    Angle {
        a: Pin,
        b: Pin,
        c: Pin,
        d: Pin,
        degrees: f64,
    },
}

/// Why a sketch has no solution
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SketchError {
    /// A number that is not finite or lies beyond [`REACH`](crate::REACH)
    OutOfReach,
    /// A rule names a point of another sketch
    UnknownPin,
    /// No position near the starting guess meets all rules
    Conflict {
        /// The rule that is farthest from being met there
        rule: SketchRule,
        /// By how much, in mm, or in degrees for an angle
        off: f64,
    },
    /// The budget of the run is used up
    OverBudget(Limit),
}

impl From<Limit> for SketchError {
    fn from(limit: Limit) -> Self {
        Self::OverBudget(limit)
    }
}

impl fmt::Display for SketchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::OutOfReach => {
                f.write_str("a number is not finite or lies farther than 1 km from the origin")
            }
            Self::UnknownPin => f.write_str("a rule names a point of another sketch"),
            Self::Conflict { rule, off } => {
                let unit = match rule {
                    SketchRule::Angle { .. } => "degrees",
                    _ => "mm",
                };
                write!(
                    f,
                    "no places near the guesses meet all rules, and one is off by {off} {unit}"
                )
            }
            Self::OverBudget(limit) => ShapeError::from(*limit).fmt(f),
        }
    }
}

impl std::error::Error for SketchError {}

/// Points at a starting guess, with rules for their final places
#[derive(Clone, Debug, Default)]
pub struct Sketch {
    pins: Pins,
    rules: Vec<SketchRule>,
}

/// Points that a [`Pin`] can name
#[derive(Clone, Debug, Default)]
struct Pins {
    places: Vec<V2>,
    /// For each point a digest of the guesses up to and including it
    marks: Vec<Mark>,
}

impl Pins {
    fn row_of(&self, pin: Pin) -> Result<usize, SketchError> {
        if self.marks.get(pin.row) == Some(&pin.mark) {
            Ok(pin.row)
        } else {
            Err(SketchError::UnknownPin)
        }
    }
}

/// Places that meet every rule
#[derive(Clone, Debug)]
pub struct Solved {
    pins: Pins,
    freedom: usize,
}

/// The largest error of a rule in a solved sketch, in mm or radians
const MET: f64 = 1e-9;

impl Sketch {
    /// An empty sketch
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a point near the place where it is expected
    pub fn pin(&mut self, guess: V2) -> Pin {
        let before = self.pins.marks.last().copied().unwrap_or(Mark::START);
        let mark = before.stirred(guess.x.to_bits()).stirred(guess.y.to_bits());
        let row = self.pins.places.len();
        self.pins.places.push(guess);
        self.pins.marks.push(mark);
        Pin { row, mark }
    }

    /// Adds a condition
    pub fn require(&mut self, rule: SketchRule) {
        self.rules.push(rule);
    }

    /// Moves the points until every rule holds, starting from the guesses
    ///
    /// Damped least squares. With several solutions it finds one near the guess. Built for sketches
    /// of up to a few dozen points, as each step solves a dense system
    pub fn solve(&self) -> Result<Solved, SketchError> {
        let guesses = &self.pins.places;
        if !guesses.iter().all(|p| p.is_in_reach()) {
            return Err(SketchError::OutOfReach);
        }
        let rules = self
            .rules
            .iter()
            .map(|r| r.checked(&self.pins))
            .collect::<Result<Vec<_>, _>>()?;
        let conditions = Conditions(&rules);
        let errors = conditions.errors(guesses);
        if !errors.iter().map(|e| e * e).sum::<f64>().is_finite() {
            return Err(SketchError::OutOfReach);
        }
        let places = moved_until_met(&conditions, guesses)?;
        if !places.iter().all(|p| p.is_in_reach()) {
            return Err(SketchError::OutOfReach);
        }
        let off = |rule: &Condition| rule.off(&places);
        let farthest = self
            .rules
            .iter()
            .zip(rules.iter().map(off))
            .max_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((&rule, off)) = farthest
            && (off > MET || off.is_nan())
        {
            let off = match rule {
                SketchRule::Angle { .. } => off.to_degrees(),
                _ => off,
            };
            return Err(SketchError::Conflict { rule, off });
        }
        let freedom = 2 * places.len() - rank(conditions.slopes(&places)?)?;
        Ok(Solved {
            pins: Pins {
                places,
                marks: self.pins.marks.clone(),
            },
            freedom,
        })
    }
}

impl Solved {
    /// Where a point ended up
    pub fn place(&self, pin: Pin) -> Result<V2, SketchError> {
        self.pins.row_of(pin).map(|row| self.pins.places[row])
    }

    /// How many directions the rules leave open. 0 means that they fix every point
    pub fn freedom(&self) -> usize {
        self.freedom
    }
}

/// The larger one, or no number if one of them is none
fn larger(a: f64, b: f64) -> f64 {
    if a >= b || a.is_nan() { a } else { b }
}

/// A rule whose points are known to belong to the sketch, by their rows
#[derive(Clone, Copy)]
enum Condition {
    At(usize, V2),
    Horizontal([usize; 2]),
    Vertical([usize; 2]),
    Distance([usize; 2], f64),
    OnLine(usize, [usize; 2]),
    EqualLength([usize; 4]),
    Angle([usize; 4], f64),
}

impl SketchRule {
    fn checked(self, pins: &Pins) -> Result<Condition, SketchError> {
        let row = |pin| pins.row_of(pin);
        let value = |x: f64| is_in_reach(x).then_some(x).ok_or(SketchError::OutOfReach);
        Ok(match self {
            Self::At { pin, place } => {
                if !place.is_in_reach() {
                    return Err(SketchError::OutOfReach);
                }
                Condition::At(row(pin)?, place)
            }
            Self::Horizontal { a, b } => Condition::Horizontal([row(a)?, row(b)?]),
            Self::Vertical { a, b } => Condition::Vertical([row(a)?, row(b)?]),
            Self::Distance { a, b, length } => {
                Condition::Distance([row(a)?, row(b)?], value(length)?)
            }
            Self::OnLine { pin, a, b } => Condition::OnLine(row(pin)?, [row(a)?, row(b)?]),
            Self::EqualLength { a, b, c, d } => {
                Condition::EqualLength([row(a)?, row(b)?, row(c)?, row(d)?])
            }
            Self::Angle {
                a,
                b,
                c,
                d,
                degrees,
            } => Condition::Angle([row(a)?, row(b)?, row(c)?, row(d)?], value(degrees)?),
        })
    }
}

impl Condition {
    /// The points that can change whether it is met
    fn rows(&self) -> impl Iterator<Item = usize> {
        let (first, rest): (Option<usize>, &[usize]) = match self {
            Self::At(pin, _) => (Some(*pin), &[]),
            Self::Horizontal(ends) | Self::Vertical(ends) | Self::Distance(ends, _) => (None, ends),
            Self::OnLine(pin, ends) => (Some(*pin), ends),
            Self::EqualLength(all) | Self::Angle(all, _) => (None, all),
        };
        first.into_iter().chain(rest.iter().copied())
    }

    /// How far the places are from meeting it
    fn errors(&self, at: &[V2]) -> impl Iterator<Item = f64> + use<> {
        let way = |a: usize, b: usize| at[b] - at[a];
        let (first, second) = match *self {
            Self::At(pin, place) => (at[pin].x - place.x, Some(at[pin].y - place.y)),
            Self::Horizontal([a, b]) => (way(a, b).y, None),
            Self::Vertical([a, b]) => (way(a, b).x, None),
            Self::Distance([a, b], length) => (way(a, b).len() - length, None),
            Self::OnLine(pin, [a, b]) => {
                let along = way(a, b);
                let long = along.len();
                // both ends in one place have no line, and every point counts as on it
                let left = if long > 0.0 {
                    along.cross(at[pin] - at[a]) / long
                } else {
                    0.0
                };
                (left, None)
            }
            Self::EqualLength([a, b, c, d]) => (way(a, b).len() - way(c, d).len(), None),
            Self::Angle([a, b, c, d], degrees) => {
                let (u, v) = (way(a, b), way(c, d));
                // a collapsed leg has no direction; keeping this below SPECK avoids a step jump
                // inside the finite-difference window of any accepted solution
                let err = if u.len() <= 2.0 * solve::NUDGE || v.len() <= 2.0 * solve::NUDGE {
                    PI
                } else {
                    let (sin, cos) = sin_cos_degrees(degrees);
                    let turned = v2(u.x * cos - u.y * sin, u.x * sin + u.y * cos);
                    atan2(turned.cross(v), turned.dot(v))
                };
                (err, None)
            }
        };
        std::iter::once(first).chain(second)
    }

    /// How far the places are from meeting this rule, refusing collapsed angle legs
    fn off(&self, at: &[V2]) -> f64 {
        if let Self::Angle([a, b, c, d], _) = *self
            && ((at[b] - at[a]).len() < SPECK || (at[d] - at[c]).len() < SPECK)
        {
            return PI;
        }
        self.errors(at).map(f64::abs).fold(0.0, larger)
    }
}
