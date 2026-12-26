//! The material between two walls, over all heights that both have

use crate::ids::Triangle;
use crate::vector::V2;

use super::sides::{Sides, Wall};
use super::{SAME, ThinOrigin, ThinStart};

/// How far inside a thin height span a start is clamped so a level cut has positive area, in mm
const INSET: f64 = 0.02;

/// The lowest height is known this well, in mm
const EXACT: f64 = 1e-7;

/// Two walls that part by many mm for each mm of height are this far apart at most where they pass
/// each other, as that height is only known to [`EXACT`]
const PASSING: f64 = 1e-3;

/// Of the heights that are left, each step of the search keeps this share
const GOLDEN: f64 = 0.618_033_988_749_894_9;

/// Cone blocking cosine threshold matching `WidthEdge::blocks`
const CONE_LIMIT: f64 = 0.065;

/// Thin material between two walls
#[derive(Clone, Copy, Debug)]
pub(super) struct Between {
    pair: Pair,
    /// The heights that both have, as far as there is material between them
    pub(super) heights: [f64; 2],
    /// The least distance between them
    pub(super) least: f64,
    /// A height where that least distance is reached
    pub(super) lowest: f64,
    /// Whether these are two faces meeting along a shared rising edge
    shared_edge: bool,
}

/// An opposing face or an inward corner across from a face
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Pair(pub(super) Triangle, pub(super) Wall);

impl Pair {
    fn walls(self) -> [Wall; 2] {
        [Wall::Face(self.0), self.1]
    }

    fn origin(self, sides: &Sides<'_>) -> ThinOrigin {
        match self.1 {
            Wall::Face(b) => ThinOrigin::Faces([self.0, b]),
            Wall::Corner(h) => {
                let a = h.triangle();
                let b = sides.solid.pair()[h].triangle();
                ThinOrigin::CornerFace {
                    corner: [a.min(b), a.max(b)],
                    face: self.0,
                }
            }
        }
    }
}

/// Identifies the shared vertex `v` and far ends `(pa, pb)` of two slices meeting at a rising edge
fn shared_wedge_at(sides: &Sides<'_>, walls: [Wall; 2], height: f64) -> (V2, V2, V2) {
    let [a, b] = walls.map(|w| sides.slice(w, height));
    let mut best = (f64::INFINITY, 0usize, 0usize);
    for (i, &pa) in a.iter().enumerate() {
        for (j, &pb) in b.iter().enumerate() {
            let d = pa.distance_to(pb);
            if d < best.0 {
                best = (d, i, j);
            }
        }
    }
    let v = (a[best.1] + b[best.2]) * 0.5;
    (v, a[1 - best.1], b[1 - best.2])
}

