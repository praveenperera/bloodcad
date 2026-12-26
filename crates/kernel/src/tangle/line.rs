//! Crossings along lines that both surfaces have as an edge

use std::cmp::Ordering;
use std::f64::consts::{FRAC_PI_2, TAU};

use crate::facet::Facet;
use crate::ids::{Table, Triangle};
use crate::solid::Solid;
use crate::tolerance::SPECK;
use crate::trig::{atan2, cos, sin};
use crate::vector::{V3, v3};
use crate::winding::Surrounding;

/// Two triangles need planes this far from parallel to have a line in common, as the sine of the
/// angle
pub(super) const CROSSING_TILT: f64 = 1e-3;

/// The line has to be this long, in mm. Around a point of a smooth surface the allowance for
/// rounding alone makes neighbors look as if they had a shorter one in common
pub(super) const CROSSING_LENGTH: f64 = 100.0 * SPECK;

/// Surfaces that are closer together than this lie on each other, in mm
const CROSSING_DEPTH: f64 = 2.0 * SPECK;

/// The surface around a line that it runs through or bends at, seen along the line
///
/// Going around counterclockwise, the material starts at `enter` and ends at `leave`
#[derive(Clone, Copy)]
struct AroundLine {
    enter: HalfSheet,
    leave: HalfSheet,
}

/// A piece of surface that leaves the line at `angle` in radians and goes on for up to `reach` mm
#[derive(Clone, Copy)]
struct HalfSheet {
    angle: f64,
    reach: f64,
}

/// A line where the surface seems to pass through itself. `twice` lies next to it where the solid
/// would be counted twice, and `never` where it would be counted less than not at all
#[derive(Clone, Copy, Debug)]
pub(super) struct DoubtfulLine {
    pub(super) middle: V3,
    twice: V3,
    never: V3,
}

/// The length of line that two triangles have in common
#[derive(Clone, Copy)]
struct SharedLine {
    middle: V3,
    along: V3,
    length: f64,
}

impl Solid {
    /// Where the surface seems to pass through itself along the line that triangles `t` and `u`
    /// have in common
    ///
    /// Triangles whose borders lie on each other hide a crossing from any test that looks at one
    /// edge and one triangle. So this compares the material all around the line. Where two surfaces
    /// only touch, either no direction lies in the material of both or none lies outside of both. A
    /// crossing has both kinds, and there the solid surrounds a point twice, or less than not at
    /// all
    ///
    /// Slivers can make a sound surface look like this, so the whole surface has the last word: see
    /// `DoubtfulLine::crosses`
    pub(super) fn crossing_along_line(
        &self,
        facets: &Table<Triangle, Facet>,
        t: Triangle,
        u: Triangle,
    ) -> Option<DoubtfulLine> {
        if self.are_neighbors(t, u) {
            return None;
        }
        let line = shared_line(&facets[t], &facets[u])?;
        let x = self.around_line(facets, t, line)?;
        let y = self.around_line(facets, u, line)?;
        let mut sheets = [x.enter, x.leave, y.enter, y.leave];
        sheets.sort_by(|a, b| a.angle.partial_cmp(&b.angle).unwrap_or(Ordering::Equal));
        let (right, up) = across_line(line.along);
        let mut twice = None;
        let mut never = None;
        for i in 0..4 {
            let (from, to) = (sheets[i], sheets[(i + 1) % 4]);
            let width = (to.angle - from.angle).rem_euclid(TAU);
            let reach = from.reach.min(to.reach);
            // surfaces that lie on each other are a little apart after rounding
            if reach * sin(width.min(FRAC_PI_2)) <= CROSSING_DEPTH {
                continue;
            }
            let angle = from.angle + width / 2.0;
            let spot = line.middle
                + (right * cos(angle) + up * sin(angle)) * (0.1 * reach.min(line.length));
            match (x.is_material(angle), y.is_material(angle)) {
                (true, true) => twice = Some(spot),
                (false, false) => never = Some(spot),
                _ => {}
            }
        }
        Some(DoubtfulLine {
            middle: line.middle,
            twice: twice?,
            never: never?,
        })
    }

