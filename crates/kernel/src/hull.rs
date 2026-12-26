//! The smallest convex solid around points

mod sums;

use std::collections::{HashMap, HashSet};
use std::fmt;

use crate::bounds::Bounds;
use crate::budget::{Limit, step};
use crate::error::{ShapeError, ShapeErrorKind::OutOfReach};
use crate::exact::{Nudged, Sign, settled, side_of_plane};
use crate::ids::{Id, PointId, Table, id};
use crate::solid::{Draft, Solid};
use crate::tolerance::SPECK;
use crate::vector::{ORIGIN, V3, v3};

/// Why there is no hull around some points
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum HullError {
    /// The engine refused a shape on the way
    Shape(ShapeError),
    /// There are no points
    Empty,
    /// All points lie in one plane, so they enclose no volume
    Flat,
    /// The tool of a Minkowski sum has a dent
    NotConvex,
}

impl fmt::Display for HullError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Shape(e) => e.fmt(f),
            Self::Empty => f.write_str("there are no points to go around"),
            Self::Flat => f.write_str("all points lie in one plane"),
            Self::NotConvex => f.write_str("the tool is not convex"),
        }
    }
}

impl std::error::Error for HullError {}

impl From<Limit> for HullError {
    fn from(limit: Limit) -> Self {
        ShapeError::from(limit).into()
    }
}

impl From<ShapeError> for HullError {
    fn from(e: ShapeError) -> Self {
        Self::Shape(e)
    }
}

impl Solid {
    /// The smallest convex solid around all points
    pub fn hull_of_points(points: &[V3]) -> Result<Self, HullError> {
        if points.is_empty() {
            return Err(HullError::Empty);
        }
        if let Some(&p) = points.iter().find(|p| !p.is_in_reach()) {
            return Err(OutOfReach.at(p).into());
        }
        let own = without_twins(points);
        // number only the points that ended up on the hull
        let mut fresh: Table<PointId, Option<PointId>> = Table::filled(own.len(), None);
        let mut kept = Table::new();
        let mut triangles = hull_triangles(&own)?;
        for c in triangles.iter_mut().flatten() {
            *c = *fresh[*c].get_or_insert_with(|| kept.push(own[*c]));
        }
        let raw = Self::from_triangles(kept, triangles, None)?;
        // points on a flat face or a straight edge add nothing
        let all = Table::filled(raw.triangle_count(), true);
        let clean = Draft::from(raw).cleaned(&all, SPECK)?;
        clean.map(|c| c.solid).ok_or(HullError::Flat)
    }

    /// The smallest convex solid around several solids. brepjs calls this `hull`
    ///
    /// Curved faces take part with their facets, so the hull is as exact as the solids are
    pub fn hull_of<'a>(solids: impl IntoIterator<Item = &'a Self>) -> Result<Self, HullError> {
        let all: Vec<V3> = solids
            .into_iter()
            .flat_map(|s| s.points().iter().copied())
            .collect();
        Self::hull_of_points(&all)
    }
}

/// Each place once
///
/// Points at one place span no face, also when only the exact answers see it as one
fn without_twins(points: &[V3]) -> Table<PointId, V3> {
    let mut known = HashSet::new();
    let is_new = |p: &V3| {
        let p = settled(*p);
        // zero with either sign is one place
        known.insert([p.x, p.y, p.z].map(|x| (x + 0.0).to_bits()))
    };
    points.iter().copied().filter(is_new).collect()
}

/// A face of a hull
#[derive(Clone, Copy)]
pub(crate) struct HullSide {
    /// One of its corners
    pub(crate) corner: V3,
    /// Twice its area along its outward normal
    pub(crate) turn: V3,
}

/// The faces of the smallest convex solid around points in reach. A flat side can be several of them
pub(crate) fn hull_faces(points: &[V3]) -> Result<Vec<HullSide>, HullError> {
    let own = without_twins(points);
    let side = |at: [PointId; 3]| {
        let [corner, b, c] = at.map(|i| own[i]);
        let turn = (b - corner).cross(c - corner);
        HullSide { corner, turn }
    };
    Ok(hull_triangles(&own)?.into_iter().map(side).collect())
}

id! {
    /// A triangle of a growing hull
    HullFace
}

/// A triangle of a growing hull, with the ones across its three sides
#[derive(Clone, Copy, Debug)]
struct Face {
    at: [PointId; 3],
    next: [HullFace; 3],
    normal: V3,
    level: f64,
    is_gone: bool,
}

