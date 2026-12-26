//! How much more the surface of an inner rounding or corner takes than a line into it tells
//!
//! The pull and the bending along a line even out the peak at a bend, and the line starts at that peak.
//! Rather than forcing a mesh edge into either a smooth rounding or a lone sharp crease, each inward
//! inter-facet crease carries its scale-dependent inward turning angle `Θ(s)` measured by unfolding
//! straight walks across neighboring flat facets out to distance `s = C * LONGEST`:
//!
//! - On a smooth circle of radius `r`, `Θ(s) = s / r` up to `π r / 2`, independent of tessellation
//! - On a lone sharp crease of angle `θ`, `Θ(s) = θ` is constant across all scales
//! - On a coarsely faceted groove or multi-segment chamfer, `Θ(s)` captures both the local crease
//!   angle at small `s` and the accumulated macro curve at larger `s`
//! - On a flat face, coplanar triangles merge into one facet so interior edges carry no bend at all,
//!   even under single-precision (`f32`) coordinate noise next to a smooth fillet
//!
//! Each inward edge splits its own dihedral turn into what the neighboring flanks explain as a smooth
//! curve and the remaining tangent kink `k`. From `Θ(s)` and the Williams corner-singularity power
//! `λ(Θ)` (`POWERS`), the stress field grows toward the surface as
//! `f(x) = exp(∫_x^{l/3} λ(Θ(C s)) ds / s)`. A smooth curve integrates all the way to its surface,
//! while a real crease stops at the plastic evening distance `evens` (`0.25 mm` within layers,
//! `0.0025 mm` across layers). Nothing ever exceeds what a sharp edge of the same total turning counts
//! for at that place. The rim of a face that never moves counts by the held-rim power

use std::collections::VecDeque;
use std::f64::consts::PI;

use feruscad_kernel::{V3, in_parallel};

use crate::bend::skin::Skin;
use crate::bend::stress::LONGEST;

/// The largest turn per facet of a smooth rounding (standard tessellation uses 8 degrees)
const ROUND_TURN: f64 = 10.0 * PI / 180.0;

/// The largest chord gap of a smooth rounding facet, in mm (standard tessellation uses 0.01 to 0.02 mm)
const ROUND_CHORD: f64 = 0.025;

/// The distance from a sharp edge, in mm, over which a plastic evens out the stress in its layers
pub(crate) const EVENS: f64 = 0.25;

/// The same for what layers take from each other
pub(crate) const EVENS_ACROSS: f64 = EVENS / 100.0;

/// Scale factor relating distance into the material to surface-walk chord length, fitted together
/// with `SCALES` against Creager-Paris, Kirsch hole, and hollow-ball fields
const SCALE_C: f64 = 2.75;

/// Margin factor on crease evening distance so sharp and faceted bends stay conservative
const SLACK: f64 = 1.1;

/// Natural log of `SLACK`, precomputed for logarithmic peak comparisons
const SLACK_LN: f64 = 0.095_310_179_804_324_87;

/// Number of dyadic scales stored in each [`Bend`] profile (paired with `SCALE_C`)
const SCALES: usize = 12;

/// Maximum facet crossings per surface walk
const STEPS: usize = 64;

/// Maximum rims stored in one leaf of the per-facet bounding-box tree
const LEAF: usize = 8;

/// Sentinel for an open boundary edge or unassigned facet
const OPEN: u32 = u32::MAX;

/// Sentinel for no bend in a [`Rise`] slot
const NO_BEND: u32 = u32::MAX;

/// How fast the stress grows toward an edge between two flat sides, as the power of the distance, for
/// the angle in degrees by which they turn into each other (Williams 1952)
const POWERS: [(f64, f64); 11] = [
    (0.0, 0.0),
    (5.0, 0.0526),
    (10.0, 0.1000),
    (15.0, 0.1427),
    (20.0, 0.1813),
    (30.0, 0.2480),
    (45.0, 0.3264),
    (60.0, 0.3843),
    (90.0, 0.4555),
    (120.0, 0.4878),
    (180.0, 0.5),
];

/// The same power for the rim of a face that does not move, where it meets a free one at a right angle.
/// For a plastic that gets thinner by 0.35 of what it gets longer, `sin^2(90 k) = (1.69 - k^2) / 1.6`
/// has `k = 0.68`, and the power is what that lacks to 1 (Williams 1952)
const HELD: f64 = 0.32;

/// How far a line goes into the material
#[derive(Clone, Copy, Debug)]
pub(crate) struct Reach {
    /// In mm
    pub(crate) long: f64,
    /// It leaves the material at its other end
    pub(crate) is_through: bool,
}

impl Reach {
    /// The one for which a peak counts the most
    pub(crate) const LONGEST: Self = Self {
        long: LONGEST,
        is_through: false,
    };
}

/// What applies at a surface spot: up to one bend per evening distance (`EVENS`, `EVENS_ACROSS`) and
/// whether the spot lies on or beside a held face
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Rise {
    bends: [u32; 2],
    held: bool,
}

impl Default for Rise {
    fn default() -> Self {
        Self::NONE
    }
}

impl Rise {
    /// Flat or outward-bent free surface
    pub(crate) const NONE: Self = Self {
        bends: [NO_BEND, NO_BEND],
        held: false,
    };

    /// Marks this spot as sitting on or beside a held face while preserving any concave bend
    pub(crate) fn with_held(self) -> Self {
        Self { held: true, ..self }
    }
}

/// All surface bends computed for a [`Skin`], owning the bend profiles referenced by [`Rise`]
pub(crate) struct Rises {
    sides: Vec<[Rise; 3]>,
    bends: Vec<Bend>,
    /// Precomputed `times(LONGEST, false, EVENS)` and `times(LONGEST, false, EVENS_ACROSS)` for
    /// each entry in `bends`
    scores: Vec<[f64; 2]>,
}

impl Rises {
    /// Computes the surface bend rise for every side of every triangle in `skin`
    pub(crate) fn new(skin: &Skin) -> Self {
        compute_rises(skin, &mut WalkStats::default())
    }

    /// The rise on `side` of `triangle`
    pub(crate) fn at(&self, triangle: u32, side: u8) -> Rise {
        self.sides[triangle as usize][usize::from(side)]
    }

    /// Combines two rises, keeping the stronger bend independently for each evening distance
    pub(crate) fn or(&self, a: Rise, b: Rise) -> Rise {
        let bends = std::array::from_fn(|slot| {
            let sa = self.score_of(a.bends[slot], slot);
            let sb = self.score_of(b.bends[slot], slot);
            if sb > sa {
                b.bends[slot]
            } else {
                a.bends[slot]
            }
        });
        Rise {
            bends,
            held: a.held || b.held,
        }
    }

    /// At most how many times what a line tells is the stress that counts at the surface, for `evens`
    pub(crate) fn times(&self, rise: Rise, line: Reach, evens: f64) -> f64 {
        let slot = evens_slot(evens);
        let bend = self
            .bend(rise, slot)
            .map_or(1.0, |b| b.times(line.long, line.is_through, evens));
        let held = if rise.held {
            held_times(line.long)
        } else {
            1.0
        };
        bend.max(held)
    }

    /// Whether the dominant rise at `evens` comes from a real inner crease rather than a smooth curve
    pub(crate) fn is_edge(&self, rise: Rise, evens: f64) -> bool {
        let slot = evens_slot(evens);
        let Some(b) = self.bend(rise, slot) else {
            return false;
        };
        if !b.is_kink() {
            return false;
        }
        if !rise.held {
            return true;
        }
        b.times(LONGEST, false, evens) >= held_times(LONGEST)
    }

    /// The effective rounding radius when a shorter line into the material would narrow the surface peak
    pub(crate) fn radius(&self, rise: Rise, line: Reach, evens: f64) -> Option<f64> {
        let slot = evens_slot(evens);
        let b = self.bend(rise, slot)?;
        if b.is_kink() {
            return None;
        }
        let (round, line_fit, edge, own, far) = b.parts(line.long, evens);
        let curve_rules = if line.is_through {
            round / line_fit < edge / own
        } else {
            round < edge * far
        };
        if !curve_rules {
            return None;
        }
        if rise.held && held_times(line.long) > b.times(line.long, line.is_through, evens) {
            return None;
        }
        b.radius()
    }

    fn bend(&self, rise: Rise, slot: usize) -> Option<&Bend> {
        let id = rise.bends[slot];
        (id != NO_BEND).then(|| &self.bends[id as usize])
    }

    fn score_of(&self, id: u32, slot: usize) -> f64 {
        if id == NO_BEND {
            0.0
        } else {
            self.scores[id as usize][slot]
        }
    }
}

/// Maps `evens` to its slot (`0` for in-layer `EVENS`, `1` for across-layer `EVENS_ACROSS`)
fn evens_slot(evens: f64) -> usize {
    usize::from(evens < 0.5 * (EVENS + EVENS_ACROSS))
}

/// Held-rim stress factor (no print edge, so layers count like the plastic)
fn held_times(long: f64) -> f64 {
    beside(HELD, long, EVENS).max(1.0)
}

/// A field that grows with this power toward an edge, at a distance from it, over the start of the line
/// through it
fn beside(power: f64, long: f64, from: f64) -> f64 {
    let start = 4.0 / (1.0 - power) - 6.0 / (2.0 - power);
    feruscad_trig::pow(long / from, power) / start
}

/// Dyadic chord scale `C * LONGEST / 2^k` in mm
fn scale(k: usize) -> f64 {
    SCALE_C * LONGEST / f64::from(1u32 << k)
}

/// Unit vector, or zero if degenerate
fn unit_or_zero(v: V3) -> V3 {
    let l = v.len();
    if l > 1e-300 {
        v * (1.0 / l)
    } else {
        V3::default()
    }
}

/// Component of `v` along axis `k` (`0 = x`, `1 = y`, `2 = z`)
fn axis(v: V3, k: usize) -> f64 {
    match k {
        0 => v.x,
        1 => v.y,
        _ => v.z,
    }
}

/// Scale-dependent inward turning profile at a surface crease
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Bend {
    /// Non-decreasing inward turn in radians at `scale(k)` (`k = 0` is widest)
    turns: [f32; SCALES],
    /// Local crease angle in radians, or `0.0` for a smooth curve facet
    own: f32,
    /// Whole turn of the edge itself, kink plus curve
    whole: f32,
}

impl Bend {
    /// Most of the edge's own turn is a kink; a trace of one is how a mesh rounds a curve
    fn is_kink(&self) -> bool {
        f64::from(self.own) > 0.5 * f64::from(self.whole)
    }

    fn times(&self, long: f64, is_through: bool, evens: f64) -> f64 {
        let (round, line, edge, own, far) = self.parts(long, evens);
        let raw = if is_through {
            (round / line).min(edge / own)
        } else {
            round.min(edge * far) / line
        };
        raw.max(1.0)
    }

    /// Tightest effective radius `min_k scale(k) / (Θ(scale(k)) - own)` across active scales
    fn radius(&self) -> Option<f64> {
        let mut least = f64::INFINITY;
        for (k, &turn) in self.turns.iter().enumerate() {
            let t = f64::from(turn) - f64::from(self.own);
            if t > 1e-6 {
                least = least.min(scale(k) / t);
            }
        }
        least.is_finite().then_some(least)
    }

    fn parts(&self, long: f64, evens: f64) -> (f64, f64, f64, f64, f64) {
        let top = long / 3.0;
        let whole = power_rad(f64::from(self.turns[0]));
        let (mut x, mut f, mut line, mut near) = (top, 1.0, 0.0, None);
        for (k, &turn) in self.turns.iter().enumerate() {
            let low = scale(k + 1) / SCALE_C;
            if low >= x {
                continue;
            }
            let p = power_rad(f64::from(turn));
            if near.is_none() && low <= evens {
                near = Some(f * feruscad_trig::pow(x / evens.min(x), p));
            }
            line += f * part(low / long, x / long, p);
            f *= feruscad_trig::pow(x / low, p);
            x = low;
        }
        line += f * (4.0 * x / long - 3.0 * (x / long) * (x / long));

        let lone = power_rad(f64::from(self.own));
        let deep = SCALE_C * evens.min(top);
        // below `evens` a crease stops growing while a smooth curve keeps growing to its surface
        let mut below = 0.0;
        for (k, &turn) in self.turns.iter().enumerate() {
            let hi = scale(k).min(deep);
            let lo = scale(k + 1);
            if lo < hi {
                below += (power_rad(f64::from(turn)) - lone) * feruscad_trig::ln(hi / lo);
            }
        }
        below += grown_from(
            f64::from(self.own),
            0.5 * (f64::from(self.turns[SCALES - 1]) - f64::from(self.own)),
        );
        let round = near.unwrap_or(f)
            * feruscad_trig::exp(below.max(0.0))
            * feruscad_trig::pow(SLACK, lone);

        let mut lost = 0.0;
        for (k, &turn) in self.turns.iter().enumerate() {
            let hi = (scale(k) / SCALE_C).min(LONGEST);
            let lo = (scale(k + 1) / SCALE_C).max(top);
            if lo < hi {
                lost += (whole - power_rad(f64::from(turn))) * feruscad_trig::ln(hi / lo);
            }
        }
        let edge = feruscad_trig::pow(SLACK * top / evens, whole).max(1.0);
        let own = part(0.0, 1.0 / 3.0, whole);
        (round, line, edge, own, feruscad_trig::exp(lost))
    }
}

