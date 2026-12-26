//! Parts of a surface that are held or loaded, and the body between flat faces that gmsh gets

use std::collections::{HashMap, HashSet};
use std::f64::consts::{PI, TAU};

use crate::Trouble;
use crate::point::{Point, Turn};
use crate::surface::{Surface, edge_of, edges};
use crate::words::of_point;

/// A part of the surface, by its place and not by its triangles, so that it means the same after a change of the file
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Patch {
    /// A rectangle on a flat face. It ends where the face ends
    Flat {
        /// Its middle
        at: Point,
        /// The way out of the face
        facing: Point,
        /// The way of its first size
        first: Point,
        /// The size along `first`
        wide: f64,
        /// The size square to it
        deep: f64,
    },
    /// The wall of a round hole, or of a round post, around an axis
    Round {
        /// The middle of the axis
        at: Point,
        /// The way of the axis
        axis: Point,
        /// Half of the diameter
        radius: f64,
        /// How much of the axis counts
        long: f64,
    },
}

/// How far off its place a corner may lie, since files keep numbers with 32 bits
const SLACK: f64 = 0.0005;

impl Patch {
    /// Whether the plane of a flat patch is that of a triangle
    fn is_level_with(self, s: &Surface, t: usize) -> bool {
        let Self::Flat { at, facing, .. } = self else {
            return false;
        };
        s.normal(t).dot(facing) > 0.99999
            && s.places(t)
                .iter()
                .all(|a| (*a - at).dot(facing).abs() < 10.0 * SLACK)
    }

    /// Whether a triangle belongs to it
    pub fn has(self, s: &Surface, t: usize) -> bool {
        match self {
            Self::Flat {
                at,
                facing,
                first,
                wide,
                deep,
            } => {
                let off = s.middle(t) - at;
                self.is_level_with(s, t)
                    && off.dot(first).abs() < wide / 2.0
                    && off.dot(facing.cross(first)).abs() < deep / 2.0
            }
            Self::Round {
                at,
                axis,
                radius,
                long,
            } => {
                // the corners lie on the circle, and the middle of a facet a little off it. Triangles of other
                // programs lean a little, and those of a flat end look along the axis
                let to_wall = |a: &Point| {
                    let to = *a - at;
                    ((to - axis * to.dot(axis)).len() - radius).abs()
                };
                s.normal(t).dot(axis).abs() < 0.5
                    && (s.middle(t) - at).dot(axis).abs() < long / 2.0
                    && s.places(t)
                        .iter()
                        .all(|a| to_wall(a) < 0.002 * radius + 10.0 * SLACK)
            }
        }
    }

    /// The area that lies on a surface which is scored for it
    pub fn area(self, s: &Surface) -> f64 {
        let own = (0..s.corners.len()).filter(|t| self.has(s, *t));
        own.map(|t| s.around(t).len() / 2.0).sum()
    }
    /// The area that it has when nothing of it is missing. A flat one may reach over the end of its face
    pub fn whole(self) -> f64 {
        match self {
            Self::Flat { wide, deep, .. } => wide * deep,
            Self::Round { radius, long, .. } => TAU * radius * long,
        }
    }
    /// The same patch on a turned part
    pub fn turned(self, turn: Turn) -> Self {
        match self {
            Self::Flat {
                at,
                facing,
                first,
                wide,
                deep,
            } => Self::Flat {
                at: turn.of(at),
                facing: turn.of(facing),
                first: turn.of(first),
                wide,
                deep,
            },
            Self::Round {
                at,
                axis,
                radius,
                long,
            } => Self::Round {
                at: turn.of(at),
                axis: turn.of(axis),
                radius,
                long,
            },
        }
    }
    /// The same patch on a part of another size
    pub fn scaled(self, k: f64) -> Self {
        match self {
            Self::Flat {
                at,
                facing,
                first,
                wide,
                deep,
            } => Self::Flat {
                at: at * k,
                facing,
                first,
                wide: wide * k,
                deep: deep * k,
            },
            Self::Round {
                at,
                axis,
                radius,
                long,
            } => Self::Round {
                at: at * k,
                axis,
                radius: radius * k,
                long: long * k,
            },
        }
    }
}

