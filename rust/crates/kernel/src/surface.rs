//! The exact shape behind the triangles of a face

pub(crate) mod beside;

use std::f64::consts::PI;

use crate::affine::{Affine, Affine2};
use crate::curve::Curve;
use crate::plane::{Axis, Direction};
use crate::tolerance::{LEVEL, SPECK};
use crate::trig::{atan2, sin_cos_degrees};
use crate::vector::V3;

/// The exact shape that the triangles of a face follow, and the side its material is on
///
/// `hollow` means that the material lies around the surface, as in a hole, and not inside of it
#[derive(Clone, Copy, Debug, PartialEq)]
#[expect(missing_docs, reason = "the variants explain their fields")]
pub enum Surface {
    /// A plane. The material lies behind `outward`
    Flat { through: V3, outward: Direction },
    /// The axis runs either way
    Cylinder {
        axis: Axis,
        radius: f64,
        hollow: bool,
    },
    /// The axis starts at the tip and runs into the cone. `degrees` is the angle between axis and
    /// side
    Cone {
        axis: Axis,
        degrees: f64,
        hollow: bool,
    },
    /// All points at one distance from the center
    Sphere {
        center: V3,
        radius: f64,
        hollow: bool,
    },
    /// A tube around a circle. The axis runs either way
    Torus {
        axis: Axis,
        ring_radius: f64,
        tube_radius: f64,
        hollow: bool,
    },
    /// A curve turned around an axis, such as the side of a vase or a barrel. Its x is the distance
    /// from the axis and its y the place along it, with the material on its left. The surface lies
    /// `off` to the right of the curve, away from the material
    Turned { axis: Axis, curve: Curve, off: f64 },
    /// Any other shape, such as the wall over a free curve. Only the triangles tell where it is
    Free,
    /// Triangles that nobody recorded a shape for, as from a file. Neighbors that turn by at most
    /// `degrees` share a face, and the digits of the file put the points up to `within` mm off.
    /// When `flat`, they lie in one plane, and neighbors on several sides lean so little that they
    /// can also be a facet of a coarse circle
    Unknown {
        degrees: f64,
        within: f64,
        flat: bool,
    },
}

/// Whether two vectors span a circle, with equal lengths and a right angle
pub(crate) fn span_circle(u: V3, v: V3) -> bool {
    let (uu, vv) = (u.dot(u), v.dot(v));
    (uu - vv).abs() <= 1e-9 * uu && u.dot(v).abs() <= 1e-9 * uu
}

/// The angle of a slope that goes `across` for every `along`, from 0 to 90 degrees
pub(crate) fn slope_degrees(across: f64, along: f64) -> f64 {
    atan2(across.abs(), along.abs()) * 180.0 / PI
}

impl Affine {
    /// How much a map enlarges circles around `d` and lengths along it. `None` if circles become
    /// ellipses or lean over
    fn stretch_around(self, d: Direction) -> Option<(f64, f64)> {
        let (x, y) = d.sides();
        let (u, v, w) = (self.vector(x), self.vector(y), self.vector(d.vector()));
        let leans = w.dot(u).abs().max(w.dot(v).abs()) > 1e-9 * w.len() * u.len();
        (!leans && span_circle(u, v)).then(|| (u.len(), w.len()))
    }

    /// How much a map enlarges everything. `None` if it changes any shape
    fn even_stretch(self) -> Option<f64> {
        let (across, along) = self.stretch_around(Direction::Z)?;
        ((across - along).abs() <= 1e-9 * across).then_some(across)
    }

    /// The most that a map can enlarge a length, or a little more
    pub(crate) fn most_stretch(self) -> f64 {
        let grown = |d: Direction| self.vector(d.vector()).dot(self.vector(d.vector()));
        self.even_stretch().unwrap_or_else(|| {
            (grown(Direction::X) + grown(Direction::Y) + grown(Direction::Z)).sqrt()
        })
    }

    fn axis(self, a: Axis) -> Axis {
        Axis {
            through: self.point(a.through),
            direction: Direction::of_unit(self.vector(a.direction.vector()).unit()),
        }
    }
}

impl Axis {
    /// Whether two axes lie on one line, to within `LEVEL` at both places
    fn is_along(self, b: Self) -> bool {
        let own = self.direction.vector();
        own.cross(b.direction.vector()).len() <= 1e-9
            && (b.through - self.through).cross(own).len() <= LEVEL
    }

