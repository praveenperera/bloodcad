//! Bends a part under its pushes, and finds the place with the most stress

use crate::cubes::Cubes;
use crate::dense::{less, product};
#[cfg(not(feature = "faer"))]
use crate::fronts::Factor;
use crate::fronts::Plan;
use crate::lean::{LEANS, LEAST_LEANS, Lean, pressing};
#[cfg(feature = "faer")]
use crate::library::Factor;
use crate::lines::{Skin, V3, beside, cross, dot, length, minus, plus, unit};
use crate::printed::Print;
use crate::stiff::{Grip, SHEAR, SWELL, counts, slopes};
use crate::touch::{Patch, Spot};
use std::collections::HashSet;
use std::time::Instant;

/// How hard a held place is held, as if so many cubes of the plastic itself lay between it and something that never moves
const HOLD: f64 = 200.0;
/// The same for a held place that slides or gets thinner while it stays there as a whole. Just enough to be sure of an answer
const SLIDE: f64 = 1e-4;
/// Strain is evened out over this distance, in mm. In notched bars of printed PLA and ABS, the elastic stress 2.3 and 2.05 mm
/// away from the tip of the notch decides when they break (Ahmed and Susmel 2018, Ng and Susmel 2022)
pub const EVEN: f64 = 2.0;

/// Something that pushes on a place, all over it alike, with 1 N together
#[derive(Debug, Clone, Copy)]
pub struct Push {
    pub spot: Spot,
    pub way: V3,
}

/// Why there is no answer
#[derive(Debug, Clone, Copy)]
pub enum Trouble {
    /// No surface lies at this place
    NothingThere(V3),
    /// A load lies on a place that is held, where it would do nothing
    Both(V3),
    /// What is pushed does not hang together with what is held
    Loose,
    /// The part is so large that its cubes are larger than the wall that matters is thick
    TooThin { wall: f64, size: f64 },
    /// A slot that is so much narrower than the cubes of a part this large that they may close it
    Slot { wide: f64, size: f64 },
    /// The surface does not close, so what is inside is not clear
    Open,
    /// What the part leans on never came to rest
    Restless,
}

/// How stressed a place is, for a push of 1 N and plastic of stiffness 1
#[derive(Debug, Clone, Copy)]
pub struct Peak {
    pub much: f64,
    pub at: V3,
    /// About how thick the material is there, up to a few mm
    pub wall: f64,
}

/// One answer at one size of cubes, for 1 N and plastic of stiffness 1
#[derive(Debug, Clone)]
pub struct Bent {
    /// All stress at a place together (von Mises)
    pub along: Peak,
    /// What pulls layers apart or shears them, for the way of stacking them that is worst
    pub across: Peak,
    pub up: V3,
    /// The same without evening out
    pub raw: f64,
    /// How far each push moves its place along its own way, all together
    pub gives: f64,
    /// The farthest that any place moves
    pub far: f64,
    pub size: f64,
    /// How much of the part lies behind its solid skin, as a share
    pub inside: f64,
    /// The narrowest slot, if it is narrower than a cube, counted in cubes
    pub slot: Option<f64>,
    pub bits: usize,
    pub work: f64,
    /// Nanoseconds for the loads, the elimination, the answers and the peaks
    pub nanos: [u64; 4],
}

/// Stress at a place in the material: xx, yy, zz, xy, yz, zx
type Stress = [f64; 6];

#[derive(Debug, Clone, Copy)]
struct Sample {
    at: V3,
    share: f64,
    stress: Stress,
}

fn stress_of(e: Stress) -> Stress {
    let swell = SWELL * (e[0] + e[1] + e[2]);
    [
        swell + 2.0 * SHEAR * e[0],
        swell + 2.0 * SHEAR * e[1],
        swell + 2.0 * SHEAR * e[2],
        SHEAR * e[3],
        SHEAR * e[4],
        SHEAR * e[5],
    ]
}

/// How much a stress asks of the material in any direction: the plain pull that is as hard on it
///
/// That is the one of von Mises, or the largest pull or push if that is more, as beside a place that is held
fn together(s: Stress) -> f64 {
    let (a, b, c) = (s[0] - s[1], s[1] - s[2], s[2] - s[0]);
    let twice = (a * a + b * b + c * c) / 2.0 + 3.0 * (s[3] * s[3] + s[4] * s[4] + s[5] * s[5]);
    let p = main_values(s);
    twice.sqrt().max(p[0].abs()).max(p[2].abs())
}

