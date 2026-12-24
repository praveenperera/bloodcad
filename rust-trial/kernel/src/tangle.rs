//! `cad/tangle.blood`, with the first half of `printing_crossing.blood`
//!
//! Not ported: what decides a doubtful crossing along a line, by how often the whole surface runs around a point

use crate::bounds::Bounds;
use crate::clean::height_and_normal;
use crate::fault::Fault;
use crate::fold::{PLACE, Patch};
use crate::math::V3;
use crate::solid::Solid;
use crate::tolerance::{FINEST, HAIR, JOIN, SPECK};
use crate::tree::{BoxTree, TreeKind};
use std::collections::HashSet;

/// Crossings up to this depth stay unseen, in mm
pub const DEEP: f64 = 1.1 * SPECK;
const SKIN: f64 = HAIR;
const LEAST_SEED: f64 = 5.0 * SPECK;
const CREASE: f64 = 0.5 * FINEST;
const NEEDLE: f64 = 1.5 * SPECK;
const LONG_WALK: usize = 50_000;
const CROSSING_TILT: f64 = 1e-3;
const CROSSING_LENGTH: f64 = 100.0 * SPECK;
const CROSSING_DEPTH: f64 = 2.0 * SPECK;

/// A triangle with its unit normal and smallest height, and how deep a crossing with it has to be to count
#[derive(Clone, Copy)]
pub struct Facet {
    pub at: [V3; 3],
    pub normal: V3,
    pub height: f64,
    pub deep: f64,
}

pub fn facet_of(at: [V3; 3], deep: f64) -> Facet {
    let (height, normal) = height_and_normal(at[0], at[1], at[2]);
    Facet { at, normal, height, deep }
}

/// What is wrong with a closed surface
pub struct Flaws {
    pub tangled: bool,
    pub skin: bool,
    pub doubtful: bool,
}

/// What a search for flaws has seen so far
struct FlawSearch {
    skin: bool,
    doubtful: bool,
}

/// The box around all triangles below a node of a tree, and the one around their unit normals
#[derive(Clone, Copy)]
struct FacetGroup {
    room: Bounds,
    normals: Bounds,
}

impl FacetGroup {
    fn is_clear_of(&self, b: &FacetGroup) -> bool {
        self.room.only_touches(&b.room)
            && !self
                .normals
                .grown(0.002)
                .touches(&Bounds { low: b.normals.high.times(-1.0), high: b.normals.low.times(-1.0) })
    }
}

fn facet_groups(facets: &[Facet], tree: &BoxTree) -> Vec<FacetGroup> {
    let mut groups = vec![FacetGroup { room: Bounds::none(), normals: Bounds::none() }; tree.nodes.len()];
    for i in (0..tree.nodes.len()).rev() {
        groups[i] = match tree.nodes[i].kind {
            TreeKind::Branch { right } => FacetGroup {
                room: groups[i + 1].room.join(groups[right].room),
                normals: groups[i + 1].normals.join(groups[right].normals),
            },
            TreeKind::Leaf { first, count } => {
                let mut g = groups[i];
                for k in first..first + count {
                    let f = facets[tree.order[k]];
                    for p in f.at {
                        g.room = g.room.with(p);
                    }
                    g.normals = g.normals.with(f.normal);
                }
                g
            }
        }
    }
    groups
}

const TANGLED: Flaws = Flaws { tangled: true, skin: false, doubtful: false };

fn flaw_tree(facets: &[Facet]) -> BoxTree {
    BoxTree::new(facets.iter().map(|f| Bounds::of(&[f.at[0], f.at[1], f.at[2]]).grown(SKIN)).collect())
}

/// The heights of the corners of a triangle over the plane of another
#[derive(Clone, Copy)]
struct PlaneHeights {
    a: f64,
    b: f64,
    c: f64,
}

#[inline]
fn heights_over(o: V3, n: V3, at: [V3; 3]) -> PlaneHeights {
    let height = |p: V3| n.x * (p.x - o.x) + n.y * (p.y - o.y) + n.z * (p.z - o.z);
    PlaneHeights { a: height(at[0]), b: height(at[1]), c: height(at[2]) }
}

