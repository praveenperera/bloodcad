//! Tetrahedra that fill space behind a part, small where that is asked
//!
//! Cubes are cut into six tetrahedra each (Kuhn), and those in halves (Maubach 1995), so that every
//! mesh of them fits together without hanging corners, and each one is a mesh of the next finer
//! space. Only those that the part reaches into are kept

use std::collections::HashMap;

use bloodcad_kernel::{V3, v3};

use crate::bend::skin::Skin;

/// Halvings of a cube that corners can be told apart by
const STEPS: i32 = 1 << 20;

/// A corner of the lattice
#[derive(Clone, Copy, Debug)]
pub(crate) struct Corner {
    pub(crate) at: V3,
    pub(crate) is_inside: bool,
    key: [i32; 3],
}

/// One tetrahedron
#[derive(Clone, Debug)]
pub(crate) struct Cell {
    /// Its corners, in the order in which it is halved
    pub(crate) corners: [u32; 4],
    /// It is halved between the first corner and this one
    halved_at: u8,
    /// How often it shall still be halved
    pub(crate) wanted: u8,
    /// Its place in the tree of all cells
    leaf: u32,
    /// The triangles of the surface that may reach into it
    pub(crate) triangles: Vec<u32>,
}

/// A cell, or what it was halved into
#[derive(Clone, Copy, Debug)]
enum Node {
    /// Out of the part
    Empty,
    /// By its number, which is right once refining is done
    Cell(u32),
    /// Between the first corner and this one
    Halved(u8, [u32; 2]),
}

#[derive(Clone, Debug)]
pub(crate) struct Lattice {
    pub(crate) corners: Vec<Corner>,
    pub(crate) cells: Vec<Cell>,
    numbers: HashMap<[i32; 3], u32>,
    low: V3,
    size: f64,
    /// The middle of each edge that was halved
    halves: HashMap<(u32, u32), u32>,
    /// The first six are the cells of the first cube, and so on
    tree: Vec<Node>,
    /// Cubes along x, y and z
    counts: [i32; 3],
}

/// Six times the volume of a tetrahedron, above zero when `d` lies on the inner side of `a b c`
/// seen counterclockwise from outside
fn volume6(a: V3, b: V3, c: V3, d: V3) -> f64 {
    (a - d).dot((b - d).cross(c - d))
}

/// Where a segment goes through a triangle, from 0 at `a` to 1 at `b`
///
/// Neighbors get the same sign for the side that they share, so a segment never slips between them
pub(crate) fn crossing(s: &Skin, t: u32, a: V3, b: V3) -> Option<f64> {
    let [p, q, r] = s.places(t);
    let normal = (q - p).cross(r - p);
    let (from, to) = (normal.dot(a - p), normal.dot(b - p));
    if (from > 0.0) == (to > 0.0) {
        return None;
    }
    let corners = s.triangles[t as usize];
    let side = |j: usize| {
        let (p, q) = (corners[j], corners[(j + 1) % 3]);
        let [low, high] = [p.min(q), p.max(q)].map(|i| s.points[i as usize]);
        let much = volume6(a, b, low, high) > 0.0;
        much == (p < q)
    };
    let first = side(0);
    (first == side(1) && first == side(2)).then_some(from / (from - to))
}