impl Surface {
    /// Cuts triangles along the edges of flat patches, so that each triangle is inside or outside of them. The shape
    /// stays the same
    pub fn scored(&self, patches: &[Patch]) -> Self {
        let mut out = self.clone();
        for patch in patches {
            let Patch::Flat {
                at,
                facing,
                first,
                wide,
                deep,
            } = *patch
            else {
                continue;
            };
            let second = facing.cross(first);
            for (way, size) in [
                (first, wide),
                (-first, wide),
                (second, deep),
                (-second, deep),
            ] {
                out = out.cut_along(*patch, at + way * (size / 2.0), way);
            }
        }
        out
    }

    /// Cuts the faces that are level with a patch along one line. Their neighbors get the new points too
    fn cut_along(&self, patch: Patch, at: Point, way: Point) -> Self {
        let side = |a: usize| {
            let d = (self.points[a] - at).dot(way);
            if d.abs() < SLACK { 0.0 } else { d }
        };
        let mut points = self.points.clone();
        let mut halves = HashMap::new();
        for t in (0..self.corners.len()).filter(|t| patch.is_level_with(self, *t)) {
            for (a, b) in edges(self.corners[t]).map(|(a, b)| edge_of(a, b)) {
                if side(a) * side(b) < 0.0 {
                    halves.entry((a, b)).or_insert_with(|| {
                        let (from, to) = (self.points[a], self.points[b]);
                        points.push(from + (to - from) * (side(a) / (side(a) - side(b))));
                        points.len() - 1
                    });
                }
            }
        }
        let mut corners = Vec::with_capacity(self.corners.len());
        for c in &self.corners {
            let new = edges(*c).map(|(a, b)| halves.get(&edge_of(a, b)).copied());
            // turned so that the first edge has a new point, and the last one has none
            let start = (0..3).find(|k| new[*k].is_some() && new[(k + 2) % 3].is_none());
            let Some((start, half)) = start.and_then(|k| Some((k, new[k]?))) else {
                corners.push(*c);
                continue;
            };
            let [a, b, d] = [0, 1, 2].map(|k| c[(start + k) % 3]);
            match new[(start + 1) % 3] {
                Some(next) => corners.extend([[half, b, next], [a, half, next], [a, next, d]]),
                None => corners.extend([[a, half, d], [half, b, d]]),
            }
        }
        Self { points, corners }
    }

    /// Joins triangles that lie in one plane and belong to the same patch. The patches have to be scored into the
    /// surface before
    pub fn facets(&self, patches: &[Patch]) -> Result<Facets, Trouble> {
        let count = self.corners.len();
        let mut labels: Vec<Option<usize>> = vec![None; count];
        for (i, patch) in patches.iter().enumerate() {
            let own: Vec<usize> = (0..count).filter(|t| patch.has(self, *t)).collect();
            if own.is_empty() {
                let why = format!(
                    "no surface lies at the place of hold or load number {}",
                    i + 1
                );
                return Err(Trouble::Unreadable(why));
            }
            for t in own {
                if labels[t].replace(i).is_some() {
                    let at = of_point(self.middle(t));
                    let why = format!("two holds or loads lie on each other at {at}");
                    return Err(Trouble::Unreadable(why));
                }
            }
        }
        let owner: HashMap<(usize, usize), usize> = self
            .corners
            .iter()
            .enumerate()
            .flat_map(|(t, c)| edges(*c).map(|edge| (edge, t)))
            .collect();
        let normals: Vec<Point> = (0..count).map(|t| self.normal(t)).collect();
        let sizes: Vec<f64> = (0..count).map(|t| self.around(t).len()).collect();
        // the largest triangles know their plane best
        let mut order: Vec<usize> = (0..count).collect();
        order.sort_by(|a, b| sizes[*b].total_cmp(&sizes[*a]));
        let mut group: Vec<Option<usize>> = vec![None; count];
        let mut heads = vec![];
        for seed in order {
            if group[seed].is_some() {
                continue;
            }
            let id = heads.len();
            heads.push(seed);
            group[seed] = Some(id);
            let mut open = vec![seed];
            let start = self.places(seed)[0];
            while let Some(t) = open.pop() {
                for (a, b) in edges(self.corners[t]) {
                    let next = owner[&(b, a)];
                    if group[next].is_some() || labels[next] != labels[seed] {
                        continue;
                    }
                    let off = |a: &Point| (*a - start).dot(normals[seed]).abs();
                    let is_level = self.places(next).iter().all(|a| off(a) < SLACK / 2.0);
                    // a flat triangle has no direction of its own
                    let is_like = normals[next].dot(normals[seed]) > 0.9999 || sizes[next] < 1e-6;
                    if is_level && is_like {
                        group[next] = Some(id);
                        open.push(next);
                    }
                }
            }
        }
        let group: Vec<usize> = group.into_iter().flatten().collect();
        let mut next_of: Vec<HashMap<usize, usize>> = vec![HashMap::new(); heads.len()];
        for (t, c) in self.corners.iter().enumerate() {
            for (a, b) in edges(*c) {
                if group[owner[&(b, a)]] != group[t] && next_of[group[t]].insert(a, b).is_some() {
                    let at = of_point(self.points[a]);
                    return Err(Trouble::Shape(format!("a face touches itself at {at}")));
                }
            }
        }
        let faces = heads.iter().zip(&next_of).map(|(head, next)| Face {
            label: labels[*head],
            normal: normals[*head],
            loops: loops_of(next),
        });
        Ok(Facets {
            points: self.points.clone(),
            faces: faces.collect(),
        }
        .without_needless_points())
    }
}

