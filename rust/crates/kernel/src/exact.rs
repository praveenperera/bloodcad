//! Answers about points that rounding cannot change

use crate::tolerance::{REACH, WIDE_HAIR};
use crate::vector::{ORIGIN, V3, v3};

/// A number kept without rounding, as a sum of floats that do not overlap, smallest first
///
/// Sums and products of these are exact (Shewchuk, "Adaptive precision floating-point arithmetic",
/// 1997), as long as nothing overflows or gets smaller than a float can hold. [`Settled`] rules out
/// both, as all numbers here come from there: each is a difference of two that are zero or have a size
/// between `LEAST` and `MOST`
#[derive(Clone, Debug, Default)]
struct Expansion {
    parts: Vec<f64>,
}

/// The sum rounded, and what rounding left over
#[inline]
fn two_sum(a: f64, b: f64) -> (f64, f64) {
    let x = a + b;
    let v = x - a;
    (x, (a - (x - v)) + (b - v))
}

/// The product rounded, and what rounding left over
#[inline]
fn two_product(a: f64, b: f64) -> (f64, f64) {
    // splits a float in two halves of its bits
    const SPLIT: f64 = 134_217_729.0;
    let x = a * b;
    let ca = SPLIT * a;
    let cb = SPLIT * b;
    let ah = ca - (ca - a);
    let bh = cb - (cb - b);
    let al = a - ah;
    let bl = b - bh;
    (x, al * bl - (((x - ah * bh) - al * bh) - ah * bl))
}

impl Expansion {
    /// The exact difference of two floats
    fn between(a: f64, b: f64) -> Self {
        let (x, y) = two_sum(a, -b);
        Self {
            parts: [y, x].into_iter().filter(|&p| p != 0.0).collect(),
        }
    }

    fn add(&mut self, b: f64) {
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

    fn plus(mut self, b: &Self) -> Self {
        b.parts.iter().for_each(|&x| self.add(x));
        self
    }

    fn minus(mut self, b: &Self) -> Self {
        b.parts.iter().for_each(|&x| self.add(-x));
        self
    }

    fn times(&self, b: &Self) -> Self {
        let mut sum = Self {
            parts: Vec::with_capacity(2 * self.parts.len() * b.parts.len()),
        };
        for &x in &self.parts {
            for &y in &b.parts {
                let (high, low) = two_product(x, y);
                sum.add(low);
                sum.add(high);
            }
        }
        sum
    }

    /// The closest float, or one next to it
    fn rounded(&self) -> f64 {
        self.parts.iter().sum::<f64>() + 0.0
    }

    /// The largest part comes last and outweighs all others
    fn sign(&self) -> Sign {
        self.parts.last().map_or(Sign::Zero, |&x| Sign::of(x))
    }
}

/// Which side of zero a number is on
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Sign {
    Minus,
    Zero,
    Plus,
}

impl Sign {
    #[inline]
    pub(crate) fn of(x: f64) -> Self {
        if x > 0.0 {
            Self::Plus
        } else if x < 0.0 {
            Self::Minus
        } else {
            Self::Zero
        }
    }

    /// -1, 0 or 1, to multiply with counts
    #[inline]
    pub(crate) fn count(self) -> i32 {
        match self {
            Self::Minus => -1,
            Self::Zero => 0,
            Self::Plus => 1,
        }
    }

    /// This one, or the next answer if this one says nothing
    fn or(self, next: impl FnOnce() -> Self) -> Self {
        if self == Self::Zero { next() } else { self }
    }
}

/// A vector without rounding
#[derive(Clone, Debug)]
struct Expansion3 {
    x: Expansion,
    y: Expansion,
    z: Expansion,
}

impl Expansion3 {
    fn between(a: V3, b: V3) -> Self {
        Self {
            x: Expansion::between(a.x, b.x),
            y: Expansion::between(a.y, b.y),
            z: Expansion::between(a.z, b.z),
        }
    }

