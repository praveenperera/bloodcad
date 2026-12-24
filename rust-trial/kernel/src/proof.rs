//! `proven_made` of `cad/sweep_proof.blood`: the result of a Boolean once more, as a file would hold it

use crate::bounds::Bounds;
use crate::fold::fold_in_file;
use crate::math::{V3, v3};
use crate::solid::{ShapeError, Solid};
use crate::tolerance::{REACH, SPECK};
use crate::tree::BoxTree;

fn round32(x: f64) -> f64 {
    f64::from(x as f32 + 0.0)
}

fn rounded_from(p: V3, middle: V3) -> V3 {
    let d = p.minus(middle);
    v3(round32(d.x), round32(d.y), round32(d.z))
}

#[inline]
fn part_along(v: V3, axis: usize) -> f64 {
    match axis {
        0 => v.x,
        1 => v.y,
        _ => v.z,
    }
}

#[inline]
fn moved_along(mut p: V3, axis: usize, by: f64) -> V3 {
    match axis {
        0 => p.x += by,
        1 => p.y += by,
        _ => p.z += by,
    }
    p
}

fn line_axis(n: V3, size: V3) -> usize {
    let mut best = 0;
    let mut most = 0.0;
    for axis in 0..3 {
        let slant = part_along(n, axis).abs();
        let value = if slant < 0.5 { 0.0 } else { slant / part_along(size, axis) };
        if value > most {
            most = value;
            best = axis;
        }
    }
    best
}

/// The triangles that a line can meet, with their normals and a tree over them
struct Row {
    chosen: Vec<usize>,
    normals: Vec<V3>,
    tree: BoxTree,
    stack: Vec<usize>,
    found: Vec<usize>,
}

impl Solid {
    /// Passes the result of a Boolean on when it neither folds in a file nor has material on the wrong side
    pub fn proven_made(self) -> Result<Solid, ShapeError> {
        if self.folds_in_file() || !self.is_layered_in(self.bounds()) {
            return Err(ShapeError::Tangled);
        }
        Ok(self)
    }

    fn folds_in_file(&self) -> bool {
        let middle = self.bounds().center();
        let places: Vec<[V3; 3]> =
            (0..self.triangle_count()).map(|t| self.triangle(t).map(|p| rounded_from(p, middle))).collect();
        fold_in_file(&places, &self.pair).is_some()
    }

    fn lookout(&self, t: usize) -> V3 {
        self.corner(3 * t)
            .times(0.391)
            .plus(self.corner(3 * t + 1).times(0.276))
            .plus(self.corner(3 * t + 2).times(0.333))
    }

    fn met_from(&self, room: Bounds) -> Vec<usize> {
        let far = 2.0 * REACH;
        let x = Bounds { high: v3(far, room.high.y, room.high.z), ..room };
        let y = Bounds { high: v3(room.high.x, far, room.high.z), ..room };
        let z = Bounds { high: v3(room.high.x, room.high.y, far), ..room };
        let mut out = vec![];
        for t in 0..self.triangle_count() {
            let own = Bounds::of(&self.triangle(t));
            if own.touches(&x) || own.touches(&y) || own.touches(&z) {
                out.push(t);
            }
        }
        out
    }

    fn is_layered_in(&self, room: Bounds) -> bool {
        let chosen = self.met_from(room);
        let boxes = chosen.iter().map(|&t| Bounds::of(&self.triangle(t))).collect();
        let normals = chosen.iter().map(|&t| self.normal(t).unit()).collect();
        let size = self.bounds().size();
        let mut row = Row { chosen, normals, tree: BoxTree::new(boxes), stack: vec![], found: vec![] };
        for i in 0..row.chosen.len() {
            let p = self.lookout(row.chosen[i]);
            let axis = line_axis(row.normals[i], size);
            if room.touches(&Bounds { low: p, high: p }) && !self.is_layered(i, p, axis, &mut row) {
                return false;
            }
        }
        true
    }

    fn is_layered(&self, i: usize, p: V3, axis: usize, row: &mut Row) -> bool {
        let n = row.normals[i];
        let mut far = Bounds { low: p, high: p };
        match axis {
            0 => far.high.x = 2.0 * REACH,
            1 => far.high.y = 2.0 * REACH,
            _ => far.high.z = 2.0 * REACH,
        }
        row.found.clear();
        row.tree.collect(&far, &mut row.stack, &mut row.found);
        let mut depth = 0i64;
        for &o in &row.found {
            if o == i {
                continue;
            }
            let m = part_along(row.normals[o], axis);
            if m.abs() < 1e-7 {
                continue;
            }
            let up = self.corner(3 * row.chosen[o]).minus(p).dot(row.normals[o]) / m;
            if up < -SPECK {
                continue;
            }
            let least = self.room_in(row.chosen[o], row.normals[o], moved_along(p, axis, up));
            if least < -1e-9 {
                continue;
            }
            if least <= 1e-9 || up <= SPECK {
                return true;
            }
            depth += if m > 0.0 { 1 } else { -1 };
        }
        depth == (if part_along(n, axis) > 0.0 { 0 } else { 1 })
    }

    fn room_in(&self, t: usize, normal: V3, x: V3) -> f64 {
        let mut least = f64::INFINITY;
        for e in 0..3 {
            let from = self.corner(3 * t + e);
            let side = self.corner(3 * t + (e + 1) % 3).minus(from);
            least = least.min(side.cross(x.minus(from)).dot(normal) / side.len());
        }
        least
    }
}
