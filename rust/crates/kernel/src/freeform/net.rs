//! Pieces of a surface, each a polynomial or a quotient of two, and places on them

use crate::tolerance::JOIN;
use crate::vector::{ORIGIN, V3};

/// The highest degree of a free surface
pub(crate) const MOST_DEGREE: usize = 9;

/// Which way through a net: the rows, or the columns
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Lines {
    Rows,
    Columns,
}

/// The first or the last of the lines
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum End {
    First,
    Last,
}

/// A control point times its weight, and the weight
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Pole {
    pub(crate) at: V3,
    pub(crate) weight: f64,
}

impl Pole {
    pub(crate) const NONE: Self = Self {
        at: ORIGIN,
        weight: 0.0,
    };

    /// A control point that pulls as much as all others
    pub(crate) fn plain(at: V3) -> Self {
        Self { at, weight: 1.0 }
    }

    /// Where the control point lies
    pub(crate) fn place(self) -> V3 {
        self.at * (1.0 / self.weight)
    }

    #[inline]
    pub(crate) fn add(&mut self, q: Self, k: f64) {
        self.at = self.at + q.at * k;
        self.weight += q.weight * k;
    }

    pub(crate) fn mix(self, q: Self, t: f64) -> Self {
        Self {
            at: self.at * (1.0 - t) + q.at * t,
            weight: self.weight * (1.0 - t) + q.weight * t,
        }
    }
}

/// The shares of the poles of one piece at a place on it, and how fast they change and turn
#[derive(Clone, Copy, Debug)]
pub(crate) struct Shares {
    pub(crate) piece: usize,
    pub(crate) value: [f64; MOST_DEGREE + 1],
    first: [f64; MOST_DEGREE + 1],
    second: [f64; MOST_DEGREE + 1],
}

impl Shares {
    /// Bernstein polynomials of a degree at `t` from 0 to 1, with their derivatives
    pub(crate) fn new(degree: usize, piece: usize, t: f64) -> Self {
        debug_assert!((1..=MOST_DEGREE).contains(&degree));
        let mut out = Self {
            piece,
            value: [0.0; MOST_DEGREE + 1],
            first: [0.0; MOST_DEGREE + 1],
            second: [0.0; MOST_DEGREE + 1],
        };
        out.value[0] = 1.0;
        for d in 1..=degree {
            let value = out.value;
            let below = |i: usize, back: usize| if i >= back { value[i - back] } else { 0.0 };
            // the derivatives come from the polynomials one and two degrees lower
            if d == degree {
                for i in 0..=d {
                    let own = if i < d { value[i] } else { 0.0 };
                    out.first[i] = d as f64 * (below(i, 1) - own);
                }
            }
            if d + 1 == degree {
                let k = (degree * d) as f64;
                for i in 0..=degree {
                    let mut sum = 0.0;
                    if i >= 2 {
                        sum += value[i - 2];
                    }
                    if i >= 1 && i <= d {
                        sum -= 2.0 * value[i - 1];
                    }
                    if i < d {
                        sum += value[i];
                    }
                    out.second[i] = k * sum;
                }
            }
            for i in (0..=d).rev() {
                let before = if i > 0 { value[i - 1] * t } else { 0.0 };
                let own = if i < d { value[i] * (1.0 - t) } else { 0.0 };
                out.value[i] = before + own;
            }
        }
        out
    }

    /// The way through the piece that the shares belong to
    pub(crate) fn way(&self, degree: usize) -> f64 {
        let sum = (1..=degree).fold(0.0, |sum, i| sum + self.value[i] * i as f64);
        sum / degree as f64
    }
}

/// A piece of a line of a net, and the way through it from 0 to 1
#[derive(Clone, Copy, Debug)]
pub(crate) struct Spot {
    pub(crate) piece: usize,
    pub(crate) way: f64,
}

/// The piece at a share of the whole way, and the share of the way through it
pub(crate) fn spot_at(stops: &[f64], share: f64) -> Spot {
    let mut piece = 0;
    while piece + 2 < stops.len() && stops[piece + 1] <= share {
        piece += 1;
    }
    let (from, to) = (stops[piece], stops[piece + 1]);
    Spot {
        piece,
        way: ((share - from) / (to - from)).clamp(0.0, 1.0),
    }
}

/// Pieces of a surface, each a polynomial or a quotient of two
///
/// `poles` has `along` numbers per row. Neighbors share the poles on their border, so `m` pieces of
/// degree `d` take `m d + 1` rows. `stops_up` and `stops_along` tell where the pieces begin and end,
/// for rows and columns
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Net {
    pub(crate) poles: Vec<Pole>,
    pub(crate) along: usize,
    pub(crate) up: usize,
    pub(crate) degree_up: usize,
    pub(crate) degree_along: usize,
    pub(crate) stops_up: Vec<f64>,
    pub(crate) stops_along: Vec<f64>,
}

/// The poles of all columns at one place along them, with their slopes and bends
pub(crate) struct Line {
    pub(crate) value: Vec<Pole>,
    first: Vec<Pole>,
    second: Vec<Pole>,
}

/// Place, slopes and bends of a surface, by the way through its piece from 0 to 1
///
/// `along` grows within a row and `up` from row to row
#[derive(Clone, Copy, Debug)]
pub(crate) struct Look {
    pub(crate) at: V3,
    pub(crate) along: V3,
    pub(crate) up: V3,
    pub(crate) along2: V3,
    pub(crate) both: V3,
    pub(crate) up2: V3,
}

impl Net {
    /// How many pieces the columns and the rows have
    pub(crate) fn pieces_up(&self) -> usize {
        self.stops_up.len() - 1
    }

    pub(crate) fn pieces_along(&self) -> usize {
        self.stops_along.len() - 1
    }