/// The closed chains of a map from each point to the next, each from its lowest point on, so that equal parts give
/// equal files
fn loops_of(next: &HashMap<usize, usize>) -> Vec<Vec<usize>> {
    let mut starts: Vec<usize> = next.keys().copied().collect();
    starts.sort_unstable();
    let mut seen = HashSet::new();
    let mut loops = vec![];
    for start in starts {
        let mut chain = vec![];
        let mut at = start;
        while seen.insert(at) {
            chain.push(at);
            at = next[&at];
        }
        if !chain.is_empty() {
            loops.push(chain);
        }
    }
    loops
}

/// A flat face with the lines around it and around its holes
#[derive(Clone, Debug)]
pub struct Face {
    /// The number of the hold or load on it
    pub label: Option<usize>,
    /// The way out
    pub normal: Point,
    /// Its outline and holes, by the numbers of their points
    pub loops: Vec<Vec<usize>>,
}

/// A body between flat faces, which is what gmsh gets
#[derive(Clone, Debug)]
pub struct Facets {
    /// The places of the corners
    pub points: Vec<Point>,
    /// Its faces
    pub faces: Vec<Face>,
}

/// A line where strain has no limit in theory: an inner edge, or the edge of a hold
#[derive(Clone, Copy, Debug)]
pub struct Sharp {
    /// One end
    pub from: Point,
    /// The other end
    pub to: Point,
    /// Whether it is an inner edge
    pub is_inner: bool,
}

/// All lines of a body, once each
pub struct Lines {
    /// The ends of each, the lower number first
    pub ends: Vec<(usize, usize)>,
    /// The number of each line by its ends
    pub id: HashMap<(usize, usize), usize>,
    /// Whether strain has no limit there
    pub sharp: Vec<bool>,
    /// Whether material fills more than half of the space around it, so that a pull opens it
    pub inner: Vec<bool>,
}

/// An inner corner that turns by less than this many degrees is a facet of a curve
const FACET: f64 = 20.0;

fn chain_edges(chain: &[usize]) -> impl Iterator<Item = (usize, usize)> {
    chain
        .iter()
        .copied()
        .zip(chain.iter().copied().cycle().skip(1))
}

impl Facets {
    /// Drops points that lie on a straight line between their only two neighbors
    fn without_needless_points(mut self) -> Self {
        let mut around: HashMap<usize, HashSet<usize>> = HashMap::new();
        for (a, b) in self
            .faces
            .iter()
            .flat_map(|f| &f.loops)
            .flat_map(|c| chain_edges(c))
        {
            around.entry(a).or_default().insert(b);
            around.entry(b).or_default().insert(a);
        }
        let is_straight = |a: usize| {
            let near: Vec<usize> = around[&a].iter().copied().collect();
            let [b, c] = near[..] else { return false };
            let (to, from) = (
                self.points[b] - self.points[a],
                self.points[c] - self.points[a],
            );
            to.dot(from) < 0.0 && to.cross(from).len() < SLACK * to.len().min(from.len())
        };
        let straight: HashSet<usize> = around.keys().copied().filter(|a| is_straight(*a)).collect();
        for chain in self.faces.iter_mut().flat_map(|f| &mut f.loops) {
            chain.retain(|a| !straight.contains(a));
        }
        self
    }

