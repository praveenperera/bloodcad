//! Lengths, properties and the size of the page

use std::borrow::Cow;

use bloodcad_kernel::{Affine2, V2, v2};

use super::scan::Scan;
use crate::error::{
    ImportError,
    ImportErrorKind::{self, BadNumber, BadUnit, Unsupported},
};
use crate::xml::Element;

/// Millimeters in an inch, of which SVG makes 96 pixels
const INCH: f64 = 25.4;

/// What comes behind the number of a length
#[derive(Clone, Copy, Debug, PartialEq)]
enum Unit {
    /// Nothing or `px`, which is one unit of the drawing
    User,
    /// A real one, with its size in mm
    Real(f64),
    /// A part of the window of a browser or of the size of the letters
    Relative,
    Unknown,
}

/// Reads a length. One in letter sizes has no number, as that would say nothing
fn length(text: &str) -> Result<(f64, Unit), ImportErrorKind> {
    let text = text.trim();
    // the unit em starts like the exponent of a number
    if text.ends_with("em") || text.ends_with("ex") {
        return Ok((f64::NAN, Unit::Relative));
    }
    let mut w = Scan::new(text);
    let n = w.number()?;
    let unit = match w.rest().trim_ascii() {
        b"" | b"px" => Unit::User,
        b"mm" => Unit::Real(1.0),
        b"cm" => Unit::Real(10.0),
        b"Q" => Unit::Real(0.25),
        b"in" => Unit::Real(INCH),
        b"pt" => Unit::Real(INCH / 72.0),
        b"pc" => Unit::Real(INCH / 6.0),
        b"%" => Unit::Relative,
        _ => Unit::Unknown,
    };
    Ok((n, unit))
}

/// Millimeters for a length with a unit of its own, or nothing for pixels, percents and plain
/// numbers
fn real_size(e: &Element<'_>, name: &str) -> Result<Option<f64>, ImportError> {
    let Some(text) = e.text(name)? else {
        return Ok(None);
    };
    match length(&text).map_err(|kind| e.fault(kind))? {
        (n, Unit::Real(size)) if n > 0.0 => Ok(Some(n * size)),
        (_, Unit::Real(_)) => Err(e.fault(BadNumber)),
        (_, Unit::Unknown) => Err(e.fault(BadUnit)),
        (_, Unit::User | Unit::Relative) => Ok(None),
    }
}

/// A length in units of the drawing, of which 96 make an inch when another unit is named
pub(super) fn size(e: &Element<'_>, name: &str) -> Result<Option<f64>, ImportError> {
    let Some(text) = e.text(name)? else {
        return Ok(None);
    };
    match length(&text).map_err(|kind| e.fault(kind))? {
        (n, Unit::User) => Ok(Some(n)),
        // nothing is nothing in any unit
        (0.0, _) => Ok(Some(0.0)),
        (n, Unit::Real(size)) => {
            let sign = if n < 0.0 { -1.0 } else { 1.0 };
            Ok(Some(sign * (n.abs() * size) * 96.0 / INCH))
        }
        (_, Unit::Relative) => Err(e.fault(Unsupported)),
        (_, Unit::Unknown) => Err(e.fault(BadUnit)),
    }
}

/// A property from the `style` attribute, which goes before the attribute of the same name
pub(super) fn look<'e>(
    e: &'e Element<'_>,
    name: &str,
) -> Result<Option<Cow<'e, str>>, ImportError> {
    if let Some(value) = styled(e, name)? {
        return Ok(Some(value.into()));
    }
    let text = e.text(name)?;
    Ok(text.map(|t| match t {
        Cow::Borrowed(t) => t.trim().into(),
        Cow::Owned(t) => t.trim().to_owned().into(),
    }))
}

/// What a `style` attribute says about a property. The last rule counts, unless one is
/// `!important`
pub(super) fn styled(e: &Element<'_>, name: &str) -> Result<Option<String>, ImportError> {
    let Some(style) = e.text("style")? else {
        return Ok(None);
    };
    let mut found = None;
    let mut is_strong = false;
    for rule in style.split(';') {
        let Some((key, value)) = rule.split_once(':') else {
            continue;
        };
        if key.trim() != name || value.contains(':') {
            continue;
        }
        let (value, is_important) = match value.split_once('!') {
            Some((value, _)) => (value, true),
            None => (value, false),
        };
        if is_strong && !is_important {
            continue;
        }
        is_strong = is_important;
        found = Some(value.trim());
    }
    Ok(found.map(String::from))
}

/// The page of a file with a real size
#[derive(Clone, Copy, Debug)]
pub(super) struct Page {
    /// Its left upper corner in the numbers of the file
    corner: V2,
    /// Millimeters per unit along both axes
    scale: V2,
    /// How far the drawing goes into the page, in mm to the right and up
    inset: V2,
}

impl Page {
    /// The page of the outermost element, unless it has no real size
    pub(super) fn of(e: &Element<'_>) -> Result<Option<Self>, ImportError> {
        let (width, height) = (real_size(e, "width")?, real_size(e, "height")?);
        if width.is_none() && height.is_none() {
            return Ok(None);
        }
        let Some(view) = e.text("viewBox")? else {
            // without a view box, the units of the content are pixels
            let pixel = INCH / 96.0;
            return Ok(Some(Self {
                corner: v2(0.0, 0.0),
                scale: v2(pixel, pixel),
                inset: v2(0.0, 0.0),
            }));
        };
        let mut words = Scan::new(&view);
        let mut point = || words.point().map_err(|kind| e.fault(kind));
        let (corner, size) = (point()?, point()?);
        if !(size.x > 0.0 && size.y > 0.0) || words.has_number() {
            return Err(e.fault(BadNumber));
        }
        let (x, y) = (width.map(|w| w / size.x), height.map(|h| h / size.y));
        let (x, y) = (x.or(y).unwrap_or(1.0), y.or(x).unwrap_or(1.0));
        let fitting = e.text("preserveAspectRatio")?.unwrap_or_default();
        let has = |word: &str| fitting.contains(word);
        if has("none") {
            return Ok(Some(Self {
                corner,
                scale: v2(x, y),
                inset: v2(0.0, 0.0),
            }));
        }
        let even = if has("slice") { x.max(y) } else { x.min(y) };
        // the drawing stands in the middle of a page of another form, unless the file says
        // otherwise
        let share = |least: &str, most: &str| {
            if has(least) {
                0.0
            } else if has(most) {
                1.0
            } else {
                0.5
            }
        };
        let (right, down) = (share("xMin", "xMax"), share("YMin", "YMax"));
        Ok(Some(Self {
            corner,
            scale: v2(even, even),
            inset: v2(right * (x - even) * size.x, -down * (y - even) * size.y),
        }))
    }

    /// Takes the numbers of the file to millimeters with y up, from the left upper corner
    pub(super) fn place(self) -> Affine2 {
        Affine2::shift(-self.corner.x, -self.corner.y)
            .then(Affine2::scale(self.scale.x, -self.scale.y))
            .then(Affine2::shift(self.inset.x, self.inset.y))
    }
}
