//! Where two curves cross, touch or run along each other

use super::{Curve, by_place, is_round, quadratic_zeros};
use crate::region::{segment_gap, segments_meet};
use crate::tolerance::{JOIN, REACH, SPECK};
use crate::trig::{asin, atan2};
use crate::vector::V2;

/// Points of two curves closer than this are one point, in mm
///
/// It equals the size below which edges disappear in a solid, so a sketch never leaves an edge that
/// a Boolean on solids would then have to remove
pub(crate) const MEET: f64 = SPECK;

/// A place that two curves share, as places on both
#[derive(Clone, Copy, Debug)]
pub(crate) struct Contact {
    pub(crate) s: f64,
    pub(crate) t: f64,
}

/// What two curves have in common: single points, and the ends of stretches where they coincide
#[derive(Debug, Default)]
pub(crate) struct Meeting {
    pub(crate) points: Vec<Contact>,
    pub(crate) shared: Vec<(Contact, Contact)>,
}

/// One place that two curves share, or a stretch where they coincide
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shared {
    /// A crossing, or a place where they touch
    Point(V2),
    /// From one place to another, both on the first curve and from 0 to 1
    #[expect(missing_docs, reason = "the variant explains them")]
    Stretch { from: f64, to: f64 },
}

/// A piece of a curve that bends by less than about 30 degrees
///
/// Its ends lie on the curve itself and not on the stored end points, which may be up to `MEET`
/// away. So half of the way along `t` is never more than half of the length left to search
#[derive(Clone, Copy)]
pub(super) struct Bow {
    pub(super) t0: f64,
    pub(super) t1: f64,
    pub(super) p0: V2,
    pub(super) p1: V2,
    pub(super) h0: V2,
    pub(super) h1: V2,
}

impl Bow {
    fn of(c: Curve, t0: f64, t1: f64) -> Self {
        Self {
            t0,
            t1,
            p0: c.raw(t0),
            p1: c.raw(t1),
            h0: c.heading(t0),
            h1: c.heading(t1),
        }
    }

    /// The half angle between the headings at both ends, in radians
    fn turn(self) -> f64 {
        atan2(self.h0.cross(self.h1), self.h0.dot(self.h1)).abs() / 2.0
    }

    fn middle(self) -> f64 {
        0.5 * (self.t0 + self.t1)
    }

    /// Whether the piece runs around a small loop, so that the headings at its ends look nearly
    /// alike
    ///
    /// A piece without inflections turns one way by less than a full circle. Over half a circle,
    /// its ends seem to turn the other way
    fn hides_a_turn(self, c: Curve) -> bool {
        let mid = self.middle();
        let seen = self.h0.cross(self.h1);
        seen.abs() > 1e-9 && seen * c.velocity(mid).cross(c.bend(mid)) < 0.0
    }

    /// The farthest that the piece can be from its chord
    fn height(self) -> f64 {
        let chord = self.p1 - self.p0;
        let n = chord.len();
        if n == 0.0 {
            return 0.0;
        }
        // the piece lies in the triangle of its chord and end headings. Its height is below half of
        // the chord times the larger slope
        let slope = |h: V2| {
            let along = h.dot(chord) / n;
            let across = h.cross(chord).abs() / n;
            if along > 0.1 { across / along } else { 10.0 }
        };
        0f64.max(slope(self.h0)).max(slope(self.h1)) * n / 2.0
    }

    pub(super) fn halves(self, c: Curve) -> [Self; 2] {
        let mid = self.middle();
        let p = c.raw(mid);
        let h = c.heading(mid);
        [
            Self {
                t1: mid,
                p1: p,
                h1: h,
                ..self
            },
            Self {
                t0: mid,
                p0: p,
                h0: h,
                ..self
            },
        ]
    }

