//! The thinnest places of a solid, found in a way of its own
//!
//! A wall is thinnest where the way through it is as short as any way beside it. So the surface at each
//! end lies behind the plane square to the way. A groove over a face, two bores side by side and two
//! pockets corner to corner have such a place each, however steep their faces are, and a sharp outer
//! edge has none. Two triangles have one shortest way between them, or a whole field of them when they
//! are parallel, so to look at every close pair of triangles finds all such places
//!
//! It shares no code with the check of the SDK, the one of `feruscad-check` or `Solid::thinnest_wall`

use std::collections::HashMap;

type P = [f64; 3];

fn sub(a: P, b: P) -> P {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn along(a: P, d: P, t: f64) -> P {
    [a[0] + d[0] * t, a[1] + d[1] * t, a[2] + d[2] * t]
}

fn dot(a: P, b: P) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: P, b: P) -> P {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn len(a: P) -> f64 {
    dot(a, a).sqrt()
}

/// How far the surface at an end may come before the plane there, as the sine of an angle. Rounded
/// points turn small triangles by about that much
const BEFORE: f64 = 1e-3;

/// Ways that differ by less count as equally short, in mm
const SAME: f64 = 1e-9;

/// A way through material that no way beside it is shorter than
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Narrow {
    /// Its length in mm
    pub size: f64,
    /// Where it starts and ends
    pub ends: [P; 2],
}

impl Narrow {
    /// The share of its way that goes up or down
    pub fn rise(&self) -> f64 {
        let way = sub(self.ends[1], self.ends[0]);
        way[2].abs() / len(way)
    }
}

struct Node {
    low: P,
    high: P,
    /// The children of a branch, or the first and the last place in `order` of a leaf
    inner: Result<[usize; 2], (usize, usize)>,
}

/// The triangles with a tree of boxes around them
pub struct Walls {
    faces: Vec<[P; 3]>,
    corners: Vec<[usize; 3]>,
    around: Vec<Vec<usize>>,
    order: Vec<usize>,
    nodes: Vec<Node>,
}

impl Walls {
    /// Takes the corners of each triangle, seen counterclockwise from outside. Equal places are one
    /// point
    pub fn new(faces: Vec<[P; 3]>) -> Self {
        let mut seen: HashMap<[u64; 3], usize> = HashMap::new();
        let mut around: Vec<Vec<usize>> = Vec::new();
        let mut corners = Vec::new();
        for (t, f) in faces.iter().enumerate() {
            corners.push(f.map(|p| {
                let id = *seen
                    .entry(p.map(|x| (x + 0.0).to_bits()))
                    .or_insert_with(|| {
                        around.push(Vec::new());
                        around.len() - 1
                    });
                around[id].push(t);
                id
            }));
        }
        let mut all = Self {
            order: (0..faces.len()).collect(),
            faces,
            corners,
            around,
            nodes: Vec::new(),
        };
        if !all.faces.is_empty() {
            all.grow(0, all.faces.len());
        }
        all
    }

    fn box_of(&self, t: usize) -> [P; 2] {
        let f = self.faces[t];
        let of =
            |pick: fn(f64, f64) -> f64| [0, 1, 2].map(|k| pick(pick(f[0][k], f[1][k]), f[2][k]));
        [of(f64::min), of(f64::max)]
    }

    fn grow(&mut self, from: usize, to: usize) -> usize {
        let (mut low, mut high) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
        for &t in &self.order[from..to] {
            let [l, h] = self.box_of(t);
            for k in 0..3 {
                low[k] = low[k].min(l[k]);
                high[k] = high[k].max(h[k]);
            }
        }
        let id = self.nodes.len();
        self.nodes.push(Node {
            low,
            high,
            inner: Err((from, to)),
        });
        if to - from > 4 {
            let size = sub(high, low);
            let k = (0..3)
                .max_by(|&a, &b| size[a].total_cmp(&size[b]))
                .unwrap_or(0);
            let faces = &self.faces;
            let middle = |t: usize| faces[t].iter().map(|p| p[k]).sum::<f64>();
            let half = (to - from) / 2;
            self.order[from..to]
                .select_nth_unstable_by(half, |&a, &b| middle(a).total_cmp(&middle(b)));
            let left = self.grow(from, from + half);
            let right = self.grow(from + half, to);
            self.nodes[id].inner = Ok([left, right]);
        }
        id
    }

    /// All triangles whose boxes come within `reach` of the box of one, and that have a higher number
    fn near(&self, t: usize, reach: f64, out: &mut Vec<usize>) {
        out.clear();
        let [low, high] = self.box_of(t);
        let mut open = vec![0];
        while let Some(n) = open.pop() {
            let node = &self.nodes[n];
            if (0..3).any(|k| node.low[k] > high[k] + reach || node.high[k] < low[k] - reach) {
                continue;
            }
            match node.inner {
                Ok(both) => open.extend(both),
                Err((a, b)) => out.extend(self.order[a..b].iter().filter(|&&o| o > t)),
            }
        }
    }

    /// Whether the surface at a place of a triangle lies behind the plane square to `way`, with
    /// material ahead
    fn stays_behind(&self, t: usize, p: P, way: P) -> bool {
        let size = len(way);
        let here = |q: P| len(sub(q, p)) < 1e-7;
        let f = self.faces[t];
        // the triangles at a corner, at an edge, or this one alone
        let mine: Vec<usize> = if let Some(k) = (0..3).find(|&k| here(f[k])) {
            self.around[self.corners[t][k]].clone()
        } else if let Some(k) = (0..3).find(|&k| {
            let (a, side) = (f[k], sub(f[(k + 1) % 3], f[k]));
            let s = (dot(sub(p, a), side) / dot(side, side)).clamp(0.0, 1.0);
            here(along(a, side, s))
        }) {
            let [a, b] = [self.corners[t][k], self.corners[t][(k + 1) % 3]];
            let has_b = |o: &&usize| self.corners[**o].contains(&b);
            self.around[a].iter().filter(has_b).copied().collect()
        } else {
            vec![t]
        };
        let mut facing = 0.0_f64;
        for &o in &mine {
            let f = self.faces[o];
            for q in f {
                let u = sub(q, p);
                if !here(q) && dot(u, way) > BEFORE * len(u) * size {
                    return false;
                }
            }
            let n = cross(sub(f[1], f[0]), sub(f[2], f[0]));
            let turn = dot(n, way) / (len(n) * size);
            if turn.abs() > facing.abs() {
                facing = turn;
            }
        }
        facing < 0.0
    }

    /// Hands every narrow place up to `most` mm to `take`
    pub fn each(&self, most: f64, mut take: impl FnMut(Narrow)) {
        let mut near = Vec::new();
        for t in 0..self.faces.len() {
            self.near(t, most, &mut near);
            for &o in &near {
                let touch = self.corners[t].iter().any(|c| self.corners[o].contains(c));
                if touch {
                    continue;
                }
                let Some(ends) = shortest(self.faces[t], self.faces[o], most) else {
                    continue;
                };
                let way = sub(ends[1], ends[0]);
                let size = len(way);
                if size > 1e-6
                    && self.stays_behind(t, ends[0], way)
                    && self.stays_behind(o, ends[1], sub([0.0; 3], way))
                {
                    take(Narrow { size, ends });
                }
            }
        }
    }

    /// The thinnest place under `most` mm among those that `fits` takes
    ///
    /// A place is found as soon as the reach is as long as it, so a short reach comes first
    pub fn thinnest(&self, most: f64, fits: impl Fn(&Narrow) -> bool) -> Option<Narrow> {
        let mut reach = most / 16.0;
        loop {
            let mut best: Option<Narrow> = None;
            self.each(reach, |n| {
                if fits(&n) && best.is_none_or(|b| n.size < b.size) {
                    best = Some(n);
                }
            });
            if best.is_some() || reach >= most {
                return best;
            }
            reach = (2.0 * reach).min(most);
        }
    }
}

/// The shortest way between two triangles that do not cross, up to `most`. Of a field of ways that are
/// equally short it is one in the middle
fn shortest(a: [P; 3], b: [P; 3], most: f64) -> Option<[P; 2]> {
    let mut ways: Vec<(f64, [P; 2])> = Vec::with_capacity(15);
    let mut add = |p: P, q: P| ways.push((len(sub(p, q)), [p, q]));
    for p in a {
        if let Some(q) = foot(p, b) {
            add(p, q);
        }
    }
    for q in b {
        if let Some(p) = foot(q, a) {
            add(p, q);
        }
    }
    for i in 0..3 {
        for j in 0..3 {
            let [p, q] = between([a[i], a[(i + 1) % 3]], [b[j], b[(j + 1) % 3]]);
            add(p, q);
        }
    }
    let least = ways.iter().fold(f64::INFINITY, |m, w| m.min(w.0));
    if least > most {
        return None;
    }
    // all shortest ways together are convex, so their mean is one of them
    let same: Vec<[P; 2]> = ways
        .iter()
        .filter(|w| w.0 <= least + SAME)
        .map(|w| w.1)
        .collect();
    let share = 1.0 / same.len() as f64;
    let mean = |e: usize| same.iter().fold([0.0; 3], |m, w| along(m, w[e], share));
    Some([mean(0), mean(1)])
}

/// The place of a triangle straight below or above a point, if that lies in it
fn foot(p: P, [a, b, c]: [P; 3]) -> Option<P> {
    let n = cross(sub(b, a), sub(c, a));
    let size = dot(n, n);
    if size == 0.0 {
        return None;
    }
    let q = along(p, n, -dot(sub(p, a), n) / size);
    let is_in = |a: P, b: P| dot(cross(sub(b, a), sub(q, a)), n) >= 0.0;
    (is_in(a, b) && is_in(b, c) && is_in(c, a)).then_some(q)
}

/// The shortest way between two pieces of lines
fn between([a, b]: [P; 2], [c, d]: [P; 2]) -> [P; 2] {
    let (u, v, w) = (sub(b, a), sub(d, c), sub(a, c));
    let (uu, uv, vv, uw, vw) = (dot(u, u), dot(u, v), dot(v, v), dot(u, w), dot(v, w));
    let open = uu * vv - uv * uv;
    let on = |x: f64| x.clamp(0.0, 1.0);
    let s = if open > 1e-14 * uu * vv {
        on((uv * vw - vv * uw) / open)
    } else {
        0.5
    };
    let t = on((uv * s + vw) / vv);
    let s = on((uv * t - uw) / uu);
    [along(a, u, s), along(c, v, t)]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A block with triangles that face out, or in for a hollow
    fn block(low: P, high: P) -> Vec<[P; 3]> {
        let at = |i: usize| [0, 1, 2].map(|k| if i >> k & 1 == 0 { low[k] } else { high[k] });
        let sides = [
            [0, 2, 3, 1],
            [4, 5, 7, 6],
            [0, 1, 5, 4],
            [2, 6, 7, 3],
            [0, 4, 6, 2],
            [1, 3, 7, 5],
        ];
        sides
            .iter()
            .flat_map(|&[a, b, c, d]| [[a, b, c], [a, c, d]])
            .map(|t| t.map(at))
            .collect()
    }

    fn least(faces: Vec<[P; 3]>) -> Option<f64> {
        Walls::new(faces).thinnest(100.0, |_| true).map(|n| n.size)
    }

    #[test]
    fn a_block_is_as_thin_as_its_shortest_side() {
        let size = least(block([0.0; 3], [7.0, 3.0, 5.0])).unwrap();
        assert!((size - 3.0).abs() < 1e-9);
    }

    #[test]
    fn a_hollow_corner_to_corner_with_another_one_leaves_what_is_between_the_corners() {
        let hollow = |low, high| block(low, high).into_iter().map(|[a, b, c]| [a, c, b]);
        let mut all = block([0.0; 3], [30.0; 3]);
        all.extend(hollow([5.0; 3], [14.0; 3]));
        all.extend(hollow([14.3, 14.4, 5.0], [25.0; 3]));
        // the upright edges are 0.5 apart
        assert!((least(all).unwrap() - 0.5).abs() < 1e-9);
    }

    #[test]
    fn a_sharp_outer_edge_is_no_wall() {
        // a wedge of 27 degrees, 4 high
        let (a, b, c) = ([0.0, 0.0], [8.0, 0.0], [0.0, 4.0]);
        let at = |p: [f64; 2], y: f64| [p[0], y, p[1]];
        let mut f = vec![
            [at(a, 0.0), at(b, 0.0), at(c, 0.0)],
            [at(a, 9.0), at(c, 9.0), at(b, 9.0)],
        ];
        for (p, q) in [(a, b), (b, c), (c, a)] {
            f.push([at(p, 0.0), at(p, 9.0), at(q, 9.0)]);
            f.push([at(p, 0.0), at(q, 9.0), at(q, 0.0)]);
        }
        assert!((least(f).unwrap() - 9.0).abs() < 1e-9);
    }
}