impl Lattice {
    /// Cubes of about this size around a part
    pub(crate) fn new(s: &Skin, size: f64) -> Self {
        let b = s.bounds();
        // off the grid of the part by an odd share, and with room on all sides
        let low = b.low - v3(0.517, 0.463, 0.541) * size;
        let count = |from: f64, to: f64| ((to - from) / size + 0.37).ceil() as i32;
        let counts = [
            count(low.x, b.high.x),
            count(low.y, b.high.y),
            count(low.z, b.high.z),
        ];
        let mut out = Self {
            corners: Vec::new(),
            cells: Vec::new(),
            numbers: HashMap::new(),
            low,
            size,
            halves: HashMap::new(),
            tree: vec![Node::Empty; 6 * counts.iter().product::<i32>() as usize],
            counts,
        };
        let row = |i: [i32; 3]| ((i[2] * counts[1] + i[1]) * counts[0] + i[0]) as usize;
        let mut near: Vec<Vec<u32>> = vec![Vec::new(); counts.iter().product::<i32>() as usize];
        for t in 0..s.triangles.len() as u32 {
            let [p, q, r] = s.places(t);
            let (least, most) = (p.low(q).low(r) - low, p.high(q).high(r) - low);
            let index = |x: f64, k: usize| ((x / size).floor() as i32).clamp(0, counts[k] - 1);
            for k in index(least.z, 2)..=index(most.z, 2) {
                for j in index(least.y, 1)..=index(most.y, 1) {
                    for i in index(least.x, 0)..=index(most.x, 0) {
                        near[row([i, j, k])].push(t);
                    }
                }
            }
        }
        // from outside of the part along each row of cubes, every triangle on the way changes sides
        let steps = v3(1.0, 0.0, 0.0) * size;
        let mut inside: HashMap<[i32; 3], bool> = HashMap::new();
        for k in 0..=counts[2] {
            for j in 0..=counts[1] {
                let mut is_inside = false;
                inside.insert([0, j, k], false);
                for i in 0..counts[0] {
                    let from = out.place([i * STEPS, j * STEPS, k * STEPS]);
                    let cube = [i, j.min(counts[1] - 1), k.min(counts[2] - 1)];
                    let through = near[row(cube)].iter();
                    let through =
                        through.filter(|&&t| crossing(s, t, from, from + steps).is_some());
                    is_inside ^= through.count() % 2 == 1;
                    inside.insert([i + 1, j, k], is_inside);
                }
            }
        }
        for k in 0..counts[2] {
            for j in 0..counts[1] {
                for i in 0..counts[0] {
                    let triangles = &near[row([i, j, k])];
                    if triangles.is_empty() && !inside[&[i, j, k]] {
                        continue;
                    }
                    for (n, way) in WAYS.into_iter().enumerate() {
                        let leaf = (6 * row([i, j, k]) + n) as u32;
                        let mut at = [i, j, k];
                        let mut corners = [0; 4];
                        corners[0] = out.corner(at, inside[&at]);
                        for (n, axis) in way.into_iter().enumerate() {
                            at[axis] += 1;
                            corners[n + 1] = out.corner(at, inside[&at]);
                        }
                        out.add(
                            s,
                            Cell {
                                corners,
                                halved_at: 3,
                                wanted: 0,
                                leaf,
                                triangles: triangles.clone(),
                            },
                        );
                    }
                }
            }
        }
        out
    }

    fn place(&self, key: [i32; 3]) -> V3 {
        let part = |x: i32| f64::from(x) / f64::from(STEPS) * self.size;
        self.low + v3(part(key[0]), part(key[1]), part(key[2]))
    }

    /// The number of a corner of a cube
    fn corner(&mut self, cube: [i32; 3], is_inside: bool) -> u32 {
        self.number(cube.map(|x| x * STEPS), is_inside)
    }

    fn number(&mut self, key: [i32; 3], is_inside: bool) -> u32 {
        if let Some(&n) = self.numbers.get(&key) {
            return n;
        }
        let n = self.corners.len() as u32;
        let at = self.place(key);
        self.corners.push(Corner { at, is_inside, key });
        self.numbers.insert(key, n);
        n
    }

    pub(crate) fn places(&self, c: &Cell) -> [V3; 4] {
        c.corners.map(|n| self.corners[n as usize].at)
    }

    /// Keeps a cell if the part may reach into it, with only the triangles that may
    fn add(&mut self, s: &Skin, mut c: Cell) {
        let frame = Frame::new(self.places(&c));
        c.triangles.retain(|&t| {
            let of = s.places(t).map(|p| frame.shares(p));
            (0..4).all(|k| of.iter().any(|l| l[k] >= 0.0))
        });
        if !c.triangles.is_empty() || self.corners[c.corners[0] as usize].is_inside {
            self.tree[c.leaf as usize] = Node::Cell(self.cells.len() as u32);
            self.cells.push(c);
        }
    }

    fn halve(&mut self, s: &Skin, c: Cell) {
        let d = c.halved_at as usize;
        let [a, b] = [c.corners[0], c.corners[d]];
        let edge = (a.min(b), a.max(b));
        let middle = match self.halves.get(&edge) {
            Some(&n) => n,
            None => {
                let (from, to) = (self.corners[a as usize], self.corners[b as usize]);
                let key = std::array::from_fn(|k| i32::midpoint(from.key[k], to.key[k]));
                let at = self.place(key);
                let through = c.triangles.iter();
                let through = through.filter(|&&t| crossing(s, t, from.at, at).is_some());
                let n = self.number(key, from.is_inside ^ (through.count() % 2 == 1));
                self.halves.insert(edge, n);
                n
            }
        };
        let halved_at = if d == 1 { 3 } else { d as u8 - 1 };
        let mut first = c.corners;
        first[d] = middle;
        let mut second = c.corners;
        second.copy_within(1..=d, 0);
        second[d] = middle;
        let kids = self.tree.len() as u32;
        self.tree.extend([Node::Empty; 2]);
        self.tree[c.leaf as usize] = Node::Halved(d as u8, [kids, kids + 1]);
        for (corners, leaf) in [(first, kids), (second, kids + 1)] {
            let triangles = c.triangles.clone();
            self.add(
                s,
                Cell {
                    corners,
                    halved_at,
                    wanted: c.wanted.saturating_sub(1),
                    leaf,
                    triangles,
                },
            );
        }
    }

