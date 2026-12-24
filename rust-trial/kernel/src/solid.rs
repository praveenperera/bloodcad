//! `cad/solid.blood`, without building from loose triangles

use crate::bounds::Bounds;
use crate::faces::Faces;
use crate::math::V3;

/// Why there is no solid
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ShapeError {
    /// All that is left is thinner than a speck
    Nothing,
    /// The surface would pass through itself
    Tangled,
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
