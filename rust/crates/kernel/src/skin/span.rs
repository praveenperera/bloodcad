//! A range of heights, or of places along a line

/// All numbers from `low` to `high`
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Span {
    pub(crate) low: f64,
    pub(crate) high: f64,
}

impl Span {
    /// Holds nothing until a number is added
    pub(crate) const EMPTY: Self = Self {
        low: f64::INFINITY,
        high: f64::NEG_INFINITY,
    };

    /// The range that ends at `x` on both sides
    pub(crate) fn at(x: f64) -> Self {
        Self { low: x, high: x }
    }

    /// The smallest range that holds some numbers
    pub(crate) fn of(numbers: impl IntoIterator<Item = f64>) -> Self {
        numbers.into_iter().fold(Self::EMPTY, Self::with)
    }

    pub(crate) fn with(self, x: f64) -> Self {
        Self {
            low: self.low.min(x),
            high: self.high.max(x),
        }
    }

    pub(crate) fn join(self, b: Self) -> Self {
        Self {
            low: self.low.min(b.low),
            high: self.high.max(b.high),
        }
    }

    pub(crate) fn moved(self, by: f64) -> Self {
        Self {
            low: self.low + by,
            high: self.high + by,
        }
    }

    pub(crate) fn length(self) -> f64 {
        self.high - self.low
    }

    pub(crate) fn ends(self) -> [f64; 2] {
        [self.low, self.high]
    }

    /// The farthest that it goes from zero
    pub(crate) fn reach(self) -> f64 {
        self.low.abs().max(self.high.abs())
    }
}
