//! Movements of two boxes against what arithmetic says about them
//!
//! The largest ball that fits into two boxes is the answer of a linear program with four unknowns, its middle and its
//! radius. When a box moves by some way, that radius changes by at most half of it. So a few places on a way tell the
//! radius on all of it, and nothing here is shared with the judge

use std::array::from_fn;
use std::f64::consts::PI;

use rayon::prelude::*;

use crate::asking::told;
use crate::dice::Dice;
use crate::shapes::{P, Shape};
use crate::ways::finer;

/// A ball with this radius in both is an overlap for the judge at any place that it looks at, up to a hundredth
const HIT: f64 = 0.005;

/// What the judge promises for all places between them
const DEEP: f64 = 0.01;

/// For the rounding of files to 32 bits
const ROUND: f64 = 0.0002;

fn dot(a: P, b: P) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: P, b: P) -> P {
    from_fn(|k| a[(k + 1) % 3] * b[(k + 2) % 3] - a[(k + 2) % 3] * b[(k + 1) % 3])
}

fn along(p: P, way: P, far: f64) -> P {
    from_fn(|k| p[k] + way[k] * far)
}

fn less(a: P, b: P) -> P {
    along(a, b, -1.0)
}

fn unit(a: P) -> P {
    a.map(|x| x / dot(a, a).sqrt())
}

/// Around an axis through the origin
fn turned(p: P, axis: P, degrees: f64) -> P {
    let (sin, cos) = (degrees * PI / 180.0).sin_cos();
    let (side, up) = (cross(axis, p), dot(axis, p) * (1.0 - cos));
    from_fn(|k| p[k] * cos + side[k] * sin + axis[k] * up)
}

/// A box that lies anywhere
#[derive(Clone, Copy, Debug)]
struct Cuboid {
    middle: P,
    axes: [P; 3],
    half: P,
}

impl Cuboid {
    fn corner(&self, signs: usize) -> P {
        (0..3).fold(self.middle, |p, k| {
            let side = if signs >> k & 1 == 1 { 1.0 } else { -1.0 };
            along(p, self.axes[k], side * self.half[k])
        })
    }

    /// Each side as its outer normal and how far out it is
    fn sides(&self) -> [(P, f64); 6] {
        from_fn(|k| {
            let n = self.axes[k / 2].map(|x| if k % 2 == 0 { x } else { -x });
            (n, dot(n, self.middle) + self.half[k / 2])
        })
    }

    /// The radius of the largest ball in both. Less than 0 says how much both would have to grow to touch
    fn ball(&self, other: &Self) -> f64 {
        let mut sides = [([0.0; 3], 0.0); 12];
        sides[..6].copy_from_slice(&self.sides());
        sides[6..].copy_from_slice(&other.sides());
        // near this place, so that nothing is lost by rounding
        let sides = sides.map(|(n, d)| (n, d - dot(n, other.middle)));
        let mut best = f64::NEG_INFINITY;
        // the best place is where four sides stop it, `n p + r = d` for each
        for i in 0..12 {
            for j in i + 1..12 {
                for k in j + 1..12 {
                    let [a, b, c] = [i, j, k].map(|x| sides[x]);
                    let (u, v) = (less(b.0, a.0), less(c.0, a.0));
                    let w = cross(u, v);
                    for l in k + 1..12 {
                        let d = sides[l];
                        let t = less(d.0, a.0);
                        let size = dot(w, t);
                        if size.abs() < 1e-9 {
                            continue;
                        }
                        let (e, f, g) = (b.1 - a.1, c.1 - a.1, d.1 - a.1);
                        let (vt, tu) = (cross(v, t), cross(t, u));
                        let p: P = from_fn(|x| (vt[x] * e + tu[x] * f + w[x] * g) / size);
                        let r = a.1 - dot(a.0, p);
                        if r > best && sides.iter().all(|(n, d)| dot(*n, p) + r <= d + 1e-9) {
                            best = r;
                        }
                    }
                }
            }
        }
        best
    }
}

/// A box, or one without the corner beyond a place on two of its axes, which leaves an edge that goes inward
#[derive(Clone, Copy, Debug)]
struct Body {
    whole: Cuboid,
    notch: Option<[f64; 2]>,
}

