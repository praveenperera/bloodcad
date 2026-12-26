//! What the SDK advises, in the words of the language

use feruscad::{Fault, FaultCode, FaultPlace, Length, Point2, Point3};

/// The usual reason why a drawing crosses its axis: it lies on the ground, and the axis is upright
const HALF: &str = "a turned part takes half of its section, with the distance from the axis as x and the height as y: `half.revolve(around: Z, on: FRONT)?`";

/// What the SDK says to those who write Rust, and what works in a model or on the command line
const HERE: [(&str, &str); 14] = [
    ("`Undercut::Allowed`", "`undercut: .Allowed`"),
    (
        "`ToothLean::Herringbone`",
        "`lean: .Herringbone(20deg, .Right)`",
    ),
    (
        "take `repaired` of the part, which says what it changed",
        "take `repaired()?` of one of its `parts()`, which says what it changed",
    ),
    (
        "take one of `solids`, or join them with `Solid::join_all`",
        "`parts()` gives its parts, and `solids()?` the bodies of a part. Take one of them, or join them with `join_all(solids)?`",
    ),
    ("`Brightness`", "`channel: .Brightness`"),
    ("`FrameBodies::Several`", "`bodies: .Several`"),
    ("`of_class`", "`fit_of`"),
    ("`in_round_hole`", "`round_hole`"),
    ("`Off`", "`.Off`"),
    (
        "give the run more time,",
        "give the run more time with `--seconds`, up to 3600,",
    ),
    ("`export_anew`", "`--anew`"),
    ("export anew", "export with `--anew`"),
    (
        "such as with `Seat::axis`",
        "as in `axis(through: place, along: Z).seat(of: lid)`",
    ),
    (
        "add it with `with_rigid_group` to bind its parts together",
        "make it with `rigid_group` and put it into the `groups` of an `assembly` to bind its parts together",
    ),
];

/// A hint of the SDK as it holds in a model
pub fn said_here(hint: &str) -> String {
    HERE.iter().fold(hint.to_string(), |hint, (rust, here)| {
        hint.replace(rust, here)
    })
}

/// All hints of a fault, if it has any
pub fn hint_of(fault: &Fault) -> Option<String> {
    let mut hints: Vec<String> = fault.hints.iter().map(|own| said_here(own)).collect();
    if hints.is_empty() && fault.code == FaultCode::CrossesAxis {
        hints.push(HALF.into());
    }
    let mut all = String::new();
    for hint in hints {
        // another way goes on with the sentence
        all.push_str(match hint.starts_with("or ") {
            _ if all.is_empty() => "",
            true => ", ",
            false => ". ",
        });
        all.push_str(&hint);
    }
    (!all.is_empty()).then_some(all)
}

/// A text whose fractions have at most 9 digits that count: `0.2999999999999998mm` is `0.3mm`
///
/// The rest of them comes from rounding in the computer, and nobody can print it
pub fn without_noise(text: &str) -> String {
    let is_part = |letter: char| letter.is_ascii_digit() || letter == '.';
    let mut short = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find(|letter: char| letter.is_ascii_digit()) {
        let (before, number) = rest.split_at(start);
        let end = number
            .find(|letter| !is_part(letter))
            .unwrap_or(number.len());
        let (number, after) = number.split_at(end);
        short.push_str(before);
        let digits = number.trim_start_matches(['0', '.']).len();
        // what goes on as 1.5e-7 or v1.2 is no plain fraction
        let is_plain = number.contains('.')
            && !after.starts_with('e')
            && !before.ends_with(char::is_alphabetic);
        match number.parse::<f64>() {
            Ok(value) if is_plain && digits > 10 => short.push_str(&rounded(value)),
            _ => short.push_str(number),
        }
        rest = after;
    }
    short.push_str(rest);
    short
}

/// Where a fault shows, to 0.0001 mm
///
/// That is finer than anything a printer makes, and short enough to be read
pub fn place_text(place: FaultPlace) -> String {
    // the sum makes a zero of a -0
    let short = |own: Length| Length::mm((own.in_mm() * 1e4).round() / 1e4 + 0.0);
    match place {
        FaultPlace::Drawing(at) => Point2::new(short(at.x), short(at.y)).to_string(),
        FaultPlace::Space(at) => Point3::new(short(at.x), short(at.y), short(at.z)).to_string(),
    }
}

/// A number with 9 digits that count and no zeros at its end
fn rounded(value: f64) -> String {
    // `1.5e-3` says where its first digit stands
    let written = format!("{value:e}");
    let exponent = written
        .split_once('e')
        .and_then(|(_, own)| own.parse().ok());
    let before_point: i32 = exponent.unwrap_or(0) + 1;
    let places = usize::try_from(9 - before_point).unwrap_or(0);
    let text = format!("{value:.places$}");
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').into()
    } else {
        text
    }
}

#[cfg(test)]
mod tests {
    use feruscad::{FaultPlace, Length, Point3};

    use super::{place_text, without_noise};

    #[test]
    fn a_place_has_as_many_digits_as_a_printer_needs() {
        let at = [267.805_374_999_999_97, -0.000_01, -3.5].map(Length::mm);
        let place = FaultPlace::Space(Point3::new(at[0], at[1], at[2]));
        assert_eq!(place_text(place), "(267.8054mm, 0mm, -3.5mm)");
    }

    #[test]
    fn only_noise_is_cut() {
        for (text, short) in [
            ("0.2999999999999998mm", "0.3mm"),
            ("only 0.2999999999999998 mm apart.", "only 0.3 mm apart."),
            (
                "(3.111269837220811mm, -3.5mm, 2mm)",
                "(3.11126984mm, -3.5mm, 2mm)",
            ),
            ("0.000012345678912345mm", "0.0000123456789mm"),
            ("99.99999999999999%", "100%"),
            ("1.2345678912e-7", "1.2345678912e-7"),
            ("lid-12345678901 has 0.1 mm", "lid-12345678901 has 0.1 mm"),
            ("0.0mm", "0.0mm"),
            ("", ""),
        ] {
            assert_eq!(without_noise(text), short);
        }
    }
}
