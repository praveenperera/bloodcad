//! Whether a solid is somewhere as thick as a ball
//!
//! A ball that fits inside can shrink toward the nearest place of the surface until it has the
//! radius that is asked for, and it still touches the surface there. So only the places that a ball
//! can touch are searched, not all of the inside, which keeps the search short for a wide and thin
//! sheet. A ball stands on a face, on an edge that bends into the material or on a tip that points
//! into it. Every triangle keeps it off a convex patch of these places. Such patches are cut away
//! until a ball fits or nothing is left

use std::f64::consts::FRAC_1_SQRT_2;

use crate::ball::{InnerBall, facet_gap2};
use crate::bounds::Bounds;
use crate::budget::step;
use crate::error::ShapeError;
use crate::ids::{Id, PointId, Side, Table, Triangle};
use crate::solid::Solid;
use crate::tree::BoxTree;
use crate::trig::{atan2, sin_cos};
use crate::vector::{V2, V3, v2, v3};
use crate::winding::Surrounding;

/// Whether a ball fits into a solid
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BallRoom {
    /// This one does. It can be smaller by a hundredth than what was asked for
    Found(InnerBall),
    /// No ball fits that is larger by a sixteenth than what was asked for. This is no guess from
    /// samples: something is in the way at every place that such a ball could touch. It leaves out
    /// only what rounding of the numbers can do, and triangles and cracks thinner than about a
    /// ten-thousandth of the radius
    Nowhere,
    /// The search gave up, since the surface has too much detail
    Unknown,
}

/// How much smaller a ball may be than asked for, as a share of its radius
const LOOSE: f64 = 0.01;

/// Directions of a ball on an edge or a tip are at most this angle apart
const TURN: f64 = 0.08;

/// Faces that bend by less than this angle count as one
const FLAT: f64 = 1e-3;

/// Triangles and patches that are thinner than this are no place to stand on, in radii
const THIN: f64 = 1e-4;

/// The corners of a patch that something keeps free of a ball are this far apart at least, in radii
const GRID: f64 = 1.0 / 256.0;

/// Each place where something is in the way of a ball also stands for those that are this close to it,
/// in radii. The larger ball that a search speaks about has the smaller one inside of it, also when
/// that one stands so far aside. Without it, slivers would stay open that rounding leaves beside
/// places that are cut away
const BESIDE: f64 = 1.0 / 64.0;

/// How many places a search looks at for each triangle before it gives up
const LOOKS_PER_TRIANGLE: usize = 200;

/// How many places a search looks at in any case before it gives up
const LOOKS: usize = 100_000;

/// The most slivers that hang together and are looked past for the faces around them
const MOST_SLIVERS: usize = 32;

/// Directions that go around a point
const SPOKES: [V2; 8] = [
    v2(1.0, 0.0),
    v2(FRAC_1_SQRT_2, FRAC_1_SQRT_2),
    v2(0.0, 1.0),
    v2(-FRAC_1_SQRT_2, FRAC_1_SQRT_2),
    v2(-1.0, 0.0),
    v2(-FRAC_1_SQRT_2, -FRAC_1_SQRT_2),
    v2(0.0, -1.0),
    v2(FRAC_1_SQRT_2, -FRAC_1_SQRT_2),
];

impl Solid {
    /// Whether a ball of this radius fits inside. Fails only when the budget is used up
    pub fn room_for_ball(&self, radius: f64) -> Result<BallRoom, ShapeError> {
        let size = self.bounds().size();
        let narrowest = size.x.min(size.y).min(size.z);
        if 2.0 * radius * (1.0 - LOOSE) > narrowest {
            return Ok(BallRoom::Nowhere);
        }
        Search::new(self, radius).run()
    }
}

/// What a ball stands on
#[derive(Clone, Copy)]
enum Foot {
    Face,
    /// An edge or a tip, where only some directions are tried
    Edge,
}

impl Foot {
    /// How far the middle of the ball is from where it stands, in radii. What is above 1 makes up
    /// for rounding, and for the angle between two directions that are tried
    fn reach(self) -> f64 {
        match self {
            Self::Face => 1.01,
            Self::Edge => 1.06,
        }
    }

    /// How far below the place where it stands something can be and still be in the way, in radii.
    /// A film can be so thin that rounding puts its other side on the wrong side of the face
    fn slack(self) -> f64 {
        match self {
            Self::Face => THIN,
            Self::Edge => 0.0,
        }
    }
}

