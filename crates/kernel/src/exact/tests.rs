mod proven;

use std::panic::catch_unwind;

use super::{
    Expansion, LEAST, MOST, Nudged, Sign, is_before, settled, side_of_line, side_of_plane,
    two_product, two_sum,
};
use crate::vector::{ORIGIN, V3, v3};

/// Whole numbers from 0 to 2^64, one after the other and always the same
struct Numbers(u64);

impl Numbers {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let x = (self.0 ^ self.0 >> 30).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        let x = (x ^ x >> 27).wrapping_mul(0x94d0_49bb_1331_11eb);
        x ^ x >> 31
    }

    /// A whole number of up to 53 bits times a power of two, as a float and exactly
    ///
    /// Short numbers come often, as sums that cancel out and products without a rest need them
    fn scaled(&mut self, most_shift: u64) -> (f64, i128) {
        let bits = self.next() % 53 + 1;
        let whole = (self.next() >> (64 - bits)) as i64;
        let whole = if self.next().is_multiple_of(2) {
            whole
        } else {
            -whole
        };
        let shift = self.next() % (most_shift + 1);
        (
            whole as f64 * (1u64 << shift) as f64,
            i128::from(whole) << shift,
        )
    }
}

fn exactly(parts: &[f64]) -> i128 {
    parts.iter().map(|&x| x as i128).sum()
}

#[test]
fn sums_and_products_lose_nothing() {
    let mut numbers = Numbers(1);
    let mut rounded = 0;
    for _ in 0..200_000 {
        let ((a, whole_a), (b, whole_b)) = (numbers.scaled(60), numbers.scaled(60));
        let (sum, rest) = two_sum(a, b);
        assert_eq!(sum as i128 + rest as i128, whole_a + whole_b, "{a} + {b}");
        rounded += usize::from(rest != 0.0);
        let ((a, whole_a), (b, whole_b)) = (numbers.scaled(8), numbers.scaled(8));
        let (product, rest) = two_product(a, b);
        assert_eq!(
            product as i128 + rest as i128,
            whole_a * whole_b,
            "{a} * {b}"
        );
        rounded += usize::from(rest != 0.0);
    }
    assert!(rounded > 50_000, "only {rounded} had a rest");
}

#[test]
fn signs_of_long_sums_are_right_where_all_but_the_last_bit_cancels_out() {
    let mut numbers = Numbers(2);
    for round in 0..20_000 {
        let mut sum = Expansion::default();
        let mut exact = 0;
        let all: Vec<(f64, i128)> = (0..6).map(|_| numbers.scaled(60)).collect();
        for &(x, whole) in &all {
            sum.add(x);
            exact += whole;
        }
        assert_eq!(exactly(&sum.parts), exact);
        // all of them taken away again but for a tiny rest
        let rest = [-1.0, 0.0, 1.0][round % 3];
        let less = Expansion { parts: vec![1.0] };
        let mut left = sum.clone();
        for &(x, _) in &all {
            left.add(-x);
        }
        left.add(rest);
        assert_eq!(left.sign(), Sign::of(rest));
        let square = sum.times(&less).minus(&sum);
        assert_eq!(square.sign(), Sign::Zero);
        assert_eq!(i128::from(sum.sign().count()), exact.signum());
    }
}

#[test]
fn products_of_long_sums_are_exact() {
    let mut numbers = Numbers(3);
    for _ in 0..20_000 {
        let pair = |numbers: &mut Numbers| {
            let ((a, whole_a), (b, whole_b)) = (numbers.scaled(4), numbers.scaled(4));
            (Expansion::between(a, b), whole_a - whole_b)
        };
        let ((x, whole_x), (y, whole_y)) = (pair(&mut numbers), pair(&mut numbers));
        let product = x.times(&y);
        assert_eq!(exactly(&product.parts), whole_x * whole_y);
        assert_eq!(
            i128::from(product.sign().count()),
            (whole_x * whole_y).signum()
        );
    }
}

#[test]
fn sides_are_right_down_to_the_least_numbers_that_count() {
    let mut numbers = Numbers(4);
    // the first floats from `LEAST` on, where products of three differences are the least floats
    let mut seen = [0; 3];
    for _ in 0..20_000 {
        let mut corner = || {
            let steps = [(); 3].map(|()| (numbers.next() % 6) as i64);
            let [x, y, z] = steps.map(|k| f64::from_bits(LEAST.to_bits() + k as u64));
            (steps, Nudged::still(v3(x, y, z)))
        };
        let [(a, p), (b, q), (c, r), (d, s)] = [(); 4].map(|()| corner());
        let [u, v, w] = [a, b, c].map(|p| [0, 1, 2].map(|k| p[k] - d[k]));
        let cross = |i: usize, j: usize| v[i] * w[j] - v[j] * w[i];
        let six = u[0] * cross(1, 2) + u[1] * cross(2, 0) + u[2] * cross(0, 1);
        let side = i64::from(side_of_plane(p, q, r, s).count());
        assert_eq!(side, six.signum());
        let [u, v] = [b, c].map(|p| [0, 1].map(|k| p[k] - a[k]));
        let turn = u[0] * v[1] - u[1] * v[0];
        assert_eq!(i64::from(side_of_line(p, q, r).count()), turn.signum());
        seen[(side + 1) as usize] += 1;
    }
    assert!(seen.iter().all(|&n| n > 1000), "{seen:?}");
}

