//! Where something touches a part

use crate::cubes::Cubes;
use crate::lines::{Skin, V3, cross, dot, length, minus, plus, unit};
use std::collections::{HashMap, HashSet};

/// Where something touches a part
#[derive(Debug, Clone, Copy)]
pub enum Spot {
    /// The whole face through this place: all of a flat one, or a round one up to where it ends
    Face(V3),
    /// The surface up to `wide / 2` mm around this place. On a face, only this side of a wall counts. In the air, as in
    /// the middle of a screw hole, everything around it counts
    Around { at: V3, wide: f64 },
}

/// A small piece of the surface, with the way out of the material
///
/// `of` is its triangle
#[derive(Debug, Clone, Copy)]
pub struct Patch {
    pub at: V3,
    pub out: V3,
    pub area: f64,
    pub of: usize,
}

/// How far a place may be from the surface that it means, in mm
const NEAR: f64 = 0.25;
/// Neighbors that turn by at most so much belong to one round face
const SMOOTH: f64 = 0.9;
/// Normals of one flat face
const LEVEL: f64 = 0.99999;
/// The distance over which strain is evened out, in mm
use crate::bend::EVEN;

/// The place on a triangle that is nearest to `p`
pub fn nearest_on(p: V3, a: V3, b: V3, c: V3) -> V3 {
    let (ab, ac, ap) = (minus(b, a), minus(c, a), minus(p, a));
    let (d1, d2) = (dot(ab, ap), dot(ac, ap));
    if d1 <= 0.0 && d2 <= 0.0 {
        return a;
    }
    let bp = minus(p, b);
    let (d3, d4) = (dot(ab, bp), dot(ac, bp));
    if d3 >= 0.0 && d4 <= d3 {
        return b;
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        return plus(a, ab, d1 / (d1 - d3));
    }
    let cp = minus(p, c);
    let (d5, d6) = (dot(ab, cp), dot(ac, cp));
    if d6 >= 0.0 && d5 <= d6 {
        return c;
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        return plus(a, ac, d2 / (d2 - d6));
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && d4 - d3 >= 0.0 && d5 - d6 >= 0.0 {
        return plus(b, minus(c, b), (d4 - d3) / ((d4 - d3) + (d5 - d6)));
    }
    let sum = va + vb + vc;
    if !(sum > 0.0) {
        return a;
    }
    plus(plus(a, ab, vb / sum), ac, vc / sum)
}

/// The triangles at each edge, by the numbers of its two ends
type Edges = HashMap<(usize, usize), Vec<usize>>;

impl Skin {
    /// How far a place is from a triangle
    pub fn far_from(&self, p: V3, t: usize) -> f64 {
        length(minus(p, nearest_on(p, self.corner(t, 0), self.corner(t, 1), self.corner(t, 2))))
    }

    /// The triangle nearest to a place, and how far away it is
    pub fn nearest(&self, p: V3) -> (usize, f64) {
        let (mut best, mut far) = (0, f64::INFINITY);
        for t in 0..self.count() {
            let d = self.far_from(p, t);
            // of several at an edge, the largest one
            if d < far - 1e-9 || d < far + 1e-9 && length(self.out(t)) > length(self.out(best)) {
                best = t;
                far = far.min(d);
            }
        }
        (best, far)
    }

    /// The surface that something touches, in pieces of at most `fine` mm. Empty if nothing is there
    pub fn patches(&self, spot: Spot, fine: f64) -> Vec<Patch> {
        let mut out = Vec::new();
        match spot {
            Spot::Face(at) => {
                let (first, far) = self.nearest(at);
                if far > NEAR {
                    return out;
                }
                for t in self.face_from(first) {
                    let cut = Cut { of: t, up: unit(self.out(t)), fine, ball: None };
                    cut.split(&mut out, self.corner(t, 0), self.corner(t, 1), self.corner(t, 2));
                }
            }
            Spot::Around { at, wide } => {
                let (first, far) = self.nearest(at);
                let up = unit(self.out(first));
                let fine = fine.min(wide / 8.0);
                for t in 0..self.count() {
                    let own = unit(self.out(t));
                    if far <= NEAR && dot(own, up) < 0.1 || self.far_from(at, t) > wide / 2.0 {
                        continue;
                    }
                    let cut = Cut { of: t, up: own, fine, ball: Some((at, wide / 2.0)) };
                    cut.split(&mut out, self.corner(t, 0), self.corner(t, 1), self.corner(t, 2));
                }
            }
        }
        out
    }

    /// Whether a place lies where something touches the part, or right beside it
    pub fn touches(&self, spot: Spot, at: V3) -> bool {
        self.patches(spot, 1.0).iter().any(|p| length(minus(p.at, at)) < 1.0)
    }

    /// The triangles of one face. A flat one ends where it stops being flat. A round one goes on over neighbors that turn a
    /// little, but not into a flat face beside it, as from a rounded edge onto the walls
    fn face_from(&self, first: usize) -> Vec<usize> {
        let n = self.count();
        let mut names: HashMap<[u64; 3], usize> = HashMap::new();
        let mut key = Vec::new();
        for p in &self.corners {
            let next = names.len();
            key.push(*names.entry(p.map(|x| (x + 0.0).to_bits())).or_insert(next));
        }
        let mut edges: Edges = HashMap::new();
        for t in 0..n {
            for k in 0..3 {
                edges.entry(edge_key(&key, t, k)).or_default().push(t);
            }
        }
        let flat = self.spread(&key, &edges, first, LEVEL);
        let area: f64 = flat.iter().map(|&t| length(self.out(t))).sum();
        let round = self.spread(&key, &edges, first, SMOOTH);
        if round.len() == flat.len() {
            return flat;
        }
        // of the pieces that turn a little, those much larger than the one at hand are faces of their own
        let mut out = Vec::new();
        let mut done = vec![false; n];
        let mut same = 0.0;
        for t in round {
            if done[t] {
                continue;
            }
            let piece = self.spread(&key, &edges, t, LEVEL);
            let mut own = 0.0;
            for &q in &piece {
                own += length(self.out(q));
                done[q] = true;
            }
            if own <= 8.0 * area {
                same += own;
                out.extend(piece);
            }
        }
        // a flat face with small pieces beside it, such as rounded edges, is only itself
        if same < 4.0 * area { flat } else { out }
    }

    fn spread(&self, key: &[usize], edges: &Edges, first: usize, least: f64) -> Vec<usize> {
        let mut seen = HashSet::from([first]);
        let mut out = vec![first];
        let start = unit(self.out(first));
        let mut next = 0;
        while next < out.len() {
            let t = out[next];
            next += 1;
            let up = if least == LEVEL { start } else { unit(self.out(t)) };
            for k in 0..3 {
                for &q in edges.get(&edge_key(key, t, k)).map_or(&[][..], Vec::as_slice) {
                    if seen.contains(&q) || dot(unit(self.out(q)), up) < least {
                        continue;
                    }
                    seen.insert(q);
                    out.push(q);
                }
            }
        }
        out
    }

    /// Whether an inner corner within reach of a place turns by more than 30 degrees at one edge. The facets of a corner that is rounded by
    /// 1 mm or more turn by less
    pub fn is_sharp_at(&self, at: V3) -> bool {
        let near: Vec<usize> = (0..self.count()).filter(|&t| self.far_from(at, t) < 1.5 * EVEN).collect();
        for &one in &near {
            let up = unit(self.out(one));
            for &other in &near {
                if !(dot(up, unit(self.out(other))) < 0.866) {
                    continue;
                }
                for i in 0..3 {
                    for j in 0..3 {
                        let (a, b) = (self.corner(one, i), self.corner(one, (i + 1) % 3));
                        if self.corner(other, j) != b || self.corner(other, (j + 1) % 3) != a {
                            continue;
                        }
                        // the edge itself has to be near, and the far corner of the other triangle on the outside of this one
                        let far = self.corner(other, (j + 2) % 3);
                        if length(minus(at, nearest_on(at, a, b, b))) < 1.5 * EVEN && dot(up, minus(far, a)) > 1e-6 {
                            return true;
                        }
                    }
                }
            }
        }
        false
    }
}

fn edge_key(key: &[usize], t: usize, k: usize) -> (usize, usize) {
    let (a, b) = (key[3 * t + k], key[3 * t + (k + 1) % 3]);
    (a.min(b), a.max(b))
}

impl Spot {
    pub fn place(self) -> V3 {
        match self {
            Spot::Face(at) | Spot::Around { at, .. } => at,
        }
    }

    /// Whether what touches a spot, in these pieces, also touches some of another surface
    pub fn shares(self, own: &[Patch], others: &[Patch]) -> bool {
        let of: HashSet<usize> = own.iter().map(|p| p.of).collect();
        let (mut all, mut both) = (0.0, 0.0);
        for p in others {
            all += p.area;
            let near = match self {
                Spot::Face(_) => true,
                Spot::Around { at, wide } => length(minus(p.at, at)) <= wide / 2.0,
            };
            if near && of.contains(&p.of) {
                both += p.area;
            }
        }
        // pieces at the border of both may count for either
        both > 0.05 * all
    }
}

/// How a triangle is cut until its pieces are small. Only those whose middle is within a ball are kept
struct Cut {
    of: usize,
    up: V3,
    fine: f64,
    ball: Option<(V3, f64)>,
}

impl Cut {
    fn split(&self, out: &mut Vec<Patch>, a: V3, b: V3, c: V3) {
        if let Some((at, r)) = self.ball
            && length(minus(at, nearest_on(at, a, b, c))) > r
        {
            return;
        }
        let (x, y, z) = (length(minus(b, a)), length(minus(c, b)), length(minus(a, c)));
        let most = x.max(y).max(z);
        if most > self.fine {
            if x == most {
                let m = plus(a, minus(b, a), 0.5);
                self.split(out, a, m, c);
                self.split(out, m, b, c);
            } else if y == most {
                let m = plus(b, minus(c, b), 0.5);
                self.split(out, a, b, m);
                self.split(out, a, m, c);
            } else {
                let m = plus(c, minus(a, c), 0.5);
                self.split(out, a, b, m);
                self.split(out, m, b, c);
            }
            return;
        }
        let at = [(a[0] + b[0] + c[0]) / 3.0, (a[1] + b[1] + c[1]) / 3.0, (a[2] + b[2] + c[2]) / 3.0];
        if let Some((mid, r)) = self.ball
            && length(minus(at, mid)) > r
        {
            return;
        }
        let area = length(cross(minus(b, a), minus(c, a))) / 2.0;
        if area > 0.0 {
            out.push(Patch { at, out: self.up, area, of: self.of });
        }
    }
}

impl Cubes {
    /// The bit that a piece of the surface belongs to, and its place in the cube
    pub fn under(&self, p: &Patch) -> Option<(usize, V3)> {
        let g = &self.grid;
        // a surface that lies between two cubes belongs to the one with the material
        let inside = plus(p.at, p.out, -1e-4 * g.size);
        let (mut cell, mut at) = ([0; 3], [0.0; 3]);
        for k in 0..3 {
            cell[k] = g.index(k, inside[k]);
            at[k] = ((p.at[k] - g.low[k]) / g.size - cell[k] as f64).max(0.0).min(1.0);
        }
        let own = g.cell(cell);
        let (from, to) = (self.of_cell[own], self.of_cell[own + 1]);
        if from == to {
            return None;
        }
        if to == from + 1 {
            return Some((from, at));
        }
        // of two walls in one cube, the one with material closest to this place
        let (mut best, mut far) = (from, f64::INFINITY);
        for b in from..to {
            for q in self.grains(self.bits[b]) {
                let d = length(minus(q.at, at));
                if d < far {
                    best = b;
                    far = d;
                }
            }
        }
        Some((best, at))
    }
}