impl Body {
    /// Boxes that fill it together
    fn pieces(&self) -> Vec<Cuboid> {
        let Some(notch) = self.notch else {
            return vec![self.whole];
        };
        let cut = |k: usize| {
            let (half, mut piece) = (self.whole.half[k], self.whole);
            piece.half[k] = (notch[k] + half) / 2.0;
            piece.middle = along(piece.middle, piece.axes[k], (notch[k] - half) / 2.0);
            piece
        };
        vec![cut(0), cut(1)]
    }

    /// The triangles, each cut into four parts so many times
    fn shape(&self, times: usize) -> Shape {
        let [x, y, z] = self.whole.half;
        let mut outline = vec![[-x, -y], [x, -y]];
        match self.notch {
            None => outline.push([x, y]),
            Some([u, v]) => outline.extend([[x, v], [u, v], [u, y]]),
        }
        outline.push([-x, y]);
        let at = |[u, v]: [f64; 2], w: f64| {
            let axes = self.whole.axes;
            along(
                along(along(self.whole.middle, axes[0], u), axes[1], v),
                axes[2],
                w,
            )
        };
        let mut out = Shape::new();
        for (k, &p) in outline.iter().enumerate() {
            let q = outline[(k + 1) % outline.len()];
            out.extend([
                [at(p, -z), at(q, -z), at(q, z)],
                [at(p, -z), at(q, z), at(p, z)],
            ]);
        }
        // the corner that goes inward sees all others, and so does the last one of a box
        let fan = if self.notch.is_some() { 3 } else { 0 };
        for k in 1..outline.len() - 1 {
            let [a, b, c] = [0, k, k + 1].map(|i| outline[(fan + i) % outline.len()]);
            out.extend([
                [at(a, z), at(b, z), at(c, z)],
                [at(a, -z), at(c, -z), at(b, -z)],
            ]);
        }
        (0..times).fold(out, |shape, _| finer(&shape))
    }

    /// The largest ball in one piece of each. A ball in two pieces of one body at once can be a little larger
    fn ball(&self, other: &Self) -> f64 {
        let theirs = other.pieces();
        self.pieces()
            .iter()
            .flat_map(|a| theirs.iter().map(|b| a.ball(b)))
            .fold(f64::NEG_INFINITY, f64::max)
    }
}

impl Cuboid {
    /// The square of the distance to a place
    fn far2(&self, p: P) -> f64 {
        let q = less(p, self.middle);
        (0..3)
            .map(|k| (dot(q, self.axes[k]).abs() - self.half[k]).max(0.0).powi(2))
            .sum()
    }

    fn edges(&self) -> [[P; 2]; 12] {
        let from = |k: usize| {
            (0..8)
                .filter(move |c| c >> k & 1 == 0)
                .map(move |c| (c, c | 1 << k))
        };
        let mut all = (0..3).flat_map(from);
        from_fn(|_| {
            let (a, b) = all.next().expect("a box has 12 edges");
            [self.corner(a), self.corner(b)]
        })
    }

    /// How far apart two boxes are that share nothing. A corner is closest to a box, or an edge to an edge
    fn apart(&self, other: &Self) -> f64 {
        let corners = (0..8).map(|k| self.far2(other.corner(k)).min(other.far2(self.corner(k))));
        let theirs = other.edges();
        let edges = self
            .edges()
            .into_iter()
            .flat_map(|e| theirs.map(|f| lines_apart2(e, f)));
        corners.chain(edges).fold(f64::INFINITY, f64::min).sqrt()
    }
}

/// The square of the distance of two lines where both are closest between their ends. Ends are looked at elsewhere
fn lines_apart2([a, b]: [P; 2], [c, d]: [P; 2]) -> f64 {
    let (u, v, w) = (less(b, a), less(d, c), less(a, c));
    let (uu, uv, vv, uw, vw) = (dot(u, u), dot(u, v), dot(v, v), dot(u, w), dot(v, w));
    let size = uu * vv - uv * uv;
    if size <= 1e-12 * uu * vv {
        return f64::INFINITY;
    }
    let (s, t) = ((uv * vw - vv * uw) / size, (uu * vw - uv * uw) / size);
    if !(0.0..=1.0).contains(&s) || !(0.0..=1.0).contains(&t) {
        return f64::INFINITY;
    }
    let gap = less(along(a, u, s), along(c, v, t));
    dot(gap, gap)
}

