//! Where a drawing lands that falls onto a part
//!
//! Everything that falls asks here, and only here. An area starts on its plane and lands on the
//! first surface below it. All of it has to land on one piece of that surface, so each place of the
//! area has exactly one place of the surface, and nothing in between. What the part has farther down
//! is hidden, and no detail may touch it

use std::collections::HashMap;

use super::error::{DetailError, DetailErrorKind, Room};
use super::project::{Patch, left_of};
use super::tool::{LEAST_AREA, Largest};
use crate::affine::Affine;
use crate::bounds::Bounds;
use crate::budget::{Limit, step};
use crate::error::ShapeErrorKind::Nothing;
use crate::ids::{Id, PointId, Table, Triangle};
use crate::mesh::height_and_normal;
use crate::plane::Plane;
use crate::profile::Profile;
use crate::region::{Region, encloses, polygon_area, segment_gap};
use crate::skin::Span;
use crate::skin::turned::triangle_middle;
use crate::solid::Solid;
use crate::surface::Surface;
use crate::sweep::extrude;
use crate::tolerance::{SPECK, Tolerance};
use crate::tree::BoxTree;
use crate::vector::{V2, V3, v3};

/// How much of an area may be lost to rounding
const ROUNDING: f64 = 1e-6;

/// How near to the plane a surface counts as lying on it, and how far beside an edge the surface is
/// looked for, in mm. Rounding moves both by less
const BESIDE: f64 = 10.0 * SPECK;

/// Rows of places in each triangle of a drawing where a gap below it is looked for
const GAP_ROWS: u32 = 8;

/// From how many mm on two heights beside each other are a step in the surface, and not rounding
const LEAST_STEP: f64 = 0.01;

/// Where one area of a drawing lands
pub(super) struct Landing {
    /// The surface that it lands on
    pub(super) patch: Patch,
    /// What else of the part faces it farther down
    pub(super) hidden: Vec<[V3; 3]>,
}

/// Where all areas of a drawing land
pub(super) struct Landed {
    pub(super) areas: Vec<Landing>,
    /// The smallest cosine of the slope of the surface
    pub(super) cosine: f64,
}

/// An area of a drawing on its way down
struct Fall<'a> {
    plane: Plane,
    /// Out of the plane, against the way that the area falls
    up: V3,
    /// The area with straight sides
    flat: &'a Region,
    /// What the part has over and under the area
    column: Solid,
    /// The faces of the part come first in the column, and its sides after them
    part_faces: usize,
}

/// A patch as the drawing sees it
struct Shadow {
    corners: Vec<[V2; 3]>,
    tree: BoxTree,
}

impl Shadow {
    fn new(patch: &Patch, plane: Plane) -> Self {
        let corners: Vec<[V2; 3]> = patch
            .triangles
            .iter()
            .map(|t| t.map(|p| plane.to_local(patch.points[p])))
            .collect();
        let boxes = corners
            .iter()
            .map(|t| Bounds::of(&t.map(|p| p.at_height(0.0))))
            .collect();
        Self {
            corners,
            tree: BoxTree::new(boxes),
        }
    }

    /// The triangles over a place of the drawing. One of two beside each other takes the places on
    /// their common side
    fn over(&self, q: V2) -> Result<Vec<usize>, Limit> {
        let mut found = Vec::new();
        self.tree
            .collect(Bounds::point(q.at_height(0.0)), &mut Vec::new(), &mut found);
        step(found.len())?;
        Ok(found
            .into_iter()
            .map(|t| t as usize)
            .filter(|&t| encloses(&self.corners[t], q))
            .collect())
    }
}

impl Patch {
    fn corners(&self, t: [PointId; 3]) -> [V3; 3] {
        t.map(|p| self.points[p])
    }