    /// Whether two axes start at one place and run the same way
    fn is_same(self, b: Self) -> bool {
        (b.through - self.through).len() <= LEVEL
            && (b.direction.vector() - self.direction.vector()).len() <= 1e-9
    }
}

/// Whether a curve that runs at a distance to the right of this one has a kink
fn folds(c: Curve, off: f64) -> bool {
    !(0..65).all(|i| 1.0 + off * c.curvature(f64::from(i) / 64.0) > 1e-6)
}

impl Surface {
    /// The surface after a map that does not flatten. A round one that a stretch deforms becomes
    /// `Free`
    pub(crate) fn moved(self, m: Affine) -> Self {
        let moved = match self {
            Self::Flat { through, outward } => {
                let (x, y) = outward.sides();
                let normal = m.vector(x).cross(m.vector(y)).unit();
                let out = if m.mirrors() { normal * -1.0 } else { normal };
                Some(Self::Flat {
                    through: m.point(through),
                    outward: Direction::of_unit(out),
                })
            }
            Self::Cylinder {
                axis,
                radius,
                hollow,
            } => m
                .stretch_around(axis.direction)
                .map(|(across, _)| Self::Cylinder {
                    axis: m.axis(axis),
                    radius: radius * across,
                    hollow,
                }),
            Self::Cone {
                axis,
                degrees,
                hollow,
            } => m.stretch_around(axis.direction).map(|(across, along)| {
                let (s, c) = sin_cos_degrees(degrees);
                Self::Cone {
                    axis: m.axis(axis),
                    degrees: atan2(s * across, c * along) * 180.0 / PI,
                    hollow,
                }
            }),
            Self::Sphere {
                center,
                radius,
                hollow,
            } => m.even_stretch().map(|k| Self::Sphere {
                center: m.point(center),
                radius: radius * k,
                hollow,
            }),
            Self::Torus {
                axis,
                ring_radius,
                tube_radius,
                hollow,
            } => m.even_stretch().map(|k| Self::Torus {
                axis: m.axis(axis),
                ring_radius: ring_radius * k,
                tube_radius: tube_radius * k,
                hollow,
            }),
            Self::Turned { axis, curve, off } => m
                .stretch_around(axis.direction)
                // only an even stretch keeps the distance from the curve
                .filter(|(across, along)| off == 0.0 || (across - along).abs() <= 1e-9 * across)
                .map(|(across, along)| Self::Turned {
                    axis: m.axis(axis),
                    curve: curve.moved(Affine2::scale(across, along)),
                    off: off * across,
                }),
            Self::Free => None,
            Self::Unknown {
                degrees,
                within,
                flat,
            } => Some(Self::Unknown {
                degrees,
                within: within * m.most_stretch(),
                flat,
            }),
        };
        moved.unwrap_or(Self::Free)
    }