impl PlaneHeights {
    #[inline]
    fn is_clear(self) -> bool {
        let PlaneHeights { a, b, c } = self;
        if a > SPECK {
            b > SPECK && c >= -SPECK || c > SPECK && b >= -SPECK
        } else if a < -SPECK {
            b < -SPECK && c <= SPECK || c < -SPECK && b <= SPECK
        } else {
            b > SPECK && c > SPECK || b < -SPECK && c < -SPECK
        }
    }
    #[inline]
    fn has_both_sides(self) -> bool {
        let all = [self.a, self.b, self.c];
        all.iter().any(|&h| h > SPECK) && all.iter().any(|&h| h < -SPECK)
    }
    fn reach_along(self, along: V3, at: [V3; 3]) -> (f64, f64) {
        let (mut low, mut high) = (f64::INFINITY, f64::NEG_INFINITY);
        let height = [self.a, self.b, self.c];
        for i in 0..3 {
            let (p, q) = (height[i], height[(i + 1) % 3]);
            let x = at[i].dot(along);
            if p.abs() <= SPECK {
                low = low.min(x);
                high = high.max(x);
            } else if p > 0.0 && q < -SPECK || p < 0.0 && q > SPECK {
                let y = x + (at[(i + 1) % 3].dot(along) - x) * p / (p - q);
                low = low.min(y);
                high = high.max(y);
            }
        }
        (low, high)
    }
}

/// Whether two triangles share more of a line than a point, so that it takes a closer look to say if they cross
fn shares_line(t: &Facet, u: &Facet) -> bool {
    let is_clear_of = |t: &Facet, u: &Facet| {
        let over = u.at.map(|p| t.over(p));
        over.iter().all(|&h| h > SPECK) || over.iter().all(|&h| h < -SPECK)
    };
    if t.height <= CROSSING_DEPTH || u.height <= CROSSING_DEPTH || is_clear_of(t, u) || is_clear_of(u, t) {
        return false;
    }
    let (n, m) = (t.normal, u.normal);
    let cross = n.cross(m);
    if cross.len() < CROSSING_TILT {
        return false;
    }
    let along = cross.unit();
    let tilt = n.dot(m);
    let from = t.at[0].plus(m.minus(n.times(tilt)).times(m.dot(u.at[0].minus(t.at[0])) / (1.0 - tilt * tilt)));
    let (mut low, mut high) = (f64::NEG_INFINITY, f64::INFINITY);
    for f in [t, u] {
        for i in 0..3 {
            let inward = f.normal.cross(f.at[(i + 1) % 3].minus(f.at[i]).unit());
            let start = inward.dot(from.minus(f.at[i])) + SPECK;
            let slope = inward.dot(along);
            if slope.abs() < 1e-12 {
                if start < 0.0 {
                    return false;
                }
            } else if slope > 0.0 {
                low = low.max(-start / slope);
            } else {
                high = high.min(-start / slope);
            }
        }
    }
    high - low > CROSSING_LENGTH
}

/// Leaves out pairs of tree nodes that lie side by side, once a search has gone on for long
struct LongWalk {
    visits: usize,
    done: usize,
    groups: Vec<FacetGroup>,
}

impl LongWalk {
    fn skips(&mut self, facets: &[Facet], tree: &BoxTree, i: usize, j: usize) -> bool {
        if self.groups.is_empty() {
            self.visits += 1;
            if i == j
                && let TreeKind::Leaf { count, .. } = tree.nodes[i].kind
            {
                self.done += count;
            }
            if self.visits < 32 * self.done + LONG_WALK {
                return false;
            }
            self.groups = facet_groups(facets, tree);
        }
        let (a, b) = (&self.groups[i], &self.groups[j]);
        if !a.room.only_touches(&b.room) {
            return false;
        }
        let turn = a.normals.join(b.normals).size();
        turn.x.max(turn.y).max(turn.z) < 0.5 * CROSSING_TILT
    }
}

/// What two triangles that may cross turned out to do
#[derive(Clone, Copy, PartialEq)]
enum Crossing {
    None,
    Found,
    Doubtful,
}

impl Solid {
    /// Whether the surface folds back onto itself or passes through itself
    pub fn crosses_itself(&self) -> Result<bool, Fault> {
        let facets: Vec<Facet> = (0..self.triangle_count()).map(|t| facet_of(self.triangle(t), DEEP)).collect();
        if self.fold(&facets, CREASE, NEEDLE).is_some() {
            return Ok(true);
        }
        let tree = BoxTree::new(facets.iter().map(|f| Bounds::of(&f.at)).collect());
        let mut long = LongWalk { visits: 0, done: 0, groups: vec![] };
        let mut found = Crossing::None;
        tree.any_meeting_unless(
            |i, j| long.skips(&facets, &tree, i, j),
            |i, j| {
                found = self.crossing_of(&facets, i, j);
                found != Crossing::None
            },
        );
        match found {
            Crossing::None => Ok(false),
            Crossing::Found => Ok(true),
            Crossing::Doubtful => Err(Fault::NotPorted("a doubtful crossing along a line")),
        }
    }