/// The three main values of a symmetric table (xx, yy, zz, xy, yz, zx), the largest first
fn main_values(s: Stress) -> V3 {
    let mean = (s[0] + s[1] + s[2]) / 3.0;
    let (a, b, c) = (s[0] - mean, s[1] - mean, s[2] - mean);
    let p = ((a * a + b * b + c * c + 2.0 * (s[3] * s[3] + s[4] * s[4] + s[5] * s[5])) / 6.0).sqrt();
    if !(p > 0.0) {
        return [mean; 3];
    }
    let (x, y, z, d, e, f) = (a / p, b / p, c / p, s[3] / p, s[4] / p, s[5] / p);
    let half = (x * (y * z - e * e) - d * (d * z - e * f) + f * (d * e - y * f)) / 2.0;
    let turn = half.max(-1.0).min(1.0).acos() / 3.0;
    let most = mean + 2.0 * p * turn.cos();
    let least = mean + 2.0 * p * (turn + 2.0 * std::f64::consts::PI / 3.0).cos();
    [most, 3.0 * mean - most - least, least]
}

/// The largest pull between two layers, from the stress square to them and along them
fn between(s: Stress, up: V3) -> f64 {
    let t = [
        s[0] * up[0] + s[3] * up[1] + s[5] * up[2],
        s[3] * up[0] + s[1] * up[1] + s[4] * up[2],
        s[5] * up[0] + s[4] * up[1] + s[2] * up[2],
    ];
    let pull = dot(t, up);
    let shear = (dot(t, t) - pull * pull).max(0.0);
    pull / 2.0 + (pull * pull / 4.0 + shear).sqrt()
}

/// What is asked about a part: how it bends under 1 N
#[derive(Debug)]
pub struct Case {
    /// Places that stay where they are. Without any, the pushes have to be in balance, as for the two arms of a clip
    pub holds: Vec<Spot>,
    /// Surfaces that lie against something: it stops them, and does not pull them back
    pub against: Vec<Spot>,
    /// Their ways have to add up to 1 N each
    pub pushes: Vec<Push>,
    pub print: Print,
}

impl Case {
    /// How stiff the inside is under a force, as a share of solid plastic, at the careful end
    fn soft(&self) -> f64 {
        self.print.share() * self.print.share()
    }
}

/// A small piece of a touched surface with its bit and its place in that
#[derive(Debug)]
pub struct Part {
    pub bit: usize,
    pub at: V3,
    pub patch: Patch,
}

/// Small pieces of a touched surface, and all of their area together
#[derive(Debug)]
pub struct Contact {
    pub parts: Vec<Part>,
    pub area: f64,
}

/// A place in the material where stress may be highest
#[derive(Debug, Clone, Copy)]
struct Look {
    bit: usize,
    at: V3,
    stress: Stress,
}

/// All stress together, or what pulls at layers that are stacked this way
fn asks(s: Stress, up: Option<V3>) -> f64 {
    up.map_or_else(|| together(s), |u| between(s, u))
}

/// The stress all over the material. Those of a bit go from `from[b]` up to `from[b + 1]`
struct Samples {
    all: Vec<Sample>,
    from: Vec<usize>,
}

impl Cubes {
    fn stress_at(&self, moves: &[f64], b: usize, t: V3) -> Stress {
        let s = slopes(t);
        let mut g = [[0.0; 3]; 3];
        for k in 0..27 {
            let p = 3 * self.points[27 * b + k];
            for a in 0..3 {
                for d in 0..3 {
                    g[a][d] += moves[p + a] * s[k][d];
                }
            }
        }
        let h = self.grid.size;
        stress_of([
            g[0][0] / h,
            g[1][1] / h,
            g[2][2] / h,
            (g[0][1] + g[1][0]) / h,
            (g[1][2] + g[2][1]) / h,
            (g[2][0] + g[0][2]) / h,
        ])
    }

    fn move_at(&self, moves: &[f64], b: usize, t: V3) -> V3 {
        let w = counts(t);
        let mut out = [0.0; 3];
        for k in 0..27 {
            let p = 3 * self.points[27 * b + k];
            for a in 0..3 {
                out[a] += w[k] * moves[p + a];
            }
        }
        out
    }

