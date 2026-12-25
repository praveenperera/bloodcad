//! Lists of transforms

use std::f64::consts::PI;

use feruscad_kernel::{Affine2, trig::tan, v2};

use super::scan::Scan;
use crate::error::ImportErrorKind::{self, BadSyntax};

/// A list such as `translate(10, 5) rotate(45)`, where the last one applies first
pub(super) fn transform(text: &str) -> Result<Affine2, ImportErrorKind> {
    let mut all = Affine2::shift(0.0, 0.0);
    let mut w = Scan::new(text);
    while w.has_more() {
        let name = w.take_all(|b| b.is_ascii_alphabetic());
        w.skip_blanks();
        if name == b"none" && w.peek().is_none() {
            break;
        }
        w.take(|b| b == b'(').ok_or(BadSyntax)?;
        let mut numbers = Vec::new();
        while w.has_number() {
            // no transform has more than six, so a long list stops here
            if numbers.len() == 6 {
                return Err(BadSyntax);
            }
            numbers.push(w.number()?);
        }
        w.take(|b| b == b')').ok_or(BadSyntax)?;
        all = single(name, &numbers).ok_or(BadSyntax)?.then(all);
    }
    Ok(all)
}

fn single(name: &[u8], numbers: &[f64]) -> Option<Affine2> {
    let from_origin = |x, y| Affine2 {
        x,
        y,
        origin: v2(0.0, 0.0),
    };
    let slope = |degrees: f64| (degrees.abs() < 89.9).then(|| tan(degrees * PI / 180.0));
    Some(match (name, numbers) {
        (b"matrix", &[a, b, c, d, e, f]) => Affine2 {
            x: v2(a, b),
            y: v2(c, d),
            origin: v2(e, f),
        },
        (b"translate", &[x]) => Affine2::shift(x, 0.0),
        (b"translate", &[x, y]) => Affine2::shift(x, y),
        (b"scale", &[x]) => Affine2::scale(x, x),
        (b"scale", &[x, y]) => Affine2::scale(x, y),
        (b"rotate", &[degrees]) => Affine2::turn(degrees),
        (b"rotate", &[degrees, x, y]) => Affine2::shift(-x, -y)
            .then(Affine2::turn(degrees))
            .then(Affine2::shift(x, y)),
        (b"skewX", &[degrees]) => from_origin(v2(1.0, 0.0), v2(slope(degrees)?, 1.0)),
        (b"skewY", &[degrees]) => from_origin(v2(1.0, slope(degrees)?), v2(0.0, 1.0)),
        _ => return None,
    })
}
