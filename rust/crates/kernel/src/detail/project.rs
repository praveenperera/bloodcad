//! Drawings that fall onto any surface along a direction, such as onto a ball or a free shape

use std::collections::{HashMap, HashSet};

use super::check_depth;
use super::error::{DetailError, DetailErrorKind};
use super::landing::{Landed, Landing};
use super::tool::{Floor, LEAST_AREA, Largest, REACH_OUT, Tool};
use crate::affine::Affine;
use crate::error::ShapeError;
use crate::ids::{Id, PointId, Table};
use crate::plane::Plane;
use crate::profile::Profile;
use crate::skin::Span;
use crate::skin::turned::triangle_middle;
use crate::solid::Solid;
use crate::surface::Surface;
use crate::sweep::Soup;
use crate::tolerance::{SPECK, Tolerance};
use crate::vector::{V2, V3, v2};

/// How much of a volume may be lost to rounding
const ROUNDING: f64 = 1e-6;

/// How high a strip of a wall a corner carries along when rounding moves it, in mm. A cavity that
/// hides in what this allows has less volume than a cube of 0.1 mm
const CARRIED: f64 = 0.1;

/// A solid with a drawing projected onto it, and how much the slope of the surface changed the
/// drawing
#[derive(Clone, Debug)]
pub struct Projected {
    /// The part with the drawing
    pub solid: Solid,
    /// How much longer a line gets where the surface leans the most. 1 on a surface that faces the
    /// drawing
    pub longest_stretch: f64,
    /// The least height or depth square to the surface, in mm. It is the full one where the surface
    /// faces the drawing
    pub least_depth: f64,
}

/// A piece of the surface below a drawing, as triangles that hang together
pub(super) struct Patch {
    pub(super) points: Table<PointId, V3>,
    /// Where each point goes when the patch rises by 1 mm
    pub(super) ways: Table<PointId, V3>,
    pub(super) triangles: Vec<[PointId; 3]>,
    pub(super) surface: Surface,
}

/// How far a side of a triangle that runs from `a` to `b` leaves a point on its left, times its
/// length
pub(super) fn left_of(a: V2, b: V2, p: V2) -> f64 {
    (b - a).cross(p - a)
}

impl Patch {
    /// The solid that the patch sweeps from one height to the other
    pub(super) fn swept(&self, heights: Span) -> Result<Solid, ShapeError> {
        let count = self.points.len();
        let above = |p: PointId| PointId::new(count + p.row());
        let mut soup = Soup::default();
        for h in heights.ends() {
            for (&p, &way) in self.points.iter().zip(&self.ways) {
                soup.points.push(p + way * h);
            }
        }
        soup.begin(self.surface_at(heights.low).flipped());
        for &[a, b, c] in &self.triangles {
            soup.triangle([c, b, a]);
        }
        soup.begin(self.surface_at(heights.high));
        for t in &self.triangles {
            soup.triangle(t.map(above));
        }
        soup.begin(Surface::Free);
        let outline = self.outline();
        let mut stood: HashSet<PointId> = HashSet::new();
        if let Some(up) = self.straight_way() {
            let fence = Fence {
                points: &self.points,
                up,
                height: heights.length(),
            };
            for line in fence.lines(&outline) {
                let Some(wall) = fence.zigzag(&line) else {
                    continue;
                };
                stood.extend(&line[..line.len() - 1]);
                for t in wall {
                    soup.triangle(t.map(|r| match r {
                        Rung::Low(p) => p,
                        Rung::High(p) => above(p),
                    }));
                }
            }
        }
        for &[a, b] in outline.iter().filter(|[a, _]| !stood.contains(a)) {
            soup.quad([a, b, above(b), above(a)]);
        }
        soup.into_solid()
    }

    /// The sides around the patch, each with the patch on its left
    fn outline(&self) -> Vec<[PointId; 2]> {
        let sides = || {
            self.triangles
                .iter()
                .flat_map(|&[a, b, c]| [[a, b], [b, c], [c, a]])
        };
        let known: HashSet<[PointId; 2]> = sides().collect();
        sides().filter(|&[a, b]| !known.contains(&[b, a])).collect()
    }

    /// The volume by which rounding may move the walls of the solid of so much height over the patch.
    /// It moves corners one at a time, so walls that go deep lose no more than low ones
    fn slack(&self, height: f64) -> f64 {
        let around = self.outline().iter().fold(0.0, |sum, &[a, b]| {
            sum + (self.points[b] - self.points[a]).len()
        });
        SPECK * around * height.min(CARRIED)
    }

    /// The way up where all points go the same one
    fn straight_way(&self) -> Option<V3> {
        let first = self.ways.as_slice()[0];
        let is_even = self.ways.iter().all(|&w| (w - first).len() <= 1e-9);
        is_even.then_some(first)
    }

