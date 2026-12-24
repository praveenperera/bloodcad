//! The order of elimination, and the elimination itself, front after front

use crate::cubes::Cubes;
#[cfg(not(feature = "faer"))]
use crate::dense::{Bench, eliminate, less, product};
use crate::stiff::{AIR, Grip, MOVES, Resist, counts};

/// So few points are not divided any further
const FEW: usize = 24;

/// Points that are eliminated together, with those that hear of it, which come later
///
/// `points` starts with the `own` ones. `into` is the front that takes over what is left
#[derive(Debug)]
struct Front {
    own: usize,
    points: Vec<usize>,
    into: Option<usize>,
}

/// The order in which the points of a part are eliminated. Two waves have to do with each other when they are at
/// most two places apart, so two layers of points cut a part in halves that know nothing of each other
#[derive(Debug, Default)]
pub struct Plan {
    fronts: Vec<Front>,
    /// The bits that each front takes in
    bits: Vec<Vec<usize>>,
}

impl Plan {
    pub fn new(c: &Cubes) -> Plan {
        let mut p = Plan::default();
        p.divide(c, (0..c.places.len()).collect());
        let mut rank = vec![0; c.places.len()];
        let mut home = vec![0; c.places.len()];
        let mut next = 0;
        for (f, front) in p.fronts.iter().enumerate() {
            p.bits.push(Vec::new());
            for &q in &front.points {
                rank[q] = next;
                home[q] = f;
                next += 1;
            }
        }
        for (b, points) in c.points.as_chunks::<27>().0.iter().enumerate() {
            let first = points.iter().fold(usize::MAX, |a, &q| a.min(home[q]));
            p.bits[first].push(b);
        }
        let mut below = p.below();
        let mut seen = vec![usize::MAX; c.places.len()];
        for f in 0..p.fronts.len() {
            let mut later = Vec::new();
            for &q in &p.fronts[f].points {
                seen[q] = f;
            }
            for &b in &p.bits[f] {
                for &q in &c.points[27 * b..27 * b + 27] {
                    if seen[q] != f {
                        seen[q] = f;
                        later.push(q);
                    }
                }
            }
            for g in std::mem::take(&mut below[f]) {
                let low = &p.fronts[g];
                for &q in &low.points[low.own..] {
                    if seen[q] != f {
                        seen[q] = f;
                        later.push(q);
                    }
                }
            }
            later.sort_by_key(|&q| rank[q]);
            p.fronts[f].points.extend(later);
        }
        p
    }

    /// The fronts that each front takes over
    fn below(&self) -> Vec<Vec<usize>> {
        let mut out = vec![Vec::new(); self.fronts.len()];
        for (f, front) in self.fronts.iter().enumerate() {
            if let Some(up) = front.into {
                out[up].push(f);
            }
        }
        out
    }

    /// Divides some points, and adds the fronts of both halves before the one between them. Gives the last one
    fn divide(&mut self, c: &Cubes, all: Vec<usize>) -> usize {
        if all.len() > FEW
            && let Some((axis, x)) = thinnest(c, &all)
        {
            let (mut one, mut two, mut mid) = (Vec::new(), Vec::new(), Vec::new());
            for q in all {
                let y = c.places[q][axis];
                if y < x {
                    one.push(q);
                } else if y > x + 1 {
                    two.push(q);
                } else {
                    mid.push(q);
                }
            }
            let (a, b) = (self.divide(c, one), self.divide(c, two));
            let up = self.fronts.len();
            self.fronts[a].into = Some(up);
            self.fronts[b].into = Some(up);
            self.fronts.push(Front { own: mid.len(), points: mid, into: None });
            return up;
        }
        self.fronts.push(Front { own: all.len(), points: all, into: None });
        self.fronts.len() - 1
    }

    /// All points, those that are eliminated first in front
    #[cfg(feature = "faer")]
    pub fn order(&self) -> Vec<usize> {
        self.fronts.iter().flat_map(|f| &f.points[..f.own]).copied().collect()
    }