    /// Halves cells as often as they want, and as many others as it takes to fit together
    pub(crate) fn refine(&mut self, s: &Skin) {
        loop {
            let cells = std::mem::take(&mut self.cells);
            let mut is_done = true;
            for c in cells {
                if c.wanted > 0 || self.has_hanging(&c) {
                    is_done = false;
                    self.halve(s, c);
                } else {
                    self.cells.push(c);
                }
            }
            if is_done {
                for (n, c) in self.cells.iter().enumerate() {
                    self.tree[c.leaf as usize] = Node::Cell(n as u32);
                }
                return;
            }
        }
    }

    /// The cell around a place, and the place as shares of its corners. Nothing far out of the part
    pub(crate) fn find(&self, at: V3) -> Option<(u32, [f64; 4])> {
        let p = (at - self.low) * (1.0 / self.size);
        let p = [p.x, p.y, p.z];
        let cube: [i32; 3] = std::array::from_fn(|k| p[k].floor() as i32);
        if (0..3).any(|k| cube[k] < 0 || cube[k] >= self.counts[k]) {
            return None;
        }
        let part: [f64; 3] = std::array::from_fn(|k| p[k] - f64::from(cube[k]));
        let is_ordered =
            |way: &[usize; 3]| part[way[0]] >= part[way[1]] && part[way[1]] >= part[way[2]];
        let n = WAYS.iter().position(is_ordered)?;
        let way = WAYS[n];
        let mut s = [
            1.0 - part[way[0]],
            part[way[0]] - part[way[1]],
            part[way[1]] - part[way[2]],
            part[way[2]],
        ];
        let row = (cube[2] * self.counts[1] + cube[1]) * self.counts[0] + cube[0];
        let mut node = 6 * row as usize + n;
        loop {
            match self.tree[node] {
                Node::Empty => return None,
                Node::Cell(n) => return Some((n, s)),
                Node::Halved(d, kids) => {
                    let d = usize::from(d);
                    let (first, last) = (s[0], s[d]);
                    if first >= last {
                        s[0] = first - last;
                        s[d] = 2.0 * last;
                        node = kids[0] as usize;
                    } else {
                        s.copy_within(1..=d, 0);
                        s[d - 1] = last - first;
                        s[d] = 2.0 * first;
                        node = kids[1] as usize;
                    }
                }
            }
        }
    }

    /// Halves every cell this often
    pub(crate) fn refine_all(&mut self, s: &Skin, times: u8) {
        self.cells.iter_mut().for_each(|c| c.wanted = times);
        self.refine(s);
    }

    fn has_hanging(&self, c: &Cell) -> bool {
        EDGES.iter().any(|&[i, j]| {
            let (a, b) = (c.corners[i], c.corners[j]);
            self.halves.contains_key(&(a.min(b), a.max(b)))
        })
    }
}

/// The orders in which the cells of a cube go along x, y and z
const WAYS: [[usize; 3]; 6] = [
    [0, 1, 2],
    [0, 2, 1],
    [1, 0, 2],
    [1, 2, 0],
    [2, 0, 1],
    [2, 1, 0],
];

/// The edges of a tetrahedron by the places of their ends
pub(crate) const EDGES: [[usize; 2]; 6] = [[0, 1], [0, 2], [0, 3], [1, 2], [1, 3], [2, 3]];

/// How a cell lies in space
#[derive(Clone, Copy, Debug)]
pub(crate) struct Frame {
    /// How the share of each corner changes from place to place
    pub(crate) slopes: [V3; 4],
    start: V3,
    pub(crate) volume: f64,
    /// 1, or -1 for corners in the other order
    pub(crate) sign: f64,
}

impl Frame {
    pub(crate) fn new(p: [V3; 4]) -> Self {
        let [a, b, c] = [p[1] - p[0], p[2] - p[0], p[3] - p[0]];
        let six = a.dot(b.cross(c));
        let [x, y, z] = [b.cross(c), c.cross(a), a.cross(b)].map(|v| v * (1.0 / six));
        Self {
            slopes: [-(x + y + z), x, y, z],
            start: p[0],
            volume: six.abs() / 6.0,
            sign: six.signum(),
        }
    }

    /// How much each corner counts for a place. All four are above zero inside, and add up to 1
    pub(crate) fn shares(&self, p: V3) -> [f64; 4] {
        let d = p - self.start;
        let [x, y, z] = [1, 2, 3].map(|k| self.slopes[k].dot(d));
        [1.0 - x - y - z, x, y, z]
    }
}
