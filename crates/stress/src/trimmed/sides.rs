//! Pieces of flat outlines, which become edges and the profiles of walls

use feruscad_kernel::trig::{atan2, cos, cosh, sin, sinh};
use feruscad_kernel::{V2, V3, v2, v3};

use super::bench::{Bend, one_piece};
use crate::dice::Dice;

/// A piece of an outline, which has the material on its left
#[derive(Clone, Debug)]
pub(super) struct Side {
    pub(super) from: V2,
    pub(super) to: V2,
    pub(super) shape: Shape,
}

#[derive(Clone, Debug)]
pub(super) enum Shape {
    Line,
    /// A circle, or a part of it. It runs clockwise when it is `hollow`
    Round {
        center: V2,
        hollow: bool,
    },
    /// A spline of one piece, which can also be a conic
    Spline {
        controls: Vec<V2>,
        weights: Vec<f64>,
        conic: Conic,
    },
    /// The part of an ellipse on the axis that goes up on the right
    Oval {
        middle: f64,
        wide: f64,
        high: f64,
    },
}

/// What a spline of degree 2 is as well
#[derive(Clone, Copy, Debug)]
pub(super) enum Conic {
    None,
    Parabola { tip: V2, x: V2, y: V2 },
    Hyperbola { center: V2, x: V2, y: V2 },
}

/// The plane that an outline lies in
#[derive(Clone, Copy, Debug)]
pub(super) enum Level {
    /// Seen from above, at `z` over the middle and with this slope
    Slanted { z: f64, slope: V2 },
    /// Beside the z axis, at this angle around it. x is the way out and y goes up
    Upright { way: V2 },
}

impl Level {
    pub(super) fn at(z: f64) -> Self {
        Self::Slanted {
            z,
            slope: v2(0.0, 0.0),
        }
    }

    pub(super) fn point(self, p: V2) -> V3 {
        match self {
            Self::Slanted { z, slope } => v3(p.x, p.y, z + slope.x * p.x + slope.y * p.y),
            Self::Upright { way } => v3(p.x * way.x, p.x * way.y, p.y),
        }
    }

    fn vector(self, p: V2) -> V3 {
        match self {
            Self::Slanted { slope, .. } => v3(p.x, p.y, slope.x * p.x + slope.y * p.y),
            Self::Upright { way } => v3(p.x * way.x, p.x * way.y, p.y),
        }
    }

    /// The slope if the plane stretches what lies in it
    fn slope(self) -> Option<V2> {
        match self {
            Self::Slanted { slope, .. } if slope != v2(0.0, 0.0) => Some(slope),
            Self::Slanted { .. } | Self::Upright { .. } => None,
        }
    }
}

impl Side {
    /// A side that bows by at most `bow` of its length to either side
    pub(super) fn new(from: V2, to: V2, bow: f64, d: &mut Dice) -> Self {
        let way = to - from;
        // to the right, and as long as the side
        let out = v2(way.y, -way.x);
        let middle = from + way * 0.5;
        let kind = d.pick(6);
        let sign = d.sign();
        let by = sign * d.between(0.03, bow);
        let shape = match kind {
            2 => Shape::Round {
                center: middle - out * ((0.25 - by * by) / (2.0 * by)),
                hollow: by < 0.0,
            },
            3 => {
                let more = d.between(-1.3 * bow, 1.3 * bow);
                let is_even = d.one_in(2);
                let [a, b] = [(); 2].map(|()| if is_even { 1.0 } else { d.between(0.5, 2.0) });
                Shape::Spline {
                    controls: vec![
                        from,
                        from + way * 0.3 + out * by,
                        from + way * 0.7 + out * more,
                        to,
                    ],
                    weights: vec![1.0, a, b, 1.0],
                    conic: Conic::None,
                }
            }
            4 => Shape::Spline {
                controls: vec![from, middle + out * (2.0 * by), to],
                weights: vec![1.0; 3],
                conic: Conic::Parabola {
                    tip: middle + out * by,
                    x: out * -by,
                    y: way * 0.5,
                },
            },
            5 => {
                let end = d.between(0.5, 1.5);
                let (c, s) = (cosh(end), sinh(end));
                let x = out * (-by / (c - 1.0));
                let center = middle - x * c;
                Shape::Spline {
                    controls: vec![from, center + x * (1.0 / c), to],
                    weights: vec![1.0, c, 1.0],
                    conic: Conic::Hyperbola {
                        center,
                        x,
                        y: way * (0.5 / s),
                    },
                }
            }
            _ => Shape::Line,
        };
        Self { from, to, shape }
    }

