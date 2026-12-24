//! How bits of a part may move
//!
//! Each bit moves by a polynomial of degree 2 in its cell (Lagrange, ten nodes). Bits that go on
//! into each other share the nodes of the face between them, and others do not. So a movement here
//! is one that the part itself could make, and a part never comes out softer under a load than it
//! is

use bloodcad_kernel::V3;

use crate::bend::cut::{Bits, Groups};
use crate::bend::lattice::{EDGES, Frame, Lattice};

/// A sliver this much smaller than the bits beside it has no say of its own
const SLIVER: f64 = 0.05;

/// The nodes that move a part, and how much each counts for the ten nodes of each bit
#[derive(Clone, Debug)]
pub(crate) struct Space {
    /// Where each node lies
    pub(crate) places: Vec<V3>,
    /// The terms of node `n` of bit `b` go from `from[10 * b + n]` up to the next one
    from: Vec<u32>,
    terms: Vec<(u32, f64)>,
    /// Which corners of bits are the same corner of the part, by the first one of them
    pub(crate) same_corner: Vec<[u32; 4]>,
}

/// How much each of the ten nodes counts at a place, given as shares of the corners
pub(crate) fn counts(s: [f64; 4]) -> [f64; 10] {
    std::array::from_fn(|n| match n.checked_sub(4) {
        None => s[n] * (2.0 * s[n] - 1.0),
        Some(e) => {
            let [i, j] = EDGES[e];
            4.0 * s[i] * s[j]
        }
    })
}

/// The shares of the corners at each node
fn node_shares(n: usize) -> [f64; 4] {
    let mut s = [0.0; 4];
    match n.checked_sub(4) {
        None => s[n] = 1.0,
        Some(e) => EDGES[e].into_iter().for_each(|k| s[k] = 0.5),
    }
    s
}

impl Space {
    pub(crate) fn new(l: &Lattice, bits: &Bits) -> Self {
        let count = bits.all.len();
        let cell_of = |b: usize| &l.cells[bits.all[b].cell as usize];
        let mut groups = Groups::new(10 * count);
        for [(a, lacks), (b, _)] in &bits.links {
            let (a, b) = (*a as usize, *b as usize);
            let (first, second) = (cell_of(a).corners, cell_of(b).corners);
            let there = |k: usize| second.iter().position(|&c| c == first[k]);
            for n in 0..10usize {
                let same = match n.checked_sub(4) {
                    None if n == usize::from(*lacks) => None,
                    None => there(n),
                    Some(e) if EDGES[e].contains(&usize::from(*lacks)) => None,
                    Some(e) => {
                        let [i, j] = EDGES[e].map(there);
                        EDGES
                            .iter()
                            .position(|&[p, q]| {
                                [Some(p), Some(q)] == [i, j] || [Some(q), Some(p)] == [i, j]
                            })
                            .map(|e| 4 + e)
                    }
                };
                if let Some(m) = same {
                    groups.join(10 * a + n, 10 * b + m);
                }
            }
        }
        let hosts = hosts(l, bits);
        // a node is free when a bit that is no sliver has it. Others follow the bit that carries
        // their sliver
        let mut numbers: Vec<Option<u32>> = vec![None; 10 * count];
        let mut places = Vec::new();
        for b in (0..count).filter(|&b| hosts[b] == b) {
            let corners = l.places(cell_of(b));
            for n in 0..10 {
                let own = groups.first_of(10 * b + n);
                if numbers[own].is_none() {
                    numbers[own] = Some(places.len() as u32);
                    places.push(place(&corners, node_shares(n)));
                }
            }
        }
        let mut carried: Vec<Option<u32>> = vec![None; 10 * count];
        for b in (0..count).filter(|&b| hosts[b] != b) {
            for n in 0..10 {
                let own = groups.first_of(10 * b + n);
                if numbers[own].is_none() && carried[own].is_none() {
                    carried[own] = Some(hosts[b] as u32);
                }
            }
        }
        let (mut from, mut terms) = (vec![0], Vec::new());
        for b in 0..count {
            let corners = l.places(cell_of(b));
            for n in 0..10 {
                let own = groups.first_of(10 * b + n);
                if let Some(number) = numbers[own] {
                    terms.push((number, 1.0));
                } else if let Some(host) = carried[own] {
                    let host = host as usize;
                    let frame = Frame::new(l.places(cell_of(host)));
                    let much = counts(frame.shares(place(&corners, node_shares(n))));
                    for (m, much) in much.into_iter().enumerate() {
                        let node = numbers[groups.first_of(10 * host + m)];
                        let node = node.expect("a bit that carries others has free nodes");
                        terms.push((node, much));
                    }
                }
                from.push(terms.len() as u32);
            }
        }
        let mut same = |b: usize| std::array::from_fn(|k| groups.first_of(10 * b + k) as u32);
        let same_corner = (0..count).map(&mut same).collect();
        Self {
            places,
            from,
            terms,
            same_corner,
        }
    }

    /// The free nodes behind a node of a bit, and how much each counts
    pub(crate) fn terms(&self, bit: usize, node: usize) -> &[(u32, f64)] {
        let n = 10 * bit + node;
        &self.terms[self.from[n] as usize..self.from[n + 1] as usize]
    }

    /// How far the ten nodes of a bit move
    pub(crate) fn moves_of(&self, bit: usize, moves: &[f64]) -> [V3; 10] {
        std::array::from_fn(|n| {
            let mut sum = V3::default();
            for &(node, much) in self.terms(bit, n) {
                let k = 3 * node as usize;
                sum = sum
                    + V3 {
                        x: moves[k],
                        y: moves[k + 1],
                        z: moves[k + 2],
                    } * much;
            }
            sum
        })
    }
}

/// A place in a cell from its shares of the corners
pub(crate) fn place(corners: &[V3; 4], s: [f64; 4]) -> V3 {
    corners[0] * s[0] + corners[1] * s[1] + corners[2] * s[2] + corners[3] * s[3]
}

/// For each bit the one that carries it, which is itself unless it is a sliver
fn hosts(l: &Lattice, bits: &Bits) -> Vec<usize> {
    let shares: Vec<f64> = (0..bits.all.len()).map(|b| bits.share(l, b)).collect();
    let mut best: Vec<usize> = (0..shares.len()).collect();
    for [(a, _), (b, _)] in &bits.links {
        for (a, b) in [(*a as usize, *b as usize), (*b as usize, *a as usize)] {
            if shares[b] > shares[best[a]] {
                best[a] = b;
            }
        }
    }
    // every step goes to a larger share, so this ends. The first bit on the way that is no sliver
    // beside the largest one carries it
    let host = |b: usize| {
        let mut largest = b;
        while best[largest] != largest {
            largest = best[largest];
        }
        let mut host = b;
        while shares[host] < SLIVER * shares[largest] {
            host = best[host];
        }
        host
    };
    (0..shares.len()).map(host).collect()
}
