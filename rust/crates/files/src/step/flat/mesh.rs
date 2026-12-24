//! The triangles of a body with their places as the file has them

use bloodcad_kernel::{Color, FaceNumber, PointId, Side, Solid, Surface, Table, Triangle, V3, v3};

use super::Flat;
use crate::step::text::PLACE_SCALE;

/// The triangles of a body with their places as the file has them
pub(super) struct FlatMesh {
    pub(super) points: Table<PointId, V3>,
    corners: Table<Side, PointId>,
    pub(super) pair: Table<Side, Side>,
    /// The plane that the solid knows for a triangle
    pub(super) known: Table<Triangle, Option<Flat>>,
    pub(super) colors: Table<Triangle, Option<Color>>,
}

/// A place as the file has it
pub(super) fn rounded(p: V3) -> V3 {
    let round = |x: f64| (x * PLACE_SCALE).round() / PLACE_SCALE;
    v3(round(p.x), round(p.y), round(p.z))
}

impl FlatMesh {
    pub(super) fn of(solid: &Solid, colors: &Table<FaceNumber, Option<Color>>) -> Self {
        let numbers = solid.face_numbers();
        let plane = |&f: &FaceNumber| match solid.surface(f) {
            Some(Surface::Flat { through, outward }) => Some(Flat {
                through,
                outward: outward.vector(),
            }),
            _ => None,
        };
        Self {
            points: solid.points().map(|&p| rounded(p)),
            corners: solid.corners().clone(),
            pair: solid.pair().clone(),
            known: numbers.map(plane),
            colors: numbers.map(|&f| colors[f]),
        }
    }

    /// The number of triangles
    pub(super) fn count(&self) -> usize {
        self.colors.len()
    }

    /// Every triangle in order
    pub(super) fn triangles(&self) -> impl ExactSizeIterator<Item = Triangle> + use<> {
        self.colors.ids()
    }

    /// The point that a side starts from
    pub(super) fn from(&self, h: Side) -> PointId {
        self.corners[h]
    }

    /// The point that a side leads to
    pub(super) fn to(&self, h: Side) -> PointId {
        self.corners[h.after()]
    }

    /// The triangle on the other side of an edge
    pub(super) fn across(&self, h: Side) -> Triangle {
        self.pair[h].triangle()
    }

    pub(super) fn triangle(&self, t: Triangle) -> [V3; 3] {
        t.sides().map(|h| self.points[self.corners[h]])
    }

    /// Twice the area along the direction that a triangle faces
    pub(super) fn normal(&self, t: Triangle) -> V3 {
        let [a, b, c] = self.triangle(t);
        (b - a).cross(c - a)
    }

    /// The least height of a triangle
    pub(super) fn height(&self, t: Triangle) -> f64 {
        let [a, b, c] = self.triangle(t);
        let longest = a.distance_to(b).max(b.distance_to(c)).max(c.distance_to(a));
        if longest > 0.0 {
            self.normal(t).len() / longest
        } else {
            0.0
        }
    }

    /// How far the corners of a triangle leave a plane
    pub(super) fn leaves(&self, t: Triangle, plane: Flat) -> f64 {
        self.triangle(t).into_iter().fold(0.0, |most, p| {
            most.max((p - plane.through).dot(plane.outward).abs())
        })
    }
}
