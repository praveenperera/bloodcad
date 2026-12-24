//! `cad/exact.blood`

use crate::math::{ORIGIN, V3, v3};

/// A number kept without rounding, as a sum of floats that do not overlap, smallest first
#[derive(Clone)]
pub(crate) struct Expansion {
    parts: Vec<f64>,
}

/// The sum rounded, and what rounding left over
#[inline]
pub fn two_sum(a: f64, b: f64) -> (f64, f64) {
    let x = a + b;
    let v = x - a;
    (x, (a - (x - v)) + (b - v))
}

/// The product rounded, and what rounding left over
#[inline]
pub fn two_product(a: f64, b: f64) -> (f64, f64) {
    let x = a * b;
    let ca = 134_217_729.0 * a;
    let cb = 134_217_729.0 * b;
    let ah = ca - (ca - a);
    let bh = cb - (cb - b);
    let al = a - ah;
    let bl = b - bh;
    (x, al * bl - (((x - ah * bh) - al * bh) - ah * bl))
}

impl Expansion {
    pub(crate) fn between(a: f64, b: f64) -> Expansion {
        let (x, y) = two_sum(a, -b);
        let mut parts = Vec::with_capacity(2);
        if y != 0.0 {
            parts.push(y);
        }
        if x != 0.0 {
            parts.push(x);
        }
        Expansion { parts }
    }

    pub(crate) fn plus_float(&mut self, b: f64) {
        let mut q = b;
        let mut n = 0;
        for i in 0..self.parts.len() {
            let (x, y) = two_sum(q, self.parts[i]);
            q = x;
            if y != 0.0 {
                self.parts[n] = y;
                n += 1;
            }
        }
        self.parts.truncate(n);
        if q != 0.0 {
            self.parts.push(q);
        }
    }

    fn plus(&self, b: &Expansion) -> Expansion {
        let mut sum = self.clone();
        for &x in &b.parts {
            sum.plus_float(x);
        }
        sum
    }

    fn minus(&self, b: &Expansion) -> Expansion {
        let mut sum = self.clone();
        for &x in &b.parts {
            sum.plus_float(-x);
        }
        sum
    }

    fn times(&self, b: &Expansion) -> Expansion {
        let mut sum = Expansion { parts: Vec::with_capacity(2 * self.parts.len() * b.parts.len()) };
        for &x in &self.parts {
            for &y in &b.parts {
                let (high, low) = two_product(x, y);
                sum.plus_float(low);
                sum.plus_float(high);
            }
        }
        sum
    }

    fn rounded(&self) -> f64 {
        let mut sum = 0.0;
        for x in &self.parts {
            sum += x;
        }
        sum
    }

    pub(crate) fn sign(&self) -> i64 {
        match self.parts.last() {
            None => 0,
            Some(&x) => {
                if x > 0.0 {
                    1
                } else {
                    -1
                }
            }
        }
    }
}

fn sign_of(x: f64) -> i64 {
    if x > 0.0 {
        1
    } else if x < 0.0 {
        -1
    } else {
        0
    }
}

#[derive(Clone)]
struct Expansion3 {
    x: Expansion,
    y: Expansion,
    z: Expansion,
}

impl Expansion3 {
    fn between(a: V3, b: V3) -> Expansion3 {
        Expansion3 { x: Expansion::between(a.x, b.x), y: Expansion::between(a.y, b.y), z: Expansion::between(a.z, b.z) }
    }

    fn triple(a: &Expansion3, b: &Expansion3, c: &Expansion3) -> Expansion {
        let x = b.y.times(&c.z).minus(&b.z.times(&c.y)).times(&a.x);
        let y = b.z.times(&c.x).minus(&b.x.times(&c.z)).times(&a.y);
        let z = b.x.times(&c.y).minus(&b.y.times(&c.x)).times(&a.z);
        x.plus(&y).plus(&z)
    }
}

/// A corner of one of two solids, with the imagined move that settles ties
#[derive(Clone, Copy, Debug)]
pub struct Nudged {
    pub at: V3,
    pub push: V3,
    pub first: bool,
}