    fn crossing_of(&self, facets: &[Facet], a: usize, b: usize) -> Crossing {
        let (one, other) = (&facets[a], &facets[b]);
        let over = heights_over(one.at[0], one.normal, other.at);
        if over.is_clear() {
            return Crossing::None;
        }
        let back = heights_over(other.at[0], other.normal, one.at);
        if back.is_clear() || (3 * a..3 * a + 3).any(|h| self.pair[h] / 3 == b) {
            return Crossing::None;
        }
        let along = one.normal.cross(other.normal);
        let (from, to) = over.reach_along(along, other.at);
        let (low, high) = back.reach_along(along, one.at);
        let shared = to.min(high) - from.max(low);
        if shared < JOIN * along.len() {
            return Crossing::None;
        }
        if over.has_both_sides() && one.is_pierced_by(other) || back.has_both_sides() && other.is_pierced_by(one) {
            return Crossing::Found;
        }
        if shared < 0.5 * CROSSING_LENGTH * along.len() || !shares_line(one, other) {
            return Crossing::None;
        }
        Crossing::Doubtful
    }

    fn flaws(&self, deep: f64, crease: f64, needle: f64) -> Flaws {
        let facets: Vec<Facet> = (0..self.triangle_count()).map(|t| facet_of(self.triangle(t), deep)).collect();
        if self.fold(&facets, crease, needle).is_some() {
            return TANGLED;
        }
        facet_flaws(&facets, &self.pair)
    }

    /// Flaws of a surface where no two of the triangles without a mark in `changed` have one between them
    pub(crate) fn flaws_near(&self, changed: &[bool], deep: f64, crease: f64, needle: f64) -> Flaws {
        if changed.iter().all(|&n| n) {
            return self.flaws(deep, crease, needle);
        }
        let chosen: Vec<usize> = (0..changed.len()).filter(|&t| changed[t]).collect();
        let facets: Vec<Facet> = chosen.iter().map(|&t| facet_of(self.triangle(t), deep)).collect();
        for i in 0..chosen.len() {
            for h in 3 * chosen[i]..3 * chosen[i] + 3 {
                let other = self.pair[h] / 3;
                if changed[other] && !self.leads(h) {
                    continue;
                }
                let beyond = facet_of(self.triangle(other), deep);
                let (a, b) = if self.leads(h) { (facets[i], beyond) } else { (beyond, facets[i]) };
                if a.height >= needle && b.height >= needle && are_folded(a.at, b.at, crease) {
                    return TANGLED;
                }
            }
        }
        let mut search = FlawSearch { skin: false, doubtful: false };
        let tree = flaw_tree(&facets);
        let groups = facet_groups(&facets, &tree);
        let facet = |t: usize| facet_of(self.triangle(t), deep);
        if tree.any_meeting_unless(
            |i, j| groups[i].is_clear_of(&groups[j]),
            |i, j| search.meets(&facets[i], &facets[j], chosen[i], chosen[j], &self.pair, facet),
        ) {
            return search.ended(true);
        }
        let mut stack = vec![];
        let mut found = vec![];
        if chosen.is_empty() {
            return search.ended(false);
        }
        for t in self.triangles_in(tree.nodes[0].bounds.grown(2.0 * SKIN)) {
            if changed[t] {
                continue;
            }
            let own = facet(t);
            let alone = FacetGroup { room: Bounds::of(&own.at), normals: Bounds::of(&[own.normal]) };
            found.clear();
            tree.collect_unless(&alone.room.grown(SKIN), |i| alone.is_clear_of(&groups[i]), &mut stack, &mut found);
            for &i in &found {
                if search.meets(&own, &facets[i], t, chosen[i], &self.pair, facet) {
                    return search.ended(true);
                }
            }
        }
        search.ended(false)
    }

    fn fold(&self, facets: &[Facet], crease: f64, needle: f64) -> Option<usize> {
        for h in 0..self.corners.len() {
            let (a, b) = (&facets[h / 3], &facets[self.pair[h] / 3]);
            if self.leads(h) && a.height >= needle && b.height >= needle && are_folded(a.at, b.at, crease) {
                return Some(h);
            }
        }
        None
    }

    /// Whether two faces lie on each other and face opposite ways, with nothing between them
    pub(crate) fn has_skin(&self) -> bool {
        let facets: Vec<Facet> = (0..self.triangle_count()).map(|t| facet_of(self.triangle(t), DEEP)).collect();
        facet_flaws(&facets, &self.pair).skin
    }
}