    /// The surface `by` farther out of the material, or into it for a negative value. `Free` if
    /// nothing is left
    #[expect(
        dead_code,
        reason = "rounds and shells need it, which are not here yet"
    )]
    pub(crate) fn grown(self, by: f64) -> Self {
        let round = |radius: f64, hollow: bool| {
            Some(if hollow { radius - by } else { radius + by }).filter(|&r| r > SPECK)
        };
        let grown = match self {
            Self::Flat { through, outward } => Some(Self::Flat {
                through: through + outward.vector() * by,
                outward,
            }),
            Self::Cylinder {
                axis,
                radius,
                hollow,
            } => round(radius, hollow).map(|radius| Self::Cylinder {
                axis,
                radius,
                hollow,
            }),
            Self::Cone {
                axis,
                degrees,
                hollow,
            } => {
                // the tip runs along the axis until the side has moved by the distance
                let (s, _) = sin_cos_degrees(degrees);
                let back = if hollow { by / s } else { -by / s };
                Some(Self::Cone {
                    axis: Axis {
                        through: axis.through + axis.direction.vector() * back,
                        ..axis
                    },
                    degrees,
                    hollow,
                })
            }
            Self::Sphere {
                center,
                radius,
                hollow,
            } => round(radius, hollow).map(|radius| Self::Sphere {
                center,
                radius,
                hollow,
            }),
            Self::Torus {
                axis,
                ring_radius,
                tube_radius,
                hollow,
            } => round(tube_radius, hollow).map(|tube_radius| Self::Torus {
                axis,
                ring_radius,
                tube_radius,
                hollow,
            }),
            Self::Turned { axis, curve, off } => {
                (!folds(curve, off + by)).then_some(Self::Turned {
                    axis,
                    curve,
                    off: off + by,
                })
            }
            Self::Free => None,
            Self::Unknown { .. } => Some(self),
        };
        grown.unwrap_or(Self::Free)
    }

    /// The same surface with the material on its other side, as a cut leaves it
    pub(crate) fn flipped(self) -> Self {
        match self {
            Self::Flat { through, outward } => Self::Flat {
                through,
                outward: outward.reversed(),
            },
            Self::Cylinder {
                axis,
                radius,
                hollow,
            } => Self::Cylinder {
                axis,
                radius,
                hollow: !hollow,
            },
            Self::Cone {
                axis,
                degrees,
                hollow,
            } => Self::Cone {
                axis,
                degrees,
                hollow: !hollow,
            },
            Self::Sphere {
                center,
                radius,
                hollow,
            } => Self::Sphere {
                center,
                radius,
                hollow: !hollow,
            },
            Self::Torus {
                axis,
                ring_radius,
                tube_radius,
                hollow,
            } => Self::Torus {
                axis,
                ring_radius,
                tube_radius,
                hollow: !hollow,
            },
            Self::Turned { axis, curve, off } => Self::Turned {
                axis,
                curve: curve.reversed(),
                off: -off,
            },
            Self::Free | Self::Unknown { .. } => self,
        }
    }

    /// Whether two solids can have this surface for one and the same face. Nothing tells two free
    /// shapes apart
    pub(crate) fn is_unchanged(self, other: Self) -> bool {
        match (self, other) {
            (Self::Free, Self::Free) => true,
            (Self::Unknown { degrees, .. }, Self::Unknown { degrees: turn, .. }) => degrees == turn,
            _ => self.is_flush_with(other),
        }
    }

    /// Whether two faces lie on one and the same surface with the material on the same side
    ///
    /// Places and radii may differ by 0.000001 mm. `Free` and `Unknown` ones are never the same
    pub fn is_flush_with(self, other: Self) -> bool {
        let near = |a: f64, b: f64| (a - b).abs() <= LEVEL;
        match (self, other) {
            (
                Self::Flat { through, outward },
                Self::Flat {
                    through: other,
                    outward: facing,
                },
            ) => {
                (outward.vector() - facing.vector()).len() <= 1e-9
                    && (other - through).dot(outward.vector()).abs() <= LEVEL
            }
            (
                Self::Cylinder {
                    axis,
                    radius,
                    hollow,
                },
                Self::Cylinder {
                    axis: other,
                    radius: size,
                    hollow: inside,
                },
            ) => hollow == inside && near(radius, size) && axis.is_along(other),
            (
                Self::Cone {
                    axis,
                    degrees,
                    hollow,
                },
                Self::Cone {
                    axis: other,
                    degrees: angle,
                    hollow: inside,
                },
            ) => hollow == inside && (degrees - angle).abs() <= 1e-7 && axis.is_same(other),
            (
                Self::Sphere {
                    center,
                    radius,
                    hollow,
                },
                Self::Sphere {
                    center: other,
                    radius: size,
                    hollow: inside,
                },
            ) => hollow == inside && near(radius, size) && (other - center).len() <= LEVEL,
            (
                Self::Torus {
                    axis,
                    ring_radius,
                    tube_radius,
                    hollow,
                },
                Self::Torus {
                    axis: other,
                    ring_radius: ring,
                    tube_radius: tube,
                    hollow: inside,
                },
            ) => {
                hollow == inside
                    && near(ring_radius, ring)
                    && near(tube_radius, tube)
                    && (other.through - axis.through).len() <= LEVEL
                    && axis
                        .direction
                        .vector()
                        .cross(other.direction.vector())
                        .len()
                        <= 1e-9
            }
            (
                Self::Turned { axis, curve, off },
                Self::Turned {
                    axis: other,
                    curve: next,
                    off: away,
                },
            ) => {
                near(off, away)
                    && axis.is_same(other)
                    && [0.0, 0.25, 0.5, 0.75, 1.0]
                        .iter()
                        .all(|&t| (curve.at(t) - next.at(t)).len() <= LEVEL)
                    && curve.kind() == next.kind()
            }
            _ => false,
        }
    }
}
