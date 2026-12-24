//! `cad/curve.blood` and `cad/curve_bounds.blood`

use crate::bounds::Bounds;
use crate::math::{V2, atan2, hypot, v2, v3};
use crate::plane::Affine2;
use crate::surface::Curve;
use crate::tolerance::{MEET, MOST_POINTS, Tolerance, longest_reach};
use crate::trig::{acos, rem_euclid, sin, sin_cos, tan};
use std::cmp::Ordering;
use std::f64::consts::{PI, TAU};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum CurveKind {
    Line,
    Circle,
    Ellipse,
    Bezier,
}

/// The place on a curve that is nearest to a point
#[derive(Clone, Copy)]
pub struct OnCurve {
    pub t: f64,
    pub at: V2,
    pub distance: f64,
}

/// A box along the axes of a sketch
#[derive(Clone, Copy)]
pub struct Bounds2 {
    pub low: V2,
    pub high: V2,
}

impl Bounds2 {
    pub fn around(p: V2) -> Bounds2 {
        Bounds2 { low: p, high: p }
    }
    pub fn with(self, p: V2) -> Bounds2 {
        Bounds2 {
            low: v2(self.low.x.min(p.x), self.low.y.min(p.y)),
            high: v2(self.high.x.max(p.x), self.high.y.max(p.y)),
        }
    }
    pub fn join(self, b: Bounds2) -> Bounds2 {
        self.with(b.low).with(b.high)
    }
    pub fn comes_within(self, b: Bounds2, gap: f64) -> bool {
        self.low.x <= b.high.x + gap
            && b.low.x <= self.high.x + gap
            && self.low.y <= b.high.y + gap
            && b.low.y <= self.high.y + gap
    }
    pub fn flat(self) -> Bounds {
        Bounds { low: v3(self.low.x, self.low.y, 0.0), high: v3(self.high.x, self.high.y, 0.0) }
    }
}

pub fn curve_is_round(u: V2, v: V2) -> bool {
    let r = u.len();
    (v.len() - r).abs() <= 1e-9 * r && u.dot(v).abs() <= 1e-9 * r * r
}

fn blend(a: V2, b: V2, t: f64) -> V2 {
    a.times(1.0 - t).plus(b.times(t))
}

pub fn curve_order(a: f64, b: f64) -> Ordering {
    if a < b {
        Ordering::Less
    } else if a > b {
        Ordering::Greater
    } else {
        Ordering::Equal
    }
}

/// Where `a + b t + c t^2` is zero
pub fn curve_quadratic(a: f64, b: f64, c: f64) -> Vec<f64> {
    if c.abs() <= 1e-14 * (a.abs() + b.abs()) {
        return if b != 0.0 { vec![-a / b] } else { vec![] };
    }
    let d = b * b - 4.0 * a * c;
    if d < 0.0 {
        return vec![];
    }
    let q = -0.5 * (b + if b >= 0.0 { d.sqrt() } else { -d.sqrt() });
    if q == 0.0 { vec![0.0] } else { vec![q / c, a / q] }
}

fn arc_places(start: f64, sweep: f64, angle: f64) -> Vec<f64> {
    let way = if sweep >= 0.0 { rem_euclid(angle - start, TAU) } else { rem_euclid(start - angle, TAU) };
    let total = sweep.abs();
    let mut out = vec![];
    if way <= total {
        out.push(way / total);
    }
    if TAU - way < 1e-9 {
        out.push((way - TAU) / total);
    }
    if way < 1e-9 && TAU - total < 1e-9 {
        out.push(1.0);
    }
    out
}

const GAUSS: [(f64, f64); 5] = [
    (0.5, 0.28444444444444444),
    (0.23076534494715845, 0.23931433524968324),
    (0.7692346550528415, 0.23931433524968324),
    (0.046910077030668, 0.11846344252809454),
    (0.953089922969332, 0.11846344252809454),
];