/// Places that a ball could stand on, all in one plane and with the ball on one side of it
struct Stand {
    foot: Foot,
    /// Convex, going left around
    outline: Vec<V2>,
    origin: V3,
    u: V3,
    v: V3,
    /// Points from the place where the ball stands to its middle
    inward: V3,
}

impl Stand {
    fn new(foot: Foot, corners: &[V3], inward: V3) -> Self {
        let (u, v) = square_to(inward);
        let origin = corners[0];
        let flat = |&p: &V3| v2((p - origin).dot(u), (p - origin).dot(v));
        let mut outline: Vec<V2> = corners.iter().map(flat).collect();
        if twice_the_area(&outline) < 0.0 {
            outline.reverse();
        }
        Self {
            foot,
            outline,
            origin,
            u,
            v,
            inward,
        }
    }

    /// A narrow strip along an edge, so that the search is the same as on a face
    fn on_edge(from: V3, to: V3, inward: V3, wide: f64) -> Self {
        let aside = inward.cross(to - from).unit() * wide;
        let corners = [from - aside, to - aside, to + aside, from + aside];
        Self::new(Foot::Edge, &corners, inward)
    }

    fn on_tip(at: V3, inward: V3, wide: f64) -> Self {
        let along = square_to(inward).0 * wide;
        Self::on_edge(at - along, at + along, inward, wide)
    }

    fn place(&self, at: V2) -> V3 {
        self.origin + self.u * at.x + self.v * at.y
    }

    /// Where a point is, seen from straight above, and how high
    fn seen(&self, p: V3) -> (V2, f64) {
        let way = p - self.origin;
        (v2(way.dot(self.u), way.dot(self.v)), way.dot(self.inward))
    }
}

/// Two directions that are square to a third one and to each other. The three of them are
/// right-handed
fn square_to(n: V3) -> (V3, V3) {
    let aside = if n.x.abs() < 0.6 {
        v3(1.0, 0.0, 0.0)
    } else {
        v3(0.0, 1.0, 0.0)
    };
    let u = n.cross(aside).unit();
    (u, n.cross(u))
}

/// What is found where a ball stands
enum Look {
    Fits(InnerBall),
    /// By this triangle
    Blocked(Triangle),
    /// The middle of the ball is outside, and no surface is closer to it than this
    Outside(f64),
}

struct Search<'s> {
    solid: &'s Solid,
    radius: f64,
    tree: BoxTree,
    around: Surrounding,
    /// The direction out of each triangle. A sliver has none
    out: Table<Triangle, Option<V3>>,
    looks: usize,
    stack: Vec<u32>,
    near: Vec<u32>,
}

impl<'s> Search<'s> {
    fn new(solid: &'s Solid, radius: f64) -> Self {
        let tree = solid.tree(0.0);
        let out = solid.places().map(|[a, b, c]| {
            let n = (b - a).cross(c - a);
            let longest = (b - a).len().max((c - b).len()).max((a - c).len());
            (n.len() > THIN * radius * longest).then(|| n.unit())
        });
        Self {
            around: Surrounding::of(solid, &tree),
            out: out.collect::<Vec<_>>().into(),
            looks: LOOKS + LOOKS_PER_TRIANGLE * solid.triangle_count(),
            solid,
            radius,
            tree,
            stack: Vec::new(),
            near: Vec::new(),
        }
    }

    fn run(mut self) -> Result<BallRoom, ShapeError> {
        // one look at each face finds almost everything that is thick, so it comes first
        for t in self.solid.triangles() {
            if let Some(stand) = self.on_face(t)
                && let Look::Fits(ball) = self.look(&stand, middle_of(&stand.outline))?
            {
                return Ok(BallRoom::Found(ball));
            }
        }
        for t in self.solid.triangles() {
            if let Some(stand) = self.on_face(t) {
                match self.room_on(&stand)? {
                    BallRoom::Nowhere => {}
                    known => return Ok(known),
                }
            }
        }
        let mut tips: Vec<PointId> = Vec::new();
        for h in self.solid.corners().ids() {
            let stands = self.on_edge(h);
            if !stands.is_empty() {
                tips.extend([h, h.after()].map(|h| self.solid.corners()[h]));
            }
            for stand in stands {
                match self.room_on(&stand)? {
                    BallRoom::Nowhere => {}
                    known => return Ok(known),
                }
            }
        }
        tips.sort_unstable();
        tips.dedup();
        for stand in self.on_tips(&tips) {
            match self.room_on(&stand)? {
                BallRoom::Nowhere => {}
                known => return Ok(known),
            }
        }
        Ok(BallRoom::Nowhere)
    }

