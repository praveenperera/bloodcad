//! Programs about how numbers are read: many decimals, one size in several units, and sizes at the border of a range
//!
//! A size is kept here as whole digits and a power of ten, so two texts of it are equal before any number is rounded

use std::fmt::Write;

use crate::answer::Case;
use crate::generate::Chance;
use crate::units::{Factor, KINDS, LENGTH, NUMBER, Powers, UNITS, Unit};

/// The most digits that a size gets, which is more than a number of the machine can keep
const MOST_DIGITS: usize = 21;

/// An exact size: so many digits, times ten to this power, in what is kept
#[derive(Clone, Copy, Debug)]
struct Exact {
    digits: u128,
    tens: i32,
    is_negative: bool,
}

impl Exact {
    /// So many of a unit
    fn of(digits: u128, tens: i32, unit: Option<&Unit>) -> Self {
        let (times, more) = factor(unit);
        Self {
            digits: digits * times,
            tens: tens + more,
            is_negative: false,
        }
    }

    /// Its letters in a unit, if a text with an end can say it there
    fn text(self, unit: Option<&Unit>, chance: &mut Chance) -> Option<String> {
        let (times, more) = factor(unit);
        let (mut digits, mut tens) = (self.digits, self.tens - more);
        // a unit such as the inch divides some sizes only with more decimals behind the point
        for _ in 0..4 {
            if !digits.is_multiple_of(times) {
                digits = digits.checked_mul(10)?;
                tens -= 1;
            }
        }
        if !digits.is_multiple_of(times) {
            return None;
        }
        let digits = (digits / times).to_string();
        let sign = if self.is_negative { "-" } else { "" };
        let name = unit.map_or("", |own| own.name);
        let count = match tens {
            // ten to a power, in letters
            _ if chance.percent(12) => format!("{digits}e{tens}"),
            0.. => format!("{digits}{}.0", "0".repeat(tens as usize)),
            _ => {
                let behind = tens.unsigned_abs() as usize;
                let digits = format!("{digits:0>width$}", width = behind + 1);
                let (whole, part) = digits.split_at(digits.len() - behind);
                format!("{whole}.{part}")
            }
        };
        Some(format!("{sign}{count}{name}"))
    }

    /// One more in its last digit
    fn next(self) -> Self {
        Self {
            digits: self.digits + 1,
            ..self
        }
    }
}

fn factor(unit: Option<&Unit>) -> (u128, i32) {
    match unit.map(|own| &own.factor) {
        Some(Factor::Exact(times, tens)) => (u128::from(*times), *tens),
        // these units have no finite decimal expansion
        Some(Factor::Radians | Factor::Pounds(_)) => unreachable!("only decimal factors"),
        None => (1, 0),
    }
}

/// An input with exact ends
struct Input {
    name: String,
    powers: Powers,
    units: Vec<&'static Unit>,
    default: Exact,
    low: Exact,
    high: Exact,
}

/// The names of `KINDS`, and the plain number
fn kind(chance: &mut Chance) -> (&'static str, Powers) {
    match chance.below(KINDS.len() + 6) {
        at if at < KINDS.len() => KINDS[at],
        at if at < KINDS.len() + 4 => KINDS[0],
        _ => ("Number", NUMBER),
    }
}

fn digits(chance: &mut Chance) -> (u128, i32) {
    let count = 1 + chance.below(MOST_DIGITS);
    let mut own = 1 + chance.below(9) as u128;
    for _ in 1..count {
        own = own * 10 + chance.below(10) as u128;
    }
    // most sizes of a model lie between a tenth and a thousand
    (own, chance.below(4) as i32 - count as i32)
}

impl Input {
    fn new(at: usize, chance: &mut Chance) -> (Self, &'static str) {
        let (word, powers) = kind(chance);
        let units = UNITS
            .iter()
            .filter(|own| own.powers == powers && powers != NUMBER);
        let units: Vec<&Unit> = units
            .filter(|own| matches!(own.factor, Factor::Exact(..)))
            .collect();
        let unit = |chance: &mut Chance| units.first().map(|_| *chance.one(&units));
        let mut ends = [0; 2].map(|_| {
            let (digits, tens) = digits(chance);
            Exact::of(digits, tens, unit(chance))
        });
        let about = |own: &Exact| own.digits as f64 * 10f64.powi(own.tens);
        ends.sort_by(|a, b| about(a).total_cmp(&about(b)));
        let [mut low, mut high] = ends;
        match chance.below(4) {
            0 => low.is_negative = true,
            1 => {
                (low, high) = (high, low);
                low.is_negative = true;
                high.is_negative = true;
            }
            _ => {}
        }
        let default = match chance.below(20) {
            0 => high.next(),
            1 => low.next(),
            2..11 => high,
            _ => low,
        };
        let name = format!("size{at}");
        let own = Self {
            name,
            powers,
            units,
            default,
            low,
            high,
        };
        (own, word)
    }