/// A turn around a line and a straight way, both at once
#[derive(Clone, Copy, Debug)]
struct Way {
    at: P,
    axis: usize,
    degrees: f64,
    slide: P,
}

impl Way {
    fn place(&self, c: &Cuboid, share: f64) -> Cuboid {
        let axis = from_fn(|k| f64::from(u8::from(k == self.axis)));
        let turn = |p: P| turned(p, axis, self.degrees * share);
        let middle = along(turn(less(c.middle, self.at)), self.at, 1.0);
        Cuboid {
            middle: along(middle, self.slide, share),
            axes: c.axes.map(turn),
            half: c.half,
        }
    }

    fn line(&self) -> String {
        let [x, y, z] = self.slide;
        let turn = if self.degrees == 0.0 {
            String::new()
        } else {
            let (name, u, v) = [("x", 1, 2), ("y", 0, 2), ("z", 0, 1)][self.axis];
            let (u, v) = (self.at[u], self.at[v]);
            format!(" turn {} around {name} {u} {v}", self.degrees)
        };
        let slide = if self.slide == [0.0; 3] {
            String::new()
        } else {
            format!(" slide {x} {y} {z}")
        };
        format!("a{turn}{slide}")
    }

    /// The most that a place of a box moves
    fn long(&self, c: &Cuboid) -> f64 {
        let far = (0..8)
            .map(|k| {
                let mut p = less(c.corner(k), self.at);
                p[self.axis] = 0.0;
                dot(p, p).sqrt()
            })
            .fold(0.0, f64::max);
        far * self.degrees.abs() * PI / 180.0 + dot(self.slide, self.slide).sqrt()
    }

    /// The share of the way at which something grows to a level first. For each mm of the way it grows by at most `rate`,
    /// and what is less than a thousandth of a mm of the way can be missed
    ///
    /// On a straight way it has to grow up to one place and fall from there on, as the ball and the closeness of two boxes
    /// without hollows do
    fn first(&self, a: &Cuboid, level: f64, rate: f64, of: impl Fn(&Cuboid) -> f64) -> Option<f64> {
        let of = |share: f64| of(&self.place(a, share));
        if self.degrees == 0.0 {
            return first_on_a_hill(of, level);
        }
        let long = self.long(a);
        let mut share = 0.0;
        loop {
            let missing = level - of(share);
            if missing <= 0.0 {
                return Some(share);
            }
            if share >= 1.0 {
                return None;
            }
            share = (share + (missing / rate).max(0.0008) / long).min(1.0);
        }
    }
}

fn first_on_a_hill(of: impl Fn(f64) -> f64, level: f64) -> Option<f64> {
    let (mut low, mut high) = (0.0_f64, 1.0_f64);
    let mut top = if of(0.0) >= of(1.0) { 0.0 } else { 1.0 };
    for _ in 0..100 {
        let (p, q) = (low + (high - low) * 0.45, low + (high - low) * 0.55);
        let (r, s) = (of(p), of(q));
        let better = if r > s { p } else { q };
        if r.max(s) > of(top) {
            top = better;
        }
        if r > s { high = q } else { low = p }
    }
    if of(top) < level {
        return None;
    }
    let (mut free, mut hit) = (0.0, top);
    if of(free) >= level {
        return Some(0.0);
    }
    for _ in 0..50 {
        let middle = (free + hit) / 2.0;
        if of(middle) >= level {
            hit = middle;
        } else {
            free = middle;
        }
    }
    Some(hit)
}

/// Two boxes and a way of the first one, on which they come about as close as was rolled
struct Scene {
    a: Body,
    b: Body,
    way: Way,
    /// The gap to keep
    least: f64,
    finer: usize,
}

struct Roller(Dice);

impl Roller {
    fn between(&mut self, low: f64, high: f64) -> f64 {
        low + (high - low) * self.0.roll(1_000_001) as f64 / 1e6
    }

    /// As often between 0.01 and 0.1 as between 10 and 100
    fn size(&mut self, low: f64, high: f64) -> f64 {
        let x = self.between(low.ln(), high.ln()).exp();
        // a number that a file keeps nearly as it is
        (x * 1024.0).ceil() / 1024.0
    }

    fn way(&mut self) -> P {
        unit(from_fn(|_| self.between(-1.0, 1.0) + 1e-3))
    }

