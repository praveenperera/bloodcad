//! What a solid still has to prove after a step that the search for crossings alone would pass

use std::collections::HashSet;

use crate::bounds::Bounds;
use crate::budget::{Limit, step};
use crate::error::{ShapeError, ShapeErrorKind::Tangled};
use crate::fold::{Spotted, fold_in_file, fold_of_new};
use crate::ids::{Id, Table, Triangle};
use crate::in_file::point_in_file;
use crate::solid::Solid;
use crate::threads::{both, in_parallel};
use crate::tolerance::{REACH, SPECK};
use crate::tree::BoxTree;
use crate::vector::V3;

/// A line that runs along an axis of the world
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Along {
    X,
    Y,
    Z,
}

impl Along {
    const ALL: [Self; 3] = [Self::X, Self::Y, Self::Z];

    #[inline]
    fn part(self, v: V3) -> f64 {
        match self {
            Self::X => v.x,
            Self::Y => v.y,
            Self::Z => v.z,
        }
    }

    fn part_mut(self, v: &mut V3) -> &mut f64 {
        match self {
            Self::X => &mut v.x,
            Self::Y => &mut v.y,
            Self::Z => &mut v.z,
        }
    }

    /// A room with all that lies above it
    fn upward(self, mut room: Bounds) -> Bounds {
        *self.part_mut(&mut room.high) = 2.0 * REACH;
        room
    }

    /// The axis for a line that leaves a triangle with the unit normal `n` in a clear way and is
    /// soon out of a solid of this size
    fn out_of(n: V3, size: V3) -> Self {
        let mut best = Self::X;
        let mut most = 0.0;
        for axis in Self::ALL {
            let slant = axis.part(n).abs();
            // one of the three is always more than half
            let value = if slant < 0.5 {
                0.0
            } else {
                slant / axis.part(size)
            };
            if value > most {
                most = value;
                best = axis;
            }
        }
        best
    }
}

crate::ids::id! {
    /// The place of a triangle among those that a line can meet
    Met
}

/// A search for layers, with all triangles that its lines can meet
struct Layers<'a> {
    s: &'a Solid,
    chosen: Table<Met, Triangle>,
    normals: Table<Met, V3>,
    tree: BoxTree,
}

/// Fewer triangles than this take too little time for a second thread
const LONG: usize = 2000;

/// The steps that a line takes on its way down the tree
const LINE: usize = 32;

impl Solid {
    /// Passes on the result of a Boolean, which has already passed a stricter search for crossings
    ///
    /// It must also stay free of folds in a file, and there must be no material in front of any
    /// triangle and exactly one layer behind it
    pub(crate) fn proven_made(self) -> Result<Self, ShapeError> {
        let place = self.unsound_place(|| self.fold_place(), self.bounds())?;
        self.unless_tangled(place)
    }

    /// Passes a solid on when its surface neither crosses nor folds onto itself
    ///
    /// There must also be no material in front of any triangle, and exactly one layer behind it
    pub(crate) fn proven(self) -> Result<Self, ShapeError> {
        let place = match self.self_crossing()? {
            Some(place) => Some(place),
            None => self.unsound_place(|| self.fold_place(), self.bounds())?,
        };
        self.unless_tangled(place)
    }

    /// Passes on the result of a Boolean that changed `before` only inside of `room`
    ///
    /// Flat faces that reach into `room` may have new triangles all over, but they lie where the
    /// old ones did. What was wrong with `before` elsewhere stays, as nobody asked for a change
    /// there
    pub(crate) fn proven_near(self, before: &Self, room: Bounds) -> Result<Self, ShapeError> {
        let place = self.unsound_place(|| self.fold_since(before), room.grown(SPECK))?;
        self.unless_tangled(place)
    }

    /// The place of a fold, or else of a triangle in `room` that faces the wrong way
    fn unsound_place(
        &self,
        fold: impl FnOnce() -> Result<Option<V3>, Limit> + Send,
        room: Bounds,
    ) -> Result<Option<V3>, Limit> {
        let is_long = self.triangle_count() >= LONG;
        let (fold, unlayered) = both(is_long, fold, || self.unlayered_in(room));
        Ok(fold?.or(unlayered?))
    }

    fn unless_tangled(self, place: Option<V3>) -> Result<Self, ShapeError> {
        match place {
            Some(p) => Err(Tangled.at(p)),
            None => Ok(self),
        }
    }

    /// The triangles as a file holds them, rounded around the middle of the part, because it is
    /// often moved before it is written
    fn in_file(&self, middle: V3) -> Vec<[V3; 3]> {
        self.places()
            .map(|t| t.map(|p| point_in_file(p - middle)))
            .collect()
    }

