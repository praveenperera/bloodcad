//! Rings whose sides have all moved to their left or right

use super::super::frames::across;
use super::ring::ring_area;
use super::{WALL_SLACK, WALL_SMOOTH, WallSide};
use crate::tolerance::JOIN;
use crate::vector::{V2, V3, v2};

/// How many sides a small loop has at most, where points at a tight corner passed each other
const WALL_LOOP: usize = 32;

/// How far a side moves to its left, at its start and at its end
#[derive(Clone, Copy, Debug)]
pub(super) struct Move {
    pub(super) start: f64,
    pub(super) end: f64,
}

/// The new places of the points of a ring, and the sides that have no length any more
#[derive(Clone, Debug)]
pub(super) struct MovedRing {
    pub(super) points: Vec<V3>,
    pub(super) gone: Vec<bool>,
}

/// A side of a ring after it moved, and the sides next to it that are still there
#[derive(Clone, Copy)]
struct Edge {
    from: V2,
    to: V2,
    way: V2,
    before: usize,
    after: usize,
    gone: bool,
}

/// The last side before `i` that is still there
pub(super) fn side_before(gone: &[bool], i: usize) -> usize {
    let n = gone.len();
    let mut e = (i + n - 1) % n;
    while gone[e] {
        e = (e + n - 1) % n;
    }
    e
}

/// The sides of a flat ring that move and vanish, one after another
struct Moving<'a> {
    flat: &'a [V2],
    sides: Vec<Edge>,
    /// Where the end of each side meets the next one
    ends: Vec<V2>,
    left: usize,
}

impl Moving<'_> {
    /// Takes a side out of the row. None if fewer than three are left
    fn unlink(&mut self, i: usize) -> Option<()> {
        let Edge { before, after, .. } = self.sides[i];
        self.sides[i].gone = true;
        self.sides[before].after = after;
        self.sides[after].before = before;
        self.left -= 1;
        (self.left >= 3).then_some(())
    }

    /// Where a moved side meets the next one that is still there
    fn end(&self, i: usize) -> V2 {
        let after = self.sides[i].after;
        let (a, b) = (self.sides[i], self.sides[after]);
        let middle = (a.to + b.from) * 0.5;
        let cos = a.way.dot(b.way) / (a.way.len() * b.way.len());
        if cos > WALL_SMOOTH {
            let next = (i + 1) % self.sides.len();
            if after != next {
                return middle;
            }
            // on a curve the two distances differ by a hair, which must not throw the corner far
            // off
            let corner = self.flat[next];
            return corner + (middle - corner) * (2.0 / (1.0 + cos));
        }
        let (u, v) = (a.to - a.from, b.to - b.from);
        let turn = u.cross(v);
        if turn == 0.0 {
            middle
        } else {
            a.from + u * ((b.from - a.from).cross(v) / turn)
        }
    }

    /// The side that runs out of length first on the way
    fn first_to_vanish(&self) -> Option<usize> {
        let mut first = None;
        let mut soonest = 1f64;
        for (i, s) in self.sides.iter().enumerate().filter(|(_, s)| !s.gone) {
            let whole = s.way.len();
            let rest = (self.ends[i] - self.ends[s.before]).dot(s.way) / whole;
            // the share of the way at which the side has no length left
            let share = whole / (whole - rest);
            if rest <= 0.0 && share <= soonest {
                soonest = share;
                first = Some(i);
            }
        }
        first
    }

    /// Lets sides without room vanish until all others have some length. None if fewer than three
    /// are left
    fn settle(&mut self) -> Option<()> {
        while let Some(i) = self.first_to_vanish() {
            let Edge {
                mut before, after, ..
            } = self.sides[i];
            self.unlink(i)?;
            let (a, b) = (self.sides[before].way, self.sides[after].way);
            // the two walls of a slot have met at its end, and the longer one goes on alone
            if a.dot(b) < 0.0 && a.cross(b).abs() < 1e-6 * a.len() * b.len() {
                let start = self.ends[self.sides[before].before];
                let short = if (self.ends[after] - start).dot(b) > 0.0 {
                    before
                } else {
                    after
                };
                before = self.sides[short].before;
                self.unlink(short)?;
            }
            self.ends[before] = self.end(before);
            let next = self.sides[before].after;
            self.ends[next] = self.end(next);
        }
        Some(())
    }
}