#[test]
fn what_is_smaller_than_the_least_counts_as_zero() {
    let below = f64::from_bits(LEAST.to_bits() - 1);
    assert_eq!(LEAST, (0..305).fold(1.0, |x, _| x / 2.0));
    assert_eq!(settled(v3(below, -below, 1e-160)), ORIGIN);
    assert_eq!(settled(v3(LEAST, -LEAST, 0.0)), v3(LEAST, -LEAST, 0.0));
    assert!(settled(v3(-0.0, -below, below)).y.is_sign_negative());
    // six numbers of about 1e-160 whose volume is below every float
    let far = |x: f64, y: f64, z: f64| Nudged::still(v3(x, y, z) * 1e-160);
    let plane = [far(1.0, 1.0, 3.0), far(3.0, 1.0, 1.0), far(1.0, 3.0, 1.0)];
    let [a, b, c] = plane;
    assert_eq!(side_of_plane(a, b, c, far(1.0, 1.0, 1.0)), Sign::Zero);
    // the same point with a push, which then decides alone
    let up = Nudged::moving(v3(1e-160, 0.0, 1e-160), v3(0.0, 0.0, 1.0));
    let [a, b, c] = [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0)].map(|(x, y)| Nudged::still(v3(x, y, 0.0)));
    assert_eq!(side_of_plane(a, b, c, up), Sign::Minus);
}

#[test]
fn quick_answers_know_the_least_numbers_too() {
    let still = |x: f64, y: f64, z: f64| Nudged::still(v3(x, y, z));
    let below = f64::from_bits(LEAST.to_bits() - 1);
    // over a triangle this large even the least height makes a volume that floats can tell
    let wide = [
        still(0.0, 0.0, 0.0),
        still(1e6, 0.0, 0.0),
        still(0.0, 1e6, 0.0),
    ];
    let over = |z: f64| {
        let [a, b, c] = wide;
        side_of_plane(a, b, c, still(1.0, 1.0, z))
    };
    assert_eq!(over(below), Sign::Zero);
    assert_eq!([over(LEAST), over(-LEAST)], [Sign::Minus, Sign::Plus]);
    let beside = |y: f64| side_of_line(wide[0], wide[1], still(1.0, y, 0.0));
    assert_eq!(beside(below), Sign::Zero);
    assert_eq!([beside(LEAST), beside(-LEAST)], [Sign::Plus, Sign::Minus]);

    // along x it is the push that decides, unless the places differ by more
    let pushed = |x: f64| Nudged::moving(v3(x, 0.0, 0.0), v3(-1.0, 0.0, 0.0));
    for (x, is) in [(0.0, true), (below, true), (LEAST, false), (-LEAST, true)] {
        assert_eq!(is_before(pushed(x), wide[0]), is, "{x:e}");
        assert_eq!(is_before(wide[0], pushed(x)), !is, "{x:e}");
    }

    // a volume of about 1e-270 needs the exact way, and has a side too
    for size in [1e-90, 1e-60, 1e-30, 1.0] {
        let far = |x: f64, y: f64, z: f64| Nudged::still(v3(x, y, z) * size);
        let [a, b, c] = [far(1.0, 1.0, 3.0), far(3.0, 1.0, 1.0), far(1.0, 3.0, 1.0)];
        let sides = [far(1.0, 1.0, 1.0), far(3.0, 3.0, 3.0)].map(|d| side_of_plane(a, b, c, d));
        // 8 and -16 at size 1
        assert_eq!(sides, [Sign::Plus, Sign::Minus], "{size:e}");
    }
}

/// No other way leads to an answer, so this holds for every corner that anybody makes
#[test]
fn no_corner_has_a_number_that_the_answers_are_not_proven_for() {
    // the debug checks are narrower, so the numbers here are those that a release refuses too
    let made = |at: V3, push: V3| catch_unwind(|| Nudged::moving(at, push)).is_ok();
    let above = f64::from_bits(MOST.to_bits() + 1);
    assert!(made(v3(1e6, -1e6, 0.0), v3(0.0, -1.0, 1.0)));
    for x in [above, -above, f64::INFINITY, f64::NAN] {
        assert!(!made(v3(0.0, x, 0.0), ORIGIN), "{x}");
        assert!(!made(ORIGIN, v3(0.0, 0.0, x)), "{x}");
    }
    let tiny = Nudged::moving(v3(1.0, 1e-100, 0.0), v3(0.0, 1.0, -1e-100));
    assert_eq!(
        (tiny.at(), tiny.push),
        (v3(1.0, 0.0, 0.0), v3(0.0, 1.0, 0.0))
    );
}

#[test]
fn what_rounding_leaves_of_a_sum_is_kept() {
    // rounding makes this 0.1 + 0.2 - 0.3 twice as large
    assert_eq!(0.1 + 0.2 - 0.3, 5.551_115_123_125_783e-17);
    let left = Expansion::between(0.1, -0.2).minus(&Expansion::between(0.3, 0.0));
    assert_eq!(left.sign(), Sign::Plus);
    // the floats are 0.1 + 5.55112e-18, 0.2 + 1.11022e-17 and 0.3 - 1.11022e-17
    assert_eq!(left.rounded(), 2.775_557_561_562_891_4e-17);
}
