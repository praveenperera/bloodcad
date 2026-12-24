//! How a place lies beside a surface: how far off, and which way leads out of the material

use std::f64::consts::PI;

use super::Surface;
use crate::plane::{Axis, Direction};
use crate::trig::{cos, sin, sin_cos_degrees};
use crate::vector::{ORIGIN, V3, v2};

/// A place seen from an axis
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct AxisView {
    /// How far it is from the axis
    pub(crate) out: f64,
    /// How far along the axis it is
    pub(crate) along: f64,
    /// The way from the axis to it, of length one. Some way on the axis itself
    pub(crate) way: V3,
}

impl Axis {
    pub(crate) fn view(self, p: V3) -> AxisView {
        let d = p - self.through;
        let along = d.dot(self.direction.vector());
        let side = d - self.direction.vector() * along;
        let out = side.len();
        let way = if out > 0.0 {
            side * (1.0 / out)
        } else {
            self.direction.sides().0
        };
        AxisView { out, along, way }
    }

    /// The point where a place lies in the plane through the axis' own point, at a right angle to the
    /// axis
    pub(crate) fn leveled(self, p: V3) -> V3 {
        let way = self.direction.vector();
        p - way * (p - self.through).dot(way)
    }

    /// Whether two axes are one line, to within `within` mm and a ten thousandth of a radian
    pub(crate) fn is_near(self, b: Self, within: f64) -> bool {
        let way = self.direction.vector();
        way.cross(b.direction.vector()).len() <= 1e-4
            && (b.through - self.through).cross(way).len() <= within
    }

    /// The way from the axis to a place, at a right angle to the axis
    pub(crate) fn away(self, p: V3) -> V3 {
        squared(p - self.through, self.direction.vector())
    }
}

impl Direction {
    /// The one of this direction and its opposite whose main part is above zero, z first
    pub(crate) fn upward(self) -> Self {
        let V3 { x, y, z } = self.vector();
        // the last digits do not decide between two axes at 45 degrees
        let most = x.abs().max(y.abs()).max(z.abs()) - 1e-3;
        let main = if z.abs() >= most {
            z
        } else if y.abs() >= most {
            y
        } else {
            x
        };
        if main < 0.0 { self.reversed() } else { self }
    }
}

/// The part of a vector at a right angle to a direction
pub(crate) fn squared(v: V3, along: V3) -> V3 {
    v - along * v.dot(along)
}

/// How far a place is from a round surface
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct RoundGap {
    /// The distance, below zero on the side that the surface curls around
    pub(crate) off: f64,
    /// The direction in which it grows fastest
    pub(crate) way: V3,
}

impl Surface {
    /// How far a point lies from a flat or round surface. `None` for a surface without a formula
    ///
    /// The distance and its way point away from the side that the surface curls around, whichever
    /// side the material is on
    pub(crate) fn round_gap(self, p: V3) -> Option<RoundGap> {
        let (off, way) = match self {
            Self::Cylinder { axis, radius, .. } => {
                let at = axis.view(p);
                (at.out - radius, at.way)
            }
            Self::Cone { axis, degrees, .. } => {
                let at = axis.view(p);
                let (sin, cos) = sin_cos_degrees(degrees);
                (
                    at.out * cos - at.along * sin,
                    at.way * cos - axis.direction.vector() * sin,
                )
            }
            Self::Sphere { center, radius, .. } => {
                let d = p - center;
                (d.len() - radius, d.unit())
            }
            Self::Torus {
                axis,
                ring_radius,
                tube_radius,
                ..
            } => {
                let at = axis.view(p);
                let d = at.way * (at.out - ring_radius) + axis.direction.vector() * at.along;
                (d.len() - tube_radius, d.unit())
            }
            Self::Flat { through, outward } => {
                ((p - through).dot(outward.vector()), outward.vector())
            }
            Self::Turned { .. } | Self::Free | Self::Unknown { .. } => return None,
        };
        Some(RoundGap { off, way })
    }

    /// How far a point lies out of the material, negative in it. `None` where nobody knows the surface
    pub(crate) fn height_over(self, p: V3) -> Option<f64> {
        let (over, hollow) = match self {
            Self::Flat { through, outward } => ((p - through).dot(outward.vector()), false),
            Self::Cylinder {
                axis,
                radius,
                hollow,
            } => (axis.away(p).len() - radius, hollow),
            Self::Cone {
                axis,
                degrees,
                hollow,
            } => {
                let (up, along) = sin_cos_degrees(degrees);
                let deep = (p - axis.through).dot(axis.direction.vector());
                (axis.away(p).len() * along - deep * up, hollow)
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
                let ring = axis.away(p).unit() * ring_radius;
                ((p - axis.through - ring).len() - tube_radius, hollow)
            }
            Self::Turned { axis, curve, off } => {
                let at = axis.view(p);
                let place = v2(at.out, at.along);
                let near = curve.nearest(place);
                let heading = curve.heading(near.t);
                (
                    (place - near.at).dot(v2(heading.y, -heading.x)) - off,
                    false,
                )
            }
            Self::Free | Self::Unknown { .. } => return None,
        };
        Some(if hollow { -over } else { over })
    }

    /// Whether a point lies on the surface to within `slack`. Never on one without a formula
    pub(crate) fn passes(self, p: V3, slack: f64) -> bool {
        self.round_gap(p).is_some_and(|gap| gap.off.abs() <= slack)
    }

