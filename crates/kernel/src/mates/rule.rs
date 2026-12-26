//! How far a part is from what one mate asks for, and the shortest way there

use std::f64::consts::PI;

use super::{MatePair, MateRule};
use crate::affine::Affine;
use crate::plane::{Axis, Direction, Plane};
use crate::trig::atan2;
use crate::vector::{ORIGIN, V3};

/// Turns a placed part around a point, by an axis times an angle in radians
pub(super) fn spun(at: Affine, around: V3, turn: V3) -> Affine {
    let angle = turn.len();
    if angle == 0.0 {
        return at;
    }
    let axis = Axis {
        through: around,
        direction: Direction::of_unit((turn * (1.0 / angle)).unit()),
    };
    at.then(Affine::turn(angle * 180.0 / PI, axis))
}

/// Some direction square to `d`
pub(super) fn square_to(d: Direction) -> Direction {
    let v = d.vector();
    let other = if v.x.abs() < 0.9 {
        Direction::X
    } else {
        Direction::Y
    };
    Direction::of_unit(v.cross(other.vector()).unit())
}

/// The shortest turn that brings one direction onto another, as an axis times an angle
fn turn_onto(from: Direction, to: Direction) -> V3 {
    let c = from.vector().cross(to.vector());
    let sine = c.len();
    let cosine = from.vector().dot(to.vector());
    if sine > 1e-9 {
        c * (atan2(sine, cosine) / sine)
    } else if cosine > 0.0 {
        c
    } else {
        square_to(from).vector() * PI
    }
}

/// The shortest turn that makes two planes parallel, facing the same or opposite ways
fn flatten(from: Direction, to: Direction) -> V3 {
    let is_opposite = from.vector().dot(to.vector()) < 0.0;
    turn_onto(from, if is_opposite { to.reversed() } else { to })
}

/// The part of `v` across a direction
fn across(v: V3, d: Direction) -> V3 {
    v - d.vector() * d.vector().dot(v)
}

/// The angle between two directions that a mate asks for, from 0 to 180
fn folded(degrees: f64) -> f64 {
    let a = degrees.rem_euclid(360.0);
    if a > 180.0 { 360.0 - a } else { a }
}

/// The misses of several rules, one after the other
#[derive(Clone, Debug, Default)]
pub(super) struct Misses(pub(super) Vec<f64>);

impl Misses {
    fn put(&mut self, v: V3) {
        self.0.extend([v.x, v.y, v.z]);
    }
}

impl Plane {
    /// The plane after a map that only turns and moves
    fn carried(self, by: Affine) -> Self {
        Self::of_square(
            by.point(self.origin()),
            self.x().turned(by),
            self.normal().turned(by),
        )
    }
}

impl MateRule {
    /// The rule with the geometry that stays moved along with its node
    pub(super) fn carried(self, by: Affine) -> Self {
        match self {
            Self::Coincident(pair) => Self::Coincident(pair.carried(by)),
            Self::Concentric { stays, moves } => Self::Concentric {
                stays: stays.carried(by),
                moves,
            },
            Self::Distance { pair, gap } => Self::Distance {
                pair: pair.carried(by),
                gap,
            },
            Self::Angle {
                stays,
                moves,
                degrees,
            } => Self::Angle {
                stays: stays.carried(by),
                moves,
                degrees,
            },
        }
    }

    /// The rule with the geometry that moves given in the frame of a node that carries its own one
    pub(super) fn with_moves_carried(self, by: Affine) -> Self {
        match self {
            Self::Coincident(pair) => Self::Coincident(pair.with_moves_carried(by)),
            Self::Concentric { stays, moves } => Self::Concentric {
                stays,
                moves: moves.carried(by),
            },
            Self::Distance { pair, gap } => Self::Distance {
                pair: pair.with_moves_carried(by),
                gap,
            },
            Self::Angle {
                stays,
                moves,
                degrees,
            } => Self::Angle {
                stays,
                moves: moves.carried(by),
                degrees,
            },
        }
    }

    /// A point of the geometry on each side, the one that stays first
    pub(super) fn points(self) -> [V3; 2] {
        match self {
            Self::Coincident(pair) | Self::Distance { pair, .. } => pair.points(),
            Self::Concentric { stays, moves } => [stays.through, moves.through],
            Self::Angle { stays, moves, .. } => [stays.origin(), moves.origin()],
        }
    }