    fn lean(&mut self) -> [P; 3] {
        let (axis, degrees) = (self.way(), self.between(0.0, 180.0));
        from_fn(|k| turned(from_fn(|i| f64::from(u8::from(i == k))), axis, degrees))
    }

    fn cuboid(&mut self, axes: [P; 3]) -> Cuboid {
        let mut half = [
            self.size(0.02, 2.0) / 2.0,
            self.size(0.5, 20.0) / 2.0,
            self.size(0.5, 20.0) / 2.0,
        ];
        half.rotate_left(self.0.roll(3));
        Cuboid {
            middle: [0.0; 3],
            axes,
            half,
        }
    }

    /// With a notch each second time
    fn body(&mut self, whole: Cuboid) -> Body {
        let notch =
            (self.0.roll(2) == 0).then(|| [0, 1].map(|k| whole.half[k] * self.between(-0.9, 0.9)));
        Body { whole, notch }
    }

    fn scene(&mut self) -> Scene {
        let straight = from_fn(|k| from_fn(|i| f64::from(u8::from(i == k))));
        // some are twins that meet along one of their axes, so that none of their sides goes through another one
        let twin = (self.0.roll(5) == 0).then(|| self.0.roll(3));
        // and half of the others lie in line where they meet
        let is_in_line = twin.is_some() || self.0.roll(2) == 0;
        let axes = if self.0.roll(2) == 0 {
            straight
        } else {
            self.lean()
        };
        let mut a = self.cuboid(axes);
        let long = self.size(0.01, 1000.0);
        let mut way = Way {
            at: [0.0; 3],
            axis: self.0.roll(3),
            degrees: 0.0,
            slide: [0.0; 3],
        };
        // along an edge, along a face or anywhere
        let toward = match twin.map_or_else(|| self.0.roll(3), |_| 0) {
            0 => a.axes[twin.unwrap_or_else(|| self.0.roll(3))],
            1 => {
                let (k, turn) = (self.0.roll(3), self.between(0.0, 360.0));
                turned(a.axes[k], a.axes[(k + 1) % 3], turn)
            }
            _ => self.way(),
        };
        let kind = self.0.roll(4);
        if kind < 2 {
            way.slide = toward.map(|x| x * long);
        } else {
            let far = self.size(1.0, 60.0);
            let turn = (long / far * 180.0 / PI).min(360.0);
            way.degrees = if self.0.roll(2) == 0 { turn } else { -turn };
            let side = self.between(0.0, 2.0 * PI);
            way.at[(way.axis + 1) % 3] = far * side.cos();
            way.at[(way.axis + 2) % 3] = far * side.sin();
            if kind == 3 {
                way.slide = toward.map(|x| x * self.size(0.01, 10.0));
            }
        }
        // where the first one is at some share, the other one is pushed out until just so much is shared
        let share = self.between(0.0, 1.0);
        let there = way.place(&a, share);
        let axes = if is_in_line { there.axes } else { self.lean() };
        let mut b = self.cuboid(axes);
        let push = match twin.map_or_else(|| self.0.roll(3), |_| 0) {
            0 => there.axes[twin.unwrap_or_else(|| self.0.roll(3))],
            1 => b.axes[self.0.roll(3)],
            _ => self.way(),
        };
        let wish = match self.0.roll(6) {
            0 => 0.0,
            1 => self.between(-0.02, 0.0),
            2 => self.between(0.0, 0.02),
            3 => self.between(-1.0, 0.0),
            _ => self.between(0.0, 1.0),
        };
        let inside: P = from_fn(|k| self.between(-1.0, 1.0) * there.half[k]);
        b.middle = (0..3).fold(there.middle, |p, k| along(p, there.axes[k], inside[k]));
        if is_in_line {
            // sides in one plane, which face the same way or each other
            for k in 0..3 {
                if self.0.roll(2) == 0 {
                    b.half[k] = there.half[k];
                }
                let far = match self.0.roll(4) {
                    0 => there.half[k] - b.half[k],
                    1 => b.half[k] - there.half[k],
                    2 => there.half[k] + b.half[k],
                    _ => continue,
                };
                let now = dot(less(b.middle, there.middle), there.axes[k]);
                b.middle = along(b.middle, there.axes[k], far - now);
            }
        }
        if twin.is_some() {
            (b.half, b.middle) = (there.half, there.middle);
        }
        let begin = b.middle;
        let (mut near, mut out) = (0.0, 80.0);
        for _ in 0..60 {
            let middle = (near + out) / 2.0;
            b.middle = along(begin, push, middle);
            if there.ball(&b) > wish {
                near = middle;
            } else {
                out = middle;
            }
        }
        if self.0.roll(2) == 0 {
            (a.middle, b.middle) = (less(a.middle, way.at), less(b.middle, way.at));
            way.at = [0.0; 3];
        }
        // what is left at the closest place that was looked at, or a little more or less
        let least = if wish < 0.0 {
            let gap = way.place(&a, share).apart(&b);
            let more = [0.0, self.between(-0.03, 0.03), self.between(-0.5, 0.5)][self.0.roll(3)];
            gap + more
        } else {
            self.size(0.02, 1.0)
        };
        // most begin with that much. A notch only leaves more
        let least = least.min(a.apart(&b) * self.between(0.3, 1.02)).max(0.02);
        Scene {
            a: self.body(a),
            b: self.body(b),
            way,
            least,
            finer: self.0.roll(3),
        }
    }
}