    /// The direction out of the material on the surface beside a point. `None` where nobody knows
    /// the surface, and where it has no direction, such as at the tip of a cone
    pub(crate) fn outward_beside(self, p: V3) -> Option<Direction> {
        let (out, hollow) = match self {
            Self::Flat { outward, .. } => (outward.vector(), false),
            Self::Cylinder { axis, hollow, .. } => (axis.away(p), hollow),
            Self::Cone {
                axis,
                degrees,
                hollow,
            } => {
                let angle = degrees * PI / 180.0;
                let from = axis.away(p);
                if from.len() < 1e-9 {
                    return None;
                }
                (
                    from.unit() * cos(angle) - axis.direction.vector() * sin(angle),
                    hollow,
                )
            }
            Self::Sphere { center, hollow, .. } => (p - center, hollow),
            Self::Torus {
                axis,
                ring_radius,
                hollow,
                ..
            } => (
                (p - axis.through) - axis.away(p).unit() * ring_radius,
                hollow,
            ),
            Self::Turned { axis, curve, .. } => {
                let at = axis.view(p);
                let place = v2(at.out, at.along);
                let heading = curve.heading(curve.nearest(place).t);
                let out = v2(heading.y, -heading.x);
                let is_on_axis = place.x < 1e-9;
                // on the axis itself all ways lead away from it
                if is_on_axis && out.x.abs() > 1e-6 {
                    return None;
                }
                let across = if is_on_axis {
                    ORIGIN
                } else {
                    axis.away(p).unit() * out.x
                };
                (axis.direction.vector() * out.y + across, false)
            }
            Self::Free | Self::Unknown { .. } => return None,
        };
        (out.len() >= 1e-9)
            .then(|| Direction::of_unit(out.unit() * if hollow { -1.0 } else { 1.0 }))
    }

    /// Whether the material lies around it, as in a hole. Never for a flat one or one without a
    /// formula
    pub(crate) fn is_hollow(self) -> bool {
        match self {
            Self::Cylinder { hollow, .. }
            | Self::Cone { hollow, .. }
            | Self::Sphere { hollow, .. }
            | Self::Torus { hollow, .. } => hollow,
            Self::Flat { .. } | Self::Turned { .. } | Self::Free | Self::Unknown { .. } => false,
        }
    }

    /// Whether nothing but the triangles tells where it is
    pub(crate) fn is_free(self) -> bool {
        matches!(self, Self::Free | Self::Unknown { .. })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::curve::Curve;
    use crate::vector::v3;

    const UP: Axis = Axis {
        through: v3(1.0, 0.0, 0.0),
        direction: Direction::Z,
    };

    fn gap(s: Surface, p: V3) -> (f64, V3) {
        let g = s.round_gap(p).unwrap();
        (g.off, g.way)
    }

    #[test]
    fn a_place_beside_a_round_surface_has_a_distance_and_a_way_out() {
        let hole = Surface::Cylinder {
            axis: UP,
            radius: 2.0,
            hollow: true,
        };
        let p = v3(6.0, 0.0, 9.0);
        // the distance grows away from the axis, and the way out of the material leads to it
        assert_eq!(gap(hole, p), (3.0, v3(1.0, 0.0, 0.0)));
        assert_eq!(
            hole.outward_beside(p).unwrap().vector(),
            v3(-1.0, -0.0, -0.0)
        );
        let ring = Surface::Torus {
            axis: UP,
            ring_radius: 5.0,
            tube_radius: 1.0,
            hollow: false,
        };
        assert_eq!(gap(ring, v3(6.0, 0.0, 4.0)), (3.0, v3(0.0, 0.0, 1.0)));
        let ball = Surface::Sphere {
            center: ORIGIN,
            radius: 1.0,
            hollow: false,
        };
        assert_eq!(gap(ball, v3(0.0, 0.5, 0.0)), (-0.5, v3(0.0, 1.0, 0.0)));
        let off = |p| ball.round_gap(p).unwrap().off;
        assert!(off(v3(0.0, 1.0, 0.0)).abs() <= 1e-9);
        assert!(off(p).abs() > 1e-9);
    }

    #[test]
    fn a_cone_leans_and_its_tip_has_no_way_out() {
        let cone = Surface::Cone {
            axis: UP,
            degrees: 45.0,
            hollow: false,
        };
        let out = cone.outward_beside(v3(4.0, 0.0, 3.0)).unwrap().vector();
        let half = 0.5f64.sqrt();
        assert!((out - v3(half, 0.0, -half)).len() < 1e-15, "{out:?}");
        assert!(gap(cone, v3(4.0, 0.0, 3.0)).0.abs() < 1e-15);
        assert_eq!(cone.outward_beside(UP.through), None);
        assert_eq!(
            Surface::Sphere {
                center: ORIGIN,
                radius: 1.0,
                hollow: false
            }
            .outward_beside(ORIGIN),
            None
        );
    }

    #[test]
    fn a_turned_wall_leans_as_its_curve_and_free_ones_do_not_say() {
        let vase = Surface::Turned {
            axis: UP,
            curve: Curve::Line {
                from: v2(3.0, 0.0),
                to: v2(5.0, 2.0),
            },
            off: 0.0,
        };
        let out = vase.outward_beside(v3(5.0, 0.0, 1.0)).unwrap().vector();
        let half = 0.5f64.sqrt();
        assert!((out - v3(half, 0.0, -half)).len() < 1e-15, "{out:?}");
        assert_eq!(vase.round_gap(ORIGIN), None);
        assert_eq!(Surface::Free.outward_beside(ORIGIN), None);
        assert_eq!(Surface::Free.round_gap(ORIGIN), None);
    }
}
