//! A surface as seen from places beside it: how far they are, and which way is out of the material

use crate::plane::{Axis, Direction};
use crate::surface::Surface;
use crate::trig::{cos, sin, sin_cos_degrees};
use crate::vector::{ORIGIN, V2, V3, v2};

/// The part of a vector that is square to a direction
pub(crate) fn squared(v: V3, along: V3) -> V3 {
    v - along * v.dot(along)
}

impl V2 {
    /// The direction to the right, away from the material of an outline
    pub(crate) fn on_right(self) -> Self {
        v2(self.y, -self.x)
    }
}

impl Axis {
    /// The distance of a point from the axis, and its place along it
    pub(crate) fn seen(self, p: V3) -> V2 {
        let arm = p - self.through;
        let along = arm.dot(self.direction.vector());
        v2((arm - self.direction.vector() * along).len(), along)
    }

    /// The way from the nearest point of the axis to a point
    pub(crate) fn way_to(self, p: V3) -> V3 {
        squared(p - self.through, self.direction.vector())
    }
}

impl Surface {
    /// Whether the surface is known and bends
    pub(crate) fn is_round(self) -> bool {
        !matches!(self, Self::Flat { .. } | Self::Free | Self::Unknown { .. })
    }

    /// The direction out of the material on the surface beside a point, unless the surface is not
    /// known
    pub(crate) fn outward_beside(self, p: V3) -> Option<V3> {
        let (out, is_hollow) = match self {
            Self::Flat { outward, .. } => (outward.vector(), false),
            Self::Cylinder { axis, hollow, .. } => (axis.way_to(p), hollow),
            Self::Cone {
                axis,
                degrees,
                hollow,
            } => {
                let angle = degrees * std::f64::consts::PI / 180.0;
                let from = axis.way_to(p);
                // the tip points in no direction of its own
                if from.len() < 1e-9 {
                    return None;
                }
                let along = axis.direction.vector() * sin(angle);
                (from.unit() * cos(angle) - along, hollow)
            }
            Self::Sphere { center, hollow, .. } => (p - center, hollow),
            Self::Torus {
                axis,
                ring_radius,
                hollow,
                ..
            } => {
                let from = p - axis.through;
                (from - axis.way_to(p).unit() * ring_radius, hollow)
            }
            Self::Turned { axis, curve, .. } => {
                let place = axis.seen(p);
                let out = curve.heading(curve.nearest(place).t).on_right();
                let is_on_axis = place.x < 1e-9;
                // on the axis itself all ways lead away from it
                if is_on_axis && out.x.abs() > 1e-6 {
                    return None;
                }
                let away = if is_on_axis {
                    ORIGIN
                } else {
                    axis.way_to(p).unit() * out.x
                };
                (axis.direction.vector() * out.y + away, false)
            }
            Self::Free | Self::Unknown { .. } => return None,
        };
        (out.len() >= 1e-9).then(|| out.unit() * if is_hollow { -1.0 } else { 1.0 })
    }

    /// How far a point lies outside of the surface, negative in the material. `None` where nobody
    /// recorded it
    pub(crate) fn height_over(self, p: V3) -> Option<f64> {
        let (over, is_hollow) = match self {
            Self::Flat { through, outward } => ((p - through).dot(outward.vector()), false),
            Self::Cylinder {
                axis,
                radius,
                hollow,
            } => (axis.way_to(p).len() - radius, hollow),
            Self::Cone {
                axis,
                degrees,
                hollow,
            } => {
                let from = p - axis.through;
                let (up, along) = sin_cos_degrees(degrees);
                let out = axis.way_to(p).len();
                (out * along - from.dot(axis.direction.vector()) * up, hollow)
            }
            Self::Sphere {
                center,
                radius,
                hollow,
            } => ((p - center).len() - radius, hollow),
            Self::Torus {
                axis,
                ring_radius,
                tube_radius,
                hollow,
            } => {
                let from = p - axis.through;
                let tube = from - axis.way_to(p).unit() * ring_radius;
                (tube.len() - tube_radius, hollow)
            }
            Self::Turned { axis, curve, off } => {
                let place = axis.seen(p);
                let near = curve.nearest(place);
                let out = curve.heading(near.t).on_right();
                ((place - near.at).dot(out) - off, false)
            }
            Self::Free | Self::Unknown { .. } => return None,
        };
        Some(if is_hollow { -over } else { over })
    }

    /// The axis that both surfaces run around, if the edge between them is a circle
    pub(crate) fn common_axis(self, other: Self) -> Option<Axis> {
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
            Self::Sphere { center, .. } => axis.way_to(center).len() < crate::tolerance::LEVEL,
            _ => false,
        }
    }
}
