//! Drawings that fall onto any surface along a direction, such as onto a ball or a free shape

use std::collections::{HashMap, HashSet};

use super::check_depth;
use super::error::{DetailError, DetailErrorKind, Room};
use super::tool::{Floor, LEAST_AREA, REACH_OUT, Tool};
use crate::affine::Affine;
use crate::budget::{Limit, step};
use crate::error::{ShapeError, ShapeErrorKind::Nothing};
use crate::ids::{Id, PointId, Table, Triangle};
use crate::mesh::height_and_normal;
use crate::plane::Plane;
use crate::profile::Profile;
use crate::region::{Region, polygon_area};
use crate::skin::Span;
use crate::solid::Solid;
use crate::surface::Surface;
use crate::sweep::{Soup, extrude};
use crate::tolerance::{SPECK, Tolerance};
use crate::vector::{V2, V3, v3};

/// How much of an area or a volume may be lost to rounding
const ROUNDING: f64 = 1e-6;

/// Rows of places in each triangle of a drawing where a gap below it is looked for
const GAP_ROWS: u32 = 8;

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

/// The surface below each area of a drawing, with the smallest cosine of its slope
pub(super) struct Below {
    pub(super) patches: Vec<Patch>,
    cosine: f64,
}

/// How far a side of a triangle that runs from `a` to `b` leaves a point on its left, times its
/// length
fn left_of(a: V2, b: V2, p: V2) -> f64 {
    (b - a).cross(p - a)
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
        let sides = || {
            self.triangles
                .iter()
                .flat_map(|&[a, b, c]| [[a, b], [b, c], [c, a]])
        };
        let known: HashSet<[PointId; 2]> = sides().collect();
        soup.begin(Surface::Free);
        for [a, b] in sides().filter(|&[a, b]| !known.contains(&[b, a])) {
            soup.quad([a, b, above(b), above(a)]);
        }
        soup.into_solid()
    }

    /// The shape of the surface at a height over the patch. `Free` unless all points go the same way
    fn surface_at(&self, height: f64) -> Surface {
        let first = self.ways.as_slice()[0];
        if self.ways.iter().any(|&w| (w - first).len() > 1e-9) {
            return Surface::Free;
        }
        self.surface.moved(Affine::shift(first * height))
    }

    /// The area of the patch, seen along the normal of the plane
    fn shadow(&self, n: V3) -> f64 {
        self.triangles.iter().fold(0.0, |sum, &t| {
            let [a, b, c] = self.corners(t);
            sum + (b - a).cross(c - a).dot(n) / 2.0
        })
    }
}

/// The solids between two heights over the patches
fn sweep_patches(patches: &[Patch], heights: Span) -> Result<Tool, DetailError> {
    let parts = patches
        .iter()
        .map(|p| p.swept(heights))
        .collect::<Result<Vec<_>, _>>()?;
    Tool::of(&parts)
}

