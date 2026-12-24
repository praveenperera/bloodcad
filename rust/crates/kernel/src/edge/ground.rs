//! What the work on edges asks about the surfaces beside them

use crate::plane::{Axis, Direction};
use crate::surface::Surface;

impl Surface {
    /// Whether the surface is known and bends
    pub(super) fn is_round(self) -> bool {
        !matches!(self, Self::Flat { .. } | Self::Free | Self::Unknown { .. })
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
