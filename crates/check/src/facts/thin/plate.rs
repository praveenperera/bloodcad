//! Flat pieces in the plane of a face, and what lies below them

use crate::mesh::Triangle;
use crate::point::{Bounds, Point};

/// A place in the plane of a face
pub(super) type Flat = [f64; 2];

fn cross([ax, ay]: Flat, [bx, by]: Flat) -> f64 {
    ax * by - ay * bx
}

fn less([ax, ay]: Flat, [bx, by]: Flat) -> Flat {
    [ax - bx, ay - by]
}

pub(super) fn mixed([ax, ay]: Flat, [bx, by]: Flat, share: f64) -> Flat {
    [ax + (bx - ax) * share, ay + (by - ay) * share]
}

pub(super) fn long([x, y]: Flat) -> f64 {
    (x * x + y * y).sqrt()
}

/// What a piece ends at along one of its sides
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Rim {
    /// The side of a face, or of what stands in between
    Side,
    /// The box that a fact is about
    Box,
}

/// The half of a plane where `x * a + y * b + c` is not below zero
#[derive(Clone, Copy, Debug)]
pub(super) struct Half([f64; 3]);

impl Half {
    /// All to the left of a line through two places
    pub(super) fn left(from: Flat, to: Flat) -> Self {
        let [x, y] = less(to, from);
        let size = long([x, y]).max(f64::MIN_POSITIVE);
        let (x, y) = (x / size, y / size);
        Self([-y, x, y * from[0] - x * from[1]])
    }

    pub(super) fn other(self) -> Self {
        Self(self.0.map(|x| -x))
    }

    pub(super) fn wider(self, by: f64) -> Self {
        let [a, b, c] = self.0;
        Self([a, b, c + by])
    }

    pub(super) fn of(self, [x, y]: Flat) -> f64 {
        let [a, b, c] = self.0;
        a * x + b * y + c
    }
}

/// A plane with places below it, each at a depth
#[derive(Clone, Copy, Debug)]
pub(super) struct Plate {
    at: Point,
    u: Point,
    v: Point,
    pub out: Point,
    corners: [Flat; 3],
}

impl Plate {
    /// Nothing for a triangle without area
    pub(super) fn new(t: &Triangle) -> Option<Self> {
        let out = t.unit_normal()?;
        let u = out.across();
        let mut own = Self {
            at: t.at[0],
            u,
            v: out.cross(u),
            out,
            corners: [[0.0; 2]; 3],
        };
        own.corners = t.at.map(|p| own.below(p).0);
        Some(own)
    }

    /// Where a place lies seen from the plate, and how deep below it
    pub(super) fn below(&self, p: Point) -> (Flat, f64) {
        let far = p - self.at;
        ([far.dot(self.u), far.dot(self.v)], -far.dot(self.out))
    }

    pub(super) fn place(&self, [x, y]: Flat) -> Point {
        self.at.along(self.u, x).along(self.v, y)
    }

    pub(super) fn way(&self, [x, y]: Flat) -> Point {
        self.u * x + self.v * y
    }

    /// The whole triangle
    pub(super) fn whole(&self) -> Piece {
        Piece {
            all: self.corners.map(|c| (c, Rim::Side)).to_vec(),
        }
    }

    /// The borders of a box in the plane
    pub(super) fn box_halves(&self, b: &Bounds) -> [Half; 6] {
        let border = |k: usize, sign: f64, end: f64| {
            let (x, y, z) = (self.u.part(k), self.v.part(k), self.at.part(k));
            Half([sign * x, sign * y, sign * (z - end)])
        };
        let (low, high) = (b.low, b.high);
        [
            border(0, 1.0, low.x),
            border(0, -1.0, high.x),
            border(1, 1.0, low.y),
            border(1, -1.0, high.y),
            border(2, 1.0, low.z),
            border(2, -1.0, high.z),
        ]
    }

    /// Whether some of the triangle lies in a box
    pub(super) fn is_in(&self, b: &Bounds) -> bool {
        self.box_halves(b)
            .into_iter()
            .try_fold(self.whole(), |piece, half| piece.within(half, Rim::Box))
            .is_some()
    }

