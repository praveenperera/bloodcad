//! Proofs that Kani checks for every input in a range, not only for some of them
//!
//! They run on the functions that answers come from, not on copies. A claim about exact products
//! is compared with whole numbers, as a second rounded product would agree with the first one also
//! where both are wrong
//!
//! One assumption is about how they are built. The solver brings a library with code in assembly, which
//! Kani cannot read, so it runs with `--ignore-global-asm`. No proof here reaches that code: a call to it
//! has no body for Kani, and it fails every proof that can reach such a call

use crate::careful::{
    Worth, averages, careful_end, lowest, spread_behind, stiffest_end, three_halves, two_thirds,
};
use crate::decide::{
    Coverage, Finding, Findings, LimitRange, Range, Safety, Standing, Verdict, decide,
};

fn any_range() -> Range {
    let range = Range::new(kani::any(), kani::any());
    kani::assume(range.is_some());
    range.unwrap()
}

fn any_limit() -> LimitRange {
    let limit = LimitRange::new(kani::any(), kani::any());
    kani::assume(limit.is_some());
    limit.unwrap()
}

fn any_finding() -> Finding {
    match kani::any::<u8>() {
        0 => Finding::Stands(Standing::Below),
        1 => Finding::Stands(Standing::Crosses),
        2 => Finding::Stands(Standing::Above),
        3 => Finding::NoRange,
        _ => Finding::NoLimit,
    }
}

fn any_findings() -> Findings {
    Findings {
        coverage: match kani::any::<u8>() {
            0 => Coverage::Within,
            1 => Coverage::Unclear,
            _ => Coverage::Outside,
        },
        lines: any_finding(),
        bonds: any_finding(),
        moves: kani::any::<bool>().then(any_finding),
    }
}

/// What a caller may have asked for: the least, the usual one and more
const SAFETIES: [f64; 3] = [1.0, 2.0, 3.0];
const BELOW: Finding = Finding::Stands(Standing::Below);
const ABOVE: Finding = Finding::Stands(Standing::Above);

/// Every bit pattern is a range, or refused, and nothing is repaired
#[kani::proof]
fn a_range_is_finite_and_in_order() {
    let (low, high): (f64, f64) = (kani::any(), kani::any());
    let is_good = low.is_finite() && high.is_finite() && low >= 0.0 && low <= high;
    let range = Range::new(low, high);
    assert_eq!(range.is_some(), is_good);
    if let Some(range) = range {
        assert!(range.low() == low && range.high() == high);
    }
    kani::cover!(is_good);
    kani::cover!(low.is_nan() && high.is_finite());
}

/// The same for a limit, which is never zero
#[kani::proof]
fn a_limit_is_finite_and_above_zero() {
    let (careful, average): (f64, f64) = (kani::any(), kani::any());
    let is_good = careful.is_finite() && average.is_finite() && careful > 0.0 && careful <= average;
    let limit = LimitRange::new(careful, average);
    assert_eq!(limit.is_some(), is_good);
    if let Some(limit) = limit {
        assert!(limit.careful() == careful && limit.average() == average);
    }
    kani::cover!(is_good);
}

/// The same for a safety, which never makes a load smaller
#[kani::proof]
fn a_safety_is_finite_and_at_least_one() {
    let times: f64 = kani::any();
    let safety = Safety::new(times);
    assert_eq!(safety.is_some(), times.is_finite() && times >= 1.0);
    if let Some(safety) = safety {
        assert!(safety.times() == times);
    }
    kani::cover!(safety.is_some());
}

/// Two ranges together leave out nothing of either
#[kani::proof]
fn a_hull_has_both_in_it() {
    let (a, b) = (any_range(), any_range());
    let both = a.hull(b);
    assert!(both.low() <= a.low() && both.low() <= b.low());
    assert!(both.high() >= a.high() && both.high() >= b.high());
    assert!(Range::new(both.low(), both.high()) == Some(both));
}