    /// About how many multiplications the elimination takes
    pub fn work(&self) -> f64 {
        let mut sum = 0.0;
        for f in &self.fronts {
            let n = 3.0 * f.points.len() as f64;
            let left = 3.0 * (f.points.len() - f.own) as f64;
            sum += (n * n * n - left * left * left) / 6.0;
        }
        sum
    }
    /// The numbers that the factor keeps
    pub fn room(&self) -> usize {
        self.fronts.iter().map(|f| 9 * f.points.len() * f.own).sum()
    }
}

/// The thinnest two layers that leave about as much on both sides: their axis and the first one
fn thinnest(c: &Cubes, all: &[usize]) -> Option<(usize, usize)> {
    let mut best = None;
    let mut least = f64::INFINITY;
    for axis in 0..3 {
        let (mut low, mut high) = (usize::MAX, 0);
        for &q in all {
            let x = c.places[q][axis];
            low = low.min(x);
            high = high.max(x);
        }
        if high < low + 3 {
            continue;
        }
        let mut layers = vec![0; high - low + 1];
        for &q in all {
            layers[c.places[q][axis] - low] += 1;
        }
        let mut before = layers[0];
        for x in 1..high - low - 1 {
            let between = layers[x] + layers[x + 1];
            let after = all.len() - before - between;
            let (a, b) = (before as f64, after as f64);
            if before > 0 && after > 0 {
                let lean = (a - b) / (a + b);
                let cost = (between as f64 + 1.0) * (1.0 + 6.0 * lean * lean);
                if cost < least {
                    least = cost;
                    best = Some((axis, low + x));
                }
            }
            before += layers[x];
        }
    }
    best
}

#[cfg(not(feature = "faer"))]
/// A part that is ready to answer how it moves under any load
#[derive(Debug)]
pub struct Factor {
    plan: Plan,
    columns: Vec<Vec<f64>>,
}

#[cfg(not(feature = "faer"))]
impl Factor {
    /// Eliminates all points. `None` if something in it can move freely
    pub fn new(c: &Cubes, plan: Plan, grips: &[Grip]) -> Option<Factor> {
        let mut r = Resist::default();
        let full = r.full();
        let grains = if c.solid.is_empty() { Vec::new() } else { r.grains() };
        let mut held: Vec<Vec<Grip>> = vec![Vec::new(); c.bits.len()];
        for &g in grips {
            held[g.bit].push(g);
        }
        let mut left: Vec<Vec<f64>> = vec![Vec::new(); plan.fronts.len()];
        let mut below = plan.below();
        let mut place = vec![0; c.places.len()];
        let mut columns = Vec::with_capacity(plan.fronts.len());
        let mut bench = Bench::default();
        for (f, front) in plan.fronts.iter().enumerate() {
            let n = 3 * front.points.len();
            let mut a = vec![0.0; n * n];
            for (i, &q) in front.points.iter().enumerate() {
                place[q] = i;
            }
            for &b in &plan.bits[f] {
                let own = cube(c, b, &held[b], &full, &grains, &mut r);
                let points: [usize; 27] = std::array::from_fn(|k| 3 * place[c.points[27 * b + k]]);
                for j in 0..27 {
                    let q = points[j];
                    for i in j..27 {
                        let p = points[i];
                        for y in 0..3 {
                            for x in 0..3 {
                                let v = own[(3 * j + y) * MOVES + 3 * i + x];
                                let to = if p >= q { (q + y) * n + p + x } else { (p + x) * n + q + y };
                                a[to] += v;
                            }
                        }
                    }
                }
            }
            for g in std::mem::take(&mut below[f]) {
                let low = &plan.fronts[g];
                let to: Vec<usize> = low.points[low.own..].iter().map(|&q| 3 * place[q]).collect();
                let m = to.len();
                let rest = std::mem::take(&mut left[g]);
                for j in 0..m {
                    for y in 0..3 {
                        let (from, column) = ((3 * j + y) * 3 * m, (to[j] + y) * n);
                        for i in j..m {
                            let (s, t) = (from + 3 * i, column + to[i]);
                            a[t] += rest[s];
                            a[t + 1] += rest[s + 1];
                            a[t + 2] += rest[s + 2];
                        }
                    }
                }
            }
            let gone = 3 * front.own;
            eliminate(&mut a, n, gone, &mut bench)?;
            if front.into.is_some() {
                let m = n - gone;
                let mut rest = vec![0.0; m * m];
                for j in 0..m {
                    for i in j..m {
                        rest[j * m + i] = a[(gone + j) * n + gone + i];
                    }
                }
                left[f] = rest;
            }
            // a copy, since a shorter list would keep all of its room
            columns.push(a[..gone * n].to_vec());
        }
        Some(Factor { plan, columns })
    }

