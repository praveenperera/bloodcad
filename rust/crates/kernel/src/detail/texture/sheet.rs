//! A net in space, whose cells join into larger triangles where the picture and the surface are
//! flat enough
//!
//! All triangles are halves of squares, cut in half again and again, so they always fit their
//! neighbors

use super::super::lean::Upright;
use super::net::Rise;
use crate::skin::turned::space_blend;
use crate::tolerance::JOIN;
use crate::vector::V3;

/// The most cells along the side of a square that becomes two triangles. A power of 2
const MOST_JOINED: usize = 64;

/// A corner of a cell, counted from the lower left corner of the net
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Corner {
    pub(super) i: usize,
    pub(super) j: usize,
}

impl Corner {
    fn new(i: usize, j: usize) -> Self {
        Self { i, j }
    }

    fn moved(self, i: usize, j: usize) -> Self {
        Self::new(self.i + i, self.j + j)
    }
}

/// An edge of the net
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Side {
    Low,
    High,
    Left,
    Right,
}

/// A square of cells, from its lower left corner
#[derive(Clone, Copy, Debug)]
struct Square {
    at: Corner,
    size: usize,
}

impl Square {
    /// The corners around it, counterclockwise from the lower left one
    fn corners(self) -> [Corner; 4] {
        let s = self.size;
        [(0, 0), (s, 0), (s, s), (0, s)].map(|(i, j)| self.at.moved(i, j))
    }

    /// The middles of its sides, each between the corner of its number and the next one
    fn side_middles(self) -> [Corner; 4] {
        let (s, half) = (self.size, self.size / 2);
        [(half, 0), (s, half), (half, s), (0, half)].map(|(i, j)| self.at.moved(i, j))
    }

    fn middle(self) -> Corner {
        self.at.moved(self.size / 2, self.size / 2)
    }

    /// Its two halves
    ///
    /// Squares side by side have their diagonals the other way around, so that those of each four
    /// meet in their middle
    fn halves(self) -> [Half; 2] {
        let [low, right, high, left] = self.corners();
        let half = |a: Corner, b: Corner, c: Corner| Half { a, b, c };
        if (self.at.i / self.size + self.at.j / self.size).is_multiple_of(2) {
            [half(high, low, right), half(low, high, left)]
        } else {
            [half(right, left, low), half(left, right, high)]
        }
    }
}

/// Half of a square of cells. The long side runs from `a` to `b`, with `c` on its left
#[derive(Clone, Copy, Debug)]
struct Half {
    a: Corner,
    b: Corner,
    c: Corner,
}

impl Half {
    /// The middle of the long side, or nothing for half a cell
    fn middle(self) -> Option<Corner> {
        let (i, j) = (self.a.i + self.b.i, self.a.j + self.b.j);
        let is_corner = i.is_multiple_of(2) && j.is_multiple_of(2);
        is_corner.then(|| Corner::new(i / 2, j / 2))
    }
}

/// How cells may join
pub(super) struct Limits {
    /// How far they may lie from the triangle
    pub(super) chord: f64,
    /// How far they may slide along it
    pub(super) slide: f64,
    /// The direction out of the surface at each point of the net
    pub(super) out: Vec<V3>,
    /// The least cosine between two of them in one triangle
    pub(super) turn: f64,
}

/// A net in space
pub(super) struct Sheet {
    pub(super) across: usize,
    pub(super) up: usize,
    /// Whether the last column is the first one again
    pub(super) closes: bool,
    pub(super) rise: Rise,
    /// The points of each row, with both ends
    pub(super) points: Vec<V3>,
    /// For each cell, whether its crease runs from its first corner to the opposite one
    pub(super) rising: Vec<bool>,
}

/// Which corners of a sheet stay, by the numbers that [`Sheet::corner`] gives
pub(super) type Kept = Vec<bool>;

impl Sheet {
    pub(super) fn index(&self, c: Corner) -> usize {
        c.j * (self.across + 1) + c.i
    }

    /// The number of a corner, the same on both sides of a seam
    fn corner(&self, c: Corner) -> usize {
        self.index(Corner {
            i: if self.closes { c.i % self.across } else { c.i },
            j: if self.rise.closes() {
                c.j % self.up
            } else {
                c.j
            },
        })
    }

