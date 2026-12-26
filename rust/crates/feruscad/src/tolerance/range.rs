//! Sums that never come out too narrow

/// How far a bound may lie past a limit and still count as at it, in mm
///
/// A decimal size such as 0.1 mm has no exact number in a computer, and the kernel rounds the corners
/// of a solid. A nanometer is far above both and far below what a printer can do
pub(super) const SLACK: f64 = 1e-6;

/// All values from `low` to `high`
///
/// Every step rounds outward, and only where a sum or a product is not exact. So a range holds each
/// value that its parts can give, and sizes that cancel leave exactly nothing
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Range {
    pub(super) low: f64,
    pub(super) high: f64,
}

impl Range {
    pub(super) const ZERO: Self = Self::only(0.0);

    pub(super) const fn only(x: f64) -> Self {
        Self { low: x, high: x }
    }

    pub(super) const fn new(low: f64, high: f64) -> Self {
        Self { low, high }
    }

    /// As far to one side as to the other
    pub(super) const fn around_zero(by: f64) -> Self {
        Self { low: -by, high: by }
    }

    pub(super) fn plus(self, other: Self) -> Self {
        Self {
            low: outward(sum(self.low, other.low), Way::Down),
            high: outward(sum(self.high, other.high), Way::Up),
        }
    }

    pub(super) fn times(self, factor: f64) -> Self {
        let (a, b) = if factor < 0.0 {
            (self.high, self.low)
        } else {
            (self.low, self.high)
        };
        Self {
            low: outward(product(a, factor), Way::Down),
            high: outward(product(b, factor), Way::Up),
        }
    }

    /// Wider by so much on both sides
    pub(super) fn widened(self, by: f64) -> Self {
        self.plus(Self::around_zero(by))
    }

    /// Whether both ends are finite numbers
    pub(super) fn is_finite(self) -> bool {
        self.low.is_finite() && self.high.is_finite()
    }

    pub(super) fn width(self) -> f64 {
        self.high - self.low
    }

    pub(super) fn middle(self) -> f64 {
        f64::midpoint(self.low, self.high)
    }

    /// The farthest that any of its values is from zero
    pub(super) fn most(self) -> f64 {
        self.low.abs().max(self.high.abs())
    }

    pub(super) fn holding(self, x: f64) -> Self {
        Self {
            low: self.low.min(x),
            high: self.high.max(x),
        }
    }
}

#[derive(Clone, Copy)]
enum Way {
    Down,
    Up,
}

/// A rounded sum with what the rounding left out
fn sum(a: f64, b: f64) -> (f64, f64) {
    let near = a + b;
    let of_b = near - a;
    (near, (a - (near - of_b)) + (b - of_b))
}

/// A rounded product with what the rounding left out
fn product(a: f64, b: f64) -> (f64, f64) {
    let near = a * b;
    (near, a.mul_add(b, -near))
}

fn outward((near, left): (f64, f64), way: Way) -> f64 {
    // a zero below zero reads as another number in files
    let near = near + 0.0;
    match way {
        Way::Down if left < 0.0 => near.next_down(),
        Way::Up if left > 0.0 => near.next_up(),
        Way::Down | Way::Up => near,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_sums_stay_exact_and_others_grow_by_one_step() {
        let exact = Range::only(10.0).plus(Range::new(-0.5, 0.25));
        assert_eq!(exact, Range::new(9.5, 10.25));
        // 0.1 + 0.2 lies between two numbers
        let near = Range::only(0.1).plus(Range::only(0.2));
        assert!(near.low < near.high, "{near:?}");
        assert_eq!(near.low.next_up(), near.high);
        assert!(near.low <= 0.3 && 0.3 <= near.high);
    }

    #[test]
    fn a_negative_factor_turns_the_range_around() {
        assert_eq!(Range::new(-1.0, 3.0).times(-2.0), Range::new(-6.0, 2.0));
        assert_eq!(Range::new(-1.0, 3.0).times(0.0), Range::ZERO);
        assert!(Range::only(-0.0).times(1.0).low.is_sign_positive());
    }

    #[test]
    fn sizes_that_cancel_leave_nothing() {
        let left = [12.7, -12.7, 0.1, -0.1]
            .map(Range::only)
            .into_iter()
            .fold(Range::ZERO, Range::plus);
        // 12.7 - 12.7 is exact, and so is what follows
        assert_eq!(left, Range::ZERO);
    }
}
