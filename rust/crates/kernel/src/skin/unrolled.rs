//! Lengths, places and heights on a face that unrolls like paper

use std::f64::consts::PI;

use super::turned::{CurveSpot, Turned};
use super::{FLAT_SPREAD, Span, Spot, Unrolled, cone_line};
use crate::affine::Affine2;
use crate::plane::{Axis, Direction};
use crate::surface::Surface;
use crate::tolerance::JOIN;
use crate::trig::{atan2, cos};
use crate::vector::{V2, V3, v2};

/// Where a point lies between the straight lines at two turns
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct BetweenLines {
    /// The share of the way from the first to the second
    pub(crate) share: f64,
    /// How far along both lines
    pub(crate) along: f64,
}

impl Unrolled {
    /// The point of the unrolled surface where a point of the drawing lies, with y along the
    /// straight line through the place
    pub(crate) fn unrolled(&self, p: V2) -> V2 {
        match *self {
            Self::Flat(_) => p,
            Self::Cylinder { turn, .. } => turn.vector(p),
            // seen from the tip
            Self::Cone { turn, start, .. } => turn.vector(p) + v2(0.0, start),
        }
    }

    /// The turn around the axis that leads to a point of the unrolled surface
    pub(crate) fn sweep(&self, p: V2) -> f64 {
        match *self {
            Self::Flat(_) => p.x / FLAT_SPREAD,
            Self::Cylinder { radius, .. } => p.x / radius,
            Self::Cone { sin, .. } => atan2(p.x, p.y) / sin,
        }
    }

    /// The way along the straight line at a point of the unrolled surface
    pub(crate) fn along(&self, p: V2) -> f64 {
        match self {
            Self::Cone { .. } => p.len(),
            Self::Flat(_) | Self::Cylinder { .. } => p.y,
        }
    }

    /// The spot below a point of the unrolled surface
    pub(crate) fn spot_at(&self, p: V2) -> Spot {
        Spot {
            sweep: self.sweep(p),
            along: self.along(p),
        }
    }

    /// The place on the surface of a point of the unrolled one
    pub(crate) fn lifted(&self, p: V2) -> V3 {
        match self {
            Self::Flat(plane) => plane.to_world(p),
            Self::Cylinder { .. } | Self::Cone { .. } => self.place(self.spot_at(p), 0.0),
        }
    }

    /// The place in space of a point of the drawing at a height over the surface
    pub(crate) fn over(&self, p: V2, height: f64) -> V3 {
        match self {
            Self::Flat(plane) => plane.to_world(p) + plane.normal().vector() * height,
            Self::Cylinder { .. } | Self::Cone { .. } => {
                self.place(self.spot_at(self.unrolled(p)), height)
            }
        }
    }

    /// Where the side from `p` to `q` crosses the straight line at a turn
    pub(crate) fn crossing(&self, p: V2, q: V2, sweep: f64) -> V2 {
        let (a, b) = match *self {
            Self::Flat(_) => (0.0, 1.0),
            Self::Cylinder { radius, .. } => (sweep * radius - p.x, sweep * radius - q.x),
            Self::Cone { sin, .. } => {
                let line = cone_line(sweep, sin);
                (line.cross(p), line.cross(q))
            }
        };
        p + (q - p) * (a / (a - b))
    }

    /// Distance from the axis at a height over a point of the unrolled surface
    pub(crate) fn radius_at(&self, p: V2, height: f64) -> f64 {
        match *self {
            Self::Flat(_) => f64::INFINITY,
            Self::Cylinder { radius, side, .. } => radius + side * height,
            Self::Cone { sin, cos, side, .. } => p.len() * sin + side * height * cos,
        }
    }

    /// Where a point lies between the straight lines at two turns
    pub(crate) fn between(&self, p: V2, turns: Span) -> BetweenLines {
        match *self {
            Self::Flat(_) => BetweenLines {
                share: 0.0,
                along: p.y,
            },
            Self::Cylinder { radius, .. } => BetweenLines {
                share: (p.x / radius - turns.low) / turns.length(),
                along: p.y,
            },
            Self::Cone { sin, .. } => {
                let (a, b) = (cone_line(turns.low, sin), cone_line(turns.high, sin));
                let (first, second) = (p.cross(b) / a.cross(b), a.cross(p) / a.cross(b));
                BetweenLines {
                    share: second / (first + second),
                    along: first + second,
                }
            }
        }
    }