    /// The number of a point, one for a whole tip
    pub(super) fn id(&self, c: Corner) -> usize {
        let is_at_tip = match self.rise {
            Rise::Closes => false,
            Rise::Ends(tips) => (c.j == 0 && tips.low) || (c.j == self.up && tips.high),
        };
        if is_at_tip {
            self.index(Corner::new(0, c.j))
        } else {
            self.corner(c)
        }
    }

    /// The largest squares that cover the net. Each starts at a multiple of its size
    fn squares(&self) -> Vec<Square> {
        let mut out = Vec::new();
        let mut open = Vec::new();
        for j in 0..self.up.div_ceil(MOST_JOINED) {
            for i in 0..self.across.div_ceil(MOST_JOINED) {
                open.push(Square {
                    at: Corner::new(i * MOST_JOINED, j * MOST_JOINED),
                    size: MOST_JOINED,
                });
            }
        }
        while let Some(square) = open.pop() {
            let Square { at, size } = square;
            if at.i >= self.across || at.j >= self.up {
                continue;
            }
            if at.i + size <= self.across && at.j + size <= self.up {
                out.push(square);
                continue;
            }
            let half = size / 2;
            for (i, j) in [(0, 0), (half, 0), (0, half), (half, half)] {
                open.push(Square {
                    at: at.moved(i, j),
                    size: half,
                });
            }
        }
        out
    }

    /// The squares of a size that lie on the net as a whole, row by row
    fn grid(&self, size: usize) -> impl Iterator<Item = Square> + use<> {
        let (columns, rows) = (self.across / size, self.up / size);
        (0..rows).flat_map(move |y| {
            (0..columns).map(move |x| Square {
                at: Corner::new(x * size, y * size),
                size,
            })
        })
    }

    /// Whether the cells below a triangle lie too far from it
    ///
    /// A place may slide along the triangle as long as its height is right, counted along the
    /// direction out of the surface. On an open edge of the net it may not slide, or the edge would
    /// move. Between the corners and the middles of the cells everything is straight, so no other
    /// places can lie farther away
    fn strays(&self, h: Half, limits: &Limits) -> bool {
        let out = limits.out[self.index(h.c)];
        let turns = |a: V3, b: V3| a.dot(b) < limits.turn;
        if turns(limits.out[self.index(h.a)], limits.out[self.index(h.b)]) {
            return true;
        }
        let from = self.points[self.index(h.c)];
        let u = self.points[self.index(h.a)] - from;
        let v = self.points[self.index(h.b)] - from;
        let normal = u.cross(v);
        let size = normal.dot(out).abs();
        // half steps, so that the middles of cells have whole numbers too
        let half_steps = |c: Corner| (2 * c.i as i64, 2 * c.j as i64);
        let (ci, cj) = half_steps(h.c);
        let arm = |to: Corner| {
            let (i, j) = half_steps(to);
            ((i - ci) / 2, (j - cj) / 2)
        };
        let ((ai, aj), (bi, bj)) = (arm(h.a), arm(h.b));
        let whole = 2 * (ai * ai + aj * aj);
        let reach = |from: i64, a: i64, b: i64| {
            let (low, high) = (a.min(b).min(0), a.max(b).max(0));
            (from + 2 * low, from + 2 * high)
        };
        let ((low_i, high_i), (low_j, high_j)) = (reach(ci, ai, bi), reach(cj, aj, bj));
        let chord = limits.chord.max(JOIN);
        let slide = limits.slide.max(chord);
        let (last_x, last_y) = (2 * self.across as i64, 2 * self.up as i64);
        let on_edge = |x: i64, y: i64| {
            (!self.closes && (x == 0 || x == last_x))
                || (y == 0 && self.rise.has_low_edge())
                || (y == last_y && self.rise.has_high_edge())
        };
        for y in low_j..=high_j {
            for x in (low_i + (y - low_j) % 2..=high_i).step_by(2) {
                let (di, dj) = (x - ci, y - cj);
                let (p, q) = (di * ai + dj * aj, di * bi + dj * bj);
                if p < 0 || q < 0 || p + q > whole {
                    continue;
                }
                let (col, row) = (x as usize, y as usize);
                let is_corner = x % 2 == 0 && y % 2 == 0;
                if is_corner {
                    let here = self.index(Corner::new(col / 2, row / 2));
                    if turns(limits.out[here], out) {
                        return true;
                    }
                }
                let share = |n: i64| n as f64 / whole as f64;
                let off = self.place(col, row) - from - u * share(p) - v * share(q);
                let far = off.dot(off);
                if far > slide * slide || (far > chord * chord && on_edge(x, y)) {
                    return true;
                }
                let has_size = size > 0.0;
                if far > chord * chord && (!has_size || off.dot(normal).abs() > chord * size) {
                    return true;
                }
            }
        }
        false
    }