/// What a line begins with, and the mm or degrees that it tells after `after`
struct Said {
    word: String,
    after: Option<f64>,
    whole: String,
}

fn answers(s: &Scene) -> [Said; 3] {
    let parts = [("a", s.a.shape(s.finer)), ("b", s.b.shape(s.finer))];
    let line = s.way.line();
    let least = s.least;
    let all = told(
        &parts,
        &format!("free {line}\nstopped {line}\nfree {line} min {least}"),
    );
    ["1 free", "2 stopped", "3 free"].map(|kind| {
        let rows: Vec<&str> = all.lines().collect();
        let k = rows
            .iter()
            .position(|l| l.contains(&format!(" {kind} a ")))
            .unwrap_or_else(|| panic!("no answer to `{kind} {line}` in\n{all}"));
        let what = rows[k + 1];
        let number = what
            .split(" after ")
            .nth(1)
            .and_then(|x| x.split(' ').next())
            .and_then(|x| x.parse().ok());
        Said {
            word: rows[k][..4].trim().to_owned(),
            after: number.filter(|_| what.contains("runs into")),
            whole: what.trim().to_owned(),
        }
    })
}

/// What was asked, and how often the judge said something else
#[derive(Clone, Copy, Debug, Default)]
struct Tally {
    /// They share more than what is promised to be found, or come closer
    hits: usize,
    /// They never share what counts at a place that is looked at
    misses: usize,
    /// Neither, so both answers are right
    between: usize,
    not_told: usize,
}

impl Tally {
    fn add(&mut self, soon: Option<f64>, late: Option<f64>) {
        match (soon, late) {
            (_, Some(_)) => self.hits += 1,
            (None, None) => self.misses += 1,
            (Some(_), None) => self.between += 1,
        }
    }

    fn with(self, b: &Self) -> Self {
        Self {
            hits: self.hits + b.hits,
            misses: self.misses + b.misses,
            between: self.between + b.between,
            not_told: self.not_told + b.not_told,
        }
    }
}

