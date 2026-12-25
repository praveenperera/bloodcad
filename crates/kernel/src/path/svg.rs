//! Outlines as the `d` attribute of an SVG `path` element

use std::f64::consts::PI;
use std::fmt;

use super::{Loop, Path};
use crate::curve::{Curve, is_round};
use crate::drawing::Drawing;
use crate::trig::{atan2, sin_cos};
use crate::vector::V2;

impl Path {
    /// The path as the `d` attribute of an SVG `path` element
    ///
    /// Lines, circular and elliptical arcs and Beziers stay what they are. SVG counts y downward, so
    /// y changes its sign and the picture looks the same. Numbers have up to six decimals
    pub fn svg_path(&self) -> String {
        Chained(self.first, &self.curves).to_string()
    }

    /// Whether the path turns counterclockwise on the whole, seen as closed with a line
    ///
    /// Only a path knows this. A loop always runs counterclockwise, however it was drawn
    pub fn is_counterclockwise(&self) -> bool {
        let back = self.last.cross(self.first);
        self.curves.iter().fold(back, |twice, c| twice + c.swept()) > 0.0
    }
}

impl Loop {
    /// The loop as the `d` attribute of an SVG `path` element, as [`Path::svg_path`] writes it
    pub fn svg_path(&self) -> String {
        format!("{} Z", Chained(self.curves[0].from_point(), &self.curves))
    }
}

impl Drawing {
    /// All loops as one `d` attribute of an SVG `path` element
    ///
    /// Holes run the other way round, so both fill rules of SVG leave them open
    pub fn svg_path(&self) -> String {
        let loops: Vec<String> = self.loops().map(Loop::svg_path).collect();
        loops.join(" ")
    }
}

/// Curves that follow each other from a point
struct Chained<'a>(V2, &'a [Curve]);

impl fmt::Display for Chained<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self(from, curves) = self;
        write!(f, "M {}", Spot(*from))?;
        for &c in *curves {
            match c {
                Curve::Line { to, .. } => write!(f, " L {}", Spot(to))?,
                Curve::Bezier { a, b, to, .. } => {
                    write!(f, " C {} {} {}", Spot(a), Spot(b), Spot(to))?;
                }
                Curve::Arc { u, v, sweep, .. } => {
                    let Axes { rx, ry, tilt } = Axes::spanned_by(u, v);
                    // mirroring turns the way around the center
                    let way = u8::from(u.cross(v) * sweep <= 0.0);
                    // an arc back to its own start would vanish, and half a turn needs no choice of
                    // side
                    let count = (sweep.abs() / PI - 1e-9).ceil().max(1.0) as u32;
                    for i in 1..=count {
                        let to = Spot(c.at(f64::from(i) / f64::from(count)));
                        let (rx, ry, tilt) = (Number(rx), Number(ry), Number(-tilt));
                        write!(f, " A {rx} {ry} {tilt} 0 {way} {to}")?;
                    }
                }
            }
        }
        Ok(())
    }
}

/// Both radii of an ellipse and the angle of the first one in degrees
struct Axes {
    rx: f64,
    ry: f64,
    tilt: f64,
}

impl Axes {
    /// From any two half axes that span the ellipse
    fn spanned_by(u: V2, v: V2) -> Self {
        if is_round(u, v) {
            return Self {
                rx: u.len(),
                ry: u.len(),
                tilt: 0.0,
            };
        }
        let (sin, cos) = sin_cos(0.5 * atan2(2.0 * u.dot(v), u.dot(u) - v.dot(v)));
        let a = u * cos + v * sin;
        let b = v * cos - u * sin;
        Self {
            rx: a.len(),
            ry: b.len(),
            tilt: atan2(a.y, a.x) * 180.0 / PI,
        }
    }
}

/// A point with y downward
struct Spot(V2);

impl fmt::Display for Spot {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {}", Number(self.0.x), Number(-self.0.y))
    }
}

/// A number with up to six decimals
struct Number(f64);

impl fmt::Display for Number {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // adding zero turns -0 into 0
        write!(f, "{}", (self.0 * 1e6).round() / 1e6 + 0.0)
    }
}