/// Precomputed scale geometry at `LONGEST` so candidate selection evaluates exact
/// `Bend::times(LONGEST, false, evens)` without per-walk `pow` or `ln` calls
struct Shares {
    a: [f64; SCALES],
    b: [f64; SCALES],
    ln_step: [f64; SCALES],
    below: [f64; SCALES],
    beyond: [f64; SCALES],
    near_k: Option<usize>,
    ln_near: f64,
    tail: f64,
    top: f64,
}

impl Shares {
    fn new(evens: f64) -> Self {
        let top = LONGEST / 3.0;
        let of = |lo: f64, hi: f64| {
            std::array::from_fn(|k| {
                let a = (scale(k + 1) / SCALE_C).max(lo);
                let b = (scale(k) / SCALE_C).min(hi);
                if a < b { feruscad_trig::ln(b / a) } else { 0.0 }
            })
        };
        let mut a = [0.0; SCALES];
        let mut b = [0.0; SCALES];
        let mut ln_step = [0.0; SCALES];
        let mut near_k = None;
        let mut ln_near = 0.0;
        let mut x = top;
        for k in 0..SCALES {
            let low = scale(k + 1) / SCALE_C;
            if low >= x {
                continue;
            }
            if near_k.is_none() && low <= evens {
                near_k = Some(k);
                ln_near = feruscad_trig::ln(x / evens.min(x));
            }
            a[k] = low / LONGEST;
            b[k] = x / LONGEST;
            ln_step[k] = feruscad_trig::ln(x / low);
            x = low;
        }
        let end = x / LONGEST;
        Self {
            a,
            b,
            ln_step,
            below: of(0.0, evens),
            beyond: of(top, LONGEST),
            near_k,
            ln_near,
            tail: 4.0 * end - 3.0 * end * end,
            top: feruscad_trig::ln(SLACK * top / evens),
        }
    }

    /// Exact `Bend::times(LONGEST, false, evens)` for ranking candidate walks and bends
    fn times(&self, bend: &Bend) -> f64 {
        let lone = power_rad(f64::from(bend.own));
        let whole = power_rad(f64::from(bend.turns[0]));
        let (mut f, mut line, mut near) = (1.0, 0.0, None);
        let (mut below, mut far) = (0.0, 0.0);
        for (k, &turn) in bend.turns.iter().enumerate() {
            let p = power_rad(f64::from(turn));
            if self.ln_step[k] > 0.0 {
                if self.near_k == Some(k) {
                    near = Some(f * feruscad_trig::exp(p * self.ln_near));
                }
                let step = feruscad_trig::exp(p * self.ln_step[k]);
                let (a, b) = (self.a[k], self.b[k]);
                line += f
                    * (4.0 * (b - a * step) / (1.0 - p) - 6.0 * (b * b - a * a * step) / (2.0 - p));
                f *= step;
            }
            below += (p - lone) * self.below[k];
            far += (whole - p) * self.beyond[k];
        }
        line += f * self.tail;
        below += grown_from(
            f64::from(bend.own),
            0.5 * (f64::from(bend.turns[SCALES - 1]) - f64::from(bend.own)),
        );
        let round = near.unwrap_or(f) * feruscad_trig::exp(below.max(0.0) + lone * SLACK_LN);
        let edge_far = feruscad_trig::exp((whole * self.top).max(0.0) + far);
        (round.min(edge_far) / line).max(1.0)
    }
}

/// Start of the least-squares line through `(x / b)^(-p)` on `[a, b]`, as shares of line length
fn part(a: f64, b: f64, p: f64) -> f64 {
    let bp = feruscad_trig::pow(b, p);
    let of = |x: f64| {
        bp * (4.0 / (1.0 - p) * feruscad_trig::pow(x, 1.0 - p)
            - 6.0 / (2.0 - p) * feruscad_trig::pow(x, 2.0 - p))
    };
    of(b) - if a > 0.0 { of(a) } else { 0.0 }
}

/// Exact integral of `(power(from + t) - power(from)) / t` from `0` to `more`
fn grown_from(from: f64, more: f64) -> f64 {
    if more <= 0.0 {
        return 0.0;
    }
    let (a, m) = (from.to_degrees(), more.to_degrees());
    let base = power(a);
    let (mut lo, mut sum) = (0.0, 0.0);
    for w in POWERS.windows(2) {
        let ((x, p), (y, q)) = (w[0], w[1]);
        if y <= a || lo >= m {
            continue;
        }
        let hi = (y - a).min(m);
        let k = (q - p) / (y - x);
        let at0 = p + k * (a - x) - base;
        sum += k * (hi - lo)
            + if lo > 0.0 {
                at0 * feruscad_trig::ln(hi / lo)
            } else {
                0.0
            };
        lo = hi;
    }
    if lo < m && lo > 0.0 {
        sum += (0.5 - base) * feruscad_trig::ln(m / lo);
    }
    sum
}

/// Williams singularity power for an inward turn in radians
fn power_rad(radians: f64) -> f64 {
    power(radians.to_degrees())
}

/// Williams singularity power for an inward turn in degrees
fn power(degrees: f64) -> f64 {
    let next = POWERS.iter().position(|p| p.0 >= degrees);
    let next = next.unwrap_or(POWERS.len() - 1).max(1);
    let ((from, low), (to, high)) = (POWERS[next - 1], POWERS[next]);
    low + (high - low) * ((degrees - from) / (to - from)).clamp(0.0, 1.0)
}

/// Coplanar surface patches; later walk code only sees facets and the rims between them
struct Facets {
    of: Vec<u32>,
    out: Vec<V3>,
}

impl Facets {
    fn new(s: &Skin) -> Self {
        let far = s.points.iter().map(|p| p.len()).fold(0.0_f64, f64::max);
        // tolerate single-precision coordinate rounding without erasing genuine small features
        let near = (2.0 * f64::from(f32::EPSILON) * far).max(1e-6);
        let mut order: Vec<u32> = (0..s.triangles.len() as u32).collect();
        let size: Vec<f64> = order.iter().map(|&t| s.normal(t).len()).collect();
        order.sort_by(|&a, &b| {
            size[b as usize]
                .total_cmp(&size[a as usize])
                .then(a.cmp(&b))
        });
        let mut of = vec![OPEN; s.triangles.len()];
        let mut out = Vec::new();
        for seed in order {
            if of[seed as usize] != OPEN {
                continue;
            }
            let id = out.len() as u32;
            let zero = s.places(seed)[0];
            let (mut sum, mut mid, mut all) = (V3::default(), V3::default(), 0.0);
            let mut queue = VecDeque::from([seed]);
            while let Some(t) = queue.pop_front() {
                if of[t as usize] != OPEN {
                    continue;
                }
                let n = s.normal(t);
                let p = s.places(t).map(|q| q - zero);
                let a = n.len();
                let sum2 = sum + n;
                let mid2 = mid + (p[0] + p[1] + p[2]) * (a / 3.0);
                let all2 = all + a;
                let way = unit_or_zero(sum2);
                let c = mid2 * (1.0 / all2.max(1e-300));
                let long = (0..3)
                    .map(|j| (p[j] - p[(j + 1) % 3]).len())
                    .fold(0.0_f64, f64::max);
                let is_sliver = a <= 4.0 * near * long;
                let fits = t == seed
                    || (p.iter().all(|&q| (q - c).dot(way).abs() <= near)
                        && (is_sliver || n.dot(way) > 0.0));
                if !fits {
                    continue;
                }
                of[t as usize] = id;
                (sum, mid, all) = (sum2, mid2, all2);
                for u in s.beside[t as usize] {
                    if u != OPEN && of[u as usize] == OPEN {
                        queue.push_back(u);
                    }
                }
            }
            out.push(unit_or_zero(sum));
        }
        Self { of, out }
    }
}

/// One directed rim segment bordering a facet, with precomputed dihedral crossing data
#[derive(Clone, Copy)]
struct Rim {
    a: V3,
    b: V3,
    facet: u32,
    next: u32,
    along: V3,
    across: V3,
    across2: V3,
    turn: f64,
}

/// Per-facet bounding-box trees of boundary rims for fast ray-exit queries
struct Rims {
    all: Vec<Rim>,
    of: Vec<(u32, u32)>,
    boxes: Vec<(V3, V3)>,
}

impl Rims {
    fn new(s: &Skin, f: &Facets) -> Self {
        let mut all = Vec::new();
        for t in 0..s.triangles.len() as u32 {
            let p = s.places(t);
            let ft = f.of[t as usize];
            let out = f.out[ft as usize];
            for j in 0..3 {
                let u = s.beside[t as usize][j];
                if u == OPEN || f.of[u as usize] != ft {
                    let a = p[j];
                    let b = p[(j + 1) % 3];
                    let along = unit_or_zero(b - a);
                    let (next, across, across2, turn) = if u == OPEN {
                        (OPEN, V3::default(), V3::default(), 0.0)
                    } else {
                        let next = f.of[u as usize];
                        let on = f.out[next as usize];
                        (
                            next,
                            along.cross(out),
                            along.cross(on),
                            signed_turn(out, on, along),
                        )
                    };
                    all.push(Rim {
                        a,
                        b,
                        facet: ft,
                        next,
                        along,
                        across,
                        across2,
                        turn,
                    });
                }
            }
        }
        all.sort_by_key(|r| r.facet);
        let mut of = vec![(0u32, 0u32); f.out.len()];
        let mut i = 0;
        while i < all.len() {
            let k = all[i].facet;
            let mut j = i;
            while j < all.len() && all[j].facet == k {
                j += 1;
            }
            of[k as usize] = (i as u32, j as u32);
            i = j;
        }
        let mut boxes = vec![(V3::default(), V3::default()); all.len()];
        for &(start, end) in &of {
            let range = start as usize..end as usize;
            if range.len() > LEAF {
                build_tree(&mut all[range.clone()], &mut boxes[range]);
            }
        }
        Self { all, of, boxes }
    }

    fn exit(
        &self,
        facet: u32,
        from: V3,
        way: V3,
        out: V3,
        most: f64,
        looked: &mut usize,
    ) -> Option<(f64, Rim)> {
        let (start, end) = self.of[facet as usize];
        let side = out.cross(way);
        let mut best = (most, None);
        let range = start as usize..end as usize;
        if range.len() <= LEAF {
            *looked += 1;
            for r in &self.all[range] {
                meet_rim(r, from, way, side, &mut best);
            }
        } else {
            look_tree(
                &self.all[range.clone()],
                &self.boxes[range],
                from,
                way,
                side,
                &mut best,
                looked,
            );
        }
        best.1.map(|r| (best.0, r))
    }
}

fn build_tree(all: &mut [Rim], boxes: &mut [(V3, V3)]) {
    if all.is_empty() {
        return;
    }
    let (mut low, mut high) = (all[0].a, all[0].a);
    for r in all.iter() {
        low = low.low(r.a).low(r.b);
        high = high.high(r.a).high(r.b);
    }
    let mid = all.len() / 2;
    boxes[mid] = (low, high);
    if all.len() <= LEAF {
        return;
    }
    let span = high - low;
    let split = (0..3)
        .max_by(|&a, &b| axis(span, a).total_cmp(&axis(span, b)))
        .unwrap_or(0);
    all.select_nth_unstable_by(mid, |a, b| {
        axis(a.a + a.b, split).total_cmp(&axis(b.a + b.b, split))
    });
    let (left_rims, right_rims) = all.split_at_mut(mid);
    let (left_boxes, right_boxes) = boxes.split_at_mut(mid);
    build_tree(left_rims, left_boxes);
    build_tree(&mut right_rims[1..], &mut right_boxes[1..]);
}

fn meet_rim(r: &Rim, from: V3, way: V3, side: V3, best: &mut (f64, Option<Rim>)) {
    let (a, b) = (r.a - from, r.b - from);
    let (ya, yb) = (a.dot(side), b.dot(side));
    // facet interior lies to the left of each rim, so crossing right-to-left exits the facet
    if ya < 0.0 && yb >= 0.0 {
        let k = ya / (ya - yb);
        let x = a.dot(way) * (1.0 - k) + b.dot(way) * k;
        if x > -1e-6 && x < best.0 {
            *best = (x.max(0.0), Some(*r));
        }
    }
}

fn look_tree(
    all: &[Rim],
    boxes: &[(V3, V3)],
    from: V3,
    way: V3,
    side: V3,
    best: &mut (f64, Option<Rim>),
    looked: &mut usize,
) {
    if all.is_empty() {
        return;
    }
    *looked += 1;
    let mid = all.len() / 2;
    let (low, high) = boxes[mid];
    let center = (low + high) * 0.5 - from;
    let ext = (high - low) * 0.5;
    let half = |d: V3| ext.x * d.x.abs() + ext.y * d.y.abs() + ext.z * d.z.abs() + 1e-6;
    let x = center.dot(way);
    if center.dot(side).abs() > half(side) || x + half(way) < 0.0 || x - half(way) > best.0 {
        return;
    }
    if all.len() <= LEAF {
        for r in all {
            meet_rim(r, from, way, side, best);
        }
        return;
    }
    meet_rim(&all[mid], from, way, side, best);
    look_tree(&all[..mid], &boxes[..mid], from, way, side, best, looked);
    look_tree(
        &all[mid + 1..],
        &boxes[mid + 1..],
        from,
        way,
        side,
        best,
        looked,
    );
}