/// Points and the triangles around those that were looked at
struct Hull<'a> {
    points: &'a Table<PointId, V3>,
    ends: Table<PointId, Nudged>,
    faces: Table<HullFace, Face>,
    /// The points that see a face and none before it
    outside: Table<HullFace, Vec<PointId>>,
}

/// The points with an imagined step that settles all ties
///
/// It takes points far from the middle outward by more than others. So of the points on a flat face
/// or a straight edge, only the corners end up on the hull. The middle is the one of all points,
/// which is always inside. The rest of the step is far smaller and different for each point, as
/// points can be equally far from the middle
fn hull_ends(points: &Table<PointId, V3>, size: f64) -> Table<PointId, Nudged> {
    let share = 1.0 / points.len() as f64;
    let middle = points.iter().fold(ORIGIN, |sum, &p| sum + p * share);
    let spread = |x: f64| x.fract() - 0.5;
    points
        .iter()
        .enumerate()
        .map(|(i, &at)| {
            let way = (at - middle) * (1.0 / size);
            let x = i as f64;
            let own = v3(
                spread(x * 0.754_877_666),
                spread(x * 0.569_840_291),
                spread(x * 0.362_917_53),
            );
            Nudged::moving(at, way * way.dot(way) + own * 1e-9)
        })
        .collect()
}

/// The first point with the highest score
fn farthest(points: &Table<PointId, V3>, score: impl Fn(V3) -> f64) -> PointId {
    let mut best = PointId::new(0);
    let mut most = f64::NEG_INFINITY;
    for (i, &p) in points.numbered() {
        let s = score(p);
        if s > most {
            most = s;
            best = i;
        }
    }
    best
}

/// Triangles of the convex hull
///
/// Starts from four points far apart and adds the farthest point outside of a face, until no point
/// is outside of any
///
/// The side of a face that a point lies on is found without rounding. The normal of a narrow face
/// is not good enough for that, and one wrong answer can leave out points far beyond the face
fn hull_triangles(points: &Table<PointId, V3>) -> Result<Vec<[PointId; 3]>, HullError> {
    if points.len() < 4 {
        return Err(HullError::Flat);
    }
    let size = Bounds::of(points).size().len();
    let a = farthest(points, |p| 0.0 - p.x - 1e-3 * p.y - 1e-6 * p.z);
    let from = points[a];
    let b = farthest(points, |p| (p - from).len());
    let line = (points[b] - from).unit();
    let width = |p: V3| (p - from).cross(line).len();
    let c = farthest(points, width);
    let plane = (points[b] - from).cross(points[c] - from).unit();
    let d = farthest(points, |p| (p - from).dot(plane).abs());
    let height = (points[d] - from).dot(plane);
    if !(size > SPECK && width(points[c]) > SPECK && height.abs() > SPECK) {
        return Err(HullError::Flat);
    }
    // the fourth point has to lie behind the first triangle
    let (p, q) = if height > 0.0 { (c, b) } else { (b, c) };
    let mut hull = Hull {
        points,
        ends: hull_ends(points, size),
        faces: Table::new(),
        outside: Table::new(),
    };
    for (at, next) in [
        ([a, p, q], [1, 2, 3]),
        ([a, d, p], [3, 2, 0]),
        ([p, d, q], [1, 3, 0]),
        ([q, d, a], [2, 1, 0]),
    ] {
        hull.add(at, next.map(HullFace::new));
    }
    for i in points.ids() {
        step(1)?;
        let first = hull.faces.ids().find(|&f| hull.sees(i, f));
        if let Some(f) = first {
            hull.outside[f].push(i);
        }
    }
    let mut work: Vec<HullFace> = hull.faces.ids().collect();
    while let Some(f) = work.pop() {
        if hull.faces[f].is_gone || hull.outside[f].is_empty() {
            continue;
        }
        hull.reach_out(f, &mut work)?;
    }
    let left = hull.faces.iter().filter(|f| !f.is_gone);
    Ok(left.map(|f| f.at).collect())
}

