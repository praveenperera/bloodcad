//! `cad/solid.blood`, with the parts of `import.blood` and `printing.blood` that take solids apart

use crate::bounds::Bounds;
use crate::clean::packed;
use crate::faces::{FaceNumber, Faces, SMOOTH, rounding_of};
use crate::fault::Fault;
use crate::math::{V3, atan2};
use crate::pieces::{Pieces, solid_angle};
use crate::plane::Affine;
use crate::tangle::{DEEP, facet_of};
use crate::tolerance::{JOIN, LEVEL, MOST_TRIANGLES};
use crate::tree::BoxTree;
use std::collections::HashMap;
use std::f64::consts::PI;

/// Why there is no solid
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ShapeError {
    /// All that is left is thinner than a speck
    Nothing,
    /// The surface would pass through itself
    Tangled,
    OutOfReach,
    Degenerate,
    TooFine,
    TooManyPoints,
    Singular,
    ParallelAxes,
    StraightArc,
    SelfCrossing,
    StrayHole,
    Mismatch,
    Folded,
    StrayCorner,
    Open,
    InsideOut,
    WrongSolid,
}

/// A closed surface of flat triangles that face outward
#[derive(Clone, Debug)]
pub struct Solid {
    pub(crate) points: Vec<V3>,
    pub(crate) corners: Vec<usize>,
    pub(crate) pair: Vec<usize>,
    pub(crate) faces: Faces,
    pub(crate) at_rest: bool,
}

/// The next side of the same triangle
#[inline]
pub fn after(h: usize) -> usize {
    if h % 3 == 2 { h - 2 } else { h + 1 }
}

/// The side before in the same triangle
#[inline]
pub fn before(h: usize) -> usize {
    if h.is_multiple_of(3) { h + 2 } else { h - 1 }
}

impl Solid {
    /// Numbers the points so that each belongs to a single fan of triangles
    pub fn from_sides(points: &[V3], corners: &[usize], pair: Vec<usize>, faces: Faces) -> Solid {
        Solid::from_open_sides(points, corners, pair, Some(faces))
    }

    fn from_open_sides(points: &[V3], corners: &[usize], pair: Vec<usize>, faces: Option<Faces>) -> Solid {
        let none = corners.len();
        let mut fresh = vec![none; corners.len()];
        let mut kept = Vec::with_capacity(points.len());
        for h in 0..corners.len() {
            if fresh[h] != none {
                continue;
            }
            let id = kept.len();
            kept.push(points[corners[h]]);
            let mut k = h;
            loop {
                fresh[k] = id;
                k = after(pair[k]);
                if k == h {
                    break;
                }
            }
        }
        let faces = faces.unwrap_or_else(|| Faces::by_angle(&kept, &fresh, &pair, SMOOTH, rounding_of(&kept)));
        assert!(faces.of.len() * 3 == fresh.len());
        Solid { points: kept, corners: fresh, pair, faces, at_rest: false }
    }

    /// The same solid with a word on whether a Boolean cleaned it already, as a file of a trusted source has it
    pub fn with_rest(self, at_rest: bool) -> Solid {
        Solid { at_rest, ..self }
    }

    /// The corner points of the triangles
    pub fn points(&self) -> &[V3] {
        &self.points
    }
    /// Three point numbers per triangle, counterclockwise from outside
    pub fn corners(&self) -> &[usize] {
        &self.corners
    }
    /// For each side the same edge seen from the neighboring triangle
    pub fn pairs(&self) -> &[usize] {
        &self.pair
    }
    /// The model faces
    pub fn faces(&self) -> &Faces {
        &self.faces
    }
    /// Whether a Boolean cleaned this very surface and found nothing more to do
    pub fn is_at_rest(&self) -> bool {
        self.at_rest
    }
    /// How many face numbers the solid has given out
    pub fn face_count(&self) -> usize {
        self.faces.surfaces.len()
    }
    /// Number of triangles
    pub fn triangle_count(&self) -> usize {
        self.corners.len() / 3
    }

    #[inline]
    pub(crate) fn corner(&self, h: usize) -> V3 {
        self.points[self.corners[h]]
    }
    #[inline]
    pub(crate) fn triangle(&self, t: usize) -> [V3; 3] {
        [self.corner(3 * t), self.corner(3 * t + 1), self.corner(3 * t + 2)]
    }
    /// Twice the area as a vector along the outward normal
    #[inline]
    pub(crate) fn normal(&self, t: usize) -> V3 {
        let a = self.corner(3 * t);
        self.corner(3 * t + 1).minus(a).cross(self.corner(3 * t + 2).minus(a))
    }
    /// Whether side `h` is the one that stands for its edge
    #[inline]
    pub(crate) fn leads(&self, h: usize) -> bool {
        self.corners[h] < self.corners[self.pair[h]]
    }
    pub(crate) fn side_length(&self, h: usize) -> f64 {
        self.corner(after(h)).minus(self.corner(h)).len()
    }