    /// What the surface at triangle `t` looks like around a line that the triangle contains
    fn around_line(
        &self,
        facets: &Table<Triangle, Facet>,
        t: Triangle,
        line: SharedLine,
    ) -> Option<AroundLine> {
        let own = &facets[t];
        let [first, ..] = t.sides();
        let (mut side, mut gap) = (first, f64::INFINITY);
        for h in t.sides() {
            let inward = own
                .normal
                .cross((self.corner(h.after()) - self.corner(h)).unit());
            let d = inward.dot(line.middle - self.corner(h));
            if d < gap {
                (side, gap) = (h, d);
            }
        }
        // the material lies below a triangle, so it ends at the half on the left of the line
        let left = own.normal.cross(line.along);
        let enter = own.half_at(line, left * -1.0);
        let leave = own.half_at(line, left);
        if gap > CROSSING_DEPTH {
            return Some(AroundLine { enter, leave });
        }
        let other = &facets[self.pair()[side].triangle()];
        if other.height <= CROSSING_DEPTH {
            return None;
        }
        let far = other.normal.cross(line.along);
        let is_ahead = (self.corner(side.after()) - self.corner(side)).dot(line.along) > 0.0;
        Some(if is_ahead {
            AroundLine {
                enter: other.half_at(line, far * -1.0),
                leave,
            }
        } else {
            AroundLine {
                enter,
                leave: other.half_at(line, far),
            }
        })
    }
}

impl DoubtfulLine {
    /// Whether the whole surface surrounds one of the places as only a crossing can
    ///
    /// A place on a third surface gets a number in between, which says nothing
    pub(super) fn crosses(self, f: &Surrounding, stack: &mut Vec<u32>) -> bool {
        f.winding(self.twice, stack) > 1.9 || f.winding(self.never, stack) < -0.9
    }
}

impl AroundLine {
    fn is_material(self, angle: f64) -> bool {
        (angle - self.enter.angle).rem_euclid(TAU)
            < (self.leave.angle - self.enter.angle).rem_euclid(TAU)
    }
}

/// Two directions square to `along` and to each other
fn across_line(along: V3) -> (V3, V3) {
    let (x, y, z) = (along.x.abs(), along.y.abs(), along.z.abs());
    let off = if x <= y && x <= z {
        v3(1.0, 0.0, 0.0)
    } else if y <= z {
        v3(0.0, 1.0, 0.0)
    } else {
        v3(0.0, 0.0, 1.0)
    };
    let right = along.cross(off).unit();
    (right, along.cross(right))
}

/// The line that both triangles contain, borders included. `None` when it is too short to count
fn shared_line(t: &Facet, u: &Facet) -> Option<SharedLine> {
    if t.height <= CROSSING_DEPTH
        || u.height <= CROSSING_DEPTH
        || t.is_clear_of(u)
        || u.is_clear_of(t)
    {
        return None;
    }
    let (n, m) = (t.normal, u.normal);
    let cross = n.cross(m);
    if cross.len() < CROSSING_TILT {
        return None;
    }
    let along = cross.unit();
    let tilt = n.dot(m);
    // from a corner of `t` through its plane, straight to the line
    let from = t.at[0] + (m - n * tilt) * (m.dot(u.at[0] - t.at[0]) / (1.0 - tilt * tilt));
    let (mut low, mut high) = (f64::NEG_INFINITY, f64::INFINITY);
    for f in [t, u] {
        for i in 0..3 {
            let inward = f.normal.cross((f.at[(i + 1) % 3] - f.at[i]).unit());
            let start = inward.dot(from - f.at[i]) + SPECK;
            let slope = inward.dot(along);
            if slope.abs() < 1e-12 {
                if start < 0.0 {
                    return None;
                }
            } else if slope > 0.0 {
                low = low.max(-start / slope);
            } else {
                high = high.min(-start / slope);
            }
        }
    }
    let is_long = high - low > CROSSING_LENGTH;
    is_long.then(|| SharedLine {
        middle: from + along * ((low + high) / 2.0),
        along,
        length: high - low,
    })
}

impl Facet {
    /// Whether all of `u` lies on one side of the plane of this triangle
    fn is_clear_of(&self, u: &Self) -> bool {
        let heights = u.at.map(|p| self.over(p));
        heights.iter().all(|&h| h > SPECK) || heights.iter().all(|&h| h < -SPECK)
    }

    /// The piece of surface that a triangle is, where it leaves the line in direction `way`
    fn half_at(&self, line: SharedLine, way: V3) -> HalfSheet {
        let (right, up) = across_line(line.along);
        let reach = self
            .at
            .iter()
            .fold(0f64, |reach, &p| reach.max((p - line.middle).dot(way)));
        HalfSheet {
            angle: atan2(way.dot(up), way.dot(right)),
            reach,
        }
    }
}