    /// Whether `b` lies entirely beside, before or beyond the strip around the chord of this one
    fn misses(self, b: Self, high_a: f64, high_b: f64) -> bool {
        let d = self.p1 - self.p0;
        let n = d.len();
        let gap = high_a + high_b + MEET;
        if n == 0.0 {
            return (self.p0 - b.p0).len() > (b.p1 - b.p0).len() + high_a + high_b + MEET;
        }
        let e = d * (1.0 / n);
        let y0 = e.cross(b.p0 - self.p0);
        let y1 = e.cross(b.p1 - self.p0);
        if y0.min(y1) > gap || y0.max(y1) < -gap {
            return true;
        }
        let x0 = e.dot(b.p0 - self.p0);
        let x1 = e.dot(b.p1 - self.p0);
        x0.min(x1) > n + gap || x0.max(x1) < -gap
    }

    /// The distance between the chords
    fn chord_gap(self, b: Self) -> f64 {
        if segments_meet(self.p0, self.p1, b.p0, b.p1) {
            return 0.0;
        }
        segment_gap(self.p0, b.p0, b.p1)
            .min(segment_gap(self.p1, b.p0, b.p1))
            .min(segment_gap(b.p0, self.p0, self.p1))
            .min(segment_gap(b.p1, self.p0, self.p1))
    }
}

impl Curve {
    /// Cuts a curve into pieces that bend gently and never back
    pub(super) fn bows(self, t0: f64, t1: f64) -> Vec<Bow> {
        if self.is_line() {
            return vec![Bow::of(self, t0, t1)];
        }
        let mut stops = vec![t0, t1];
        // between inflections a Bezier turns one way, so the headings at the ends bound those
        // between
        if let Self::Bezier { from, a, b, to } = self {
            let p = a - from;
            let q = b - a - p;
            let r = to - b - (b - a) - q;
            stops.extend(
                quadratic_zeros(p.cross(q), p.cross(r), q.cross(r))
                    .into_iter()
                    .filter(|&t| t > t0 && t < t1),
            );
        }
        stops.extend((1..8).map(|i| t0 + (t1 - t0) * f64::from(i) / 8.0));
        stops.sort_by(by_place);
        let steps = stops.windows(2).filter(|w| w[1] - w[0] > 1e-12);
        let mut stack: Vec<Bow> = steps.map(|w| Bow::of(self, w[0], w[1])).collect();
        let mut out = Vec::new();
        while let Some(b) = stack.pop() {
            if (b.turn() > 0.25 || b.hides_a_turn(self)) && b.t1 - b.t0 > 1e-7 {
                stack.extend(b.halves(self));
            } else {
                out.push(b);
            }
        }
        out
    }