/// The counts for ways without and with a smallest gap, and what is wrong about the answers for one pair
fn compared(number: u64) -> ([Tally; 2], Option<String>) {
    let mut roller = Roller(Dice(number.wrapping_mul(0x9e37_79b9)));
    // parts that begin in each other have no way
    let s = loop {
        let s = roller.scene();
        if s.a.ball(&s.b) < HIT * 0.9 {
            break s;
        }
    };
    let (ours, theirs) = (s.a.pieces(), s.b.pieces());
    // each piece of one with each of the other, as only two boxes come closer up to one place and then go away again
    let first = |level: f64, rate: f64, of: &dyn Fn(&Cuboid, &Cuboid) -> f64| {
        ours.iter()
            .flat_map(|a| theirs.iter().map(move |b| (a, b)))
            .filter_map(|(a, b)| s.way.first(a, level, rate, |a| of(a, b)))
            .reduce(f64::min)
    };
    let ball = |level| first(level, 0.5, &Cuboid::ball);
    // a ball that lies in two pieces at once is in none of them, so there every touch may be told
    let least = if ours.len() + theirs.len() > 2 {
        -ROUND
    } else {
        HIT * 0.99 - ROUND
    };
    let (soon, late) = (ball(least), ball(DEEP + ROUND));
    let close = |least: f64| {
        first(-least, 1.0, &|a, b| {
            if a.ball(b) >= 0.0 { 0.0 } else { -a.apart(b) }
        })
    };
    let (near, nearer) = (close(s.least + ROUND), close(s.least - DEEP - ROUND));
    let [free, stopped, kept] = answers(&s);
    let mut out = [Tally::default(); 2];
    out[0].add(soon, late);
    out[1].add(near, nearer);
    // what parts at rest share counts from 0.0004 mm on. A movement that begins with that and calls it a touch is not told
    let begins = s.a.ball(&s.b);
    for (k, said) in [(0, &free), (0, &stopped), (1, &kept)] {
        out[k].not_told += usize::from(said.word == "????" && begins <= 0.0);
    }
    // the number that is told may be a tenth more than the truth
    let told = free
        .whole
        .split(" come as close as ")
        .nth(1)
        .and_then(|x| x.split(' ').next()?.parse::<f64>().ok());
    let is_closer = |told: f64| told > 0.01 && close(told * 0.85).is_some();
    let nothing = stopped.whole.contains("nothing stops it") && stopped.word == "FAIL";
    let unit = if s.way.degrees == 0.0 {
        dot(s.way.slide, s.way.slide).sqrt()
    } else {
        s.way.degrees.abs()
    };
    // where it is told has to lie between both
    // a line tells three digits, and what is above steps by 0.0008 mm
    let slack = |at: f64| 0.0006 + at * 1e-5 + 0.002 * unit / s.way.long(&s.a.whole);
    let is_early = |at: f64| soon.is_none_or(|soon| at < soon * unit - slack(at));
    let is_late = |at: f64| late.is_some_and(|late| at > late * unit + slack(at));
    let off: Vec<&str> = [
        (late.is_some() && free.word == "ok", "MISSED by free"),
        (late.is_some() && nothing, "MISSED by stopped"),
        (
            begins > 0.0005 && (free.word == "ok" || stopped.word == "ok"),
            "BEGINS in each other",
        ),
        (nearer.is_some() && kept.word == "ok", "MISSED by min"),
        (soon.is_none() && free.word == "FAIL", "FALSE ALARM of free"),
        (
            soon.is_none() && stopped.word == "ok",
            "FALSE ALARM of stopped",
        ),
        (near.is_none() && kept.word == "FAIL", "FALSE ALARM of min"),
        (told.is_some_and(is_closer), "CLOSER than free tells"),
        (stopped.after.is_some_and(is_early), "stopped TOO SOON"),
        (stopped.after.is_some_and(is_late), "stopped TOO LATE"),
    ]
    .iter()
    .filter_map(|&(is_off, what)| is_off.then_some(what))
    .collect();
    let said = (!off.is_empty()).then(|| {
        let all = [soon, late, near, nearer].map(|x| x.map(|x| x * unit));
        let rows = [free, stopped, kept].map(|s| format!("\n  {} {}", s.word, s.whole));
        format!(
            "{number}: {} ({:?} mm)\n  {} min {}\n  {all:?}, finer {}{}\n",
            off.join(", "),
            s.way.long(&s.a.whole),
            s.way.line(),
            s.least,
            s.finer,
            rows.concat()
        )
    });
    (out, said)
}

#[test]
fn boxes_on_random_ways_meet_where_arithmetic_says() {
    // `PAIRS=100000 SEED=7` tries others
    let number = |name: &str, usual: u64| {
        std::env::var(name).map_or(usual, |n| n.parse().expect("it is a number"))
    };
    let (seed, pairs) = (number("SEED", 0), number("PAIRS", 1000));
    let all: Vec<_> = (0..pairs)
        .into_par_iter()
        .map(|k| compared((seed << 32) + k + 1))
        .collect();
    let off: Vec<&str> = all.iter().filter_map(|(_, s)| s.as_deref()).collect();
    let sums = [0, 1].map(|k| {
        all.iter()
            .fold(Tally::default(), |sum, (t, _)| sum.with(&t[k]))
    });
    println!("{sums:?}, {} off", off.len());
    assert!(off.is_empty(), "{}", off.join("\n"));
    for t in sums {
        assert!(t.hits.min(t.misses) * 12 > pairs as usize, "{t:?}");
        assert!(t.not_told * 100 < pairs as usize, "{t:?}");
    }
}
