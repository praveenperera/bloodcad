//! `cad/sweep_proof.blood`: a result once more, as a file would hold it

use crate::bounds::Bounds;
use crate::fault::Fault;
use crate::fold::{Sides, axis_parts, file_facet, fold_in_file, folded_among};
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

/// A number that is the same for a triangle from each of its corners
fn triangle_key(t: [V3; 3]) -> usize {
    let mut sum: u64 = 0;
    for p in t {
        let part = |x: f64, by: u64| (x + 0.0).to_bits().wrapping_mul(by);
        let k = part(p.x, 0x9e37_79b9_7f4a_7c15) ^ part(p.y, 0xc2b2_ae3d_27d4_eb4f) ^ part(p.z, 0x1656_67b1_9e37_79f9);
        sum = sum.wrapping_add((k ^ k >> 29).wrapping_mul(0xbf58_476d_1ce4_e5b9));
    }
    (sum ^ sum >> 32) as usize
}

fn is_same_triangle(a: [V3; 3], b: [V3; 3]) -> bool {
    (0..3).any(|k| a[0] == b[k] && a[1] == b[(k + 1) % 3] && a[2] == b[(k + 2) % 3])
}

impl Sides {
    /// Whether any chosen triangle can lie across from this one
    fn may_face(&self, at: [V3; 3], middle: V3, near: Bounds) -> bool {
        let room = Bounds::of(&at);
        let room = Bounds { low: room.low.minus(middle), high: room.high.minus(middle) }.grown(SPECK);
        if !room.touches(&near) {
            return false;
        }
        let n = at[1].minus(at[0]).cross(at[2].minus(at[0]));
        let parts = axis_parts(n.times(-1.0));
        let most = 0.6 * n.x.abs().max(n.y.abs()).max(n.z.abs());
        self.trees
            .iter()
            .zip(parts)
            .any(|(tree, part)| part >= most && tree.nodes.first().is_some_and(|n| n.bounds.touches(&room)))
    }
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

    /// The same for a solid that differs from a proven one only near `room`
    pub(crate) fn proven_near(self, before: &Solid, room: Bounds) -> Result<Solid, ShapeError> {
        if self.folds_since(before) || !self.is_layered_in(room.grown(SPECK)) {
            return Err(ShapeError::Tangled);
        }
        Ok(self)
    }

    pub(crate) fn is_sound(&self) -> Result<bool, Fault> {
        Ok(!self.crosses_itself()? && !self.folds_in_file() && self.is_layered_in(self.bounds()))
    }

    fn in_file(&self, t: usize, middle: V3) -> [V3; 3] {
        self.triangle(t).map(|p| rounded_from(p, middle))
    }

    fn folds_in_file(&self) -> bool {
        let middle = self.bounds().center();
        let places: Vec<[V3; 3]> = (0..self.triangle_count()).map(|t| self.in_file(t, middle)).collect();
        fold_in_file(&places, &self.pair).is_some()
    }

    /// Looks for folds only among triangles that `before` did not have and what lies beside or across from them
    fn folds_since(&self, before: &Solid) -> bool {
        let middle = self.bounds().center();
        if middle.minus(before.bounds().center()).len() > 0.0 {
            return self.folds_in_file();
        }
        let fresh = self.fresh_since(before);
        let none = fresh.len();
        let mut chosen: Vec<usize> = (0..none).filter(|&t| fresh[t]).collect();
        let mut place = vec![none; none];
        for (i, &t) in chosen.iter().enumerate() {
            place[t] = i;
        }
        let mut facets: Vec<_> = chosen.iter().map(|&t| file_facet(self.in_file(t, middle))).collect();
        let mut sides = Sides::of(&facets);
        let near = facets.iter().fold(Bounds::none(), |b, f| b.join(f.file_box()));
        for i in 0..chosen.len() {
            for h in 3 * chosen[i]..3 * chosen[i] + 3 {
                let t = self.pair[h] / 3;
                if place[t] == none {
                    place[t] = chosen.len();
                    chosen.push(t);
                    facets.push(file_facet(self.in_file(t, middle)));
                }
            }
        }
        let mut found = vec![];
        for t in 0..none {
            if place[t] != none || !sides.may_face(self.triangle(t), middle, near) {
                continue;
            }
            let f = file_facet(self.in_file(t, middle));
            sides.collect_opposite(&f, &mut found);
            if !found.is_empty() {
                place[t] = chosen.len();
                chosen.push(t);
                facets.push(f);
            }
        }
        let mut pair = vec![];
        for &t in &chosen {
            for h in 3 * t..3 * t + 3 {
                let other = self.pair[h];
                let at = place[other / 3];
                pair.push(if at == none { pair.len() } else { 3 * at + other % 3 });
            }
        }
        folded_among(&facets, &pair, &vec![0; facets.len()], 1).is_some() && self.folds_in_file()
    }

    /// Which triangles are not in `before`
    fn fresh_since(&self, before: &Solid) -> Vec<bool> {
        let mut size = 16;
        while size < 2 * before.triangle_count() {
            size *= 2;
        }
        let mut table = vec![0; size];
        for t in 0..before.triangle_count() {
            let mut at = triangle_key(before.triangle(t)) & (size - 1);
            while table[at] != 0 {
                at = (at + 1) & (size - 1);
            }
            table[at] = t + 1;
        }
        (0..self.triangle_count())
            .map(|t| {
                let own = self.triangle(t);
                let mut at = triangle_key(own) & (size - 1);
                while table[at] != 0 && !is_same_triangle(own, before.triangle(table[at] - 1)) {
                    at = (at + 1) & (size - 1);
                }
                table[at] == 0
            })
            .collect()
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
