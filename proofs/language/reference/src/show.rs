//! How `dbg` and a text write a value

use crate::code::Program;
use crate::units::{MASS, NUMBER, Powers};
use crate::value::Value;

/// Stands in a line for letters that this evaluator cannot know
pub const HOLE: char = '\u{1a}';

/// The most letters of a value that `dbg` prints
const LONGEST: usize = 4000;

/// The most letters of the text in front of it
const LONGEST_SOURCE: usize = 400;

/// One part of a printed `dbg` line
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Piece {
    /// Must match the product's text byte-for-byte
    Exact(String),
    /// Derived from `rad` or a rough transcendental call; numbers inside may differ by 1e-9 relative
    Rough(String),
    /// Unknown value; matches any text in the product
    Hole,
}

/// A line of `dbg`: the text of the value as the program has it, and the value
pub fn line(source: &str, value: &Value, program: &Program) -> String {
    let source = cut(source, LONGEST_SOURCE);
    format!("{source} = {}", cut(&show(value, program), LONGEST))
}

/// The same line of `dbg`, broken into exact, rough and unknown pieces
pub fn line_pieces(source: &str, value: &Value, program: &Program) -> Vec<Piece> {
    let mut val = Vec::new();
    push_value(&mut val, value, program);
    let val = cut_pieces(val, LONGEST);
    let mut all = vec![Piece::Exact(format!("{} = ", cut(source, LONGEST_SOURCE)))];
    all.extend(val);
    merge_pieces(all)
}

/// Whether a line of the product matches these pieces
pub fn matches_pieces(pieces: &[Piece], other: &str) -> bool {
    match pieces {
        [] => other.is_empty(),
        [Piece::Exact(own), tail @ ..] => other
            .strip_prefix(own.as_str())
            .is_some_and(|rest| matches_pieces(tail, rest)),
        [Piece::Hole] => true,
        [Piece::Rough(own)] => is_close(own, other),
        [Piece::Hole, Piece::Exact(next), tail @ ..] => all_indices(other, next.as_str())
            .any(|at| matches_pieces(tail, &other[at + next.len()..])),
        [Piece::Rough(own), Piece::Exact(next), tail @ ..] => all_indices(other, next.as_str())
            .any(|at| {
                is_close(own, &other[..at]) && matches_pieces(tail, &other[at + next.len()..])
            }),
        [Piece::Rough(own), tail @ ..] => other
            .char_indices()
            .map(|(at, _)| at)
            .chain(std::iter::once(other.len()))
            .any(|at| is_close(own, &other[..at]) && matches_pieces(tail, &other[at..])),
        [Piece::Hole, tail @ ..] => other
            .char_indices()
            .map(|(at, _)| at)
            .chain(std::iter::once(other.len()))
            .any(|at| matches_pieces(tail, &other[at..])),
    }
}

/// Every starting byte offset of `needle` in `haystack`, including overlapping ones
fn all_indices<'a>(haystack: &'a str, needle: &'a str) -> impl Iterator<Item = usize> + 'a {
    let mut from = 0;
    std::iter::from_fn(move || {
        if from > haystack.len() {
            return None;
        }
        let found = haystack[from..].find(needle)?;
        let at = from + found;
        from = at + haystack[at..].chars().next().map_or(1, char::len_utf8);
        Some(at)
    })
}

fn merge_pieces(pieces: Vec<Piece>) -> Vec<Piece> {
    let mut out: Vec<Piece> = Vec::new();
    for piece in pieces {
        match (out.last_mut(), piece) {
            (_, Piece::Exact(own)) if own.is_empty() => {}
            (Some(Piece::Exact(last)), Piece::Exact(own)) => last.push_str(&own),
            (Some(Piece::Hole), Piece::Hole) => {}
            (_, own) => out.push(own),
        }
    }
    out
}

