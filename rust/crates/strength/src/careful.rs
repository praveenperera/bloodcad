//! The numbers of a limit, each from plain numbers and with every step rounded to the careful side
//!
//! They have no lists of sources and no texts, so that a proof can go through all of their inputs

/// How much weaker than the average the weakest bar may be, where nobody published it
const SCATTER: f64 = 1.5;

/// How many times the published `±` the weakest bar may lie below the average
const SPREADS: f64 = 3.0;

/// How many bars show how far bars of a filament lie apart
pub(crate) const BARS: usize = 3;

/// How many bars a test has where nobody says it, as ISO 527 asks for at least so many
pub(crate) const USUAL_BARS: u32 = 5;

/// The average, divided by 1.5 and rounded down
pub(crate) fn two_thirds(average: f64) -> f64 {
    (average / SCATTER).next_down()
}

/// The average times 1.5, rounded up
pub(crate) fn three_halves(average: f64) -> f64 {
    (average * SCATTER).next_up().min(f64::MAX)
}

/// Up to where bars of this average hold, as far as it is told: the weakest bar, the average divided
/// by 1.5, or the average without three times the `±`, whichever is the least
pub(crate) fn careful_end(average: f64, deviation: Option<f64>, weakest: Option<f64>) -> f64 {
    let mut end = two_thirds(average);
    if let Some(deviation) = deviation {
        // also false for what is no number, which `min` would leave out without a word
        let is_spread = deviation >= 0.0;
        if !is_spread {
            return f64::NEG_INFINITY;
        }
        end = end.min((average - (SPREADS * deviation).next_up()).next_down());
    }
    if let Some(weakest) = weakest {
        end = end.min(weakest);
    }
    end
}

/// Up to how stiff bars of this average may be, as far as it is told: the stiffest bar, 1.5 times
/// the average, or the average plus three times the `±`, whichever is the most
pub(crate) fn stiffest_end(average: f64, deviation: Option<f64>, strongest: Option<f64>) -> f64 {
    let mut end = three_halves(average);
    if let Some(deviation) = deviation {
        let is_spread = deviation >= 0.0;
        if !is_spread {
            return f64::INFINITY;
        }
        end = end.max((average + (SPREADS * deviation).next_up()).next_up());
    }
    if let Some(strongest) = strongest {
        if !strongest.is_finite() {
            return f64::INFINITY;
        }
        end = end.max(strongest);
    }
    end
}

/// How far bars lie apart if this is the standard error of the average of so many, rounded up
pub(crate) fn spread_behind(error: f64, bars: u32) -> f64 {
    let times = f64::from(bars.max(1)).sqrt().next_up();
    (error * times).next_up()
}

/// Two numbers with the exact average of some bars between them, and the weakest bar
pub(crate) fn averages(bars: impl Iterator<Item = f64>) -> Option<([f64; 2], f64, usize)> {
    let (mut low, mut high, mut count) = (0.0, 0.0, 0);
    let mut weakest = f64::INFINITY;
    for bar in bars {
        low = f64::next_down(low + bar);
        high = f64::next_up(high + bar);
        weakest = weakest.min(bar);
        count += 1;
    }
    let of = |sum: f64| sum / count as f64;
    (count > 0).then(|| ([of(low).next_down(), of(high).next_up()], weakest, count))
}

/// What the bar of a test says about a part, by how the test was beside the part
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Worth {
    /// The part takes at least as much
    pub(crate) is_floor: bool,
    /// The part takes at most as much
    pub(crate) is_ceiling: bool,
    /// Nobody knows that the part has it easier, so a low value counts against it
    pub(crate) is_against: bool,
}

impl Worth {
    /// The bar had it like the part
    pub(crate) const SAME: Self = Self::new(true, true, true);
    /// The bar was warmer than the part gets. Such bars are set aside where none of them carries
    pub(crate) const WORSE: Self = Self::new(true, false, false);
    /// The bar had it better
    pub(crate) const BETTER: Self = Self::new(false, true, true);
    /// It had it like the part or worse
    pub(crate) const NOT_BETTER: Self = Self::new(true, false, true);
    /// Nobody knows
    pub(crate) const UNKNOWN: Self = Self::new(false, false, true);
    /// It is of something else
    pub(crate) const NOTHING: Self = Self::new(false, false, false);