    /// Finds the lines, and which of them are sharp. The first `holds` labels are those of faces that do not move
    pub fn lines(&self, holds: usize) -> Result<Lines, Trouble> {
        let mut faces_of = HashMap::new();
        let mut out = Lines {
            ends: vec![],
            id: HashMap::new(),
            sharp: vec![],
            inner: vec![],
        };
        for (i, face) in self.faces.iter().enumerate() {
            for (a, b) in face.loops.iter().flat_map(|c| chain_edges(c)) {
                if faces_of.insert((a, b), i).is_some() {
                    let at = of_point(self.points[a]);
                    return Err(Trouble::Shape(format!(
                        "two faces have the same edge at {at}"
                    )));
                }
                out.id.entry(edge_of(a, b)).or_insert_with(|| {
                    out.ends.push(edge_of(a, b));
                    out.ends.len() - 1
                });
            }
        }
        for &(a, b) in &out.ends {
            let (Some(left), Some(right)) = (faces_of.get(&(a, b)), faces_of.get(&(b, a))) else {
                let at = of_point(self.points[a]);
                return Err(Trouble::Shape(format!("a face has no neighbor at {at}")));
            };
            let (left, right) = (&self.faces[*left], &self.faces[*right]);
            let is_held = |face: &Face| face.label.is_some_and(|own| own < holds);
            let along = (self.points[b] - self.points[a]).unit();
            // material fills more than half of the space around an inner edge
            let turn = left.normal.cross(right.normal).dot(along);
            let turn = turn.atan2(left.normal.dot(right.normal)) * 180.0 / PI;
            let is_inner = turn < -FACET;
            out.sharp.push(is_held(left) != is_held(right) || is_inner);
            out.inner.push(is_inner);
        }
        Ok(out)
    }

    /// The volume between the faces
    pub fn volume(&self) -> f64 {
        let start = self.points[self.faces[0].loops[0][0]];
        let mut sum = 0.0;
        for chain in self.faces.iter().flat_map(|f| &f.loops) {
            let head = self.points[chain[0]] - start;
            for (a, b) in chain_edges(chain) {
                sum += head
                    .cross(self.points[a] - start)
                    .dot(self.points[b] - start)
                    / 6.0;
            }
        }
        sum
    }

    /// The faces of each closed shell. A hollow has one of its own. The outer one comes first
    pub fn shells(&self) -> Vec<Vec<usize>> {
        let mut faces_at: HashMap<usize, Vec<usize>> = HashMap::new();
        for (i, face) in self.faces.iter().enumerate() {
            face.loops
                .iter()
                .flatten()
                .for_each(|a| faces_at.entry(*a).or_default().push(i));
        }
        let mut seen = vec![false; self.faces.len()];
        let mut out: Vec<(f64, Vec<usize>)> = vec![];
        for start in 0..self.faces.len() {
            if std::mem::replace(&mut seen[start], true) {
                continue;
            }
            let mut shell = vec![start];
            let (mut at, mut right) = (0, f64::NEG_INFINITY);
            while at < shell.len() {
                for a in self.faces[shell[at]].loops.iter().flatten() {
                    right = right.max(self.points[*a].x);
                    for &next in &faces_at[a] {
                        if !std::mem::replace(&mut seen[next], true) {
                            shell.push(next);
                        }
                    }
                }
                at += 1;
            }
            out.push((right, shell));
        }
        out.sort_by(|a, b| b.0.total_cmp(&a.0));
        out.into_iter().map(|one| one.1).collect()
    }

