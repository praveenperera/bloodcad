//! How the surface runs through one cell of a grid
//!
//! These are marching cubes with loops found from the corners instead of a table of triangles.
//! Corner `i` of a cell lies at the bits of `i`: x is bit 0, y bit 1 and z bit 2. Edge `4d + k` runs
//! along direction `d`, where the two bits of `k` place it along the other two directions in rising
//! order. The surface crosses every edge between material and air at one point, which all cells
//! around the edge share, so nothing can open

use std::sync::LazyLock;

use crate::tolerance::LEVEL;
use crate::vector::V3;

/// Two triangles at one edge need their far corners this much apart in mm, or they count as folded
const FOLD: f64 = 1e-4;

/// Three edges of a cell, where the corners of a triangle lie
pub(crate) type EdgeTriangle = [u8; 3];

/// The corners of each of the 12 edges, from low to high
pub(crate) const CELL_EDGES: [(usize, usize); 12] = {
    let mut edges = [(0, 0); 12];
    let mut e = 0;
    while e < 12 {
        let (d, low, high) = (e / 4, e % 2, e / 2 % 2);
        let from = match d {
            0 => low << 1 | high << 2,
            1 => low | high << 2,
            _ => low | high << 1,
        };
        edges[e] = (from, from | 1 << d);
        e += 1;
    }
    edges
};

/// The edge between two neighboring corners
fn edge_between(a: usize, b: usize) -> usize {
    let from = a & b;
    match a ^ b {
        1 => from >> 1 & 3,
        2 => 4 + (from & 1 | from >> 1 & 2),
        _ => 8 + (from & 3),
    }
}

/// The two faces of the cell that an edge lies on, as bits. Face `2d + s` lies at side `s` of
/// direction `d`
fn edge_faces(e: u8) -> u8 {
    let (from, to) = CELL_EDGES[usize::from(e)];
    (0..3)
        .filter(|d| from >> d & 1 == to >> d & 1)
        .fold(0, |faces, d| faces | 1 << (2 * d + (from >> d & 1)))
}

/// The triangles of one cell for one pattern of full corners
pub(crate) struct CellPattern {
    /// Every way to split all loops of the pattern into triangles
    ways: Vec<Vec<EdgeTriangle>>,
}

/// The patterns of all 256 ways to fill the corners. Bit `i` stands for corner `i`
pub(crate) static PATTERNS: LazyLock<Vec<CellPattern>> =
    LazyLock::new(|| (0..256).map(CellPattern::new).collect());

impl CellPattern {
    fn new(full: usize) -> Self {
        let ways = cell_loops(full).iter().fold(vec![vec![]], |ways, ring| {
            let mine = loop_ways(ring);
            ways.iter()
                .flat_map(|a| mine.iter().map(|b| [a.as_slice(), b].concat()))
                .collect()
        });
        Self { ways }
    }

    /// Picks a way whose triangles stay apart, and among those the one with the shortest edges.
    /// `at` has the places on the edges of the cell
    pub(crate) fn best(&self, at: &[V3; 12]) -> Option<&[EdgeTriangle]> {
        let mut best = None;
        let mut least = f64::INFINITY;
        for way in &self.ways {
            let mut size = 0.0;
            for t in way {
                let [a, b, c] = t.map(|e| at[usize::from(e)]);
                let (ab, bc, ca) = (a - b, b - c, c - a);
                size += ab.dot(ab) + bc.dot(bc) + ca.dot(ca);
            }
            if size >= least || crosses_itself(way, at) {
                continue;
            }
            least = size;
            best = Some(way.as_slice());
        }
        best
    }
}

