//! Elements that draw something

use std::f64::consts::TAU;

use feruscad_kernel::{V2, v2};

use super::length::size;
use super::path::{EndArc, Pen};
use super::scan::Scan;
use crate::error::{
    ImportError,
    ImportErrorKind::{self, BadNumber},
};
use crate::xml::Element;

/// Draws an element. One that has no shape, or a size of zero, draws nothing
pub(super) fn draw(pen: &mut Pen, e: &Element<'_>) -> Result<(), ImportError> {
    let or_zero = |name: &str| size(e, name).map(|n| n.unwrap_or(0.0));
    let place = |x: &str, y: &str| -> Result<V2, ImportError> { Ok(v2(or_zero(x)?, or_zero(y)?)) };
    let refuses = |kind| e.fault(kind);
    match e.name() {
        "path" => pen.path(&e.text("d")?.unwrap_or_default()).map_err(refuses),
        "rect" => {
            let (at, sides) = (place("x", "y")?, place("width", "height")?);
            // a radius does not go past the middle of a side
            let r = radii(e, "rx", "ry")?;
            let r = v2(r.x.min(sides.x / 2.0), r.y.min(sides.y / 2.0));
            if [sides.x, sides.y, r.x, r.y].iter().any(|&x| x < 0.0) {
                return Err(e.fault(BadNumber));
            }
            if sides.x > 0.0 && sides.y > 0.0 {
                rectangle(pen, at, at + sides, r).map_err(refuses)?;
            }
            Ok(())
        }
        name @ ("circle" | "ellipse") => {
            let center = place("cx", "cy")?;
            let r = if name == "circle" {
                radii(e, "r", "r")?
            } else {
                radii(e, "rx", "ry")?
            };
            if r.x < 0.0 || r.y < 0.0 {
                return Err(e.fault(BadNumber));
            }
            if r.x > 0.0 && r.y > 0.0 {
                ellipse(pen, center, r).map_err(refuses)?;
            }
            Ok(())
        }
        "line" => {
            let (from, to) = (place("x1", "y1")?, place("x2", "y2")?);
            pen.move_to(from).map_err(refuses)?;
            pen.line_to(to).map_err(refuses)?;
            pen.end(false).map_err(refuses)
        }
        name @ ("polygon" | "polyline") => {
            let points = e.text("points")?.unwrap_or_default();
            corners(pen, &points, name == "polygon").map_err(refuses)
        }
        _ => Ok(()),
    }
}

/// Two radii, of which a missing one equals the other
fn radii(e: &Element<'_>, x: &str, y: &str) -> Result<V2, ImportError> {
    let (x, y) = (size(e, x)?, size(e, y)?);
    Ok(v2(x.or(y).unwrap_or(0.0), y.or(x).unwrap_or(0.0)))
}

fn ellipse(pen: &mut Pen, center: V2, r: V2) -> Result<(), ImportErrorKind> {
    let axes = [v2(r.x, 0.0), v2(0.0, r.y)];
    let start = center + axes[0];
    pen.move_to(start)?;
    pen.draw(|pen| pen.arc_to(start, center, axes, 0.0, TAU))?;
    pen.end(true)
}

fn corners(pen: &mut Pen, points: &str, is_closed: bool) -> Result<(), ImportErrorKind> {
    let mut points = Scan::new(points);
    let mut is_first = true;
    while points.has_number() {
        let p = points.point()?;
        if is_first {
            pen.move_to(p)?;
        } else {
            pen.line_to(p)?;
        }
        is_first = false;
    }
    if points.has_more() {
        return Err(BadNumber);
    }
    pen.end(is_closed)
}

/// A rectangle between two corners, whose own corners are rounded by the radii
fn rectangle(pen: &mut Pen, low: V2, high: V2, r: V2) -> Result<(), ImportErrorKind> {
    if r.x == 0.0 || r.y == 0.0 {
        pen.move_to(low)?;
        for p in [v2(high.x, low.y), high, v2(low.x, high.y)] {
            pen.line_to(p)?;
        }
        return pen.end(true);
    }
    pen.move_to(v2(low.x + r.x, low.y))?;
    for (line, to) in [
        (v2(high.x - r.x, low.y), v2(high.x, low.y + r.y)),
        (v2(high.x, high.y - r.y), v2(high.x - r.x, high.y)),
        (v2(low.x + r.x, high.y), v2(low.x, high.y - r.y)),
        (v2(low.x, low.y + r.y), v2(low.x + r.x, low.y)),
    ] {
        pen.line_to(line)?;
        pen.arc_to(EndArc {
            radii: r,
            turned: 0.0,
            is_large: false,
            is_positive: true,
            to,
        })?;
    }
    pen.end(true)
}
