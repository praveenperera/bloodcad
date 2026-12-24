//! Numbers the way answers show them

use crate::point::Point;

/// A number with so many digits after the point. One that is just between two goes away from zero, as people round
pub fn fixed(x: f64, digits: usize) -> String {
    // only a number that ends here in binary can be just between, and then it has one digit more, which is a 5
    let is_between = (x * 2.0_f64.powi(digits as i32 + 1)).fract() == 0.0
        && format!("{x:.*}", digits + 1).ends_with('5');
    let x = match is_between {
        true if x > 0.0 => x.next_up(),
        true => x.next_down(),
        false => x,
    };
    format!("{x:.digits$}")
}

/// A number with as many digits as it takes to tell it from all others, and at least one after the point
pub(crate) fn plain(x: f64) -> String {
    format!("{x:?}")
}

/// Up to three digits after the point, without zeros at the end
pub(crate) fn brief(x: f64) -> String {
    let text = format!("{:.3}", (x * 1e3).round() / 1e3 + 0.0);
    if !text.contains('.') {
        return text;
    }
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// Three numbers with commas between them
pub(crate) fn spot(p: Point) -> String {
    format!("{}, {}, {}", brief(p.x), brief(p.y), brief(p.z))
}

/// Three numbers with so many digits each
pub(crate) fn spot_fixed(p: Point, digits: usize) -> String {
    format!(
        "{}, {}, {}",
        fixed(p.x, digits),
        fixed(p.y, digits),
        fixed(p.z, digits)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_rounded_as_people_round() {
        let cases = [
            (136.281_25, 4, "136.2813"),
            (-3.664_062_5, 6, "-3.664063"),
            (0.5, 0, "1"),
            (1.5, 0, "2"),
            (0.25, 1, "0.3"),
            // these are a little less and a little more in binary than they look
            (0.15, 1, "0.1"),
            (0.35, 1, "0.3"),
            (0.45, 1, "0.5"),
            (2.0, 2, "2.00"),
            (-0.001, 2, "-0.00"),
            (1e22, 1, "10000000000000000000000.0"),
        ];
        for (x, digits, want) in cases {
            assert_eq!(fixed(x, digits), want, "{x} with {digits} digits");
        }
        let short = [
            (0.12345, "0.123"),
            (2.5, "2.5"),
            (-0.0001, "0"),
            (100.0, "100"),
            (0.0005, "0.001"),
        ];
        for (x, want) in short {
            assert_eq!(brief(x), want);
        }
    }
}
