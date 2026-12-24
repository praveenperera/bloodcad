//! Whether a part fits on a bed

use super::{ON_BED, from_above};
use crate::curve::by_place;
use crate::error::{ShapeError, ShapeErrorKind::BadSize};
use crate::solid::Solid;
use crate::tolerance::REACH;
use crate::trig::sin_cos_degrees;
use crate::vector::{V2, v2};

/// The room in which a printer can print, in mm. The bed starts at x = 0 and y = 0
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PrintRoom {
    width: f64,
    depth: f64,
    height: f64,
}

impl PrintRoom {
    /// Fails with `BadSize` unless each size is above 0 and at most [`REACH`]
    pub fn new(width: f64, depth: f64, height: f64) -> Result<Self, ShapeError> {
        if [width, depth, height]
            .iter()
            .all(|&size| size > 0.0 && size <= REACH)
        {
            Ok(Self {
                width,
                depth,
                height,
            })
        } else {
            Err(BadSize.into())
        }
    }
}

/// Whether a solid fits in a printer as it stands. Its place in x and y does not matter
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BedFit {
    /// It fits without a turn
    Fits,
    /// It fits after a turn around the vertical axis, counterclockwise seen from above
    FitsTurned {
        /// In degrees
        degrees: f64,
    },
    /// No turn around the vertical axis makes it fit
    TooWide,
    /// It is taller than the room
    TooTall {
        /// By so much, in mm
        by: f64,
    },
}

impl Solid {
    /// Whether the solid fits in a printer as it stands, with `margin` mm free around it
    ///
    /// Turns around the vertical axis are tried in steps of a quarter degree, so a part that fits
    /// only between two steps counts as too wide. Fails with `BadSize` for a margin that is no
    /// size
    pub fn bed_fit(&self, room: PrintRoom, margin: f64) -> Result<BedFit, ShapeError> {
        if !(0.0..=REACH).contains(&margin) {
            return Err(BadSize.into());
        }
        let size = self.bounds().size();
        // rounding must not refuse a part of exactly the size of the bed
        if size.z > room.height + ON_BED {
            return Ok(BedFit::TooTall {
                by: size.z - room.height,
            });
        }
        let width = room.width - 2.0 * margin + ON_BED;
        let depth = room.depth - 2.0 * margin + ON_BED;
        if size.x <= width && size.y <= depth {
            return Ok(BedFit::Fits);
        }
        if size.y <= width && size.x <= depth {
            return Ok(BedFit::FitsTurned { degrees: 90.0 });
        }
        let rim = outer_points(self.points().iter().map(|&p| from_above(p)).collect());
        let fits = |degrees: &f64| {
            let (sin, cos) = sin_cos_degrees(*degrees);
            span_of(&rim, v2(cos, -sin)) <= width && span_of(&rim, v2(sin, cos)) <= depth
        };
        Ok((1..720)
            .map(|step| f64::from(step) / 4.0)
            .find(fits)
            .map_or(BedFit::TooWide, |degrees| BedFit::FitsTurned { degrees }))
    }
}

/// How long the points are along a direction
fn span_of(points: &[V2], d: V2) -> f64 {
    let (low, high) = points
        .iter()
        .map(|p| p.dot(d))
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), x| {
            (low.min(x), high.max(x))
        });
    high - low
}

/// The corners of the convex hull, counterclockwise
pub(super) fn outer_points(mut all: Vec<V2>) -> Vec<V2> {
    all.sort_by(|a, b| by_place(&a.x, &b.x).then_with(|| by_place(&a.y, &b.y)));
    let mut out: Vec<V2> = Vec::new();
    let mut half = |points: &mut dyn Iterator<Item = V2>| {
        let start = out.len();
        for p in points {
            while let [.., a, b] = out[start..] {
                if (b - a).cross(p - b) > 0.0 {
                    break;
                }
                out.pop();
            }
            out.push(p);
        }
        // the last point starts the other half
        out.pop();
    };
    half(&mut all.iter().copied());
    half(&mut all.iter().rev().copied());
    if out.is_empty() {
        all[..1].to_vec()
    } else {
        out
    }
}

/// The longest distance between two of the points, seen from above
pub(super) fn reach_of(points: impl IntoIterator<Item = V2>) -> f64 {
    let rim = outer_points(points.into_iter().collect());
    let mut longest: f64 = 0.0;
    for (i, &p) in rim.iter().enumerate() {
        for &q in &rim[..i] {
            longest = longest.max((p - q).len());
        }
    }
    longest
}