/// Signed dihedral turn from facet `a` to facet `b` about `along`, inward positive
fn signed_turn(a: V3, b: V3, along: V3) -> f64 {
    let sin = -a.cross(b).dot(along);
    let turn = feruscad_trig::atan2(sin, a.dot(b));
    // sides of a zero-width slit turn by pi with a sign decided by rounding
    if a.dot(b) < 0.0 && sin.abs() < 1e-6 {
        turn.abs()
    } else {
        turn
    }
}

/// Fixed-capacity buffer for `(distance, signed_turn)` pairs gathered in one surface walk
const WALK_CAP: usize = STEPS + 64;

struct WalkBuf {
    data: [(f64, f64); WALK_CAP],
    len: usize,
}

impl WalkBuf {
    fn new() -> Self {
        Self {
            data: [(0.0, 0.0); WALK_CAP],
            len: 0,
        }
    }

    fn push(&mut self, item: (f64, f64)) {
        if self.len < WALK_CAP {
            self.data[self.len] = item;
            self.len += 1;
        }
    }

    fn as_slice(&self) -> &[(f64, f64)] {
        &self.data[..self.len]
    }
}

/// Outcome of a single unfolded walk: either complete or lost at a mesh vertex
enum Walked {
    Whole(WalkBuf),
    Lost(WalkBuf),
}

/// Start of a surface walk along an edge
#[derive(Clone, Copy)]
struct WalkStart {
    facet: u32,
    at: V3,
    way: V3,
    side: V3,
    long: f64,
}

/// Unfolds a straight walk across facets from `at` along `way`, returning `(distance, signed_turn)`
fn walk_once(
    f: &Facets,
    r: &Rims,
    mut facet: u32,
    mut at: V3,
    mut way: V3,
    looked: &mut usize,
) -> Walked {
    let mut met = WalkBuf::new();
    let mut gone = 0.0;
    let mut sum = 0.0;
    let max_d = scale(0);
    for step in 0..STEPS {
        let out = f.out[facet as usize];
        if step == 0 || (step & 7) == 0 {
            way = unit_or_zero(way - out * way.dot(out));
            if way.len() < 0.5 {
                return Walked::Whole(met);
            }
        }
        let Some((x, rim)) = r.exit(facet, at, way, out, 1e9, looked) else {
            return Walked::Lost(met);
        };
        if gone + x > max_d {
            return Walked::Whole(met);
        }
        gone += x;
        if rim.next == OPEN {
            return Walked::Whole(met);
        }
        // unfold across the rim: keep the component along it and rotate the perpendicular component
        let c = way.dot(rim.across);
        at = at + way * x;
        way = rim.along * way.dot(rim.along) + rim.across2 * c;
        let step_turn = rim.turn * c.abs();
        met.push((gone, step_turn));
        sum += step_turn;
        facet = rim.next;
        if sum > PI {
            return Walked::Whole(met);
        }
    }
    // finer than 64 steps over 11 mm: continue at the mean curvature gathered so far
    if gone > 1e-6 && sum > 0.0 {
        let k = sum / gone;
        let mut d = gone;
        while d < max_d && sum < PI && met.len < WALK_CAP {
            let h = (0.25 * d).max(1e-6);
            d += h;
            sum += k * h;
            met.push((d, k * h));
        }
    }
    Walked::Whole(met)
}

#[derive(Default)]
struct WalkStats {
    walks: usize,
    looked: usize,
}

/// Runs a surface walk, retrying from slight edge-tangential shifts if the ray hits a vertex
fn walk(f: &Facets, r: &Rims, start: WalkStart, stats: &mut WalkStats) -> WalkBuf {
    stats.walks += 1;
    let mut last = WalkBuf::new();
    for shift in [0.0, 0.0031, -0.0043, 0.0077] {
        let at = start.at + start.side * (shift * start.long);
        match walk_once(f, r, start.facet, at, start.way, &mut stats.looked) {
            Walked::Whole(met) => return met,
            Walked::Lost(met) => last = met,
        }
    }
    last
}

/// Evaluates `raw_turn(own, sides, scale(k))` for all `k` in a single linear pass using sorted
/// distance streams
fn raw_turns_at_scales(own: f64, sides: [&[(f64, f64)]; 2]) -> [f64; SCALES] {
    let mut out = [0.0; SCALES];
    let mut idx = [0usize; 2];
    let mut sum_t = 0.0;
    let mut sum_td = 0.0;
    for k in (0..SCALES).rev() {
        let s = scale(k);
        for side in 0..2 {
            let m = sides[side];
            while idx[side] < m.len() && m[idx[side]].0 < s {
                let (d, t) = m[idx[side]];
                sum_t += t;
                sum_td += t * d;
                idx[side] += 1;
            }
        }
        out[k] = own + sum_t - sum_td / s;
    }
    out
}

/// What one flank of an edge shows of a smooth curve on the walk square to the edge
struct Flank {
    half: f64,
    exit: f64,
    dense: f64,
    first: f64,
    rest: f64,
}

impl Flank {
    fn new(half: f64, met: &[(f64, f64)]) -> Self {
        let exit = met.first().map_or(f64::INFINITY, |m| m.0);
        if !exit.is_finite() {
            return Self {
                half,
                exit,
                dense: 0.0,
                first: 0.0,
                rest: 0.0,
            };
        }
        let over = |u: f64| {
            2.0 * met
                .iter()
                .take_while(|m| m.0 < half + u)
                .map(|m| m.1 * (half + u - m.0))
                .sum::<f64>()
                / (u * u)
        };
        let dense = over(2.0 * exit).min(over(3.0 * exit)).max(0.0);
        // a chord farther from its curve than tessellation tolerance leaves it shows no curve
        let dense = if dense * exit * exit > 8.0 * ROUND_CHORD {
            0.0
        } else {
            dense
        };
        let near: f64 = met
            .iter()
            .take_while(|m| m.0 < half + 3.0 * exit)
            .map(|m| m.1.max(0.0))
            .sum();
        let first = met[0].1.max(0.0);
        Self {
            half,
            exit,
            dense,
            first,
            rest: near - first,
        }
    }

    /// Share of the edge's turn that this flank explains, given the opposite flank's density
    fn explains(&self, other: f64) -> f64 {
        let own = self.dense * self.half;
        let ends = (self.first - self.rest).min(other * self.half);
        let ends = if other * self.exit * self.exit > 8.0 * ROUND_CHORD {
            0.0
        } else {
            ends
        };
        own.max(ends).max(0.0)
    }
}

/// The part of an edge's turn that no smooth curve through its two flanks explains
fn excess(own: f64, a: &Flank, b: &Flank) -> f64 {
    if own > ROUND_TURN {
        return own;
    }
    (own - a.explains(b.dense) - b.explains(a.dense)).clamp(0.0, own)
}

/// Mean turn that the crossings of both flanks add within `s`
fn beside_turn(sides: [&[(f64, f64)]; 2], s: f64) -> f64 {
    sides
        .iter()
        .flat_map(|m| m.iter().take_while(|x| x.0 < s))
        .map(|x| x.1 * (1.0 - x.0 / s))
        .sum()
}

/// Builds a monotone turning profile from flank crossings `raw`: the kink stays at `s = 0` and
/// the smooth share spreads over `wide`
fn profile(own: f64, kink: f64, wide: f64, net: f64, raw: &[f64; SCALES]) -> Bend {
    let mut turns = [0.0_f32; SCALES];
    let mut most = 0.0_f64;
    for k in (0..SCALES).rev() {
        let share = (scale(k) / wide).min(1.0);
        let spread = kink + (own - kink) * share + raw[k];
        let bridged = kink + (own - kink + net) * share * f64::from(u8::from(share < 1.0));
        most = most.max(spread).max(bridged).min(PI);
        turns[k] = most as f32;
    }
    Bend {
        turns,
        own: kink as f32,
        whole: own as f32,
    }
}

/// How far the flanks need to add up to half of `part`, as they do on a smooth curve one chord away
fn width(part: f64, sides: [&[(f64, f64)]; 2]) -> f64 {
    sides
        .iter()
        .map(|m| {
            let mut sum = 0.0;
            for x in *m {
                sum += x.1;
                if sum >= 0.499 * part {
                    return x.0;
                }
            }
            f64::INFINITY
        })
        .fold(f64::INFINITY, f64::min)
}

/// Widths over which an edge's own turn lies on a smooth curve: all of it, and the non-kink part
#[derive(Clone, Copy)]
struct Wide {
    all: f64,
    rest: f64,
}

impl Wide {
    fn new(own: f64, share: f64, sides: [&[(f64, f64)]; 2]) -> Self {
        let all = width(own, sides);
        Self {
            all: if all * own > 8.0 * ROUND_CHORD {
                f64::INFINITY
            } else {
                all
            },
            rest: width(own * (1.0 - share), sides),
        }
    }
}

fn build_bend(
    own: f64,
    share: f64,
    cos: f64,
    wide: Wide,
    sides: [&[(f64, f64)]; 2],
    shares: &[Shares; 2],
) -> [(f64, Bend); 2] {
    let raw = raw_turns_at_scales(0.0, sides);
    let own = own * cos;
    let kinked = if share < 1.0 && wide.rest.is_finite() {
        let w = wide.rest / cos;
        profile(own, own * share, w, beside_turn(sides, w), &raw)
    } else {
        profile(own, own, 1.0, 0.0, &raw)
    };
    let first = shares.each_ref().map(|w| (w.times(&kinked), kinked));
    if share == 0.0 || !wide.all.is_finite() {
        return first;
    }
    let w = wide.all / cos;
    let smooth = profile(own, 0.0, w, beside_turn(sides, w), &raw);
    std::array::from_fn(|k| {
        let much = shares[k].times(&smooth);
        if much > first[k].0 {
            (much, smooth)
        } else {
            first[k]
        }
    })
}

/// What lies around a mesh vertex
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Around {
    /// Tessellated smooth surface only
    Smooth,
    /// Smooth surface ending in an outward edge or boundary
    Rim,
    /// Inward edge exceeding smooth chord tolerance
    Corner,
}

struct CreaseEdge {
    t: u32,
    j: usize,
    u: u32,
    k: usize,
    fa: u32,
    fb: u32,
    a: V3,
    b: V3,
    along: V3,
    own: f64,
    halves: [Option<f64>; 2],
    ends: [Around; 2],
    /// At a closed rim tip where both facets taper toward the vertex, the rim edge direction and
    /// its length so a rim-tangent walk can sample the narrow-end curvature
    rim_ends: [Option<(V3, f64)>; 2],
    fan: f64,
}

fn eval_edge(
    f: &Facets,
    r: &Rims,
    shares: &[Shares; 2],
    edge: &CreaseEdge,
    stats: &mut WalkStats,
) -> [Bend; 2] {
    let ia = unit_or_zero(f.out[edge.fa as usize].cross(edge.along));
    let ib = unit_or_zero(edge.along.cross(f.out[edge.fb as usize]));
    const ANGLES: [f64; 9] = [0.0, 22.5, -22.5, 45.0, -45.0, 67.5, -67.5, 85.0, -85.0];
    let fan = ANGLES
        .iter()
        .take_while(|a| a.abs() < edge.fan + 11.25)
        .count();
    let mut best: Option<[(f64, Bend); 2]> = None;
    let mut share = 1.0;
    let sites = [
        (0.5, true, &ANGLES[..fan]),
        (0.001, edge.ends[0] != Around::Smooth, &ANGLES[..1]),
        (0.999, edge.ends[1] != Around::Smooth, &ANGLES[..1]),
    ];
    for (at, is_wanted, angles) in sites {
        if !is_wanted {
            continue;
        }
        let from = edge.a + (edge.b - edge.a) * at;
        let inner = (edge.b - edge.a).len() * if at == 0.5 { 1.0 } else { 0.1 };
        let mut wide = Wide {
            all: f64::INFINITY,
            rest: f64::INFINITY,
        };
        for &degrees in angles {
            let (sin, cos) = feruscad_trig::sin_cos(degrees.to_radians());
            let one = walk(
                f,
                r,
                WalkStart {
                    facet: edge.fa,
                    at: from,
                    way: ia * cos + edge.along * sin,
                    side: edge.along,
                    long: inner,
                },
                stats,
            );
            let two = walk(
                f,
                r,
                WalkStart {
                    facet: edge.fb,
                    at: from,
                    way: ib * cos - edge.along * sin,
                    side: edge.along,
                    long: inner,
                },
                stats,
            );
            let (one, two) = (one.as_slice(), two.as_slice());
            if degrees == 0.0 {
                if at == 0.5 {
                    let flank = |k: usize, m: &[(f64, f64)]| {
                        let half =
                            edge.halves[k].unwrap_or_else(|| m.first().map_or(0.0, |x| 0.5 * x.0));
                        Flank::new(half, m)
                    };
                    share = excess(edge.own, &flank(0, one), &flank(1, two)) / edge.own;
                }
                wide = Wide::new(edge.own, share, [one, two]);
            }
            let pair = build_bend(edge.own, share, cos, wide, [one, two], shares);
            best = Some(best.map_or(pair, |old| {
                std::array::from_fn(|s| {
                    if pair[s].0 > old[s].0 {
                        pair[s]
                    } else {
                        old[s]
                    }
                })
            }));
        }
    }
    let edge_len = (edge.b - edge.a).len();
    for (idx, rim_end) in edge.rim_ends.iter().enumerate() {
        let Some(&(rim_dir, rim_len)) = rim_end.as_ref() else {
            continue;
        };
        let na = f.out[edge.fa as usize];
        let nb = f.out[edge.fb as usize];
        let way_a = unit_or_zero(rim_dir - na * rim_dir.dot(na));
        let way_b = unit_or_zero(-rim_dir - nb * (-rim_dir).dot(nb));
        let (ca, cb) = (way_a.dot(ia), way_b.dot(ib));
        if ca <= 0.1 || cb <= 0.1 {
            continue;
        }
        let step = 0.005 * (rim_len / edge_len.max(1e-300)).min(1.0);
        let at = if idx == 0 { step } else { 1.0 - step };
        let from = edge.a + (edge.b - edge.a) * at;
        let inner = (edge_len * step).max(1e-9);
        let one = walk(
            f,
            r,
            WalkStart {
                facet: edge.fa,
                at: from,
                way: way_a,
                side: edge.along,
                long: inner,
            },
            stats,
        );
        let two = walk(
            f,
            r,
            WalkStart {
                facet: edge.fb,
                at: from,
                way: way_b,
                side: edge.along,
                long: inner,
            },
            stats,
        );
        // sibling edges emanating from the same rim vertex cross near d = 0; fold their turns into
        // the local vertex step so smooth staggered rings do not bunch turns inside the smallest scale
        let merge_d = 0.2 * rim_len;
        let mut own_v = edge.own * 0.5 * (ca + cb);
        let split = |s: &[(f64, f64)], acc: &mut f64| -> usize {
            let mut cut = 0;
            while cut < s.len() && s[cut].0 <= merge_d {
                *acc += s[cut].1.max(0.0);
                cut += 1;
            }
            cut
        };
        let c1 = split(one.as_slice(), &mut own_v);
        let c2 = split(two.as_slice(), &mut own_v);
        let rest = [&one.as_slice()[c1..], &two.as_slice()[c2..]];
        let wide_v = Wide::new(own_v, share, rest);
        let pair = build_bend(own_v, share, 1.0, wide_v, rest, shares);
        best = Some(best.map_or(pair, |old| {
            std::array::from_fn(|s| {
                if pair[s].0 > old[s].0 {
                    pair[s]
                } else {
                    old[s]
                }
            })
        }));
    }
    best.expect("midpoint site always runs").map(|b| b.1)
}