const ASIDE: V3 = v3(0.537_691_2, 0.261_847_3, 0.801_463_9);

impl Nudged {
    fn aside(&self) -> V3 {
        if self.first { ASIDE } else { ORIGIN }
    }
}

struct Arm {
    at: Expansion3,
    push: Expansion3,
    aside: Expansion3,
}

impl Arm {
    fn between(a: &Nudged, b: &Nudged) -> Arm {
        Arm {
            at: Expansion3::between(a.at, b.at),
            push: Expansion3::between(a.push, b.push),
            aside: Expansion3::between(a.aside(), b.aside()),
        }
    }

    // a borrow would do, but Blood copies the chosen part here
    fn part(&self, aside: bool, step: bool) -> Expansion3 {
        if aside {
            self.aside.clone()
        } else if step {
            self.push.clone()
        } else {
            self.at.clone()
        }
    }
}

/// Whether `a` comes before `b` along x
pub fn is_before(a: &Nudged, b: &Nudged) -> bool {
    if a.at.x != b.at.x {
        return a.at.x < b.at.x;
    }
    if a.push.x != b.push.x {
        return a.push.x < b.push.x;
    }
    a.aside().x < b.aside().x
}

/// The sign of `(b - a) x (p - a)` in the x-y plane: 1 if `p` lies left of the line from `a` to `b`
pub fn side_of_line(a: &Nudged, b: &Nudged, p: &Nudged) -> i64 {
    let l = (b.at.x - a.at.x) * (p.at.y - a.at.y);
    let r = (b.at.y - a.at.y) * (p.at.x - a.at.x);
    if (l - r).abs() > 4e-16 * (l.abs() + r.abs()) {
        return sign_of(l - r);
    }
    let u = Arm::between(b, a);
    let v = Arm::between(p, a);
    let mut s = cross_z(&u.at, &v.at).sign();
    if s == 0 {
        s = cross_z(&u.push, &v.at).plus(&cross_z(&u.at, &v.push)).sign();
    }
    if s == 0 {
        s = cross_z(&u.push, &v.push).sign();
    }
    if s == 0 {
        s = cross_z(&u.aside, &v.at).plus(&cross_z(&u.at, &v.aside)).sign();
    }
    if s == 0 {
        s = cross_z(&u.aside, &v.push).plus(&cross_z(&u.push, &v.aside)).sign();
    }
    s
}

fn cross_z(a: &Expansion3, b: &Expansion3) -> Expansion {
    a.x.times(&b.y).minus(&a.y.times(&b.x))
}

fn volume_near(a: V3, b: V3, c: V3, d: V3) -> (f64, f64) {
    let u = a.minus(d);
    let v = b.minus(d);
    let w = c.minus(d);
    let det = u.x * (v.y * w.z - v.z * w.y) + u.y * (v.z * w.x - v.x * w.z) + u.z * (v.x * w.y - v.y * w.x);
    let size = u.x.abs() * ((v.y * w.z).abs() + (v.z * w.y).abs())
        + u.y.abs() * ((v.z * w.x).abs() + (v.x * w.z).abs())
        + u.z.abs() * ((v.x * w.y).abs() + (v.y * w.x).abs());
    (det, 9e-16 * size)
}

const TERMS: u64 = 7;

fn volume_term(u: &Arm, v: &Arm, w: &Arm, term: u64) -> Expansion {
    let mut sum = Expansion { parts: vec![] };
    for aside in 0u64..4 {
        if (aside < 3) != (term > 3) {
            continue;
        }
        for steps in 0u64..8 {
            if aside < 3 && steps >> aside & 1 == 1 {
                continue;
            }
            if (steps & 1) + (steps >> 1 & 1) + (steps >> 2 & 1) != term % 4 {
                continue;
            }
            sum = sum.plus(&Expansion3::triple(
                &u.part(aside == 0, steps & 1 == 1),
                &v.part(aside == 1, steps >> 1 & 1 == 1),
                &w.part(aside == 2, steps >> 2 & 1 == 1),
            ));
        }
    }
    sum
}

