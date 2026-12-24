//! Numbers and places as a picture writes them

use bloodcad_kernel::V3;
use bloodcad_kernel::trig::{log10, pow};

/// Two decimals from 1 on and four below, without zeros at the end
pub(crate) fn short(x: f64) -> String {
    trimmed(x, if x.abs() < 0.99995 { 4 } else { 2 })
}

/// At most so many decimals, without zeros at the end
pub(crate) fn trimmed(x: f64, decimals: usize) -> String {
    let text = fixed(x, decimals);
    let kept = if decimals > 0 {
        text.trim_end_matches('0').trim_end_matches('.')
    } else {
        &text
    };
    if kept == "-0" { "0" } else { kept }.to_owned()
}

/// Exactly so many decimals
pub(crate) fn fixed(x: f64, decimals: usize) -> String {
    format!("{x:.decimals$}")
}

/// Decimals that tell the multiples of a round length apart
pub(crate) fn decimals_of(step: f64) -> usize {
    (-log10(step) - 1e-9).ceil().clamp(0.0, 15.0) as usize
}

/// The smallest length of 1, 2 or 5 times a power of ten that is at least `x`
pub(crate) fn round_length(x: f64) -> f64 {
    let power = pow(10.0, log10(x).floor());
    let fits = |k: &f64| k * power >= x * (1.0 - 1e-9);
    [1.0, 2.0, 5.0].into_iter().find(fits).unwrap_or(10.0) * power
}

pub(crate) fn place(p: V3) -> String {
    format!("{}, {}, {}", short(p.x), short(p.y), short(p.z))
}

pub(crate) fn lengths(p: V3) -> String {
    format!("{} x {} x {} mm", short(p.x), short(p.y), short(p.z))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_keep_the_digits_that_matter() {
        for (x, text) in [
            (12.5, "12.5"),
            (-0.00001, "0"),
            (100.0, "100"),
            (0.125, "0.125"),
            (3.14243, "3.14"),
        ] {
            assert_eq!(short(x), text);
        }
        // numbers of a ruler keep the digits that tell them apart
        assert_eq!(trimmed(5.002, decimals_of(0.002)), "5.002");
        assert_eq!(trimmed(-0.0, 3), "0");
        assert_eq!(trimmed(100.0, decimals_of(50.0)), "100");
        assert_eq!(decimals_of(0.5), 1);
        assert_eq!(trimmed(2e-10, decimals_of(2e-10)), "0.0000000002");
    }
}