impl Curve {
    pub fn from_point(self) -> V2 {
        match self {
            Curve::Line { from, .. } | Curve::Arc { from, .. } | Curve::Bezier { from, .. } => from,
        }
    }
    pub fn to_point(self) -> V2 {
        match self {
            Curve::Line { to, .. } | Curve::Arc { to, .. } | Curve::Bezier { to, .. } => to,
        }
    }
    pub fn kind(self) -> CurveKind {
        match self {
            Curve::Line { .. } => CurveKind::Line,
            Curve::Arc { u, v, .. } => {
                if curve_is_round(u, v) {
                    CurveKind::Circle
                } else {
                    CurveKind::Ellipse
                }
            }
            Curve::Bezier { .. } => CurveKind::Bezier,
        }
    }
    pub fn is_line(self) -> bool {
        matches!(self, Curve::Line { .. })
    }
    pub fn at(self, t: f64) -> V2 {
        if t <= 0.0 {
            self.from_point()
        } else if t >= 1.0 {
            self.to_point()
        } else {
            self.raw(t)
        }
    }
    pub fn raw(self, t: f64) -> V2 {
        match self {
            Curve::Line { from, to } => from.plus(to.minus(from).times(t)),
            Curve::Arc { center, u, v, start, sweep, .. } => {
                let (s, k) = sin_cos(start + sweep * t);
                center.plus(u.times(k)).plus(v.times(s))
            }
            Curve::Bezier { .. } => self.blossom(t, t, t),
        }
    }
    fn blossom(self, r: f64, s: f64, t: f64) -> V2 {
        let Curve::Bezier { from, a, b, to } = self else { return self.at(r) };
        let p = blend(from, a, r);
        let q = blend(a, b, r);
        let w = blend(b, to, r);
        blend(blend(p, q, s), blend(q, w, s), t)
    }
    pub fn velocity(self, t: f64) -> V2 {
        match self {
            Curve::Line { from, to } => to.minus(from),
            Curve::Arc { u, v, start, sweep, .. } => {
                let (s, k) = sin_cos(start + sweep * t);
                v.times(k).minus(u.times(s)).times(sweep)
            }
            Curve::Bezier { from, a, b, to } => {
                let p = a.minus(from).times((1.0 - t) * (1.0 - t));
                let q = b.minus(a).times(2.0 * t * (1.0 - t));
                p.plus(q).plus(to.minus(b).times(t * t)).times(3.0)
            }
        }
    }
    pub fn bend(self, t: f64) -> V2 {
        match self {
            Curve::Line { .. } => v2(0.0, 0.0),
            Curve::Arc { u, v, start, sweep, .. } => {
                let (s, k) = sin_cos(start + sweep * t);
                u.times(k).plus(v.times(s)).times(-sweep * sweep)
            }
            Curve::Bezier { from, a, b, to } => {
                let p = b.minus(a.times(2.0)).plus(from).times(1.0 - t);
                p.plus(to.minus(b.times(2.0)).plus(a).times(t)).times(6.0)
            }
        }
    }
    pub fn heading(self, t: f64) -> V2 {
        let d = self.velocity(t);
        if d.len() > 1e-12 {
            return d.times(1.0 / d.len());
        }
        let step = if t < 0.5 { self.raw(t + 1e-4).minus(self.raw(t)) } else { self.raw(t).minus(self.raw(t - 1e-4)) };
        if step.len() > 0.0 { step.times(1.0 / step.len()) } else { v2(1.0, 0.0) }
    }
    pub fn piece(self, t0: f64, t1: f64) -> Curve {
        if t0 <= 0.0 && t1 >= 1.0 {
            return self;
        }
        let (from, to) = (self.at(t0), self.at(t1));
        match self {
            Curve::Line { .. } => Curve::Line { from, to },
            Curve::Arc { center, u, v, start, sweep, .. } => {
                Curve::Arc { from, to, center, u, v, start: start + sweep * t0, sweep: sweep * (t1 - t0) }
            }
            Curve::Bezier { .. } => {
                Curve::Bezier { from, a: self.blossom(t0, t0, t1), b: self.blossom(t0, t1, t1), to }
            }
        }
    }
    pub fn split(self, places: &[f64]) -> Vec<Curve> {
        let mut cuts = places.to_vec();
        cuts.sort_by(|&a, &b| curve_order(a, b));
        let mut out = vec![];
        let mut last = 0.0;
        for t in cuts {
            if t > last + 1e-12 && t < 1.0 - 1e-12 {
                out.push(self.piece(last, t));
                last = t;
            }
        }
        out.push(self.piece(last, 1.0));
        out
    }
    pub fn moved(self, m: &Affine2) -> Curve {
        match self {
            Curve::Line { from, to } => Curve::Line { from: m.point(from), to: m.point(to) },
            Curve::Arc { from, to, center, u, v, start, sweep } => Curve::Arc {
                from: m.point(from),
                to: m.point(to),
                center: m.point(center),
                u: m.vector(u),
                v: m.vector(v),
                start,
                sweep,
            },
            Curve::Bezier { from, a, b, to } => {
                Curve::Bezier { from: m.point(from), a: m.point(a), b: m.point(b), to: m.point(to) }
            }
        }
    }
    pub fn pinned(self, from: V2, to: V2) -> Curve {
        match self {
            Curve::Line { .. } => Curve::Line { from, to },
            Curve::Arc { center, u, v, start, sweep, .. } => Curve::Arc { from, to, center, u, v, start, sweep },
            Curve::Bezier { from: f, a, b, to: t } => {
                Curve::Bezier { from, a: a.plus(from.minus(f)), b: b.plus(to.minus(t)), to }
            }
        }
    }
    /// Twice the area between the curve and the origin
    pub fn swept(self) -> f64 {
        match self {
            Curve::Line { from, to } => from.cross(to),
            Curve::Arc { from, to, u, v, sweep, .. } => from.cross(to) + u.cross(v) * (sweep - sin(sweep)),
            Curve::Bezier { from, a, b, to } => {
                (6.0 * from.cross(a)
                    + 3.0 * from.cross(b)
                    + from.cross(to)
                    + 3.0 * a.cross(b)
                    + 3.0 * a.cross(to)
                    + 6.0 * b.cross(to))
                    / 10.0
            }
        }
    }
    pub fn length_between(self, t0: f64, t1: f64) -> f64 {
        if matches!(self.kind(), CurveKind::Line | CurveKind::Circle) {
            return self.velocity(0.5).len() * (t1 - t0);
        }
        let mut sum = 0.0;
        let h = (t1 - t0) / 64.0;
        for i in 0..64 {
            for g in GAUSS {
                sum += g.1 * self.velocity(t0 + (f64::from(i) + g.0) * h).len();
            }
        }
        sum * h
    }
    pub fn length(self) -> f64 {
        self.length_between(0.0, 1.0)
    }
    fn turning_places(self, n: V2) -> Vec<f64> {
        let mut found = vec![];
        match self {
            Curve::Line { .. } => {}
            Curve::Arc { u, v, start, sweep, .. } => {
                let first = atan2(v.dot(n), u.dot(n));
                found.append(&mut arc_places(start, sweep, first));
                found.append(&mut arc_places(start, sweep, first + PI));
            }
            Curve::Bezier { from, a, b, to } => {
                let p = a.minus(from).dot(n);
                let q = b.minus(a).dot(n);
                let r = to.minus(b).dot(n);
                found = curve_quadratic(p, 2.0 * (q - p), p - 2.0 * q + r);
            }
        }
        found.retain(|&t| t > 0.0 && t < 1.0);
        found
    }
    pub fn bounds(self) -> Bounds2 {
        let mut b = Bounds2::around(self.from_point()).with(self.to_point());
        for n in [v2(1.0, 0.0), v2(0.0, 1.0)] {
            for t in self.turning_places(n) {
                b = b.with(self.raw(t));
            }
        }
        b
    }
    pub fn facets(self, tolerance: Tolerance) -> usize {
        match self {
            Curve::Line { .. } => 1,
            Curve::Arc { u, v, sweep, .. } => {
                tolerance.facets(longest_reach(u.dot(u), v.dot(v), u.dot(v)), sweep.abs())
            }
            Curve::Bezier { .. } => self.even_facets(tolerance),
        }
    }
    fn even_facets(self, tolerance: Tolerance) -> usize {
        let mut most: f64 = 1.0;
        for i in 0..=32 {
            let t = f64::from(i) / 32.0;
            let v = self.velocity(t);
            let a = self.bend(t);
            most = most.max((a.len() / (8.0 * tolerance.chord)).sqrt());
            let speed = v.len();
            if speed > 1e-12 {
                let rate = v.cross(a).abs() / (speed * speed);
                most = most.max((rate / tolerance.step).min(speed / tolerance.chord));
            }
        }
        if most > MOST_POINTS as f64 { MOST_POINTS + 1 } else { (most - 1e-9).ceil() as usize }
    }
    /// Where a ray's line from `o` along `d` passes through the curve
    pub fn passes(self, o: V2, d: V2) -> Vec<f64> {
        match self {
            Curve::Line { from, to } => {
                let a = d.cross(from.minus(o));
                let b = d.cross(to.minus(o));
                if (a > 0.0) != (b > 0.0) { vec![a / (a - b)] } else { vec![] }
            }
            Curve::Arc { center, u, v, start, sweep, .. } => {
                let k = d.cross(center.minus(o));
                let a = d.cross(u);
                let b = d.cross(v);
                let r = hypot(a, b);
                if k.abs() >= r {
                    return vec![];
                }
                let middle = atan2(b, a);
                let half = acos(-k / r);
                let mut out = arc_places(start, sweep, middle + half);
                out.append(&mut arc_places(start, sweep, middle - half));
                out
            }
            Curve::Bezier { .. } => {
                let mut stops = self.turning_places(d.left());
                stops.push(0.0);
                stops.push(1.0);
                stops.sort_by(|&a, &b| curve_order(a, b));
                let mut out = vec![];
                for w in stops.windows(2) {
                    let (mut low, mut high) = (w[0], w[1]);
                    let up = d.cross(self.raw(high).minus(o)) > 0.0;
                    if (d.cross(self.raw(low).minus(o)) > 0.0) == up {
                        continue;
                    }
                    for _ in 0..60 {
                        let mid = 0.5 * (low + high);
                        if (d.cross(self.raw(mid).minus(o)) > 0.0) == up {
                            high = mid;
                        } else {
                            low = mid;
                        }
                    }
                    out.push(0.5 * (low + high));
                }
                out
            }
        }
    }
    pub fn nearest(self, p: V2) -> OnCurve {
        let from = self.from_point();
        let mut best = OnCurve { t: 0.0, at: from, distance: from.minus(p).len() };
        let mut consider = self.near_places(p);
        consider.push(1.0);
        for t in consider {
            let at = self.at(t);
            let distance = at.minus(p).len();
            if distance < best.distance {
                best = OnCurve { t, at, distance };
            }
        }
        best
    }
    fn near_places(self, p: V2) -> Vec<f64> {
        if let Curve::Line { from, to } = self {
            let d = to.minus(from);
            return vec![(p.minus(from).dot(d) / d.dot(d)).max(0.0).min(1.0)];
        }
        if let Curve::Arc { center, u, v, start, sweep, .. } = self
            && curve_is_round(u, v)
        {
            let way = p.minus(center);
            let mut all = arc_places(start, sweep, atan2(way.dot(v), way.dot(u)));
            all.retain(|&t| t > 0.0 && t < 1.0);
            return all;
        }
        let mut out = vec![];
        for (mut low, mut high) in self.near_ranges(p) {
            if low < high {
                for _ in 0..52 {
                    let mid = 0.5 * (low + high);
                    if self.velocity(mid).dot(self.raw(mid).minus(p)) > 0.0 {
                        high = mid;
                    } else {
                        low = mid;
                    }
                }
            }
            out.push(0.5 * (low + high));
        }
        out
    }
    fn near_ranges(self, p: V2) -> Vec<(f64, f64)> {
        let mut out = vec![];
        match self {
            Curve::Bezier { from, a, b, to } => {
                let w = [from.minus(p), a.minus(p), b.minus(p), to.minus(p)];
                let d = [a.minus(from), b.minus(a), to.minus(b)];
                curve_rises(
                    [
                        w[0].dot(d[0]),
                        (2.0 * w[0].dot(d[1]) + 3.0 * w[1].dot(d[0])) / 5.0,
                        (w[0].dot(d[2]) + 6.0 * w[1].dot(d[1]) + 3.0 * w[2].dot(d[0])) / 10.0,
                        (3.0 * w[1].dot(d[2]) + 6.0 * w[2].dot(d[1]) + w[3].dot(d[0])) / 10.0,
                        (3.0 * w[2].dot(d[2]) + 2.0 * w[3].dot(d[1])) / 5.0,
                        w[3].dot(d[2]),
                    ],
                    &mut out,
                );
            }
            Curve::Arc { center, u, v, start, sweep, .. } => {
                let pieces = (sweep.abs() / 1.6).ceil().max(1.0);
                let turn = sweep / pieces;
                let end = tan(turn / 2.0);
                let w = center.minus(p);
                for i in 0..pieces as usize {
                    let i = i as f64;
                    let (s, k) = sin_cos(start + turn * i);
                    let x = u.times(k).plus(v.times(s));
                    let y = v.times(k).minus(u.times(s));
                    let (wx, wy, xy, more) = (w.dot(x), w.dot(y), x.dot(y), y.dot(y) - x.dot(x));
                    let a1 = (2.0 * more - 2.0 * wx) * end;
                    let a2 = -6.0 * xy * end * end;
                    let a3 = (-2.0 * more - 2.0 * wx) * end * end * end;
                    let a4 = (xy - wy) * end * end * end * end;
                    let a0 = wy + xy;
                    let way = if sweep < 0.0 { -1.0 } else { 1.0 };
                    let mut found = vec![];
                    curve_rises(
                        [
                            way * a0,
                            way * (a0 + a1 / 5.0),
                            way * (a0 + a1 * 0.4 + a2 / 10.0),
                            way * (a0 + a1 * 0.6 + a2 * 0.3 + a3 / 10.0),
                            way * (a0 + a1 * 0.8 + a2 * 0.6 + a3 * 0.4 + a4 / 5.0),
                            way * (a0 + a1 + a2 + a3 + a4),
                        ],
                        &mut found,
                    );
                    for r in found {
                        // the arc tangent is the one of a point with x = 1
                        let low = 2.0 * atan2(end * r.0, 1.0) / turn;
                        let high = 2.0 * atan2(end * r.1, 1.0) / turn;
                        out.push(((i + low) / pieces, (i + high) / pieces));
                    }
                }
            }
            Curve::Line { .. } => {}
        }
        out
    }
    pub fn turns_right(self) -> bool {
        match self {
            Curve::Arc { u, v, sweep, .. } => u.cross(v) * sweep < 0.0,
            _ => false,
        }
    }
    /// Whether both ends of a ray's strip leave the curve's ends clear, from 0 to 1
    pub fn ends_beside(self, o: V2, d: V2) -> f64 {
        let mut least: f64 = 1.0;
        for p in [self.from_point(), self.to_point()] {
            let way = p.minus(o);
            if d.dot(way) > -MEET {
                least = least.min(d.cross(way).abs() / (100.0 * MEET));
            }
        }
        least
    }
}

fn curve_rises(values: [f64; 6], out: &mut Vec<(f64, f64)>) {
    let mut stack = vec![(values, 0.0f64, 1.0f64)];
    while let Some((b, low, high)) = stack.pop() {
        let mut changes = 0;
        let mut last = 0.0;
        let mut first = 0.0;
        for x in b {
            if x == 0.0 {
                continue;
            }
            if last == 0.0 {
                first = x;
            } else if (last > 0.0) != (x > 0.0) {
                changes += 1;
            }
            last = x;
        }
        if b[5] == 0.0 {
            out.push((high, high));
        }
        if changes == 0 || changes == 1 && first > 0.0 {
            continue;
        }
        if changes == 1 && b[0] != 0.0 && b[5] != 0.0 {
            out.push((low, high));
            continue;
        }
        let mid = 0.5 * (low + high);
        if high - low < 1e-10 {
            out.push((mid, mid));
            continue;
        }
        let mut left = b;
        let mut right = b;
        for i in 1..6 {
            left[i - 1] = right[0];
            for k in 0..6 - i {
                right[k] = 0.5 * (right[k] + right[k + 1]);
            }
        }
        left[5] = right[0];
        stack.push((left, low, mid));
        stack.push((right, mid, high));
    }
}