impl Hull<'_> {
    fn add(&mut self, at: [PointId; 3], next: [HullFace; 3]) -> HullFace {
        let [a, b, c] = at.map(|i| self.points[i]);
        let normal = (b - a).cross(c - a).unit();
        self.outside.push(Vec::new());
        self.faces.push(Face {
            at,
            next,
            normal,
            level: normal.dot(a),
            is_gone: false,
        })
    }

    /// Whether a point lies outside of a face
    fn sees(&self, i: PointId, f: HullFace) -> bool {
        let at = self.faces[f].at;
        if at.contains(&i) {
            return false;
        }
        let [a, b, c] = at.map(|v| self.ends[v]);
        side_of_plane(a, b, c, self.ends[i]) == Sign::Minus
    }

    /// The point farthest outside of a face, among those that see it
    fn tip_over(&self, f: HullFace) -> PointId {
        let Face { normal, level, .. } = self.faces[f];
        let mut tip = self.outside[f][0];
        let mut most = f64::NEG_INFINITY;
        for &i in &self.outside[f] {
            let far = normal.dot(self.points[i]) - level;
            if far > most {
                most = far;
                tip = i;
            }
        }
        tip
    }

    /// Takes the farthest point outside of a face into the hull, in place of all faces that it sees
    fn reach_out(&mut self, f: HullFace, work: &mut Vec<HullFace>) -> Result<(), HullError> {
        let tip = self.tip_over(f);
        // the faces that it sees hang together through their sides
        let mut seen = vec![f];
        self.faces[f].is_gone = true;
        let mut at = 0;
        while let Some(&k) = seen.get(at) {
            at += 1;
            step(1)?;
            for o in self.faces[k].next {
                if !self.faces[o].is_gone && self.sees(tip, o) {
                    self.faces[o].is_gone = true;
                    seen.push(o);
                }
            }
        }
        let sides = seen.iter().flat_map(|&k| (0..3).map(move |e| (k, e)));
        let rim: Vec<(HullFace, usize)> = sides
            .filter(|&(k, e)| !self.faces[self.faces[k].next[e]].is_gone)
            .collect();
        // a fan from the new point to every side of the rim
        let first = self.faces.len();
        let mut starts: HashMap<PointId, HullFace> = HashMap::with_capacity(rim.len());
        for (k, e) in rim {
            let old = self.faces[k];
            let (from, to) = (old.at[e], old.at[(e + 1) % 3]);
            let beyond = old.next[e];
            // the two sides at the point are linked below
            let id = self.add([from, to, tip], [beyond; 3]);
            let around = self.faces[beyond].at;
            if let Some(x) = (0..3).find(|&x| around[x] == to && around[(x + 1) % 3] == from) {
                self.faces[beyond].next[x] = id;
            }
            starts.insert(from, id);
        }
        let fan = || (first..self.faces.len()).map(HullFace::new);
        let fan: Vec<HullFace> = fan().collect();
        for &id in &fan {
            // without rounding, the rim is always one simple loop
            let ahead = *starts.get(&self.faces[id].at[1]).ok_or(HullError::Flat)?;
            self.faces[id].next[1] = ahead;
            self.faces[ahead].next[2] = id;
            work.push(id);
        }
        for k in seen {
            for i in std::mem::take(&mut self.outside[k]) {
                step(fan.len())?;
                let first = fan.iter().find(|&&id| i != tip && self.sees(i, id));
                if let Some(&id) = first {
                    self.outside[id].push(i);
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grid() -> Vec<V3> {
        let steps = || (0..4).map(f64::from);
        steps()
            .flat_map(|x| steps().flat_map(move |y| steps().map(move |z| v3(x, y, z))))
            .collect()
    }

    fn triangles(points: Vec<V3>) -> Vec<[V3; 3]> {
        let points = Table::from(points);
        let found = hull_triangles(&points).unwrap();
        found.into_iter().map(|t| t.map(|i| points[i])).collect()
    }

    #[test]
    fn only_true_corners_are_corners_of_a_hull() {
        // no triangle without an area along an edge, as others take directions from them
        assert_eq!(triangles(grid()).len(), 12);
        // the middle of its box lies beyond the slanted face
        let corner = grid().into_iter().filter(|p| p.x + p.y + p.z < 3.5);
        assert_eq!(triangles(corner.collect()).len(), 4);
        // points close to a corner on an edge, beside one that sticks out
        let plate = [
            [0.0, 0.0, 0.0],
            [200.0, 0.0, 0.0],
            [200.0, 228.0, 0.0],
            [0.0, 228.0, 0.0],
            [0.0, 0.0, 10.0],
            [200.0, 0.0, 10.0],
            [200.0, 228.0, 10.0],
            [0.0, 228.0, 10.0],
            [0.0, 230.0, 10.0],
            [10.0, 230.0, 10.0],
            [10.0, 228.0, 10.0],
            [0.0, 230.0, 6.0],
            [10.0, 230.0, 6.0],
            [0.0, 228.0, 6.0],
            [10.0, 228.0, 6.0],
        ];
        let found = triangles(plate.map(|[x, y, z]| v3(x, y, z)).to_vec());
        assert!(found.len() >= 12);
        for [a, b, c] in found {
            assert!((b - a).cross(c - a).len() > 1.0, "{a:?} {b:?} {c:?}");
        }
    }
}