    /// Whether a side crosses the line behind the tip of a cone, where the angle jumps
    pub(crate) fn jumps(&self, p: V2, q: V2) -> bool {
        matches!(self, Self::Cone { .. })
            && (p.x > 0.0) != (q.x > 0.0)
            && p.y - p.x * (q.y - p.y) / (q.x - p.x) <= 0.0
    }

    /// How high a place in space lies over the surface
    pub(crate) fn height_of(&self, p: V3) -> f64 {
        match *self {
            Self::Flat(plane) => (p - plane.origin()).dot(plane.normal().vector()),
            Self::Cylinder {
                at,
                up,
                radius,
                side,
                ..
            } => {
                let arm = p - at;
                side * ((arm - up * arm.dot(up)).len() - radius)
            }
            Self::Cone {
                tip,
                axis,
                sin,
                cos,
                side,
                ..
            } => {
                let arm = p - tip;
                let along = arm.dot(axis);
                side * ((arm - axis * along).len() * cos - along * sin)
            }
        }
    }

    /// How far a facet can lie from the surface. Its corners lie on the surface when it is made, but
    /// a Boolean also leaves some in the middle of older facets
    pub(super) fn sag(&self, corners: [V3; 3]) -> f64 {
        let (through, out, around) = match *self {
            Self::Flat(_) => return 0.0,
            Self::Cylinder {
                at, out, around, ..
            } => (at, out, around),
            Self::Cone {
                tip, out, around, ..
            } => (tip, out, around),
        };
        let flat = corners.map(|p| v2((p - through).dot(out), (p - through).dot(around)));
        let (mut widest, mut longest) = (0.0_f64, 0.0_f64);
        for i in 0..3 {
            let (a, b) = (flat[i], flat[(i + 1) % 3]);
            longest = longest.max(a.len());
            // the tip of a cone lies in no direction
            if a.len() > JOIN && b.len() > JOIN {
                widest = widest.max(atan2(a.cross(b), a.dot(b)).abs());
            }
        }
        let off = corners
            .iter()
            .fold(0.0_f64, |off, &p| off.max(self.height_of(p).abs()));
        off + longest * (1.0 - cos(widest / 2.0))
    }

    /// The surface at a height. `above` tells that the material lies on the far side
    pub(crate) fn surface_at(&self, height: f64, above: bool) -> Surface {
        match *self {
            Self::Flat(plane) => Surface::Flat {
                through: plane.origin() + plane.normal().vector() * height,
                outward: if above {
                    plane.normal().reversed()
                } else {
                    plane.normal()
                },
            },
            Self::Cylinder {
                at,
                up,
                radius,
                side,
                ..
            } => Surface::Cylinder {
                axis: Axis {
                    through: at,
                    direction: Direction::of_unit(up),
                },
                radius: radius + side * height,
                hollow: above == (side > 0.0),
            },
            // a cone of the same angle, with its tip moved along the axis
            Self::Cone {
                tip,
                axis,
                sin,
                cos,
                side,
                ..
            } => Surface::Cone {
                axis: Axis {
                    through: tip - axis * (side * height / sin),
                    direction: Direction::of_unit(axis),
                },
                degrees: atan2(sin, cos) * 180.0 / PI,
                hollow: above == (side > 0.0),
            },
        }
    }

    /// A cylinder or a cone as a straight line around its axis. `None` for a flat face
    pub(crate) fn turned(&self) -> Option<Turned> {
        let (through, out, around, up, start, way, side, turn) = match *self {
            Self::Flat(_) => return None,
            Self::Cylinder {
                at,
                out,
                around,
                up,
                radius,
                side,
                turn,
            } => (
                at,
                out,
                around,
                up,
                v2(radius, 0.0),
                v2(0.0, 1.0),
                side,
                turn,
            ),
            Self::Cone {
                tip,
                out,
                around,
                axis,
                start,
                sin,
                cos,
                side,
                turn,
            } => (
                tip,
                out,
                around,
                axis,
                v2(start * sin, start * cos),
                v2(sin, cos),
                side,
                turn,
            ),
        };
        // the material lies on the left, so the line in a hole runs the other way, and the drawing
        // is upside down on it
        let along = way * side;
        Some(Turned {
            through,
            out,
            around,
            up,
            radius: start.x,
            line: [0.0, 1.0]
                .map(|s| CurveSpot {
                    s,
                    at: start + along * s,
                    way: along,
                })
                .to_vec(),
            bends: Span::at(0.0),
            own: Span {
                low: 0.0,
                high: 1.0,
            },
            lap: None,
            surface: self.surface_at(0.0, false),
            turn: Affine2 {
                x: turn.x * side,
                y: turn.y * side,
                origin: turn.origin,
            },
        })
    }
}