    /// A point of the drawing that has none of the patch below it, at the height of the patch.
    /// `None` if the gap is too small to find
    fn gap_in(&self, flat: &Region, plane: Plane) -> Result<Option<V3>, Limit> {
        let below: Table<PointId, V2> = Table::from(
            self.points
                .iter()
                .map(|&q| plane.to_local(q))
                .collect::<Vec<_>>(),
        );
        let all: Vec<V2> = flat.loops().concat();
        let share = |i: u32| f64::from(i) / f64::from(GAP_ROWS);
        let is_covered = |q: V2| {
            self.triangles.iter().any(|t| {
                let [a, b, c] = t.map(|p| below[p]);
                let least = left_of(a, b, q).min(left_of(b, c, q)).min(left_of(c, a, q));
                least >= -SPECK
            })
        };
        // the corners of each triangle and places in rows between them
        let triangles = flat.triangles()?;
        let places = triangles.into_iter().flat_map(|t| {
            let [a, b, c] = t.map(|p| all[p.row()]);
            (0..=GAP_ROWS).flat_map(move |i| {
                (0..=GAP_ROWS - i).map(move |j| a + (b - a) * share(i) + (c - a) * share(j))
            })
        });
        for q in places {
            step(self.triangles.len())?;
            if !is_covered(q) {
                let n = plane.normal().vector();
                let first = self.points.as_slice()[0];
                let up = n * (first - plane.origin()).dot(n);
                return Ok(Some(plane.to_world(q) + up));
            }
        }
        Ok(None)
    }

    /// The smallest cosine of the angle between the patch and the plane, and where that is. Slivers
    /// have no direction
    fn steepest(&self, n: V3) -> (f64, V3) {
        let mut found = (1.0, self.points.as_slice()[0]);
        for &t in &self.triangles {
            let [a, b, c] = self.corners(t);
            let (height, normal) = height_and_normal(a, b, c);
            if height > 5.0 * SPECK && normal.dot(n) < found.0 {
                found = (normal.dot(n), a);
            }
        }
        found
    }

    /// How high a place right over one of the triangles lies over it
    fn height_over(&self, t: usize, p: V3, up: V3) -> f64 {
        let [a, b, c] = self.corners(self.triangles[t]);
        let normal = (b - a).cross(c - a);
        (p - a).dot(normal) / up.dot(normal)
    }
}

impl<'a> Fall<'a> {
    /// `ends` has the ends of a column through the whole part
    fn new(
        part: &Solid,
        area: &Profile,
        flat: &'a Region,
        plane: Plane,
        ends: Span,
        tolerance: Tolerance,
    ) -> Result<Self, DetailError> {
        let up = Affine::shift(v3(0.0, 0.0, ends.low)).then(Affine::onto(plane));
        let around = extrude(area, ends.length(), tolerance)?.moved(up)?;
        let column = part.intersect(&around).map_err(|e| {
            if e.kind == Nothing {
                DetailErrorKind::OffFace.at(plane.to_world(area.loops()[0].bounds().center()))
            } else {
                e.into()
            }
        })?;
        Ok(Self {
            plane,
            up: plane.normal().vector(),
            flat,
            column,
            part_faces: part.face_count(),
        })
    }

    /// How far a point lies over the plane
    fn height(&self, p: V3) -> f64 {
        (p - self.plane.origin()).dot(self.up)
    }

    /// The lowest and the highest corner of a triangle over the plane
    fn heights(&self, t: Triangle) -> Span {
        Span::of(self.column.triangle(t).iter().map(|&p| self.height(p)))
    }

    fn is_of_part(&self, t: Triangle) -> bool {
        self.column.faces().of[t].index() < self.part_faces
    }

    fn faces_up(&self, t: Triangle) -> bool {
        let normal = self.column.normal(t);
        self.is_of_part(t) && normal.dot(self.up) > 1e-9 * normal.len()
    }

    /// Refuses a plane that lies in the material somewhere under the area, as nothing falls from
    /// there
    fn check_start(&self) -> Result<(), DetailError> {
        let is_over = self
            .column
            .points()
            .iter()
            .all(|&p| self.height(p) <= BESIDE);
        if is_over {
            return Ok(());
        }
        // a face in the plane may be one that the area lies on, or a ceiling right over it. Neither
        // is material on both sides of the plane
        let over = self.plane.at(self.plane.origin() + self.up * BESIDE)?;
        let Some(cut) = self.column.section(over)? else {
            return Ok(());
        };
        for region in cut.drawing().regions(Tolerance::STANDARD)? {
            let all = region.loops().concat();
            let mut largest = Largest::default();
            for t in region.triangles()? {
                let corners = t.map(|p| over.to_world(all[p.row()]));
                let [a, b, c] = corners;
                largest.look((b - a).cross(c - a).len(), corners);
            }
            let Some(place) = largest.middle else {
                continue;
            };
            let under = place - self.up * (2.0 * BESIDE);
            if self.column.winding_at(under) > 0.5 {
                return Err(DetailErrorKind::StartsInside.at(under));
            }
        }
        Ok(())
    }