    /// A body between two equal outlines, from height 0 up. The outline runs counterclockwise, and holes run
    /// clockwise. Face 0 is the bottom, 1 the top, and then comes one for each edge, those of the outline first
    pub fn prism(outlines: &[Vec<(f64, f64)>], height: f64) -> Self {
        let mut points = vec![];
        let (mut low, mut high, mut sides) = (vec![], vec![], vec![]);
        for outline in outlines {
            let (from, n) = (points.len(), outline.len());
            for (x, y) in outline {
                points.extend([
                    Point {
                        x: *x,
                        y: *y,
                        z: 0.0,
                    },
                    Point {
                        x: *x,
                        y: *y,
                        z: height,
                    },
                ]);
            }
            low.push((0..n).rev().map(|i| from + 2 * i).collect());
            high.push((0..n).map(|i| from + 2 * i + 1).collect());
            for i in 0..n {
                let (a, b) = (from + 2 * i, from + 2 * ((i + 1) % n));
                let way = points[b] - points[a];
                let normal = Point {
                    x: way.y,
                    y: -way.x,
                    z: 0.0,
                }
                .unit();
                sides.push(Face {
                    label: None,
                    normal,
                    loops: vec![vec![a, b, b + 1, a + 1]],
                });
            }
        }
        let up = Point::AXES[2];
        let mut faces = vec![
            Face {
                label: None,
                normal: -up,
                loops: low,
            },
            Face {
                label: None,
                normal: up,
                loops: high,
            },
        ];
        faces.extend(sides);
        Self { points, faces }
    }
    /// Gives faces the number of a hold or a load
    pub fn labeled(mut self, own: std::ops::Range<usize>, label: usize) -> Self {
        self.faces[own]
            .iter_mut()
            .for_each(|face| face.label = Some(label));
        self
    }
    /// The same body after a turn
    pub fn turned(mut self, turn: Turn) -> Self {
        self.points.iter_mut().for_each(|a| *a = turn.of(*a));
        self.faces
            .iter_mut()
            .for_each(|f| f.normal = turn.of(f.normal));
        self
    }
}

/// Points on an arc around the middle, both ends with it, in degrees
pub fn arc(radius: f64, from: f64, to: f64, pieces: usize) -> Vec<(f64, f64)> {
    let place = |i: usize| {
        let angle = (from + (to - from) * i as f64 / pieces as f64) * PI / 180.0;
        (radius * angle.cos(), radius * angle.sin())
    };
    (0..=pieces).map(place).collect()
}

/// A rectangle from the origin
pub fn rectangle(x: f64, y: f64) -> Vec<(f64, f64)> {
    vec![(0.0, 0.0), (x, 0.0), (x, y), (0.0, y)]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::point::point;

    fn top(wide: f64, deep: f64) -> Patch {
        let (at, up) = (point(10.0, 3.0, 4.0), Point::AXES[2]);
        Patch::Flat {
            at,
            facing: up,
            first: Point::AXES[0],
            wide,
            deep,
        }
    }

    #[test]
    fn a_patch_is_cut_out_of_its_face_and_the_body_stays() {
        let patch = top(5.0, 2.0);
        let s = Surface::cuboid(20.0, 6.0, 4.0).scored(&[patch]);
        assert!((s.volume() - 480.0).abs() < 1e-9);
        assert!((patch.area(&s) - 10.0).abs() < 1e-9);
        let body = s.facets(&[patch]).unwrap();
        assert_eq!(body.faces.len(), 7);
        assert!((body.volume() - 480.0).abs() < 1e-9);
        // a hold in the middle of a face has four sharp lines, and a load has none
        let count = |holds| {
            body.lines(holds)
                .unwrap()
                .sharp
                .iter()
                .filter(|yes| **yes)
                .count()
        };
        assert_eq!((count(1), count(0)), (4, 0));
    }
    #[test]
    fn an_inner_corner_is_sharp_and_a_facet_of_a_round_is_not() {
        let sharp = vec![
            (0.0, 0.0),
            (6.0, 0.0),
            (6.0, 3.0),
            (3.0, 3.0),
            (3.0, 6.0),
            (0.0, 6.0),
        ];
        let body = Facets::prism(&[sharp], 2.0);
        assert_eq!(
            body.lines(0)
                .unwrap()
                .sharp
                .iter()
                .filter(|yes| **yes)
                .count(),
            1
        );
        let mut round = vec![(0.0, 0.0), (6.0, 0.0), (6.0, 3.0)];
        round.extend(
            arc(2.0, 270.0, 180.0, 12)
                .iter()
                .map(|(x, y)| (5.0 + x, 5.0 + y)),
        );
        round.extend([(3.0, 6.0), (0.0, 6.0)]);
        let body = Facets::prism(&[round], 2.0);
        assert_eq!(
            body.lines(0)
                .unwrap()
                .sharp
                .iter()
                .filter(|yes| **yes)
                .count(),
            0
        );
    }
    #[test]
    fn a_place_without_surface_is_refused() {
        let s = Surface::cuboid(20.0, 6.0, 5.0);
        assert!(s.scored(&[top(5.0, 2.0)]).facets(&[top(5.0, 2.0)]).is_err());
    }
}
