//! How far a smooth loft swells, dips or swings past its outlines

use crate::budget;
use crate::flat_hull::hull_of;
use crate::tolerance::{JOIN, SPECK};
use crate::vector::{ORIGIN, V3, v3};

/// How far a smooth loft may leave the range of its outlines before it is refused, in mm
pub const LOFT_BULGE: f64 = 0.1;

/// How often a piece of a cubic is halved. After that it is as good as straight
const HALVINGS: usize = 24;

/// What a look at one cubic counts against the budget. Most are in range at once
const CUBIC_STEPS: usize = 8;

/// The place that lies farthest beyond the outlines, and by how much
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Bulge {
    pub(crate) at: V3,
    pub(crate) by: f64,
}

/// One of the outlines, or a tip as a ring of equal points
#[derive(Clone, Copy)]
pub(crate) struct Ring<'a> {
    pub(crate) points: &'a [V3],
    pub(crate) is_tip: bool,
}

/// The least and the most of something
#[derive(Clone, Copy)]
struct Range {
    least: f64,
    most: f64,
}

impl Range {
    const EMPTY: Self = Self {
        least: f64::INFINITY,
        most: f64::NEG_INFINITY,
    };

    fn with(self, x: f64) -> Self {
        Self {
            least: self.least.min(x),
            most: self.most.max(x),
        }
    }
}

/// How far a point may be from the middle of its loop
#[derive(Clone, Copy)]
struct Reach {
    low: f64,
    high: f64,
}

/// What the outlines of a loft allow for the surface between them
///
/// A smooth curve through two equal outlines has to swell before it can lean in to the third. So
/// the size of each ring between the outlines, its place, and how far its sides reach are compared
/// with those of all outlines
pub(crate) struct LoftReach {
    /// Points in each loop of a ring
    outline: Vec<usize>,
    /// For each point
    reach: Vec<Reach>,
    /// Two ways across the loft if all outlines are parallel. Others lie on a bent path, which has
    /// no sides
    across: Option<[V3; 2]>,
    /// For each loop, how far its middle goes along both ways across
    swings: Vec<[Range; 2]>,
    /// For parallel outlines, how far their points reach in a direction: along the loft both ways,
    /// and square to each side of the smallest convex shape around all of them as seen from the end
    sides: Vec<Limit>,
    worst: Option<Bulge>,
}

/// The four control points of a cubic
pub(crate) type Cubic = [V3; 4];

/// A limit for the vectors that a cubic passes
#[derive(Clone, Copy)]
enum Limit {
    Longer(f64),
    Shorter(f64),
    /// Along a way of length one
    Beyond(V3, f64),
}

impl Limit {
    /// By how much a vector is out of the limit
    fn excess(self, v: V3) -> f64 {
        match self {
            Self::Longer(most) => v.len() - most,
            Self::Shorter(least) => least - v.len(),
            Self::Beyond(way, most) => v.dot(way) - most,
        }
    }

    /// No vector on the cubic is out of the limit by more than this
    fn bound(self, [a, b, c, d]: Cubic) -> f64 {
        match self {
            Self::Shorter(least) => {
                // along any one direction the control points tell how short the vectors may get
                let way = a + d + (b + c) * 3.0;
                if way.len() > 0.0 {
                    let u = way.unit();
                    let short = a.dot(u).min(b.dot(u)).min(c.dot(u)).min(d.dot(u));
                    least - short.max(0.0)
                } else {
                    least
                }
            }
            Self::Longer(_) | Self::Beyond(..) => self
                .excess(a)
                .max(self.excess(b))
                .max(self.excess(c))
                .max(self.excess(d)),
        }
    }
}

fn middle_of(p: V3, q: V3) -> V3 {
    (p + q) * 0.5
}

pub(crate) fn halves([a, b, c, d]: Cubic) -> [Cubic; 2] {
    let (ab, bc, cd) = (middle_of(a, b), middle_of(b, c), middle_of(c, d));
    let (abc, bcd) = (middle_of(ab, bc), middle_of(bc, cd));
    let middle = middle_of(abc, bcd);
    [[a, ab, abc, middle], [middle, bcd, cd, d]]
}