    /// The box along the axes that holds the solid without gaps
    pub fn bounds(&self) -> Bounds {
        Bounds::of(&self.points)
    }

    /// Enclosed volume in mm3
    pub fn volume(&self) -> f64 {
        let o = self.points[0];
        let mut six = 0.0;
        for t in 0..self.triangle_count() {
            let a = self.corner(3 * t).minus(o);
            let b = self.corner(3 * t + 1).minus(o);
            let c = self.corner(3 * t + 2).minus(o);
            six += a.dot(b.cross(c));
        }
        six / 6.0
    }

    pub(crate) fn shells(&self) -> (Vec<usize>, usize) {
        shells_of(&self.pair)
    }

    /// A solid from loose triangles that share their points. Without faces the angles between them decide
    pub fn from_triangles(points: Vec<V3>, corners: Vec<usize>, faces: Option<Faces>) -> Result<Solid, ShapeError> {
        if corners.len() < 12 || !corners.len().is_multiple_of(3) {
            return Err(ShapeError::Degenerate);
        }
        if points.iter().any(|p| !p.in_reach()) {
            return Err(ShapeError::OutOfReach);
        }
        let n = points.len();
        if corners.iter().any(|&c| c >= n) {
            return Err(ShapeError::StrayCorner);
        }
        let mut open: HashMap<usize, usize> = HashMap::with_capacity(corners.len());
        for h in 0..corners.len() {
            let from = corners[h];
            let to = corners[after(h)];
            if from == to {
                return Err(ShapeError::Degenerate);
            }
            if open.contains_key(&(from * n + to)) {
                return Err(ShapeError::Open);
            }
            open.insert(from * n + to, h);
        }
        let mut pair = Vec::with_capacity(corners.len());
        for h in 0..corners.len() {
            pair.push(*open.get(&(corners[after(h)] * n + corners[h])).ok_or(ShapeError::Open)?);
        }
        let s = Solid::from_open_sides(&points, &corners, pair, faces);
        if s.has_outside_out() { Ok(s) } else { Err(ShapeError::InsideOut) }
    }

    fn has_outside_out(&self) -> bool {
        let (shell, count) = self.shells();
        if count == 1 {
            return self.volume() > 0.0;
        }
        let mut members: Vec<Vec<usize>> = vec![vec![]; count];
        for (t, &n) in shell.iter().enumerate() {
            members[n].push(t);
        }
        let boxes: Vec<Bounds> = members
            .iter()
            .map(|m| m.iter().fold(Bounds::of(&self.triangle(m[0])), |b, &t| b.join(Bounds::of(&self.triangle(t)))))
            .collect();
        for (i, own) in members.iter().enumerate() {
            let o = self.corner(3 * own[0]);
            let mut six = 0.0;
            for &t in own {
                let p = self.triangle(t);
                six += p[0].minus(o).dot(p[1].minus(o).cross(p[2].minus(o)));
            }
            if six == 0.0 {
                return false;
            }
            let wanted: i64 = if six > 0.0 { 0 } else { 1 };
            let tries = own.len().min(64);
            let mut agrees = false;
            for k in 0..tries {
                let t = own[k * own.len() / tries];
                let p = self.triangle(t);
                for depth in [LEVEL, JOIN] {
                    let spot = p[0].plus(p[1]).plus(p[2]).times(1.0 / 3.0).minus(self.normal(t).unit().times(depth));
                    let mut around: i64 = 0;
                    for j in 0..count {
                        if j == i || !boxes[j].touches(&Bounds::of(&[spot])) {
                            continue;
                        }
                        let sum = members[j].iter().fold(0.0, |sum, &f| sum + solid_angle(self.triangle(f), spot));
                        around += (sum / (4.0 * PI)).round() as i64;
                    }
                    agrees |= around == wanted;
                }
                if agrees {
                    break;
                }
            }
            if !agrees {
                return false;
            }
        }
        true
    }

