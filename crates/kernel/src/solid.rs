//! A closed surface of flat triangles that face outward

mod bodies;
#[cfg(kani)]
mod proofs;
mod shells;

use std::collections::HashMap;

use crate::affine::Affine;
use crate::bounds::Bounds;
use crate::budget::{check_budget, check_triangles, step};
use crate::error::{
    ShapeError,
    ShapeErrorKind::{Degenerate, InsideOut, Open, OutOfReach, Singular, StrayCorner},
};
use crate::faces::names::NameRow;
use crate::faces::{Faces, SMOOTH};
use crate::ids::{Id, PointId, Side, Table, Triangle};
use crate::mesh::{Mesh, volume_inside};
use crate::surface::Surface;
use crate::tolerance::SPECK;
use crate::trig::{log10, pow};
use crate::vector::{ORIGIN, V3, v3};

pub(crate) use bodies::Bodies;
pub use shells::ClosedSurface;
pub(crate) use shells::{Shell, Shells, shells_of, solid_angle};

/// What the look for the other side of an edge counts for
const EDGE: usize = 8;

/// A closed surface of flat triangles that face outward
///
/// The fields are private to this module, and every way to make a `Solid` proves it closed and
/// within [`REACH`](crate::REACH): each edge has exactly two triangles. A solid may have several
/// separate surfaces, but no operation joins solids without checking them. Each triangle remembers
/// which face of the model it came from
#[derive(Clone, Debug)]
pub struct Solid {
    points: Table<PointId, V3>,
    /// The point at the start of each side
    corners: Table<Side, PointId>,
    /// The same edge seen from the neighboring triangle
    pair: Table<Side, Side>,
    faces: Faces,
    rest: Rest,
}

/// Whether a Boolean cleaned this very surface, found nothing more to do anywhere and no flaw. The
/// next Boolean then looks only at what it changes
///
/// The mark needs no digest of the surface, as nothing can change a `Solid` in place. Whatever
/// makes another surface goes through a function here that starts it as `Unknown`
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Rest {
    Clean,
    Unknown,
}

/// How the triangles of a surface lie next to each other
pub(crate) struct Weaving {
    pub(crate) corners: Table<Side, PointId>,
    pub(crate) pair: Table<Side, Side>,
}

/// The lists of a surface that a Boolean still works on
///
/// Every point has a single fan of triangles, as in a [`Solid`]. But points that no triangle uses
/// can be left over, and nobody has proven anything about the surface. Cleaning makes a
/// solid of it
pub(crate) struct Draft {
    pub(crate) points: Table<PointId, V3>,
    pub(crate) weaving: Weaving,
    pub(crate) faces: Faces,
}

impl Draft {
    /// Gives each fan around a corner of the triangles marked in `new` a point of its own
    ///
    /// All other triangles come from solids, where every point had one fan already. A fan without a
    /// new triangle is still that one, so nobody has to walk around the points of a large part that
    /// only changed in one place
    pub(crate) fn part_fans(&mut self, new: &Table<Triangle, bool>) {
        let Weaving { corners, pair } = &mut self.weaving;
        let mut is_done: Table<Side, bool> = Table::filled(corners.len(), false);
        for h in new.marked().flat_map(Triangle::sides) {
            if is_done[h] {
                continue;
            }
            let id = self.points.push(self.points[corners[h]]);
            let mut k = h;
            loop {
                corners[k] = id;
                is_done[k] = true;
                k = pair[k].after();
                if k == h {
                    break;
                }
            }
        }
    }
}

impl From<Solid> for Draft {
    fn from(s: Solid) -> Self {
        Self {
            points: s.points,
            weaving: Weaving {
                corners: s.corners,
                pair: s.pair,
            },
            faces: s.faces,
        }
    }
}

impl Weaving {
    /// Finds the other side of every edge. Fails unless each joins exactly two triangles in
    /// opposite directions
    fn of(points: &Table<PointId, V3>, triangles: Vec<[PointId; 3]>) -> Result<Self, ShapeError> {
        check_budget()?;
        check_triangles(triangles.len())?;
        if triangles.len() < 4 {
            return Err(Degenerate.into());
        }
        if !points.iter().all(|p| p.is_in_reach()) {
            return Err(OutOfReach.into());
        }
        let corners: Table<Side, PointId> = triangles.into_flattened().into();
        if corners.iter().any(|c| c.row() >= points.len()) {
            return Err(StrayCorner.into());
        }
        let mut open: HashMap<(PointId, PointId), Side> = HashMap::with_capacity(corners.len());
        for (h, &from) in corners.numbered() {
            // neighbors lie anywhere in memory, so millions of them take a while
            step(EDGE)?;
            let to = corners[h.after()];
            if from == to {
                return Err(Degenerate.at(points[from]));
            }
            if open.insert((from, to), h).is_some() {
                return Err(Open.at(points[from]));
            }
        }
        let other = |(h, &from)| {
            step(EDGE)?;
            open.get(&(corners[Side::after(h)], from))
                .copied()
                .ok_or_else(|| Open.at(points[from]))
        };
        let pair = corners
            .numbered()
            .map(other)
            .collect::<Result<Table<Side, Side>, _>>()?;
        Ok(Self { corners, pair })
    }
}