/// Moves the sides of a flat ring to their left, by one distance at the start and one at the end of
/// each
///
/// Sides without room vanish, the first ones first, and their neighbors meet. Gives nothing if fewer
/// than three are left
pub(super) fn moved_ring(ring: &[V3], normal: V3, far: &[Move]) -> Option<MovedRing> {
    let n = ring.len();
    let hub = ring[0];
    let (right, up) = across(normal)?;
    let flat: Vec<V2> = ring
        .iter()
        .map(|&p| v2((p - hub).dot(right), (p - hub).dot(up)))
        .collect();
    let side = |i: usize| {
        let j = (i + 1) % n;
        let way = flat[j] - flat[i];
        let gone = way.len() <= JOIN;
        let left = if gone {
            v2(0.0, 0.0)
        } else {
            way.left() * (1.0 / way.len())
        };
        Edge {
            from: flat[i] + left * far[i].start,
            to: flat[j] + left * far[i].end,
            way,
            before: (i + n - 1) % n,
            after: j,
            gone,
        }
    };
    let mut moving = Moving {
        flat: &flat,
        sides: (0..n).map(side).collect(),
        ends: vec![v2(0.0, 0.0); n],
        left: n,
    };
    for i in 0..n {
        if moving.sides[i].gone {
            moving.unlink(i)?;
        }
    }
    for i in 0..n {
        if !moving.sides[i].gone {
            moving.ends[i] = moving.end(i);
        }
    }
    moving.settle()?;
    let gone: Vec<bool> = moving.sides.iter().map(|s| s.gone).collect();
    let points = (0..n)
        .map(|i| {
            // point `i` ends the last side before it that is still there
            let p = moving.ends[side_before(&gone, i)];
            hub + right * p.x + up * p.y
        })
        .collect();
    Some(MovedRing { points, gone })
}

/// The wall has closed the passage somewhere, or there is no place for it
pub(super) struct Closed;

impl MovedRing {
    /// Puts point `i` and those of the sides before it that are gone in one place
    pub(super) fn gather(&mut self, i: usize, p: V3) {
        let n = self.points.len();
        let e = side_before(&self.gone, i);
        let mut m = i;
        while m != e {
            self.points[m] = p;
            m = (m + n - 1) % n;
        }
    }

    /// Points of a corner that is nearly closed can pass each other. Cuts such a loop off where it
    /// begins and ends
    ///
    /// It runs the wrong way around. A loop that runs the right way is a part of the passage of its
    /// own, or outside of the outline a pocket that the wall closes. Then this fails
    pub(super) fn cut_loops(&mut self, normal: V3, side: WallSide) -> Result<(), Closed> {
        let n = self.points.len();
        for i in 0..n {
            let (a, b) = (self.points[i], self.points[(i + 1) % n]);
            let u = b - a;
            if u.len() <= 0.0 {
                continue;
            }
            // the largest loop first, as it may hold others
            for k in (2..=(n - 2).min(WALL_LOOP)).rev() {
                let (c, d) = (self.points[(i + k) % n], self.points[(i + k + 1) % n]);
                let v = d - c;
                let turn = u.cross(v).dot(normal);
                if turn == 0.0 {
                    continue;
                }
                let s = (c - a).cross(v).dot(normal) / turn;
                let t = (c - a).cross(u).dot(normal) / turn;
                if !(s > 0.0 && s < 1.0 && t > 0.0 && t < 1.0) {
                    continue;
                }
                let p = a + u * s;
                let area = |through: std::ops::RangeInclusive<usize>| {
                    let own = through.map(|m| self.points[(i + m) % n]);
                    let ring: Vec<V3> = std::iter::once(p).chain(own).collect();
                    ring_area(&ring, normal)
                };
                let (own, other) = (area(1..=k), area(k + 1..=n));
                // a slit this narrow may close
                let least = 2.0 * WALL_SLACK * side.wall();
                let is_parted = match side {
                    WallSide::Inside(_) => own.min(other) > least,
                    WallSide::Outside(_) => own.min(other) < -least,
                };
                if is_parted {
                    return Err(Closed);
                }
                // the other loop is the one to cut, from its own start
                if own.abs() > other.abs() {
                    continue;
                }
                for m in 1..=k {
                    self.points[(i + m) % n] = p;
                    if m < k {
                        self.gone[(i + m) % n] = true;
                    }
                }
                break;
            }
        }
        Ok(())
    }

    /// A side that turned around has no room, and becomes a point
    pub(super) fn drop_turned(&mut self, row: &[V3]) {
        let n = row.len();
        for i in 0..n {
            let j = (i + 1) % n;
            let (from, to) = (self.points[i], self.points[j]);
            if self.gone[i] || (to - from).dot(row[j] - row[i]) > 0.0 {
                continue;
            }
            let middle = (from + to) * 0.5;
            for q in &mut self.points {
                if (*q - from).len() == 0.0 || (*q - to).len() == 0.0 {
                    *q = middle;
                }
            }
            self.gone[i] = true;
        }
    }
}
