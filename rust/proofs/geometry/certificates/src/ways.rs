//! Finds ways out: from a surface that lies lower than the other part, up above it

use std::collections::VecDeque;

use bloodcad_kernel::{V3, v3};

use crate::hull::{Hulls, parted};
use crate::space::{Around, STEPS, Space};

/// So many corners of a surface are tried as the start of a way
const STARTS: usize = 96;

/// So many cells of a grid lie along the longest side
const CELLS: i32 = 40;

/// Which triangles hang together by their corners. Each surface is a list of its corners
pub fn surfaces(corners: usize, facets: &[[u32; 3]]) -> Vec<Vec<u32>> {
    let mut of: Vec<u32> = (0..corners as u32).collect();
    fn root(of: &mut [u32], mut k: u32) -> u32 {
        while of[k as usize] != k {
            of[k as usize] = of[of[k as usize] as usize];
            k = of[k as usize];
        }
        k
    }
    for &[a, b, c] in facets {
        let to = root(&mut of, a);
        for k in [b, c] {
            let from = root(&mut of, k);
            of[from as usize] = to;
        }
    }
    let mut is_used = vec![false; corners];
    for &k in facets.iter().flatten() {
        is_used[k as usize] = true;
    }
    let mut found: Vec<Vec<u32>> = vec![Vec::new(); corners];
    for k in 0..corners as u32 {
        if is_used[k as usize] {
            let to = root(&mut of, k);
            found[to as usize].push(k);
        }
    }
    found.retain(|s| !s.is_empty());
    found
}

/// Whether the straight way keeps `need` from all triangles
fn is_clear(space: &Space, from: V3, to: V3, need: f64) -> bool {
    let around = Around::all([from, to]);
    let mut open = vec![space.whole()];
    while let Some(piece) = open.pop() {
        if space.boxes[piece.number].way_to(around).len() >= need {
            continue;
        }
        if piece.count() == 1 {
            let corners: Vec<V3> = space.corners(piece).collect();
            if matches!(parted(&corners, &[from, to], need), Hulls::TooClose(_)) {
                return false;
            }
            continue;
        }
        open.extend(piece.halves());
    }
    true
}

/// The corners of a way from some corner of a surface to above `other`, which keeps `need` from it everywhere
///
/// `corners` are numbers of `places`. Returns the number of the first corner, and the places after that
/// Only `in_cages` looks for ways with many turns, which takes long
pub fn way_out(
    places: &[V3],
    corners: &[u32],
    other: &Space,
    top: f64,
    need: f64,
    in_cages: bool,
) -> Option<(u32, Vec<V3>)> {
    let up = |p: V3| v3(p.x, p.y, top + 1.0);
    let mut starts = corners.to_vec();
    starts.sort_by(|&a, &b| places[b as usize].z.total_cmp(&places[a as usize].z));
    // the highest ones, and some from everywhere
    let apart = (starts.len() / (STARTS / 2)).max(1);
    let spread: Vec<u32> = starts.iter().copied().step_by(apart).collect();
    starts.truncate(STARTS / 2);
    starts.extend(spread);
    for &k in &starts {
        let p = places[k as usize];
        if is_clear(other, p, up(p), need) {
            return Some((k, vec![up(p)]));
        }
    }
    let around = other.boxes[1];
    let aside = around.size() + 2.0 * need + 1.0;
    for &k in &starts {
        let p = places[k as usize];
        for i in 0..16 {
            let (sin, cos) = bloodcad_trig::sin_cos(f64::from(i) * std::f64::consts::TAU / 16.0);
            let q = p + v3(cos, sin, 0.0) * aside;
            if is_clear(other, p, q, need) && is_clear(other, q, up(q), need) {
                return Some((k, vec![q, up(q)]));
            }
        }
    }
    if in_cages {
        through_grid(places, &starts, other, need, up)
    } else {
        None
    }
}

/// Goes from cell to cell, for a part in a cage
fn through_grid(
    places: &[V3],
    starts: &[u32],
    other: &Space,
    need: f64,
    up: impl Fn(V3) -> V3,
) -> Option<(u32, Vec<V3>)> {
    let around = other.boxes[1];
    let size = around.high - around.low;
    let cell = size.x.max(size.y).max(size.z) / f64::from(CELLS);
    let at =
        |c: [i32; 3]| around.low + v3(f64::from(c[0]), f64::from(c[1]), f64::from(c[2])) * cell;
    let row = CELLS + 5;
    let index = |c: [i32; 3]| c.iter().fold(0, |n, &x| n * row + x + 2) as usize;
    let is_in = |c: [i32; 3]| c.iter().all(|&x| (-2..CELLS + 3).contains(&x));
    // which cell a way comes from, and for the first one which corner
    let mut before: Vec<Option<Result<[i32; 3], u32>>> = vec![None; (row * row * row) as usize];
    let mut next = VecDeque::new();
    for &k in starts {
        let p = places[k as usize];
        let c = (p - around.low) * (1.0 / cell);
        let c = [c.x, c.y, c.z].map(|x| x.floor() as i32);
        for i in 0..8 {
            let c = [c[0] + (i & 1), c[1] + (i >> 1 & 1), c[2] + (i >> 2)];
            if is_in(c) && before[index(c)].is_none() && is_clear(other, p, at(c), need) {
                before[index(c)] = Some(Err(k));
                next.push_back(c);
            }
        }
    }
    while let Some(c) = next.pop_front() {
        if is_clear(other, at(c), up(at(c)), need) {
            let mut way = vec![up(at(c)), at(c)];
            let mut c = c;
            loop {
                match before[index(c)] {
                    Some(Ok(from)) => {
                        way.push(at(from));
                        c = from;
                    }
                    Some(Err(k)) => {
                        way.reverse();
                        return Some((k, way));
                    }
                    None => return None,
                }
            }
        }
        for i in 0..6 {
            let mut d = c;
            d[i / 2] += if i % 2 == 0 { 1 } else { -1 };
            if is_in(d) && before[index(d)].is_none() && is_clear(other, at(c), at(d), need) {
                before[index(d)] = Some(Ok(c));
                next.push_back(d);
            }
        }
    }
    None
}

/// The nearest steps of a place
pub fn steps_near(p: V3) -> [i64; 3] {
    [p.x, p.y, p.z].map(|x| (x * STEPS).round() as i64)
}