impl Solid {
    /// Builds a solid from triangles that share point numbers
    ///
    /// Fails unless every edge joins exactly two triangles in opposite directions, and every
    /// separate surface faces outward or lines a cavity. It does not search for triangles that pass
    /// through each other. Without `faces` the triangles get face numbers by angle
    pub(crate) fn from_triangles(
        points: Table<PointId, V3>,
        triangles: Vec<[PointId; 3]>,
        faces: Option<Faces>,
    ) -> Result<Self, ShapeError> {
        let weaving = Weaving::of(&points, triangles)?;
        let s = Self::from_sides(&points, weaving, faces);
        if s.has_outside_out() {
            Ok(s)
        } else {
            Err(InsideOut.into())
        }
    }

    /// Numbers the points so that each belongs to a single fan of triangles
    ///
    /// Surfaces that meet in one point or along one edge come apart into separate points here.
    /// Without `faces` the triangles get face numbers by angle
    pub(crate) fn from_sides(
        points: &Table<PointId, V3>,
        weaving: Weaving,
        faces: Option<Faces>,
    ) -> Self {
        Self::from_loose_sides(points, weaving, faces, &Table::new())
    }

    /// The same where only the points marked in `loose`, and those behind its end, can belong to
    /// several fans. All others keep the fan that they had in another solid
    pub(crate) fn from_loose_sides(
        points: &Table<PointId, V3>,
        weaving: Weaving,
        faces: Option<Faces>,
        loose: &Table<PointId, bool>,
    ) -> Self {
        let Weaving { mut corners, pair } = weaving;
        let kept = part_fans(points, &mut corners, &pair, loose);
        if cfg!(debug_assertions) && !loose.is_empty() {
            // points that are numbered already get the same numbers again, unless some fan of
            // theirs was missed
            let mut again = corners.clone();
            let all = part_fans(&kept, &mut again, &pair, &Table::new());
            assert!(
                again == corners && all.len() == kept.len(),
                "a point that is not loose has several fans"
            );
        }
        let faces = faces.unwrap_or_else(|| {
            Faces::by_angle(&kept, &corners, &pair, SMOOTH, rounding_of(kept.as_slice()))
        });
        assert_eq!(
            faces.of.len() * 3,
            corners.len(),
            "every triangle has a face"
        );
        Self {
            points: kept,
            corners,
            pair,
            faces,
            rest: Rest::Unknown,
        }
    }

    /// The same triangles with other face numbers
    pub(crate) fn with_faces(self, faces: Faces) -> Self {
        // the seal covers the numbers too, as cleaning keeps the lines between faces
        let rest = if faces.of == self.faces.of {
            self.rest
        } else {
            Rest::Unknown
        };
        Self {
            faces,
            rest,
            ..self
        }
    }

    /// The same faces with other names
    pub(crate) fn with_names(mut self, names: Vec<NameRow>) -> Self {
        self.faces.names = names;
        self
    }

    /// The same solid with the mark of a Boolean that found nothing more to do
    pub(crate) fn sealed(self) -> Self {
        Self {
            rest: Rest::Clean,
            ..self
        }
    }

    /// Whether a Boolean cleaned this very surface, found nothing more to do anywhere and no flaw
    ///
    /// The next Boolean then only looks at what it changes itself, so it takes less time. The
    /// result is the same either way
    pub fn is_at_rest(&self) -> bool {
        self.rest == Rest::Clean
    }

    /// The corner points of the triangles
    pub fn points(&self) -> &Table<PointId, V3> {
        &self.points
    }

    /// The point at the start of each side of each triangle, counterclockwise from outside
    pub fn corners(&self) -> &Table<Side, PointId> {
        &self.corners
    }

    /// The same edge seen from the neighboring triangle
    pub fn pair(&self) -> &Table<Side, Side> {
        &self.pair
    }

    pub(crate) fn faces(&self) -> &Faces {
        &self.faces
    }

    /// Number of triangles
    pub fn triangle_count(&self) -> usize {
        self.corners.len() / 3
    }