    /// Where a place in the cube of a bit lies in the part
    pub fn place(&self, b: usize, t: V3) -> V3 {
        let g = &self.grid;
        let at = self.bits[b].cell;
        std::array::from_fn(|k| g.low[k] + g.size * (at[k] as f64 + t[k]))
    }

    fn contact(&self, s: &Skin, spot: Spot) -> Result<Contact, Trouble> {
        let mut out = Contact { parts: Vec::new(), area: 0.0 };
        for patch in s.patches(spot, self.grid.size / 2.0) {
            if let Some((bit, at)) = self.under(&patch) {
                out.area += patch.area;
                out.parts.push(Part { bit, at, patch });
            }
        }
        if out.parts.is_empty() { Err(Trouble::NothingThere(spot.place())) } else { Ok(out) }
    }

    /// How a contact moves as a whole: along x, y and z on average, and around the three axes through its middle, the
    /// turns counted in mm at its size. Each row says how much every number of `moves` adds to that
    fn as_whole(&self, t: &Contact) -> Vec<Vec<f64>> {
        let mid = t.middle();
        let size = t.area.sqrt();
        let mut rows = vec![vec![0.0; 3 * self.places.len()]; 6];
        for part in &t.parts {
            let p = &part.patch;
            let (w, arm, much) = (counts(part.at), minus(p.at, mid), p.area / t.area);
            for k in 0..27 {
                let q = 3 * self.points[27 * part.bit + k];
                for a in 0..3 {
                    let (b, d) = beside(a);
                    rows[a][q + a] += w[k] * much;
                    rows[3 + a][q + d] += w[k] * much * arm[b] / size;
                    rows[3 + a][q + b] -= w[k] * much * arm[d] / size;
                }
            }
        }
        rows
    }

    /// Holds a body that nothing else holds, just enough to stop it from drifting: one place in all directions, a second one
    /// only square to the way between them, and a third one square to all three. So the body can still stretch, and as forces
    /// in balance need no hold, these feel none
    fn steady(&self, grips: &mut Vec<Grip>, body: &[usize], own: usize) {
        let of = |b: &usize| body[*b] == own;
        let mut all: Vec<usize> = (0..self.bits.len()).filter(of).filter(|&b| self.bits[b].share > 0.3).collect();
        if all.is_empty() {
            all = (0..self.bits.len()).filter(of).collect();
        }
        let mid = [0.5; 3];
        let first = all[0];
        let start = self.place(first, mid);
        let (mut second, mut far) = (first, -1.0);
        for &b in &all {
            let d = length(minus(self.place(b, mid), start));
            if d > far {
                second = b;
                far = d;
            }
        }
        let line = unit(minus(self.place(second, mid), start));
        let (mut third, mut away) = (first, -1.0);
        for &b in &all {
            let d = length(cross(minus(self.place(b, mid), start), line));
            if d > away {
                third = b;
                away = d;
            }
        }
        let size = self.grid.size;
        let stiff = 0.01 * size;
        let normal = unit(cross(line, minus(self.place(third, mid), start)));
        const Z: V3 = [0.0, 0.0, 1.0];
        // a body of a single row of cubes may turn around that row, so it is held a little everywhere
        if !(away > 0.1 * size) {
            let soft = 1e-6 * stiff;
            grips.extend(all.iter().map(|&bit| Grip { bit, at: mid, way: Z, stiff: soft, side: soft }));
            return;
        }
        grips.push(Grip { bit: first, at: mid, way: Z, stiff, side: stiff });
        grips.push(Grip { bit: second, at: mid, way: line, stiff: 0.0, side: stiff });
        grips.push(Grip { bit: third, at: mid, way: normal, stiff, side: 0.0 });
    }