/// Two ways across a line, square to it and each other
pub(crate) fn across_line(along: V3) -> (V3, V3) {
    let (x, y, z) = (along.x.abs(), along.y.abs(), along.z.abs());
    let off = if x <= y && x <= z {
        v3(1.0, 0.0, 0.0)
    } else if y <= z {
        v3(0.0, 1.0, 0.0)
    } else {
        v3(0.0, 0.0, 1.0)
    };
    let right = along.cross(off).unit();
    (right, along.cross(right))
}

/// Two ways across parallel outlines, the first one toward the middle that lies farthest to the
/// side
fn ways_across(middles: &[Vec<V3>], normals: &[V3]) -> Option<[V3; 2]> {
    let onward = normals.first()?.unit();
    let is_parallel = |n: &V3| n.unit().cross(onward).len() < 1e-6;
    if !normals.iter().all(is_parallel) {
        return None;
    }
    let mut far = ORIGIN;
    for m in middles {
        let way = m[0] - middles[0][0];
        let side = way - onward * way.dot(onward);
        if side.len() > far.len() {
            far = side;
        }
    }
    let (right, up) = if far.len() > SPECK {
        let right = far.unit();
        (right, onward.cross(right))
    } else {
        across_line(onward)
    };
    Some([right, up])
}

/// The mean of the points of each loop
fn ring_middles(outline: &[usize], ring: &[V3]) -> Vec<V3> {
    let mut from = 0;
    outline
        .iter()
        .map(|&n| {
            let sum = ring[from..from + n].iter().fold(ORIGIN, |sum, &p| sum + p);
            from += n;
            sum * (1.0 / n as f64)
        })
        .collect()
}

