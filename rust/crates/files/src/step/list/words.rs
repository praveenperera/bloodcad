//! Numbers, places and names as a listing says them

use bloodcad_kernel::{Bounds, ShapeErrorKind, TrimmedErrorKind, V3, trig::sin};
use std::f64::consts::PI;
use std::fmt::{Display, Formatter, Result};

use super::bodies::Unlisted;
use crate::step::StepFault;

/// Two places or sizes are one when they are this close, in mm
pub(super) const SAME: f64 = 1e-3;

/// Letters of a name that a line has room for
const MOST_IN_NAME: usize = 60;

/// Places that a line names when they follow no pattern
const MOST_PLACES: usize = 6;

/// A length with up to three decimals, since files round their numbers
pub(super) struct Short(pub(super) f64);

impl Display for Short {
    fn fmt(&self, f: &mut Formatter<'_>) -> Result {
        // a rounded zero can have a sign, which would only confuse
        write!(f, "{}", (self.0 * 1e3).round() / 1e3 + 0.0)
    }
}

/// Three digits, since round faces were measured by their facets
pub(super) struct About(pub(super) f64);

impl Display for About {
    fn fmt(&self, f: &mut Formatter<'_>) -> Result {
        if !(self.0 > 0.0 && self.0.is_finite()) {
            return f.write_str("0");
        }
        let decimal = |text: String| text.parse::<f64>().expect("it was a number");
        let text = format!("{:e}", self.0);
        let (_, power) = text
            .split_once('e')
            .expect("the form of the number has one");
        let power = power.parse::<i32>().expect("it was a number") - 2;
        let digits = (self.0 / decimal(format!("1e{power}"))).round();
        write!(f, "{}", decimal(format!("{digits}e{power}")))
    }
}

/// A place as `(x, y, z)`
pub(super) struct At(pub(super) V3);

impl Display for At {
    fn fmt(&self, f: &mut Formatter<'_>) -> Result {
        let V3 { x, y, z } = self.0;
        write!(f, "({}, {}, {})", Short(x), Short(y), Short(z))
    }
}

/// The sizes of a box
pub(super) struct Sizes(pub(super) Bounds);

impl Display for Sizes {
    fn fmt(&self, f: &mut Formatter<'_>) -> Result {
        let V3 { x, y, z } = self.0.size();
        write!(f, "{} x {} x {}", Short(x), Short(y), Short(z))
    }
}

/// From where to where a box goes
pub(super) struct Reach(pub(super) Bounds);

impl Display for Reach {
    fn fmt(&self, f: &mut Formatter<'_>) -> Result {
        write!(f, "from {} to {}", At(self.0.low), At(self.0.high))
    }
}

/// The sizes of a box with its place
pub(super) struct Whole(pub(super) Bounds);

impl Display for Whole {
    fn fmt(&self, f: &mut Formatter<'_>) -> Result {
        write!(f, "{}, {}", Sizes(self.0), Reach(self.0))
    }
}

/// The axis that a direction runs along, if it is one of the three as far as [`Short`] can tell
fn axis_of(v: V3) -> Option<(&'static str, f64)> {
    let ways = [
        ("x", v.x, v.y, v.z),
        ("y", v.y, v.x, v.z),
        ("z", v.z, v.x, v.y),
    ];
    let own = ways
        .into_iter()
        .find(|(_, _, a, b)| a.abs() < 5e-4 && b.abs() < 5e-4)?;
    Some((own.0, own.1))
}

/// A way such as `+z`
pub(super) struct Way(pub(super) V3);

impl Display for Way {
    fn fmt(&self, f: &mut Formatter<'_>) -> Result {
        match axis_of(self.0) {
            Some((name, x)) => write!(f, "{}{name}", if x > 0.0 { "+" } else { "-" }),
            None => At(self.0).fmt(f),
        }
    }
}

/// A line such as `z`, which has no way, so both of its ways give the same
pub(super) struct Along(pub(super) V3);

impl Display for Along {
    fn fmt(&self, f: &mut Formatter<'_>) -> Result {
        let v = self.0;
        if let Some((name, _)) = axis_of(v) {
            return f.write_str(name);
        }
        let lead = [v.z, v.y, v.x].into_iter().find(|x| x.abs() > 5e-4);
        At(if lead.is_some_and(|x| x < 0.0) { -v } else { v }).fmt(f)
    }
}

/// `1 body` or `3 bodies`
pub(super) fn counted(n: usize, one: &str, more: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { more })
}

/// The first words, and how many more there are
pub(super) fn some_of<T: Display>(words: &[T], most: usize) -> String {
    let shown: Vec<String> = words.iter().take(most).map(ToString::to_string).collect();
    let out = shown.join(", ");
    match words.len().saturating_sub(most) {
        0 => out,
        more => format!("{out} and {more} more"),
    }
}

/// Whether a letter shows nothing but moves the cursor, colors the terminal or turns the order of
/// the text around
fn is_hidden(c: char) -> bool {
    c.is_control()
        || matches!(c, '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}')
}

/// A name from a file on one line, and not longer than a line can take
pub(super) fn tidy(name: &str) -> String {
    let mut out: String = name
        .chars()
        .take(MOST_IN_NAME)
        .map(|c| if c == '"' || is_hidden(c) { ' ' } else { c })
        .collect();
    if name.chars().nth(MOST_IN_NAME).is_some() {
        out.push_str("...");
    }
    out
}