    /// The places with the most stress along the layers and between them, for the worst of some ways of stacking them
    fn peaks(&self, moves: &[f64], ups: &[V3]) -> (Peak, Peak, V3, f64) {
        let mut samples = Samples { all: Vec::new(), from: vec![0] };
        // where to look: each end of each line, and the corners of full cubes
        let mut look: Vec<Look> = Vec::new();
        let mut raw = 0.0f64;
        for b in 0..self.bits.len() {
            let bit = self.bits[b];
            // each with the grain that it belongs to
            let mut ends: Vec<(V3, usize)> = Vec::new();
            let stress = |at: V3, grain| self.stress_at(moves, b, at).map(|x| x * self.feels(b, grain));
            for (grain, g) in self.grains(bit).iter().enumerate() {
                samples.all.push(Sample { at: self.place(b, g.at), share: g.share, stress: stress(g.at, grain) });
            }
            if bit.full {
                for q in 0..8 {
                    let (x, y, z) = (q % 2, q / 2 % 2, q / 4);
                    ends.push(([x as f64, y as f64, z as f64], 18 * x + 6 * y + 2 * z));
                }
            } else {
                let (u, v) = beside(bit.axis);
                for i in bit.first..bit.last {
                    let p = self.pieces[i];
                    for (x, k) in [(p.from, 0), (p.to, 2)] {
                        let mut t = [0.0; 3];
                        t[u] = self.lies(bit, p, u);
                        t[v] = self.lies(bit, p, v);
                        t[bit.axis] = x;
                        ends.push((t, 3 * (i - bit.first) + k));
                    }
                }
            }
            samples.from.push(samples.all.len());
            for (t, grain) in ends {
                let s = stress(t, grain);
                look.push(Look { bit: b, at: self.place(b, t), stress: s });
                raw = raw.max(together(s));
            }
        }
        let along = self.highest(&samples, &look, None);
        let (mut across, mut worst) = (self.highest(&samples, &look, Some(ups[0])), ups[0]);
        for &up in &ups[1..] {
            let p = self.highest(&samples, &look, Some(up));
            if p.much > across.much {
                across = p;
                worst = up;
            }
        }
        (along, across, worst, raw)
    }

    /// Looks at the most stressed places first, evens them out, and stops when the others cannot be higher any more
    fn highest(&self, samples: &Samples, look: &[Look], up: Option<V3>) -> Peak {
        let mut order: Vec<(f64, usize)> = look.iter().enumerate().map(|(i, l)| (asks(l.stress, up), i)).collect();
        order.sort_by(|a, b| b.0.total_cmp(&a.0));
        let mut best = Peak { much: 0.0, at: self.place(0, [0.5; 3]), wall: f64::INFINITY };
        let mut seen = vec![usize::MAX; self.bits.len()];
        for (tries, (much, i)) in order.into_iter().enumerate() {
            // evening out can only add a little where the stress is even already
            if much < best.much * 0.97 || tries > 4000 {
                break;
            }
            let at = look[i].at;
            let (s, wall) = self.evened(samples, look[i].bit, at, &mut seen, i);
            let own = asks(s, up);
            if own > best.much {
                best = Peak { much: own, at, wall };
            }
        }
        best
    }

    /// The stress at a place, from a plane through all samples nearby. Bending and what changes evenly stay as they are, and
    /// the tip of a sharp corner, where more cubes would give ever more stress, gets the value of its neighborhood
    fn evened(&self, samples: &Samples, first: usize, at: V3, seen: &mut [usize], mark: usize) -> (Stress, f64) {
        let size = self.grid.size;
        let wide = EVEN.max(2.0 * size);
        let mut near: Vec<usize> = Vec::new();
        let mut next = vec![first];
        seen[first] = mark;
        let mut k = 0;
        while k < next.len() {
            let b = next[k];
            k += 1;
            for i in samples.from[b]..samples.from[b + 1] {
                let d = minus(samples.all[i].at, at);
                if dot(d, d) < wide * wide {
                    near.push(i);
                }
            }
            for &o in self.linked(b) {
                if seen[o] == mark {
                    continue;
                }
                seen[o] = mark;
                let mut d = 0.0;
                for a in 0..3 {
                    let low = self.grid.low[a] + size * self.bits[o].cell[a] as f64;
                    let off = (low - at[a]).max(at[a] - low - size).max(0.0);
                    d += off * off;
                }
                if d < wide * wide {
                    next.push(o);
                }
            }
        }
        // in a thin wall, stress changes over shorter ways than the material could even out
        let wall = thickness(&samples.all, &near, at);
        let reach = EVEN.min(1.15 * wall).max(0.5 * size);
        let mut sums = [[0.0; 10]; 4];
        for i in near {
            let q = &samples.all[i];
            let d = minus(q.at, at);
            let r = dot(d, d) / (reach * reach);
            if r >= 1.0 {
                continue;
            }
            let w = q.share * (1.0 - r);
            let x = [1.0, d[0] / reach, d[1] / reach, d[2] / reach];
            for m in 0..4 {
                for n in 0..4 {
                    sums[m][n] += w * x[m] * x[n];
                }
                for n in 0..6 {
                    sums[m][4 + n] += w * x[m] * q.stress[n];
                }
            }
        }
        // a hint of a preference for no slope, where all samples lie in one plane
        for m in 1..4 {
            sums[m][m] += 1e-3 * sums[0][0];
        }
        for m in 0..4 {
            let own = sums[m][m];
            if !(own > 0.0) {
                return ([0.0; 6], wall);
            }
            for n in m..10 {
                sums[m][n] /= own;
            }
            for o in 0..4 {
                if o != m {
                    let x = sums[o][m];
                    for n in m..10 {
                        sums[o][n] -= x * sums[m][n];
                    }
                }
            }
        }
        (std::array::from_fn(|k| sums[0][4 + k]), wall)
    }
}

