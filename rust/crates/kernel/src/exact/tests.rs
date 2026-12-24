mod proven;

use super::{Expansion, Sign, two_product, two_sum};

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