fn around_points(skin: &Skin, f: &Facets) -> Vec<Around> {
    let mut all = vec![Around::Smooth; skin.points.len()];
    for t in 0..skin.triangles.len() as u32 {
        for j in 0..3 {
            let u = skin.beside[t as usize][j];
            let c = skin.triangles[t as usize];
            let ends = [c[j] as usize, c[(j + 1) % 3] as usize];
            let what = if u == OPEN {
                Around::Rim
            } else {
                if u < t {
                    continue;
                }
                let (fa, fb) = (f.of[t as usize], f.of[u as usize]);
                if fa == fb {
                    continue;
                }
                let span = skin.points[ends[1]] - skin.points[ends[0]];
                let long = span.len().max(1e-300);
                let turn = signed_turn(f.out[fa as usize], f.out[fb as usize], span * (1.0 / long));
                let (one, two) = (skin.normal(t).len() / long, skin.normal(u).len() / long);
                let is_fine = |high: f64| turn.abs() * high <= 8.0 * ROUND_CHORD;
                if is_fine(one.max(two)) {
                    Around::Smooth
                } else if turn <= 0.0 || is_fine(one.min(two)) {
                    Around::Rim
                } else {
                    Around::Corner
                }
            };
            for e in ends {
                all[e] = all[e].max(what);
            }
        }
    }
    all
}

fn edges_of(skin: &Skin, f: &Facets) -> Vec<CreaseEdge> {
    let mut edges = Vec::new();
    let mut many = vec![0u32; f.out.len()];
    for &x in &f.of {
        many[x as usize] += 1;
    }
    let rough = around_points(skin, f);
    for t in 0..skin.triangles.len() as u32 {
        for j in 0..3 {
            let u = skin.beside[t as usize][j];
            if u == OPEN || u < t {
                continue;
            }
            let (fa, fb) = (f.of[t as usize], f.of[u as usize]);
            if fa == fb {
                continue;
            }
            let p = skin.places(t);
            let (a, b) = (p[j], p[(j + 1) % 3]);
            let span = b - a;
            let len = span.len();
            let along = if len > 1e-300 {
                span * (1.0 / len)
            } else {
                V3::default()
            };
            if along.len() < 0.5 {
                continue;
            }
            let own = signed_turn(f.out[fa as usize], f.out[fb as usize], along);
            if own <= 1e-6 {
                continue;
            }
            let Some(k) = (0..3).find(|&k| skin.beside[u as usize][k] == t) else {
                continue;
            };
            // on any triangle inscribed in a sphere of curvature kappa, t = kappa * (h_a + h_b)
            // exactly when h = 0.5 * |edge| * cot(opposite_angle)
            let half_cell = |facet: u32, c: V3| {
                (many[facet as usize] == 1).then(|| {
                    let (x, y) = (a - c, b - c);
                    0.5 * len * x.dot(y) / x.cross(y).len().max(1e-300)
                })
            };
            let halves = [
                half_cell(fa, p[(j + 2) % 3]),
                half_cell(fb, skin.places(u)[(k + 2) % 3]),
            ];
            // three edge normals leave a gap as wide as the largest corner, so half reaches every way
            let blunt = |at: u32, facet: u32| {
                if many[facet as usize] > 1 {
                    90.0
                } else {
                    let q = skin.places(at);
                    (0..3)
                        .map(|i| {
                            let (x, y) = (q[(i + 1) % 3] - q[i], q[(i + 2) % 3] - q[i]);
                            feruscad_trig::atan2(x.cross(y).len(), x.dot(y)).to_degrees()
                        })
                        .fold(0.0, f64::max)
                }
            };
            let fan = 0.5 * blunt(t, fa).max(blunt(u, fb)).max(90.0);
            let c = skin.triangles[t as usize];
            // at a tip that both facets close toward, keep a rim-tangent walk when the vertex sits
            // on an open or outward rim (such as the narrow end of a staggered cone)
            let pu = skin.places(u);
            let (ca, cb) = (p[(j + 2) % 3], pu[(k + 2) % 3]);
            let (wide_a, wide_b) = (many[fa as usize] > 1, many[fb as usize] > 1);
            let opens = |at: V3, way: V3| {
                (ca - at).dot(way) <= 1e-3 * len || (cb - at).dot(way) <= 1e-3 * len
            };
            let opens = [
                wide_a || wide_b || opens(a, along),
                wide_a || wide_b || opens(b, -along),
            ];
            let ends = std::array::from_fn(|i| {
                if opens[i] {
                    rough[c[(j + i) % 3] as usize]
                } else {
                    Around::Smooth
                }
            });
            let is_rim_side = |tri: u32, side: usize| {
                let nb = skin.beside[tri as usize][side];
                if nb == OPEN {
                    return true;
                }
                let (f0, f1) = (f.of[tri as usize], f.of[nb as usize]);
                if f0 == f1 {
                    return false;
                }
                let pts = skin.places(tri);
                let dir = unit_or_zero(pts[(side + 1) % 3] - pts[side]);
                signed_turn(f.out[f0 as usize], f.out[f1 as usize], dir) <= 1e-6
            };
            let ia = unit_or_zero(f.out[fa as usize].cross(along));
            let rim_ends = std::array::from_fn(|i| {
                if opens[i] || rough[c[(j + i) % 3] as usize] != Around::Rim {
                    return None;
                }
                let v = if i == 0 { a } else { b };
                // side of triangle `t` joining vertex `v` to opposite vertex `ca`
                let side_t = if i == 0 { (j + 2) % 3 } else { (j + 1) % 3 };
                // in triangle `u`, edge `k` runs from `b` to `a` (opposite orientation to `t`)
                let side_u = if i == 0 { (k + 1) % 3 } else { (k + 2) % 3 };
                let candidate = if is_rim_side(t, side_t) {
                    Some(ca - v)
                } else if is_rim_side(u, side_u) {
                    Some(cb - v)
                } else {
                    None
                };
                let span = candidate?;
                let rim_len = span.len();
                if rim_len <= 1e-12 {
                    return None;
                }
                let mut dir = span * (1.0 / rim_len);
                if dir.dot(ia) < 0.0 {
                    dir = -dir;
                }
                Some((dir, rim_len))
            });
            edges.push(CreaseEdge {
                t,
                j,
                u,
                k,
                fa,
                fb,
                a,
                b,
                along,
                own,
                halves,
                ends,
                rim_ends,
                fan,
            });
        }
    }
    edges
}

