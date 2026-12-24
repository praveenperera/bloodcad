//! Limits as numbers that still work when somebody types them
//!
//! A limit has 16 digits and a text shows few of them. Rounded to the nearest it can end up on the
//! wrong side, and then what a refusal names is refused as well

use std::fmt;

/// The most that works. As a number or a text it is rounded down
#[derive(Clone, Copy, Debug, PartialEq, PartialOrd)]
pub struct AtMost(pub f64);

/// The least that works. As a number or a text it is rounded up
#[derive(Clone, Copy, Debug, PartialEq, PartialOrd)]
pub struct AtLeast(pub f64);

impl AtMost {
    /// The largest short number that is not above the limit
    pub fn number(self) -> f64 {
        // the steps are symmetric, so this gives the same digits as a limit from below
        -AtLeast(-self.0).number()
    }
}

impl AtLeast {
    /// The smallest short number that is not below the limit
    pub fn number(self) -> f64 {
        let limit = self.0;
        STEPS
            .into_iter()
            .map(|steps| {
                let near = (limit * steps).round();
                // the quotient of two whole numbers is what the digits are read as
                let short = near / steps;
                if short >= limit {
                    short
                } else {
                    (near + 1.0) / steps
                }
            })
            .find(|short| *short >= limit && short - limit <= MOST_OFF * limit.abs())
            // too large for places, no number at all, or so small that no digit can go
            .unwrap_or(limit)
    }
}

/// Steps per mm: four places after the point, and more only where these would change a small number a
/// lot
const STEPS: [f64; 12] = [
    1e4, 1e5, 1e6, 1e7, 1e8, 1e9, 1e10, 1e11, 1e12, 1e13, 1e14, 1e15,
];

/// How far a short number is from its limit at most, as a part of it
const MOST_OFF: f64 = 1e-3;

impl fmt::Display for AtMost {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // a zero with a sign would only confuse
        write!(f, "{}", self.number() + 0.0)
    }
}

impl fmt::Display for AtLeast {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.number() + 0.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_limit_is_rounded_to_the_side_that_works() {
        for (limit, most, least) in [
            (78.58286, "78.5828", "78.5829"),
            (-78.58286, "-78.5829", "-78.5828"),
            // what is short already stays as it is
            (0.8, "0.8", "0.8"),
            (12.0, "12", "12"),
            (0.0, "0", "0"),
            // the last digits of a sum
            (0.1 + 0.2, "0.3", "0.3001"),
            (0.99999999, "0.9999", "1"),
            // a small number keeps three digits
            (0.000023456, "0.00002345", "0.00002346"),
            (0.0123456, "0.01234", "0.01235"),
        ] {
            assert_eq!(AtMost(limit).to_string(), most, "{limit}");
            assert_eq!(AtLeast(limit).to_string(), least, "{limit}");
        }
        for odd in [f64::INFINITY, f64::NEG_INFINITY, 1e300, 5e-324] {
            assert_eq!((AtMost(odd).number(), AtLeast(odd).number()), (odd, odd));
        }
        assert!(AtMost(f64::NAN).number().is_nan());
    }

    #[test]
    fn what_the_text_says_is_never_beyond_the_limit() {
        let sizes = [1e-5, 1e-4, 1e-3, 1e-2, 0.1, 1.0, 10.0, 100.0, 1e3];
        // fractions of the golden ratio are spread evenly
        for i in 1..20_000 {
            let limit = (f64::from(i) * 0.618_033_988_749_895).fract() * sizes[i as usize % 9];
            for limit in [limit, -limit, limit.next_up(), limit.next_down()] {
                let read = |text: String| text.parse::<f64>().unwrap();
                let (most, least) = (AtMost(limit), AtLeast(limit));
                assert_eq!(read(most.to_string()), most.number() + 0.0);
                assert_eq!(read(least.to_string()), least.number() + 0.0);
                assert!(most.number() <= limit && limit <= least.number(), "{limit}");
                let off = least.number() - most.number();
                assert!(off <= 2e-3 * limit.abs() && off < 1.01e-4, "{limit}");
            }
        }
    }
}