impl Between {
    /// The material between two walls, if it is thinner than `below` at some height
    pub(super) fn of(sides: &Sides<'_>, pair: Pair, below: f64) -> Option<Self> {
        let walls = pair.walls();
        if let [Wall::Face(a), Wall::Face(b)] = walls {
            if sides.is_floor(a, b) {
                return None;
            }
            if sides.share_rising_edge(a, b) {
                let [one, two] = walls.map(|w| sides.heights(w));
                let heights = [one[0].max(two[0]), one[1].min(two[1])];
                if heights[0] >= heights[1] {
                    return None;
                }
                let mid = 0.5 * (heights[0] + heights[1]);
                let (v, pa, pb) = shared_wedge_at(sides, walls, mid);
                let [out, other] = walls.map(|w| sides.way_out(w));
                if pa.distance_to(v) <= SAME || pb.distance_to(v) <= SAME {
                    return None;
                }
                // solid material lies inside the wedge only when each face sits on the interior
                // side of the other face's outward normal
                if (pb - v).dot(out) < -1e-9 && (pa - v).dot(other) < -1e-9 {
                    return Some(Self {
                        pair,
                        heights,
                        least: 0.0,
                        lowest: mid,
                        shared_edge: true,
                    });
                }
                return None;
            }
        }
        let [one, two] = walls.map(|w| sides.heights(w));
        let heights = [one[0].max(two[0]), one[1].min(two[1])];
        if heights[0] >= heights[1] {
            return None;
        }
        let width = |h: f64| sides.near(walls, h).width;
        let (mut lowest_z, least) = lowest(width, heights, below)?;
        let [out, other] = walls.map(|w| sides.way_out(w));
        let corner_cone = match pair.1 {
            Wall::Corner(h) => Some(sides.corner_cone(h)),
            Wall::Face(_) => None,
        };
        let has_material = |h: f64| {
            let near = sides.near(walls, h);
            let way = near.ends[1] - near.ends[0];
            if !(near.width > SAME && way.dot(out) < 0.0 && way.dot(other) > 0.0) {
                return false;
            }
            if let Some([d_in, d_out]) = corner_cone {
                let from_corner = near.ends[0] - near.ends[1];
                let limit = CONE_LIMIT * near.width;
                if from_corner.dot(d_in) > limit || from_corner.dot(d_out) > limit {
                    return false;
                }
            }
            true
        };
        let find_corner_clear = |span: [f64; 2]| -> Option<([f64; 2], f64, f64)> {
            let cone = corner_cone?;
            let spans = clear_spans_exact(sides, pair, cone, out, other, span);
            let mut best: Option<([f64; 2], f64, f64)> = None;
            for clear in spans {
                if let Some((z, w)) = lowest(width, clear, below)
                    && best.is_none_or(|b| w < b.2)
                {
                    best = Some((clear, z, w));
                }
            }
            best
        };
        let (heights, least) = if least > PASSING {
            if has_material(lowest_z) {
                (heights, least)
            } else if let Some((clear, z, w)) = find_corner_clear(heights) {
                lowest_z = z;
                (clear, w)
            } else {
                return None;
            }
        } else {
            // where they touch, they can pass each other, and beyond that is air between them
            match heights.map(has_material) {
                [true, true] => {
                    (least <= SAME || has_material(lowest_z)).then_some((heights, least))?
                }
                [true, false] if lowest_z > heights[0] => ([heights[0], lowest_z], 0.0),
                [false, true] if lowest_z < heights[1] => ([lowest_z, heights[1]], 0.0),
                [true, false] | [false, true] => {
                    if has_material(lowest_z) {
                        (heights, least)
                    } else if let Some((clear, z, w)) = find_corner_clear(heights) {
                        lowest_z = z;
                        (clear, w)
                    } else {
                        return None;
                    }
                }
                [false, false] => {
                    if let Some((clear, z, w)) = find_corner_clear(heights) {
                        lowest_z = z;
                        (clear, w)
                    } else {
                        return None;
                    }
                }
            }
        };
        if heights[0] >= heights[1] {
            return None;
        }
        Some(Self {
            pair,
            heights,
            least,
            lowest: lowest_z,
            shared_edge: false,
        })
    }

    /// The heights where this pair stays thinner than `below`, which form one interval
    fn reach(&self, sides: &Sides<'_>, below: f64) -> [f64; 2] {
        if self.shared_edge {
            return self.heights;
        }
        self.heights.map(|end| {
            let is_thin = |h: f64| sides.near(self.pair.walls(), h).width < below;
            if is_thin(end) {
                return end;
            }
            let (mut thin, mut wide) = (self.lowest, end);
            for _ in 0..30 {
                let middle = 0.5 * (thin + wide);
                if is_thin(middle) {
                    thin = middle;
                } else {
                    wide = middle;
                }
            }
            thin
        })
    }

    /// A candidate start placed at the midpoint of the minimum-width height interval, clamped
    /// slightly inside the thin reach so the level cut has positive area
    ///
    /// Because distance between two convex faces is convex in height, any point in the
    /// minimum-width interval is no wider than `self.least`
    pub(super) fn start(&self, sides: &Sides<'_>, below: f64) -> ThinStart {
        let origin = self.pair.origin(sides);
        let reach = self.reach(sides, below);
        let span = reach[1] - reach[0];
        let inset = INSET.min(0.25 * span);
        if self.shared_edge {
            let z = if span > 0.0 {
                (0.5 * (reach[0] + reach[1])).clamp(reach[0] + inset, reach[1] - inset)
            } else {
                reach[0]
            };
            let (v, pa, pb) = shared_wedge_at(sides, self.pair.walls(), z);
            let [out_a, out_b] = self.pair.walls().map(|w| sides.way_out(w));
            let sum = out_a + out_b;
            let sum_len = sum.len();
            let leg = pa.distance_to(v).min(pb.distance_to(v));
            let bisector = if sum_len > 1e-12 {
                sum * (-1.0 / sum_len)
            } else {
                let da = (pa - v) * (1.0 / pa.distance_to(v).max(1e-12));
                let db = (pb - v) * (1.0 / pb.distance_to(v).max(1e-12));
                let avg = da + db;
                let al = avg.len();
                if al > 1e-12 { avg * (1.0 / al) } else { da }
            };
            // place start strictly inside the acute wedge along its bisector, away from the
            // zero-width rising edge so settling is independent of Z rotation
            let sin_half = 0.5 * sum_len;
            let t = if sin_half > 1e-12 {
                (0.25 * below / sin_half).min(0.5 * leg)
            } else {
                0.5 * leg
            };
            let at = (v + bisector * t).at_height(z);
            return ThinStart {
                width: 0.0,
                at,
                heights: reach,
                origin,
            };
        }
        let is_min = |h: f64| sides.near(self.pair.walls(), h).width <= self.least + SAME;
        let find_end = |end: f64| {
            if is_min(end) {
                return end;
            }
            let (mut inside, mut outside) = (self.lowest, end);
            for _ in 0..20 {
                let mid = 0.5 * (inside + outside);
                if is_min(mid) {
                    inside = mid;
                } else {
                    outside = mid;
                }
            }
            inside
        };
        let min_lo = find_end(self.heights[0]);
        let min_hi = find_end(self.heights[1]);
        let mid = 0.5 * (min_lo + min_hi);
        let z = if span > 0.0 {
            mid.clamp(reach[0] + inset, reach[1] - inset)
        } else {
            reach[0]
        };
        let near = sides.middle(self.pair.walls(), z);
        ThinStart {
            width: self.least,
            at: near.at_height(z),
            heights: reach,
            origin,
        }
    }
}