impl LoftReach {
    /// `rings` are the outlines, with the tips among them. `normals` are the directions that the
    /// outlines face. The loft may go as far to the side as the `handles`, which are where it heads
    /// from its first outline or comes from to the last one, but not beyond its first and last
    /// outline
    pub(crate) fn new(
        outline: &[usize],
        rings: &[Ring<'_>],
        normals: &[V3],
        handles: &[Ring<'_>],
    ) -> Self {
        let middles: Vec<Vec<V3>> = rings
            .iter()
            .map(|r| ring_middles(outline, r.points))
            .collect();
        let empty = Reach {
            low: f64::INFINITY,
            high: 0.0,
        };
        let mut out = Self {
            outline: outline.to_vec(),
            reach: vec![empty; rings[0].points.len()],
            across: ways_across(&middles, normals),
            swings: vec![[Range::EMPTY; 2]; outline.len()],
            sides: Vec::new(),
            worst: None,
        };
        for (k, &ring) in rings.iter().enumerate() {
            out.widen(ring);
            // a straight way between two turned outlines comes closer to the middle, and is no dip
            if k == 0 || ring.is_tip || rings[k - 1].is_tip {
                continue;
            }
            let mut i = 0;
            for (l, &n) in outline.iter().enumerate() {
                for _ in 0..n {
                    let a = rings[k - 1].points[i] - middles[k - 1][l];
                    let b = ring.points[i] - middles[k][l];
                    out.reach[i].low = out.reach[i].low.min(side_gap(ORIGIN, a, b));
                    i += 1;
                }
            }
        }
        for &h in handles {
            out.widen(h);
        }
        if let Some([right, up]) = out.across {
            out.sides = limits_around(right.cross(up), rings, handles);
        }
        out
    }

    /// Lets the surface go as far as this ring too
    fn widen(&mut self, ring: Ring<'_>) {
        let middles = ring_middles(&self.outline, ring.points);
        let mut i = 0;
        for ((&n, middle), swing) in self.outline.iter().zip(&middles).zip(&mut self.swings) {
            if let Some(ways) = self.across {
                for (s, way) in swing.iter_mut().zip(ways) {
                    *s = s.with(middle.dot(way));
                }
            }
            for _ in 0..n {
                let size = (ring.points[i] - *middle).len();
                let reach = &mut self.reach[i];
                if !ring.is_tip {
                    reach.low = reach.low.min(size);
                }
                reach.high = reach.high.max(size);
                i += 1;
            }
        }
    }

    /// Compares the way from one outline to the next. `poles` are the control points of the cubics
    /// that its points run on, four rings of them. Beside a tip the loft may be as small as it likes
    ///
    /// A cubic lies within its control points. So a piece is halved until they are in range or the
    /// curve itself is not, and no swell is too narrow to be seen
    pub(crate) fn look(
        &mut self,
        poles: [&[V3]; 4],
        beside_tip: bool,
        allowed: f64,
    ) -> Result<(), budget::Limit> {
        let middles = poles.map(|p| ring_middles(&self.outline, p));
        let mut i = 0;
        for l in 0..self.outline.len() {
            let hub: Cubic = [0, 1, 2, 3].map(|k| middles[k][l]);
            if let Some(ways) = self.across {
                let first = poles.map(|p| p[i]);
                for (way, range) in ways.into_iter().zip(self.swings[l]) {
                    let ahead = Limit::Beyond(way, range.most);
                    self.search(hub, first, ahead, allowed);
                    let behind = Limit::Beyond(way * -1.0, -range.least);
                    self.search(hub, first, behind, allowed);
                }
            }
            for _ in 0..self.outline[l] {
                budget::step(CUBIC_STEPS * (2 + self.sides.len()))?;
                let line = poles.map(|p| p[i]);
                let arm: Cubic = [0, 1, 2, 3].map(|k| line[k] - hub[k]);
                let Reach { low, high } = self.reach[i];
                self.search(arm, line, Limit::Longer(high), allowed);
                if !beside_tip {
                    self.search(arm, line, Limit::Shorter(low), allowed);
                }
                for s in 0..self.sides.len() {
                    self.search(line, line, self.sides[s], allowed);
                }
                i += 1;
            }
        }
        Ok(())
    }

    /// Finds where `arm` is farthest out of the limit, if that is more than allowed. `line` gives
    /// the place
    fn search(&mut self, arm: Cubic, line: Cubic, limit: Limit, allowed: f64) {
        let mut open = vec![(arm, line, 0)];
        while let Some((arm, line, depth)) = open.pop() {
            // most are in range at once
            let may_pass = limit.bound(arm) > self.seen(allowed);
            if depth == HALVINGS || !may_pass {
                continue;
            }
            let [first, last] = halves(arm);
            let [low, high] = halves(line);
            self.note(low[3], limit.excess(first[3]));
            open.push((first, low, depth + 1));
            open.push((last, high, depth + 1));
        }
    }

    /// What a piece has to pass to count: the worst place so far, or what is allowed
    fn seen(&self, allowed: f64) -> f64 {
        self.worst.map_or(allowed, |w| w.by.max(allowed)) + SPECK
    }

    fn note(&mut self, at: V3, by: f64) {
        if by > self.worst.map_or(SPECK, |w| w.by) {
            self.worst = Some(Bulge { at, by });
        }
    }

    /// The bulge, if it is larger than what the caller allows
    pub(crate) fn beyond(&self, allowed: f64) -> Option<Bulge> {
        self.worst.filter(|w| w.by > allowed)
    }
}

/// How far parallel outlines reach: along the loft both ways, and square to each side of the
/// smallest convex shape around all of them
fn limits_around(onward: V3, rings: &[Ring<'_>], handles: &[Ring<'_>]) -> Vec<Limit> {
    let mut seen: Vec<V3> = rings.iter().flat_map(|r| r.points).copied().collect();
    let along = seen
        .iter()
        .fold(Range::EMPTY, |range, p| range.with(p.dot(onward)));
    let mut out = vec![
        Limit::Beyond(onward, along.most),
        Limit::Beyond(onward * -1.0, -along.least),
    ];
    seen.extend(handles.iter().flat_map(|h| h.points));
    // the hull needs the points on one plane
    for p in &mut seen {
        *p = *p - onward * p.dot(onward);
    }
    let border = hull_of(&seen, onward);
    let hub = ring_middles(&[border.len()], &border)[0];
    for (i, &p) in border.iter().enumerate() {
        let q = border[(i + 1) % border.len()];
        let square = (q - p).cross(onward);
        if square.len() <= JOIN {
            continue;
        }
        let is_inward = square.dot(p - hub) < 0.0;
        let away = square.unit() * if is_inward { -1.0 } else { 1.0 };
        out.push(Limit::Beyond(away, p.dot(away).max(q.dot(away))));
    }
    out
}

/// How far a place is from a straight line between two others
pub(crate) fn side_gap(p: V3, a: V3, b: V3) -> f64 {
    let way = b - a;
    let square = way.dot(way);
    let share = if square > 0.0 {
        ((p - a).dot(way) / square).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (p - (a + way * share)).len()
}
