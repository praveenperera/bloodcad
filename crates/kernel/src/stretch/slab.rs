//! The slab that goes away or gets in when a part is stretched

use std::collections::HashMap;
use std::sync::Arc;

use super::prism::{Fans, left};
use crate::affine::Affine;
use crate::error::ShapeError;
use crate::faces::names::{NameRow, numbers_in_use};
use crate::faces::{FaceGeometry, FaceNumber, Faces};
use crate::ids::{Id, PointId, Side, Table, Triangle};
use crate::plane::Plane;
use crate::solid::{Draft, Solid};
use crate::surface::Surface;
use crate::tolerance::LEVEL;
use crate::trimmed::SurfaceSpline;
use crate::vector::V3;

/// What a stretch does along a direction, in heights over its plane
///
/// All that lies above height 0 moves by `by`. What lies between [`low`](Self::low) and 0 goes away,
/// which is nothing when the solid gets longer
#[derive(Clone, Copy)]
pub(super) struct Push {
    at: V3,
    way: V3,
    by: f64,
}

/// The height of each point
type Heights = Table<PointId, f64>;

/// The way that a level triangle looks
#[derive(Clone, Copy, PartialEq, Eq)]
enum Looks {
    Up,
    Down,
}

impl Push {
    pub(super) fn new(at: Plane, by: f64) -> Self {
        Self {
            at: at.origin(),
            way: at.normal().vector(),
            by,
        }
    }

    /// The height of the other end of the slab
    pub(super) fn low(self) -> f64 {
        self.by.min(0.0)
    }

    /// The height of each point. One that rounding left a hair beside an end of the slab is right on
    /// it, so heights can be compared with the ends as they are
    pub(super) fn heights(self, s: &Solid) -> Heights {
        s.points().map(|&p| {
            let h = (p - self.at).dot(self.way);
            if h.abs() <= LEVEL {
                0.0
            } else if (h - self.low()).abs() <= LEVEL {
                self.low()
            } else {
                h
            }
        })
    }

    /// The triangles that lie level at a height
    fn level_at(
        self,
        s: &Solid,
        heights: &Heights,
        height: f64,
        looks: Looks,
    ) -> Table<Triangle, bool> {
        s.triangles()
            .map(|t| {
                let is_up = s.normal(t).dot(self.way) > 0.0;
                over(s, heights, t).iter().all(|&h| h == height) && is_up == (looks == Looks::Up)
            })
            .collect()
    }

    /// The solid where nothing meets when both ends of the slab come together, apart from edges
    ///
    /// A flange as thick as the slab would leave a skin, so it goes away before. A slot as wide as
    /// the slab would leave a crack, so it is filled
    pub(super) fn without_overlaps(self, s: &Solid) -> Result<Solid, ShapeError> {
        let heights = self.heights(s);
        let low = self.low();
        let level = |height, looks| {
            let found = self.level_at(s, &heights, height, looks);
            found.iter().any(|&is_level| is_level).then_some(found)
        };
        let (longer, shorter) = (self.way * (1.0 - low), self.way * (low - 1.0));
        let mut out = s.clone();
        // the prisms are longer than the slab on opposite sides, so what they share is as thick as
        // the slab
        if let Some((tops, undersides)) = level(0.0, Looks::Up).zip(level(low, Looks::Down)) {
            let above = s.prism_over(&tops, |p| p + shorter, |p| p)?;
            let below = s.prism_over(&undersides, |p| p + longer, |p| p)?;
            if let Some(flange) = left(above.intersect(&below))? {
                out = out.cut(&flange)?;
            }
        }
        if let Some((floors, ceilings)) = level(low, Looks::Up).zip(level(0.0, Looks::Down)) {
            let above = s.prism_over(&floors, |p| p, |p| p + longer)?;
            let below = s.prism_over(&ceilings, |p| p, |p| p + shorter)?;
            if let Some(slot) = left(above.intersect(&below))? {
                out = out.union(&slot)?;
            }
        }
        // the prisms count their faces like the solid
        let count = s.face_count();
        let of = out.face_numbers();
        let numbers = of.map(|f| FaceNumber::new(f.row() % count));
        let faces = Faces::with_geometries(numbers, s.faces().geometries.clone())
            .with_blur(s.faces().blur.clone());
        Ok(out.with_faces(faces))
    }

