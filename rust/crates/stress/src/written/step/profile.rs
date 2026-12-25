//! Outlines of lines, arcs and free curves whose sizes are known as numbers

use std::f64::consts::PI;

use feruscad_kernel::trig::{atan2, sin_cos};
use feruscad_kernel::{V2, v2};

use crate::dice::Dice;

/// How an outline goes from one corner to the next
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Side {
    Line,
    Arc {
        center: V2,
        /// Counterclockwise
        is_left: bool,
    },
    /// A cubic with two controls between the corners
    Free {
        a: V2,
        b: V2,
    },
}

/// One side with its ends
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Piece {
    pub(super) from: V2,
    pub(super) to: V2,
    pub(super) side: Side,
}

/// Places and weights of the best rule with five looks, which is exact for a power of nine
const LOOKS: [(f64, f64); 5] = [
    (0.0, 0.568_888_888_888_888_9),
    (0.538_469_310_105_683_1, 0.478_628_670_499_366_47),
    (-0.538_469_310_105_683_1, 0.478_628_670_499_366_47),
    (0.906_179_845_938_664, 0.236_926_885_056_189_08),
    (-0.906_179_845_938_664, 0.236_926_885_056_189_08),
];

impl Piece {
    /// The angle where an arc starts and how far it goes, below zero for a clockwise one
    pub(super) fn span(self, center: V2, is_left: bool) -> (f64, f64) {
        let angle = |p: V2| atan2(p.y - center.y, p.x - center.x);
        let start = angle(self.from);
        let mut sweep = angle(self.to) - start;
        if is_left && sweep <= 0.0 {
            sweep += 2.0 * PI;
        } else if !is_left && sweep >= 0.0 {
            sweep -= 2.0 * PI;
        }
        (start, sweep)
    }

    /// The place at `t` from 0 to 1 and the way that the piece goes there
    fn at(self, t: f64) -> (V2, V2) {
        let (p, q) = (self.from, self.to);
        match self.side {
            Side::Line => (p + (q - p) * t, q - p),
            Side::Arc { center, is_left } => {
                let (start, sweep) = self.span(center, is_left);
                let radius = p.distance_to(center);
                let (sin, cos) = sin_cos(start + sweep * t);
                (
                    center + v2(cos, sin) * radius,
                    v2(-sin, cos) * (radius * sweep),
                )
            }
            Side::Free { a, b } => {
                let s = 1.0 - t;
                let place = p * (s * s * s)
                    + a * (3.0 * s * s * t)
                    + b * (3.0 * s * t * t)
                    + q * (t * t * t);
                let way =
                    (a - p) * (3.0 * s * s) + (b - a) * (6.0 * s * t) + (q - b) * (3.0 * t * t);
                (place, way)
            }
        }
    }

    /// The sum of a quantity along the piece
    fn sum(self, of: impl Fn(V2, V2) -> f64) -> f64 {
        // an arc is no polynomial, but in short steps the rule is as exact as the numbers
        let steps = 8;
        let half = 0.5 / f64::from(steps);
        let step = |i: i32| {
            let middle = (f64::from(i) + 0.5) / f64::from(steps);
            LOOKS.iter().map(move |&(x, w)| (middle + half * x, w))
        };
        (0..steps)
            .flat_map(step)
            .map(|(t, w)| {
                let (p, way) = self.at(t);
                w * half * of(p, way)
            })
            .sum()
    }

    fn distance(self, p: V2) -> f64 {
        match self.side {
            Side::Line => {
                let way = self.to - self.from;
                let t = ((p - self.from).dot(way) / way.dot(way)).clamp(0.0, 1.0);
                p.distance_to(self.from + way * t)
            }
            Side::Arc { center, is_left } => {
                let (start, sweep) = self.span(center, is_left);
                let mut along = atan2(p.y - center.y, p.x - center.x) - start;
                if is_left && along < 0.0 {
                    along += 2.0 * PI;
                } else if !is_left && along > 0.0 {
                    along -= 2.0 * PI;
                }
                if along.abs() <= sweep.abs() {
                    (p.distance_to(center) - self.from.distance_to(center)).abs()
                } else {
                    p.distance_to(self.from).min(p.distance_to(self.to))
                }
            }
            Side::Free { .. } => {
                let gap = |t: f64| p.distance_to(self.at(t).0);
                let rows = 24;
                let best = (0..=rows).min_by(|&i, &j| {
                    gap(f64::from(i) / f64::from(rows))
                        .total_cmp(&gap(f64::from(j) / f64::from(rows)))
                });
                let middle = f64::from(best.unwrap_or(0)) / f64::from(rows);
                let step = 1.0 / f64::from(rows);
                let (mut low, mut high) = ((middle - step).max(0.0), (middle + step).min(1.0));
                for _ in 0..40 {
                    let third = (high - low) / 3.0;
                    if gap(low + third) < gap(high - third) {
                        high -= third;
                    } else {
                        low += third;
                    }
                }
                gap((low + high) / 2.0).min(gap(middle))
            }
        }
    }

