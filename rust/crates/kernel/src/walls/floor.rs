//! The triangle that ways start from, and what lies over it

use crate::bounds::Bounds;
use crate::ids::Triangle;
use crate::solid::Solid;
use crate::tolerance::LEVEL;
use crate::vector::{V2, V3, v2};

use super::{GAIN, LEAST_AREA};

/// The triangle that ways start from, and flat coordinates on it. They run counterclockwise seen
/// against its normal
#[derive(Clone, Copy, Debug)]
pub(super) struct Floor {
    pub(super) normal: V3,
    origin: V3,
    u: V3,
    v: V3,
    way: V3,
    rim: [V2; 3],
    low: V2,
    high: V2,
}

/// A triangle that a way may end on
#[derive(Clone, Copy, Debug)]
pub(super) struct Ceiling {
    pub(super) at: [V3; 3],
    pub(super) facing: V3,
}

impl Ceiling {
    pub(super) fn of(solid: &Solid, t: Triangle) -> Self {
        Self {
            at: solid.triangle(t),
            facing: solid.normal(t),
        }
    }
}

impl Floor {
    /// Ways go along `way` from the triangle
    pub(super) fn new(own: [V3; 3], normal: V3, way: V3) -> Self {
        let [origin, next, _] = own;
        let u = (next - origin).unit();
        let v = normal.cross(u);
        let rim = own.map(|p| v2((p - origin).dot(u), (p - origin).dot(v)));
        let (low, high) = extent(&rim);
        Self {
            normal,
            origin,
            u,
            v,
            way,
            rim,
            low,
            high,
        }
    }

    /// Whether something in a box may lie over the floor and less than `most` away from it
    pub(super) fn is_under(&self, room: Bounds, most: f64) -> bool {
        let e = (room.high - room.low) * 0.5;
        let middle = room.low + e - self.origin;
        // how far the box reaches from its middle along a direction
        let half = |d: V3| d.x.abs() * e.x + d.y.abs() * e.y + d.z.abs() * e.z;
        let (along, deep) = (middle.dot(self.way), half(self.way));
        if along + deep < -LEVEL || along - deep >= most - GAIN {
            return false;
        }
        let (x, wide) = (middle.dot(self.u), half(self.u));
        if x + wide < self.low.x - LEVEL || x - wide > self.high.x + LEVEL {
            return false;
        }
        let (y, long) = (middle.dot(self.v), half(self.v));
        y + long >= self.low.y - LEVEL && y - long <= self.high.y + LEVEL
    }

    fn flat(&self, p: V3) -> V2 {
        v2((p - self.origin).dot(self.u), (p - self.origin).dot(self.v))
    }

    /// The place of a point of the floor
    pub(super) fn place(&self, p: V2) -> V3 {
        self.origin + self.u * p.x + self.v * p.y
    }

    /// The way from a point of the floor to the plane of a face
    ///
    /// It changes linearly, so over a convex patch it is shortest at a corner
    pub(super) fn height(&self, face: &Ceiling, p: V2) -> f64 {
        (face.at[0] - self.place(p)).dot(face.facing) / self.way.dot(face.facing)
    }

    /// The part of the floor that lies under a face
    pub(super) fn shared(&self, face: &Ceiling) -> Vec<V2> {
        edges(self.rim).fold(self.outline(face).to_vec(), |patch, (a, b)| {
            cut_left(&patch, a, b)
        })
    }

    /// A face as seen from the floor, counterclockwise. It looks toward the floor, so its own order
    /// is the other way
    fn outline(&self, face: &Ceiling) -> [V2; 3] {
        let [a, b, c] = face.at;
        [c, b, a].map(|p| self.flat(p))
    }

    /// A floor that ends at the rim of a patch, and how far a face above it is at most
    pub(super) fn room(&self, face: &Ceiling, patch: &[V2]) -> (Self, f64) {
        let (low, high) = extent(patch);
        let far = patch
            .iter()
            .fold(0.0_f64, |far, &p| far.max(self.height(face, p)));
        (Self { low, high, ..*self }, far + LEVEL)
    }

    /// The parts of a patch from which the way to `far` does not meet one of the `steeper` faces
    /// first
    pub(super) fn unblocked(
        &self,
        far: &Ceiling,
        patch: Vec<V2>,
        steeper: &[Ceiling],
    ) -> Vec<Vec<V2>> {
        let mut parts = vec![patch];
        for face in steeper {
            let rim = self.outline(face);
            let mut rest = Vec::with_capacity(parts.len());
            for part in parts {
                let hidden =
                    edges(rim).fold(part.clone(), |hidden, (a, b)| cut_left(&hidden, a, b));
                if convex_area(&hidden) <= LEAST_AREA {
                    rest.push(part);
                    continue;
                }
                let share = 1.0 / hidden.len() as f64;
                let middle = hidden.iter().fold(v2(0.0, 0.0), |sum, &p| sum + p * share);
                let height = self.height(face, middle);
                // surfaces do not cross, so what is nearer in one spot is nearer in all
                if height < -LEVEL || height >= self.height(far, middle) {
                    rest.push(part);
                    continue;
                }
                let mut inside = part;
                for (a, b) in edges(rim) {
                    let outside = cut_left(&inside, b, a);
                    if convex_area(&outside) > LEAST_AREA {
                        rest.push(outside);
                    }
                    inside = cut_left(&inside, a, b);
                }
            }
            parts = rest;
        }
        parts
    }
}

/// The lowest and the highest corner around flat points
fn extent(points: &[V2]) -> (V2, V2) {
    let start = points.first().copied().unwrap_or(v2(0.0, 0.0));
    points.iter().fold((start, start), |(low, high), p| {
        (
            v2(low.x.min(p.x), low.y.min(p.y)),
            v2(high.x.max(p.x), high.y.max(p.y)),
        )
    })
}

fn edges([a, b, c]: [V2; 3]) -> impl Iterator<Item = (V2, V2)> {
    [(a, b), (b, c), (c, a)].into_iter()
}

/// The part of a convex patch on the left of the line from `a` to `b`
fn cut_left(patch: &[V2], a: V2, b: V2) -> Vec<V2> {
    let d = b - a;
    let mut out = Vec::with_capacity(patch.len() + 1);
    let next = patch.iter().cycle().skip(1);
    for (&p, &q) in patch.iter().zip(next) {
        let (hp, hq) = (d.cross(p - a), d.cross(q - a));
        if hp >= 0.0 {
            out.push(p);
        }
        if hp > 0.0 && hq < 0.0 || hp < 0.0 && hq > 0.0 {
            out.push(p + (q - p) * (hp / (hp - hq)));
        }
    }
    out
}

/// The area of a convex patch
pub(super) fn convex_area(patch: &[V2]) -> f64 {
    let Some(&start) = patch.first() else {
        return 0.0;
    };
    let next = patch.iter().cycle().skip(1);
    let twice = patch
        .iter()
        .zip(next)
        .fold(0.0, |sum, (&p, &q)| sum + (p - start).cross(q - start));
    twice.abs() / 2.0
}
