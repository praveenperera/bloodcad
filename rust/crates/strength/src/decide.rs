//! From numbers to a verdict
//!
//! Numbers are compared with a limit in one place, [`Standing::of`], and nowhere else.
//! What follows from the outcome is a pure function over small enums

use std::fmt;

/// The answer to a question about strength
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Verdict {
    /// The whole range, times the safety, stays below the careful end of every limit, and all of it
    /// lies within the model
    Holds,
    /// Even the lower end of the range, times the safety, is above what bars take on average
    Fails,
    /// The range crosses a limit, or the numbers are not good enough to decide
    NotClear,
    /// The model does not cover the question, or there is no evidence for a limit
    NotSupported,
}

impl Verdict {
    /// The name in reports
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Holds => "holds",
            Self::Fails => "fails",
            Self::NotClear => "not_clear",
            Self::NotSupported => "not_supported",
        }
    }
}

impl fmt::Display for Verdict {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Between which two values a computed number lies. Both are finite, zero or more, and in order
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Range {
    low: f64,
    high: f64,
}

impl Range {
    /// Nothing for ends that are no numbers, infinite, below zero or in the wrong order
    pub fn new(low: f64, high: f64) -> Option<Self> {
        // each comparison is false for a value that is no number
        let is_range = low >= 0.0 && low <= high && high < f64::INFINITY;
        is_range.then_some(Self { low, high })
    }

    /// The lower end
    pub fn low(self) -> f64 {
        self.low
    }

    /// The higher end
    pub fn high(self) -> f64 {
        self.high
    }

    /// The smallest range that has both of these in it
    #[must_use]
    pub fn hull(self, other: Self) -> Self {
        Self {
            low: self.low.min(other.low),
            high: self.high.max(other.high),
        }
    }
}

/// How many times its load a part has to take. Finite, and 1 or more
#[derive(Clone, Copy, Debug, PartialEq, PartialOrd)]
pub struct Safety(f64);

impl Safety {
    /// What counts unless somebody asks for another one
    pub const USUAL: Self = Self(2.0);

    /// Nothing for a factor below 1, one without end, or one that is no number
    pub fn new(times: f64) -> Option<Self> {
        (1.0..f64::INFINITY).contains(&times).then_some(Self(times))
    }

    /// The factor
    pub fn times(self) -> f64 {
        self.0
    }
}

/// What a limit is known to be. Both ends are finite and above zero, and the careful one is not the
/// larger one
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LimitRange {
    careful: f64,
    average: f64,
}

impl LimitRange {
    /// Nothing for ends that are no numbers, infinite, zero or below, or in the wrong order
    pub fn new(careful: f64, average: f64) -> Option<Self> {
        let is_range = careful > 0.0 && careful <= average && average < f64::INFINITY;
        is_range.then_some(Self { careful, average })
    }

    /// Up to here it holds
    pub fn careful(self) -> f64 {
        self.careful
    }

    /// Bars may have carried nothing, so nothing holds by it
    pub(crate) fn is_nothing(self) -> bool {
        self.careful <= f64::MIN_POSITIVE
    }

    /// Above this it breaks
    pub fn average(self) -> f64 {
        self.average
    }
}

/// Where a range lies, beside a limit
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Standing {
    /// All of it is below the careful end
    Below,
    /// It is not clear
    Crosses,
    /// All of it is above the average
    Above,
}

impl Standing {
    /// Compares a range, times the safety, with a limit
    ///
    /// Each product is rounded away from the answer that it would give, so a range that only just
    /// touches a limit crosses it. A product too large for a number is above every limit
    pub fn of(range: Range, safety: Safety, limit: LimitRange) -> Self {
        let most = (range.high * safety.0).next_up();
        let least = (range.low * safety.0).next_down();
        if most <= limit.careful {
            Self::Below
        } else if least > limit.average {
            Self::Above
        } else {
            Self::Crosses
        }
    }
}

/// What came of looking at one thing that may break or move
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Finding {
    /// There is a range and a limit
    Stands(Standing),
    /// The computation gave no range that can be relied on
    NoRange,
    /// There is no evidence for a limit, so nothing can be compared
    NoLimit,
}

impl Finding {
    /// What two of them say together about one limit. What breaks by one breaks, and nothing holds by
    /// one alone
    pub(crate) fn and(self, other: Self) -> Self {
        let bad = |f: Self| match f {
            Self::Stands(Standing::Below) => 0,
            Self::Stands(Standing::Crosses) => 1,
            Self::NoRange => 2,
            Self::NoLimit => 3,
            Self::Stands(Standing::Above) => 4,
        };
        if bad(self) < bad(other) { other } else { self }
    }