    /// Where two curves meet
    pub(crate) fn meeting(self, d: Self) -> Meeting {
        let mut found = Meeting::default();
        if !self.bounds().comes_within(d.bounds(), MEET) || self.circles_apart(d) > 2.0 * MEET {
            return found;
        }
        let mut touches = Vec::new();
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
        touches.sort_by(|a, b| by_place(&a.s, &b.s));
        // two curves that coincide do so up to an end of one of them
        let mut free = Vec::new();
        let mut done = 0.0;
        for (i, &a) in touches.iter().enumerate() {
            found.add(self, a);
            let Some(&b) = touches.get(i + 1) else { break };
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
        for (from, to) in free {
            for a in self.bows(from, to) {
                for &b in &across {
                    found.search(self, d, a, b);
                }
            }
        }
        found
    }

    /// Where two curves cross, touch or coincide
    pub fn meets(self, other: Self) -> Vec<Shared> {
        let m = self.meeting(other);
        let is_covered = |p: &Contact| m.shared.iter().any(|(a, b)| p.s >= a.s && p.s <= b.s);
        let stretches = m
            .shared
            .iter()
            .map(|(a, b)| Shared::Stretch { from: a.s, to: b.s });
        let points = m.points.iter().filter(|p| !is_covered(p));
        stretches
            .chain(points.map(|p| Shared::Point(self.at(p.s))))
            .collect()
    }

    /// How far the whole circles of two arcs stay apart at least, and 0 for other curves
    fn circles_apart(self, d: Self) -> f64 {
        let (
            Self::Arc { center, u, v, .. },
            Self::Arc {
                center: other,
                u: p,
                v: q,
                ..
            },
        ) = (self, d)
        else {
            return 0.0;
        };
        if !is_round(u, v) || !is_round(p, q) {
            return 0.0;
        }
        let far = (other - center).len();
        // half axes may differ a little and still count as a circle
        let slack = 4e-9 * (u.len() + p.len());
        ((far - u.len() - p.len()).max((u.len() - p.len()).abs() - far) - slack).max(0.0)
    }

    /// Whether the whole stretch of the curve lies on `d`
    fn coincides(self, d: Self, s0: f64, s1: f64) -> bool {
        self.length_between(s0, s1) > 2.0 * MEET
            && [0.5, 0.23, 0.77, 0.06, 0.94]
                .iter()
                .all(|k| d.nearest(self.at(s0 + (s1 - s0) * k)).distance <= MEET)
    }

    /// Newton steps to the one crossing of two pieces. None when it lies beyond their ends
    fn crossing(self, d: Self, a: Bow, b: Bow) -> Option<Contact> {
        let mut s = a.middle();
        let mut t = b.middle();
        for _ in 0..40 {
            let gap = d.raw(t) - self.raw(s);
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
            let settled = 1e-13 * REACH.sqrt();
            if (ds * v.len()).abs() < settled && (dt * w.len()).abs() < settled {
                break;
            }
        }
        if (self.raw(s) - d.raw(t)).len() > 1e-7 {
            return None;
        }
        let slack_s = 0.5 * MEET / self.velocity(s).len().max(1e-300);
        let slack_t = 0.5 * MEET / d.velocity(t).len().max(1e-300);
        if s < a.t0 - slack_s || s > a.t1 + slack_s || t < b.t0 - slack_t || t > b.t1 + slack_t {
            return None;
        }
        Some(Contact {
            s: s.clamp(0.0, 1.0),
            t: t.clamp(0.0, 1.0),
        })
    }

    /// The place where two nearly parallel pieces come closest, if that is within `MEET`
    fn touch(self, d: Self, a: Bow, b: Bow) -> Option<Contact> {
        let mut s = a.middle();
        let start = self.at(s);
        let mut t = d.nearest(start).t;
        // at a touching point the headings agree and the way across stands at a right angle to them
        for _ in 0..20 {
            let v = self.velocity(s);
            let w = d.velocity(t);
            let gap = self.raw(s) - d.raw(t);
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
        let at = Contact {
            s: s.clamp(0.0, 1.0),
            t: t.clamp(0.0, 1.0),
        };
        let is_there = !s.is_nan() && !t.is_nan() && (self.at(at.s) - d.at(at.t)).len() <= MEET;
        if is_there && (self.at(at.s) - start).len() <= 1.0 {
            return Some(at);
        }
        // lines and equal bends have no such point, so take the middle of the stretch
        let low = self.nearest(b.p0).t.max(a.t0).min(a.t1);
        let high = self.nearest(b.p1).t.max(a.t0).min(a.t1);
        let s = 0.5 * (low + high);
        let on = d.nearest(self.at(s));
        (on.distance <= MEET).then_some(Contact { s, t: on.t })
    }

    /// Whether the curve does not leave `d` between two of its places. Curves that join smoothly
    /// part slowly
    pub(crate) fn is_same_until(self, d: Self, from: f64, to: f64) -> bool {
        (1..4).all(|i| {
            d.nearest(self.at(from + (to - from) * f64::from(i) / 4.0))
                .distance
                <= 3.0 * MEET
        })
    }

    /// The smallest distance between two curves
    ///
    /// The search rules out every part of both curves that could be closer, so no local minimum can
    /// pass for the answer. It stops at a ten-millionth of the length of the shorter curve, or at
    /// 0.0000001 mm for a curve below 1 mm
    pub fn gap(self, other: Self) -> f64 {
        let mut best = self
            .nearest(other.from_point())
            .distance
            .min(self.nearest(other.to_point()).distance);
        // a meeting can still be 0.00002 mm wide
        for m in self.meeting(other).points {
            best = best.min(self.settled_gap(other, m.s));
        }
        if best <= JOIN {
            return 0.0;
        }
        best = best
            .min(other.nearest(self.from_point()).distance)
            .min(other.nearest(self.to_point()).distance);
        // a small distance to begin with rules out most of the rest
        for i in 0..=4 {
            best = best.min(self.settled_gap(other, f64::from(i) / 4.0));
        }
        let fit = 1e-7 * self.length().min(other.length()).max(1.0);
        let across = other.bows(0.0, 1.0);
        let own = self.bows(0.0, 1.0);
        let mut stack: Vec<(Bow, Bow)> = own
            .iter()
            .flat_map(|&a| across.iter().map(move |&b| (a, b)))
            .collect();
        while let Some((a, b)) = stack.pop() {
            let (high_a, high_b) = (a.height(), b.height());
            let apart = a.chord_gap(b);
            // each piece is within its height of its chord
            if apart - high_a - high_b >= best - fit {
                continue;
            }
            if high_a + high_b <= fit / 2.0 {
                best = best
                    .min(apart + high_a + high_b)
                    .min(self.settled_gap(other, a.middle()));
            } else if high_a >= high_b {
                stack.extend(a.halves(self).map(|h| (h, b)));
            } else {
                stack.extend(b.halves(other).map(|h| (a, h)));
            }
        }
        best
    }

    /// The distance after steps from curve to curve, starting at `t`, until neither side gets
    /// closer
    fn settled_gap(self, other: Self, t: f64) -> f64 {
        let mut p = self.at(t);
        let mut last = f64::INFINITY;
        for _ in 0..200 {
            let back = self.nearest(other.nearest(p).at);
            p = back.at;
            if back.distance > last - 1e-13 {
                break;
            }
            last = back.distance;
        }
        last
    }
}

impl Meeting {
    /// Adds a contact unless it is there already
    fn add(&mut self, c: Curve, new: Contact) {
        let is_known = |old: &Contact| {
            let (ds, dt) = ((old.s - new.s).abs(), (old.t - new.t).abs());
            // both ends of a closed curve are one place, but two different contacts
            ds < 1e-12 && dt < 1e-12
                || (c.at(old.s) - c.at(new.s)).len() <= 2.0 * MEET && ds < 0.5 && dt < 0.5
        };
        if !self.points.iter().any(is_known) {
            self.points.push(new);
        }
    }

    /// Finds the contacts of two gentle pieces by halving the larger one until a single solution is
    /// left
    ///
    /// This ends because only a piece larger than `MEET` is halved. Its size is at most a fixed
    /// multiple of its step in `t`, and that step halves each time
    fn search(&mut self, c: Curve, d: Curve, first: Bow, second: Bow) {
        let mut stack = vec![(first, second)];
        while let Some((a, b)) = stack.pop() {
            let high_a = a.height();
            let high_b = b.height();
            if a.misses(b, high_a, high_b) || b.misses(a, high_b, high_a) {
                continue;
            }
            let lean = a.p1 - a.p0;
            let other = b.p1 - b.p0;
            let angle =
                asin((lean.cross(other).abs() / (lean.len() * other.len()).max(1e-300)).min(1.0));
            // then the pieces can cross only once
            if angle > 1.5 * (a.turn() + b.turn()) * 2.0 + 1e-7
                && let Some(at) = c.crossing(d, a, b)
            {
                self.add(c, at);
                continue;
            }
            let size_a = lean.len() + 4.0 * high_a;
            let size_b = other.len() + 4.0 * high_b;
            // a size that is no number counts as tiny, so that the search ends
            let is_large = size_a.max(size_b) > MEET;
            if !is_large || high_a <= MEET / 4.0 && high_b <= MEET / 4.0 && angle < 1e-2 {
                if let Some(at) = c.touch(d, a, b) {
                    self.add(c, at);
                }
                continue;
            }
            if size_a >= size_b {
                stack.extend(a.halves(c).map(|h| (h, b)));
            } else {
                stack.extend(b.halves(d).map(|h| (a, h)));
            }
        }
    }
}