    /// The highest piece of the part below the plane that faces the area, as triangles that hang
    /// together, and which triangles of the column these are. `None` if nothing does
    fn first_patch(&self) -> Option<(Patch, Table<Triangle, bool>)> {
        let below = &self.column;
        let of = &below.faces().of;
        let mut is_open: Table<Triangle, bool> = Table::with_capacity(below.triangle_count());
        let (mut first, mut highest) = (None, f64::NEG_INFINITY);
        for t in below.triangles() {
            let can_land = self.faces_up(t) && self.heights(t).high <= BESIDE;
            is_open.push(can_land);
            if !can_land {
                continue;
            }
            for p in below.triangle(t) {
                if p.dot(self.up) > highest {
                    highest = p.dot(self.up);
                    first = Some(t);
                }
            }
        }
        let seed = first?;
        let mut patch = Patch {
            points: Table::new(),
            ways: Table::new(),
            triangles: Vec::new(),
            surface: below.faces().surfaces[of[seed]],
        };
        let mut is_landed = Table::filled(below.triangle_count(), false);
        let mut fresh: HashMap<PointId, PointId> = HashMap::new();
        let mut open = vec![seed];
        is_open[seed] = false;
        while let Some(t) = open.pop() {
            is_landed[t] = true;
            if of[t] != of[seed] {
                patch.surface = Surface::Free;
            }
            patch.triangles.push(t.sides().map(|h| {
                let old = below.corners()[h];
                *fresh.entry(old).or_insert_with(|| {
                    patch.ways.push(self.up);
                    patch.points.push(below.points()[old])
                })
            }));
            for h in t.sides() {
                let next = below.pair()[h].triangle();
                if is_open[next] {
                    is_open[next] = false;
                    open.push(next);
                }
            }
        }
        Some((patch, is_landed))
    }

    /// Whether a place lies in the area, farther from its edge than rounding moves that
    fn is_in_area(&self, q: V2) -> bool {
        let loops = self.flat.loops();
        let ends = |l: &'a [V2]| l.iter().zip(l.iter().cycle().skip(1));
        loops.iter().filter(|l| encloses(l, q)).count() % 2 == 1
            && loops
                .iter()
                .all(|l| ends(l).all(|(&a, &b)| segment_gap(q, a, b) > 2.0 * SPECK))
    }

    /// A place where the surface ends within the area, passes over or under itself, or goes on at
    /// another height, as where one turn of a stair ends beside its start
    ///
    /// How often a surface covers the places of an area changes only where the surface ends. So
    /// where it ends at the edge of the area alone, it covers all places equally often. Its area
    /// tells nothing about that, since what winds over itself can make up for a hole
    fn flaw(
        &self,
        patch: &Patch,
        shadow: &Shadow,
        is_landed: &Table<Triangle, bool>,
    ) -> Result<Option<V3>, Limit> {
        let below = &self.column;
        for t in below.triangles().filter(|&t| is_landed[t]) {
            for h in t.sides() {
                let next = below.pair()[h].triangle();
                // the sides of the column stand on the edge of the area
                if is_landed[next] || !self.is_of_part(next) {
                    continue;
                }
                let (from, to) = (below.corner(h), below.corner(h.after()));
                let [a, b] = [from, to].map(|p| self.plane.to_local(p));
                let way = b - a;
                if way.len() <= SPECK {
                    continue;
                }
                let middle = (a + b) * 0.5;
                let left = way.left() * (BESIDE / way.len());
                let place = (from + to) * 0.5;
                let mut levels = Span::EMPTY;
                for q in [middle - left, middle + left] {
                    if !self.is_in_area(q) {
                        continue;
                    }
                    let &[k] = shadow.over(q)?.as_slice() else {
                        return Ok(Some(place));
                    };
                    levels = levels.with(patch.height_over(k, place, self.up));
                }
                if levels.length() > LEAST_STEP {
                    return Ok(Some(place));
                }
            }
        }
        Ok(None)
    }