fn compute_rises(skin: &Skin, total_stats: &mut WalkStats) -> Rises {
    let f = Facets::new(skin);
    let r = Rims::new(skin, &f);
    let edges = edges_of(skin, &f);
    let shares = [EVENS, EVENS_ACROSS].map(Shares::new);
    let chunks: Vec<&[CreaseEdge]> = edges.chunks(32).collect();
    let results: Vec<(Vec<[Bend; 2]>, WalkStats)> = in_parallel(&chunks, |chunk| {
        let mut stats = WalkStats::default();
        let out = chunk
            .iter()
            .map(|edge| eval_edge(&f, &r, &shares, edge, &mut stats))
            .collect();
        (out, stats)
    });

    let mut sides = vec![[Rise::NONE; 3]; skin.triangles.len()];
    let mut bends = Vec::new();
    let mut scores = Vec::new();

    let mut edge_idx = 0usize;
    for (chunk_bends, stats) in results {
        total_stats.walks += stats.walks;
        total_stats.looked += stats.looked;
        for pair in chunk_bends {
            let edge = &edges[edge_idx];
            edge_idx += 1;
            let id0 = bends.len() as u32;
            scores.push([shares[0].times(&pair[0]), shares[1].times(&pair[0])]);
            bends.push(pair[0]);
            let id1 = if pair[1] == pair[0] {
                id0
            } else {
                let id = bends.len() as u32;
                scores.push([shares[0].times(&pair[1]), shares[1].times(&pair[1])]);
                bends.push(pair[1]);
                id
            };
            let rise = Rise {
                bends: [id0, id1],
                held: false,
            };
            sides[edge.t as usize][edge.j] = rise;
            sides[edge.u as usize][edge.k] = rise;
        }
    }

    Rises {
        sides,
        bends,
        scores,
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use feruscad_kernel::{
        Affine, BoxPosition, RoundOptions, Solid, Tolerance, block, cylinder, v3,
    };

    use super::*;
    use crate::bend::skin::Turn;

    fn square(own: f64, sides: [&[(f64, f64)]; 2]) -> [Bend; 2] {
        let [a, b] = sides.map(|m| Flank::new(m.first().map_or(0.0, |x| 0.5 * x.0), m));
        let share = excess(own, &a, &b) / own;
        build_bend(
            own,
            share,
            1.0,
            Wide::new(own, share, sides),
            sides,
            &[EVENS, EVENS_ACROSS].map(Shares::new),
        )
        .map(|b| b.1)
    }

    fn fitted(field: impl Fn(f64) -> f64, long: f64) -> f64 {
        let steps = 4_000;
        let (mut mean, mut slanted) = (0.0, 0.0);
        for n in 0..steps {
            let u = (f64::from(n) + 0.5) / f64::from(steps);
            let w = 2.0 * u / f64::from(steps);
            let x = u * u;
            let much = field(x * long) * w;
            mean += much;
            slanted += much * x;
        }
        4.0 * mean - 6.0 * slanted
    }

    fn thick(long: f64) -> Reach {
        Reach {
            long,
            is_through: false,
        }
    }

    fn crack(radius: f64, x: f64) -> f64 {
        let from = x + radius / 2.0;
        (1.0 + radius / 2.0 / from) / from.sqrt()
    }

    fn bend_of(turn_fn: impl Fn(f64) -> f64, own: f64) -> Bend {
        Bend {
            turns: std::array::from_fn(|k| turn_fn(scale(k)).min(PI) as f32),
            own: own as f32,
            whole: own as f32,
        }
    }

    fn slot_bend(radius: f64) -> Bend {
        bend_of(
            move |s| {
                if s <= PI * radius / 2.0 {
                    s / radius
                } else {
                    PI - PI * PI * radius / (4.0 * s)
                }
            },
            0.0,
        )
    }

    fn make_skin(points: Vec<V3>, triangles: Vec<[u32; 3]>) -> Skin {
        let mut map = HashMap::new();
        for (t, c) in triangles.iter().enumerate() {
            for j in 0..3 {
                assert!(
                    map.insert((c[j], c[(j + 1) % 3]), t as u32).is_none(),
                    "duplicate directed edge"
                );
            }
        }
        let beside = triangles
            .iter()
            .map(|c| std::array::from_fn(|j| *map.get(&(c[(j + 1) % 3], c[j])).unwrap_or(&OPEN)))
            .collect();
        Skin {
            points,
            triangles,
            beside,
            turn: Turn::number(0),
        }
    }

    #[derive(Clone, Copy, PartialEq)]
    enum Cut {
        Plain,
        Middle,
        Stagger,
    }

    fn grid(n: usize, m: usize, closed: bool, cut: Cut, at: impl Fn(f64, f64) -> V3) -> Skin {
        let mut pts = Vec::new();
        let w = if closed { n } else { n + 1 };
        for j in 0..=m {
            for i in 0..w {
                let off = if cut == Cut::Stagger && j % 2 == 1 {
                    0.5
                } else {
                    0.0
                };
                pts.push(at(i as f64 + off, j as f64));
            }
        }
        let id = |i: usize, j: usize| (j * w + i % w) as u32;
        let mut tris = Vec::new();
        for j in 0..m {
            for i in 0..n {
                if !closed && i + 1 >= w {
                    continue;
                }
                let (a, b, c, d) = (id(i, j), id(i + 1, j), id(i + 1, j + 1), id(i, j + 1));
                match cut {
                    Cut::Middle => {
                        let q = [a, b, c, d].map(|k| pts[k as usize]);
                        let mid = (q[0] + q[1] + q[2] + q[3]) * 0.25;
                        let e = pts.len() as u32;
                        pts.push(mid);
                        tris.extend([[a, b, e], [b, c, e], [c, d, e], [d, a, e]]);
                    }
                    Cut::Stagger if j % 2 == 1 => tris.extend([[a, b, c], [a, c, d]]),
                    _ => tris.extend([[a, b, d], [b, c, d]]),
                }
            }
        }
        make_skin(pts, tris)
    }

    fn tilt_and_quantize(mut s: Skin, f32_round: bool) -> Skin {
        let (sa, ca) = feruscad_trig::sin_cos(0.4);
        let (sb, cb) = feruscad_trig::sin_cos(1.1);
        for p in &mut s.points {
            let p1 = v3(p.x * ca - p.y * sa, p.x * sa + p.y * ca, p.z);
            let p2 = v3(p1.x, p1.y * cb - p1.z * sb, p1.y * sb + p1.z * cb);
            let q = v3(p2.x + 61.3, p2.y - 40.7, p2.z + 22.9);
            *p = if f32_round {
                v3(q.x as f32 as f64, q.y as f32 as f64, q.z as f32 as f64)
            } else {
                q
            };
        }
        s
    }

    fn pulled(line: &[(f64, f64)], long: f64, m: usize, cut: Cut) -> Skin {
        let l = line.to_vec();
        grid(m, l.len() - 1, false, cut, move |i, j| {
            let q = l[(j as usize).min(l.len() - 1)];
            v3(i * long / m as f64, q.0, q.1)
        })
    }

    fn arc(r: f64, from: f64, to: f64, n: usize) -> Vec<(f64, f64)> {
        (0..=n)
            .map(|i| {
                let a = from + (to - from) * i as f64 / n as f64;
                let (s, c) = feruscad_trig::sin_cos(a);
                (r * s, -r * c)
            })
            .collect()
    }

    fn flats(mut v: Vec<(f64, f64)>, d0: (f64, f64), d1: (f64, f64)) -> Vec<(f64, f64)> {
        let a = v[0];
        v.insert(0, (a.0 - 5.0 * d0.0, a.1 - 5.0 * d0.1));
        let b = v[v.len() - 1];
        v.push((b.0 + 5.0 * d1.0, b.1 + 5.0 * d1.1));
        v
    }

    fn range_of(skin: &Skin, reach: Reach, evens: f64, pick: impl Fn(V3) -> bool) -> (f64, f64) {
        let rises = Rises::new(skin);
        let mut lo = f64::INFINITY;
        let mut hi = 0.0_f64;
        for t in 0..skin.triangles.len() as u32 {
            let p = skin.places(t);
            for j in 0..3u8 {
                let r = rises.at(t, j);
                if r == Rise::NONE {
                    continue;
                }
                let mid = (p[usize::from(j)] + p[(usize::from(j) + 1) % 3]) * 0.5;
                if pick(mid) {
                    let v = rises.times(r, reach, evens);
                    lo = lo.min(v);
                    hi = hi.max(v);
                }
            }
        }
        (lo, hi)
    }

    fn all_points(_: V3) -> bool {
        true
    }

    fn uv_ball(r: f64, n: usize, m: usize) -> Skin {
        let tau = 2.0 * PI;
        let mut pts = vec![v3(0.0, 0.0, -r)];
        for j in 1..=m {
            for i in 0..n {
                let a = -(i as f64) * tau / n as f64;
                let b = -PI / 2.0 + PI * j as f64 / (m + 1) as f64;
                let (sa, ca) = feruscad_trig::sin_cos(a);
                let (sb, cb) = feruscad_trig::sin_cos(b);
                pts.push(v3(r * cb * ca, r * cb * sa, r * sb));
            }
        }
        pts.push(v3(0.0, 0.0, r));
        let id = |i: usize, j: usize| (1 + (j - 1) * n + i % n) as u32;
        let top = (pts.len() - 1) as u32;
        let mut tris = Vec::new();
        for i in 0..n {
            tris.push([0, id(i + 1, 1), id(i, 1)]);
            tris.push([top, id(i, m), id(i + 1, m)]);
            for j in 1..m {
                tris.extend([
                    [id(i, j), id(i + 1, j), id(i + 1, j + 1)],
                    [id(i, j), id(i + 1, j + 1), id(i, j + 1)],
                ]);
            }
        }
        make_skin(pts, tris)
    }

    fn icosphere_ball(r: f64, levels: usize) -> Skin {
        let g = (1.0 + 5.0_f64.sqrt()) / 2.0;
        let mut ip: Vec<V3> = [
            (-1., g, 0.),
            (1., g, 0.),
            (-1., -g, 0.),
            (1., -g, 0.),
            (0., -1., g),
            (0., 1., g),
            (0., -1., -g),
            (0., 1., -g),
            (g, 0., -1.),
            (g, 0., 1.),
            (-g, 0., -1.),
            (-g, 0., 1.),
        ]
        .map(|(x, y, z)| unit_or_zero(v3(x, y, z)))
        .to_vec();
        let mut it: Vec<[u32; 3]> = vec![
            [0, 11, 5],
            [0, 5, 1],
            [0, 1, 7],
            [0, 7, 10],
            [0, 10, 11],
            [1, 5, 9],
            [5, 11, 4],
            [11, 10, 2],
            [10, 7, 6],
            [7, 1, 8],
            [3, 9, 4],
            [3, 4, 2],
            [3, 2, 6],
            [3, 6, 8],
            [3, 8, 9],
            [4, 9, 5],
            [2, 4, 11],
            [6, 2, 10],
            [8, 6, 7],
            [9, 8, 1],
        ];
        for _ in 0..levels {
            let mut mid_map = HashMap::new();
            let mut next = Vec::new();
            for c in &it {
                let e: [u32; 3] = std::array::from_fn(|j| {
                    let (a, b) = (c[j], c[(j + 1) % 3]);
                    *mid_map.entry((a.min(b), a.max(b))).or_insert_with(|| {
                        let q = unit_or_zero(ip[a as usize] + ip[b as usize]);
                        ip.push(q);
                        ip.len() as u32 - 1
                    })
                });
                next.extend([
                    [c[0], e[0], e[2]],
                    [e[0], c[1], e[1]],
                    [e[2], e[1], c[2]],
                    e,
                ]);
            }
            it = next;
        }
        for c in &mut it {
            c.swap(1, 2);
        }
        for q in &mut ip {
            *q = *q * r;
        }
        make_skin(ip, it)
    }

    #[test]
    fn shares_give_the_same_times() {
        for e in [EVENS, EVENS_ACROSS] {
            let w = Shares::new(e);
            for r in [0.01, 0.1, 1.0, 8.0] {
                for own in [0.0, 0.05, 0.6] {
                    let b = bend_of(|s| own + s / r, own);
                    let (x, y) = (w.times(&b), b.times(LONGEST, false, e));
                    assert!((x / y - 1.0).abs() < 1e-11, "{e} {r} {own}: {x} {y}");
                }
            }
        }
    }

    #[test]
    fn powers_lie_between_those_of_known_angles() {
        assert_eq!(power(0.0), 0.0);
        assert!((power(5.0) - 0.0526).abs() < 1e-12);
        assert!((power(10.0) - 0.1000).abs() < 1e-12);
        assert!((power(15.0) - 0.1427).abs() < 1e-12);
        assert!((power(12.5) - 0.5 * (0.1000 + 0.1427)).abs() < 1e-12);
        assert!((power(90.0) - 0.4555).abs() < 1e-12);
        assert_eq!(power(200.0), 0.5);
    }

    /// Model stays conservative and tight against Creager-Paris, Kirsch hole, and hollow-ball fields
    #[test]
    fn field_bounds_cover_crack_hole_and_ball() {
        for (evens, is_through) in [
            (EVENS, false),
            (EVENS, true),
            (EVENS_ACROSS, false),
            (EVENS_ACROSS, true),
        ] {
            let mut least = f64::INFINITY;
            let mut most = 0.0_f64;
            for i in 0..16 {
                let long = 0.41 * feruscad_trig::pow(3.99 / 0.41, i as f64 / 15.0);
                for j in 0..100 {
                    let r = 0.002 * feruscad_trig::pow(10.0, j as f64 / 24.0);
                    let fr = fitted(|x| crack(r, x), long);
                    let at = crack(0.0, evens);
                    let need = if is_through {
                        (crack(r, 0.0) / fr).min(at / (4.0 / long.sqrt()))
                    } else {
                        crack(r, 0.0).min(at) / fr
                    }
                    .max(1.0);
                    let got = slot_bend(r).times(long, is_through, evens);
                    let ratio = got / need;
                    least = least.min(ratio);
                    most = most.max(ratio);
                }
            }
            assert!(
                least >= 0.995 && most <= 1.20,
                "evens={evens} through={is_through}: least={least:.4} most={most:.4}"
            );
        }

        let hole = |x: f64| {
            let a = 1.0 / (1.0 + x);
            (2.0 + a * a + 3.0 * a * a * a * a) / 2.0
        };
        let ball = |x: f64| {
            let a = 1.0 / (1.0 + x);
            1.0 + 2.25 / 10.5 * a * a * a + 9.0 / 10.5 * a * a * a * a * a
        };
        for (name, field) in [
            ("hole", &hole as &dyn Fn(f64) -> f64),
            ("ball", &ball as &dyn Fn(f64) -> f64),
        ] {
            for ratio in [0.2, 0.5, 1.0, 2.0, 4.0, 8.0, 16.0] {
                let long = 3.0;
                let r = long / ratio;
                let need = field(0.0) / fitted(|x| field(x / r), long);
                let got = slot_bend(r).times(long, false, EVENS_ACROSS);
                assert!(
                    got >= need,
                    "{name} l/r={ratio}: got={got:.4} < need={need:.4}"
                );
            }
        }
    }

    /// Standard kernel holes, pockets, and shallow valleys classify accurately
    #[test]
    fn a_rounding_is_told_from_an_edge() {
        let from = block(v3(40.0, 40.0, 10.0), BoxPosition::Center(V3::default())).unwrap();
        let lie = Affine::shift(v3(0.0, 0.0, 5.0));
        let cut_skin = |tool: Solid| {
            let part = from.cut(&tool.moved(lie).unwrap()).unwrap();
            Skin::new(&part, Turn::number(0))
        };
        for radius in [1.0, 5.0] {
            let hole = cylinder(radius, 40.0, RoundOptions::default())
                .unwrap()
                .moved(Affine::shift(v3(0.0, 0.0, -20.0)))
                .unwrap();
            let skin = cut_skin(hole);
            let rises = Rises::new(&skin);
            let mut found = 0usize;
            for t in 0..skin.triangles.len() as u32 {
                for j in 0..3u8 {
                    let r = rises.at(t, j);
                    if r == Rise::NONE {
                        continue;
                    }
                    found += 1;
                    assert!(
                        !rises.is_edge(r, EVENS_ACROSS),
                        "hole r={radius} flagged as sharp edge"
                    );
                    let got_r = rises
                        .radius(r, Reach::LONGEST, EVENS_ACROSS)
                        .expect("smooth hole exposes radius");
                    assert!(
                        (got_r / radius - 1.0).abs() < 0.12,
                        "hole r={radius} measured as {got_r}"
                    );
                }
            }
            assert!(found > 20);
        }

        // walls of a pocket meet its floor and each other in real edges
        let pocket =
            cut_skin(block(v3(8.0, 8.0, 8.0), BoxPosition::Center(V3::default())).unwrap());
        let rises = Rises::new(&pocket);
        let mut edges = 0usize;
        for t in 0..pocket.triangles.len() as u32 {
            for j in 0..3u8 {
                let r = rises.at(t, j);
                if r != Rise::NONE {
                    edges += 1;
                    assert!(rises.is_edge(r, EVENS_ACROSS));
                }
            }
        }
        assert!(edges > 0);

        // a lone 10-degree valley has no neighboring curve facets, so it stays a crease
        let roof = block(
            v3(60.0, 60.0, 20.0),
            BoxPosition::Center(v3(0.0, 0.0, 10.0)),
        )
        .unwrap();
        let lean = |by: f64| roof.moved(Affine::turn_y(by)).unwrap();
        let valley = lean(5.0).intersect(&lean(-5.0)).unwrap();
        let cut = from.cut(&valley).unwrap();
        let skin = Skin::new(&cut, Turn::number(0));
        let rises = Rises::new(&skin);
        let mut seen = 0usize;
        for t in 0..skin.triangles.len() as u32 {
            for j in 0..3u8 {
                let r = rises.at(t, j);
                if r != Rise::NONE {
                    seen += 1;
                    assert!(rises.is_edge(r, EVENS_ACROSS));
                }
            }
        }
        assert!(seen > 0);
    }

    /// Multi-segment shallow concave chamfers stay creases (not smooth roundings)
    #[test]
    fn a_multi_segment_concave_chamfer_is_an_edge() {
        let d = |a: f64| {
            let (s, c) = feruscad_trig::sin_cos(a.to_radians());
            (c, s)
        };
        let mut v = vec![(0.0, 0.0)];
        for a in [-40.0, -20.0, 0.0, 20.0, 40.0] {
            let q = v[v.len() - 1];
            let w = d(a);
            v.push((q.0 + 2.5 * w.0, q.1 + 2.5 * w.1));
        }
        let skin = tilt_and_quantize(pulled(&v, 10.0, 3, Cut::Middle), true);
        let rises = Rises::new(&skin);
        let lone_20 = Bend {
            turns: [20.0_f64.to_radians() as f32; SCALES],
            own: 20.0_f64.to_radians() as f32,
            whole: 20.0_f64.to_radians() as f32,
        }
        .times(LONGEST, false, EVENS_ACROSS);
        let mut count = 0usize;
        for t in 0..skin.triangles.len() as u32 {
            for j in 0..3u8 {
                let r = rises.at(t, j);
                if r != Rise::NONE {
                    count += 1;
                    assert!(rises.is_edge(r, EVENS_ACROSS));
                    let val = rises.times(r, Reach::LONGEST, EVENS_ACROSS);
                    assert!(
                        val >= 0.99 * lone_20 && val <= 1.05 * lone_20,
                        "chamfer val={val:.3} lone={lone_20:.3}"
                    );
                }
            }
        }
        assert!(count > 0);
    }

    /// Bores agree across 8-deg, 0.1-deg, subdivided, staggered, and f32-quantized meshes
    #[test]
    fn bores_stay_consistent_across_meshes_and_precisions() {
        let tau = 2.0 * PI;
        for r in [0.2, 1.0, 5.0] {
            let want = slot_bend(r).times(LONGEST, false, EVENS_ACROSS);
            let mut results = Vec::new();
            for (name, n, m, cut, quant) in [
                ("8deg", 45usize, 3usize, Cut::Plain, false),
                ("8deg_f32", 45, 3, Cut::Plain, true),
                ("8deg_sub", 45, 3, Cut::Middle, true),
                ("0.1deg", 3600, 1, Cut::Plain, false),
                ("stagger", 45, 20, Cut::Stagger, true),
            ] {
                let s = tilt_and_quantize(
                    grid(n, m, true, cut, |i, j| {
                        let a = -i * tau / n as f64;
                        let (sa, ca) = feruscad_trig::sin_cos(a);
                        v3(r * ca, r * sa, j * 4.0 / m as f64)
                    }),
                    quant,
                );
                let (lo, hi) = range_of(&s, Reach::LONGEST, EVENS_ACROSS, all_points);
                let hi_cap = if name == "stagger" { 1.22 } else { 1.15 };
                assert!(
                    lo >= 0.95 * want && hi <= hi_cap * want,
                    "bore r={r} {name}: {lo:.3}..{hi:.3} vs want={want:.3}"
                );
                results.push((name, lo, hi));
            }
            let base_mid = 0.5 * (results[0].1 + results[0].2);
            for (name, lo, hi) in &results[1..4] {
                let mid = 0.5 * (lo + hi);
                assert!(
                    (mid / base_mid - 1.0).abs() < 0.04,
                    "bore r={r} {name} mid={mid:.3} vs base={base_mid:.3}"
                );
            }
        }
    }

    /// UV spheres (including skewed polar bands) and icospheres recover their true radius in both
    /// directions within 0.95..1.08x across r = 0.5, 2.0, and 5.0 mm
    #[test]
    fn spherical_cavities_match_bore_radius() {
        for r in [0.5, 2.0, 5.0] {
            let want_across = slot_bend(r).times(LONGEST, false, EVENS_ACROSS);
            let want_in = slot_bend(r).times(LONGEST, false, EVENS);

            for (n, m) in [(45usize, 22usize), (90, 22), (45, 60)] {
                let uv = tilt_and_quantize(uv_ball(r, n, m), true);
                let (uv_lo, uv_hi) = range_of(&uv, Reach::LONGEST, EVENS_ACROSS, all_points);
                let (uv_in_lo, uv_in_hi) = range_of(&uv, Reach::LONGEST, EVENS, all_points);
                assert!(
                    uv_lo >= 0.95 * want_across && uv_hi <= 1.08 * want_across,
                    "UV {n}x{m} r={r} across: {uv_lo:.3}..{uv_hi:.3} vs {want_across:.3}"
                );
                assert!(
                    uv_in_lo >= 0.95 * want_in && uv_in_hi <= 1.08 * want_in,
                    "UV {n}x{m} r={r} in-layer: {uv_in_lo:.3}..{uv_in_hi:.3} vs {want_in:.3}"
                );
            }

            for levels in [3usize, 4] {
                let ico = tilt_and_quantize(icosphere_ball(r, levels), true);
                let (ico_lo, ico_hi) = range_of(&ico, Reach::LONGEST, EVENS_ACROSS, all_points);
                let (ico_in_lo, ico_in_hi) = range_of(&ico, Reach::LONGEST, EVENS, all_points);
                assert!(
                    ico_lo >= 0.95 * want_across && ico_hi <= 1.08 * want_across,
                    "icosphere L{levels} r={r} across: {ico_lo:.3}..{ico_hi:.3} vs {want_across:.3}"
                );
                assert!(
                    ico_in_lo >= 0.95 * want_in && ico_in_hi <= 1.08 * want_in,
                    "icosphere L{levels} r={r} in-layer: {ico_in_lo:.3}..{ico_in_hi:.3} vs {want_in:.3}"
                );
            }
        }
    }

    /// Coarsely faceted r = 0.1 mm grooves keep their macro peak and stay tight against the smooth
    /// reference under subdivision and saddle-twisted annular triangulations
    #[test]
    fn coarse_and_twisted_grooves_keep_peak_under_subdivision() {
        let r = 0.1;
        let smooth = slot_bend(r).times(LONGEST, false, EVENS_ACROSS);
        let slit_cap = Bend {
            turns: [PI as f32; SCALES],
            own: PI as f32,
            whole: PI as f32,
        }
        .times(LONGEST, false, EVENS_ACROSS);

        for deg in [11.25_f64, 20.0, 36.0, 48.0] {
            let n = (180.0 / deg).round() as usize;
            let line = flats(arc(r, -PI / 2.0, PI / 2.0, n), (0.0, -1.0), (0.0, 1.0));
            let plain = tilt_and_quantize(pulled(&line, 6.0, 1, Cut::Plain), true);
            let sub = tilt_and_quantize(pulled(&line, 6.0, 7, Cut::Middle), true);
            let (_, plain_hi) = range_of(&plain, Reach::LONGEST, EVENS_ACROSS, all_points);
            let (_, sub_hi) = range_of(&sub, Reach::LONGEST, EVENS_ACROSS, all_points);
            assert!(
                plain_hi >= 0.99 * smooth && plain_hi <= slit_cap * 1.01,
                "slot {deg}deg: plain_hi={plain_hi:.3} smooth={smooth:.3} cap={slit_cap:.3}"
            );
            assert!(
                (plain_hi / sub_hi - 1.0).abs() < 0.02,
                "slot {deg}deg subdivision drift: plain={plain_hi:.3} sub={sub_hi:.3}"
            );
        }

        // saddle-twisted annular groove: 20 deg stays within 1.00..1.15x of the true smooth peak;
        // 36 deg keeps its subdivision consistency
        let tau = 2.0 * PI;
        for deg in [20.0_f64, 36.0] {
            let k = (180.0 / deg) as usize;
            let build = |cut| {
                tilt_and_quantize(
                    grid(90, k, true, cut, |i, j| {
                        let a = -i * tau / 90.0 + 0.02 * j;
                        let b = -PI / 2.0 + PI * j / k as f64;
                        let (sa, ca) = feruscad_trig::sin_cos(a);
                        let (sb, cb) = feruscad_trig::sin_cos(b);
                        let q = 5.0 + r * sb;
                        v3(q * ca, q * sa, -r * cb)
                    }),
                    true,
                )
            };
            let (_, plain_hi) =
                range_of(&build(Cut::Plain), Reach::LONGEST, EVENS_ACROSS, all_points);
            let (_, sub_hi) = range_of(
                &build(Cut::Middle),
                Reach::LONGEST,
                EVENS_ACROSS,
                all_points,
            );
            assert!(
                plain_hi >= smooth && sub_hi >= smooth,
                "twisted {deg}deg: plain={plain_hi:.3} sub={sub_hi:.3} smooth={smooth:.3}"
            );
            if deg <= 20.0 {
                assert!(
                    plain_hi <= 1.15 * smooth && sub_hi <= 1.15 * smooth,
                    "twisted 20deg over-reads: plain={plain_hi:.3} sub={sub_hi:.3} smooth={smooth:.3}"
                );
            } else {
                assert!(
                    (plain_hi / sub_hi - 1.0).abs() < 0.035,
                    "twisted {deg}deg subdivision drift: plain={plain_hi:.3} sub={sub_hi:.3}"
                );
            }
        }

        // kernel-cut r = 0.1 mm groove at 12-deg tolerance
        let bar = block(v3(40.0, 8.0, 4.0), BoxPosition::Center(v3(20.0, 4.0, 2.0))).unwrap();
        let options = RoundOptions {
            tolerance: Tolerance::new(0.01, 12.0).unwrap(),
            ..RoundOptions::default()
        };
        let pin = cylinder(0.1, 10.0, options).unwrap();
        let middle = 0.5 * (pin.bounds().low.z + pin.bounds().high.z);
        let lie = Affine::shift(v3(0.0, 0.0, -middle))
            .then(Affine::turn_x(90.0))
            .then(Affine::shift(v3(18.0, 4.0, 2.1)));
        let above = block(v3(0.2, 10.0, 2.9), BoxPosition::Center(v3(18.0, 4.0, 3.55))).unwrap();
        let part = bar
            .cut(&above.union(&pin.moved(lie).unwrap()).unwrap())
            .unwrap();
        let skin = Skin::new(&part, Turn::number(0));
        let (_, peak) = range_of(&skin, Reach::LONGEST, EVENS_ACROSS, all_points);
        assert!(
            peak >= 0.98 * smooth,
            "kernel groove peak={peak:.3} vs {smooth:.3}"
        );
    }

    /// Single-precision tilted flat faces adjacent to smooth fillets stay completely free of bends
    #[test]
    fn f32_flat_face_beside_fillet_has_zero_inner_bends() {
        for r in [0.2, 1.0] {
            let mut v = flats(arc(r, 0.0, PI / 2.0, 11), (1.0, 0.0), (0.0, 1.0));
            let far = v[0];
            for i in 1..40 {
                v.insert(i, (far.0 + (5.0 - r * 0.001) * i as f64 / 40.0, far.1));
            }
            let skin = tilt_and_quantize(pulled(&v, 20.0, 60, Cut::Middle), true);
            let facets = Facets::new(&skin);
            let rises = Rises::new(&skin);
            let mut inner = 0usize;
            let mut bent = 0usize;
            for (t, neighbors) in skin.beside.iter().enumerate() {
                if t / (60 * 4) < 39 {
                    for (j, &u) in neighbors.iter().enumerate() {
                        if u != OPEN && (u as usize) / (60 * 4) < 39 {
                            inner += 1;
                            if rises.at(t as u32, j as u8) != Rise::NONE {
                                bent += 1;
                            }
                        }
                    }
                }
            }
            assert!(inner > 10_000);
            assert_eq!(bent, 0, "fillet r={r} leaked bends onto f32 flat face");
            assert_eq!(
                facets.out.len(),
                13,
                "fillet r={r} split flat face into {} facets",
                facets.out.len()
            );
        }
    }

    /// Tapered bores keep their tight narrow-end radius even with shallow creases at both ends
    #[test]
    fn tapered_bore_keeps_narrow_and_wide_end_radii() {
        let tau = 2.0 * PI;
        let cos_slope = 5.0 / (5.0_f64 * 5.0 + 2.8 * 2.8).sqrt();
        let narrow_r = 0.2 / cos_slope;
        let want_narrow = slot_bend(narrow_r).times(LONGEST, false, EVENS_ACROSS);
        let cone1 = tilt_and_quantize(
            grid(45, 1, true, Cut::Plain, |i, j| {
                let a = -i * tau / 45.0;
                let (sa, ca) = feruscad_trig::sin_cos(a);
                let r = 0.2 + 2.8 * j;
                v3(r * ca, r * sa, 5.0 * j)
            }),
            true,
        );
        let (lo, _) = range_of(&cone1, Reach::LONGEST, EVENS_ACROSS, all_points);
        assert!(
            lo >= 0.95 * want_narrow,
            "narrow cone end lo={lo:.3} < want={want_narrow:.3}"
        );

        let profile = [(2.0_f64, 0.0), (2.0, 4.0), (0.4, 15.4), (0.2, 16.1)];
        let stepped = grid(45, profile.len() - 1, true, Cut::Plain, |i, j| {
            let a = -i * tau / 45.0;
            let (sa, ca) = feruscad_trig::sin_cos(a);
            let (r, z) = profile[j as usize];
            v3(r * ca, r * sa, z)
        });
        let want_04 = slot_bend(0.4 / feruscad_trig::cos(8.0_f64.to_radians())).times(
            LONGEST,
            false,
            EVENS_ACROSS,
        );
        let (_, taper_hi) = range_of(&stepped, Reach::LONGEST, EVENS_ACROSS, |p| {
            p.z > 4.1 && p.z < 15.3
        });
        assert!(
            taper_hi >= 0.95 * want_04,
            "stepped taper narrow end hi={taper_hi:.3} < want={want_04:.3}"
        );

        let cone20 = grid(45, 20, true, Cut::Plain, |i, j| {
            let a = -i * tau / 45.0;
            let (sa, ca) = feruscad_trig::sin_cos(a);
            let r = 0.2 + 2.8 * j / 20.0;
            v3(r * ca, r * sa, 0.25 * j)
        });
        let want_wide = slot_bend(3.0).times(LONGEST, false, EVENS_ACROSS);
        let (wide_lo, wide_hi) = range_of(&cone20, Reach::LONGEST, EVENS_ACROSS, |p| p.z > 4.8);
        assert!(
            wide_lo >= 0.93 * want_wide && wide_hi <= 1.07 * want_wide,
            "wide cone end {wide_lo:.3}..{wide_hi:.3} vs want={want_wide:.3}"
        );
    }

    /// Sharp 2.6 mm slots match a lone 90-deg corner, and 0.005 mm slits reach the crack value
    #[test]
    fn sharp_slot_and_hair_thin_slit_bounds() {
        let corner = |w: f64| vec![(0.0, 5.0), (0.0, 0.0), (w, 0.0), (w, 5.0)];
        let l_skin = tilt_and_quantize(
            pulled(&[(0.0, 5.0), (0.0, 0.0), (5.0, 0.0)], 8.0, 5, Cut::Plain),
            true,
        );
        let (_, l_hi) = range_of(&l_skin, Reach::LONGEST, EVENS_ACROSS, all_points);

        let slot_skin = tilt_and_quantize(pulled(&corner(2.6), 8.0, 5, Cut::Middle), true);
        let (slot_lo, slot_hi) = range_of(&slot_skin, Reach::LONGEST, EVENS_ACROSS, all_points);
        assert!(
            (slot_lo / l_hi - 1.0).abs() < 0.03 && (slot_hi / l_hi - 1.0).abs() < 0.03,
            "2.6 mm slot {slot_lo:.3}..{slot_hi:.3} vs L-corner {l_hi:.3}"
        );

        let slit_skin = tilt_and_quantize(pulled(&corner(0.005), 8.0, 5, Cut::Middle), false);
        let (slit_lo, _) = range_of(&slit_skin, Reach::LONGEST, EVENS_ACROSS, all_points);
        assert!(slit_lo >= 10.0, "0.005 mm slit lo={slit_lo:.3} < 10.0");
    }

    /// Large many-sided pocket floors stay flat and keep tree lookups logarithmic per walk
    #[test]
    fn large_pocket_floor_scales_logarithmically() {
        let n = 4096usize;
        let tau = 2.0 * PI;
        let r = n as f64 * 0.01 / tau;
        let mut pts = Vec::with_capacity(2 * n);
        for i in 0..n {
            let (s, c) = feruscad_trig::sin_cos(i as f64 * tau / n as f64);
            pts.push(v3(r * c, r * s, 0.0));
        }
        for i in 0..n {
            let q = pts[i];
            pts.push(v3(q.x, q.y, 6.0));
        }
        let mut tris = Vec::with_capacity(3 * n);
        for i in 0..n {
            let (a, b) = (i as u32, ((i + 1) % n) as u32);
            let k = n as u32;
            tris.push([b, a, a + k]);
            tris.push([b, a + k, b + k]);
        }
        for i in 1..n - 1 {
            tris.push([0, i as u32, i as u32 + 1]);
        }
        let skin = tilt_and_quantize(make_skin(pts, tris), true);
        let mut stats = WalkStats::default();
        let _rises = compute_rises(&skin, &mut stats);
        assert!(
            stats.walks > 50_000,
            "unexpectedly few walks: {}",
            stats.walks
        );
        let looks_per_walk = stats.looked as f64 / stats.walks as f64;
        assert!(
            looks_per_walk < 80.0,
            "4096-sided pocket looked {looks_per_walk:.1} nodes/walk over {} walks (expected logarithmic)",
            stats.walks
        );
    }

    /// Combining two rises keeps independent in-layer and across-layer winners and composes with Held
    #[test]
    fn rise_or_keeps_both_evening_winners_and_held() {
        let mut rises = Rises {
            sides: Vec::new(),
            bends: Vec::new(),
            scores: Vec::new(),
        };
        let curve_r2 = slot_bend(2.0);
        let sharp_90 = Bend {
            turns: [90.0_f64.to_radians() as f32; SCALES],
            own: 90.0_f64.to_radians() as f32,
            whole: 90.0_f64.to_radians() as f32,
        };
        assert!(curve_r2.times(LONGEST, false, EVENS) > sharp_90.times(LONGEST, false, EVENS));
        assert!(
            sharp_90.times(LONGEST, false, EVENS_ACROSS)
                > curve_r2.times(LONGEST, false, EVENS_ACROSS)
        );

        rises.scores.push([
            curve_r2.times(LONGEST, false, EVENS),
            curve_r2.times(LONGEST, false, EVENS_ACROSS),
        ]);
        rises.bends.push(curve_r2);
        rises.scores.push([
            sharp_90.times(LONGEST, false, EVENS),
            sharp_90.times(LONGEST, false, EVENS_ACROSS),
        ]);
        rises.bends.push(sharp_90);

        let a = Rise {
            bends: [0, 0],
            held: false,
        };
        let b = Rise {
            bends: [1, 1],
            held: true,
        };
        let both = rises.or(a, b);
        assert_eq!(both.bends, [0, 1]);
        assert!(both.held);
        assert_eq!(
            rises.times(both, thick(LONGEST), EVENS),
            curve_r2
                .times(LONGEST, false, EVENS)
                .max(held_times(LONGEST))
        );
        assert_eq!(
            rises.times(both, thick(LONGEST), EVENS_ACROSS),
            sharp_90.times(LONGEST, false, EVENS_ACROSS)
        );
        assert!(!rises.is_edge(both, EVENS));
        assert!(rises.is_edge(both, EVENS_ACROSS));
    }

    /// Narrow elliptical holes, shallow grooves near part edges, filleted ribs, and shallow kinks
    /// inside gentle fillets keep their peak
    #[test]
    fn elliptical_slots_and_near_edge_grooves_keep_their_peak() {
        let tau = 2.0 * PI;
        for (a, ratio, need, ns) in [
            (3.0_f64, 4.0_f64, 3.48, &[72usize, 180, 360][..]),
            (1.0, 4.0, 5.27, &[72, 180, 360][..]),
            (3.0, 8.0, 6.51, &[72, 180, 240, 360, 720][..]),
            (3.0, 10.0, 8.05, &[180, 240, 360, 720][..]),
            (3.0, 12.0, 9.55, &[180, 240, 360, 720][..]),
            (4.0, 14.0, 9.78, &[180, 240, 360, 720][..]),
        ] {
            let b = a / ratio;
            for &n in ns {
                let s = tilt_and_quantize(
                    grid(n, 2, true, Cut::Plain, |i, j| {
                        let t = -i * tau / n as f64;
                        let (st, ct) = feruscad_trig::sin_cos(t);
                        v3(a * ct, b * st, j * 2.0)
                    }),
                    false,
                );
                let (_, hi) = range_of(&s, Reach::LONGEST, EVENS_ACROSS, all_points);
                assert!(
                    hi >= need,
                    "ellipse a={a} {ratio}:1 n={n}: hi={hi:.3} < need={need:.3}"
                );
            }
        }

        // a real 5 deg kink inside a gentle 2 mm or 5 mm fillet must not be smoothed away
        for radius in [2.0_f64, 5.0] {
            for step_deg in [1.5_f64, 4.0] {
                let step = step_deg.to_radians();
                let h = radius * step;
                let mut side = Vec::new();
                let mut d = 0.0;
                let mut tot = 0.0;
                while tot < PI / 4.0 {
                    d += h;
                    side.push((d, step));
                    tot += step;
                }
                let smooth_only = square(step, [&side, &side]);
                let kinked = square(step + 5.0_f64.to_radians(), [&side, &side]);
                let smooth_peak = smooth_only[1].times(LONGEST, false, EVENS_ACROSS);
                let kink_peak = kinked[1].times(LONGEST, false, EVENS_ACROSS);
                assert!(
                    kinked[1].own > 0.0 && kink_peak > 1.15 * smooth_peak,
                    "5 deg kink in r={radius} step={step_deg}deg: own={} kink={kink_peak:.3} vs smooth={smooth_peak:.3}",
                    kinked[1].own.to_degrees()
                );
            }
        }

        // shallow r = 0.1 mm, 0.08 mm deep groove on a 40x8x4 bar at x = 3..14 mm from the end
        let bar = block(v3(40.0, 8.0, 4.0), BoxPosition::Center(v3(20.0, 4.0, 2.0))).unwrap();
        let pin = cylinder(0.1, 10.0, RoundOptions::default()).unwrap();
        let middle = 0.5 * (pin.bounds().low.z + pin.bounds().high.z);
        let groove_peak = |x: f64| {
            let lie = Affine::shift(v3(0.0, 0.0, -middle))
                .then(Affine::turn_x(90.0))
                .then(Affine::shift(v3(x, 4.0, 4.02)));
            let cut = bar.cut(&pin.moved(lie).unwrap()).unwrap();
            let skin = Skin::new(&cut, Turn::number(0));
            let (_, hi) = range_of(&skin, Reach::LONGEST, EVENS_ACROSS, all_points);
            hi
        };
        let far = groove_peak(14.0);
        assert!(far > 4.0, "far groove peak too low: {far:.3}");
        for x in [3.0, 5.0, 8.0, 10.0, 12.0] {
            let peak = groove_peak(x);
            assert!(
                peak >= 0.95 * far,
                "shallow groove at x={x}: peak={peak:.3} vs far={far:.3}"
            );
        }

        // filleted rib (3 mm high, 2 mm wide, r = 0.5 mm root fillet) keeps its fillet rise
        let r = 0.5_f64;
        let mut prof = vec![(-6.0, 0.0), (-1.0 - r, 0.0)];
        for i in 1..=11 {
            let ang = -PI / 2.0 + (PI / 2.0) * i as f64 / 11.0;
            let (s, c) = feruscad_trig::sin_cos(ang);
            prof.push((-1.0 - r + r * c, r + r * s));
        }
        prof.push((-1.0, 3.0));
        prof.push((1.0, 3.0));
        for i in 0..=11 {
            let ang = PI - (PI / 2.0) * i as f64 / 11.0;
            let (s, c) = feruscad_trig::sin_cos(ang);
            prof.push((1.0 + r + r * c, r + r * s));
        }
        prof.push((6.0, 0.0));
        let rib = tilt_and_quantize(pulled(&prof, 8.0, 3, Cut::Plain), true);
        let (_, rib_hi) = range_of(&rib, Reach::LONGEST, EVENS_ACROSS, all_points);
        let want_rib = slot_bend(r).times(LONGEST, false, EVENS_ACROSS);
        assert!(
            rib_hi >= 0.90 * want_rib,
            "filleted rib r={r}: hi={rib_hi:.3} vs {want_rib:.3}"
        );
    }

    /// Shallow valleys on gently curved flanks never drop below flat flanks or exact turning, and
    /// small 2..12 deg tangent kinks on 1.5..8 deg curved meshes keep their kink rise
    #[test]
    fn curved_flank_valleys_and_small_kinks_keep_peak() {
        let build_valley = |r: f64, deg: f64, n: usize, flank_r: f64, chord: f64| {
            let total_rad = deg.to_radians();
            let arc_len = r * total_rad;
            let half_a = 0.5 * arc_len;
            let h = arc_len / n as f64;
            let t_arc = total_rad / n as f64;
            let k_flank = if flank_r.is_finite() {
                1.0 / flank_r
            } else {
                0.0
            };
            let sag = if k_flank > 0.0 {
                2.0 * feruscad_trig::acos(1.0 - 0.02 / flank_r) * flank_r
            } else {
                99.0
            };
            let m = if k_flank > 0.0 {
                (12.0 / chord.min(sag)).ceil() as usize
            } else {
                1
            };
            let hf = 12.0 / m as f64;
            let tf = k_flank * hf;

            // build 1D crossings at the middle of the valley (halfway along the arc)
            let mut left = Vec::new();
            let mut right = Vec::new();
            let mut own = 0.0;
            for i in 0..=n {
                let s = i as f64 * h - half_a;
                let t = if i == 0 || i == n {
                    0.5 * (t_arc + tf)
                } else {
                    t_arc
                };
                if s.abs() < 1e-12 {
                    own = t;
                } else if s < 0.0 {
                    left.push((-s, t));
                } else {
                    right.push((s, t));
                }
            }
            for i in 1..=m {
                let d = half_a + i as f64 * hf;
                if tf > 0.0 {
                    left.push((d, tf));
                    right.push((d, tf));
                }
            }
            left.sort_by(|a, b| a.0.total_cmp(&b.0));
            right.sort_by(|a, b| a.0.total_cmp(&b.0));
            let b = if own > 0.0 {
                square(own, [&left, &right])
            } else {
                // even n has midpoint inside a chord; evaluate at vertex just beside midpoint
                let d0 = left[0].0;
                let mut l2 = Vec::new();
                let mut r2 = Vec::new();
                let own_v = left[0].1;
                for &(d, t) in &left[1..] {
                    l2.push((d - d0, t));
                }
                for &(d, t) in &right {
                    r2.push((d + d0, t));
                }
                square(own_v, [&l2, &r2])
            };
            let exact = bend_of(
                |s| {
                    let in_arc = s.min(half_a);
                    let a_turn = (2.0 / r) * (in_arc - in_arc * in_arc / (2.0 * s));
                    let f_turn = if s > half_a {
                        (2.0 * k_flank) * ((s - half_a) - (s * s - half_a * half_a) / (2.0 * s))
                    } else {
                        0.0
                    };
                    a_turn + f_turn
                },
                0.0,
            );
            (
                b[1].times(LONGEST, false, EVENS_ACROSS),
                b[0].times(LONGEST, false, EVENS),
                exact.times(LONGEST, false, EVENS_ACROSS),
                exact.times(LONGEST, false, EVENS),
            )
        };

        for r in [0.02_f64, 0.05, 0.1, 0.3] {
            for deg in [6.0_f64, 14.0, 30.0] {
                let arc_len = r * deg.to_radians();
                if arc_len <= 0.0025 {
                    continue;
                }
                let n = ((deg / 2.0).round() as usize).max(3) | 1;
                let (flat_ac, flat_in, _, _) = build_valley(r, deg, n, f64::INFINITY, 0.3);
                for flank_r in [50.0, 100.0, 200.0] {
                    for chord in [0.05, 0.3, 2.0, 9.0] {
                        let (got_ac, got_in, want_ac, want_in) =
                            build_valley(r, deg, n, flank_r, chord);
                        assert!(
                            got_ac >= 0.95 * want_ac && got_in >= 0.95 * want_in,
                            "valley r={r} {deg}deg R={flank_r} chord={chord}: ac={got_ac:.3}/{want_ac:.3} in={got_in:.3}/{want_in:.3}"
                        );
                        assert!(
                            got_ac >= 0.95 * flat_ac && got_in >= 0.95 * flat_in,
                            "curved flank fell below flat r={r} {deg}deg R={flank_r} chord={chord}: ac={got_ac:.3}/{flat_ac:.3}"
                        );
                    }
                }
            }
        }

        // 2..12 deg tangent kinks on 1.5..8 deg smooth meshes (equal and unequal flank radii)
        for kink_deg in [2.0_f64, 3.0, 4.0, 6.0, 12.0] {
            for step_deg in [1.5_f64, 4.0, 6.0, 8.0] {
                for (r_a, r_b) in [(2.0_f64, 2.0_f64), (5.0, 5.0), (20.0, 20.0), (2.0, 10.0)] {
                    let step = step_deg.to_radians();
                    let kink = kink_deg.to_radians();
                    let make_side = |rad: f64| {
                        let h = rad * step;
                        let mut v = Vec::new();
                        let mut d = 0.0;
                        let mut tot = 0.0;
                        while tot < PI / 3.0 && d < scale(0) {
                            d += h;
                            v.push((d, step));
                            tot += step;
                        }
                        v
                    };
                    let sa = make_side(r_a);
                    let sb = make_side(r_b);
                    let own = kink + step;
                    let got = square(own, [&sa, &sb])[1].times(LONGEST, false, EVENS_ACROSS);
                    let exact = bend_of(
                        |s| {
                            let lim_a = s.min(r_a * PI / 3.0);
                            let lim_b = s.min(r_b * PI / 3.0);
                            kink + (lim_a - lim_a * lim_a / (2.0 * s)) / r_a
                                + (lim_b - lim_b * lim_b / (2.0 * s)) / r_b
                        },
                        kink,
                    )
                    .times(LONGEST, false, EVENS_ACROSS);
                    assert!(
                        got >= 0.99 * exact,
                        "kink {kink_deg}deg step={step_deg}deg r=({r_a},{r_b}): got={got:.3} < exact={exact:.3}"
                    );
                }
            }
        }
    }

    /// A walk aimed directly at a mesh vertex recovers the same total turn as one shifted beside it
    #[test]
    fn walk_aimed_at_vertex_recovers_full_turn() {
        let s = uv_ball(2.0, 45, 22);
        let f = Facets::new(&s);
        let r = Rims::new(&s, &f);
        let edges = edges_of(&s, &f);
        // find a walk whose unshifted ray hits a mesh vertex (Walked::Lost) and confirm `walk`
        // recovers the full turning via shifted retry
        let mut tested = 0usize;
        for e in &edges {
            let ia = unit_or_zero(f.out[e.fa as usize].cross(e.along));
            let mid = (e.a + e.b) * 0.5;
            let len = (e.b - e.a).len();
            for degrees in [0.0_f64, 22.5, -22.5, 45.0, -45.0] {
                let (sin, cos) = feruscad_trig::sin_cos(degrees.to_radians());
                let way = ia * cos + e.along * sin;
                if let Walked::Lost(_) = walk_once(&f, &r, e.fa, mid, way, &mut 0) {
                    let recovered = walk(
                        &f,
                        &r,
                        WalkStart {
                            facet: e.fa,
                            at: mid,
                            way,
                            side: e.along,
                            long: len,
                        },
                        &mut WalkStats::default(),
                    );
                    let beside = walk(
                        &f,
                        &r,
                        WalkStart {
                            facet: e.fa,
                            at: mid + e.along * (0.01 * len),
                            way,
                            side: e.along,
                            long: len,
                        },
                        &mut WalkStats::default(),
                    );
                    let sum_a: f64 = recovered.as_slice().iter().map(|x| x.1).sum();
                    let sum_b: f64 = beside.as_slice().iter().map(|x| x.1).sum();
                    assert!(
                        sum_a > 1.0 && (sum_a / sum_b - 1.0).abs() < 0.05,
                        "vertex walk lost turning: recovered={sum_a:.3} beside={sum_b:.3}"
                    );
                    tested += 1;
                    if tested >= 5 {
                        return;
                    }
                }
            }
        }
        assert!(
            tested > 0,
            "expected at least one vertex-hitting walk on UV sphere"
        );
    }

    /// A finely tessellated sphere completes walks cleanly without dropping turns or overshooting
    #[test]
    fn fine_sphere_walks_stay_within_step_cap() {
        let s = uv_ball(5.0, 180, 180);
        assert!(s.triangles.len() > 60_000);
        let f = Facets::new(&s);
        let r = Rims::new(&s, &f);
        let edges = edges_of(&s, &f);
        let mut checked = 0usize;
        for e in edges.iter().step_by(97) {
            let ia = unit_or_zero(f.out[e.fa as usize].cross(e.along));
            let w = walk(
                &f,
                &r,
                WalkStart {
                    facet: e.fa,
                    at: (e.a + e.b) * 0.5,
                    way: ia,
                    side: e.along,
                    long: (e.b - e.a).len(),
                },
                &mut WalkStats::default(),
            );
            let slice = w.as_slice();
            assert!(!slice.is_empty(), "sphere walk returned no crossings");
            let total_turn: f64 = slice.iter().map(|x| x.1).sum();
            let farthest = slice.last().map_or(0.0, |x| x.0);
            assert!(
                farthest >= scale(0) - 0.25 || total_turn >= 0.9 * PI,
                "fine sphere walk stopped early at d={farthest:.3}, turn={:.1}deg",
                total_turn.to_degrees()
            );
            checked += 1;
        }
        assert!(checked > 100);
        let want_ac = slot_bend(5.0).times(LONGEST, false, EVENS_ACROSS);
        let (lo, hi) = range_of(&s, Reach::LONGEST, EVENS_ACROSS, all_points);
        assert!(
            lo >= 0.95 * want_ac && hi <= 1.08 * want_ac,
            "65k-tri r=5 sphere: {:.3}..{:.3} of exact",
            lo / want_ac,
            hi / want_ac
        );
    }

    /// Shallow circumferential creases around a bore keep their Williams stress peak and are not
    /// replaced by slanted walks with lower `times()`
    #[test]
    fn shallow_crease_around_bore_keeps_williams_peak() {
        let tau = 2.0 * PI;
        for (r, deg, long) in [
            (2.0_f64, 20.0_f64, 1.0_f64),
            (2.0, 20.0, 2.0),
            (2.0, 20.0, 3.99),
            (1.0, 25.0, 1.0),
            (1.5, 22.0, 2.0),
        ] {
            let half = 0.5 * deg.to_radians();
            let (s, c) = feruscad_trig::sin_cos(half);
            let h = 4.0;
            let profile = [(r, -h * c), (r + h * s, 0.0), (r, h * c)];
            let skin = tilt_and_quantize(
                grid(48, 2, true, Cut::Plain, |i, j| {
                    let a = -i * tau / 48.0;
                    let (sa, ca) = feruscad_trig::sin_cos(a);
                    let (rad, z) = profile[j as usize];
                    v3(rad * ca, rad * sa, z)
                }),
                true,
            );
            let p = power(deg);
            let need = beside(p, long, EVENS_ACROSS);
            let (_, hi) = range_of(&skin, thick(long), EVENS_ACROSS, all_points);
            assert!(
                hi >= need,
                "bore r={r} crease {deg}deg L={long}: hi={hi:.3} < Williams {need:.3}"
            );
        }
    }

    /// Staggered single-band tapered cones (both open and capped) keep their narrow-end radius
    #[test]
    fn staggered_cones_keep_narrow_end_radius() {
        let tau = 2.0 * PI;
        for (r0, r1, h, n) in [
            (0.5_f64, 1.6_f64, 1.0_f64, 45usize),
            (1.0, 3.2, 1.6, 45),
            (1.6, 5.0, 3.0, 45),
            (1.0, 2.0, 0.8, 90),
            (0.8, 3.2, 1.2, 60),
            (0.5, 5.0, 4.0, 45),
        ] {
            let cos_slope = h / (h * h + (r1 - r0) * (r1 - r0)).sqrt();
            let want = slot_bend(r0 / cos_slope).times(LONGEST, false, EVENS_ACROSS);
            let make = |cut: Cut| {
                tilt_and_quantize(
                    grid(n, 1, true, cut, |i, j| {
                        let a = -i * tau / n as f64;
                        let (sa, ca) = feruscad_trig::sin_cos(a);
                        let r = r0 + (r1 - r0) * j;
                        v3(r * ca, r * sa, h * j)
                    }),
                    true,
                )
            };
            let (_, plain_hi) =
                range_of(&make(Cut::Plain), Reach::LONGEST, EVENS_ACROSS, all_points);
            let (_, hi) = range_of(
                &make(Cut::Stagger),
                Reach::LONGEST,
                EVENS_ACROSS,
                all_points,
            );
            assert!(
                hi >= 0.97 * plain_hi && hi >= 0.94 * want && hi <= 1.35 * want,
                "staggered cone {r0}->{r1} h={h} n={n}: hi={hi:.3} vs plain={plain_hi:.3} want={want:.3}"
            );
        }

        // closed watertight block cut by a staggered tapered cone (outward rim edges, not OPEN)
        let n = 45usize;
        let (r0, r1, h, outer) = (1.0_f64, 3.2_f64, 1.6_f64, 8.0_f64);
        let mut pts = Vec::with_capacity(4 * n);
        for (r, z) in [(r0, 0.0), (r1, h), (outer, 0.0), (outer, h)] {
            for i in 0..n {
                let off = if (r - r1).abs() < 1e-9 { 0.5 } else { 0.0 };
                let a = -(i as f64 + off) * tau / n as f64;
                let (sa, ca) = feruscad_trig::sin_cos(a);
                pts.push(v3(r * ca, r * sa, z));
            }
        }
        let mut tris = Vec::with_capacity(8 * n);
        for i in 0..n {
            let j = (i + 1) % n;
            let (a0, a1) = (i as u32, j as u32);
            let (b0, b1) = ((n + i) as u32, (n + j) as u32);
            let (c0, c1) = ((2 * n + i) as u32, (2 * n + j) as u32);
            let (d0, d1) = ((3 * n + i) as u32, (3 * n + j) as u32);
            // inner staggered cone (outward from solid, pointing toward axis: (-X, 0, +Z))
            tris.push([a0, a1, b0]);
            tris.push([b0, a1, b1]);
            // outer wall (+X)
            tris.push([c1, c0, d0]);
            tris.push([c1, d0, d1]);
            // bottom cap (-Z) and top cap (+Z), meeting the cone at outward edges
            tris.push([a1, a0, c0]);
            tris.push([a1, c0, c1]);
            tris.push([b0, b1, d0]);
            tris.push([b1, d1, d0]);
        }
        let closed = tilt_and_quantize(make_skin(pts, tris), true);
        let cos_slope = h / (h * h + (r1 - r0) * (r1 - r0)).sqrt();
        let want = slot_bend(r0 / cos_slope).times(LONGEST, false, EVENS_ACROSS);
        let (_, hi) = range_of(&closed, Reach::LONGEST, EVENS_ACROSS, all_points);
        assert!(
            hi >= 0.95 * want && hi <= 1.35 * want,
            "capped staggered cone: hi={hi:.3} vs want={want:.3} ({:.3}x)",
            hi / want
        );
    }
}