/// The lowest place of a convex function and its value there, or None if that is not below a limit
pub(super) fn lowest(
    of: impl Fn(f64) -> f64,
    [from, to]: [f64; 2],
    below: f64,
) -> Option<(f64, f64)> {
    let at = |x: f64| (x, of(x));
    let (mut a, mut d) = (at(from), at(to));
    let (mut b, mut c) = (
        at(to - GOLDEN * (to - from)),
        at(from + GOLDEN * (to - from)),
    );
    let least = |all: [(f64, f64); 4]| {
        let lower = |a: (f64, f64), b: (f64, f64)| if b.1 < a.1 { b } else { a };
        all.into_iter().reduce(lower).expect("there are four")
    };
    loop {
        let best = least([a, b, c, d]);
        // a convex function lies above each line through two of its places, beyond them
        let line = |p: (f64, f64), q: (f64, f64), x: f64| {
            if p.0 == q.0 {
                return p.1;
            }
            p.1 + (q.1 - p.1) * (x - p.0) / (q.0 - p.0)
        };
        let bound = line(b, c, a.0)
            .min(line(b, c, d.0))
            .min(line(a, b, c.0).max(line(c, d, b.0)));
        if best.1 >= below && bound >= below {
            return None;
        }
        if d.0 - a.0 <= EXACT || best.1 - bound <= 0.1 * EXACT {
            return (best.1 < below).then_some(best);
        }
        if b.1 <= c.1 {
            d = c;
            c = b;
            b = at(d.0 - GOLDEN * (d.0 - a.0));
        } else {
            a = b;
            b = c;
            c = at(a.0 + GOLDEN * (d.0 - a.0));
        }
        // rounding can put the two inner places in the wrong order at the very end
        if b.0 > c.0 {
            (b, c) = (c, b);
        }
    }
}

/// Computes all exact height intervals inside `[low, high]` where a corner-face pair satisfies
/// every material and corner-cone constraint, using piecewise-linear regime splitting and exact
/// linear/quadratic inequalities so no clear sub-interval can ever be missed
fn clear_spans_exact(
    sides: &Sides<'_>,
    pair: Pair,
    [d_in, d_out]: [V2; 2],
    out: V2,
    other: V2,
    [low, high]: [f64; 2],
) -> Vec<[f64; 2]> {
    let face = pair.0;
    let walls = pair.walls();
    let mut zs = sides.solid.triangle(face).map(|p| p.z);
    zs.sort_by(f64::total_cmp);
    let mut pieces = vec![low, high];
    if zs[1] > low + 1e-12 && zs[1] < high - 1e-12 {
        pieces.push(zs[1]);
        pieces.sort_by(f64::total_cmp);
    }

    // horizontal slice direction of `face` is constant across all heights
    let u = sides.level(face).left();
    let mut linear_spans: Vec<[f64; 2]> = Vec::new();
    for win in pieces.windows(2) {
        let (za, zb) = (win[0], win[1]);
        if zb - za <= 1e-12 {
            continue;
        }
        let mut knots = vec![za, zb];
        let pa = sides.slice(walls[1], za)[0].dot(u);
        let pb = sides.slice(walls[1], zb)[0].dot(u);
        let fa = sides.slice(walls[0], za);
        let fb = sides.slice(walls[0], zb);
        for k in 0..2 {
            let da = fa[k].dot(u) - pa;
            let db = fb[k].dot(u) - pb;
            if (da > 0.0) != (db > 0.0) {
                let t = da / (da - db);
                if t > 1e-12 && t < 1.0 - 1e-12 {
                    knots.push(za + t * (zb - za));
                }
            }
        }
        knots.sort_by(f64::total_cmp);
        for kw in knots.windows(2) {
            if kw[1] - kw[0] > 1e-12 {
                linear_spans.push([kw[0], kw[1]]);
            }
        }
    }

    let mut clear_out = Vec::new();
    for [h0, h1] in linear_spans {
        // evaluate endpoints slightly inside the sub-interval so regime clamping is exact
        let eps = 1e-9 * (h1 - h0);
        let n0 = sides.near(walls, h0 + eps);
        let n1 = sides.near(walls, h1 - eps);
        let w0 = n0.ends[1] - n0.ends[0];
        let w1 = n1.ends[1] - n1.ends[0];
        let dw = w1 - w0;
        let Some(base) = clip_linear([0.0, 1.0], -w0.dot(out), -dw.dot(out))
            .and_then(|r| clip_linear(r, w0.dot(other), dw.dot(other)))
        else {
            continue;
        };
        let f0 = w0 * -1.0;
        let df = dw * -1.0;
        let mut ranges = vec![base];
        for dir in [d_in, d_out] {
            let mut next = Vec::new();
            for r in ranges {
                next.extend(clip_cone(r, f0, df, dir, CONE_LIMIT));
            }
            ranges = next;
            if ranges.is_empty() {
                break;
            }
        }
        let span = h1 - h0;
        for [s0, s1] in ranges {
            let a = (h0 + eps + s0 * (span - 2.0 * eps)).clamp(h0, h1);
            let b = (h0 + eps + s1 * (span - 2.0 * eps)).clamp(h0, h1);
            if b - a > 1e-12 {
                clear_out.push([a, b]);
            }
        }
    }
    clear_out
}

