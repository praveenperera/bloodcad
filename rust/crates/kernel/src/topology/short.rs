//! Numbers for people, without the last digits that only the arithmetic made

use std::fmt;

use crate::vector::V3;

/// A number with up to four decimals
pub(super) struct Short(pub(super) f64);

impl fmt::Display for Short {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let rounded = (self.0 * 1e4).round() / 1e4;
        // a rounded zero can have a sign, which would only confuse
        write!(f, "{}", if rounded == 0.0 { 0.0 } else { rounded })
    }
}

/// A place or a direction
pub(super) struct ShortPlace(pub(super) V3);

impl fmt::Display for ShortPlace {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let V3 { x, y, z } = self.0;
        write!(f, "({}, {}, {})", Short(x), Short(y), Short(z))
    }
}