/// What a finite positive number is: `mantissa * 2^exponent`
fn parts(x: f64) -> (u64, i32) {
    let bits = x.to_bits();
    let exponent = ((bits >> 52) & 0x7ff) as i32;
    let fraction = bits & ((1 << 52) - 1);
    if exponent == 0 {
        (fraction, -1074)
    } else {
        (fraction | 1 << 52, exponent - 1075)
    }
}

/// Whether `a * times / 4 < b`, in whole numbers. `times` has a few bits only
fn is_less(a: f64, times: u8, b: f64) -> bool {
    let ((a, i), (b, j)) = (parts(a), parts(b));
    let (a, i) = (u128::from(a) * u128::from(times), i - 2);
    let b = u128::from(b);
    if a == 0 {
        return b > 0;
    }
    // both have at most 61 bits, so a shift by more than 64 decides
    if i >= j {
        i - j <= 64 && a << (i - j) < b
    } else {
        j - i > 64 && b > 0 || j - i <= 64 && a < b << (j - i)
    }
}

/// Whether `a * times / 4 > b`, in whole numbers
fn is_more(a: f64, times: u8, b: f64) -> bool {
    let ((a, i), (b, j)) = (parts(a), parts(b));
    let (a, i) = (u128::from(a) * u128::from(times), i - 2);
    let b = u128::from(b);
    if a == 0 {
        return false;
    }
    if i >= j {
        i - j > 64 || a << (i - j) > b
    } else {
        b == 0 || j - i <= 64 && a > b << (j - i)
    }
}

/// The claims about one safety, given in quarters
fn stands_right(quarters: u8) {
    let safety = Safety::new(f64::from(quarters) / 4.0).unwrap();
    let (range, limit) = (any_range(), any_limit());
    let standing = Standing::of(range, safety, limit);
    match standing {
        Standing::Below => assert!(is_less(range.high(), quarters, limit.careful())),
        Standing::Above => assert!(is_more(range.low(), quarters, limit.average())),
        Standing::Crosses => {}
    }
    kani::cover!(standing == Standing::Below);
    kani::cover!(standing == Standing::Crosses);
    kani::cover!(standing == Standing::Above);
    // also with a load so large that its product is no number any more
    kani::cover!(quarters == 4 || range.high() * safety.times() == f64::INFINITY);
}

/// No load that is too much becomes `Below` by rounding, by overflow or close to zero, and none that
/// is not becomes `Above`. The safety is a number here, as two unknown factors are too much for the
/// solver. For any safety there is `below_is_below` in Lean, over a model of rounding
macro_rules! stands_right {
    ($($name:ident $quarters:literal)*) => {$(
        #[kani::proof]
        fn $name() {
            stands_right($quarters);
        }
    )*};
}
stands_right! {
    stands_right_with_1 4
    stands_right_with_1_and_a_half 6
    stands_right_with_2 8
    stands_right_with_3 12
    stands_right_with_5 20
    stands_right_with_10 40
}

/// More load, a wider range, more safety or a weaker plastic never makes an answer better
fn harder_is_never_better(times: f64, more: f64) {
    let (easy, hard) = (any_range(), any_range());
    let (limit, weaker) = (any_limit(), any_limit());
    let (safety, safer) = (Safety::new(times).unwrap(), Safety::new(more).unwrap());
    if hard.high() >= easy.high() && weaker.careful() <= limit.careful() {
        let is_below = Standing::of(hard, safer, weaker) == Standing::Below;
        assert!(!is_below || Standing::of(easy, safety, limit) == Standing::Below);
        kani::cover!(is_below);
    }
    // and what breaks goes on breaking
    if hard.low() >= easy.low() && weaker.average() <= limit.average() {
        let is_above = Standing::of(easy, safety, limit) == Standing::Above;
        assert!(!is_above || Standing::of(hard, safer, weaker) == Standing::Above);
        kani::cover!(is_above);
    }
}

