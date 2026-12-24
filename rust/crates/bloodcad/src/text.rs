//! Numbers and names as files and messages show them

use std::borrow::Cow;

use bloodcad_kernel::V3;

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