    /// A place where two triangles lie folded onto each other once coordinates are rounded to
    /// 32 bits
    fn fold_place(&self) -> Result<Option<V3>, Limit> {
        let middle = self.bounds().center();
        let fold = fold_in_file(&self.in_file(middle), self.pair())?;
        Ok(fold.map(|p| p + middle))
    }

    /// The same for folds that a triangle takes part in that `before` does not have
    fn fold_since(&self, before: &Self) -> Result<Option<V3>, Limit> {
        let middle = self.bounds().center();
        // around another middle, all corners round to other places
        if (middle - before.bounds().center()).len() > 0.0 {
            return self.fold_place();
        }
        let fresh = self.fresh_since(before);
        let fold = fold_of_new(&self.in_file(middle), self.pair(), fresh)?;
        Ok(fold.map(|p| p + middle))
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

    /// The place inside a triangle from which the search for layers looks. Uneven weights keep the
    /// line off the edges of neat models
    fn lookout(&self, t: Triangle) -> V3 {
        let [a, b, c] = self.triangle(t);
        a * 0.391 + b * 0.276 + c * 0.333
    }

    /// A place on the first triangle inside of `room` that has material in front of it or none
    /// behind it
    fn unlayered_in(&self, room: Bounds) -> Result<Option<V3>, Limit> {
        let rooms = Along::ALL.map(|axis| axis.upward(room));
        // those that a line can meet that starts in `room` and goes up along an axis
        let chosen: Table<Met, Triangle> = self
            .triangles()
            .filter(|&t| {
                let own = Bounds::of(&self.triangle(t));
                rooms.iter().any(|&far| own.touches(far))
            })
            .collect();
        let boxes = chosen.iter().map(|&t| Bounds::of(&self.triangle(t)));
        let layers = Layers {
            s: self,
            normals: chosen.iter().map(|&t| self.normal(t).unit()).collect(),
            tree: BoxTree::new(boxes.collect()),
            chosen,
        };
        let size = self.bounds().size();
        let all: Vec<Met> = layers.chosen.ids().collect();
        let rows: Vec<&[Met]> = all.chunks(LONG).collect();
        let places = in_parallel(&rows, |row| {
            let (mut stack, mut found) = (Vec::new(), Vec::new());
            for &i in *row {
                let p = self.lookout(layers.chosen[i]);
                if !room.touches(Bounds::point(p)) {
                    continue;
                }
                let axis = Along::out_of(layers.normals[i], size);
                found.clear();
                let far = axis.upward(Bounds::point(p));
                layers.tree.collect(far, &mut stack, &mut found);
                step(LINE + found.len())?;
                if !layers.is_layered(i, p, axis, &found) {
                    return Ok(Some(p));
                }
            }
            Ok(None)
        });
        for place in places {
            if let Some(p) = place? {
                return Ok(Some(p));
            }
        }
        Ok(None)
    }
}

impl Layers<'_> {
    /// Whether the front of a triangle is outside and its back inside, counted along an axis from
    /// the place `p` on it. `found` are the triangles that a line from there can meet
    fn is_layered(&self, i: Met, p: V3, axis: Along, found: &[u32]) -> bool {
        let mut depth = 0i64;
        for o in found.iter().map(|&o| Met::new(o as usize)) {
            if o == i {
                continue;
            }
            let n = self.normals[o];
            let m = axis.part(n);
            // a wall along the line has no side to count
            if m.abs() < 1e-7 {
                continue;
            }
            let at = self.s.triangle(self.chosen[o]);
            let up = (at[0] - p).dot(n) / m;
            if up < -SPECK {
                continue;
            }
            let mut x = p;
            *axis.part_mut(&mut x) += up;
            let least = room_in(at, n, x);
            if least < -1e-9 {
                continue;
            }
            // on an edge nobody can tell which triangle is hit, and a face this close only touches
            if least <= 1e-9 || up <= SPECK {
                return true;
            }
            depth += if m > 0.0 { 1 } else { -1 };
        }
        depth == i64::from(axis.part(self.normals[i]) <= 0.0)
    }
}

/// How far a point in the plane of a triangle is inside of its nearest side. Below 0 it lies
/// outside
fn room_in(t: [V3; 3], normal: V3, x: V3) -> f64 {
    (0..3).fold(f64::INFINITY, |least, e| {
        let side = t[(e + 1) % 3] - t[e];
        least.min(side.cross(x - t[e]).dot(normal) / side.len())
    })
}

#[cfg(test)]
mod tests;
