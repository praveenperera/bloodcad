//! What a part can measure at least and at most when a grid rounded some of its faces

use feruscad_kernel::{Affine, Bounds, Solid, V3, v3};
use feruscad_units::{Length, Volume};

use crate::part::Body;
use crate::place::Move;
use crate::point::Point3;

/// The sizes of a box around some bodies that the exact shape can have
#[derive(Clone, Copy, Debug)]
pub(crate) struct SizeRange {
    /// No side is shorter than this
    pub(crate) least: Point3,
    /// No side is longer than this
    pub(crate) most: Point3,
}

/// Two boxes around a solid whose faces may be off by the error of a grid
#[derive(Clone, Copy, Debug)]
pub(crate) struct Reach {
    /// The surface surely gets as far as this on every side. Without a size, low is above high
    pub(crate) least: Bounds,
    /// The surface gets no farther than this
    pub(crate) most: Bounds,
}

impl Reach {
    /// Of a solid after a move. Every corner may be off by the error of its own face, so an exact
    /// face at the end counts as it is
    pub(crate) fn of(solid: &Solid, map: Affine) -> Self {
        let mut reach = Self::NONE;
        for (triangle, &face) in solid.places().zip(solid.face_numbers()) {
            let error = solid.grid_error(face);
            let error = v3(error, error, error);
            for p in triangle.map(|p| map.point(p)) {
                reach = reach.join(Self {
                    least: Bounds {
                        low: p + error,
                        high: p - error,
                    },
                    most: Bounds {
                        low: p - error,
                        high: p + error,
                    },
                });
            }
        }
        reach
    }

    /// Around nothing, to add others to
    pub(crate) const NONE: Self = Self {
        least: Bounds::NONE,
        most: Bounds::NONE,
    };

    pub(crate) fn join(self, more: Self) -> Self {
        Self {
            least: self.least.join(more.least),
            most: self.most.join(more.most),
        }
    }
}

impl SizeRange {
    /// Of some bodies after a turn
    pub(crate) fn of(bodies: &[Body], turn: Move) -> Self {
        let mut reach = Reach::NONE;
        for body in bodies {
            reach = reach.join(Reach::of(body.solid().kernel(), turn.0));
        }
        let size = |b: Bounds| {
            let V3 { x, y, z } = b.size();
            let [x, y, z] = [x, y, z].map(|side| Length::mm(side.max(0.0)));
            Point3::new(x, y, z)
        };
        Self {
            least: size(reach.least),
            most: size(reach.most),
        }
    }
}

/// How far the volume of some bodies may be off, as every face can move by its own error
///
/// This leaves out what the edges between moved faces add. The error of a face is more than twice
/// what the stress runs ever found, which leaves room for that
pub(crate) fn volume_error(bodies: &[Body]) -> Volume {
    let of_body = |body: &Body| -> f64 {
        let s = body.solid().kernel();
        s.places()
            .zip(s.face_numbers())
            .map(|([a, b, c], &face)| (b - a).cross(c - a).len() / 2.0 * s.grid_error(face))
            .sum()
    };
    Volume::mm3(bodies.iter().map(of_body).sum())
}
