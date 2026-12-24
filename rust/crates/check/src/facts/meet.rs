//! How far two solids are apart while one of them lies somewhere else, and whether they share material

use std::f64::consts::PI;

use rustc_hash::FxHashSet;

use super::asked::Travel;
use crate::mesh::Triangle;
use crate::overlap::{SPOTS, corner_spots};
use crate::place::Place;
use crate::point::{Bounds, Point};
use crate::tree::{Inside, Tree};

/// Two parts overlap when a ball with this diameter fits into both, in mm. Less is a touch
const BITE: f64 = 0.01;

/// To find out whether a ball fits into two solids takes as long as to compare so many pairs of faces
const BALL_WORK: u64 = 10;

/// How far two solids are apart, up to a limit, and the middle between their closest places
#[derive(Clone, Copy, Debug)]
pub(super) struct Apart {
    pub far: f64,
    pub at: Point,
}

/// How two solids lie to each other
#[derive(Clone, Copy, Debug)]
pub(super) enum Meeting {
    Clear,
    Close(Apart),
    Overlap(Point),
}

impl Travel {
    /// Where everything is after a share of the way
    pub(super) fn place(&self, share: f64) -> Place {
        Place::turn(self.at, self.axis, self.degrees * share, self.slide * share)
    }

    /// The most mm that any place in a box moves during the whole travel
    pub(super) fn longest(&self, b: Bounds) -> f64 {
        let far = b.corners().iter().fold(0.0_f64, |far, &p| {
            let p = p - self.at;
            far.max((p - self.axis * p.dot(self.axis)).len())
        });
        self.slide.len() + far * self.degrees.abs() * PI / 180.0
    }
}

/// The closest places of two edges
fn edges_apart([a, b]: [Point; 2], [c, d]: [Point; 2]) -> (Point, Point) {
    let (u, v, r) = (b - a, d - c, a - c);
    let (uu, vv, uv, ur, vr) = (u.dot(u), v.dot(v), u.dot(v), u.dot(r), v.dot(r));
    let spread = uu * vv - uv * uv;
    let p = if spread > 1e-12 * uu * vv {
        ((uv * vr - ur * vv) / spread).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let q = (uv * p + vr) / vv;
    let (p, q) = if q < 0.0 {
        ((-ur / uu).clamp(0.0, 1.0), 0.0)
    } else if q > 1.0 {
        (((uv - ur) / uu).clamp(0.0, 1.0), 1.0)
    } else {
        (p, q)
    };
    (a.along(u, p), c.along(v, q))
}

impl Triangle {
    /// Whether it lies at least `far` beyond the plane of another one, on either side
    fn is_beyond(&self, b: &Self, far: f64) -> bool {
        let n = b.cross();
        let level = n.dot(b.at[0]);
        let [p, q, r] = self.at.map(|x| n.dot(x) - level);
        let (low, high) = (p.min(q).min(r), p.max(q).max(r));
        let gap = low.max(-high);
        gap > 0.0 && gap * gap >= far * far * n.dot(n)
    }

    /// Whether a box lies at least `far` beyond its plane. A turned face is much smaller than its own box
    fn clears(&self, b: Bounds, far: f64) -> bool {
        let n = self.cross();
        let half = (b.high - b.low) * 0.5;
        let gap = n.dot(b.low + half - self.at[0]).abs()
            - (n.x.abs() * half.x + n.y.abs() * half.y + n.z.abs() * half.z);
        gap > 0.0 && gap * gap >= far * far * n.dot(n)
    }

    /// How far another one is apart, when it is less than `best`
    fn apart(&self, b: &Self, best: f64) -> Option<Apart> {
        // most triangles near each other are cleared by their planes alone
        if self.is_beyond(b, best) || b.is_beyond(self, best) {
            return None;
        }
        if let Some(at) = self.crossing_with(b, 0.0) {
            return Some(Apart { far: 0.0, at });
        }
        let c = self.closest(b, best)?;
        Some(Apart {
            far: c.far,
            at: (c.own + c.other) * 0.5,
        })
    }

    /// The distance to one that it does not cross, when it is less than `best`, and where both are closest
    pub(super) fn closest(&self, b: &Self, best: f64) -> Option<Closest> {
        let mut least = best * best;
        let mut found = None;
        let mut look = |(p, q): (Point, Point)| {
            let d = p - q;
            if d.dot(d) < least {
                least = d.dot(d);
                found = Some((p, q));
            }
        };
        for k in 0..3 {
            look((self.at[k], b.nearest(self.at[k])));
            look((self.nearest(b.at[k]), b.at[k]));
            for l in 0..3 {
                look(edges_apart(
                    [self.at[k], self.at[(k + 1) % 3]],
                    [b.at[l], b.at[(l + 1) % 3]],
                ));
            }
        }
        found.map(|(own, other)| Closest {
            far: least.sqrt(),
            own,
            other,
        })
    }

    /// The place in the middle and a little below it, in the material
    fn below(&self, depth: f64) -> Point {
        ((self.at[0] + self.at[1] + self.at[2]) * (1.0 / 3.0)).along(self.normal(), -depth)
    }
}

/// The closest places of two triangles
pub(super) struct Closest {
    pub far: f64,
    pub own: Point,
    pub other: Point,
}

/// A tree somewhere else
///
/// Each box and triangle moves when it is looked at first, since a search near another part sees only a few of them
pub(super) struct Moved<'a> {
    pub tree: &'a Tree,
    place: Place,
    back: Place,
    /// The number of the place, so that nothing from the last one counts
    by: u32,
    cells: Vec<(u32, Bounds)>,
    triangles: Vec<(u32, Triangle)>,
    /// How many pairs of faces were compared
    pub work: u64,
}

