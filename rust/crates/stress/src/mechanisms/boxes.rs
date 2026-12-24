//! Boxes that are turned, and how far they are apart along the directions that can tell

use bloodcad_kernel::{Affine, V3, v3};

/// A box of `size` from the origin of its own frame, somewhere in space
#[derive(Clone, Copy, Debug)]
pub(super) struct Placed {
    pub(super) size: V3,
    pub(super) at: Affine,
}

impl Placed {
    /// Its three directions with half its size along each
    fn halves(&self) -> [(V3, f64); 3] {
        let Affine { x, y, z, .. } = self.at;
        [
            (x, self.size.x / 2.0),
            (y, self.size.y / 2.0),
            (z, self.size.z / 2.0),
        ]
    }

    fn middle(&self) -> V3 {
        self.at.point(self.size * 0.5)
    }

    /// Half of the room that it takes along a direction
    fn reach(&self, along: V3) -> f64 {
        self.halves()
            .iter()
            .map(|(d, half)| half * d.dot(along).abs())
            .sum()
    }

    /// The widest slab without either box between two of them, or below zero how deep they are in
    /// each other at the least
    ///
    /// Two convex shapes are apart exactly when a plane lies between them, and for boxes one of 15
    /// directions gives such a plane: the normals of the faces and what is square to an edge of
    /// each. The width is at most the distance
    pub(super) fn room_to(&self, other: &Self) -> f64 {
        let (own, others) = (self.halves(), other.halves());
        let faces = own.iter().chain(&others).map(|(d, _)| *d);
        let edges = own
            .iter()
            .flat_map(|(d, _)| others.iter().map(move |(e, _)| d.cross(*e)))
            // edges along each other have no direction between them, and the faces tell then
            .filter(|n| n.len() > 1e-6);
        let between = other.middle() - self.middle();
        faces
            .chain(edges)
            .map(|n| n.unit())
            .map(|n| n.dot(between).abs() - self.reach(n) - other.reach(n))
            .fold(f64::NEG_INFINITY, f64::max)
    }
}

/// The unit vectors, to go over the axes of a frame
pub(super) const AXES: [V3; 3] = [v3(1.0, 0.0, 0.0), v3(0.0, 1.0, 0.0), v3(0.0, 0.0, 1.0)];
