//! On which side of an outline a point lies

use crate::curve::{Curve, MEET};
use crate::error::{ShapeError, ShapeErrorKind::Unclear};
use crate::path::Loop;
use crate::profile::Profile;
use crate::region::encloses;
use crate::tolerance::Tolerance;
use crate::trig::{cos, sin};
use crate::vector::{V2, v2};

/// Where a point lies
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PointSide {
    /// In the material
    Inside,
    /// Beside it, or in a hole
    Outside,
    /// Within 0.00002 mm of an edge
    OnEdge,
}

/// How sure a ray from `o` along `d` passes the ends of a curve, from 0 to 1. Rays through a corner
/// tell nothing
pub(crate) fn ends_beside(c: &Curve, o: V2, d: V2) -> f64 {
    // two curves meet at an end. Rounding decides which of them a ray through it crosses, if any
    [c.from_point(), c.to_point()]
        .iter()
        .fold(1.0, |least, &p| {
            let way = p - o;
            if d.dot(way) > -MEET {
                least.min(d.cross(way).abs() / (100.0 * MEET))
            } else {
                least
            }
        })
}

impl Loop {
    /// How often the loop runs around a point, counterclockwise. Fails for a point too close to the
    /// loop
    pub(crate) fn winds_around(&self, p: V2) -> Result<i32, ShapeError> {
        let mut best = 0.0;
        let mut answer = 0;
        for angle in [0.3f64, 1.4, 2.9, 3.7, 4.4, 5.6] {
            let d = v2(cos(angle), sin(angle));
            let mut clear = 1f64;
            let mut count = 0;
            for c in self.curves() {
                if !c.bounds().flat().lies_ahead(p, d) {
                    continue;
                }
                clear = clear.min(ends_beside(c, p, d));
                for u in c.passes(p, d) {
                    let along = d.dot(c.raw(u) - p);
                    let slope = d.cross(c.heading(u));
                    clear = clear.min(slope.abs()).min(along.abs() / (100.0 * MEET));
                    if along > 0.0 {
                        count += if slope > 0.0 { 1 } else { -1 };
                    }
                }
            }
            if clear > best {
                best = clear;
                answer = count;
            }
            if best > 0.2 {
                return Ok(answer);
            }
        }
        if best < 1e-3 {
            Err(Unclear.in_sketch(p))
        } else {
            Ok(answer)
        }
    }
}

impl Profile {
    /// Whether a point lies in the material. Points within 0.00002 mm of an edge are on it
    pub fn side_of(&self, at: V2) -> PointSide {
        let mut n = 0;
        for l in self.loops() {
            if l.nearest(at).distance <= MEET {
                return PointSide::OnEdge;
            }
            // a point off the edge can always be told apart, if need be on the facets
            n += l.winds_around(at).unwrap_or_else(|_| {
                let is_inside = encloses(&l.sample(&l.facets(Tolerance::STANDARD)), at);
                match (is_inside, l.area() > 0.0) {
                    (false, _) => 0,
                    (true, true) => 1,
                    (true, false) => -1,
                }
            });
        }
        if n > 0 {
            PointSide::Inside
        } else {
            PointSide::Outside
        }
    }
}