    /// The solid after a move, which may stretch and mirror. Names that a Boolean split are not ported
    pub fn moved(&self, m: &Affine) -> Result<Solid, Fault> {
        let points: Vec<V3> = self.points.iter().map(|&p| m.point(p)).collect();
        if points.iter().any(|p| !p.in_reach()) {
            return Err(ShapeError::OutOfReach.into());
        }
        if m.flattens() {
            return Err(ShapeError::Singular.into());
        }
        for h in 0..self.corners.len() {
            if points[self.corners[h]].minus(points[self.corners[after(h)]]).len() == 0.0 {
                return Err(ShapeError::Singular.into());
            }
        }
        if !self.faces.names.is_empty() {
            return Err(Fault::NotPorted("names of faces in a move"));
        }
        if m.mirrors() {
            return Err(Fault::NotPorted("mirrored solids"));
        }
        let faces = Faces { surfaces: self.faces.surfaces.iter().map(|f| f.moved(m)).collect(), ..self.faces.clone() };
        let result = Solid { points, corners: self.corners.clone(), pair: self.pair.clone(), faces, at_rest: false };
        if result.volume() <= 0.0 { Err(ShapeError::Singular.into()) } else { Ok(result) }
    }

    /// A box around each triangle, grown by the same length everywhere
    pub(crate) fn tree(&self, grow: f64) -> BoxTree {
        BoxTree::new((0..self.triangle_count()).map(|t| Bounds::of(&self.triangle(t)).grown(grow)).collect())
    }

    pub(crate) fn body_part(&self, keep: &[bool]) -> Solid {
        let gone: Vec<bool> = keep.iter().map(|k| !k).collect();
        packed(&self.points, &self.corners, &self.pair, &self.faces, &gone)
    }

    /// The separate bodies, each with the cavities inside of it
    pub fn bodies(&self) -> Vec<Solid> {
        let (shell, count) = self.shells();
        if count == 1 {
            return vec![self.clone()];
        }
        let facets: Vec<_> = (0..self.triangle_count()).map(|t| facet_of(self.triangle(t), DEEP)).collect();
        let mut pieces = Pieces::new(&facets, &self.pair, &shell, count);
        let owner: Vec<usize> = (0..count).map(|i| pieces.home(i).unwrap_or(i)).collect();
        (0..count)
            .filter(|&i| owner[i] == i)
            .map(|i| self.body_part(&shell.iter().map(|&t| owner[t] == i).collect::<Vec<bool>>()))
            .collect()
    }

    /// Solids that share no point, as one
    pub fn side_by_side(parts: &[Solid]) -> Result<Solid, ShapeError> {
        if parts.iter().map(Solid::triangle_count).sum::<usize>() > MOST_TRIANGLES {
            return Err(ShapeError::TooFine);
        }
        let mut points: Vec<V3> = vec![];
        let mut corners = vec![];
        let mut pair = vec![];
        let mut faces = Faces { of: vec![], surfaces: vec![], names: vec![], sides: None };
        for p in parts {
            let (first_point, first_side, first_face) = (points.len(), corners.len(), faces.surfaces.len());
            points.extend(&p.points);
            corners.extend(p.corners.iter().map(|c| first_point + c));
            pair.extend(p.pair.iter().map(|h| first_side + h));
            faces.of.extend(p.faces.of.iter().map(|f| FaceNumber { index: first_face + f.index }));
            faces.surfaces.extend(&p.faces.surfaces);
            faces.names.append(&mut p.faces.names_behind(first_face));
        }
        if let [only] = parts {
            faces.sides = only.faces.sides;
        }
        Ok(Solid::from_sides(&points, &corners, pair, faces))
    }
}

/// The angle between two directions
pub(crate) fn angle_between(a: V3, b: V3) -> f64 {
    atan2(a.cross(b).len(), a.dot(b))
}

fn lowest(lower: &mut [usize], t: usize) -> usize {
    let mut k = t;
    while lower[k] != k {
        lower[k] = lower[lower[k]];
        k = lower[k];
    }
    k
}

/// Number of each triangle's connected surface, and how many there are
pub(crate) fn shells_of(pair: &[usize]) -> (Vec<usize>, usize) {
    let mut lower: Vec<usize> = (0..pair.len() / 3).collect();
    for (h, &other) in pair.iter().enumerate() {
        if other >= h {
            continue;
        }
        let (a, b) = (lowest(&mut lower, h / 3), lowest(&mut lower, other / 3));
        if a < b {
            lower[b] = a;
        } else {
            lower[a] = b;
        }
    }
    let mut count = 0;
    for t in 0..lower.len() {
        if lower[t] == t {
            lower[t] = count;
            count += 1;
        } else {
            lower[t] = lower[lower[t]];
        }
    }
    (lower, count)
}