fn cut_pieces(pieces: Vec<Piece>, most: usize) -> Vec<Piece> {
    let total: usize = pieces
        .iter()
        .map(|own| match own {
            Piece::Exact(text) | Piece::Rough(text) => text.len(),
            Piece::Hole => HOLE.len_utf8(),
        })
        .sum();
    if total <= most {
        return pieces;
    }
    let mut out = Vec::new();
    let mut left = most;
    for piece in pieces {
        match piece {
            Piece::Exact(text) => {
                if text.len() <= left {
                    left -= text.len();
                    out.push(Piece::Exact(text));
                } else {
                    let end = text.floor_char_boundary(left);
                    out.push(Piece::Exact(text[..end].into()));
                    break;
                }
            }
            Piece::Rough(text) => {
                if text.len() <= left {
                    left -= text.len();
                    out.push(Piece::Rough(text));
                } else {
                    let end = text.floor_char_boundary(left);
                    out.push(Piece::Rough(text[..end].into()));
                    break;
                }
            }
            Piece::Hole => {
                if HOLE.len_utf8() <= left {
                    left -= HOLE.len_utf8();
                    out.push(Piece::Hole);
                } else {
                    break;
                }
            }
        }
    }
    out.push(Piece::Exact(" ..".into()));
    out
}

fn push_value(out: &mut Vec<Piece>, value: &Value, program: &Program) {
    let push_list = |out: &mut Vec<Piece>, values: &[Value]| {
        for (at, own) in values.iter().enumerate() {
            if at > 0 {
                out.push(Piece::Exact(", ".into()));
            }
            push_value(out, own, program);
        }
    };
    let push_named = |out: &mut Vec<Piece>,
                      name: &str,
                      fields: &[(String, crate::types::Ty)],
                      values: &[Value]| {
        if fields.is_empty() {
            out.push(Piece::Exact(name.to_string()));
            return;
        }
        out.push(Piece::Exact(format!("{name}(")));
        for (at, ((field, _), value)) in fields.iter().zip(values).enumerate() {
            if at > 0 {
                out.push(Piece::Exact(", ".into()));
            }
            out.push(Piece::Exact(format!("{field}: ")));
            push_value(out, value, program);
        }
        out.push(Piece::Exact(")".into()));
    };
    let leaf = |text: String, rough: bool| {
        if rough {
            Piece::Rough(text)
        } else {
            Piece::Exact(text)
        }
    };
    match value {
        Value::Unknown | Value::Thing(_) => out.push(Piece::Hole),
        Value::Letters(pieces, rough) => {
            for (at, own) in pieces.iter().enumerate() {
                if at > 0 {
                    out.push(Piece::Hole);
                }
                if !own.is_empty() {
                    out.push(leaf(own.clone(), *rough));
                }
            }
        }
        Value::Whole(own, rough) => out.push(leaf(own.to_string(), *rough)),
        Value::Size(own, powers, rough) => out.push(leaf(size(*own, *powers), *rough)),
        Value::Bool(own) => out.push(Piece::Exact(own.to_string())),
        Value::Text(own, rough) => out.push(leaf(own.to_string(), *rough)),
        Value::Point(parts, rough) => {
            let texts: Vec<String> = parts.iter().map(|own| number(*own) + "mm").collect();
            out.push(leaf(format!("({})", texts.join(", ")), *rough));
        }
        Value::Fault(own) => match &own.reason {
            Some(own) => out.push(Piece::Exact(own.to_string())),
            None => out.push(Piece::Hole),
        },
        Value::List(own) if own.len() > MOST_SHOWN => {
            out.push(Piece::Exact("[".into()));
            push_list(out, &own[..MOST_SHOWN]);
            out.push(Piece::Exact(format!(", .. {} in all]", own.len())));
        }
        Value::List(own) => {
            out.push(Piece::Exact("[".into()));
            push_list(out, own);
            out.push(Piece::Exact("]".into()));
        }
        Value::Tuple(own) => {
            out.push(Piece::Exact("(".into()));
            push_list(out, own);
            out.push(Piece::Exact(")".into()));
        }
        Value::Option(None) => out.push(Piece::Exact("None".into())),
        Value::Option(Some(own)) => {
            out.push(Piece::Exact("Some(".into()));
            push_value(out, own, program);
            out.push(Piece::Exact(")".into()));
        }
        Value::Result(Ok(own)) => {
            out.push(Piece::Exact("Ok(".into()));
            push_value(out, own, program);
            out.push(Piece::Exact(")".into()));
        }
        Value::Result(Err(own)) => {
            out.push(Piece::Exact("Err(".into()));
            let fault = Value::Fault(own.clone());
            push_value(out, &fault, program);
            out.push(Piece::Exact(")".into()));
        }
        Value::Record(at, values) => {
            let own = &program.records[*at];
            push_named(out, &own.name, &own.fields, values);
        }
        Value::Case(at, case, values) => {
            let own = &program.enums[*at].cases[*case];
            push_named(out, &own.name, &own.fields, values);
        }
    }
}

