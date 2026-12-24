//! `cad/curve_meet.blood`: where two curves of a sketch meet

use crate::curve::{curve_is_round, curve_order, curve_quadratic};
use crate::math::{V2, atan2};
use crate::surface::Curve;
use crate::tolerance::{MEET, REACH};
use crate::trig::asin;

/// The same place on two curves
#[derive(Clone, Copy)]
pub struct Contact {
    pub s: f64,
    pub t: f64,
}

#[derive(Clone, Copy)]
struct Bow {
    t0: f64,
    t1: f64,
    p0: V2,
    p1: V2,
    h0: V2,
    h1: V2,
}

#[derive(Default)]
pub struct Meeting {
    pub points: Vec<Contact>,
    shared: Vec<(Contact, Contact)>,
}

impl Bow {
    fn of(c: Curve, t0: f64, t1: f64) -> Bow {
        Bow { t0, t1, p0: c.raw(t0), p1: c.raw(t1), h0: c.heading(t0), h1: c.heading(t1) }
    }
    fn turn(&self) -> f64 {
        atan2(self.h0.cross(self.h1), self.h0.dot(self.h1)).abs() / 2.0
    }
    fn height(&self) -> f64 {
        let chord = self.p1.minus(self.p0);
        let n = chord.len();
        if n == 0.0 {
            return 0.0;
        }
        let mut slope: f64 = 0.0;
        for h in [self.h0, self.h1] {
            let along = h.dot(chord) / n;
            let across = h.cross(chord).abs() / n;
            slope = slope.max(if along > 0.1 { across / along } else { 10.0 });
        }
        slope * n / 2.0
    }
    fn hides_a_turn(&self, c: Curve) -> bool {
        let mid = 0.5 * (self.t0 + self.t1);
        let seen = self.h0.cross(self.h1);
        seen.abs() > 1e-9 && seen * c.velocity(mid).cross(c.bend(mid)) < 0.0
    }
    fn halves(self, c: Curve) -> [Bow; 2] {
        let mid = 0.5 * (self.t0 + self.t1);
        let p = c.raw(mid);
        let h = c.heading(mid);
        [Bow { t1: mid, p1: p, h1: h, ..self }, Bow { t0: mid, p0: p, h0: h, ..self }]
    }
    fn misses(&self, b: &Bow, high_a: f64, high_b: f64) -> bool {
        let d = self.p1.minus(self.p0);
        let n = d.len();
        if n == 0.0 {
            return self.p0.minus(b.p0).len() > b.p1.minus(b.p0).len() + high_a + high_b + MEET;
        }
        let e = d.times(1.0 / n);
        let gap = high_a + high_b + MEET;
        let y0 = e.cross(b.p0.minus(self.p0));
        let y1 = e.cross(b.p1.minus(self.p0));
        if y0.min(y1) > gap || y0.max(y1) < -gap {
            return true;
        }
        let x0 = e.dot(b.p0.minus(self.p0));
        let x1 = e.dot(b.p1.minus(self.p0));
        x0.min(x1) > n + gap || x0.max(x1) < -gap
    }
}

impl Curve {
    fn bows(self, t0: f64, t1: f64) -> Vec<Bow> {
        if self.is_line() {
            return vec![Bow::of(self, t0, t1)];
        }
        let mut out = vec![];
        let mut stack = vec![];
        let mut stops = vec![t0, t1];
        if let Curve::Bezier { from, a, b, to } = self {
            let p = a.minus(from);
            let q = b.minus(a).minus(p);
            let r = to.minus(b).minus(b.minus(a)).minus(q);
            for t in curve_quadratic(p.cross(q), p.cross(r), q.cross(r)) {
                if t > t0 && t < t1 {
                    stops.push(t);
                }
            }
        }
        for i in 1..8 {
            stops.push(t0 + (t1 - t0) * f64::from(i) / 8.0);
        }
        stops.sort_by(|&a, &b| curve_order(a, b));
        for w in stops.windows(2) {
            if w[1] - w[0] > 1e-12 {
                stack.push(Bow::of(self, w[0], w[1]));
            }
        }
        while let Some(b) = stack.pop() {
            if (b.turn() > 0.25 || b.hides_a_turn(self)) && b.t1 - b.t0 > 1e-7 {
                stack.extend(b.halves(self));
            } else {
                out.push(b);
            }
        }
        out
    }

    pub fn meeting(self, d: Curve) -> Meeting {
        let mut found = Meeting::default();
        if !self.bounds().comes_within(d.bounds(), MEET) || self.circles_apart(d) > 2.0 * MEET {
            return found;
        }
        let mut touches = vec![];
        for t in [0.0, 1.0] {
            let on = d.nearest(self.at(t));
            if on.distance <= MEET {
                touches.push(Contact { s: t, t: on.t });
            }
            let on = self.nearest(d.at(t));
            if on.distance <= MEET {
                touches.push(Contact { s: on.t, t });
            }
        }
        touches.sort_by(|a, b| curve_order(a.s, b.s));
        let mut free = vec![];
        let mut done = 0.0;
        for i in 0..touches.len() {
            let a = touches[i];
            found.add(self, a);
            if i + 1 == touches.len() {
                break;
            }
            let b = touches[i + 1];
            if !self.coincides(d, a.s, b.s) {
                continue;
            }
            if a.s > done {
                free.push((done, a.s));
            }
            done = b.s;
            found.shared.push((a, b));
        }
        if done < 1.0 {
            free.push((done, 1.0));
        }
        let across = d.bows(0.0, 1.0);
        for f in free {
            for a in self.bows(f.0, f.1) {
                for &b in &across {
                    found.search(self, d, a, b);
                }
            }
        }
        found
    }