    /// The curve in a plane
    pub(super) fn bend(&self, level: Level) -> Bend {
        match &self.shape {
            Shape::Line => Bend::Line,
            &Shape::Round { center, hollow } => {
                let start = self.from - center;
                let turn = if hollow { -1.0 } else { 1.0 };
                let Some(slope) = level.slope() else {
                    return Bend::Ellipse {
                        center: level.point(center),
                        x: level.vector(start),
                        y: level.vector(start.left() * turn),
                    };
                };
                // the long axis of the slanted ellipse goes up the slope
                let up = slope * (start.len() / slope.len());
                Bend::Ellipse {
                    center: level.point(center),
                    x: level.vector(up),
                    y: level.vector(up.left() * turn),
                }
            }
            Shape::Spline {
                controls,
                weights,
                conic,
            } => match (*conic, level.slope()) {
                (Conic::Parabola { tip, x, y }, None) => Bend::Parabola {
                    tip: level.point(tip),
                    x: level.vector(x),
                    y: level.vector(y),
                },
                (Conic::Hyperbola { center, x, y }, None) => Bend::Hyperbola {
                    center: level.point(center),
                    x: level.vector(x),
                    y: level.vector(y),
                },
                _ => Bend::Spline {
                    controls: controls.iter().map(|&p| level.point(p)).collect(),
                    weights: weights.clone(),
                    knots: one_piece(controls.len() - 1),
                },
            },
            &Shape::Oval { middle, wide, high } => Bend::Ellipse {
                center: level.point(v2(0.0, middle)),
                x: level.vector(v2(wide, 0.0)),
                y: level.vector(v2(0.0, high)),
            },
        }
    }

    /// The curve as a spline, which also a conic is
    pub(super) fn spline(&self, level: Level) -> Bend {
        match &self.shape {
            Shape::Spline {
                controls, weights, ..
            } => Bend::Spline {
                controls: controls.iter().map(|&p| level.point(p)).collect(),
                weights: weights.clone(),
                knots: one_piece(controls.len() - 1),
            },
            Shape::Line | Shape::Round { .. } | Shape::Oval { .. } => self.bend(level),
        }
    }

    /// Places that no place of the whole curve is higher or lower than on a slanted level
    pub(super) fn hull(&self, level: Level) -> Vec<V2> {
        match (&self.shape, level.slope()) {
            (Shape::Spline { controls, .. }, _) => controls.clone(),
            (&Shape::Round { center, .. }, Some(slope)) => {
                let up = slope * ((self.from - center).len() / slope.len());
                vec![center + up, center - up]
            }
            _ => vec![self.from, self.to],
        }
    }

    /// Exact places all along the side without its end
    pub(super) fn places(&self, count: u32) -> Vec<V2> {
        let shares = (0..count).map(|i| f64::from(i) / f64::from(count));
        match &self.shape {
            Shape::Line => shares
                .map(|t| self.from + (self.to - self.from) * t)
                .collect(),
            &Shape::Round { center, hollow } => {
                let (a, b) = (self.from - center, self.to - center);
                let turn = if hollow { -1.0 } else { 1.0 };
                let whole = std::f64::consts::TAU;
                let least = turn * atan2(a.cross(b), a.dot(b));
                let far = if self.from == self.to {
                    whole
                } else if least < 0.0 {
                    least + whole
                } else {
                    least
                };
                shares
                    .map(|t| center + a * cos(t * far) + a.left() * (turn * sin(t * far)))
                    .collect()
            }
            Shape::Spline {
                controls, weights, ..
            } => shares.map(|t| on_spline(controls, weights, t)).collect(),
            &Shape::Oval { middle, wide, high } => {
                let angle = |p: V2| atan2((p.y - middle) / high, p.x / wide);
                let (from, to) = (angle(self.from), angle(self.to));
                shares
                    .map(|t| from + (to - from) * t)
                    .map(|t| v2(wide * cos(t), middle + high * sin(t)))
                    .collect()
            }
        }
    }
}

/// A place on a weighted spline of one piece, by halving nothing but its definition
fn on_spline(controls: &[V2], weights: &[f64], t: f64) -> V2 {
    let mut row: Vec<(V2, f64)> = controls
        .iter()
        .zip(weights)
        .map(|(&p, &w)| (p * w, w))
        .collect();
    while row.len() > 1 {
        row = row
            .windows(2)
            .map(|p| {
                (
                    p[0].0 * (1.0 - t) + p[1].0 * t,
                    p[0].1 * (1.0 - t) + p[1].1 * t,
                )
            })
            .collect();
    }
    row[0].0 * (1.0 / row[0].1)
}