/// The start of a text that is longer than `most` bytes, up to its last comma unless that is far off
pub(super) fn cut(text: String, most: usize) -> String {
    if text.len() <= most {
        return text;
    }
    let mut end = most - 8;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    let start = &text[..end];
    match start.rfind(',') {
        Some(comma) if 2 * comma >= most => format!("{}, ...", &start[..comma]),
        _ => format!("{start} ..."),
    }
}

/// How several places that belong together lie to each other. All of them are seen along `v`
pub(super) fn pattern(places: &[V3], v: V3) -> String {
    let n = places.len();
    let named: Vec<At> = places.iter().copied().map(At).collect();
    match places {
        [] => return String::new(),
        [_] => return format!("at {}", named[0]),
        [a, b] => {
            return format!(
                "{} apart, at {} and {}",
                Short(a.distance_to(*b)),
                named[0],
                named[1]
            );
        }
        _ => {}
    }
    let part = 1.0 / n as f64;
    let middle = places.iter().fold(V3::default(), |sum, &p| sum + p * part);
    let radius = places[0].distance_to(middle);
    let on_circle = places.iter().all(|p| {
        (p.distance_to(middle) - radius).abs() < 2.0 * SAME
            && (*p - middle).dot(v).abs() < 2.0 * SAME
    });
    if on_circle && let Some((long, wide)) = rectangle(places, radius) {
        let all: Vec<String> = named.iter().map(ToString::to_string).collect();
        return format!(
            "{} x {} apart around {}: {}",
            Short(long),
            Short(wide),
            At(middle),
            all.join(", ")
        );
    }
    if on_circle && is_even(places, 2.0 * radius * sin(PI / n as f64)) {
        return format!(
            "evenly on a circle {} wide around {}, one at {}",
            Short(2.0 * radius),
            At(middle),
            named[0]
        );
    }
    let step = places[1] - places[0];
    let in_row = places
        .windows(2)
        .all(|p| (p[1] - p[0] - step).len() < 2.0 * SAME);
    if in_row {
        return format!(
            "in a row, {} apart, from {} to {}",
            Short(step.len()),
            named[0],
            named[n - 1]
        );
    }
    format!("at {}", some_of(&named, MOST_PLACES))
}

/// The sides of the rectangle that four places on a circle make, when two of them lie across from
/// the other two
fn rectangle(places: &[V3], radius: f64) -> Option<(f64, f64)> {
    let [a, b, c, d] = *places else { return None };
    let far = [b, c, d].map(|p| a.distance_to(p));
    let across = far[0].max(far[1]).max(far[2]);
    let mut sides = far.into_iter().filter(|&x| x < across - SAME);
    let (Some(one), Some(other), None) = (sides.next(), sides.next(), sides.next()) else {
        return None;
    };
    ((across - 2.0 * radius).abs() < 4.0 * SAME).then_some((one, other))
}

/// Whether the nearest neighbor of each place is `step` away
fn is_even(places: &[V3], step: f64) -> bool {
    // more would take long, and a circle of that many places is a row of facets
    places.len() <= 1000
        && places.iter().all(|p| {
            let far = places.iter().map(|q| p.distance_to(*q));
            let nearest = far.filter(|&d| d > 0.0).fold(f64::INFINITY, f64::min);
            (nearest - step).abs() < 4.0 * SAME
        })
}

/// Where in the places of the body something is, if that is known
fn spot(word: &str, place: Option<V3>) -> String {
    place.map_or(String::new(), |p| {
        format!("{word} {} in its own places", At(p))
    })
}

/// Why there is no solid, in words that need no knowledge of the format
pub(super) fn why(fault: &Unlisted) -> String {
    let fault = match fault {
        Unlisted::Unread(fault) => fault,
        Unlisted::Unseen(e) => return format!("its faces cannot be told apart: {e}"),
    };
    match fault {
        StepFault::Surface { kind, faces } => {
            let verb = if *faces == 1 { "is" } else { "are" };
            format!("{faces} of its faces {verb} of a kind that is not read yet ({kind})")
        }
        StepFault::Curve { kind } => {
            format!("it has an edge of a kind that is not read yet ({kind})")
        }
        StepFault::Loose { kind } => {
            format!("the file has only {kind} there, which enclose nothing")
        }
        StepFault::Apart { gap } => format!(
            "an edge lies {} mm beside its face, so the file itself is wrong there",
            Short(*gap)
        ),
        StepFault::Nested => {
            "the file has only its surfaces, one inside another, and does not say \
            which of them is a hollow"
                .into()
        }
        StepFault::BadPlace => "its place in the assembly stretches or mirrors it".into(),
        StepFault::Broken(e) => match e.kind {
            TrimmedErrorKind::EitherSide { .. } => {
                "the file does not say whether one of its turned \
                faces is a dome or a hollow"
                    .into()
            }
            TrimmedErrorKind::Shape(ShapeErrorKind::TooFine) => {
                "it needs too many triangles to come as close to its faces as asked".into()
            }
            TrimmedErrorKind::Tangled => {
                format!("it passes through itself{}", spot(" near", e.place))
            }
            TrimmedErrorKind::OpenEdge => format!("its surface has a gap{}", spot(" at", e.place)),
            _ => format!("its faces do not close: {e}"),
        },
        StepFault::Damaged(e) => format!("its records are damaged: {e}"),
    }
}