    pub(super) fn reversed(self) -> Self {
        let side = match self.side {
            Side::Line => Side::Line,
            Side::Arc { center, is_left } => Side::Arc {
                center,
                is_left: !is_left,
            },
            Side::Free { a, b } => Side::Free { a: b, b: a },
        };
        Self {
            from: self.to,
            to: self.from,
            side,
        }
    }
}

/// The distance to the nearest piece
pub(super) fn distance(all: &[Piece], p: V2) -> f64 {
    let gaps = all.iter().map(|piece| piece.distance(p));
    gaps.fold(f64::INFINITY, f64::min)
}

/// The area that the pieces have on their left
pub(super) fn area(all: &[Piece]) -> f64 {
    let sums = all.iter().map(|p| p.sum(|at, way| at.cross(way) / 2.0));
    sums.sum()
}

/// The volume that the pieces leave behind when they turn around the y axis
pub(super) fn turned_volume(all: &[Piece]) -> f64 {
    let sums = all.iter().map(|p| p.sum(|at, way| at.x * at.x * way.y));
    PI * sums.sum::<f64>()
}

/// An arc between two corners that leaves the line by a part of its length, to the right for a part
/// above zero
fn arc(from: V2, to: V2, part: f64) -> Side {
    let way = to - from;
    let height = part.abs();
    // the radius for a chord of one
    let radius = height / 2.0 + 0.125 / height;
    let middle = from + way * 0.5;
    // the center lies on the other side of the chord than the arc
    let side = if part > 0.0 { 1.0 } else { -1.0 };
    Side::Arc {
        center: middle + way.left() * (side * (radius - height)),
        is_left: part > 0.0,
    }
}

/// A free curve between two corners that leaves the line by less than a part of its length
fn free(d: &mut Dice, from: V2, to: V2, part: f64) -> Side {
    let way = to - from;
    let mut control = |t: f64| from + way * t + way.left() * d.between(-part, part);
    let (a, b) = (control(1.0 / 3.0), control(2.0 / 3.0));
    Side::Free { a, b }
}

/// The pieces between corners in a row, each with the side that `side` makes of its ends
fn joined(corners: &[V2], mut side: impl FnMut(V2, V2) -> Side) -> Vec<Piece> {
    let pairs = corners.windows(2);
    pairs
        .map(|w| Piece {
            from: w[0],
            to: w[1],
            side: side(w[0], w[1]),
        })
        .collect()
}

/// A wall from one height to another, `widths` wide at even steps. Its bent parts stay within `room`
/// of the straight way
fn wall(d: &mut Dice, widths: &[f64], [floor, roof]: [f64; 2], room: f64) -> Vec<Piece> {
    let last = (widths.len() - 1) as f64;
    let corners: Vec<V2> = (widths.iter().enumerate())
        .map(|(i, &r)| v2(r, floor + (roof - floor) * (i as f64 / last)))
        .collect();
    joined(&corners, |from, to| {
        let most = (room / from.distance_to(to)).min(0.1);
        let side = match d.pick(4) {
            0 => free(d, from, to, most),
            1 => {
                let side = arc(from, to, most * d.between(0.3, 1.0) * d.sign());
                // a tube that reaches its own axis is no plain ring
                match side {
                    Side::Arc { center, .. } if center.x < 1.05 * from.distance_to(center) => {
                        Side::Line
                    }
                    side => side,
                }
            }
            _ => Side::Line,
        };
        // a bend beside a nearly level way could cross the floor, the roof or the next piece
        let piece = Piece { from, to, side };
        let stays = (1..32).all(|i| {
            let y = piece.at(f64::from(i) / 32.0).0.y;
            (from.y..=to.y).contains(&y)
        });
        if stays { side } else { Side::Line }
    })
}

fn lines(corners: &[V2]) -> Vec<Piece> {
    joined(corners, |_, _| Side::Line)
}