    fn circles_apart(self, d: Curve) -> f64 {
        let Curve::Arc { center, u, v, .. } = self else { return 0.0 };
        let Curve::Arc { center: other, u: p, v: q, .. } = d else { return 0.0 };
        if !curve_is_round(u, v) || !curve_is_round(p, q) {
            return 0.0;
        }
        let far = other.minus(center).len();
        let slack = 4e-9 * (u.len() + p.len());
        ((far - u.len() - p.len()).max((u.len() - p.len()).abs() - far) - slack).max(0.0)
    }

    fn coincides(self, d: Curve, s0: f64, s1: f64) -> bool {
        if self.length_between(s0, s1) <= 2.0 * MEET {
            return false;
        }
        [0.5, 0.23, 0.77, 0.06, 0.94].iter().all(|k| d.nearest(self.at(s0 + (s1 - s0) * k)).distance <= MEET)
    }

    fn crossing(self, d: Curve, a: &Bow, b: &Bow) -> Option<Contact> {
        let mut s = 0.5 * (a.t0 + a.t1);
        let mut t = 0.5 * (b.t0 + b.t1);
        for _ in 0..40 {
            let gap = d.raw(t).minus(self.raw(s));
            let v = self.velocity(s);
            let w = d.velocity(t);
            let k = v.cross(w);
            if k == 0.0 {
                return None;
            }
            let ds = gap.cross(w) / k;
            let dt = gap.cross(v) / k;
            s += ds;
            t += dt;
            if !(s.abs() < 10.0 && t.abs() < 10.0) {
                return None;
            }
            if (ds * v.len()).abs() < 1e-13 * REACH.sqrt() && (dt * w.len()).abs() < 1e-13 * REACH.sqrt() {
                break;
            }
        }
        if self.raw(s).minus(d.raw(t)).len() > 1e-7 {
            return None;
        }
        let slack_s = 0.5 * MEET / self.velocity(s).len().max(1e-300);
        let slack_t = 0.5 * MEET / d.velocity(t).len().max(1e-300);
        if s < a.t0 - slack_s || s > a.t1 + slack_s || t < b.t0 - slack_t || t > b.t1 + slack_t {
            return None;
        }
        Some(Contact { s: s.max(0.0).min(1.0), t: t.max(0.0).min(1.0) })
    }

    fn touch(self, d: Curve, a: &Bow, b: &Bow) -> Option<Contact> {
        let mut s = 0.5 * (a.t0 + a.t1);
        let mut t = d.nearest(self.at(s)).t;
        let start = self.at(s);
        for _ in 0..20 {
            let v = self.velocity(s);
            let w = d.velocity(t);
            let gap = self.raw(s).minus(d.raw(t));
            let f = v.cross(w);
            let g = gap.dot(v);
            let fs = self.bend(s).cross(w);
            let ft = v.cross(d.bend(t));
            let gs = v.dot(v) + gap.dot(self.bend(s));
            let gt = -w.dot(v);
            let k = fs * gt - ft * gs;
            if k.abs() <= 1e-9 * v.len() * w.len() * v.len() * v.len() {
                break;
            }
            s -= (f * gt - ft * g) / k;
            t -= (fs * g - gs * f) / k;
            if !((-1.0..=2.0).contains(&s) && (-1.0..=2.0).contains(&t)) {
                break;
            }
        }
        let at = Contact { s: s.max(0.0).min(1.0), t: t.max(0.0).min(1.0) };
        if !s.is_nan()
            && !t.is_nan()
            && self.at(at.s).minus(d.at(at.t)).len() <= MEET
            && self.at(at.s).minus(start).len() <= 1.0
        {
            return Some(at);
        }
        let low = self.nearest(b.p0).t.max(a.t0).min(a.t1);
        let high = self.nearest(b.p1).t.max(a.t0).min(a.t1);
        let s = 0.5 * (low + high);
        let on = d.nearest(self.at(s));
        (on.distance <= MEET).then_some(Contact { s, t: on.t })
    }
}

impl Meeting {
    fn add(&mut self, c: Curve, new: Contact) {
        for old in &self.points {
            if (old.s - new.s).abs() < 1e-12 && (old.t - new.t).abs() < 1e-12 {
                return;
            }
            if c.at(old.s).minus(c.at(new.s)).len() <= 2.0 * MEET
                && (old.s - new.s).abs() < 0.5
                && (old.t - new.t).abs() < 0.5
            {
                return;
            }
        }
        self.points.push(new);
    }

    fn search(&mut self, c: Curve, d: Curve, first: Bow, second: Bow) {
        let mut stack = vec![(first, second)];
        while let Some((a, b)) = stack.pop() {
            let high_a = a.height();
            let high_b = b.height();
            if a.misses(&b, high_a, high_b) || b.misses(&a, high_b, high_a) {
                continue;
            }
            let lean = a.p1.minus(a.p0);
            let other = b.p1.minus(b.p0);
            let angle = asin((lean.cross(other).abs() / (lean.len() * other.len()).max(1e-300)).min(1.0));
            if angle > 1.5 * (a.turn() + b.turn()) * 2.0 + 1e-7
                && let Some(at) = c.crossing(d, &a, &b)
            {
                self.add(c, at);
                continue;
            }
            let size_a = lean.len() + 4.0 * high_a;
            let size_b = other.len() + 4.0 * high_b;
            let tiny = !(size_a.max(size_b) > MEET);
            if tiny || high_a <= MEET / 4.0 && high_b <= MEET / 4.0 && angle < 1e-2 {
                if let Some(at) = c.touch(d, &a, &b) {
                    self.add(c, at);
                }
                continue;
            }
            if size_a >= size_b {
                for h in a.halves(c) {
                    stack.push((h, b));
                }
            } else {
                for h in b.halves(d) {
                    stack.push((a, h));
                }
            }
        }
    }
}