    pub(crate) fn pole(&self, row: usize, column: usize) -> Pole {
        self.poles[row * self.along + column]
    }

    pub(crate) fn line(&self, s: &Shares) -> Line {
        let mut l = Line {
            value: vec![Pole::NONE; self.along],
            first: vec![Pole::NONE; self.along],
            second: vec![Pole::NONE; self.along],
        };
        for i in 0..=self.degree_up {
            let row = (s.piece * self.degree_up + i) * self.along;
            for (c, &p) in self.poles[row..row + self.along].iter().enumerate() {
                l.value[c].add(p, s.value[i]);
                l.first[c].add(p, s.first[i]);
                l.second[c].add(p, s.second[i]);
            }
        }
        l
    }

    /// Whether the first or the last of the rows, or of the columns, is one point again and again
    pub(crate) fn is_tip(&self, lines: Lines, end: End) -> bool {
        let (count, last) = match lines {
            Lines::Rows => (self.along, self.up - 1),
            Lines::Columns => (self.up, self.along - 1),
        };
        let line = if end == End::First { 0 } else { last };
        let place = |i: usize| match lines {
            Lines::Rows => self.pole(line, i).place(),
            Lines::Columns => self.pole(i, line).place(),
        };
        let first = place(0);
        (1..count).all(|i| (first - place(i)).len() <= JOIN)
    }

    /// Whether each of the rows, or of the columns, ends where it starts
    ///
    /// Weights shift the places along a line, so they have to agree too, up to a factor for the
    /// whole line
    pub(crate) fn is_welded(&self, lines: Lines) -> bool {
        let count = match lines {
            Lines::Rows => self.up,
            Lines::Columns => self.along,
        };
        let mut ratio = 0.0;
        for i in 0..count {
            let (p, q) = match lines {
                Lines::Rows => (self.pole(i, 0), self.pole(i, self.along - 1)),
                Lines::Columns => (self.pole(0, i), self.pole(self.up - 1, i)),
            };
            if (p.place() - q.place()).len() > JOIN {
                return false;
            }
            let own = p.weight / q.weight;
            if i == 0 {
                ratio = own;
            }
            if (own - ratio).abs() > 1e-9 * ratio {
                return false;
            }
        }
        true
    }

    /// Whether some poles pull more than others
    pub(crate) fn is_weighted(&self) -> bool {
        let first = self.poles[0].weight;
        self.poles
            .iter()
            .any(|p| (p.weight - first).abs() > 1e-12 * p.weight)
    }
}

impl Line {
    pub(crate) fn look(&self, degree: usize, s: &Shares) -> Look {
        let [mut p, mut pc, mut pcc, mut pr, mut pcr, mut prr] = [Pole::NONE; 6];
        for j in 0..=degree {
            let c = s.piece * degree + j;
            p.add(self.value[c], s.value[j]);
            pc.add(self.value[c], s.first[j]);
            pcc.add(self.value[c], s.second[j]);
            pr.add(self.first[c], s.value[j]);
            pcr.add(self.first[c], s.first[j]);
            prr.add(self.second[c], s.value[j]);
        }
        // the rule for quotients, as the poles are times their weights
        let k = 1.0 / p.weight;
        let at = p.at * k;
        let along = (pc.at - at * pc.weight) * k;
        let up = (pr.at - at * pr.weight) * k;
        Look {
            at,
            along,
            up,
            along2: (pcc.at - along * (2.0 * pc.weight) - at * pcc.weight) * k,
            both: (pcr.at - along * pr.weight - up * pc.weight - at * pcr.weight) * k,
            up2: (prr.at - up * (2.0 * pr.weight) - at * prr.weight) * k,
        }
    }
}

/// How a surface bends at one place, seen from its front
///
/// `along`, `up` and `both` say how fast it leaves its plane, and the `turn` ones how fast its front
/// turns, both by the way through the piece. `least` and `most` are its two main curvatures, above
/// zero where it bends to the front
#[derive(Clone, Copy, Debug)]
pub(crate) struct Bends {
    pub(crate) along: f64,
    pub(crate) up: f64,
    pub(crate) both: f64,
    pub(crate) along_turn: f64,
    pub(crate) up_turn: f64,
    pub(crate) both_turn: f64,
    pub(crate) least: f64,
    pub(crate) most: f64,
}

impl Look {
    /// The direction in front of the surface. `None` where the slopes give no plane
    pub(crate) fn front(&self) -> Option<V3> {
        let n = self.along.cross(self.up);
        // at a tip the points only differ by rounding, and that has a direction too
        if self.along.len() <= JOIN || self.up.len() <= JOIN {
            return None;
        }
        let size = self.along.len() * self.up.len();
        (n.len() > 1e-7 * size).then(|| n.unit())
    }

    pub(crate) fn bends(&self, front: V3) -> Bends {
        let (e, f, g) = (
            self.along.dot(self.along),
            self.along.dot(self.up),
            self.up.dot(self.up),
        );
        let (a, b, c) = (
            self.along2.dot(front),
            self.both.dot(front),
            self.up2.dot(front),
        );
        let size = e * g - f * f;
        let mean = (e * c - 2.0 * f * b + g * a) / (2.0 * size);
        let spread = (mean * mean - (a * c - b * b) / size).max(0.0).sqrt();
        Bends {
            along: a,
            up: c,
            both: b,
            along_turn: (a * a * g - 2.0 * a * b * f + b * b * e) / size,
            up_turn: (b * b * g - 2.0 * b * c * f + c * c * e) / size,
            both_turn: (a * b * g - a * c * f - b * b * f + b * c * e) / size,
            least: mean - spread,
            most: mean + spread,
        }
    }
}