    fn on_face(&self, t: Triangle) -> Option<Stand> {
        let inward = self.out[t]? * -1.0;
        Some(Stand::new(Foot::Face, &self.solid.triangle(t), inward))
    }

    /// An edge that bends into the material, once for each direction in which a ball can lie on it
    fn on_edge(&self, h: Side) -> Vec<Stand> {
        let pair = self.solid.pair()[h];
        let Some(own) = self.out[h.triangle()] else {
            return Vec::new();
        };
        let others = match self.out[pair.triangle()] {
            // its other side has the same places
            Some(_) if pair < h => return Vec::new(),
            Some(other) => vec![other],
            None => self.beyond_slivers(pair),
        };
        let (from, to) = (self.solid.corner(h), self.solid.corner(h.after()));
        let along = (to - from).unit();
        let mut stands = Vec::new();
        for other in others {
            let bend = atan2(own.cross(other).dot(along), own.dot(other));
            if bend > -FLAT {
                continue;
            }
            let count = (-bend / TURN).ceil();
            for k in 0..count as usize {
                let (sin, cos) = sin_cos(bend * (k as f64 + 0.5) / count);
                let inward = (own * cos + along.cross(own) * sin) * -1.0;
                stands.push(Stand::on_edge(from, to, inward.unit(), LOOSE * self.radius));
            }
        }
        stands
    }

    /// The directions out of the faces around a sliver, and around all slivers next to it. `first`
    /// is the side on which it is entered
    fn beyond_slivers(&self, first: Side) -> Vec<V3> {
        let (mut slivers, mut found) = (vec![first.triangle()], Vec::new());
        let mut k = 0;
        while k < slivers.len() && k < MOST_SLIVERS {
            for side in slivers[k].sides().into_iter().filter(|&s| s != first) {
                let there = self.solid.pair()[side].triangle();
                match self.out[there] {
                    Some(out) => found.push(out),
                    None if slivers.contains(&there) => {}
                    None => slivers.push(there),
                }
            }
            k += 1;
        }
        found
    }

    /// Points that stick into the material, once for each direction in which a ball can lie on one
    fn on_tips(&self, tips: &[PointId]) -> Vec<Stand> {
        let mut ways: Vec<Vec<V3>> = vec![Vec::new(); tips.len()];
        for h in self.solid.corners().ids() {
            if let Ok(k) = tips.binary_search(&self.solid.corners()[h]) {
                let way = self.solid.corner(h.after()) - self.solid.corner(h);
                ways[k].push(way.unit());
            }
        }
        let mut stands = Vec::new();
        for (&tip, ways) in tips.iter().zip(&ways) {
            let at = self.solid.points()[tip];
            let on_tip = |inward| Stand::on_tip(at, inward, LOOSE * self.radius);
            stands.extend(directions_away_from(ways).into_iter().map(on_tip));
        }
        stands
    }

    /// Cuts away the places where something is in the way of the ball
    fn room_on(&mut self, stand: &Stand) -> Result<BallRoom, ShapeError> {
        let mut open = vec![stand.outline.clone()];
        while let Some(patch) = open.pop() {
            if self.looks == 0 {
                return Ok(BallRoom::Unknown);
            }
            let at = middle_of(&patch);
            let shade = match self.look(stand, at)? {
                Look::Fits(ball) => return Ok(BallRoom::Found(ball)),
                Look::Blocked(t) => self.shade(stand, t, at),
                // all around the middle is outside too
                Look::Outside(clear) => SPOKES.map(|s| at + s * clear).to_vec(),
            };
            cut_away(patch, &shade, THIN * self.radius, &mut open);
        }
        Ok(BallRoom::Nowhere)
    }

    fn look(&mut self, stand: &Stand, at: V2) -> Result<Look, ShapeError> {
        self.looks = self.looks.saturating_sub(1);
        let (foot, reach) = (stand.place(at), stand.foot.reach() * self.radius);
        let center = foot + stand.inward * reach;
        let radius = self.radius * (1.0 - LOOSE);
        let probe = Bounds::point(center).grown(radius).with(foot);
        self.near.clear();
        self.tree.collect(probe, &mut self.stack, &mut self.near);
        step(1 + self.near.len())?;
        let (mut nearest, mut film): (Option<(f64, Triangle)>, _) = (None, None);
        for &t in &self.near {
            let t = Triangle::new(t as usize);
            let corners = self.solid.triangle(t);
            if self.is_between(stand, at, corners) {
                film = Some(t);
            }
            let gap = facet_gap2(center, corners);
            if gap < radius * radius && nearest.is_none_or(|n| (gap, t) < n) {
                nearest = Some((gap, t));
            }
        }
        let clear = nearest.map_or(radius, |n| n.0.sqrt());
        // on the far side of a film there may be nothing else in the way. A small triangle there
        // tells less than the room around it, unless there is little of that
        let least = if clear < radius / 2.0 { LOOSE } else { 1.0 };
        if let Some(t) = film
            && is_wide(&self.shade(stand, t, at), least * self.radius)
        {
            return Ok(Look::Blocked(t));
        }
        let is_inside = |search: &mut Self| search.around.winding(center, &mut search.stack) > 0.5;
        Ok(match nearest {
            Some(_) if film.is_some() && !is_inside(self) => Look::Outside(clear),
            Some((_, t)) => Look::Blocked(t),
            None if is_inside(self) => Look::Fits(InnerBall { center, radius }),
            None => Look::Outside(clear),
        })
    }

