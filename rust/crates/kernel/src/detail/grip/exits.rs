//! Where the grooves of an open band leave a part
//!
//! The tool goes on past the end of the part, so it meets what the part ends with there, such as a
//! lid, a bevel or the start of a shoulder. It may not meet a hole, a groove around the part or the
//! inside of a thin wall

use std::cell::Cell;

use super::super::error::{DetailError, DetailErrorKind};
use super::super::texture::Rim;
use super::super::tool::{Facing, Tool};
use crate::bounds::Bounds;
use crate::budget::{Limit, step};
use crate::ids::{Id, Triangle};
use crate::skin::Span;
use crate::skin::turned::{Turned, on_right, triangle_middle};
use crate::solid::Solid;
use crate::tolerance::SPECK;
use crate::tree::BoxTree;
use crate::vector::{V2, V3};

/// The least that an end which also looks outwards looks the way that the grooves go, as a cosine. A
/// shoulder that begins smoothly does so by half the turn of a facet, and the side of the next step
/// not at all
const LEAST_RISE: f64 = 1e-3;

/// The same for an end that does not look outwards
const LEAST_RISE_INWARD: f64 = 0.1;

/// An end that looks the way that the grooves go by more than this, as a cosine, cuts across the wall
/// and is no hollow. The rim of a bowl leans inwards like the inside of a funnel, with the other side
/// of the bowl in front of it
const LEAST_RISE_ACROSS: f64 = 0.9;

/// How far past an end the way on is looked at, in mm
const PAST: f64 = 10.0 * SPECK;

/// The ends of the part that a band runs over
pub(super) struct Exits<'a> {
    part: &'a Solid,
    shape: &'a Turned,
    /// From one end of the band to the other along the curve
    band: Span,
    rim: Rim,
    tree: BoxTree,
}

/// Whether a line from one place to another passes a triangle
fn passes(from: V3, to: V3, [a, b, c]: [V3; 3]) -> bool {
    let side = |p: V3, q: V3, r: V3, s: V3| (q - p).cross(r - p).dot(s - p);
    let (start, end) = (side(a, b, c, from), side(a, b, c, to));
    let around = [(a, b), (b, c), (c, a)].map(|(p, q)| side(from, to, p, q));
    start * end < 0.0 && (around.iter().all(|&s| s >= 0.0) || around.iter().all(|&s| s <= 0.0))
}

impl<'a> Exits<'a> {
    /// `is_surface` tells whether a triangle of the part lies on the surface of the grip
    pub(super) fn new(
        part: &'a Solid,
        shape: &'a Turned,
        band: Span,
        is_surface: impl Fn([V3; 3]) -> bool,
    ) -> Self {
        Self {
            part,
            shape,
            band,
            rim: Rim::new(part, is_surface),
            tree: part.tree(SPECK),
        }
    }

    /// Refuses grooves that meet more of the part than its surface and its ends
    pub(super) fn check(
        &self,
        tool: &Tool,
        made: &Solid,
        is_surface: impl Fn([V3; 3]) -> bool,
    ) -> Result<(), DetailError> {
        let spent = Cell::new(None);
        tool.check_way(self.part, is_surface, |seen| {
            self.ends_part(seen).unwrap_or_else(|limit| {
                spent.set(Some(limit));
                true
            })
        })?;
        if let Some(limit) = spent.get() {
            return Err(limit.into());
        }
        // whatever else happens to a thin wall, no groove makes a hole or cuts anything loose
        if made.euler() != self.part.euler() || made.shell_count() != self.part.shell_count() {
            let place = tool.spot_outside(&tool.lows, self.part);
            return Err(DetailErrorKind::OffFace.at(place));
        }
        Ok(())
    }

    /// Whether the part ends with a triangle: it looks the way that the grooves go, and nothing of
    /// the part comes after it up to the end of the band
    fn ends_part(&self, seen: Facing) -> Result<bool, Limit> {
        let middle = triangle_middle(seen.corners);
        let at = self.shape.seen(middle);
        let here = self.shape.spot(self.shape.nearest(at).s);
        // the curve goes on straight past its ends
        let s = here.s + (at - here.at).dot(here.way);
        let arm = middle - self.shape.through;
        let radial = (arm - self.shape.up * arm.dot(self.shape.up)).unit();
        let in_space = |p: V2| radial * p.x + self.shape.up * p.y;
        let (way, out) = (in_space(here.way), in_space(on_right(here.way)));
        let looks_out = seen.normal.dot(out) > 0.0;
        let least = if looks_out {
            LEAST_RISE
        } else {
            LEAST_RISE_INWARD
        };
        for (past, left) in [(way, self.band.high - s), (way * -1.0, s - self.band.low)] {
            let rise = seen.normal.dot(past);
            if rise < least {
                continue;
            }
            if !looks_out && rise < LEAST_RISE_ACROSS && self.rim.is_hollow(seen.corners) {
                return Ok(false);
            }
            return self.is_free(middle, past, left);
        }
        Ok(false)
    }

    /// Whether the way from a place on the part into a direction meets nothing of it
    fn is_free(&self, from: V3, way: V3, length: f64) -> Result<bool, Limit> {
        if length <= PAST {
            return Ok(true);
        }
        let (from, to) = (from + way * PAST, from + way * length);
        let mut found = Vec::new();
        self.tree
            .collect(Bounds::of(&[from, to]), &mut Vec::new(), &mut found);
        step(found.len())?;
        let is_met = found
            .iter()
            .any(|&t| passes(from, to, self.part.triangle(Triangle::new(t as usize))));
        Ok(!is_met)
    }
}