    /// Which faces lose something with the slab. `whole` is the solid without overlaps
    pub(super) fn faces_cut(self, s: &Solid, whole: &Solid) -> Table<FaceNumber, bool> {
        let heights = self.heights(s);
        let mut out = Table::filled(s.face_count(), false);
        for t in s.triangles() {
            let [a, b, c] = over(s, &heights, t);
            if a.max(b).max(c) > self.low() && a.min(b).min(c) < 0.0 {
                out[s.face_numbers()[t]] = true;
            }
        }
        let (before, now) = (self.level_areas(s), self.level_areas(whole));
        for (f, is_cut) in out
            .ids()
            .zip(before.iter().zip(&now))
            .map(|(f, (b, n))| (f, n < b))
        {
            out[f] |= is_cut;
        }
        out
    }

    /// The area of each face that lies level at an end of the slab
    fn level_areas(self, s: &Solid) -> Table<FaceNumber, f64> {
        let heights = self.heights(s);
        let mut out = Table::filled(s.face_count(), 0.0);
        for t in s.triangles() {
            let [a, b, c] = over(s, &heights, t);
            if (a == 0.0 || a == self.low()) && b == a && c == a {
                out[s.face_numbers()[t]] += s.normal(t).len() / 2.0;
            }
        }
        out
    }

    /// The same solid with an edge wherever its surface passes a height, so that no triangle lies on
    /// both sides
    pub(super) fn parted(self, s: &Solid, height: f64) -> Result<Solid, ShapeError> {
        let heights = self.heights(s);
        let mut points = s.points().clone();
        let mut triangles = Vec::new();
        let mut of = Table::new();
        // the new point on each edge
        let mut middle: HashMap<Side, PointId> = HashMap::new();
        for t in s.triangles() {
            let (mut above, mut below) = (Vec::new(), Vec::new());
            for h in t.sides() {
                let ends = [h, h.after()].map(|h| s.corners()[h]);
                let [from, to] = ends.map(|v| heights[v]);
                if from >= height {
                    above.push(ends[0]);
                }
                if from <= height {
                    below.push(ends[0]);
                }
                if from > height && to < height || from < height && to > height {
                    let id = *middle.entry(s.leader(h)).or_insert_with(|| {
                        let [p, q] = ends.map(|v| s.points()[v]);
                        points.push(p + (q - p) * ((height - from) / (to - from)))
                    });
                    above.push(id);
                    below.push(id);
                }
            }
            // a triangle right at the height is on both sides, and one that only touches it leaves
            // less than a triangle on the other
            if below.len() == 3 && below == above {
                below.clear();
            }
            for side in [below, above] {
                for k in 2..side.len() {
                    triangles.push([side[0], side[k - 1], side[k]]);
                    of.push(s.face_numbers()[t]);
                }
            }
        }
        let faces = Faces::with_geometries(of, s.faces().geometries.clone())
            .with_blur(s.faces().blur.clone());
        Solid::from_triangles(points, triangles, Some(faces))
    }

    /// Which triangles lie in front of the plane, on a solid that was parted there
    fn in_front(self, s: &Solid) -> Table<Triangle, bool> {
        let heights = self.heights(s);
        s.triangles()
            .map(|t| over(s, &heights, t).iter().all(|&h| h >= 0.0))
            .collect()
    }