    /// Whether the way from the place where a ball stands to its middle leaves the material through
    /// this triangle
    fn is_between(&self, stand: &Stand, at: V2, corners: [V3; 3]) -> bool {
        let [(a, low), (b, second), (c, third)] = corners.map(|p| stand.seen(p));
        // how much of each corner is in this place
        let shares = [(b, c), (c, a), (a, b)].map(|(p, q)| (p - at).cross(q - at));
        let whole: f64 = shares.iter().sum();
        if whole <= 0.0 || shares.iter().any(|&s| s < 0.0) {
            return false;
        }
        let high = (low * shares[0] + second * shares[1] + third * shares[2]) / whole;
        let floor = -stand.foot.slack() * self.radius;
        (floor..stand.foot.reach() * self.radius).contains(&high)
    }

    /// Places around `at` where this triangle is in the way of a ball. All such places together are
    /// convex, and these are most of them
    fn shade(&self, stand: &Stand, t: Triangle, at: V2) -> Vec<V2> {
        let (r, reach) = (self.radius, stand.foot.reach() * self.radius);
        let corners = self.solid.triangle(t);
        let seen = corners.map(|p| stand.seen(p));
        let (low, high) = (-stand.foot.slack() * r, reach + r);
        // a leaning triangle blocks the farthest place at this height above or below the middle
        let lean = self.out[t].map_or(0.0, |out| out.dot(stand.inward) * r);
        let levels = [
            low,
            reach - r / 2.0,
            reach - lean,
            reach,
            reach + lean,
            reach + r / 2.0,
            high,
        ];
        let mut points = Vec::new();
        let mut add = |p: V2, h: f64| {
            let off = h - reach;
            // below the ball, everything between it and the place where it stands is in the way of a
            // slightly larger one
            let wide = if reach * -off > r * r {
                h.max(0.0) * r / (reach * reach - r * r).sqrt()
            } else {
                (r * r - off * off).max(0.0).sqrt()
            };
            points.extend(SPOKES.map(|s| p + s * (wide + BESIDE * r)));
        };
        for (i, &(p, h)) in seen.iter().enumerate() {
            if (low..=high).contains(&h) {
                add(p, h);
            }
            let (q, end) = seen[(i + 1) % 3];
            for level in levels {
                if (h < level) != (end < level) {
                    add(p + (q - p) * ((level - h) / (end - h)), level);
                }
            }
        }
        // a ball that is a bit too large here is so in all places close by
        let gap = facet_gap2(stand.place(at) + stand.inward * reach, corners).sqrt();
        points.extend(SPOKES.map(|s| at + s * ((r - gap).max(0.0) + BESIDE * r)));
        hull_of(&points, GRID * r)
    }
}

fn twice_the_area(outline: &[V2]) -> f64 {
    let first = outline[0];
    let pairs = outline[1..].windows(2);
    pairs.map(|w| (w[0] - first).cross(w[1] - first)).sum()
}

/// The center of a convex outline
fn middle_of(outline: &[V2]) -> V2 {
    let first = outline[0];
    let (mut sum, mut area) = (v2(0.0, 0.0), 0.0);
    for w in outline[1..].windows(2) {
        let (p, q) = (w[0] - first, w[1] - first);
        let part = p.cross(q);
        sum = sum + (p + q) * (part / 3.0);
        area += part;
    }
    if area > 0.0 {
        first + sum * (1.0 / area)
    } else {
        first
    }
}

