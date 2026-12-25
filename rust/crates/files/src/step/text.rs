//! Numbers and names the way a STEP file has them

use std::fmt::{self, Display, Formatter, Write as _};

use feruscad_kernel::V3;

/// Decimals of a coordinate in mm. With 9, Open CASCADE calls a hollow broken that is 0.000008 mm
/// wide and lies askew, as the rounding tilts its faces
pub(super) const PLACE_DECIMALS: usize = 12;
/// One for each step of the last decimal of a coordinate
pub(super) const PLACE_SCALE: f64 = 1e12;
/// Decimals of the directions of a placement
pub(super) const TURN_DECIMALS: usize = 15;

/// A text in quotes. Letters beyond plain ones become their numbers
pub(super) struct Quoted<'a>(pub(super) &'a str);

impl Display for Quoted<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_char('\'')?;
        for c in self.0.chars() {
            match c {
                '\'' => f.write_str("''")?,
                '\\' => f.write_str("\\\\")?,
                ' '..='~' => f.write_char(c)?,
                '\0'..='\u{FFFF}' => write!(f, "\\X2\\{:04X}\\X0\\", u32::from(c))?,
                _ => write!(f, "\\X4\\{:08X}\\X0\\", u32::from(c))?,
            }
        }
        f.write_char('\'')
    }
}

/// A number with a point, as the format wants it, and without zeros at its end
pub(super) struct Number {
    pub(super) value: f64,
    pub(super) decimals: usize,
}

impl Display for Number {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        let text = format!("{:.*}", self.decimals, self.value);
        // a number without decimals has no point
        let short = if text.contains('.') {
            text.trim_end_matches('0')
        } else {
            &text
        };
        match short {
            "-0." | "-0" => f.write_str("0."),
            _ if short.contains('.') => f.write_str(short),
            _ => write!(f, "{short}."),
        }
    }
}

/// Three numbers in brackets
pub(super) fn triple(p: V3, decimals: usize) -> String {
    let [x, y, z] = [p.x, p.y, p.z].map(|value| Number { value, decimals });
    format!("({x},{y},{z})")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_always_have_a_point_and_no_zeros_at_the_end() {
        for (value, decimals, wanted) in [
            (0.0, 12, "0."),
            (-0.0, 12, "0."),
            (-1e-13, 12, "0."),
            (10.0, 12, "10."),
            (100.0, 0, "100."),
            (-0.5, 12, "-0.5"),
            (0.1 + 0.2, 12, "0.3"),
            (0.1 + 0.2, 17, "0.30000000000000004"),
        ] {
            let text = Number { value, decimals }.to_string();
            assert_eq!(text, wanted, "{value} with {decimals}");
        }
    }

    #[test]
    fn letters_beyond_plain_ones_become_their_numbers() {
        assert_eq!(
            Quoted("Bob's \\ Ø 日\n😀").to_string(),
            "'Bob''s \\\\ \\X2\\00D8\\X0\\ \\X2\\65E5\\X0\\\\X2\\000A\\X0\\\\X4\\0001F600\\X0\\'"
        );
    }
}