#[kani::proof]
fn more_load_is_never_better() {
    harder_is_never_better(2.0, 2.0);
}
#[kani::proof]
fn more_safety_is_never_better() {
    harder_is_never_better(2.0, 3.0);
}
#[kani::proof]
fn a_little_more_safety_is_never_better() {
    harder_is_never_better(1.0, 1.0_f64.next_up());
}

/// The whole table: what holds is covered, and stands below every limit that was asked for
#[kani::proof]
fn only_what_is_all_below_holds() {
    let found = any_findings();
    let verdict = decide(found);
    let all_below = found.lines == BELOW && found.bonds == BELOW;
    let still = found.moves.is_none() || found.moves == Some(BELOW);
    let is_within = found.coverage == Coverage::Within;
    assert_eq!(verdict == Verdict::Holds, is_within && all_below && still);
    let breaks = found.lines == ABOVE || found.bonds == ABOVE || found.moves == Some(ABOVE);
    assert_eq!(verdict == Verdict::Fails, is_within && breaks);
    let nothing_known = found.lines == Finding::NoLimit
        || found.bonds == Finding::NoLimit
        || found.moves == Some(Finding::NoLimit);
    if nothing_known && !(is_within && breaks) || found.coverage == Coverage::Outside {
        assert_eq!(verdict, Verdict::NotSupported);
    }
    kani::cover!(verdict == Verdict::Holds);
    kani::cover!(verdict == Verdict::Fails);
    kani::cover!(verdict == Verdict::NotClear);
    kani::cover!(verdict == Verdict::NotSupported);
}

/// From any bit patterns to `Holds`: all of them were numbers, in order, and the whole range times
/// the safety is below the careful end, for the lines, for the bonds and for how far the part moves.
/// A limit of movement is compared as it is asked, so its safety is 1
#[kani::proof]
fn no_odd_number_holds() {
    let (low, high): (f64, f64) = (kani::any(), kani::any());
    let (careful, average): (f64, f64) = (kani::any(), kani::any());
    let place = kani::any::<u8>() % 3;
    let times = match place {
        2 => 1.0,
        _ => SAFETIES[usize::from(kani::any::<u8>() % 3)],
    };
    let finding = match (Range::new(low, high), LimitRange::new(careful, average)) {
        (_, None) => Finding::NoLimit,
        (None, _) => Finding::NoRange,
        (Some(range), Some(limit)) => match Safety::new(times) {
            None => return,
            Some(safety) => Finding::Stands(Standing::of(range, safety, limit)),
        },
    };
    let mut found = any_findings();
    match place {
        0 => found.lines = finding,
        1 => found.bonds = finding,
        _ => found.moves = Some(finding),
    }
    if decide(found) == Verdict::Holds {
        assert!(low >= 0.0 && low <= high && high < f64::INFINITY);
        assert!(times >= 1.0 && times < f64::INFINITY);
        assert!(careful > 0.0 && careful <= average && average < f64::INFINITY);
        assert!(high * times < careful);
        kani::cover!(place == 0);
        kani::cover!(place == 1);
        kani::cover!(place == 2);
    }
}

/// Numbers with a positive sign bit (`+0.0` up, excluding `-0.0` whose sign bit is set) are in the
/// order of their bits, so the proofs over lists in Verus, which see only bits, speak about these
/// numbers. `V3::len()` in the solver produces `+0.0` or positive values, whereas `Range::new`
/// accepts `-0.0` because `-0.0 >= 0.0`
#[kani::proof]
fn bits_keep_the_order() {
    let (a, b): (f64, f64) = (kani::any(), kani::any());
    kani::assume(a.is_sign_positive() && !a.is_nan());
    kani::assume(b.is_sign_positive() && !b.is_nan());
    assert_eq!(a < b, a.to_bits() < b.to_bits());
    assert_eq!(a == b, a.to_bits() == b.to_bits());
    // `-0.0` has its sign bit set and does not share the ordering of `+0.0`
    assert!((-0.0_f64).to_bits() > 1.0_f64.to_bits());
    kani::cover!(a < b);
}

