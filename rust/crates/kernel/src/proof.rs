//! A last look at a solid that an operation made: no part of its surface may cross another, fold
//! onto itself or have material on the wrong side
//!
//! [`Solid::from_triangles`] proves a surface closed, which a sweep around too tight a bend also is

use std::collections::HashSet;

use crate::bounds::Bounds;
use crate::error::{ShapeError, ShapeErrorKind::Tangled};
use crate::fold::{Spotted, fold_in_file, fold_of_new};
use crate::ids::{Table, Triangle};
use crate::in_file::point_in_file;
use crate::solid::{Solid, of_parts, parts};
use crate::tolerance::{REACH, SPECK};
use crate::tree::BoxTree;
use crate::vector::V3;

impl Solid {
    /// Passes a solid on when its surface neither crosses nor folds onto itself
    ///
    /// There must also be no material in front of any triangle, and exactly one layer behind it
    pub(crate) fn proven(self) -> Result<Self, ShapeError> {
        let place = self
            .self_crossing()
            .or_else(|| self.fold_place())
            .or_else(|| self.unlayered_in(self.bounds()));
        self.unless_tangled(place)
    }

    /// The same for the result of a Boolean, which has already passed a stricter search for
    /// crossings
    pub(crate) fn proven_made(self) -> Result<Self, ShapeError> {
        let place = self
            .fold_place()
            .or_else(|| self.unlayered_in(self.bounds()));
        self.unless_tangled(place)
    }

    /// The same where the Boolean changed `before` only inside of `room`
    ///
    /// Flat faces that reach into `room` may have new triangles all over, but they lie where the
    /// old ones did. What was wrong with `before` elsewhere stays, as nobody asked for a change
    /// there
    pub(crate) fn proven_near(self, before: &Self, room: Bounds) -> Result<Self, ShapeError> {
        let place = self
            .fold_since(before)
            .or_else(|| self.unlayered_in(room.grown(SPECK)));
        self.unless_tangled(place)
    }

    fn unless_tangled(self, place: Option<V3>) -> Result<Self, ShapeError> {
        match place {
            Some(p) => Err(Tangled.at(p)),
            None => Ok(self),
        }
    }

    /// Whether the surface is free of all flaws that [`Solid::proven`] looks for
    pub(crate) fn is_sound(&self) -> bool {
        self.self_crossing().is_none()
            && self.fold_place().is_none()
            && self.unlayered_in(self.bounds()).is_none()
    }

    /// The triangles as a file holds them, rounded around the middle of the part, because it is
    /// often moved before it is written
    fn in_file(&self, middle: V3) -> Vec<[V3; 3]> {
        self.places()
            .map(|t| t.map(|p| point_in_file(p - middle)))
            .collect()
    }

    /// A place where two triangles lie folded onto each other in a file
    fn fold_place(&self) -> Option<V3> {
        let middle = self.bounds().center();
        fold_in_file(&self.in_file(middle), self.pair()).map(|p| p + middle)
    }

    /// The same for folds that a triangle takes part in that `before` does not have
    fn fold_since(&self, before: &Self) -> Option<V3> {
        let middle = self.bounds().center();
        // around another middle, all corners round to other places
        if (middle - before.bounds().center()).len() > 0.0 {
            return self.fold_place();
        }
        let fresh = self.fresh_since(before);
        fold_of_new(&self.in_file(middle), self.pair(), fresh).map(|p| p + middle)
    }

    /// Which triangles another solid does not have, by the exact places of their corners
    fn fresh_since(&self, before: &Self) -> Table<Spotted, bool> {
        // the same name whichever corner a triangle begins with
        let name = |t: [V3; 3]| {
            let mut keys = t.map(V3::key);
            let first = (0..3).min_by_key(|&k| keys[k]).unwrap_or(0);
            keys.rotate_left(first);
            keys
        };
        let known: HashSet<[[u64; 3]; 3]> = before.places().map(name).collect();
        self.places().map(|t| !known.contains(&name(t))).collect()
    }

