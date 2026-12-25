//! Numbers and names as files and messages show them

use std::borrow::Cow;

use bloodcad_kernel::{Direction, V3};

/// The most bytes of somebody else's text in a message
const MOST_SHOWN: usize = 64;

/// A number with up to so many decimals, without zeros at its end
pub(crate) fn trimmed(x: f64, decimals: usize) -> String {
    let text = format!("{x:.decimals$}");
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').into()
    } else {
        text
    }
}

/// A number for a person to read
pub(crate) fn short(x: f64) -> String {
    trimmed(x, 4)
}

/// A place for a person to read
pub(crate) fn spot(p: V3) -> String {
    format!("({}, {}, {})", short(p.x), short(p.y), short(p.z))
}

/// Keeps a name from elsewhere from filling the message
pub(crate) fn cut(text: &str) -> Cow<'_, str> {
    if text.len() <= MOST_SHOWN {
        text.into()
    } else {
        format!("{}...", &text[..text.floor_char_boundary(MOST_SHOWN)]).into()
    }
}

/// Six decimals, without a negative zero. What is smaller is rounding, and hides what a number is
pub(crate) fn tidy(x: f64) -> f64 {
    (x * 1e6).round() / 1e6 + 0.0
}

/// Four decimals, as files round points by about 0.00001 mm. What is smaller stays, since it is not
/// nothing
pub(crate) fn settled(x: f64) -> f64 {
    let near = (x * 1e4).round() / 1e4 + 0.0;
    if near == 0.0 { x } else { near }
}

/// Up to six decimals, without zeros at the end
pub(crate) fn plain(x: f64) -> String {
    trimmed(tidy(x), 6)
}

/// One decimal, for a number that only has to give an idea
pub(crate) fn brief(x: f64) -> String {
    plain((x * 10.0).round() / 10.0)
}

/// A place that was measured
pub(crate) fn place_text(p: V3) -> String {
    let [x, y, z] = [p.x, p.y, p.z].map(|x| plain(settled(x)));
    format!("({x}, {y}, {z})")
}

/// A point or a move as the design or a file has it, with every decimal
pub(crate) fn point_text(p: V3) -> String {
    format!("({}, {}, {})", plain(p.x), plain(p.y), plain(p.z))
}

/// The size of a box
pub(crate) fn size_text(size: V3) -> String {
    let [x, y, z] = [size.x, size.y, size.z].map(plain);
    format!("{x} x {y} x {z} mm")
}

/// A direction for a person to read, such as +x for a world axis
pub(crate) fn way_text(way: Direction) -> String {
    let v = way.vector();
    let along = [("x", v.x), ("y", v.y), ("z", v.z)];
    match along.iter().find(|(_, share)| share.abs() > 1.0 - 1e-12) {
        Some((name, share)) => format!("{}{name}", if *share > 0.0 { "+" } else { "-" }),
        None => place_text(v),
    }
}

/// The same without spaces or parentheses, for an answer ID
pub(crate) fn way_id(way: Direction) -> String {
    let v = way.vector();
    let along = [("x", v.x), ("y", v.y), ("z", v.z)];
    match along.iter().find(|(_, share)| share.abs() > 1.0 - 1e-12) {
        Some((name, share)) => format!("{}{name}", if *share > 0.0 { "+" } else { "-" }),
        None => {
            let [x, y, z] = [v.x, v.y, v.z].map(|x| plain(settled(x)));
            format!("{x},{y},{z}")
        }
    }
}
