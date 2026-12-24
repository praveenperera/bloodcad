//! What a solid still has to prove after a step that the search for crossings alone would pass

use crate::bounds::Bounds;
use crate::error::{ShapeError, ShapeErrorKind::Tangled};
use crate::fold::fold_in_file;
use crate::ids::{Id, Table, Triangle};
use crate::in_file::point_in_file;
use crate::solid::Solid;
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
    stack: Vec<u32>,
    found: Vec<u32>,
}

impl Solid {
    /// Passes on the result of a Boolean, which has already passed a stricter search for crossings
    ///
    /// It must also stay free of folds in a file, and there must be no material in front of any
    /// triangle and exactly one layer behind it
    pub(crate) fn proven_made(self) -> Result<Self, ShapeError> {
        if self.folds_in_file() || !self.is_layered_in(self.bounds()) {
            return Err(Tangled.into());
        }
        Ok(self)
    }

    /// Whether two triangles lie folded onto each other once coordinates are rounded to 32 bits
    ///
    /// Rounded around the middle of the part, because it is often moved before it is written
    fn folds_in_file(&self) -> bool {
        let middle = self.bounds().center();
        let places: Vec<[V3; 3]> = self
            .places()
            .map(|t| t.map(|p| point_in_file(p - middle)))
            .collect();
        fold_in_file(&places, self.pair()).is_some()
    }

    /// The place inside a triangle from which the search for layers looks. Uneven weights keep the
    /// line off the edges of neat models
    fn lookout(&self, t: Triangle) -> V3 {
        let [a, b, c] = self.triangle(t);
        a * 0.391 + b * 0.276 + c * 0.333
    }

    /// Whether the front of each triangle inside of `room` is outside and its back inside
    fn is_layered_in(&self, room: Bounds) -> bool {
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
        let mut layers = Layers {
            s: self,
            normals: chosen.iter().map(|&t| self.normal(t).unit()).collect(),
            tree: BoxTree::new(boxes.collect()),
            chosen,
            stack: Vec::new(),
            found: Vec::new(),
        };
        let size = self.bounds().size();
        layers.chosen.ids().all(|i| {
            let p = self.lookout(layers.chosen[i]);
            !room.touches(Bounds::point(p))
                || layers.is_layered(i, p, Along::out_of(layers.normals[i], size))
        })
    }
}

impl Layers<'_> {
    /// Whether the front of a triangle is outside and its back inside, counted along an axis from
    /// the place `p` on it
    fn is_layered(&mut self, i: Met, p: V3, axis: Along) -> bool {
        let far = axis.upward(Bounds::point(p));
        self.found.clear();
        self.tree.collect(far, &mut self.stack, &mut self.found);
        let mut depth = 0i64;
        for o in self.found.iter().map(|&o| Met::new(o as usize)) {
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