/// The closed loops in which the surface crosses the faces of the cell, with material on the left
///
/// On a face with two full corners across from each other, each is cut off alone. Both cells at
/// the face see the same corners, so they agree
fn cell_loops(full: usize) -> Vec<Vec<u8>> {
    let is_full = |corner: usize| full >> corner & 1 == 1;
    let mut next: [Option<usize>; 12] = [None; 12];
    for d in 0..3 {
        for side in 0..2 {
            // the corners around the face, counterclockwise seen from outside of the cell
            let (u, v) = (1 << ((d + 1) % 3), 1 << ((d + 2) % 3));
            let base = side << d;
            let ring = if side == 1 {
                [base, base | u, base | u | v, base | v]
            } else {
                [base, base | v, base | u | v, base | u]
            };
            for i in 0..4 {
                let (here, after) = (ring[i], ring[(i + 1) % 4]);
                if !is_full(here) || is_full(after) {
                    continue;
                }
                // leaves the material here, and comes back at the start of this run of full corners
                let mut k = i;
                while is_full(ring[(k + 3) % 4]) {
                    k = (k + 3) % 4;
                }
                next[edge_between(ring[k], ring[(k + 3) % 4])] = Some(edge_between(here, after));
            }
        }
    }
    let mut loops = Vec::new();
    for e in 0..12 {
        let mut ring = Vec::new();
        let mut at = e;
        while let Some(after) = next[at].take() {
            ring.push(at as u8);
            at = after;
        }
        if !ring.is_empty() {
            loops.push(ring);
        }
    }
    loops
}

/// Every way to split a loop into triangles without an edge inside a face of the cell
///
/// The cell behind the face could draw the same edge, and then four triangles would meet there
fn loop_ways(ring: &[u8]) -> Vec<Vec<EdgeTriangle>> {
    let last = ring.len() - 1;
    if last < 2 {
        return vec![vec![]];
    }
    let shares_a_face = |a: usize, b: usize| edge_faces(ring[a]) & edge_faces(ring[b]) != 0;
    let mut ways = Vec::new();
    // the triangle on the side from the last point to the first has its tip at k
    for k in 1..last {
        if k > 1 && shares_a_face(0, k) || k + 1 < last && shares_a_face(k, last) {
            continue;
        }
        let right = loop_ways(&ring[k..]);
        for a in loop_ways(&ring[..=k]) {
            for b in &right {
                let first = [ring[0], ring[k], ring[last]];
                ways.push([&[first], a.as_slice(), b].concat());
            }
        }
    }
    ways
}

/// Whether two triangles of a way go through each other or lie on each other
fn crosses_itself(way: &[EdgeTriangle], at: &[V3; 12]) -> bool {
    way.iter().enumerate().any(|(i, &s)| {
        way[..i]
            .iter()
            .any(|&t| triangles_cross(s, t, at) || triangles_fold(s, t, at))
    })
}

/// Which way `r` lies from the line through `o` and `e`, in a plane that faces `n`
fn turn_in_plane(o: V3, e: V3, r: V3, n: V3) -> f64 {
    (e - o).cross(r - o).dot(n)
}

/// Whether the line from `p` to `q` touches a triangle that lies in the same plane
fn meets_in_plane(p: V3, q: V3, [a, b, c]: [V3; 3], n: V3) -> bool {
    let lies_beyond = |(o, e)| turn_in_plane(o, e, p, n) < 0.0 && turn_in_plane(o, e, q, n) < 0.0;
    if [(a, b), (b, c), (c, a)].into_iter().any(lies_beyond) {
        return false;
    }
    let turns = [a, b, c].map(|r| turn_in_plane(p, q, r, n));
    !(turns.iter().all(|&t| t > 0.0) || turns.iter().all(|&t| t < 0.0))
}

/// Whether two triangles at one edge lie on each other
fn triangles_fold(s: EdgeTriangle, t: EdgeTriangle, at: &[V3; 12]) -> bool {
    let mut tip = t[0];
    let mut shared = 0;
    for e in t {
        if s.contains(&e) {
            shared += 1;
        } else {
            tip = e;
        }
    }
    if shared < 2 {
        return false;
    }
    let [a, b, c] = s.map(|e| at[usize::from(e)]);
    let [o, p, q] = t.map(|e| at[usize::from(e)]);
    let n = (b - a).cross(c - a);
    let m = (p - o).cross(q - o);
    n.dot(m) < 0.0 && (at[usize::from(tip)] - a).dot(n).abs() <= FOLD * n.len()
}