impl FlawSearch {
    fn meets(
        &mut self,
        first: &Facet,
        second: &Facet,
        a: usize,
        b: usize,
        pair: &[usize],
        facet: impl Fn(usize) -> Facet,
    ) -> bool {
        if first.is_pierced_by(second) || second.is_pierced_by(first) {
            return true;
        }
        if self.skin || first.height <= LEAST_SEED || second.height <= LEAST_SEED {
            return false;
        }
        let (there, back) = (first.lies_on(second), second.lies_on(first));
        if there || back {
            self.doubtful = true;
        }
        self.skin = there && is_skin(&facet, pair, a, b) || back && is_skin(&facet, pair, b, a);
        false
    }

    fn ended(self, tangled: bool) -> Flaws {
        Flaws { tangled, skin: self.skin, doubtful: self.doubtful }
    }
}

pub(crate) fn facet_flaws(facets: &[Facet], pair: &[usize]) -> Flaws {
    let tree = flaw_tree(facets);
    let mut search = FlawSearch { skin: false, doubtful: false };
    let groups = facet_groups(facets, &tree);
    let tangled = tree.any_meeting_unless(
        |i, j| groups[i].is_clear_of(&groups[j]),
        |a, b| search.meets(&facets[a], &facets[b], a, b, pair, |t| facets[t]),
    );
    search.ended(tangled)
}

fn is_skin(facet: impl Fn(usize) -> Facet, pair: &[usize], a: usize, b: usize) -> bool {
    let mut all = Patch::none();
    let mut seen: HashSet<(usize, usize)> = HashSet::new();
    seen.insert((a, b));
    let mut work = vec![(a, b)];
    while let Some((x, y)) = work.pop() {
        let (one, other) = (facet(x), facet(y));
        if let Some(patch) = one.patch_on(&other, SKIN) {
            all = all.join(patch);
        }
        for i in 0..4 {
            for k in 0..4 {
                let next = (if i < 3 { pair[3 * x + i] / 3 } else { x }, if k < 3 { pair[3 * y + k] / 3 } else { y });
                let (after_one, after_other) = (facet(next.0), facet(next.1));
                if !is_level(&one, &after_one) || !is_level(&other, &after_other) || !seen.insert(next) {
                    continue;
                }
                let part = after_one.part_over(&after_other);
                if part.len() < 3 {
                    continue;
                }
                if after_other.most_over(&part) > 2.0 * SKIN {
                    return false;
                }
                work.push(next);
            }
        }
    }
    all.width() > PLACE
}

fn is_level(a: &Facet, b: &Facet) -> bool {
    a.normal.dot(b.normal) > 0.9998
}

/// Whether two triangles that share an edge face opposite ways and lie within `limit` of each other
pub fn are_folded(a: [V3; 3], b: [V3; 3], limit: f64) -> bool {
    let n = a[1].minus(a[0]).cross(a[2].minus(a[0]));
    let m = b[1].minus(b[0]).cross(b[2].minus(b[0]));
    if n.dot(m) >= 0.0 {
        return false;
    }
    let (up, on, other) = if n.len() >= m.len() { (n, a, b) } else { (m, b, a) };
    for p in other {
        if p.minus(on[0]).dot(up).abs() > limit * up.len() {
            return false;
        }
    }
    true
}

impl Facet {
    fn lies_on(&self, b: &Facet) -> bool {
        if self.normal.dot(b.normal) > -0.999_999 {
            return false;
        }
        let part = self.part_over(b);
        part.len() >= 3 && b.most_over(&part) <= SKIN
    }

    fn most_over(&self, points: &[V3]) -> f64 {
        let mut most: f64 = 0.0;
        for &p in points {
            most = most.max(self.over(p).abs());
        }
        most
    }

    /// Height of a point over the plane of the triangle
    pub fn over(&self, p: V3) -> f64 {
        p.minus(self.at[0]).dot(self.normal)
    }

    fn is_pierced_by(&self, b: &Facet) -> bool {
        self.pierced_at(b).is_some()
    }

    fn pierced_at(&self, b: &Facet) -> Option<V3> {
        let deep = self.deep.max(b.deep);
        let height = [self.over(b.at[0]), self.over(b.at[1]), self.over(b.at[2])];
        for k in 0..3 {
            let p = height[k];
            let q = height[(k + 1) % 3];
            let crosses = p > deep && q < -deep || p < -deep && q > deep;
            if !crosses {
                continue;
            }
            let from = b.at[k];
            let x = from.plus(b.at[(k + 1) % 3].minus(from).times(p / (p - q)));
            if self.holds(x, deep) {
                return Some(x);
            }
        }
        None
    }

    fn holds(&self, x: V3, deep: f64) -> bool {
        for e in 0..3 {
            let side = self.at[(e + 1) % 3].minus(self.at[e]);
            if side.cross(x.minus(self.at[e])).dot(self.normal) <= deep * side.len() {
                return false;
            }
        }
        true
    }
}
