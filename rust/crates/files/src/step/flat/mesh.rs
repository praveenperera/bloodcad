//! The triangles of a body with their places as the file has them

use bloodcad_kernel::{Color, FaceNumber, PointId, Side, Solid, Surface, Table, Triangle, V3, v3};

use super::Flat;
use crate::step::text::PLACE_SCALE;

/// The triangles of a body with their places as the file has them
pub(in crate::step) struct FlatMesh {
    pub(in crate::step) points: Table<PointId, V3>,
    corners: Table<Side, PointId>,
    pub(in crate::step) pair: Table<Side, Side>,
    /// The plane that the solid knows for a triangle
    pub(in crate::step) known: Table<Triangle, Option<Flat>>,
    pub(in crate::step) colors: Table<Triangle, Option<Color>>,
}

/// A place as the file has it
pub(in crate::step) fn rounded(p: V3) -> V3 {
    let round = |x: f64| (x * PLACE_SCALE).round() / PLACE_SCALE;
    v3(round(p.x), round(p.y), round(p.z))
}

impl FlatMesh {
    pub(in crate::step) fn of(solid: &Solid, colors: &Table<FaceNumber, Option<Color>>) -> Self {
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

    /// The same triangles between other places
    pub(in crate::step) fn with_places(&self, points: Table<PointId, V3>) -> Self {
        Self {
            points,
            corners: self.corners.clone(),
            pair: self.pair.clone(),
            known: self.known.clone(),
            colors: self.colors.clone(),
        }
    }

    /// The number of triangles
    pub(in crate::step) fn count(&self) -> usize {
        self.colors.len()
    }

    /// Every triangle in order
    pub(in crate::step) fn triangles(&self) -> impl ExactSizeIterator<Item = Triangle> + use<> {
        self.colors.ids()
    }

    /// The point that a side starts from
    pub(in crate::step) fn from(&self, h: Side) -> PointId {
        self.corners[h]
    }

    /// The point that a side leads to
    pub(in crate::step) fn to(&self, h: Side) -> PointId {
        self.corners[h.after()]
    }

    /// The triangle on the other side of an edge
    pub(in crate::step) fn across(&self, h: Side) -> Triangle {
        self.pair[h].triangle()
    }

    pub(in crate::step) fn triangle(&self, t: Triangle) -> [V3; 3] {
        t.sides().map(|h| self.points[self.corners[h]])
    }

    /// Twice the area along the direction that a triangle faces
    pub(in crate::step) fn normal(&self, t: Triangle) -> V3 {
        let [a, b, c] = self.triangle(t);
        (b - a).cross(c - a)
    }

    /// The least height of a triangle
    pub(in crate::step) fn height(&self, t: Triangle) -> f64 {
        let [a, b, c] = self.triangle(t);
        let longest = a.distance_to(b).max(b.distance_to(c)).max(c.distance_to(a));
        if longest > 0.0 {
            self.normal(t).len() / longest
        } else {
            0.0
        }
    }

    /// How far the corners of a triangle leave a plane
    pub(in crate::step) fn leaves(&self, t: Triangle, plane: Flat) -> f64 {
        self.triangle(t).into_iter().fold(0.0, |most, p| {
            most.max((p - plane.through).dot(plane.outward).abs())
        })
    }
}
