//! Whole numbers for a surface that came out of a file a little off

use super::SLACK;
use crate::plane::{Axis, Direction};
use crate::surface::Surface;
use crate::vector::{ORIGIN, V3, v3};

/// A place on a surface with a formula, whichever kind that is
fn off(s: Surface, p: V3) -> f64 {
    s.round_gap(p).map_or(f64::INFINITY, |gap| gap.off)
}

/// The points that a surface was fitted to, and how far rounding may have moved them
pub(super) struct SnapProof {
    points: Vec<V3>,
    noise: f64,
    spread: f64,
}

/// The root of the mean square of the distances
fn spread_of(points: &[V3], s: Surface) -> f64 {
    let squares = points.iter().fold(0.0, |sum, &p| {
        let gap = off(s, p);
        sum + gap * gap
    });
    (squares / (points.len() as f64).max(1.0)).sqrt()
}

impl SnapProof {
    pub(super) fn new(points: Vec<V3>, s: Surface, noise: f64) -> Self {
        let spread = spread_of(&points, s);
        Self {
            points,
            noise,
            spread,
        }
    }

    /// Whether the points tell nothing against a surface with rounder numbers
    pub(super) fn allows(&self, s: Surface) -> bool {
        spread_of(&self.points, s) <= self.spread + 0.1 * self.noise
            && !self
                .points
                .iter()
                .any(|&p| off(s, p).abs() > SLACK * self.noise)
    }

    /// The first of some surfaces that the points allow, or else the old one
    fn first_allowed(&self, old: Surface, by_step: impl Fn(f64) -> Surface) -> Surface {
        // the coarsest step first, since it is the most likely one
        let rounder = [1e-2, 1e-3, 1e-4].into_iter().map(by_step);
        rounder.into_iter().find(|&s| self.allows(s)).unwrap_or(old)
    }

    /// The same surface with whole numbers where the points allow it
    ///
    /// A hole of 5 mm comes out of a file as 4.9999983 mm at an angle of 0.0000004 degrees. Nobody
    /// drew that
    pub(super) fn snapped(&self, s: Surface) -> Surface {
        let mut best = s.upright();
        if let Some(axis) = best.main_axis() {
            let straight = axis.direction.nearest_world();
            if (straight.vector() - axis.direction.vector()).len() < 0.02 {
                // the middle of the points stays where it is when the axis turns a little
                let share = 1.0 / self.points.len() as f64;
                let middle = self.points.iter().fold(ORIGIN, |sum, &p| sum + p * share);
                let to = Axis {
                    through: axis.beside(middle).through,
                    direction: straight,
                };
                let turned = best.with_axis(to, axis);
                if self.allows(turned) {
                    best = turned.upright();
                }
            }
        }
        best = self.first_allowed(best, |step| best.with_round_places(step));
        self.first_allowed(best, |step| best.with_round_sizes(step))
    }
}

impl Direction {
    /// The world direction that it is nearest to
    fn nearest_world(self) -> Self {
        let d = self.vector();
        let (x, y, z) = (d.x.abs(), d.y.abs(), d.z.abs());
        let to = if x >= y && x >= z {
            Self::X
        } else if y >= z {
            Self::Y
        } else {
            Self::Z
        };
        if to.vector().dot(d) < 0.0 {
            to.reversed()
        } else {
            to
        }
    }

    fn is_world(self) -> bool {
        let d = self.vector();
        d.x.abs() == 1.0 || d.y.abs() == 1.0 || d.z.abs() == 1.0
    }
}

impl Axis {
    /// Any point names the axis of a cylinder, so the one beside the origin is taken when the axis
    /// is straight
    fn to_step(self, step: f64) -> Self {
        if self.direction.is_world() {
            self.beside(ORIGIN).through_step(step)
        } else {
            self
        }
    }

    fn through_step(self, step: f64) -> Self {
        Self {
            through: to_step(self.through, step),
            direction: self.direction,
        }
    }
}

impl Surface {
    /// The way that it runs or looks, through one of its places
    fn main_axis(self) -> Option<Axis> {
        match self {
            Self::Flat { through, outward } => Some(Axis {
                through,
                direction: outward,
            }),
            Self::Cylinder { axis, .. } | Self::Cone { axis, .. } | Self::Torus { axis, .. } => {
                Some(axis)
            }
            Self::Sphere { .. } | Self::Turned { .. } | Self::Free | Self::Unknown { .. } => None,
        }
    }