    /// The numbers of all triangles
    pub fn triangles(
        &self,
    ) -> impl DoubleEndedIterator<Item = Triangle> + ExactSizeIterator + Clone + use<> {
        (0..self.triangle_count()).map(Triangle::new)
    }

    /// The place where a side starts
    #[inline]
    pub(crate) fn corner(&self, h: Side) -> V3 {
        self.points[self.corners[h]]
    }

    /// The corners of a triangle
    #[inline]
    pub fn triangle(&self, t: Triangle) -> [V3; 3] {
        t.sides().map(|h| self.corner(h))
    }

    /// The corners of all triangles in order
    pub fn places(&self) -> impl ExactSizeIterator<Item = [V3; 3]> {
        self.corners
            .as_slice()
            .as_chunks::<3>()
            .0
            .iter()
            .map(|t| t.map(|p| self.points[p]))
    }

    /// Whether side `h` is the one that stands for its edge
    #[inline]
    pub(crate) fn leads(&self, h: Side) -> bool {
        self.corners[h] < self.corners[self.pair[h]]
    }

    /// The side that stands for the edge at side `h`
    #[inline]
    pub(crate) fn leader(&self, h: Side) -> Side {
        if self.leads(h) { h } else { self.pair[h] }
    }

    /// Twice the area as a vector along the outward normal of a triangle
    #[inline]
    pub fn normal(&self, t: Triangle) -> V3 {
        let [a, b, c] = self.triangle(t);
        (b - a).cross(c - a)
    }

    /// The box along the axes that holds the solid without gaps
    pub fn bounds(&self) -> Bounds {
        Bounds::of(&self.points)
    }

    /// The first point, to measure from. A point on the surface keeps sums accurate far from the
    /// origin
    pub(crate) fn near(&self) -> V3 {
        self.points.as_slice()[0]
    }

    /// Enclosed volume in mm³
    pub fn volume(&self) -> f64 {
        volume_inside(self.places(), self.near())
    }

    /// Surface area in mm²
    pub fn area(&self) -> f64 {
        self.triangles()
            .fold(0.0, |twice, t| twice + self.normal(t).len())
            / 2.0
    }

    /// The point where the solid balances
    pub fn centroid(&self) -> V3 {
        let o = self.near();
        let mut six = 0.0;
        let mut sum = ORIGIN;
        for t in self.places() {
            let [a, b, c] = t.map(|p| p - o);
            let v = a.dot(b.cross(c));
            six += v;
            sum = sum + (a + b + c) * v;
        }
        o + sum * (1.0 / (4.0 * six))
    }

    /// Points - edges + triangles: 2 for each ball-like surface, less 2 for each tunnel through it
    pub fn euler(&self) -> i64 {
        let count = |n: usize| i64::try_from(n).expect("a count of rows");
        count(self.points.len()) - count(self.corners.len() / 2) + count(self.triangle_count())
    }

    /// The triangles of the solid, to edit or repair
    pub fn to_mesh(&self) -> Mesh {
        Mesh::of_parts(
            self.points.clone(),
            self.corners.as_slice().as_chunks::<3>().0.to_vec(),
        )
    }

    /// Moves, turns, mirrors or stretches the solid
    ///
    /// This is the one place where a transform is checked. It fails when the map flattens the solid
    /// or takes it out of reach, also when a number of the map is not finite. A map can also shrink
    /// the solid so far that rounding leaves nothing of it, and that counts as flat
    pub fn moved(&self, m: Affine) -> Result<Self, ShapeError> {
        let points = self.points.map(|&p| m.point(p));
        if !points.iter().all(|p| p.is_in_reach()) {
            return Err(OutOfReach.into());
        }
        let has_lost_an_edge = |(h, &from): (Side, &PointId)| {
            (points[from] - points[self.corners[h.after()]]).len() == 0.0
        };
        if m.flattens() || self.corners.numbered().any(has_lost_an_edge) {
            return Err(Singular.into());
        }
        let surfaces = self.faces.surfaces.map(|f| f.moved(m));
        let faces = self
            .faces
            .clone()
            .with_surfaces(surfaces)
            .with_names(self.rows_now())
            .with_blur(self.faces.blur.stretched(m.most_stretch()))
            .with_chords(self.faces.chords().stretched(m.most_stretch()));
        let weaving = if m.mirrors() {
            self.mirrored()
        } else {
            self.weaving()
        };
        let made = Self {
            points,
            corners: weaving.corners,
            pair: weaving.pair,
            faces,
            rest: Rest::Unknown,
        };
        if made.volume() <= 0.0 {
            return Err(Singular.into());
        }
        Ok(made.with_names_measured())
    }

    pub(crate) fn weaving(&self) -> Weaving {
        Weaving {
            corners: self.corners.clone(),
            pair: self.pair.clone(),
        }
    }