    /// The shape of the surface at a height over the patch. `Free` unless all points go the same way
    fn surface_at(&self, height: f64) -> Surface {
        match self.straight_way() {
            Some(up) => self.surface.moved(Affine::shift(up * height)),
            None => Surface::Free,
        }
    }

    /// The area of the patch, seen along the normal of the plane
    pub(super) fn shadow(&self, n: V3) -> f64 {
        self.triangles.iter().fold(0.0, |sum, &t| {
            let [a, b, c] = t.map(|p| self.points[p]);
            sum + (b - a).cross(c - a).dot(n) / 2.0
        })
    }
}

/// The sides of a patch that goes straight up, from corner to corner of the drawing
struct Fence<'a> {
    points: &'a Table<PointId, V3>,
    /// The way up
    up: V3,
    /// How far apart the low and the high points are
    height: f64,
}

impl Fence<'_> {
    /// The straight walls with points between their ends. Each has its points in order. None where
    /// the outline touches itself, as there it has no single way on
    fn lines(&self, outline: &[[PointId; 2]]) -> Vec<Vec<PointId>> {
        let next: HashMap<PointId, PointId> = outline.iter().map(|&[a, b]| (a, b)).collect();
        let before: HashMap<PointId, PointId> = outline.iter().map(|&[a, b]| (b, a)).collect();
        if next.len() < outline.len() || before.len() < outline.len() {
            return Vec::new();
        }
        let is_corner = |b: PointId| !self.is_straight([before[&b], b, next[&b]]);
        // in the order of their numbers, as that of a map changes from run to run
        let mut corners: Vec<PointId> = next.keys().copied().filter(|&p| is_corner(p)).collect();
        corners.sort_unstable();
        let line = |&first: &PointId| {
            let mut line = vec![first, next[&first]];
            while let Some(&last) = line.last().filter(|&&p| !is_corner(p)) {
                line.push(next[&last]);
            }
            line
        };
        corners.iter().map(line).filter(|l| l.len() > 2).collect()
    }

    /// Whether the outline goes on straight at `b`, seen from above
    fn is_straight(&self, [a, b, c]: [PointId; 3]) -> bool {
        let flat = |p: PointId, q: PointId| {
            let way = self.points[q] - self.points[p];
            way - self.up * way.dot(self.up)
        };
        let (whole, start) = (flat(a, c), flat(a, b));
        whole.dot(start) > 0.0 && whole.cross(start).len() < SPECK * whole.len()
    }

    /// The low and high points that the triangles of one straight wall lie on, or nothing when
    /// these would leave the wall
    ///
    /// The surface crosses the wall in a line whose corners lie right between a low point and the
    /// high one over it. An edge there would run through the edge of a facet, and which one passes
    /// in front of the other is up to rounding. So each low point goes with the high one before it
    fn zigzag(&self, line: &[PointId]) -> Option<Vec<[Rung; 3]>> {
        let last = line.len() - 1;
        let mut out = Vec::with_capacity(2 * last);
        let (mut low, mut high) = (0, 0);
        while low < last || high < last {
            let goes_low = low < last && low < high + 2;
            let from = [Rung::Low(line[low]), Rung::High(line[high])];
            let next = if goes_low {
                low += 1;
                Rung::Low(line[low])
            } else {
                high += 1;
                Rung::High(line[high])
            };
            out.push([from[0], next, from[1]]);
        }
        let first = self.points[line[0]];
        let along = self.points[line[last]] - first;
        let along = (along - self.up * along.dot(self.up)).unit();
        let at = |r: Rung| {
            let (p, over) = match r {
                Rung::Low(p) => (p, 0.0),
                Rung::High(p) => (p, self.height),
            };
            let way = self.points[p] - first;
            v2(way.dot(along), way.dot(self.up) + over)
        };
        let stands = |t: &[Rung; 3]| {
            let [a, b, c] = t.map(at);
            let longest = (b - a).len().max((c - b).len()).max((a - c).len());
            left_of(a, b, c) > 10.0 * SPECK * longest
        };
        out.iter().all(stands).then_some(out)
    }
}

/// A corner of a wall, on the low side of a patch or on the high one
#[derive(Clone, Copy, Debug)]
enum Rung {
    Low(PointId),
    High(PointId),
}

/// The solids between two heights over the surfaces that a drawing lands on
fn sweep_landed(areas: &[Landing], heights: Span) -> Result<Tool, DetailError> {
    let parts = areas
        .iter()
        .map(|a| a.patch.swept(heights))
        .collect::<Result<Vec<_>, _>>()?;
    Tool::of(&parts)
}