/// A number from outside, as a source could give it
fn any_told() -> Option<f64> {
    kani::any::<bool>().then(kani::any)
}

fn any_worth() -> Worth {
    Worth {
        is_floor: kani::any(),
        is_ceiling: kani::any(),
        is_against: kani::any(),
    }
}

/// The careful end is not above two thirds of the average, nor above the weakest bar, and it is no
/// number above zero where the `±` is none
#[kani::proof]
fn a_careful_end_is_below_all_that_is_told() {
    let average: f64 = kani::any();
    kani::assume(average > 0.0 && average.is_finite());
    let (deviation, weakest) = (any_told(), any_told());
    let end = careful_end(average, deviation, weakest);
    assert!(end <= two_thirds(average));
    if let Some(weakest) = weakest {
        assert!(end <= weakest || weakest.is_nan());
    }
    kani::cover!(end > 0.0);
}

/// An odd `±` leaves nothing that a part could hold by. The weakest bar is a `Positive`, which refuses what
/// is odd where it is made
#[kani::proof]
fn an_odd_spread_is_no_careful_end() {
    let average: f64 = kani::any();
    kani::assume(average > 0.0 && average.is_finite());
    let (deviation, weakest) = (any_told(), any_told());
    kani::assume(deviation.is_some_and(|d| !(d >= 0.0 && d.is_finite())));
    kani::assume(weakest.is_none_or(|w| w > 0.0 && w.is_finite()));
    let end = careful_end(average, deviation, weakest);
    assert!(!(end > 0.0));
}

/// Three times the `±` below the average, for whole numbers, where each step is exact
#[kani::proof]
fn a_careful_end_keeps_three_spreads() {
    let (average, deviation): (u16, u16) = (kani::any(), kani::any());
    kani::assume(average > 0);
    let end = careful_end(f64::from(average), Some(f64::from(deviation)), None);
    assert!(end <= f64::from(i32::from(average) - 3 * i32::from(deviation)));
    kani::cover!(end > 0.0);
}

/// `careful <= average / 1.5`, exactly: three times the one is not above twice the other
#[kani::proof]
fn two_thirds_are_never_rounded_up() {
    let average: f64 = kani::any();
    kani::assume(average > 0.0 && average.is_finite());
    let end = two_thirds(average);
    assert!(end >= 0.0 && !is_more(end, 6, average));
}

/// And the stiffest that counts is not below 1.5 times the average, or the largest number there is
#[kani::proof]
fn three_halves_are_never_rounded_down() {
    let average: f64 = kani::any();
    kani::assume(average > 0.0 && average.is_finite());
    let end = three_halves(average);
    assert!(end.is_finite() && (end == f64::MAX || !is_less(end, 4, average * 1.5)));
    assert!(end == f64::MAX || !is_more(average, 6, end));
}

/// The stiffest end is never NaN, is at least `three_halves(average)` (1.5 times the average,
/// saturating at `f64::MAX` above `f64::MAX / 1.5`) and at least any finite strongest bar, and
/// returns infinity (filtered to `None` by `limit.rs::numbers`, then treated as unbounded by
/// `limit.rs::stiffness`) whenever the `±` is odd or the strongest bar is non-finite
#[kani::proof]
fn a_stiffest_end_is_at_least_all_that_is_told() {
    let average: f64 = kani::any();
    kani::assume(average > 0.0 && average.is_finite());
    let (deviation, strongest) = (any_told(), any_told());
    let end = stiffest_end(average, deviation, strongest);
    assert!(!end.is_nan());
    assert!(end >= three_halves(average));
    if let Some(d) = deviation
        && (!(d >= 0.0) || !d.is_finite())
    {
        assert!(end == f64::INFINITY);
    }
    if let Some(s) = strongest {
        if s.is_finite() {
            assert!(end >= s);
        } else {
            assert!(end == f64::INFINITY);
        }
    }
    kani::cover!(end.is_finite());
    kani::cover!(end == f64::INFINITY);
}