    /// A corner or the middle of a cell, counted in half steps
    fn place(&self, x: usize, y: usize) -> V3 {
        let at = self.index(Corner::new(x / 2, y / 2));
        if x.is_multiple_of(2) {
            return self.points[at];
        }
        let (p, q) = if self.rising[(y / 2) * self.across + x / 2] {
            (at, at + self.across + 2)
        } else {
            (at + 1, at + self.across + 1)
        };
        space_blend(self.points[p], self.points[q], 0.5)
    }

    /// How far the steepest cell leans out over the ones below it, in degrees from upright
    pub(super) fn steepest_lean(&self, upright: Upright) -> f64 {
        let cells = self.grid(1).zip(&self.rising);
        upright.steepest(cells.flat_map(|(cell, &rising)| {
            let [a, b, c, d] = cell.corners().map(|c| self.points[self.index(c)]);
            let triangles = if rising {
                [[a, b, c], [a, c, d]]
            } else {
                [[a, b, d], [b, c, d]]
            };
            triangles.map(|[a, b, c]| (b - a).cross(c - a))
        }))
    }

    /// The corners that have to stay for the triangles to follow the net within some limits
    pub(super) fn sifted(&self, limits: &Limits) -> Kept {
        let mut kept = vec![false; self.points.len()];
        self.sift(Some(limits), &mut kept);
        kept
    }

    /// Finds the corners that have to stay, and adds them to those in `kept`
    ///
    /// A triangle can only be cut in half where its neighbor is cut too. So a corner needs those of
    /// the larger triangles around it. From the smallest squares to the largest ones, each finds
    /// its corners already known. Without limits it only adds these
    fn sift(&self, limits: Option<&Limits>, kept: &mut Kept) {
        for c in self.squares().into_iter().flat_map(Square::corners) {
            kept[self.corner(c)] = true;
        }
        let mut size = 2;
        while size <= MOST_JOINED {
            if let Some(limits) = limits {
                for square in self.grid(size) {
                    let round = square.corners();
                    for (k, side) in square.side_middles().into_iter().enumerate() {
                        let side = self.corner(side);
                        let half = Half {
                            a: round[k],
                            b: round[(k + 1) % 4],
                            c: square.middle(),
                        };
                        if !kept[side] && self.strays(half, limits) {
                            kept[side] = true;
                        }
                    }
                }
            }
            for square in self.grid(size) {
                let middle = self.corner(square.middle());
                let halves = square.halves();
                kept[middle] = kept[middle]
                    || square.side_middles().iter().any(|&c| kept[self.corner(c)])
                    || limits.is_some_and(|l| halves.iter().any(|&h| self.strays(h, l)));
                if kept[middle] {
                    for h in halves {
                        kept[self.corner(h.c)] = true;
                    }
                }
            }
            size *= 2;
        }
    }

    /// The triangles between the corners that stay, counterclockwise as seen from above
    pub(super) fn triangles(&self, kept: &Kept) -> Vec<[Corner; 3]> {
        let mut out = Vec::new();
        // the halves of single cells, by the side where their corner lies
        let mut single = vec![[false; 2]; self.across * self.up];
        let mut open: Vec<Half> = Vec::new();
        for square in self.squares() {
            open.extend(square.halves());
            while let Some(h) = open.pop() {
                let Some(m) = h.middle() else {
                    let (i, j) = (h.a.i.min(h.b.i), h.a.j.min(h.b.j));
                    single[j * self.across + i][usize::from(h.c.i > i)] = true;
                    continue;
                };
                if kept[self.corner(m)] {
                    let half = |a: Corner, b: Corner| Half { a, b, c: m };
                    open.extend([half(h.c, h.a), half(h.b, h.c)]);
                } else {
                    out.push([h.a, h.b, h.c]);
                }
            }
        }
        for (n, (cell, found)) in self.grid(1).zip(&single).enumerate() {
            match found {
                [false, false] => {}
                // the crease of a whole cell follows the ridge or the valley
                [true, true] => {
                    let [a, b, c, d] = cell.corners();
                    out.extend(if self.rising[n] {
                        [[a, b, c], [a, c, d]]
                    } else {
                        [[a, b, d], [b, c, d]]
                    });
                }
                [_, on_right] => {
                    let half = cell
                        .halves()
                        .into_iter()
                        .filter(|h| (h.c.i > cell.at.i) == *on_right);
                    out.extend(half.map(|h| [h.a, h.b, h.c]));
                }
            }
        }
        out
    }