    const fn new(is_floor: bool, is_ceiling: bool, is_against: bool) -> Self {
        Self {
            is_floor,
            is_ceiling,
            is_against,
        }
    }

    /// What is left when a test differs from the part in two ways
    pub(crate) fn and(self, other: Self) -> Self {
        Self::new(
            self.is_floor && other.is_floor,
            self.is_ceiling && other.is_ceiling,
            self.is_against && other.is_against,
        )
    }

    /// Whether the test was like the part in every way
    pub(crate) fn is_same(self) -> bool {
        self == Self::SAME
    }
}

/// The careful end from several bars: the lowest one that says anything, if one of them carries
///
/// `counted` is the careful end of each bar with its worth. A bar that only counts against the part
/// can lower the result, and can never make one
pub(crate) fn lowest(counted: impl Iterator<Item = (f64, Worth)>) -> Option<f64> {
    let (mut end, mut has_floor) = (f64::INFINITY, false);
    for (value, worth) in counted {
        // a value that is no number is none that anything holds by
        if value.is_nan() {
            return None;
        }
        has_floor |= worth.is_floor;
        if worth.is_floor || worth.is_against {
            end = end.min(value);
        }
    }
    has_floor.then_some(end)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_careful_end_is_the_least_of_what_is_known() {
        let near = |a: f64, b: f64| (a - b).abs() < 1e-12;
        assert!(near(careful_end(45.0, None, None), 30.0));
        assert!(near(careful_end(45.0, Some(1.0), None), 30.0));
        assert!(near(careful_end(45.0, Some(8.0), None), 21.0));
        assert!(careful_end(45.0, Some(15.0), None) < 0.0);
        assert!(near(careful_end(45.0, Some(8.0), Some(12.0)), 12.0));
        assert!(near(careful_end(45.0, None, Some(40.0)), 30.0));
        assert_eq!(careful_end(45.0, Some(f64::NAN), None), f64::NEG_INFINITY);
        assert_eq!(careful_end(45.0, Some(-1.0), None), f64::NEG_INFINITY);
        assert!(near(stiffest_end(2000.0, None, None), 3000.0));
        assert!(near(stiffest_end(2000.0, Some(400.0), None), 3200.0));
        assert!(near(stiffest_end(2000.0, None, Some(3500.0)), 3500.0));
        assert_eq!(stiffest_end(2000.0, Some(f64::NAN), None), f64::INFINITY);
        assert_eq!(stiffest_end(2000.0, Some(-1.0), None), f64::INFINITY);
    }

    #[test]
    fn the_error_of_an_average_hides_a_wider_spread() {
        let near = |a: f64, b: f64| (a - b).abs() < 1e-12;
        assert!(near(spread_behind(1.0, 4), 2.0) && spread_behind(1.0, 4) > 2.0);
        assert!(near(spread_behind(0.5, 1), 0.5) && spread_behind(0.5, 0) >= 0.5);
        assert_eq!(spread_behind(f64::MAX, 9), f64::INFINITY);
        assert_eq!(
            careful_end(45.0, Some(f64::INFINITY), None),
            f64::NEG_INFINITY
        );
    }

    #[test]
    fn an_average_lies_between_its_two_ends() {
        let ([low, high], weakest, count) = averages([0.1; 10].into_iter()).unwrap();
        assert!(low < 0.1 && 0.1 < high && high - low < 1e-15);
        assert_eq!((weakest, count), (0.1, 10));
        assert_eq!(averages([].into_iter()), None);
    }

    #[test]
    fn evidence_against_lowers_an_end_and_makes_none() {
        let of = |all: &[(f64, Worth)]| lowest(all.iter().copied());
        assert_eq!(of(&[(9.0, Worth::UNKNOWN)]), None);
        assert_eq!(of(&[(9.0, Worth::SAME), (3.0, Worth::BETTER)]), Some(3.0));
        assert_eq!(
            of(&[(9.0, Worth::WORSE), (12.0, Worth::UNKNOWN)]),
            Some(9.0)
        );
        assert_eq!(of(&[(9.0, Worth::SAME), (3.0, Worth::NOTHING)]), Some(9.0));
        assert_eq!(of(&[(9.0, Worth::SAME), (f64::NAN, Worth::SAME)]), None);
        assert_eq!(Worth::WORSE.and(Worth::BETTER), Worth::NOTHING);
    }
}