    /// One of the ways to write a size
    fn write(&self, own: Exact, chance: &mut Chance) -> String {
        for _ in 0..3 {
            let unit = self.units.first().map(|_| *chance.one(&self.units));
            if let Some(text) = own.text(unit, chance) {
                return text;
            }
        }
        // one of these divides every size
        let plain = self
            .units
            .iter()
            .find(|own| matches!(own.factor, Factor::Exact(1, _)));
        own.text(plain.copied(), chance)
            .expect("a power of ten divides it")
    }

    /// What is left of it without its unit, with all bits
    fn bits(&self, own: &str) -> String {
        let plain = |own: &&&Unit| own.factor == Factor::Exact(1, 0);
        match self.units.iter().find(plain).or(self.units.first()) {
            Some(unit) => format!("bits({own} / 1{})", unit.name),
            None => format!("bits({own})"),
        }
    }
}

/// The program of a seed, with a size of the caller in most of them
pub fn program(seed: u64) -> Case {
    let mut chance = Chance::new(seed ^ 0xdec1);
    let mut head = String::from("//! A generated model about numbers\n\n");
    let mut steps = String::new();
    let mut inputs = Vec::new();
    for at in 0..1 + chance.below(3) {
        let (own, word) = Input::new(at, &mut chance);
        let [default, low, high] =
            [own.default, own.low, own.high].map(|end| own.write(end, &mut chance));
        let _ = writeln!(
            head,
            "/// A size\ninput {}: {word} = {default} in {low}..={high}",
            own.name
        );
        let name = own.name.clone();
        let _ = writeln!(steps, "    dbg({name})\n    dbg({})", own.bits(&name));
        for _ in 0..2 {
            let (digits, tens) = digits(&mut chance);
            let unit = own.units.first().map(|_| *chance.one(&own.units));
            let mut free = Exact::of(digits, tens, unit);
            free.is_negative = chance.percent(30);
            let end = if chance.percent(50) {
                own.low
            } else {
                own.high
            };
            let shown = [free, free, end, end].map(|size| own.write(size, &mut chance));
            let [one, same, end, end_again] = shown;
            let _ = writeln!(steps, "    dbg({one})\n    dbg({})", own.bits(&one));
            let _ = writeln!(
                steps,
                "    dbg(({one} == {same}, {end} == {end_again}, {name} <= {end}, {name} == {end}))"
            );
            let ways = [
                format!("({name} % {one})"),
                format!("({one} % {end})"),
                format!("(-{name} % {one})"),
                // so small that the exact rest is nearest to the divisor itself
                {
                    let unit = own.units.first().map_or("", |own| own.name);
                    format!("(-1e-{}{unit} % {one})", 15 + chance.below(30))
                },
                format!("(({name} - {end}) % {one})"),
            ];
            let rest = chance.one(&ways);
            let _ = writeln!(steps, "    dbg({})", own.bits(rest));
        }
        if own.powers == LENGTH {
            // the sign of a zero shows only in an angle
            let ways = [
                format!("-({name} - {name})"),
                format!("({name} - {name}) * -1"),
                format!("-({name} % {name})"),
                format!("({name} - {name}) / -3"),
                "-0mm".into(),
            ];
            let zero = chance.one(&ways);
            let _ = writeln!(
                steps,
                "    dbg(atan2({zero}, -abs({name})))\n    dbg({zero})"
            );
        }
        inputs.push(own);
    }
    let mut sizes = Vec::new();
    for own in &inputs {
        let size = match chance.below(8) {
            0 => own.low,
            1 => own.high,
            2 => own.high.next(),
            3 => own.low.next(),
            _ => continue,
        };
        sizes.push(format!("{}={}", own.name, own.write(size, &mut chance)));
    }
    let bits = crate::generate::bits_function();
    let text = format!(
        "{head}
{bits}
fn build() -> Result<Design> {{
{steps}    design(parts: [part(\"block\", box(width: 9mm, depth: 5mm, height: 5mm, center: (0mm, 0mm, 0mm))?)?])
}}
"
    );
    Case {
        text,
        sizes,
        ..Case::default()
    }
}