impl Solid {
    /// The surface below one area of a drawing, seen from the plane
    ///
    /// `column` has the ends of a column through the whole part
    fn patch_below(
        &self,
        area: &Profile,
        plane: Plane,
        column: Span,
        tolerance: Tolerance,
    ) -> Result<Patch, DetailError> {
        let n = plane.normal().vector();
        let up = Affine::shift(v3(0.0, 0.0, column.low)).then(Affine::onto(plane));
        let column = extrude(area, column.length(), tolerance)?.moved(up)?;
        let middle = plane.to_world(area.loops()[0].bounds().center());
        let off_face = || DetailErrorKind::OffFace.at(middle);
        let below = self.intersect(&column).map_err(|e| {
            if e.kind == Nothing {
                off_face()
            } else {
                e.into()
            }
        })?;
        let of = &below.faces().of;
        // triangles of the part that face the drawing, and one that lies nearest to it
        let mut faces_it: Table<Triangle, bool> = Table::with_capacity(below.triangle_count());
        let (mut first, mut highest) = (None, f64::NEG_INFINITY);
        for t in below.triangles() {
            let normal = below.normal(t);
            let of_part = of[t].index() < self.face_count();
            let faces = of_part && normal.dot(n) > 1e-9 * normal.len();
            faces_it.push(faces);
            if !faces {
                continue;
            }
            for p in below.triangle(t) {
                if p.dot(n) > highest {
                    highest = p.dot(n);
                    first = Some(t);
                }
            }
        }
        let seed = first.ok_or_else(off_face)?;
        let mut patch = Patch {
            points: Table::new(),
            ways: Table::new(),
            triangles: Vec::new(),
            surface: below.faces().surfaces[of[seed]],
        };
        let mut fresh: HashMap<PointId, PointId> = HashMap::new();
        let mut covered = 0.0;
        let mut open = vec![seed];
        faces_it[seed] = false;
        while let Some(t) = open.pop() {
            covered += below.normal(t).dot(n) / 2.0;
            if of[t] != of[seed] {
                patch.surface = Surface::Free;
            }
            patch.triangles.push(t.sides().map(|h| {
                let old = below.corners()[h];
                *fresh.entry(old).or_insert_with(|| {
                    patch.ways.push(n);
                    patch.points.push(below.points()[old])
                })
            }));
            for h in t.sides() {
                let next = below.pair()[h].triangle();
                if faces_it[next] {
                    faces_it[next] = false;
                    open.push(next);
                }
            }
        }
        // one connected piece has to lie below the whole drawing, or it falls over an edge or into
        // a hole
        let flat = area.region(tolerance)?;
        let wanted = flat
            .loops()
            .iter()
            .fold(0.0, |sum, l| sum + polygon_area(l));
        if covered < wanted * (1.0 - ROUNDING) - LEAST_AREA {
            let place = patch.gap_in(&flat, plane)?.unwrap_or(middle);
            return Err(DetailErrorKind::OffFace.at(place));
        }
        Ok(patch)
    }

    /// The surface below each area of a drawing
    pub(super) fn patches_below(
        &self,
        drawing: &[Profile],
        plane: Plane,
        most_stretch: f64,
        tolerance: Tolerance,
    ) -> Result<Below, DetailError> {
        let n = plane.normal().vector();
        let heights = Span::of(self.points().iter().map(|&p| (p - plane.origin()).dot(n)));
        let column = Span {
            low: heights.low - 1.0,
            high: heights.high + 1.0,
        };
        let mut cosine = 1.0_f64;
        let mut patches = Vec::with_capacity(drawing.len());
        for area in drawing {
            let patch = self.patch_below(area, plane, column, tolerance)?;
            let (slope, place) = patch.steepest(n);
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
            patches.push(patch);
        }
        Ok(Below { patches, cosine })
    }

    /// Raises a drawing from any surface, such as a ball or a free shape
    ///
    /// The drawing lies on `plane` and falls onto the part against the normal of the plane. The
    /// first surface that it meets rises along the normal by `height` and keeps its shape, so the
    /// letters follow the surface. Where the surface leans, the drawing gets longer and the height
    /// square to the surface smaller, and the result tells how much. More than `most_stretch` is
    /// refused, see [`MOST_STRETCH`](crate::MOST_STRETCH)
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
        let below = self.patches_below(drawing, plane, most_stretch, tolerance)?;
        let heights = Span {
            low: -REACH_OUT,
            high: height,
        };
        let tool = sweep_patches(&below.patches, heights)?;
        let solid = tool.raise(self)?;
        tool.check_below(self, &below.patches, plane, REACH_OUT)?;
        Ok(below.projected(solid, height))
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
        let below = self.patches_below(drawing, plane, most_stretch, tolerance)?;
        let heights = Span {
            low: -depth,
            high: REACH_OUT,
        };
        let tool = sweep_patches(&below.patches, heights)?;
        let solid = tool.engrave(self, Floor::Whole)?;
        tool.check_below(self, &below.patches, plane, depth)?;
        Ok(below.projected(solid, depth))
    }
}

impl Below {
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
    /// patches, such as less where a cavity is in its way
    fn check_below(
        &self,
        part: &Solid,
        patches: &[Patch],
        plane: Plane,
        depth: f64,
    ) -> Result<(), DetailError> {
        let n = plane.normal().vector();
        let whole = patches.iter().fold(0.0, |sum, p| sum + p.shadow(n) * depth);
        let off = (self.shared(part)?.volume() - whole).abs();
        if off > LEAST_AREA + ROUNDING * whole {
            return Err(DetailErrorKind::OffFace.at(self.spot_outside(&self.lows, part)));
        }
        Ok(())
    }
}