/// Clips `[lo, hi]` to where `a + b * s > 0`
fn clip_linear([lo, hi]: [f64; 2], a: f64, b: f64) -> Option<[f64; 2]> {
    let (v0, v1) = (a + b * lo, a + b * hi);
    if v0 <= 0.0 && v1 <= 0.0 {
        return None;
    }
    if v0 >= 0.0 && v1 >= 0.0 {
        return Some([lo, hi]);
    }
    let root = -a / b;
    let out = if b > 0.0 {
        [lo.max(root), hi]
    } else {
        [lo, hi.min(root)]
    };
    (out[1] > out[0]).then_some(out)
}

/// Returns all sub-intervals of `[lo, hi]` where `(f0 + df * s).dot(dir) <= limit * |f0 + df * s|`
fn clip_cone([lo, hi]: [f64; 2], f0: V2, df: V2, dir: V2, limit: f64) -> Vec<[f64; 2]> {
    let a = f0.dot(dir);
    let b = df.dot(dir);
    let mut out = Vec::new();
    // wherever `a + b * s <= 0`, the cone inequality holds unconditionally
    if let Some(neg) = clip_linear([lo, hi], -a, -b) {
        out.push(neg);
    }
    // where `a + b * s > 0`, square both sides: `(a + b*s)^2 <= limit^2 * |f0 + df*s|^2`
    let Some([plo, phi]) = clip_linear([lo, hi], a, b) else {
        return out;
    };
    let k2 = limit * limit;
    let qa = b * b - k2 * df.dot(df);
    let qb = 2.0 * (a * b - k2 * f0.dot(df));
    let qc = a * a - k2 * f0.dot(f0);
    let mut cuts = vec![plo, phi];
    if qa.abs() <= 1e-18 {
        if qb.abs() > 1e-18 {
            let r = -qc / qb;
            if r > plo && r < phi {
                cuts.push(r);
            }
        }
    } else {
        let disc = qb * qb - 4.0 * qa * qc;
        if disc >= 0.0 {
            let sq = disc.sqrt();
            for r in [(-qb - sq) / (2.0 * qa), (-qb + sq) / (2.0 * qa)] {
                if r > plo && r < phi {
                    cuts.push(r);
                }
            }
        }
    }
    cuts.sort_by(f64::total_cmp);
    for w in cuts.windows(2) {
        if w[1] - w[0] <= 1e-12 {
            continue;
        }
        let m = 0.5 * (w[0] + w[1]);
        if qa * m * m + qb * m + qc <= 1e-15 {
            out.push([w[0], w[1]]);
        }
    }
    out.sort_by(|x, y| x[0].total_cmp(&y[0]));
    let mut merged: Vec<[f64; 2]> = Vec::new();
    for seg in out {
        if let Some(last) = merged.last_mut()
            && seg[0] <= last[1] + 1e-12
        {
            last[1] = last[1].max(seg[1]);
        } else {
            merged.push(seg);
        }
    }
    merged
}