    /// What of the part faces the area below the patch. Fails when some of it lies between the patch
    /// and the plane, such as a shelf
    fn hidden_by(
        &self,
        patch: &Patch,
        shadow: &Shadow,
        is_landed: &Table<Triangle, bool>,
    ) -> Result<Vec<[V3; 3]>, DetailError> {
        let below = &self.column;
        let mut hidden = Vec::new();
        let (mut before, mut largest) = (0.0, Largest::default());
        for t in below.triangles() {
            // whatever begins over the plane is not on the way down
            if is_landed[t] || !self.faces_up(t) || self.heights(t).low >= -BESIDE {
                continue;
            }
            let corners = below.triangle(t);
            let middle = triangle_middle(corners);
            let over = shadow.over(self.plane.to_local(middle))?;
            let is_before = over
                .iter()
                .any(|&k| patch.height_over(k, middle, self.up) > SPECK);
            if is_before {
                let size = below.normal(t).dot(self.up) / 2.0;
                before += size;
                largest.look(size, corners);
            } else {
                hidden.push(corners);
            }
        }
        match largest.middle {
            Some(place) if before > LEAST_AREA => Err(DetailErrorKind::OffFace.at(place)),
            _ => Ok(hidden),
        }
    }
}

impl Solid {
    /// Where one area of a drawing lands that falls from the plane
    fn landing(
        &self,
        area: &Profile,
        plane: Plane,
        ends: Span,
        tolerance: Tolerance,
    ) -> Result<Landing, DetailError> {
        let flat = area.region(tolerance)?;
        let fall = Fall::new(self, area, &flat, plane, ends, tolerance)?;
        fall.check_start()?;
        let middle = plane.to_world(area.loops()[0].bounds().center());
        let (patch, is_landed) = fall
            .first_patch()
            .ok_or_else(|| DetailErrorKind::OffFace.at(middle))?;
        // one connected piece has to lie below the whole drawing, or it falls over an edge or into
        // a hole
        let wanted = flat
            .loops()
            .iter()
            .fold(0.0, |sum, l| sum + polygon_area(l));
        if patch.shadow(fall.up) < wanted * (1.0 - ROUNDING) - LEAST_AREA {
            let place = patch.gap_in(&flat, plane)?.unwrap_or(middle);
            return Err(DetailErrorKind::OffFace.at(place));
        }
        let shadow = Shadow::new(&patch, plane);
        if let Some(place) = fall.flaw(&patch, &shadow, &is_landed)? {
            return Err(DetailErrorKind::OffFace.at(place));
        }
        let hidden = fall.hidden_by(&patch, &shadow, &is_landed)?;
        Ok(Landing { patch, hidden })
    }

    /// Where each area of a drawing lands that falls from the plane, against its normal
    pub(super) fn landed(
        &self,
        drawing: &[Profile],
        plane: Plane,
        most_stretch: f64,
        tolerance: Tolerance,
    ) -> Result<Landed, DetailError> {
        let n = plane.normal().vector();
        let heights = Span::of(self.points().iter().map(|&p| (p - plane.origin()).dot(n)));
        let ends = Span {
            low: heights.low - 1.0,
            high: heights.high + 1.0,
        };
        let mut cosine = 1.0_f64;
        let mut areas = Vec::with_capacity(drawing.len());
        for area in drawing {
            let landing = self.landing(area, plane, ends, tolerance)?;
            let (slope, place) = landing.patch.steepest(n);
            cosine = cosine.min(slope);
            let stretch = 1.0 / cosine;
            let is_even = stretch <= most_stretch;
            if !is_even {
                return Err(DetailErrorKind::TooSteep
                    .at(place)
                    .with_room(Room::Stretch {
                        found: stretch,
                        most: most_stretch,
                    }));
            }
            areas.push(landing);
        }
        Ok(Landed { areas, cosine })
    }
}