impl Solid {
    /// Raises a drawing from any surface, such as a ball or a free shape
    ///
    /// The drawing lies on `plane` and falls onto the part against the normal of the plane. The
    /// first surface below the plane rises along the normal by `height` and keeps its shape, so the
    /// letters follow the surface. Where the surface leans, the drawing gets longer and the height
    /// square to the surface smaller, and the result tells how much. More than `most_stretch` is
    /// refused, see [`MOST_STRETCH`](crate::MOST_STRETCH)
    ///
    /// What lies over the plane does not count, so a plane between a roof and a floor puts the
    /// drawing on the floor. A plane inside of the material is refused with `StartsInside`. All of
    /// an area has to land on one piece of surface that hangs together and does not pass over itself
    /// there. Over an edge, a step or a hole, and where a part of it would land on a shelf above the rest, it
    /// is refused with `OffFace`
    ///
    /// Faces are numbered as in [`raised`](Self::raised), but all walls of an area are
    /// `FaceNumber::wall(0)`
    pub fn raised_along(
        &self,
        drawing: &[Profile],
        plane: Plane,
        height: f64,
        most_stretch: f64,
        tolerance: Tolerance,
    ) -> Result<Projected, DetailError> {
        check_depth(height)?;
        let landed = self.landed(drawing, plane, most_stretch, tolerance)?;
        let heights = Span {
            low: -REACH_OUT,
            high: height,
        };
        let tool = sweep_landed(&landed.areas, heights)?;
        let solid = tool.raise(self)?;
        tool.check_below(self, &landed.areas, plane, REACH_OUT)?;
        Ok(landed.projected(solid, height))
    }

    /// Engraves a drawing into any surface, such as a ball or a free shape. See
    /// [`raised_along`](Self::raised_along)
    pub fn engraved_along(
        &self,
        drawing: &[Profile],
        plane: Plane,
        depth: f64,
        most_stretch: f64,
        tolerance: Tolerance,
    ) -> Result<Projected, DetailError> {
        check_depth(depth)?;
        let landed = self.landed(drawing, plane, most_stretch, tolerance)?;
        let heights = Span {
            low: -depth,
            high: REACH_OUT,
        };
        let tool = sweep_landed(&landed.areas, heights)?;
        let solid = tool.engrave(self, Floor::Whole)?;
        tool.check_below(self, &landed.areas, plane, depth)?;
        Ok(landed.projected(solid, depth))
    }
}

impl Landed {
    fn projected(&self, solid: Solid, depth: f64) -> Projected {
        Projected {
            solid,
            longest_stretch: 1.0 / self.cosine,
            least_depth: depth * self.cosine,
        }
    }
}

impl Tool {
    /// Refuses a tool that shares more or less with the part than what lies up to `depth` below the
    /// patches, such as less where a cavity is in its way or more where a raised bar runs through a
    /// roof
    fn check_below(
        &self,
        part: &Solid,
        areas: &[Landing],
        plane: Plane,
        depth: f64,
    ) -> Result<(), DetailError> {
        let n = plane.normal().vector();
        let shadows = areas.iter().map(|a| a.patch.shadow(n) * depth);
        let whole = shadows.fold(0.0, |sum, own| sum + own);
        let slack: f64 = areas.iter().map(|a| a.patch.slack(depth)).sum();
        let shared = self.shared(part)?;
        let diff = shared.volume() - whole;
        if diff.abs() > LEAST_AREA + ROUNDING * whole + slack {
            let place = self.spot_wrong(&shared, part, n, diff > 0.0);
            return Err(DetailErrorKind::OffFace.at(place));
        }
        Ok(())
    }

    /// Where the tool meets unwanted material or misses the part in `check_below`
    fn spot_wrong(&self, shared: &Solid, part: &Solid, n: V3, has_extra: bool) -> V3 {
        if !has_extra
            && let Some(place) = self
                .solid
                .cut(part)
                .ok()
                .and_then(|rest| rest.spot_on(&self.lows))
        {
            return place;
        }
        // an underside of a roof or the ceiling of a cavity faces against the landing normal, while
        // every landing surface faces along it
        let mut underside = Largest::default();
        let mut highest = (f64::NEG_INFINITY, None);
        for t in shared.triangles() {
            if shared.faces().of[t].index() >= part.face_count() {
                continue;
            }
            let normal = shared.normal(t);
            let corners = shared.triangle(t);
            if normal.dot(n) < -SPECK * normal.len() {
                underside.look(normal.len(), corners);
            }
            let middle = triangle_middle(corners);
            let z = middle.dot(n);
            if z > highest.0 {
                highest = (z, Some(middle));
            }
        }
        if let Some(place) = underside.middle {
            return place;
        }
        if has_extra && let Some(place) = highest.1 {
            return place;
        }
        self.spot_outside(&self.lows, part)
    }
}