    /// The triangles as their mirror image has them, where the order of the corners runs the other
    /// way
    fn mirrored(&self) -> Weaving {
        // a mirror swaps two corners of each triangle, so side k of a triangle becomes side 2 - k
        let back = |h: Side| h.triangle().side(2 - h.place());
        let corners = self
            .triangles()
            .flat_map(|t| [0, 2, 1].map(|k| self.corners[t.side(k)]))
            .collect();
        let pair = self.pair.ids().map(|h| back(self.pair[back(h)])).collect();
        Weaving { corners, pair }
    }

    /// How far rounding may have moved each point, in mm
    ///
    /// The faces that nobody recorded know it from their file, also when the part has moved since
    pub(crate) fn rounding(&self) -> f64 {
        let within = |x: &Surface| {
            if let Surface::Unknown { within, .. } = x {
                Some(*within)
            } else {
                None
            }
        };
        let most = self
            .faces
            .surfaces
            .iter()
            .filter_map(within)
            .reduce(f64::max);
        most.map_or_else(|| rounding_of(self.points.as_slice()), |most| most.max(0.0))
    }
}

/// Gives each fan of triangles a point of its own, numbered in the order of the sides. Returns the
/// places of these points
///
/// Walking around a point jumps in memory, so only points that can have several fans are worth it
fn part_fans(
    points: &Table<PointId, V3>,
    corners: &mut Table<Side, PointId>,
    pair: &Table<Side, Side>,
    loose: &Table<PointId, bool>,
) -> Table<PointId, V3> {
    let mut kept: Table<PointId, V3> = Table::with_capacity(points.len());
    let mut number: Table<PointId, Option<PointId>> = Table::filled(loose.len(), None);
    let mut is_done: Table<Side, bool> = Table::filled(corners.len(), false);
    for h in corners.ids() {
        if is_done[h] {
            continue;
        }
        let old = corners[h];
        if loose.get(old) == Some(&false) {
            corners[h] = *number[old].get_or_insert_with(|| kept.push(points[old]));
            continue;
        }
        let id = kept.push(points[old]);
        let mut k = h;
        loop {
            corners[k] = id;
            is_done[k] = true;
            k = pair[k].after();
            if k == h {
                break;
            }
        }
    }
    kept
}

/// The points of a built part lie up to this far off their surfaces, in mm, since close ones become
/// one
const BUILT_OFF: f64 = 0.5 * SPECK;

/// How far rounding may have moved each point of a file, in mm
///
/// A binary STL file has 24 bits for each number, so it depends on how far away the part lies. A
/// text file often has 3 to 6 decimals, and then all numbers are whole multiples of the last one.
/// With more digits only the size of the part counts, as if it lay at the origin
fn rounding_of(points: &[V3]) -> f64 {
    let far = points.iter().fold(0f64, |far, p| {
        far.max(p.x.abs()).max(p.y.abs()).max(p.z.abs())
    });
    let all =
        |fits: &dyn Fn(f64) -> bool| points.iter().all(|p| fits(p.x) && fits(p.y) && fits(p.z));
    let short = all(&is_short);
    let size = Bounds::of(points).size();
    let bits = 1.04e-7
        * if short {
            far
        } else {
            far.min(size.x.max(size.y).max(size.z))
        };
    // the rounding of a single number as a share of it
    let own = if short { 6e-8 } else { 0.0 };
    let mut grid = 1e-2;
    while grid > bits.max(BUILT_OFF) {
        if all(&|x| is_on_grid(x, grid, own)) {
            return (1.15 * grid).max(bits);
        }
        grid *= 0.1;
    }
    bits.max(BUILT_OFF)
}

/// Whether a number has 24 bits, or no more digits than the text of one that has
fn is_short(x: f64) -> bool {
    if f64::from(x as f32) == x {
        return true;
    }
    let scaled = x.abs() * pow(10.0, 8.0 - log10(x.abs()).floor());
    (scaled - scaled.round()).abs() <= 1e-6
}

/// Whether a number is a multiple of the grid, when it is off by a share `own` of itself. Small
/// numbers tell most, since any large one with 24 bits is near a multiple of a fine grid
fn is_on_grid(x: f64, grid: f64, own: f64) -> bool {
    (x - (x / grid).round() * grid).abs() <= own * x.abs() + 1e-9
}

/// The coordinates of a point as a list, for places that go over the axes
#[inline]
pub(crate) fn parts(v: V3) -> [f64; 3] {
    [v.x, v.y, v.z]
}

/// The point with these coordinates
#[inline]
pub(crate) fn of_parts([x, y, z]: [f64; 3]) -> V3 {
    v3(x, y, z)
}

#[cfg(test)]
mod tests;
