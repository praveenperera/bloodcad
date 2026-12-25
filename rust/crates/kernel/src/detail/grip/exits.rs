//! Where the grooves of an open band leave a part
//!
//! The tool goes on past the end of the part, so it meets what the part ends with there, such as a
//! lid, a bevel or the start of a shoulder. It may not meet a hole, a groove around the part or the
//! inside of a thin wall

use std::cell::Cell;

use super::super::error::{DetailError, DetailErrorKind};
use super::super::texture::Rim;
use super::super::tool::{Facing, LEAST_AREA, Tool};
use crate::bounds::Bounds;
use crate::budget::{Limit, step};
use crate::faces::FaceNumber;
use crate::ids::{Id, Table, Triangle};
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

/// How far below its own rim on the gripped surface an inward-leaning face has to dip to count as a
/// hollow, in mm. A coped or notched end reaches its lowest point on the outer rim
const HOLLOW_DROP: f64 = 5e-3;

/// How far past an end the way on is looked at, in mm
const PAST: f64 = 10.0 * SPECK;

/// Which ends of a band may leave the part
#[derive(Clone, Copy)]
pub(super) struct OpenEnds {
    pub(super) low: bool,
    pub(super) high: bool,
}

/// What a triangle in the way of an open grip belongs to
#[derive(Clone, Copy, PartialEq, Eq)]
enum Verdict {
    /// A valid end of the part on an open side of the band
    Exit,
    /// An outward-facing step or neck past the end that is lower than the grooves are deep
    Step,
    /// A hole, a hollow, a wall breakthrough, or a closed end that ran off the part
    OffFace,
}

/// The ends of the part that a band runs over
pub(super) struct Exits<'a> {
    part: &'a Solid,
    shape: &'a Turned,
    /// From one end of the band to the other along the curve
    band: Span,
    open: OpenEnds,
    rim: Rim,
    /// For each face of the part, the span along `shape.up` of all its points and of its rim points
    face_span: Table<FaceNumber, [Span; 2]>,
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
        open: OpenEnds,
        is_surface: impl Fn([V3; 3]) -> bool,
    ) -> Self {
        let rim = Rim::new(part, is_surface);
        let mut face_span = Table::filled(part.face_count(), [Span::EMPTY; 2]);
        for t in part.triangles() {
            let face = part.faces().of[t];
            let spans = &mut face_span[face];
            for h in t.sides() {
                let id = part.corners()[h];
                let z = part.points()[id].dot(shape.up);
                spans[0] = spans[0].join(Span::at(z));
                if rim.is_on_rim(id) {
                    spans[1] = spans[1].join(Span::at(z));
                }
            }
        }
        Self {
            part,
            shape,
            band,
            open,
            rim,
            face_span,
            tree: part.tree(SPECK),
        }
    }

    /// Refuses grooves that meet more of the part than its surface and its open ends
    pub(super) fn check(
        &self,
        tool: &Tool,
        made: &Solid,
        is_surface: impl Fn([V3; 3]) -> bool,
    ) -> Result<(), DetailError> {
        let spent = Cell::new(None);
        let off_face_area = Cell::new(0.0_f64);
        let step_area = Cell::new(0.0_f64);
        let way = tool.check_way(self.part, is_surface, |seen| {
            let verdict = self.classify(seen).unwrap_or_else(|limit| {
                spent.set(Some(limit));
                Verdict::Exit
            });
            let [a, b, c] = seen.corners;
            let area = (b - a).cross(c - a).len() / 2.0;
            match verdict {
                Verdict::Exit => true,
                Verdict::Step => {
                    step_area.set(step_area.get() + area);
                    false
                }
                Verdict::OffFace => {
                    off_face_area.set(off_face_area.get() + area);
                    false
                }
            }
        });
        if let Some(limit) = spent.get() {
            return Err(limit.into());
        }
        if let Err(e) = way {
            // a narrower neck past an open shoulder blocks the grooves rather than piercing a wall
            if off_face_area.get() <= LEAST_AREA && step_area.get() > LEAST_AREA {
                return Err(DetailError {
                    kind: DetailErrorKind::Blocked,
                    ..e
                });
            }
            return Err(e);
        }
        // whatever else happens to a thin wall, no groove makes a hole or cuts anything loose
        if made.euler() != self.part.euler() || made.shell_count() != self.part.shell_count() {
            let place = tool.spot_outside(&tool.lows, self.part);
            return Err(DetailErrorKind::OffFace.at(place));
        }
        Ok(())
    }

    /// Whether the part ends with a triangle on an open side of the band, or what else it hits
    fn classify(&self, seen: Facing) -> Result<Verdict, Limit> {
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
        let ends = [
            (self.open.high, way, self.band.high - s),
            (self.open.low, way * -1.0, s - self.band.low),
        ];
        for (is_open, past, left) in ends {
            let rise = seen.normal.dot(past);
            if rise < least {
                continue;
            }
            if !is_open {
                return Ok(Verdict::OffFace);
            }
            if !looks_out && rise < LEAST_RISE_ACROSS && self.is_hollow_end(seen, past) {
                return Ok(Verdict::OffFace);
            }
            return Ok(if self.is_free(middle, past, left)? {
                Verdict::Exit
            } else {
                Verdict::OffFace
            });
        }
        Ok(if looks_out {
            Verdict::Step
        } else {
            Verdict::OffFace
        })
    }

    /// Whether an inward-leaning face is the inside of a hollow rather than an open end cut, such
    /// as a coped tube or a V-notch
    fn is_hollow_end(&self, seen: Facing, past: V3) -> bool {
        if !self.rim.is_hollow(seen.corners) {
            return false;
        }
        if !self.rim.is_beside(seen.face) {
            return true;
        }
        self.dips_below_rim(seen.face, past)
    }

    /// Whether a face bordering the gripped surface goes strictly below its own rim on that
    /// surface along the exit direction
    fn dips_below_rim(&self, face: FaceNumber, past: V3) -> bool {
        let along = past.dot(self.shape.up);
        if along > LEAST_RISE_INWARD {
            let [all, rim] = self.face_span[face];
            return all.low < rim.low - HOLLOW_DROP;
        }
        if along < -LEAST_RISE_INWARD {
            let [all, rim] = self.face_span[face];
            return all.high > rim.high + HOLLOW_DROP;
        }
        let (mut low_all, mut low_rim) = (f64::INFINITY, f64::INFINITY);
        for t in self.part.triangles() {
            if self.part.faces().of[t] != face {
                continue;
            }
            for h in t.sides() {
                let id = self.part.corners()[h];
                let level = self.part.points()[id].dot(past);
                low_all = low_all.min(level);
                if self.rim.is_on_rim(id) {
                    low_rim = low_rim.min(level);
                }
            }
        }
        low_all < low_rim - HOLLOW_DROP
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
