//! Inputs with random ranges. What reaches the model lies in its range and is what the caller wrote

use std::ops::Range;

use bloodcad_lang::Limits;
use bloodcad_lang::source::Source;
use color_eyre::eyre::Result;

use crate::cases::{outcome, told};
use crate::random::Random;

/// A type with the units that its values can have
const TYPES: &[(&str, &[&str])] = &[
    ("Length", &["um", "mm", "cm", "m", "in", "ft"]),
    ("Angle", &["deg", "rad", "turn"]),
    ("Number", &[""]),
    ("Area", &["mm2", "cm2", "m2"]),
    ("Volume", &["mm3", "cm3", "ml", "l"]),
    ("Mass", &["g", "kg"]),
    ("Int", &[""]),
];

/// A number with so many digits behind the point, exact
#[derive(Clone, Copy)]
struct Decimal {
    digits: i64,
    behind: u32,
}

impl Decimal {
    fn text(self, unit: &str) -> String {
        let size = 10_i64.pow(self.behind);
        let (whole, part) = (self.digits.abs() / size, self.digits.abs() % size);
        let sign = if self.digits < 0 { "-" } else { "" };
        if self.behind == 0 {
            return format!("{sign}{whole}{unit}");
        }
        format!(
            "{sign}{whole}.{part:0width$}{unit}",
            width = self.behind as usize
        )
    }

    fn plus(self, more: i64) -> Self {
        Self {
            digits: self.digits + more,
            ..self
        }
    }
}

/// What a value has to do
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Wanted {
    Accepted,
    Refused,
    /// It is so close to an end that both are right, as long as the model gets a value of the range
    Either,
}

fn model(ty: &str, low: &str, high: &str, value: &str, usual: &str) -> String {
    format!(
        "//! A range\n\n/// The size\ninput size: {ty} = {usual} in {low}..={high}\n\nfn build() -> Result<Design> {{\n    dbg(size >= {low} && size <= {high})\n    dbg(size == {value})\n    Err(fault(\"no design\"))\n}}\n"
    )
}

/// Whether a value reaches a model, whether it is in the range there, and whether it is the one of the text
fn arrived(text: String, given: Option<&str>) -> (Vec<String>, Vec<String>) {
    let source = Source::new("range.bcad", text);
    let sizes: Vec<(String, String)> = given
        .iter()
        .map(|own| ("size".into(), (*own).into()))
        .collect();
    let made = outcome(&source, &sizes, Limits::default());
    let edges = made.checked.inputs.first().map(|own| own.edges.clone());
    (told(&source, &made), edges.unwrap_or_default())
}

fn check(ty: &str, ends: [&str; 2], usual: &str, value: &str, wanted: Wanted) -> Option<String> {
    let [low, high] = ends;
    let (lines, _) = arrived(model(ty, low, high, value, usual), Some(value));
    let said: Vec<&str> = lines
        .iter()
        .filter_map(|line| line.strip_prefix("dbg "))
        .map(|line| line.rsplit(" = ").next().unwrap_or_default())
        .collect();
    let is_right = match said.as_slice() {
        [] => wanted != Wanted::Accepted,
        // two texts of one value near an end can differ in the last bit, but the range holds
        ["true", same] => wanted != Wanted::Refused && *same == "true",
        _ => false,
    };
    (!is_right).then(|| {
        format!("{ty} in {low}..={high}, given {value}: wanted {wanted:?}, and it says {lines:?}")
    })
}

fn problems(random: &mut Random) -> Vec<String> {
    let (ty, units) = *random.one(TYPES);
    let unit = *random.one(units);
    let behind = if ty == "Int" {
        0
    } else {
        random.below(7) as u32
    };
    let low = Decimal {
        digits: random.between(-99_999, 99_999),
        behind,
    };
    let most = if random.once_in(3) { 3 } else { 1_000_000 };
    let width = random.between(1, most);
    let high = low.plus(width);
    let usual = low.plus(random.between(0, width)).text(unit);
    let ends = [low.text(unit), high.text(unit)];
    let ends = [ends[0].as_str(), ends[1].as_str()];
    let mut found = Vec::new();
    let mut look = |value: &str, wanted| found.extend(check(ty, ends, &usual, value, wanted));
    look(ends[0], Wanted::Accepted);
    look(ends[1], Wanted::Accepted);
    look(&usual, Wanted::Accepted);
    look(
        &low.plus(random.between(0, width)).text(unit),
        Wanted::Accepted,
    );
    look(&low.plus(-1).text(unit), Wanted::Refused);
    look(&high.plus(1).text(unit), Wanted::Refused);
    if ty != "Int" {
        // digits that no number has, just outside and just inside of an end
        for (end, more) in [(low, -1), (low, 1), (high, -1), (high, 1)] {
            let Some(digits) = end.digits.checked_mul(1_000_000_000_000) else {
                continue;
            };
            let near = Decimal {
                digits: digits + more * random.between(1, 100_000),
                behind: end.behind + 12,
            };
            look(&near.text(unit), Wanted::Either);
        }
    }
    let (_, edges) = arrived(model(ty, ends[0], ends[1], ends[0], &usual), None);
    if edges.is_empty() {
        found.push(format!("{ty} in {}..={} has no edges", ends[0], ends[1]));
    }
    for edge in edges {
        found.extend(check(ty, ends, &usual, &edge, Wanted::Accepted));
    }
    found
}

/// Goes through many ranges. Returns how many values go wrong
pub fn run(seeds: Range<u64>) -> Result<usize> {
    let mut bad = 0;
    let all = seeds.end - seeds.start;
    for seed in seeds {
        for problem in problems(&mut Random::new(seed)) {
            bad += 1;
            println!("seed {seed}: {problem}");
        }
    }
    println!("{all} ranges, {bad} bad");
    Ok(bad)
}