    /// A triangle inside of `room` that has material in front of it or none behind it
    fn unlayered_in(&self, room: Bounds) -> Option<V3> {
        let layers = Layers::new(self, room);
        let mut stack = Vec::new();
        let mut found = Vec::new();
        (0..layers.chosen.len()).find_map(|i| {
            let p = layers.lookout(i);
            let is_wrong =
                room.touches(Bounds::point(p)) && !layers.is_layered(i, p, &mut stack, &mut found);
            is_wrong.then_some(p)
        })
    }
}

/// The triangles that a line can meet that starts in a room and goes up along an axis
struct Layers<'a> {
    solid: &'a Solid,
    chosen: Vec<Triangle>,
    normals: Vec<V3>,
    tree: BoxTree,
    size: [f64; 3],
}

/// A walk that is long enough to leave every solid
const FAR: f64 = 2.0 * REACH;

/// The box around everything that lies up along an axis from another box
fn above(room: Bounds, axis: usize) -> Bounds {
    let mut high = parts(room.high);
    high[axis] = FAR;
    Bounds {
        low: room.low,
        high: of_parts(high),
    }
}

impl<'a> Layers<'a> {
    fn new(solid: &'a Solid, room: Bounds) -> Self {
        let rooms = [0, 1, 2].map(|axis| above(room, axis));
        let mut chosen = Vec::new();
        let mut boxes = Vec::new();
        for t in solid.triangles() {
            let own = Bounds::of(&solid.triangle(t));
            if rooms.iter().any(|&r| own.touches(r)) {
                chosen.push(t);
                boxes.push(own);
            }
        }
        Self {
            solid,
            normals: chosen.iter().map(|&t| solid.normal(t).unit()).collect(),
            chosen,
            tree: BoxTree::new(boxes),
            size: parts(solid.bounds().size()),
        }
    }

    /// The place inside a triangle from which to look. Uneven weights keep the line off the edges
    /// of neat models
    fn lookout(&self, i: usize) -> V3 {
        let [a, b, c] = self.solid.triangle(self.chosen[i]);
        a * 0.391 + b * 0.276 + c * 0.333
    }

    /// The axis for a line that leaves a triangle in a clear way and is soon out of the solid
    fn line_axis(&self, normal: [f64; 3]) -> usize {
        let mut best = 0;
        let mut most = 0.0;
        for axis in 0..3 {
            let slant = normal[axis].abs();
            // one of the three is always more than half
            let value = if slant < 0.5 {
                0.0
            } else {
                slant / self.size[axis]
            };
            if value > most {
                most = value;
                best = axis;
            }
        }
        best
    }

    /// Whether the front of a triangle is outside and its back inside, counted along an axis from
    /// the place `p` on it
    fn is_layered(&self, i: usize, p: V3, stack: &mut Vec<u32>, found: &mut Vec<u32>) -> bool {
        let normal = parts(self.normals[i]);
        let axis = self.line_axis(normal);
        found.clear();
        self.tree
            .collect(above(Bounds::point(p), axis), stack, found);
        let mut depth = 0;
        for &o in found.iter() {
            let o = o as usize;
            if o == i {
                continue;
            }
            let m = parts(self.normals[o])[axis];
            // a wall along the line has no side to count
            if m.abs() < 1e-7 {
                continue;
            }
            let at = self.solid.triangle(self.chosen[o]);
            let up = (at[0] - p).dot(self.normals[o]) / m;
            if up < -SPECK {
                continue;
            }
            let mut x = parts(p);
            x[axis] += up;
            let least = room_in(at, self.normals[o], of_parts(x));
            if least < -1e-9 {
                continue;
            }
            // on an edge nobody can tell which triangle is hit, and a face this close only touches
            if least <= 1e-9 || up <= SPECK {
                return true;
            }
            depth += if m > 0.0 { 1 } else { -1 };
        }
        depth == if normal[axis] > 0.0 { 0 } else { 1 }
    }
}

/// How far a point in the plane of a triangle is inside of its nearest side. Below 0 it lies outside
fn room_in(at: [V3; 3], normal: V3, x: V3) -> f64 {
    (0..3)
        .map(|e| {
            let from = at[e];
            let side = at[(e + 1) % 3] - from;
            side.cross(x - from).dot(normal) / side.len()
        })
        .fold(f64::INFINITY, f64::min)
}