/// Three times the `±` above the average, for whole numbers, where each step is exact
#[kani::proof]
fn a_stiffest_end_keeps_three_spreads() {
    let (average, deviation): (u16, u16) = (kani::any(), kani::any());
    kani::assume(average > 0);
    let end = stiffest_end(f64::from(average), Some(f64::from(deviation)), None);
    assert!(end >= f64::from(u32::from(average) + 3 * u32::from(deviation)));
    kani::cover!(end.is_finite());
}

/// How many bars stand beside each other in the proofs about lists
const LIST: usize = 4;

/// Whatever counts is a cap, and something has to carry
#[kani::proof]
#[kani::unwind(6)]
fn all_that_counts_caps_the_end() {
    let all: [(f64, Worth); LIST] = std::array::from_fn(|_| (kani::any(), any_worth()));
    let end = lowest(all.iter().copied());
    assert!(end.is_none() || all.iter().any(|(_, w)| w.is_floor));
    if let Some(end) = end {
        for (value, worth) in all {
            assert!(!(worth.is_floor || worth.is_against) || end <= value);
            assert!(!value.is_nan());
        }
    }
    kani::cover!(end.is_some_and(|end| end > 0.0));
}

/// One more that no part holds by, at any place, never raises the end and never makes one
#[kani::proof]
#[kani::unwind(6)]
fn evidence_against_only_lowers() {
    let mut all: [(f64, Worth); LIST] = std::array::from_fn(|_| (kani::any(), any_worth()));
    let at: usize = kani::any();
    kani::assume(at < LIST && !all[at].1.is_floor);
    let with = lowest(all.iter().copied());
    all[at].1 = Worth::NOTHING;
    all[at].0 = 0.0;
    let without = lowest(all.iter().copied());
    if let Some(with) = with {
        assert!(without.is_some_and(|without| with <= without));
    }
    kani::cover!(with.is_some() && with != without);
}

/// Two ways in which a test differs from a part never add up to more than one of them alone, and what
/// nobody knows takes the floor away and leaves the cap
#[kani::proof]
fn differences_never_help() {
    let (a, b) = (any_worth(), any_worth());
    let both = a.and(b);
    assert!(!both.is_floor || a.is_floor && b.is_floor);
    assert!(!both.is_ceiling || a.is_ceiling && b.is_ceiling);
    let unknown = a.and(Worth::UNKNOWN);
    assert!(!unknown.is_floor && !unknown.is_ceiling && unknown.is_against == a.is_against);
    assert!(a.and(Worth::NOTHING) == Worth::NOTHING);
}

/// What only tells what breaks never says that something holds
#[kani::proof]
fn without_a_floor_nothing_is_below() {
    let finding = any_finding();
    assert!(finding.at_best_not_clear() != BELOW);
    assert!((finding.at_best_not_clear() == ABOVE) == (finding == ABOVE));
}

/// Combining two findings for one limit never makes a verdict better and never hides a failure or a
/// missing limit
#[kani::proof]
fn finding_and_never_helps_or_hides_failure() {
    let (a, b, c) = (any_finding(), any_finding(), any_finding());
    let ab = a.and(b);
    assert_eq!(ab, b.and(a));
    assert_eq!(ab.and(c), a.and(b.and(c)));
    assert_eq!(a.and(a), a);
    assert_eq!(ab == BELOW, a == BELOW && b == BELOW);
    assert_eq!(ab == ABOVE, a == ABOVE || b == ABOVE);
    if a == Finding::NoLimit && b != ABOVE {
        assert_eq!(ab, Finding::NoLimit);
    }
    let mut base = any_findings();
    base.bonds = a;
    let combined = Findings { bonds: ab, ..base };
    assert!(decide(combined) != Verdict::Holds || decide(base) == Verdict::Holds);
    assert!(decide(base) != Verdict::Fails || decide(combined) == Verdict::Fails);
    kani::cover!(ab == BELOW);
    kani::cover!(ab == ABOVE);
    kani::cover!(ab == Finding::NoLimit);
    kani::cover!(ab == Finding::NoRange);
}