/// The smallest convex outline around points, going left around, with corners on a grid with this
/// step. Many of the points are almost the same, and rounding would make dents in the outline
/// between them. On a grid it is exact
fn hull_of(points: &[V2], step: f64) -> Vec<V2> {
    let on_grid = |p: &V2| [p.x, p.y].map(|x| (x / step).round() as i64);
    let turn = |[a, b, c]: [[i64; 2]; 3]| {
        let way = |to: [i64; 2]| [0, 1].map(|k| i128::from(to[k]) - i128::from(a[k]));
        let (first, second) = (way(b), way(c));
        first[0] * second[1] - first[1] * second[0]
    };
    let mut points: Vec<[i64; 2]> = points.iter().map(on_grid).collect();
    points.sort_unstable();
    points.dedup();
    let mut out: Vec<[i64; 2]> = Vec::new();
    let mut add_half = |half: &mut dyn Iterator<Item = &[i64; 2]>| {
        let first = out.len();
        for &next in half {
            while let [.., a, b] = out[first..]
                && turn([a, b, next]) <= 0
            {
                out.pop();
            }
            out.push(next);
        }
        // it starts the other half
        out.pop();
    };
    add_half(&mut points.iter());
    add_half(&mut points.iter().rev());
    let place = |[x, y]: [i64; 2]| v2(x as f64, y as f64) * step;
    out.into_iter().map(place).collect()
}

/// Puts what is left of a patch without a convex shade into `left`, without parts that are thinner
/// than `thin`
fn cut_away(patch: Vec<V2>, shade: &[V2], thin: f64, left: &mut Vec<Vec<V2>>) {
    let mut inside = patch;
    for (i, &p) in shade.iter().enumerate() {
        let way = shade[(i + 1) % shade.len()] - p;
        let out = way.left() * (-1.0 / way.len());
        let outside = beyond(&inside, |q| out.dot(q - p));
        if is_wide(&outside, thin) {
            left.push(outside);
        }
        inside = beyond(&inside, |q| -out.dot(q - p));
        if inside.is_empty() {
            return;
        }
    }
}

/// The part of a convex outline where a distance is above zero
fn beyond<T>(outline: &[T], distance: impl Fn(T) -> f64) -> Vec<T>
where
    T: Copy
        + std::ops::Add<Output = T>
        + std::ops::Sub<Output = T>
        + std::ops::Mul<f64, Output = T>,
{
    let mut out = Vec::with_capacity(outline.len() + 1);
    for (i, &p) in outline.iter().enumerate() {
        let q = outline[(i + 1) % outline.len()];
        let (x, y) = (distance(p), distance(q));
        if x >= 0.0 {
            out.push(p);
        }
        if (x > 0.0 && y < 0.0) || (x < 0.0 && y > 0.0) {
            out.push(p + (q - p) * (x / (x - y)));
        }
    }
    out
}

/// Whether a convex outline is wider than this in every direction, or almost
fn is_wide(outline: &[V2], least: f64) -> bool {
    if outline.len() < 3 {
        return false;
    }
    let first = outline[0];
    let longest = outline.iter().map(|&p| (p - first).len());
    twice_the_area(outline) > least * longest.fold(0.0, f64::max)
}

/// Directions that go away from all of these, at most `TURN` apart
fn directions_away_from(ways: &[V3]) -> Vec<V3> {
    let mut found = Vec::new();
    for octant in 0..8 {
        let sign = |bit: u32| if octant & bit == 0 { 1.0 } else { -1.0 };
        let mut cone = vec![
            v3(sign(1), 0.0, 0.0),
            v3(0.0, sign(2), 0.0),
            v3(0.0, 0.0, sign(4)),
        ];
        for way in ways {
            cone = beyond(&cone, |p| -way.dot(p));
        }
        let corners: Vec<V3> = cone.iter().map(|p| p.unit()).collect();
        if corners.len() < 3 {
            continue;
        }
        let mut open: Vec<[V3; 3]> = corners[1..]
            .windows(2)
            .map(|w| [corners[0], w[0], w[1]])
            .collect();
        while let Some([a, b, c]) = open.pop() {
            // the edges of a narrow cone have these directions too
            if (b - a).cross(c - a).len() < FLAT * FLAT {
                continue;
            }
            // the longest side goes first
            let sides = [(b - a).len(), (c - b).len(), (a - c).len()];
            let [a, b, c] = if sides[0] >= sides[1] && sides[0] >= sides[2] {
                [a, b, c]
            } else if sides[1] >= sides[2] {
                [b, c, a]
            } else {
                [c, a, b]
            };
            if (b - a).len() <= TURN {
                found.push((a + b + c).unit());
            } else {
                let half = (a + b).unit();
                open.extend([[a, half, c], [half, b, c]]);
            }
        }
    }
    found
}

#[cfg(test)]
mod tests;