    /// The solid after it was parted at both ends of the slab, with the surfaces where they are going
    /// to be and the names in `rows`
    ///
    /// A face that has a part on both sides and an exact surface that is not the same any more gets
    /// a number of its own in front, behind all others
    pub(super) fn numbered(self, s: Solid, rows: Vec<NameRow>) -> Solid {
        let moves = self.in_front(&s);
        let own = s.faces();
        let side = |wanted: bool| {
            let on_side = own.of.iter().zip(&moves).filter(|x| *x.1 == wanted);
            numbers_in_use(&on_side.map(|x| *x.0).collect(), own.face_count())
        };
        let (behind, before) = (side(false), side(true));
        let mut geometries = own.geometries.clone();
        let mut names = rows.clone();
        let mut now: Table<FaceNumber, FaceNumber> = own.geometries.ids().collect();
        let shift = Affine::shift(self.way * self.by);
        let mut spline_cache: HashMap<*const SurfaceSpline, Arc<SurfaceSpline>> = HashMap::new();
        for f in before.marked() {
            match &own.geometries[f] {
                FaceGeometry::Spline(_) => {
                    if !behind[f] {
                        geometries[f] = own.geometries[f]
                            .moved(shift, &mut spline_cache)
                            .unwrap_or(FaceGeometry::Plain(Surface::Free));
                    } else {
                        // a spline spanning the stretch plane is deformed/split, so clear it
                        geometries[f] = FaceGeometry::Plain(Surface::Free);
                    }
                }
                FaceGeometry::Plain(old) => {
                    let old = *old;
                    let moved = old.moved(shift);
                    if !behind[f] {
                        geometries[f] = FaceGeometry::Plain(moved);
                        continue;
                    }
                    // a surface that is not exact has no place, and a wall along the way stays on its own
                    if moved.is_unchanged(old)
                        || matches!(old, Surface::Free | Surface::Unknown { .. })
                    {
                        continue;
                    }
                    now[f] = geometries.push(FaceGeometry::Plain(moved));
                    let there = rows.iter().filter(|r| r.place.number() == Some(f));
                    names.extend(there.map(|r| r.at(r.place.on(now[f]))));
                }
            }
        }
        let of: Table<Triangle, FaceNumber> = own
            .of
            .iter()
            .zip(&moves)
            .map(|(&f, &is_moved)| if is_moved { now[f] } else { f })
            .collect();
        let blur = own.blur.taken_over(&own.of, &of);
        let faces = own
            .clone()
            .with_geometries_table(geometries)
            .with_names(names)
            .with_blur(blur);
        let faces = faces.with_triangles(of);
        s.with_faces(faces)
    }

    /// Brings both ends of the slab together. The walls between them have no height any more, and go
    /// with the cleaning
    pub(super) fn closed(self, s: Solid) -> Solid {
        let heights = self.heights(&s);
        let low = self.low();
        let Draft {
            mut points,
            weaving,
            faces,
        } = Draft::from(s);
        for (p, &h) in points.iter_mut().zip(&heights) {
            if h > low {
                *p = *p + self.way * if h >= 0.0 { self.by } else { low - h };
            }
        }
        Solid::from_sides(&points, weaving, Some(faces))
    }

    /// Moves the front away, with new walls between the two halves. Each has the number of the wall
    /// behind it
    pub(super) fn opened(self, s: &Solid) -> Result<Solid, ShapeError> {
        let in_front = self.in_front(s);
        let fans = Fans::of(s, &in_front);
        let mut points = s.points().clone();
        let mut corners = s.corners().clone();
        let mut of = s.face_numbers().clone();
        let step = self.way * self.by;
        let mut place: Table<Side, Option<PointId>> = Table::filled(corners.len(), None);
        for h in in_front.marked().flat_map(Triangle::sides) {
            corners[h] =
                *place[fans.root(h)].get_or_insert_with(|| points.push(s.corner(h) + step));
        }
        let mut triangles: Vec<[PointId; 3]> = s
            .triangles()
            .map(|t| t.sides().map(|h| corners[h]))
            .collect();
        for (h, other) in s.pair().numbered() {
            let beside = other.triangle();
            if !in_front[h.triangle()] || in_front[beside] {
                continue;
            }
            let [a, c] = [h, h.after()].map(|h| s.corners()[h]);
            let [b, d] = [h, h.after()].map(|h| corners[h]);
            triangles.extend([[a, c, d], [a, d, b]]);
            of.extend([s.face_numbers()[beside]; 2]);
        }
        let faces = s.faces().clone().with_numbers(of);
        Solid::from_triangles(points, triangles, Some(faces))
    }
}

/// The heights of the corners of a triangle
fn over(s: &Solid, heights: &Heights, t: Triangle) -> [f64; 3] {
    t.sides().map(|h| heights[s.corners()[h]])
}