    /// How far each point moves under some loads at once, three numbers for each
    pub fn solve(&self, loads: &[Vec<f64>]) -> Vec<Vec<f64>> {
        let mut out = loads.to_vec();
        let mut own: Vec<f64> = Vec::new();
        for (front, columns) in self.plan.fronts.iter().zip(&self.columns) {
            let (n, gone) = (3 * front.points.len(), 3 * front.own);
            for x in &mut out {
                gather(&mut own, x, &front.points);
                for j in 0..gone {
                    let v = own[j] / columns[j * n + j];
                    own[j] = v;
                    if v != 0.0 {
                        less(&mut own, columns, j * n, j + 1, n, v);
                    }
                }
                for (i, &p) in front.points.iter().enumerate() {
                    x[3 * p..3 * p + 3].copy_from_slice(&own[3 * i..3 * i + 3]);
                }
            }
        }
        for (front, columns) in self.plan.fronts.iter().zip(&self.columns).rev() {
            let (n, gone) = (3 * front.points.len(), 3 * front.own);
            for x in &mut out {
                gather(&mut own, x, &front.points);
                for j in (0..gone).rev() {
                    own[j] = (own[j] - product(&own, columns, j * n, j + 1, n)) / columns[j * n + j];
                }
                for (i, &p) in front.points[..front.own].iter().enumerate() {
                    x[3 * p..3 * p + 3].copy_from_slice(&own[3 * i..3 * i + 3]);
                }
            }
        }
        out
    }
}

#[cfg(not(feature = "faer"))]
fn gather(own: &mut Vec<f64>, x: &[f64], points: &[usize]) {
    own.clear();
    for &p in points {
        own.extend_from_slice(&x[3 * p..3 * p + 3]);
    }
}

/// How one bit resists, with what holds it. The lower half counts
pub fn cube(c: &Cubes, b: usize, held: &[Grip], full: &[f64], grains: &[Vec<f64>], r: &mut Resist) -> Vec<f64> {
    let bit = c.bits[b];
    // how solid each grain of it is, if not all of them are
    let solid = c.solid_of(b);
    let mut own = if bit.full && solid.is_empty() {
        full.to_vec()
    } else if bit.full {
        let mut k = vec![0.0; full.len()];
        for (x, grain) in solid.iter().zip(grains) {
            for (k, g) in k.iter_mut().zip(grain) {
                *k += x * g;
            }
        }
        k
    } else {
        for (q, g) in c.grains(bit).iter().enumerate() {
            r.add(g.at, if solid.is_empty() { g.share } else { g.share * solid[q] });
        }
        let mut k = r.total();
        for (k, f) in k.iter_mut().zip(full) {
            *k += AIR * f;
        }
        k
    };
    for x in &mut own {
        *x *= c.grid.size;
    }
    for g in held {
        let w = counts(g.at);
        for j in 0..27 {
            for i in j..27 {
                for x in 0..3 {
                    for y in 0..3 {
                        let much = (g.stiff - g.side) * g.way[x] * g.way[y] + if x == y { g.side } else { 0.0 };
                        own[(3 * j + y) * MOVES + 3 * i + x] += much * w[i] * w[j];
                    }
                }
            }
        }
    }
    own
}