/// A limit whose careful end may be nothing never holds against any normal positive stress
#[kani::proof]
fn a_limit_that_is_nothing_never_holds() {
    let limit = any_limit();
    assert_eq!(limit.is_nothing(), limit.careful() <= f64::MIN_POSITIVE);
    if limit.is_nothing() {
        let range = any_range();
        let times = SAFETIES[usize::from(kani::any::<u8>() % 3)];
        let safety = Safety::new(times).unwrap();
        if range.high() >= f64::MIN_POSITIVE {
            assert_ne!(Standing::of(range, safety, limit), Standing::Below);
        }
        kani::cover!(range.high() >= f64::MIN_POSITIVE);
    }
}

/// When a net drops a range (cut balance or held face), `solve` builds `Coverage::Unclear` with
/// `NoRange` or `NoLimit`, which can never yield `Holds` or `Fails`. Replacing any finding with
/// `NoRange` or downgrading `Within` to `Unclear` only ever takes `Holds` or `Fails` away
#[kani::proof]
fn a_failed_net_never_holds_or_fails() {
    let drop_one = || {
        if kani::any::<bool>() {
            Finding::NoRange
        } else {
            Finding::NoLimit
        }
    };
    let dropped = Findings {
        coverage: Coverage::Unclear,
        lines: drop_one(),
        bonds: drop_one(),
        moves: kani::any::<bool>().then(drop_one),
    };
    let verdict = decide(dropped);
    assert!(verdict == Verdict::NotClear || verdict == Verdict::NotSupported);
    kani::cover!(verdict == Verdict::NotClear);
    kani::cover!(verdict == Verdict::NotSupported);

    let base = any_findings();
    let unclear = Findings {
        coverage: match base.coverage {
            Coverage::Within => Coverage::Unclear,
            other => other,
        },
        lines: match base.lines {
            Finding::Stands(_) => Finding::NoRange,
            other => other,
        },
        bonds: match base.bonds {
            Finding::Stands(_) => Finding::NoRange,
            other => other,
        },
        moves: base.moves.map(|m| match m {
            Finding::Stands(_) => Finding::NoRange,
            other => other,
        }),
    };
    assert_ne!(decide(unclear), Verdict::Holds);
    assert_ne!(decide(unclear), Verdict::Fails);
}

/// The exact average of three bars lies between the two ends, for bars in whole numbers
#[kani::proof]
#[kani::unwind(5)]
fn an_average_lies_between_its_ends() {
    let bars: [u8; 3] = kani::any();
    let ([low, high], weakest, count) = averages(bars.iter().map(|&b| f64::from(b))).unwrap();
    let sum = f64::from(bars.iter().map(|&b| u16::from(b)).sum::<u16>());
    // three times each of them, in whole numbers
    assert!(sum == 0.0 && low <= 0.0 || !is_more(low, 12, sum));
    assert!(high > 0.0 && high.is_finite() && !is_less(high, 12, sum));
    assert!(count == 3 && bars.iter().all(|&b| weakest <= f64::from(b)));
}

/// The spread that the error of an average can stand for is never too small: its square is at least that of
/// the error times the number of bars, in whole numbers
#[kani::proof]
fn a_spread_behind_an_error_is_never_rounded_down() {
    let (error, bars): (u8, u8) = (kani::any(), kani::any());
    kani::assume(error < 16 && bars < 16);
    let spread = spread_behind(f64::from(error), u32::from(bars));
    let least = u128::from(error) * u128::from(error) * u128::from(bars.max(1));
    let (mantissa, exponent) = parts(spread);
    // from 2^-52 up, as the spread is at least one unless there is no error
    assert!(least == 0 || (-52..=0).contains(&exponent));
    if least > 0 {
        let square = u128::from(mantissa) * u128::from(mantissa);
        assert!(square >= least << (-2 * exponent));
    }
}
