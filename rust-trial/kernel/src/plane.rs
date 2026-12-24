//! `cad/plane.blood` and `cad/affine.blood`

use crate::math::{ORIGIN, V2, V3, v2, v3};
use crate::solid::ShapeError;
use crate::surface::Axis;

/// A move in a sketch plane
#[derive(Clone, Copy, Debug)]
pub struct Affine2 {
    pub x: V2,
    pub y: V2,
    pub origin: V2,
}

impl Affine2 {
    pub fn shift(x: f64, y: f64) -> Affine2 {
        Affine2 { x: v2(1.0, 0.0), y: v2(0.0, 1.0), origin: v2(x, y) }
    }
    pub fn vector(&self, v: V2) -> V2 {
        self.x.times(v.x).plus(self.y.times(v.y))
    }
    pub fn point(&self, p: V2) -> V2 {
        self.vector(p).plus(self.origin)
    }
}

/// A move in space
#[derive(Clone, Copy, Debug)]
pub struct Affine {
    pub x: V3,
    pub y: V3,
    pub z: V3,
    pub origin: V3,
}

impl Affine {
    pub fn shift(by: V3) -> Affine {
        Affine { x: v3(1.0, 0.0, 0.0), y: v3(0.0, 1.0, 0.0), z: v3(0.0, 0.0, 1.0), origin: by }
    }
    pub fn onto(p: &Plane) -> Affine {
        Affine { x: p.x, y: p.y(), z: p.normal, origin: p.origin }
    }
    pub fn vector(&self, v: V3) -> V3 {
        self.x.times(v.x).plus(self.y.times(v.y)).plus(self.z.times(v.z))
    }
    pub fn point(&self, p: V3) -> V3 {
        self.vector(p).plus(self.origin)
    }
    pub fn flat(&self, p: V2) -> V3 {
        self.point(v3(p.x, p.y, 0.0))
    }
    pub fn mirrors(&self) -> bool {
        self.x.cross(self.y).dot(self.z) < 0.0
    }
    pub(crate) fn flattens(&self) -> bool {
        !(self.x.cross(self.y).dot(self.z).abs() > 1e-9 * self.x.len() * self.y.len() * self.z.len())
    }
    /// How much a move stretches across and along a direction, unless it leans or makes circles oval
    pub(crate) fn stretch_around(&self, direction: V3) -> Option<(f64, f64)> {
        let (x, y) = sides_of(direction);
        let (u, v, w) = (self.vector(x), self.vector(y), self.vector(direction));
        let leans = w.dot(u).abs().max(w.dot(v).abs()) > 1e-9 * w.len() * u.len();
        if leans || !span_circle(u, v) { None } else { Some((u.len(), w.len())) }
    }
    pub(crate) fn even_stretch(&self) -> Option<f64> {
        let (across, along) = self.stretch_around(v3(0.0, 0.0, 1.0))?;
        if (across - along).abs() <= 1e-9 * across { Some(across) } else { None }
    }
    pub(crate) fn most_stretch(&self) -> f64 {
        let mut sum = 0.0;
        for d in [v3(1.0, 0.0, 0.0), v3(0.0, 1.0, 0.0), v3(0.0, 0.0, 1.0)] {
            sum += self.vector(d).dot(self.vector(d));
        }
        self.even_stretch().unwrap_or(sum.sqrt())
    }
    pub(crate) fn axis(&self, a: Axis) -> Axis {
        Axis { through: self.point(a.through), direction: self.vector(a.direction).unit() }
    }
}

pub(crate) fn span_circle(u: V3, v: V3) -> bool {
    let (uu, vv) = (u.dot(u), v.dot(v));
    (uu - vv).abs() <= 1e-9 * uu && u.dot(v).abs() <= 1e-9 * uu
}

/// Two directions square to a unit vector and to each other
pub(crate) fn sides_of(n: V3) -> (V3, V3) {
    let far = if n.x.abs() <= n.y.abs() && n.x.abs() <= n.z.abs() {
        v3(1.0, 0.0, 0.0)
    } else if n.y.abs() <= n.z.abs() {
        v3(0.0, 1.0, 0.0)
    } else {
        v3(0.0, 0.0, 1.0)
    };
    let x = far.cross(n).unit();
    (x, n.cross(x))
}

/// A plane to draw on
#[derive(Clone, Copy, Debug)]
pub struct Plane {
    pub origin: V3,
    pub x: V3,
    pub normal: V3,
}

impl Plane {
    fn new(origin: V3, x: V3, normal: V3) -> Result<Plane, ShapeError> {
        if !origin.in_reach() {
            return Err(ShapeError::OutOfReach);
        }
        let along = x.minus(normal.times(x.dot(normal)));
        if along.len() < 1e-9 {
            return Err(ShapeError::ParallelAxes);
        }
        Ok(Plane { origin, x: along.unit(), normal })
    }
    /// The plane of x and y, which faces up
    pub fn xy() -> Result<Plane, ShapeError> {
        Plane::new(v3(0.0, 0.0, 1.0).times(0.0), v3(1.0, 0.0, 0.0), v3(0.0, 0.0, 1.0))
    }
    /// The plane of x and z, which faces towards negative y
    pub fn xz(offset: f64) -> Result<Plane, ShapeError> {
        let normal = ORIGIN.minus(v3(0.0, 1.0, 0.0));
        Plane::new(normal.times(offset), v3(1.0, 0.0, 0.0), normal)
    }
    pub fn y(&self) -> V3 {
        self.normal.cross(self.x)
    }
}