/// How many values of a list a line holds
const MOST_SHOWN: usize = 12;

/// As many whole letters as fit into so many bytes
fn cut(own: &str, most: usize) -> String {
    if own.len() <= most {
        return own.into();
    }
    format!("{} ..", &own[..own.floor_char_boundary(most)])
}

/// Whether a line of the product is this one, with any letters in place of the holes
pub fn is_same(own: &str, other: &str) -> bool {
    let mut pieces = own.split(HOLE);
    let first = pieces.next().unwrap_or_default();
    let Some(mut rest) = other.strip_prefix(first) else {
        return false;
    };
    let mut last = None;
    for piece in pieces {
        if let Some(before) = last.replace(piece) {
            let Some(at) = rest.find(before) else {
                return false;
            };
            rest = &rest[at + before.len()..];
        }
    }
    match last {
        None => rest.is_empty(),
        Some(last) => rest.ends_with(last),
    }
}

/// Whether two lines differ in nothing but the last digits of their numbers, some of which may be written as `3p-2`
pub fn is_close(own: &str, other: &str) -> bool {
    let (own, other) = (apart(own), apart(other));
    own.len() == other.len()
        && own
            .iter()
            .zip(&other)
            .all(|(own, other)| match (own, other) {
                (Ok(own), Ok(other)) => (own - other).abs() <= 1e-9 * own.abs().max(other.abs()),
                (own, other) => own == other,
            })
}

/// The numbers of a line, and the letters between them
fn apart(line: &str) -> Vec<Result<f64, String>> {
    let mut all = Vec::new();
    let mut letters = String::new();
    let mut rest = line;
    while let Some(first) = rest.chars().next() {
        if !first.is_ascii_digit() {
            letters.push(first);
            rest = &rest[first.len_utf8()..];
            continue;
        }
        let digits = |own: &str| {
            own.find(|own: char| !own.is_ascii_digit() && own != '.')
                .unwrap_or(own.len())
        };
        let end = digits(rest);
        // `0..9` is no number, and has to be the same
        let Ok(number) = rest[..end].trim_end_matches('.').parse::<f64>() else {
            letters.push_str(&rest[..end]);
            rest = &rest[end..];
            continue;
        };
        rest = &rest[end..];
        let mut power = 0;
        if let Some(behind) = rest.strip_prefix('p') {
            let sign = usize::from(behind.starts_with('-'));
            let end = sign + digits(&behind[sign..]);
            if let Ok(own) = behind[..end].parse::<i32>() {
                power = own;
                rest = &behind[end..];
            }
        }
        all.push(Err(std::mem::take(&mut letters)));
        all.push(Ok(number * 2_f64.powi(power)));
    }
    all.push(Err(letters));
    all
}