/// The sign of `(a - d) . ((b - d) x (c - d))`
pub fn side_of_plane(a: &Nudged, b: &Nudged, c: &Nudged, d: &Nudged) -> i64 {
    let (det, slack) = volume_near(a.at, b.at, c.at, d.at);
    if det.abs() > slack {
        return sign_of(det);
    }
    let (u, v, w) = (Arm::between(a, d), Arm::between(b, d), Arm::between(c, d));
    for term in 0..TERMS {
        let s = volume_term(&u, &v, &w, term).sign();
        if s != 0 {
            return s;
        }
    }
    0
}

/// Where the line from `from` to `to` meets the plane of `a b c`
pub fn meet_plane(from: &Nudged, to: &Nudged, a: &Nudged, b: &Nudged, c: &Nudged) -> V3 {
    let (low, slack_low) = volume_near(a.at, b.at, c.at, from.at);
    let (high, slack_high) = volume_near(a.at, b.at, c.at, to.at);
    let mut t = low / (low - high);
    let mut rest = high / (high - low);
    // not a number has to take this way too, so the test asks for what has to be true
    let clear = slack_low + slack_high < 1e-13 * (low - high).abs();
    if !clear {
        t = 0.5;
        rest = 0.5;
        let lows = (Arm::between(a, from), Arm::between(b, from), Arm::between(c, from));
        let highs = (Arm::between(a, to), Arm::between(b, to), Arm::between(c, to));
        for term in 0..TERMS {
            let l = volume_term(&lows.0, &lows.1, &lows.2, term);
            let h = volume_term(&highs.0, &highs.1, &highs.2, term);
            let d = l.minus(&h);
            if d.sign() == 0 {
                continue;
            }
            t = l.rounded() / d.rounded();
            rest = -h.rounded() / d.rounded();
            break;
        }
    }
    let d = to.at.minus(from.at);
    if t < 0.5 { from.at.plus(d.times(t)) } else { to.at.minus(d.times(rest)) }
}

#[cfg(test)]
mod tests {
    use super::{Nudged, is_before, side_of_line, side_of_plane};
    use crate::math::{ORIGIN, V3, v3};

    fn still(at: V3) -> Nudged {
        Nudged { at, push: ORIGIN, first: false }
    }

    #[test]
    fn a_step_of_the_last_bit_is_seen() {
        let (a, b) = (still(v3(0.0, 0.0, 0.0)), still(v3(3.0, 1.0, 0.0)));
        // the next float above 0.25 is off the line by less than the rounded test can tell
        assert_eq!(side_of_line(&a, &b, &still(v3(0.75, 0.25, 0.0))), 0);
        assert_eq!(side_of_line(&a, &b, &still(v3(0.75, 0.25_f64.next_up(), 0.0))), 1);
        assert_eq!(side_of_line(&a, &b, &still(v3(0.75, 0.25_f64.next_down(), 0.0))), -1);
        let c = still(v3(0.0, 1.0, 0.0));
        assert_eq!(side_of_plane(&a, &b, &c, &still(v3(0.1, 0.1, 1e-300))), -1);
        assert_eq!(side_of_plane(&a, &b, &c, &still(v3(0.1, 0.1, 0.0))), 0);
    }

    #[test]
    fn ties_go_to_the_solid_that_moves() {
        let on = v3(1.0, 1.0, 0.0);
        let moved = Nudged { at: on, push: ORIGIN, first: true };
        let (a, b) = (still(v3(0.0, 0.0, 0.0)), still(v3(2.0, 2.0, 0.0)));
        // the far tinier step has a smaller y than x, so the point leaves to the right
        assert_eq!(side_of_line(&a, &b, &moved), -1);
        let pushed = Nudged { at: on, push: v3(0.0, 1.0, 0.0), first: true };
        assert_eq!(side_of_line(&a, &b, &pushed), 1);
        assert!(is_before(&still(on), &moved) && !is_before(&moved, &still(on)));
    }
}
