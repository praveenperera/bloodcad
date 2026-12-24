//! Closed outlines with a known area

use std::f64::consts::TAU;

use bloodcad_kernel::trig::{sin, sin_cos};
use bloodcad_kernel::{V2, v2};

use crate::dice::Dice;

/// An outline around the origin that fits into a circle of 20 mm
pub(super) enum Outline {
    Circle(f64),
    /// Half axes along x and y
    Ellipse(V2),
    /// Width, height and the half axes of its round corners
    Rectangle {
        size: V2,
        round: V2,
    },
    /// Corners to the left around
    Polygon(Vec<V2>),
    /// Smooth curves, each with its two control points and its end. The first starts at the end of
    /// the last one
    Blob(Vec<[V2; 3]>),
}

/// The area that a line from the origin to a point covers while the point follows a cubic curve
fn swept(p: [V2; 4]) -> f64 {
    // the integral of x dy - y dx over products of the four weights of a cubic curve
    let [a, b, c, d] = p;
    (6.0 * a.cross(b)
        + 3.0 * a.cross(c)
        + a.cross(d)
        + 3.0 * b.cross(c)
        + 3.0 * b.cross(d)
        + 6.0 * c.cross(d))
        / 20.0
}

impl Outline {
    pub(super) fn some(d: &mut Dice) -> Self {
        match d.pick(5) {
            0 => Self::Circle(d.between(1.0, 18.0)),
            1 => {
                let r = d.between(4.0, 18.0);
                Self::Ellipse(v2(r, r * d.between(0.3, 1.0)))
            }
            2 => {
                let size = v2(d.between(4.0, 20.0), d.between(4.0, 20.0));
                let round = if d.one_in(2) {
                    v2(
                        size.x * d.between(0.05, 0.45),
                        size.y * d.between(0.05, 0.45),
                    )
                } else {
                    v2(0.0, 0.0)
                };
                Self::Rectangle { size, round }
            }
            3 => {
                let n = 3 + d.row(9);
                Self::Polygon(Self::ring(d, n))
            }
            _ => {
                let n = 3 + d.row(5);
                let ring = Self::ring(d, n);
                let at = |i: usize| ring[i % n];
                // the way at each corner is that between its neighbors, so the curves go on smoothly
                let way = |i: usize| (at(i + 1) - at(i + n - 1)) * 0.17;
                let curve = |i| [at(i) + way(i), at(i + 1) - way(i + 1), at(i + 1)];
                Self::Blob((0..n).map(curve).collect())
            }
        }
    }

    fn ring(d: &mut Dice, n: usize) -> Vec<V2> {
        let start = d.between(0.0, TAU);
        (0..n)
            .map(|i| {
                let (s, c) = sin_cos(start + TAU * i as f64 / n as f64);
                v2(c, s) * d.between(8.0, 16.0)
            })
            .collect()
    }

    pub(super) fn area(&self) -> f64 {
        match self {
            Self::Circle(r) => 0.5 * TAU * r * r,
            Self::Ellipse(r) => 0.5 * TAU * r.x * r.y,
            Self::Rectangle { size, round } => {
                size.x * size.y - (4.0 - 0.5 * TAU) * round.x * round.y
            }
            Self::Polygon(p) => {
                let next = p.iter().cycle().skip(1);
                0.5 * p.iter().zip(next).map(|(a, b)| a.cross(*b)).sum::<f64>()
            }
            Self::Blob(all) => {
                let before = all.iter().cycle().skip(all.len() - 1);
                let pieces = all.iter().zip(before);
                pieces
                    .map(|(&[a, b, to], from)| swept([from[2], a, b, to]))
                    .sum()
            }
        }
    }
}

/// The area between a chord and its arc of a circle, for an arc over an angle
pub(super) fn cap(radius: f64, angle: f64) -> f64 {
    0.5 * radius * radius * (angle - sin(angle))
}