/// About how thick the material around a place is, from how far its samples spread in the direction where they spread the
/// least. Even samples in a flat wall spread by its thickness over the root of 12
fn thickness(samples: &[Sample], near: &[usize], at: V3) -> f64 {
    let (mut sum, mut mid) = (0.0, [0.0; 3]);
    let mut s = [0.0; 6];
    for &i in near {
        let (d, w) = (minus(samples[i].at, at), samples[i].share);
        sum += w;
        mid = plus(mid, d, w);
        for a in 0..3 {
            s[a] += w * d[a] * d[a];
            s[3 + a] += w * d[a] * d[(a + 1) % 3];
        }
    }
    if !(sum > 0.0) {
        return 0.0;
    }
    for a in 0..3 {
        s[a] = s[a] / sum - mid[a] * mid[a] / (sum * sum);
        s[3 + a] = s[3 + a] / sum - mid[a] * mid[(a + 1) % 3] / (sum * sum);
    }
    (12.0 * main_values(s)[2].max(0.0)).sqrt()
}

/// Bends a part under all pushes of a case, 1 N each
///
/// A held place does not move in or out anywhere, and does not move sideways or turn as a whole. It may still get a
/// little thinner where the part is pulled, as under a screw or in a clamp
pub fn bend(s: &Skin, mut c: Cubes, plan: Plan, asked: &Case) -> Result<Bent, Trouble> {
    let begun = Instant::now();
    let size = c.grid.size;
    c.lay_walls(s, &asked.print, asked.soft());
    let c = c;
    let body = c.bodies();
    let mut grips = Vec::new();
    let mut held: HashSet<usize> = HashSet::new();
    let mut firm: Vec<(Vec<f64>, f64)> = Vec::new();
    for &h in &asked.holds {
        let t = c.contact(s, h)?;
        for part in &t.parts {
            let area = part.patch.area;
            grips.push(Grip {
                bit: part.bit,
                at: part.at,
                way: part.patch.out,
                stiff: HOLD * area / size,
                side: SLIDE * area / size,
            });
            held.insert(body[part.bit]);
        }
        firm.extend(c.as_whole(&t).into_iter().map(|row| (row, HOLD * t.area / size)));
    }
    let mut load = vec![0.0; 3 * c.places.len()];
    let mut touched = Vec::new();
    let mut pushed: HashSet<usize> = HashSet::new();
    for q in &asked.pushes {
        let t = c.contact(s, q.spot)?;
        for part in &t.parts {
            pushed.insert(body[part.bit]);
            let w = counts(part.at);
            for k in 0..27 {
                for a in 0..3 {
                    load[3 * c.points[27 * part.bit + k] + a] += w[k] * q.way[a] * part.patch.area / t.area;
                }
            }
        }
        let own: Vec<Patch> = t.parts.iter().map(|p| p.patch).collect();
        if asked.holds.iter().any(|&h| h.shares(&s.patches(h, size / 2.0), &own)) {
            return Err(Trouble::Both(q.spot.place()));
        }
        touched.push(t);
    }
    if asked.holds.is_empty() {
        // a part that only leans on something slides off it
        if pushed.len() > 1 || !asked.against.is_empty() {
            return Err(Trouble::Loose);
        }
    } else if !pushed.is_subset(&held) {
        return Err(Trouble::Loose);
    }
    let mut seen: HashSet<usize> = HashSet::new();
    for &own in &body {
        if !held.contains(&own) && seen.insert(own) {
            c.steady(&mut grips, &body, own);
        }
    }
    let work = plan.work();
    let loaded = Instant::now();
    let f = Factor::new(&c, plan, &grips).ok_or(Trouble::Loose)?;
    let ready = Instant::now();
    let mut loads = vec![load];
    loads.extend(firm.iter().map(|(row, _)| row.clone()));
    let mut leans: Vec<Lean> = Vec::new();
    for &a in &asked.against {
        for l in c.leans(&c.contact(s, a)?, (LEANS / asked.against.len()).max(LEAST_LEANS)) {
            let mut load = vec![0.0; 3 * c.places.len()];
            for &(i, x) in &l.row {
                load[i] += x;
            }
            loads.push(load);
            leans.push(l);
        }
    }
    let mut answers = f.solve(&loads);
    if !firm.is_empty() {
        // springs that hold a whole place at once would tie all of its points together, so they are added to the answers
        let (n, many) = (firm.len(), answers[0].len());
        let table: Vec<Vec<f64>> = (0..n)
            .map(|i| {
                (0..n)
                    .map(|j| {
                        product(&firm[i].0, &answers[j + 1], 0, 0, many) + if i == j { 1.0 / firm[i].1 } else { 0.0 }
                    })
                    .collect()
            })
            .collect();
        for q in 0..answers.len() {
            if q > 0 && q <= n {
                continue;
            }
            let mut own = answers[q].clone();
            let a = (0..n)
                .map(|i| {
                    let mut line = table[i].clone();
                    line.push(product(&firm[i].0, &own, 0, 0, many));
                    line
                })
                .collect();
            let x = solved(a).ok_or(Trouble::Loose)?;
            for i in 0..n {
                less(&mut own, &answers[i + 1], 0, 0, many, x[i]);
            }
            answers[q] = own;
        }
    }
    let mut moves = answers[0].clone();
    if !leans.is_empty() {
        let (n, first) = (leans.len(), 1 + firm.len());
        let table: Vec<Vec<f64>> = (0..n)
            .map(|i| {
                (0..n)
                    .map(|j| {
                        leans[i].outward(&answers[first + j]) + if i == j { size / (HOLD * leans[i].area) } else { 0.0 }
                    })
                    .collect()
            })
            .collect();
        let far: Vec<f64> = leans.iter().map(|l| l.outward(&moves)).collect();
        let hard = pressing(&table, &far).ok_or(Trouble::Restless)?;
        for i in 0..n {
            if hard[i] > 0.0 {
                let many = moves.len();
                less(&mut moves, &answers[first + i], 0, 0, many, hard[i]);
            }
        }
    }
    let mut gives = 0.0;
    for (t, q) in touched.iter().zip(&asked.pushes) {
        for p in &t.parts {
            gives += p.patch.area / t.area * dot(c.move_at(&moves, p.bit, p.at), q.way);
        }
    }
    let mut far = 0.0f64;
    for b in 0..c.bits.len() {
        far = far.max(length(c.move_at(&moves, b, [0.5; 3])));
    }
    let answered = Instant::now();
    let (along, across, up, raw) = c.peaks(&moves, &asked.print.up.ways());
    let done = Instant::now();
    let nanos =
        [(begun, loaded), (loaded, ready), (ready, answered), (answered, done)].map(|(a, b)| (b - a).as_nanos() as u64);
    Ok(Bent {
        along,
        across,
        up,
        raw,
        gives,
        far,
        size,
        inside: c.inside(),
        slot: c.slot,
        bits: c.bits.len(),
        work,
        nanos,
    })
}

/// A few equations at once, each with its right side at the end
pub fn solved(mut a: Vec<Vec<f64>>) -> Option<Vec<f64>> {
    let n = a.len();
    for i in 0..n {
        let mut best = i;
        for k in i..n {
            if a[k][i].abs() > a[best][i].abs() {
                best = k;
            }
        }
        a.swap(best, i);
        let row = a[i].clone();
        if !(row[i].abs() > 0.0) {
            return None;
        }
        for (k, line) in a.iter_mut().enumerate() {
            let x = line[i] / row[i];
            if k != i && x != 0.0 {
                for j in i..=n {
                    line[j] -= x * row[j];
                }
            }
        }
    }
    Some((0..n).map(|i| a[i][n] / a[i][i]).collect())
}