impl<'a> Moved<'a> {
    pub(super) fn new(tree: &'a Tree) -> Self {
        let (place, back) = (Place::AS_IT_IS, Place::AS_IT_IS);
        Self {
            tree,
            place,
            back,
            by: 1,
            cells: Vec::new(),
            triangles: Vec::new(),
            work: 0,
        }
    }

    pub(super) fn move_to(&mut self, place: Place) {
        self.place = place;
        self.back = place.back();
        self.by += 1;
    }

    /// Makes room for what moves. Most pairs of parts are too far apart to need it
    pub(super) fn prepare(&mut self) {
        if self.cells.is_empty() {
            self.cells = self.tree.cells.iter().map(|c| (0, c.bounds)).collect();
            self.triangles = self.tree.triangles.iter().map(|t| (0, *t)).collect();
        }
    }

    fn moved(&self, i: usize) -> Triangle {
        let t = &self.tree.triangles[i];
        Triangle::new(t.at.map(|p| self.place.point(p)), t.ids)
    }

    pub(super) fn triangle(&mut self, i: usize) -> Triangle {
        if self.triangles[i].0 != self.by {
            self.triangles[i] = (self.by, self.moved(i));
        }
        self.triangles[i].1
    }

    /// The box around everything
    fn whole(&self) -> Bounds {
        if self.tree.is_leaf(0) {
            (0..self.tree.triangles.len())
                .fold(Bounds::NOTHING, |all, i| all.join(self.moved(i).bounds))
        } else {
            self.place.around(self.tree.bounds())
        }
    }

    /// A box around a moved cell, which may be larger than it has to be
    pub(super) fn bounds(&mut self, i: usize) -> Bounds {
        if self.cells[i].0 == self.by {
            return self.cells[i].1;
        }
        // a turned box is much larger than what is in it, so the last ones are measured anew
        let own = if self.tree.is_leaf(i) {
            self.leaf(i).iter().fold(Bounds::NOTHING, |all, &t| {
                all.join(self.triangle(t as usize).bounds)
            })
        } else {
            self.place.around(self.tree.cells[i].bounds)
        };
        self.cells[i] = (self.by, own);
        own
    }