/// The letters of a value
pub fn show(value: &Value, program: &Program) -> String {
    let all = |values: &[Value]| {
        let texts: Vec<String> = values.iter().map(|own| show(own, program)).collect();
        texts.join(", ")
    };
    let named = |name: &str, fields: &[(String, crate::types::Ty)], values: &[Value]| {
        if fields.is_empty() {
            return name.to_string();
        }
        let texts: Vec<String> = fields
            .iter()
            .zip(values)
            .map(|((field, _), value)| format!("{field}: {}", show(value, program)))
            .collect();
        format!("{name}({})", texts.join(", "))
    };
    match value {
        Value::Unknown | Value::Thing(_) => HOLE.to_string(),
        Value::Letters(pieces, _) => pieces.join(&HOLE.to_string()),
        Value::Whole(own, _) => own.to_string(),
        Value::Size(own, powers, _) => size(*own, *powers),
        Value::Bool(own) => own.to_string(),
        Value::Text(own, _) => own.to_string(),
        Value::Point(parts, _) => {
            let texts: Vec<String> = parts.iter().map(|own| number(*own) + "mm").collect();
            format!("({})", texts.join(", "))
        }
        Value::Fault(own) => match &own.reason {
            Some(own) => own.to_string(),
            None => HOLE.to_string(),
        },
        Value::List(own) if own.len() > MOST_SHOWN => {
            format!("[{}, .. {} in all]", all(&own[..MOST_SHOWN]), own.len())
        }
        Value::List(own) => format!("[{}]", all(own)),
        Value::Tuple(own) => format!("({})", all(own)),
        Value::Option(None) => "None".into(),
        Value::Option(Some(own)) => format!("Some({})", show(own, program)),
        Value::Result(Ok(own)) => format!("Ok({})", show(own, program)),
        Value::Result(Err(own)) => {
            let fault = Value::Fault(own.clone());
            format!("Err({})", show(&fault, program))
        }
        Value::Record(at, values) => {
            let own = &program.records[*at];
            named(&own.name, &own.fields, values)
        }
        Value::Case(at, case, values) => {
            let own = &program.enums[*at].cases[*case];
            named(&own.name, &own.fields, values)
        }
    }
}

/// Six decimals at most, without zeros at the end
fn number(own: f64) -> String {
    if own.abs() >= 1e15 {
        return format!("{own:e}");
    }
    let text = format!("{own:.6}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" {
        "0".into()
    } else {
        text.into()
    }
}

/// A quantity scaled by 10^places, shifting the decimal exponent directly once it prints with `e`
fn scaled(own: f64, places: i32) -> String {
    let shown = own * 10_f64.powi(places);
    if !shown.is_finite() || shown.abs() >= 1e15 {
        let text = format!("{own:e}");
        let (digits, power) = text.split_once('e').expect("an exponent");
        let power: i32 = power.parse().expect("a whole number");
        return format!("{digits}e{}", power + places);
    }
    number(shown)
}

fn size(own: f64, powers: Powers) -> String {
    let unit = match powers.0 {
        _ if powers == NUMBER => "",
        _ if powers == MASS && own.abs() < 1e-3 => return scaled(own, 6) + "g",
        _ if powers == MASS => return scaled(own, 3) + "kg",
        [1, 0, 0, 0, 0] => "mm",
        [2, 0, 0, 0, 0] => "mm2",
        [3, 0, 0, 0, 0] => "mm3",
        [0, 0, 1, 0, 0] => "s",
        [0, 0, 0, 1, 0] => "K",
        [0, 0, 0, 0, 1] => "deg",
        [1, 1, -2, 0, 0] => "N",
        [-1, 1, -2, 0, 0] => "MPa",
        [2, 1, -2, 0, 0] => "Nmm",
        [-3, 1, 0, 0, 0] => return scaled(own, 9) + "g/cm3",
        _ => return format!("{} {}", number(own), product(powers)),
    };
    number(own) + unit
}

/// `mm^4`, `mm * t`, `mm / s^2`
fn product(powers: Powers) -> String {
    let names = ["mm", "t", "s", "K", "deg"];
    let side = |sign: i32| {
        let factors = names.iter().zip(powers.0).filter(|own| own.1 * sign > 0);
        let factors: Vec<String> = factors
            .map(|(name, power)| match power * sign {
                1 => name.to_string(),
                power => format!("{name}^{power}"),
            })
            .collect();
        factors.join(" * ")
    };
    let (over, mut under) = (side(1), side(-1));
    if under.contains(' ') {
        under = format!("({under})");
    }
    let over = if over.is_empty() { "1".into() } else { over };
    if under.is_empty() {
        over
    } else {
        format!("{over} / {under}")
    }
}