    /// The same where a limit may tell what breaks and must not tell what holds
    pub(crate) fn at_best_not_clear(self) -> Self {
        match self {
            Self::Stands(Standing::Below) => Self::Stands(Standing::Crosses),
            other => other,
        }
    }
}

/// Whether the model covers how the part behaves
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Coverage {
    /// All of it
    Within,
    /// Nobody can tell
    Unclear,
    /// It does not, as when a part bends into another shape
    Outside,
}

/// Everything that has to be looked at for one question
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Findings {
    /// Whether the model covers the part and the way that it bends
    pub coverage: Coverage,
    /// The plastic itself, along the layers
    pub lines: Finding,
    /// What is only stuck together: layer on layer, and the lines of walls side by side
    pub bonds: Finding,
    /// How far the load moves the part, if somebody asked for a limit of that
    pub moves: Option<Finding>,
}

/// The verdict that follows from all findings
///
/// - A part that the model does not cover is `NotSupported`, whatever the numbers say
/// - One thing that breaks is enough for `Fails`, even if there is no evidence for another one
/// - After that, a missing limit is `NotSupported`, and a range that decides nothing is `NotClear`
/// - `Holds` is left only when everything is covered and stands below its limit
pub fn decide(found: Findings) -> Verdict {
    if found.coverage == Coverage::Outside {
        return Verdict::NotSupported;
    }
    let is_within = found.coverage == Coverage::Within;
    // something that nobody asked for cannot be in the way
    let moves = found.moves.unwrap_or(Finding::Stands(Standing::Below));
    let all = [found.lines, found.bonds, moves];
    let is_any = |wanted: Finding| all.contains(&wanted);
    if is_within && is_any(Finding::Stands(Standing::Above)) {
        Verdict::Fails
    } else if is_any(Finding::NoLimit) {
        Verdict::NotSupported
    } else if is_within && all == [Finding::Stands(Standing::Below); 3] {
        Verdict::Holds
    } else {
        Verdict::NotClear
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EVERY: [Finding; 5] = [
        Finding::Stands(Standing::Below),
        Finding::Stands(Standing::Crosses),
        Finding::Stands(Standing::Above),
        Finding::NoRange,
        Finding::NoLimit,
    ];

    fn all_findings() -> Vec<Findings> {
        let mut all = Vec::new();
        for coverage in [Coverage::Within, Coverage::Unclear, Coverage::Outside] {
            for lines in EVERY {
                for bonds in EVERY {
                    for moves in EVERY.map(Some).into_iter().chain([None]) {
                        all.push(Findings {
                            coverage,
                            lines,
                            bonds,
                            moves,
                        });
                    }
                }
            }
        }
        all
    }

    #[test]
    fn only_a_part_that_is_covered_and_below_every_limit_holds() {
        let below = Finding::Stands(Standing::Below);
        let holds: Vec<Findings> = all_findings()
            .into_iter()
            .filter(|&f| decide(f) == Verdict::Holds)
            .collect();
        let bare = Findings {
            coverage: Coverage::Within,
            lines: below,
            bonds: below,
            moves: None,
        };
        let asked = Findings {
            moves: Some(below),
            ..bare
        };
        assert_eq!(holds, [asked, bare]);
    }

    #[test]
    fn missing_evidence_hides_no_failure() {
        let found = Findings {
            coverage: Coverage::Within,
            lines: Finding::Stands(Standing::Above),
            bonds: Finding::NoLimit,
            moves: None,
        };
        assert_eq!(decide(found), Verdict::Fails);
        let below = Findings {
            lines: Finding::Stands(Standing::Below),
            ..found
        };
        assert_eq!(decide(below), Verdict::NotSupported);
        let outside = Findings {
            coverage: Coverage::Outside,
            ..found
        };
        assert_eq!(decide(outside), Verdict::NotSupported);
    }

    #[test]
    fn a_range_that_touches_its_limit_crosses_it() {
        let limit = LimitRange::new(10.0, 15.0).unwrap();
        let of = |low, high| Standing::of(Range::new(low, high).unwrap(), Safety::USUAL, limit);
        assert_eq!(of(1.0, 4.999), Standing::Below);
        assert_eq!(of(1.0, 5.0), Standing::Crosses);
        assert_eq!(of(7.5, 9.0), Standing::Crosses);
        assert_eq!(of(7.501, 9.0), Standing::Above);
        assert_eq!(of(7.501, f64::MAX), Standing::Above);
        assert_eq!(of(1.0, f64::MAX), Standing::Crosses);
    }

    #[test]
    fn nothing_is_made_from_what_is_no_number() {
        assert_eq!(Range::new(f64::NAN, 1.0), None);
        assert_eq!(Range::new(0.0, f64::NAN), None);
        assert_eq!(Range::new(0.0, f64::INFINITY), None);
        assert_eq!(Range::new(-1.0, 1.0), None);
        assert_eq!(Range::new(2.0, 1.0), None);
        assert_eq!(LimitRange::new(0.0, 1.0), None);
        assert_eq!(LimitRange::new(f64::NAN, 1.0), None);
        assert_eq!(LimitRange::new(1.0, f64::INFINITY), None);
        assert_eq!(Safety::new(0.99), None);
        assert_eq!(Safety::new(f64::NAN), None);
        assert_eq!(Safety::new(f64::INFINITY), None);
    }
}