    /// All corners along an edge of the net: a row from left to right, or a column from below
    fn along(&self, side: Side) -> impl Iterator<Item = Corner> + use<> {
        let (across, up) = (self.across, self.up);
        let last = match side {
            Side::Low | Side::High => across,
            Side::Left | Side::Right => up,
        };
        (0..=last).map(move |k| match side {
            Side::Low => Corner::new(k, 0),
            Side::High => Corner::new(k, up),
            Side::Left => Corner::new(0, k),
            Side::Right => Corner::new(across, k),
        })
    }

    /// The corners along an edge of the net that stay
    pub(super) fn border(&self, side: Side, kept: &Kept) -> Vec<Corner> {
        self.along(side).filter(|&c| kept[self.corner(c)]).collect()
    }

    /// The edges that need a wall
    pub(super) fn open_sides(&self) -> Vec<Side> {
        let mut out = Vec::with_capacity(4);
        if self.rise.has_low_edge() {
            out.push(Side::Low);
        }
        if self.rise.has_high_edge() {
            out.push(Side::High);
        }
        if !self.closes {
            out.extend([Side::Left, Side::Right]);
        }
        out
    }

    /// Keeps the same corners along the edges of two sheets, so that a wall fits between them
    pub(super) fn match_edges(&self, first: &mut Kept, second: &mut Kept) {
        loop {
            let mut is_same = true;
            for side in self.open_sides() {
                for c in self.along(side).map(|c| self.corner(c)) {
                    if first[c] != second[c] {
                        is_same = false;
                        first[c] = true;
                        second[c] = true;
                    }
                }
            }
            if is_same {
                return;
            }
            self.sift(None, first);
            self.sift(None, second);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::f64::consts::TAU;

    use super::super::super::stretch::Tips;
    use super::*;
    use crate::trig::sin;
    use crate::vector::v3;

    #[test]
    fn joined_cells_stay_within_the_chord_of_all_their_points() {
        for (across, up, closes, chord) in [
            (37, 22, false, 0.2),
            (40, 16, true, 0.35),
            (5, 64, false, 0.1),
            (32, 32, true, 0.0),
        ] {
            // slopes with steps in them, on a flat sheet
            let height = |k: usize, j: usize| {
                let step = f64::from((k / 7 + j / 5).is_multiple_of(3));
                let noise = if k.is_multiple_of(11) {
                    0.3 * sin(12.9 * k as f64 + 78.2 * j as f64)
                } else {
                    0.0
                };
                0.4 * sin(0.2 * TAU * k as f64 / 8.0) + step + noise
            };
            let points: Vec<V3> = (0..=up)
                .flat_map(|j| (0..=across).map(move |i| (i, j)))
                .map(|(i, j)| {
                    let k = if closes { i % across } else { i };
                    v3(i as f64, j as f64, height(k, j))
                })
                .collect();
            let sheet = Sheet {
                across,
                up,
                closes,
                rise: Rise::Ends(Tips::default()),
                rising: vec![true; across * up],
                points,
            };
            let kept = sheet.sifted(&Limits {
                chord,
                slide: 0.25,
                out: vec![v3(0.0, 0.0, 1.0); sheet.points.len()],
                turn: 0.99,
            });
            let all = sheet.triangles(&kept);
            assert!(all.len() < 2 * across * up, "nothing joined");
            // the triangles cover each corner, and are as high there as they should
            let mut area = 0.0;
            for t in all {
                let c = t.map(|c| sheet.points[sheet.index(c)]);
                let normal = (c[1] - c[0]).cross(c[2] - c[0]);
                assert!(normal.z > 0.0);
                area += normal.z / 2.0;
                for &p in &sheet.points {
                    let is_inside = (0..3).all(|k| {
                        let (a, b) = (c[k], c[(k + 1) % 3]);
                        (b.x - a.x) * (p.y - a.y) - (b.y - a.y) * (p.x - a.x) >= -1e-9
                    });
                    let off = (p - c[0]).dot(normal) / normal.z;
                    assert!(
                        !is_inside || off.abs() <= chord + 1e-9,
                        "{p:?} is off by {off}"
                    );
                }
            }
            assert!((area - (across * up) as f64).abs() < 1e-9, "{area}");
        }
    }
}