    /// `a . (b x c)`
    fn triple(a: &Self, b: &Self, c: &Self) -> Expansion {
        let x = b.y.times(&c.z).minus(&b.z.times(&c.y)).times(&a.x);
        let y = b.z.times(&c.x).minus(&b.x.times(&c.z)).times(&a.y);
        let z = b.x.times(&c.y).minus(&b.y.times(&c.x)).times(&a.z);
        x.plus(&y).plus(&z)
    }
}

/// A corner of one of two solids. Ties are settled as if the solid that `moves` had gone an
/// imagined distance: a tiny step along `push`, and a step along `ASIDE` that is far tinier still
///
/// Every question about corners is the sign of a polynomial in the tiny step. Its terms are looked
/// at in order of size until one is not zero, so all answers fit one and the same moved solid
#[derive(Clone, Copy, Debug)]
pub(crate) struct Nudged {
    at: V3,
    push: V3,
    moves: bool,
}

/// The size below which a number counts as zero in every answer, 2^-305 or about 1.5e-92
///
/// The last bit of a larger one stands for 2^-357 or more. So products of three differences are whole
/// multiples of 2^-1071, which floats hold down to the last bit. Smaller numbers could lose bits
/// there, and with them the sign of an answer
const LEAST: f64 = f64::from_bits((1023 - 305) << 52);

/// The largest size of a number in an exact answer, 2^20. A solid ends at `REACH`, well before it
const MOST: f64 = 1_048_576.0;

/// A quick answer in floats counts only if it is farther than this from zero
///
/// To take what is below `LEAST` as zero changes an answer by 1e-77 at most, as differences are
/// below 2^21 and a volume sums six products of three. The 2^21 is twice `MOST`, which `MOST_AT` and
/// `MOST_PUSH` stay below. So the quick answers are also those for the settled points, without a look
/// at each number. This is far more too than what is lost where a product is smaller than any float
///
/// It holds for products of up to three differences. A question with more factors needs a margin of
/// its own
pub(crate) const UNSURE: f64 = 1e-70;

/// The farthest a point can be from zero along an axis: the reach of a solid and four of the widest
/// hairs
const MOST_AT: f64 = REACH + 4.0 * WIDE_HAIR;

/// The most that a push has along an axis. It is a normal of length 1, or in a hull a way of no more
/// than that and a billionth
const MOST_PUSH: f64 = 1.0 + 2e-9;

/// The number that all answers take for this one
fn settle(x: f64) -> f64 {
    // the sign of a zero stays
    if x.abs() < LEAST { 0.0 * x } else { x }
}

/// The place that all answers take for a point. What is smaller than `LEAST` is zero there
pub(crate) fn settled(p: V3) -> V3 {
    v3(settle(p.x), settle(p.y), settle(p.z))
}

/// A direction that no edge of a model has by intent
const ASIDE: V3 = v3(0.537_691_2, 0.261_847_3, 0.801_463_9);

impl Nudged {
    /// A corner that moves, for a push in millimeters per tiny step
    #[inline]
    pub(crate) fn moving(at: V3, push: V3) -> Self {
        Self::new(at, push, true)
    }

    /// A corner of the solid that stays
    #[inline]
    pub(crate) fn still(at: V3) -> Self {
        Self::new(at, ORIGIN, false)
    }

    #[inline]
    fn new(at: V3, push: V3, moves: bool) -> Self {
        let is_within = |p: V3, most: f64| [p.x, p.y, p.z].iter().all(|x| x.abs() <= most);
        debug_assert!(is_within(at, MOST_AT), "{at:?} is out of reach");
        debug_assert!(is_within(push, MOST_PUSH), "{push:?} is no push");
        Self { at, push, moves }
    }