    /// The numbers of the triangles in a cell
    pub(super) fn leaf(&self, i: usize) -> &'a [u32] {
        let tree = self.tree;
        &tree.order[tree.cells[i].range()]
    }

    /// Whether all triangles of a last cell are at least `far` from a box by their planes alone
    fn clears(&mut self, i: usize, b: Bounds, far: f64) -> bool {
        self.leaf(i)
            .iter()
            .all(|&t| self.triangle(t as usize).clears(b, far))
    }

    /// The distance between two surfaces when it is below `limit`. It stops early below `enough`
    fn apart(&mut self, b: &Tree, limit: f64, enough: f64) -> Option<Apart> {
        let mut best = None;
        let mut least = limit;
        let mut stack = vec![(self.bounds(0).apart2(b.bounds()), 0, 0)];
        while let Some((d, i, j)) = stack.pop() {
            if d >= least * least {
                continue;
            }
            let (own, other) = (self.bounds(i), b.cells[j].bounds);
            let (p, q) = match (self.tree.inside(i), b.inside(j)) {
                (Inside::Leaf, Inside::Leaf) => {
                    for &k in self.leaf(i) {
                        let s = self.triangle(k as usize);
                        if s.bounds.apart2(other) >= least * least {
                            continue;
                        }
                        for &l in &b.order[b.cells[j].range()] {
                            let t = &b.triangles[l as usize];
                            if s.bounds.apart2(t.bounds) >= least * least {
                                continue;
                            }
                            self.work += 1;
                            if let Some(x) = s.apart(t, least) {
                                best = Some(x);
                                least = x.far;
                                if least <= enough {
                                    return best;
                                }
                            }
                        }
                    }
                    continue;
                }
                (Inside::Leaf, Inside::Halves(l, r)) => {
                    if self.clears(i, other, least) {
                        continue;
                    }
                    ((i, l), (i, r))
                }
                // the larger box is cut in half first, as it hides more of what is around the other one
                (Inside::Halves(_, _), Inside::Halves(l, r)) if own.spread() < other.spread() => {
                    ((i, l), (i, r))
                }
                (Inside::Halves(l, r), _) => ((l, j), (r, j)),
            };
            let far = |s: &mut Self, (i, j): (usize, usize)| {
                (s.bounds(i).apart2(b.cells[j].bounds), i, j)
            };
            let (p, q) = (far(self, p), far(self, q));
            // the closer one comes from the stack first
            stack.extend(if p.0 < q.0 { [q, p] } else { [p, q] });
        }
        best
    }

    /// Whether two solids share more than a touch, and where. Their surfaces meet
    fn bites(&mut self, b: &Tree) -> Option<Point> {
        let radius = BITE / 2.0;
        let (mut seen, mut others) = (FxHashSet::default(), FxHashSet::default());
        let (mut ours, mut theirs) = (Vec::new(), Vec::new());
        let mut stack = vec![(0, 0)];
        while let Some((i, j)) = stack.pop() {
            let other = b.cells[j].bounds;
            if !self.bounds(i).meets(other) {
                continue;
            }
            match (self.tree.inside(i), b.inside(j)) {
                (Inside::Leaf, Inside::Leaf) => {}
                (Inside::Leaf, Inside::Halves(l, r)) => {
                    if !self.clears(i, other, 1e-6) {
                        stack.extend([(i, l), (i, r)]);
                    }
                    continue;
                }
                (Inside::Halves(_, _), Inside::Halves(l, r))
                    if self.tree.cells[i].count() < b.cells[j].count() =>
                {
                    stack.extend([(i, l), (i, r)]);
                    continue;
                }
                (Inside::Halves(l, r), _) => {
                    stack.extend([(l, j), (r, j)]);
                    continue;
                }
            }
            for &k in self.leaf(i) {
                for &l in &b.order[b.cells[j].range()] {
                    let (s, t) = (self.triangle(k as usize), b.triangles[l as usize]);
                    if !s.bounds.meets(t.bounds) {
                        continue;
                    }
                    if seen.insert(k) {
                        ours.push(s);
                    }
                    if others.insert(l) {
                        theirs.push(t);
                    }
                    self.work += 1;
                    if s.crossing_with(&t, s.grain(&t)).is_none() {
                        continue;
                    }
                    let spots = corner_spots(&s, &t, radius);
                    if let Some(p) = spots.into_iter().find(|&p| self.tries_ball(b, p, radius)) {
                        return Some(p);
                    }
                }
            }
        }
        // faces that lie in each other cross nowhere. A ball right below one of them tells
        ours.into_iter().chain(theirs).find_map(|t| {
            let n = t.unit_normal()?;
            SPOTS
                .iter()
                .map(|w| {
                    (t.at[0] * w[0])
                        .along(t.at[1], w[1])
                        .along(t.at[2], w[2])
                        .along(n, -radius)
                })
                .find(|&p| self.tries_ball(b, p, radius))
        })
    }

    /// The same as `holds_ball` and counted as work
    fn tries_ball(&mut self, b: &Tree, p: Point, radius: f64) -> bool {
        self.work += BALL_WORK;
        self.holds_ball(b, p, radius)
    }

    /// Whether a ball fits into both, but for a hundredth of its radius
    fn holds_ball(&self, b: &Tree, p: Point, radius: f64) -> bool {
        let clear = 0.99 * 0.99 * radius * radius;
        // moving the place back to the tree is the same as moving the tree
        let q = self.back.point(p);
        b.has_inside(p)
            && self.tree.has_inside(q)
            && self.tree.distance2(q, clear) >= clear
            && b.distance2(p, clear) >= clear
    }

    /// How it lies to another solid. `limit` is the largest distance that matters, and a touch is a distance of 0. `ours`
    /// and `theirs` have a triangle of each closed surface, where it is in its own tree
    pub(super) fn meets(
        &mut self,
        b: &Tree,
        ours: &[Triangle],
        theirs: &[Triangle],
        limit: f64,
    ) -> Meeting {
        if self.whole().apart2(b.bounds()) >= limit * limit {
            return Meeting::Clear;
        }
        self.prepare();
        let near = self.apart(b, limit, 1e-7);
        let place = self.place;
        let moved = |t: &Triangle| Triangle::new(t.at.map(|p| place.point(p)), t.ids);
        if let Some(x) = near.filter(|x| x.far <= 1e-6) {
            if let Some(p) = self.bites(b) {
                return Meeting::Overlap(p);
            }
            // one body touches, and another one may still lie inside
            let deep: Vec<Point> = theirs
                .iter()
                .copied()
                .chain(ours.iter().map(moved))
                .map(|t| t.below(BITE / 2.0))
                .collect();
            let inside = deep
                .into_iter()
                .find(|&p| self.holds_ball(b, p, BITE / 2.0));
            return inside.map_or(
                Meeting::Close(Apart { far: 0.0, at: x.at }),
                Meeting::Overlap,
            );
        }
        // one inside of the other has no surface near it
        if let Some(p) = ours
            .iter()
            .map(|t| moved(t).at[0])
            .find(|&p| b.has_inside(p))
        {
            return Meeting::Overlap(p);
        }
        if let Some(q) = theirs
            .iter()
            .map(|t| t.at[0])
            .find(|&q| self.tree.has_inside(self.back.point(q)))
        {
            return Meeting::Overlap(q);
        }
        near.map_or(Meeting::Clear, Meeting::Close)
    }
}