    /// Adds how far a part at a place misses the rule, always with the same number of rows
    ///
    /// Angles count `arm` millimeters for each radian
    pub(super) fn miss(self, at: Affine, arm: f64, out: &mut Misses) {
        match self {
            Self::Coincident(pair) => pair.miss(None, at, arm, out),
            Self::Distance { pair, gap } => pair.miss(Some(gap), at, arm, out),
            Self::Concentric { stays, moves } => {
                MatePair::AxisAxis { stays, moves }.miss(None, at, arm, out);
            }
            Self::Angle {
                stays,
                moves,
                degrees,
            } => {
                let normal = moves.normal().turned(at);
                let still = stays.normal();
                let want = folded(degrees);
                // the angle alone has no slope where the planes are parallel
                if want < 1e-9 {
                    out.put(turn_onto(normal, still) * arm);
                } else if want > 180.0 - 1e-9 {
                    out.put(turn_onto(normal, still.reversed()) * arm);
                } else {
                    let sine = normal.vector().cross(still.vector()).len();
                    let is = atan2(sine, normal.vector().dot(still.vector()));
                    out.0.push(arm * (is - want * PI / 180.0));
                }
            }
        }
    }

    /// A place that satisfies the rule alone with little movement, turning around the origin of the
    /// part. The first rule of a part also brings the points of two axes together
    pub(super) fn settle(self, at: Affine, is_first: bool) -> Affine {
        let (pair, room) = match self {
            Self::Angle {
                stays,
                moves,
                degrees,
            } => {
                let normal = moves.normal().turned(at);
                let still = stays.normal().vector();
                let c = normal.vector().cross(still);
                let square = if c.len() < 1e-9 {
                    square_to(normal)
                } else {
                    Direction::of_unit(c.unit())
                };
                let apart = atan2(c.len(), normal.vector().dot(still));
                let turn = square.vector() * (apart - degrees * PI / 180.0);
                return spun(at, at.origin, turn);
            }
            Self::Coincident(pair) => (pair, 0.0),
            Self::Distance { pair, gap } => (pair, gap),
            Self::Concentric { stays, moves } => (MatePair::AxisAxis { stays, moves }, 0.0),
        };
        let turn = match pair {
            MatePair::PlanePlane { stays, moves } => {
                flatten(moves.normal().turned(at), stays.normal())
            }
            MatePair::AxisAxis { stays, moves } => {
                turn_onto(moves.direction.turned(at), stays.direction)
            }
            MatePair::PlanePoint { .. }
            | MatePair::PointPlane { .. }
            | MatePair::PointPoint { .. }
            | MatePair::AxisPoint { .. }
            | MatePair::PointAxis { .. } => ORIGIN,
        };
        let flat = spun(at, at.origin, turn);
        flat.then(Affine::shift(pair.move_to(flat, room, is_first)))
    }
}

impl MatePair {
    fn carried(self, by: Affine) -> Self {
        match self {
            Self::PlanePlane { stays, moves } => Self::PlanePlane {
                stays: stays.carried(by),
                moves,
            },
            Self::PlanePoint { stays, moves } => Self::PlanePoint {
                stays: stays.carried(by),
                moves,
            },
            Self::PointPlane { stays, moves } => Self::PointPlane {
                stays: by.point(stays),
                moves,
            },
            Self::PointPoint { stays, moves } => Self::PointPoint {
                stays: by.point(stays),
                moves,
            },
            Self::AxisAxis { stays, moves } => Self::AxisAxis {
                stays: stays.carried(by),
                moves,
            },
            Self::AxisPoint { stays, moves } => Self::AxisPoint {
                stays: stays.carried(by),
                moves,
            },
            Self::PointAxis { stays, moves } => Self::PointAxis {
                stays: by.point(stays),
                moves,
            },
        }
    }

    fn with_moves_carried(self, by: Affine) -> Self {
        match self {
            Self::PlanePlane { stays, moves } => Self::PlanePlane {
                stays,
                moves: moves.carried(by),
            },
            Self::PlanePoint { stays, moves } => Self::PlanePoint {
                stays,
                moves: by.point(moves),
            },
            Self::PointPlane { stays, moves } => Self::PointPlane {
                stays,
                moves: moves.carried(by),
            },
            Self::PointPoint { stays, moves } => Self::PointPoint {
                stays,
                moves: by.point(moves),
            },
            Self::AxisAxis { stays, moves } => Self::AxisAxis {
                stays,
                moves: moves.carried(by),
            },
            Self::AxisPoint { stays, moves } => Self::AxisPoint {
                stays,
                moves: by.point(moves),
            },
            Self::PointAxis { stays, moves } => Self::PointAxis {
                stays,
                moves: moves.carried(by),
            },
        }
    }