    fn aside(self) -> V3 {
        if self.moves { ASIDE } else { ORIGIN }
    }
}

/// A corner as every exact answer takes it: no number is above `MOST`, and none is below `LEAST` but
/// zero
///
/// Exact answers are proven for such corners, and an [`Arm`] can only be made between them. So this
/// holds wherever a corner comes from, also in a release
struct Settled {
    at: V3,
    push: V3,
    aside: V3,
}

impl Settled {
    fn of(p: Nudged) -> Self {
        let own = |p: V3| {
            let is_within = [p.x, p.y, p.z].iter().all(|x| x.abs() <= MOST);
            assert!(is_within, "{p:?} is out of reach of an exact answer");
            settled(p)
        };
        Self {
            at: own(p.at),
            push: own(p.push),
            aside: p.aside(),
        }
    }
}

/// The way from one corner to another: as it is, how it changes with the tiny step, and with the
/// tinier one
struct Arm {
    at: Expansion3,
    push: Expansion3,
    aside: Expansion3,
}

impl Arm {
    /// The way from `b` to `a`
    fn between(a: &Settled, b: &Settled) -> Self {
        Self {
            at: Expansion3::between(a.at, b.at),
            push: Expansion3::between(a.push, b.push),
            aside: Expansion3::between(a.aside, b.aside),
        }
    }