    /// A cylinder or ring looks the same from both ends, so its axis points up, or else along x or
    /// y. The place of the axis of a straight cylinder is beside the origin
    fn upright(self) -> Self {
        match self {
            Self::Cylinder {
                axis,
                radius,
                hollow,
            } => {
                let direction = axis.direction.upward();
                let through = if direction.is_world() {
                    axis.beside(ORIGIN).through
                } else {
                    axis.through
                };
                Self::Cylinder {
                    axis: Axis { through, direction },
                    radius,
                    hollow,
                }
            }
            Self::Torus {
                axis,
                ring_radius,
                tube_radius,
                hollow,
            } => Self::Torus {
                axis: Axis {
                    through: axis.through,
                    direction: axis.direction.upward(),
                },
                ring_radius,
                tube_radius,
                hollow,
            },
            _ => self,
        }
    }

    /// The surface around another axis. For a cone, the tip moves with the axis that it had
    fn with_axis(self, to: Axis, old: Axis) -> Self {
        let way = to.direction.vector();
        let axis = Axis {
            through: to.through + way * (old.through - to.through).dot(way),
            direction: to.direction,
        };
        match self {
            Self::Flat { .. } => Self::Flat {
                through: to.through,
                outward: to.direction,
            },
            Self::Cylinder { radius, hollow, .. } => Self::Cylinder {
                axis,
                radius,
                hollow,
            },
            Self::Cone {
                degrees, hollow, ..
            } => Self::Cone {
                axis,
                degrees,
                hollow,
            },
            Self::Torus {
                ring_radius,
                tube_radius,
                hollow,
                ..
            } => Self::Torus {
                axis,
                ring_radius,
                tube_radius,
                hollow,
            },
            Self::Sphere { .. } | Self::Turned { .. } | Self::Free | Self::Unknown { .. } => self,
        }
    }

    fn with_round_places(self, step: f64) -> Self {
        match self {
            Self::Flat { through, outward } if outward.is_world() => Self::Flat {
                through: to_step(through, step),
                outward,
            },
            Self::Cylinder {
                axis,
                radius,
                hollow,
            } => Self::Cylinder {
                axis: axis.to_step(step),
                radius,
                hollow,
            },
            Self::Cone {
                axis,
                degrees,
                hollow,
            } => Self::Cone {
                axis: axis.through_step(step),
                degrees,
                hollow,
            },
            Self::Sphere {
                center,
                radius,
                hollow,
            } => Self::Sphere {
                center: to_step(center, step),
                radius,
                hollow,
            },
            Self::Torus {
                axis,
                ring_radius,
                tube_radius,
                hollow,
            } => Self::Torus {
                axis: axis.through_step(step),
                ring_radius,
                tube_radius,
                hollow,
            },
            Self::Flat { .. } | Self::Turned { .. } | Self::Free | Self::Unknown { .. } => self,
        }
    }

    fn with_round_sizes(self, step: f64) -> Self {
        match self {
            Self::Cylinder {
                axis,
                radius,
                hollow,
            } => Self::Cylinder {
                axis,
                radius: whole_steps(radius, step),
                hollow,
            },
            Self::Cone {
                axis,
                degrees,
                hollow,
            } => Self::Cone {
                axis,
                degrees: whole_steps(degrees, step),
                hollow,
            },
            Self::Sphere {
                center,
                radius,
                hollow,
            } => Self::Sphere {
                center,
                radius: whole_steps(radius, step),
                hollow,
            },
            Self::Torus {
                axis,
                ring_radius,
                tube_radius,
                hollow,
            } => Self::Torus {
                axis,
                ring_radius: whole_steps(ring_radius, step),
                tube_radius: whole_steps(tube_radius, step),
                hollow,
            },
            Self::Flat { .. } | Self::Turned { .. } | Self::Free | Self::Unknown { .. } => self,
        }
    }
}

/// The nearest multiple of a step like 0.01
fn whole_steps(x: f64, step: f64) -> f64 {
    // 0.1 has no exact number, so a whole number is divided instead. Adding zero turns -0 into 0
    let k = (1.0 / step).round();
    (x * k).round() / k + 0.0
}

fn to_step(p: V3, step: f64) -> V3 {
    v3(
        whole_steps(p.x, step),
        whole_steps(p.y, step),
        whole_steps(p.z, step),
    )
}
