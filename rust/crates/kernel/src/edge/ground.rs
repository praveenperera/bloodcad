//! What the work on edges asks about the surfaces beside them

use crate::plane::{Axis, Direction};
use crate::surface::Surface;
use crate::vector::{V3, v2};

impl Surface {
    /// Whether the surface is known and bends
    pub(super) fn is_round(self) -> bool {
        !matches!(self, Self::Flat { .. } | Self::Free | Self::Unknown { .. })
    }

    /// How far a point lies outside of the surface, negative in the material. `None` where nobody
    /// recorded it
    pub(super) fn height_over(self, p: V3) -> Option<f64> {
        let over = match self {
            Self::Turned { axis, curve, off } => {
                let at = axis.view(p);
                let place = v2(at.out, at.along);
                let near = curve.nearest(place);
                let heading = curve.heading(near.t);
                (place - near.at).dot(v2(heading.y, -heading.x)) - off
            }
            _ => self.round_gap(p)?.off,
        };
        Some(if self.is_hollow() { -over } else { over })
    }

    /// The axis that both surfaces run around, if the edge between them is a circle
    pub(super) fn common_axis(self, other: Self) -> Option<Axis> {
        [(self, other), (other, self)]
            .into_iter()
            .find_map(|(one, other)| {
                let axis = match (one, other) {
                    (
                        Self::Cylinder { axis, .. }
                        | Self::Cone { axis, .. }
                        | Self::Torus { axis, .. },
                        _,
                    ) => axis,
                    (Self::Sphere { center, .. }, Self::Flat { outward, .. }) => Axis {
                        through: center,
                        direction: outward,
                    },
                    _ => return None,
                };
                other.runs_around(axis).then_some(axis)
            })
    }

    /// Whether the surface looks the same all the way around an axis
    fn runs_around(self, axis: Axis) -> bool {
        let is_along = |d: Direction| d.vector().cross(axis.direction.vector()).len() < 1e-9;
        match self {
            Self::Flat { outward, .. } => is_along(outward),
            Self::Cylinder { axis: next, .. }
            | Self::Cone { axis: next, .. }
            | Self::Torus { axis: next, .. } => axis.is_along(next),
            Self::Sphere { center, .. } => axis.away(center).len() < crate::tolerance::LEVEL,
            _ => false,
        }
    }
}