    fn part(&self, aside: bool, step: bool) -> &Expansion3 {
        if aside {
            &self.aside
        } else if step {
            &self.push
        } else {
            &self.at
        }
    }
}

/// Whether `a` comes before `b` along x
#[inline]
pub(crate) fn is_before(a: Nudged, b: Nudged) -> bool {
    let (at, push) = (b.at.x - a.at.x, b.push.x - a.push.x);
    if at.abs() > UNSURE {
        at > 0.0
    } else if at == 0.0 && push.abs() > UNSURE {
        push > 0.0
    } else if at == 0.0 && push == 0.0 {
        a.aside().x < b.aside().x
    } else {
        settled_before(a, b)
    }
}

/// The same for points that are less than `UNSURE` apart, but not in one place
#[cold]
fn settled_before(a: Nudged, b: Nudged) -> bool {
    let along = |p: Nudged| [settle(p.at.x), settle(p.push.x), p.aside().x];
    along(a) < along(b)
}

/// The sign of `(b - a) x (p - a)` in the x-y plane: plus if `p` lies left of the line from `a` to
/// `b`
#[inline]
pub(crate) fn side_of_line(a: Nudged, b: Nudged, p: Nudged) -> Sign {
    let l = (b.at.x - a.at.x) * (p.at.y - a.at.y);
    let r = (b.at.y - a.at.y) * (p.at.x - a.at.x);
    if (l - r).abs() > 4e-16 * (l.abs() + r.abs()) + UNSURE {
        Sign::of(l - r)
    } else {
        exact_side_of_line(a, b, p)
    }
}

#[cold]
fn exact_side_of_line(a: Nudged, b: Nudged, p: Nudged) -> Sign {
    let cross = |a: &Expansion3, b: &Expansion3| a.x.times(&b.y).minus(&a.y.times(&b.x));
    let [a, b, p] = [a, b, p].map(Settled::of);
    let u = Arm::between(&b, &a);
    let v = Arm::between(&p, &a);
    let both = |x: Expansion, y: Expansion| x.plus(&y).sign();
    cross(&u.at, &v.at)
        .sign()
        .or(|| both(cross(&u.push, &v.at), cross(&u.at, &v.push)))
        .or(|| cross(&u.push, &v.push).sign())
        .or(|| both(cross(&u.aside, &v.at), cross(&u.at, &v.aside)))
        .or(|| both(cross(&u.aside, &v.push), cross(&u.push, &v.aside)))
}

/// Six times the volume of the tetrahedron: `(a - d) . ((b - d) x (c - d))` in floats, and a bound
/// on its error, also for the settled points
#[inline]
fn volume_near(a: V3, b: V3, c: V3, d: V3) -> (f64, f64) {
    let u = a - d;
    let v = b - d;
    let w = c - d;
    let det = u.x * (v.y * w.z - v.z * w.y)
        + u.y * (v.z * w.x - v.x * w.z)
        + u.z * (v.x * w.y - v.y * w.x);
    let size = u.x.abs() * ((v.y * w.z).abs() + (v.z * w.y).abs())
        + u.y.abs() * ((v.z * w.x).abs() + (v.x * w.z).abs())
        + u.z.abs() * ((v.x * w.y).abs() + (v.y * w.x).abs());
    (det, 9e-16 * size + UNSURE)
}

/// Terms of the polynomial in `volume_term`
const TERMS: u32 = 7;

/// `(a - d) . ((b - d) x (c - d))` without rounding, one term of the polynomial at a time
///
/// Terms 0 to 3 go with powers of the tiny step, and 4 to 6 with the tinier one times such powers.
/// The tinier step moves all corners of a solid alike, so its square cancels out
fn volume_term([u, v, w]: &[Arm; 3], term: u32) -> Expansion {
    let mut sum = Expansion::default();
    // each arm counts as it is, with its change by the tiny step, or once with its change by the
    // tinier
    for aside in 0..4 {
        if (aside < 3) != (term > 3) {
            continue;
        }
        for steps in 0u32..8 {
            let is_step = |arm: u32| steps >> arm & 1 == 1;
            if aside < 3 && is_step(aside) || steps.count_ones() != term % 4 {
                continue;
            }
            let part = |arm: &Arm, i: u32| arm.part(aside == i, is_step(i)).clone();
            sum = sum.plus(&Expansion3::triple(&part(u, 0), &part(v, 1), &part(w, 2)));
        }
    }
    sum
}

/// The sign of `(a - d) . ((b - d) x (c - d))`
#[inline]
pub(crate) fn side_of_plane(a: Nudged, b: Nudged, c: Nudged, d: Nudged) -> Sign {
    let (det, slack) = volume_near(a.at, b.at, c.at, d.at);
    if det.abs() > slack {
        Sign::of(det)
    } else {
        exact_side_of_plane(a, b, c, d)
    }
}

#[cold]
fn exact_side_of_plane(a: Nudged, b: Nudged, c: Nudged, d: Nudged) -> Sign {
    let d = Settled::of(d);
    let arms = [a, b, c].map(|p| Arm::between(&Settled::of(p), &d));
    (0..TERMS)
        .map(|term| volume_term(&arms, term).sign())
        .find(|&s| s != Sign::Zero)
        .unwrap_or(Sign::Zero)
}

/// Where the line from `from` to `to` meets the plane of `a b c`
///
/// Rounded once from the exact place, or from where it tends to as the imagined move gets smaller
pub(crate) fn meet_plane(from: Nudged, to: Nudged, face: [Nudged; 3]) -> V3 {
    let [a, b, c] = face.map(|p| p.at);
    let (low, slack_low) = volume_near(a, b, c, from.at);
    let (high, slack_high) = volume_near(a, b, c, to.at);
    let is_sure = slack_low + slack_high < 1e-13 * (low - high).abs();
    let (t, rest) = if is_sure {
        (low / (low - high), high / (high - low))
    } else {
        exact_shares(from, to, face)
    };
    let d = to.at - from.at;
    // measuring from the nearer end keeps the place exact at both ends
    if t < 0.5 {
        from.at + d * t
    } else {
        to.at - d * rest
    }
}

/// Which share of the way from `from` to `to` lies before the plane, and which behind it
#[cold]
fn exact_shares(from: Nudged, to: Nudged, face: [Nudged; 3]) -> (f64, f64) {
    let (from, to) = (Settled::of(from), Settled::of(to));
    let face = face.map(Settled::of);
    let lows = face.each_ref().map(|p| Arm::between(p, &from));
    let highs = face.each_ref().map(|p| Arm::between(p, &to));
    for term in 0..TERMS {
        let l = volume_term(&lows, term);
        let h = volume_term(&highs, term);
        let d = l.clone().minus(&h);
        if d.sign() != Sign::Zero {
            return (l.rounded() / d.rounded(), -h.rounded() / d.rounded());
        }
    }
    (0.5, 0.5)
}

#[cfg(test)]
mod tests;
