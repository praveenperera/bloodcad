//! The place on a curve that is nearest to a point

use super::{Curve, MEET, arc_places, is_round};
use crate::trig::{atan, atan2, sin_cos, tan};
use crate::vector::V2;

/// A place on a curve. `t` runs from 0 to 1 along it
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OnCurve {
    /// How far along the curve, from 0 to 1
    pub t: f64,
    /// The point there
    pub at: V2,
    /// How far it is from the point that was asked for
    pub distance: f64,
}

impl Curve {
    /// The place on the curve that is nearest to `p`
    pub fn nearest(self, p: V2) -> OnCurve {
        let start = self.from_point();
        let mut best = OnCurve {
            t: 0.0,
            at: start,
            distance: (start - p).len(),
        };
        for t in self.near_places(p).into_iter().chain([1.0]) {
            let at = self.at(t);
            let distance = (at - p).len();
            if distance < best.distance {
                best = OnCurve { t, at, distance };
            }
        }
        best
    }

    /// Whether `p` lies on the curve, within 0.00002 mm
    pub fn holds(self, p: V2) -> bool {
        self.nearest(p).distance <= MEET
    }

    /// Places where the way to `p` stands at a right angle to the curve, and maybe others
    fn near_places(self, p: V2) -> Vec<f64> {
        match self {
            Self::Line { from, to } => {
                let d = to - from;
                vec![((p - from).dot(d) / d.dot(d)).clamp(0.0, 1.0)]
            }
            Self::Arc {
                center,
                u,
                v,
                start,
                sweep,
                ..
            } if is_round(u, v) => {
                let way = p - center;
                let mut found = arc_places(start, sweep, atan2(way.dot(v), way.dot(u)));
                found.retain(|&t| t > 0.0 && t < 1.0);
                found
            }
            Self::Arc { .. } | Self::Bezier { .. } => {
                let settle = |(mut low, mut high): (f64, f64)| {
                    if low < high {
                        for _ in 0..52 {
                            let mid = 0.5 * (low + high);
                            if self.velocity(mid).dot(self.raw(mid) - p) > 0.0 {
                                high = mid;
                            } else {
                                low = mid;
                            }
                        }
                    }
                    0.5 * (low + high)
                };
                self.near_ranges(p).into_iter().map(settle).collect()
            }
        }
    }

    /// Ranges of a Bezier or an elliptical arc in which the distance to `p` stops falling exactly
    /// once
    ///
    /// The velocity times the way from `p` is a polynomial of the fifth degree on a Bezier. On an
    /// ellipse it is one of the fourth degree in the tangent of half the angle
    fn near_ranges(self, p: V2) -> Vec<(f64, f64)> {
        let mut out = Vec::new();
        match self {
            Self::Bezier { from, a, b, to } => {
                let w = [from - p, a - p, b - p, to - p];
                let d = [a - from, b - a, to - b];
                let controls = [
                    w[0].dot(d[0]),
                    (2.0 * w[0].dot(d[1]) + 3.0 * w[1].dot(d[0])) / 5.0,
                    (w[0].dot(d[2]) + 6.0 * w[1].dot(d[1]) + 3.0 * w[2].dot(d[0])) / 10.0,
                    (3.0 * w[1].dot(d[2]) + 6.0 * w[2].dot(d[1]) + w[3].dot(d[0])) / 10.0,
                    (3.0 * w[2].dot(d[2]) + 2.0 * w[3].dot(d[1])) / 5.0,
                    w[3].dot(d[2]),
                ];
                rises(controls, &mut out);
            }
            Self::Arc {
                center,
                u,
                v,
                start,
                sweep,
                ..
            } => {
                // the tangent of half the angle needs pieces well below half a turn
                let pieces = (sweep.abs() / 1.6).ceil().max(1.0);
                let turn = sweep / pieces;
                let end = tan(turn / 2.0);
                let w = center - p;
                let way = if sweep < 0.0 { -1.0 } else { 1.0 };
                for i in 0..pieces as u32 {
                    let i = f64::from(i);
                    let (s, k) = sin_cos(start + turn * i);
                    let x = u * k + v * s;
                    let y = v * k - u * s;
                    let (wx, wy, xy, more) = (w.dot(x), w.dot(y), x.dot(y), y.dot(y) - x.dot(x));
                    // powers of the tangent, from 0 at the start of the piece to 1 at its end
                    let a1 = (2.0 * more - 2.0 * wx) * end;
                    let a2 = -6.0 * xy * end * end;
                    let a3 = (-2.0 * more - 2.0 * wx) * end * end * end;
                    let a4 = (xy - wy) * end * end * end * end;
                    let a0 = wy + xy;
                    let controls = [
                        way * a0,
                        way * (a0 + a1 / 5.0),
                        way * (a0 + a1 * 0.4 + a2 / 10.0),
                        way * (a0 + a1 * 0.6 + a2 * 0.3 + a3 / 10.0),
                        way * (a0 + a1 * 0.8 + a2 * 0.6 + a3 * 0.4 + a4 / 5.0),
                        way * (a0 + a1 + a2 + a3 + a4),
                    ];
                    let mut found = Vec::new();
                    rises(controls, &mut found);
                    for (from, to) in found {
                        let low = 2.0 * atan(end * from) / turn;
                        let high = 2.0 * atan(end * to) / turn;
                        out.push(((i + low) / pieces, (i + high) / pieces));
                    }
                }
            }
            Self::Line { .. } => {}
        }
        out
    }
}

/// Ranges between 0 and 1 in which a polynomial rises through zero exactly once, by its control
/// values
///
/// It has at most as many zeros in a range as its control values there change their sign, and
/// exactly one if they change once. So no two zeros can hide in one range, however close they are
fn rises(values: [f64; 6], out: &mut Vec<(f64, f64)>) {
    let mut stack = vec![(values, 0.0, 1.0)];
    while let Some((b, low, high)) = stack.pop() {
        let mut changes = 0;
        let (mut first, mut last) = (0.0, 0.0);
        for x in b {
            if x == 0.0 {
                continue;
            }
            if last == 0.0 {
                first = x;
            } else if (last > 0.0) != (x > 0.0) {
                changes += 1;
            }
            last = x;
        }
        // a zero right between two ranges belongs to neither
        if b[5] == 0.0 {
            out.push((high, high));
        }
        if changes == 0 || changes == 1 && first > 0.0 {
            continue;
        }
        if changes == 1 && b[0] != 0.0 && b[5] != 0.0 {
            out.push((low, high));
            continue;
        }
        let mid = 0.5 * (low + high);
        if high - low < 1e-10 {
            // zeros this close together are one place
            out.push((mid, mid));
            continue;
        }
        let (mut left, mut right) = (b, b);
        for i in 1..6 {
            left[i - 1] = right[0];
            for k in 0..6 - i {
                right[k] = 0.5 * (right[k] + right[k + 1]);
            }
        }
        left[5] = right[0];
        stack.push((left, low, mid));
        stack.push((right, mid, high));
    }
}