    /// The triangle below, seen from the plate
    pub(super) fn shadow(&self, t: &Triangle) -> Option<[Half; 3]> {
        let c = t.at.map(|p| self.below(p).0);
        let turn = cross(less(c[1], c[0]), less(c[2], c[0]));
        if turn == 0.0 {
            return None;
        }
        Some([0, 1, 2].map(|k| {
            let half = Half::left(c[k], c[(k + 1) % 3]);
            if turn > 0.0 { half } else { half.other() }
        }))
    }

    /// The borders of the triangle itself
    pub(super) fn borders(&self) -> [Half; 3] {
        // seen from outside, the corners of a face go around to the left
        [0, 1, 2].map(|k| Half::left(self.corners[k], self.corners[(k + 1) % 3]))
    }
}

/// A piece of a plate without dents, with what each side from a corner to the next one is
#[derive(Clone, Debug)]
pub(super) struct Piece {
    all: Vec<(Flat, Rim)>,
}

impl Piece {
    pub(super) fn corners(&self) -> impl Iterator<Item = Flat> + '_ {
        self.all.iter().map(|c| c.0)
    }

    /// Each side with its ends, in order around the piece
    pub(super) fn sides(&self) -> impl Iterator<Item = (Flat, Flat, Rim)> + '_ {
        let ends = self.all.iter().cycle().skip(1);
        self.all.iter().zip(ends).map(|(a, b)| (a.0, b.0, a.1))
    }

    /// What lies on one side of a line, or nothing when there is none of it
    pub(super) fn within(&self, half: Half, rim: Rim) -> Option<Self> {
        let mut all = Vec::with_capacity(self.all.len() + 1);
        for (a, b, own) in self.sides() {
            let (x, y) = (half.of(a), half.of(b));
            if x >= 0.0 {
                all.push((a, own));
            }
            if (x >= 0.0) != (y >= 0.0) {
                let new = if x >= 0.0 { rim } else { own };
                all.push((mixed(a, b, x / (x - y)), new));
            }
        }
        (!all.is_empty()).then_some(Self { all })
    }

    /// The pieces that are left beside a triangle
    pub(super) fn without(&self, shadow: [Half; 3]) -> Vec<Self> {
        let mut out = Vec::new();
        let mut rest = self.clone();
        for half in shadow {
            out.extend(rest.within(half.other(), Rim::Side));
            match rest.within(half, Rim::Side) {
                Some(left) => rest = left,
                None => break,
            }
        }
        out
    }

    pub(super) fn middle(&self) -> Flat {
        let count = self.all.len() as f64;
        let [x, y] = self
            .corners()
            .fold([0.0; 2], |a, b| [a[0] + b[0], a[1] + b[1]]);
        [x / count, y / count]
    }

    /// About how wide it is where it is narrowest
    pub(super) fn width(&self) -> f64 {
        let Some(&(first, _)) = self.all.first() else {
            return 0.0;
        };
        let area: f64 = self
            .sides()
            .map(|(a, b, _)| cross(less(a, first), less(b, first)))
            .sum();
        let longest = self
            .corners()
            .map(|c| long(less(c, first)))
            .fold(0.0, f64::max);
        if longest > 0.0 { area / longest } else { 0.0 }
    }
}

/// How deep a face lies below each place of a plate
#[derive(Clone, Copy, Debug)]
pub(super) struct Slope {
    /// Toward where it is deeper, by how much for each mm
    pub down: Flat,
    base: f64,
}

impl Slope {
    /// The caller knows that the face looks away from the plate
    pub(super) fn new(plate: &Plate, at: Point, out: Point) -> Self {
        let steep = -out.dot(plate.out);
        let down = [-out.dot(plate.u) / steep, -out.dot(plate.v) / steep];
        let ([x, y], depth) = plate.below(at);
        Self {
            down,
            base: depth - down[0] * x - down[1] * y,
        }
    }

    pub(super) fn at(&self, [x, y]: Flat) -> f64 {
        self.base + self.down[0] * x + self.down[1] * y
    }

    /// The part of a plate above the face
    pub(super) fn above(&self) -> Half {
        Half([self.down[0], self.down[1], self.base])
    }

    /// The part of a plate where the face lies at most `depth` below it
    pub(super) fn within_depth(&self, depth: f64) -> Half {
        Half([-self.down[0], -self.down[1], depth - self.base])
    }
}