/// An outline to turn around the y axis, with the material on its left. It starts and ends on the
/// axis or goes around
pub(super) fn to_turn(d: &mut Dice) -> Vec<Piece> {
    let radius = d.between(2.0, 20.0);
    let height = d.between(1.0, 30.0);
    let widths = |d: &mut Dice, low: f64, high: f64| -> Vec<f64> {
        let mut last = radius * d.between(low, high);
        (0..2 + d.row(3))
            .map(|_| {
                if !d.one_in(3) {
                    last = radius * d.between(low, high);
                }
                last
            })
            .collect()
    };
    match d.pick(6) {
        // a ball
        0 => vec![Piece {
            from: v2(0.0, -radius),
            to: v2(0.0, radius),
            side: Side::Arc {
                center: v2(0.0, 0.0),
                is_left: true,
            },
        }],
        // a ball with flat ends
        1 => {
            let (low, high) = (-radius * d.between(0.1, 0.9), radius * d.between(0.1, 0.9));
            let at = |y: f64| v2(((radius - y) * (radius + y)).sqrt(), y);
            let ends = [v2(0.0, low), at(low), at(high), v2(0.0, high)];
            let mut all = lines(&ends);
            all[1].side = Side::Arc {
                center: v2(0.0, 0.0),
                is_left: true,
            };
            all
        }
        // a ring, in two halves
        2 => {
            let tube = radius * d.between(0.1, 0.8);
            let center = v2(radius, d.between(-5.0, 5.0));
            let ends = [center + v2(tube, 0.0), center - v2(tube, 0.0)];
            let side = Side::Arc {
                center,
                is_left: true,
            };
            let [from, to] = ends;
            let half = Piece { from, to, side };
            let other = Piece {
                from: to,
                to: from,
                side,
            };
            vec![half, other]
        }
        // a cone with its tip
        3 => {
            let (floor, tip) = (v2(0.0, 0.0), v2(0.0, height));
            let mut all = lines(&[floor, v2(radius, 0.0), tip]);
            if d.one_in(2) {
                // with its tip below
                for p in &mut all {
                    let flip = |c: V2| v2(c.x, -c.y);
                    *p = Piece {
                        from: flip(p.from),
                        to: flip(p.to),
                        side: p.side,
                    }
                    .reversed();
                }
                all.reverse();
            }
            all
        }
        // a tube
        4 => {
            let (outside, inside) = (widths(d, 0.7, 1.0), widths(d, 0.2, 0.5));
            // a fifth of the radius lies between the two walls
            let room = 0.09 * radius;
            let mut all = wall(d, &outside, [0.0, height], room);
            let bore = wall(d, &inside, [0.0, height], room);
            let bore: Vec<Piece> = bore.into_iter().rev().map(Piece::reversed).collect();
            let row = |from: V2, to: V2| Piece {
                from,
                to,
                side: Side::Line,
            };
            all.push(row(all[all.len() - 1].to, bore[0].from));
            let first = all[0].from;
            all.extend(bore);
            all.push(row(all[all.len() - 1].to, first));
            all
        }
        // a bar
        _ => {
            let widths = widths(d, 0.5, 1.0);
            let floor = d.between(-10.0, 10.0);
            let side = wall(d, &widths, [floor, floor + height], 0.2 * radius);
            let (first, last) = (side[0].from, side[side.len() - 1].to);
            let mut all = lines(&[v2(0.0, first.y), first]);
            all.extend(side);
            all.extend(lines(&[last, v2(0.0, last.y)]));
            all
        }
    }
}

/// An outline around the origin to pull along the third axis, and maybe a round hole in it, which
/// runs the other way
pub(super) fn to_pull(d: &mut Dice) -> Vec<Vec<Piece>> {
    let radius = d.between(2.0, 20.0);
    let count = 3 + d.row(5);
    let mut corners: Vec<V2> = (0..count)
        .map(|i| {
            let angle = 2.0 * PI * (i as f64 + d.between(-0.15, 0.15)) / count as f64;
            let (sin, cos) = sin_cos(angle);
            v2(cos, sin) * (radius * d.between(0.75, 1.0))
        })
        .collect();
    corners.push(corners[0]);
    let outside = joined(&corners, |from, to| match d.pick(4) {
        0 => free(d, from, to, 0.1),
        1 => arc(from, to, d.between(0.02, 0.07) * d.sign()),
        _ => Side::Line,
    });
    let mut all = vec![outside];
    if d.one_in(3) {
        let size = radius * d.between(0.05, 0.2);
        let side = Side::Arc {
            center: v2(0.0, 0.0),
            is_left: false,
        };
        let (from, to) = (v2(size, 0.0), v2(-size, 0.0));
        all.push(vec![
            Piece { from, to, side },
            Piece {
                from: to,
                to: from,
                side,
            },
        ]);
    }
    all
}

/// How far from the origin the pieces go at most, or a little more
pub(super) fn reach(all: &[Piece]) -> f64 {
    let far = |p: &Piece| match p.side {
        Side::Free { a, b } => p.from.len().max(a.len()).max(b.len()),
        Side::Arc { center, .. } => center.len() + p.from.distance_to(center),
        Side::Line => p.from.len(),
    };
    all.iter().map(far).fold(0.0, f64::max)
}