    fn points(self) -> [V3; 2] {
        match self {
            Self::PlanePlane { stays, moves } => [stays.origin(), moves.origin()],
            Self::PlanePoint { stays, moves } => [stays.origin(), moves],
            Self::PointPlane { stays, moves } => [stays, moves.origin()],
            Self::PointPoint { stays, moves } => [stays, moves],
            Self::AxisAxis { stays, moves } => [stays.through, moves.through],
            Self::AxisPoint { stays, moves } => [stays.through, moves],
            Self::PointAxis { stays, moves } => [stays, moves.through],
        }
    }

    /// Whether a gap has a side, so that it can be negative
    pub(super) fn has_side(self) -> bool {
        matches!(
            self,
            Self::PlanePlane { .. } | Self::PlanePoint { .. } | Self::PointPlane { .. }
        )
    }

    /// No gap means that the geometry touches
    fn miss(self, gap: Option<f64>, at: Affine, arm: f64, out: &mut Misses) {
        let room = gap.unwrap_or(0.0);
        let apart = match self {
            Self::PlanePlane { stays, moves } => {
                let normal = stays.normal();
                out.put(flatten(moves.normal().turned(at), normal) * arm);
                let from = at.point(moves.origin()) - stays.origin();
                out.0.push(normal.vector().dot(from) - room);
                return;
            }
            Self::PlanePoint { stays, moves } => {
                let from = at.point(moves) - stays.origin();
                out.0.push(stays.normal().vector().dot(from) - room);
                return;
            }
            Self::PointPlane { stays, moves } => {
                let from = stays - at.point(moves.origin());
                let normal = moves.normal().turned(at).vector();
                out.0.push(normal.dot(from) - room);
                return;
            }
            Self::PointPoint { stays, moves } => at.point(moves) - stays,
            Self::AxisAxis { stays, moves } => {
                out.put(turn_onto(moves.direction.turned(at), stays.direction) * arm);
                across(at.point(moves.through) - stays.through, stays.direction)
            }
            Self::AxisPoint { stays, moves } => {
                across(at.point(moves) - stays.through, stays.direction)
            }
            Self::PointAxis { stays, moves } => {
                across(at.point(moves.through) - stays, moves.direction.turned(at))
            }
        };
        if room > 0.0 {
            out.0.push(apart.len() - room);
        } else {
            out.put(apart);
        }
    }

    /// The move that leaves a gap of `room`, for a part that is turned already
    fn move_to(self, flat: Affine, room: f64, is_first: bool) -> V3 {
        match self {
            Self::PlanePlane { stays, moves } => {
                onto_plane(stays, flat.point(moves.origin()), room)
            }
            Self::PlanePoint { stays, moves } => onto_plane(stays, flat.point(moves), room),
            Self::PointPlane { stays, moves } => {
                let normal = moves.normal().turned(flat).vector();
                normal * (normal.dot(stays - flat.point(moves.origin())) - room)
            }
            Self::PointPoint { stays, moves } => {
                to_distance(flat.point(moves) - stays, Direction::X, room)
            }
            Self::AxisAxis { stays, moves } => {
                let gap = flat.point(moves.through) - stays.through;
                if is_first && room == 0.0 {
                    gap * -1.0
                } else {
                    let along = stays.direction;
                    to_distance(across(gap, along), square_to(along), room)
                }
            }
            Self::AxisPoint { stays, moves } => {
                let along = stays.direction;
                let gap = across(flat.point(moves) - stays.through, along);
                to_distance(gap, square_to(along), room)
            }
            Self::PointAxis { stays, moves } => {
                let along = moves.direction.turned(flat);
                let gap = across(flat.point(moves.through) - stays, along);
                to_distance(gap, square_to(along), room)
            }
        }
    }
}

fn onto_plane(p: Plane, from: V3, gap: f64) -> V3 {
    let normal = p.normal().vector();
    normal * (normal.dot(p.origin() - from) + gap)
}

/// The move that changes the gap `apart` to a length, in a given direction when there is no gap yet
fn to_distance(apart: V3, otherwise: Direction, length: f64) -> V3 {
    let now = apart.len();
    let target = if now < 1e-9 {
        otherwise.vector() * length
    } else {
        apart * (length / now)
    };
    target - apart
}