/// Whether an edge of one triangle goes through the other, apart from corners that they share
fn triangles_cross(s: EdgeTriangle, t: EdgeTriangle, at: &[V3; 12]) -> bool {
    edges_cross(s, t, at) || edges_cross(t, s, at)
}

/// Whether an edge of the first triangle goes through the second one
fn edges_cross(edges: EdgeTriangle, through: EdgeTriangle, at: &[V3; 12]) -> bool {
    let corners = through.map(|e| at[usize::from(e)]);
    let [o, b, c] = corners;
    let n = (b - o).cross(c - o);
    let level = LEVEL * n.len();
    (0..3).any(|k| {
        let (from, to) = (edges[k], edges[(k + 1) % 3]);
        if through.contains(&from) || through.contains(&to) {
            return false;
        }
        let (p, q) = (at[usize::from(from)], at[usize::from(to)]);
        let (h, g) = ((p - o).dot(n), (q - o).dot(n));
        // rounding decides the signs of an edge in the plane, so that one is judged there
        if h.abs() <= level && g.abs() <= level {
            return meets_in_plane(p, q, corners, n);
        }
        if h > 0.0 && g > 0.0 || h < 0.0 && g < 0.0 {
            return false;
        }
        // seen along the edge, the triangle lies around it if it turns the same way at every corner
        let d = q - p;
        let around: [f64; 3] =
            std::array::from_fn(|m| d.dot((corners[m] - p).cross(corners[(m + 1) % 3] - p)));
        around.iter().all(|&a| a >= 0.0) || around.iter().all(|&a| a <= 0.0)
    })
}

#[cfg(test)]
mod tests {
    use super::{CELL_EDGES, PATTERNS, cell_loops, edge_between, edge_faces};
    use crate::proven::{examples, whole};
    use crate::vector::{V3, v3};

    #[test]
    fn every_pattern_of_a_cell_has_a_way_to_split_it_that_stays_apart() {
        let corner = |k: usize| v3((k & 1) as f64, (k >> 1 & 1) as f64, (k >> 2) as f64);
        let middle: [V3; 12] = CELL_EDGES.map(|(from, to)| (corner(from) + corner(to)) * 0.5);
        for (e, (from, to)) in CELL_EDGES.into_iter().enumerate() {
            assert_eq!(edge_between(from, to), e);
            assert_eq!(edge_between(to, from), e);
        }
        for full in 0..256 {
            let is_cut = |(from, to): &&(usize, usize)| full >> from & 1 != full >> to & 1;
            let cut = CELL_EDGES.iter().filter(is_cut).count();
            let loops = cell_loops(full);
            assert!(loops.iter().all(|ring| ring.len() >= 3));
            // every crossed edge lies on exactly one loop
            assert_eq!(loops.iter().map(Vec::len).sum::<usize>(), cut);
            let best = PATTERNS[full].best(&middle).unwrap();
            assert_eq!(best.len(), cut - 2 * loops.len());
        }
    }

    #[test]
    fn edges_loops_and_ways_of_every_cell_are_those_of_the_proofs() {
        const CELLS: &str = include_str!("../../../../proofs/lean/examples/cells.txt");
        for (given, found) in examples(CELLS, "edge", 12) {
            let e = whole::<u8>(&given)[0];
            let (from, to) = CELL_EDGES[usize::from(e)];
            assert_eq!([from, to, edge_faces(e).into()], whole(&found)[..]);
        }
        // the numbers of each list, with a bar between two of them
        let lists = |found: &[&str]| -> Vec<Vec<u8>> {
            let filled = found.split(|&w| w == "|").filter(|l| !l.is_empty());
            filled.map(whole).collect()
        };
        for (given, found) in examples(CELLS, "loops", 256) {
            let full = whole(&given)[0];
            assert_eq!(cell_loops(full), lists(&found), "{full}");
        }
        for (given, found) in examples(CELLS, "ways", 256) {
            let full: usize = whole(&given)[0];
            let ways = PATTERNS[full].ways.iter().map(|w| w.concat());
            let some = |w: &Vec<u8>| !w.is_empty();
            assert_eq!(
                ways.filter(some).collect::<Vec<_>>(),
                lists(&found),
                "{full}"
            );
        }
    }
}
