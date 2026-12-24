//! Whether a surface passes through itself or lies on itself

mod line;
use std::collections::{HashMap, HashSet};

use crate::bounds::Bounds;
use crate::budget::{Limit, step};
use crate::facet::{DEEP, Facet, are_folded};
use crate::fold::{PLACE, Patch};
use crate::ids::{Id, Side, Table, Triangle};
use crate::solid::{Shell, Shells, Solid};
use crate::tolerance::{FINEST, HAIR, JOIN, SPECK};
use crate::tree::{BoxTree, TreeKind};
use crate::vector::V3;
use crate::winding::Surrounding;
use line::{CROSSING_LENGTH, CROSSING_TILT};

/// Two faces count as folded onto each other when they are this close at an edge, in mm
pub(crate) const CREASE: f64 = 0.5 * FINEST;

/// Triangles lower than this say nothing about folds, in mm
pub(crate) const NEEDLE: f64 = 1.5 * SPECK;

/// What counts as a flaw
#[derive(Clone, Copy, Debug)]
pub(crate) struct FlawLimits {
    /// How deep a crossing has to be
    pub(crate) deep: f64,
    /// How close two faces at an edge have to be to count as folded
    pub(crate) crease: f64,
    /// How high a triangle has to be to say something about a fold
    pub(crate) needle: f64,
}

/// The mildest limits that a Boolean uses, so everything it returns passes
pub(crate) const MILD: FlawLimits = FlawLimits {
    deep: DEEP,
    crease: CREASE,
    needle: NEEDLE,
};

impl Solid {
    /// All triangles as facets
    fn all_facets(&self, deep: f64) -> Table<Triangle, Facet> {
        self.places().map(|t| Facet::new(t, deep)).collect()
    }

    /// Whether `t` and `u` have an edge in common
    #[inline]
    fn are_neighbors(&self, t: Triangle, u: Triangle) -> bool {
        t.sides().iter().any(|&h| self.pair()[h].triangle() == u)
    }

    /// A place where the surface passes through itself or folds back onto itself, or `None`
    ///
    /// Surfaces that only touch do not count. Refusing a sound solid is worse than missing a flaw
    /// too small to see. So a crossing has to be deeper than rounding, and a triangle too low to
    /// have a sure direction says nothing about a fold. The limits are the mildest that a Boolean
    /// uses, so what it finds sound passes here
    ///
    /// Every operation that can bend a surface through itself asks this one search. Only a Boolean
    /// has a faster one, `flaws`, which misses surfaces that cross along nothing but edges, like
    /// two boxes with parallel sides. It asks for those only where a wide hair moved a solid or the
    /// result has another flaw, and gives one that crosses back when no nudge makes a better one
    ///
    /// Fails only when the budget is used up
    pub fn self_crossing(&self) -> Result<Option<V3>, Limit> {
        let facets = self.all_facets(MILD.deep);
        if let Some(h) = self.fold(&facets, MILD) {
            return Ok(Some((self.corner(h) + self.corner(h.after())) * 0.5));
        }
        let tree = tree_over(&facets, 0.0);
        let mut long = LongWalk::default();
        let mut search = CrossingSearch::new(self, &facets, &tree);
        tree.any_meeting_unless(
            |i, j| long.skips(&facets, &tree, i, j),
            |i, j| Ok(search.meets(Triangle::new(i), Triangle::new(j))),
        )?;
        Ok(search.found)
    }

    /// The surfaces that pass through each other, the lower number first, with a place for each two
    pub(crate) fn crossing_shells(
        &self,
        shells: &Shells,
    ) -> Result<HashMap<[Shell; 2], V3>, Limit> {
        let facets = self.all_facets(MILD.deep);
        let tree = tree_over(&facets, 0.0);
        let mut long = LongWalk::default();
        let mut search = CrossingSearch::new(self, &facets, &tree);
        let mut places = HashMap::new();
        tree.any_meeting_unless(
            |i, j| long.skips(&facets, &tree, i, j),
            |i, j| {
                let [t, u] = [i, j].map(Triangle::new);
                let mut key = [shells.of[t], shells.of[u]];
                key.sort_unstable();
                if key[0] != key[1] && !places.contains_key(&key) && search.meets(t, u) {
                    places.extend(search.found.take().map(|at| (key, at)));
                }
                Ok(false)
            },
        )?;
        Ok(places)
    }

    /// Two triangles where the surface passes through itself or folds back onto itself
    pub(crate) fn crossing_triangles(&self) -> Result<Option<[Triangle; 2]>, Limit> {
        let facets = self.all_facets(MILD.deep);
        if let Some(h) = self.fold(&facets, MILD) {
            return Ok(Some([h, self.pair()[h]].map(Side::triangle)));
        }
        let tree = tree_over(&facets, 0.0);
        let mut long = LongWalk::default();
        let mut search = CrossingSearch::new(self, &facets, &tree);
        let mut two = None;
        tree.any_meeting_unless(
            |i, j| long.skips(&facets, &tree, i, j),
            |i, j| {
                let pair = [i, j].map(Triangle::new);
                let meets = search.meets(pair[0], pair[1]);
                if meets {
                    two = Some(pair);
                }
                Ok(meets)
            },
        )?;
        Ok(two)
    }

    /// Whether anything is wrong with a closed surface
    pub(crate) fn flaws(&self, limits: FlawLimits) -> Result<Flaws, Limit> {
        let facets = self.all_facets(limits.deep);
        if self.fold(&facets, limits).is_some() {
            return Ok(Flaws::TANGLED);
        }
        facet_flaws(&facets, self.pair())
    }

    /// The same for a surface where no two of the triangles without a mark in `changed` have a flaw
    /// between them
    pub(crate) fn flaws_near(
        &self,
        changed: &Table<Triangle, bool>,
        limits: FlawLimits,
    ) -> Result<Flaws, Limit> {
        if changed.iter().all(|&n| n) {
            return self.flaws(limits);
        }
        let chosen: Vec<Triangle> = changed.marked().collect();
        let facet = |t: Triangle| Facet::new(self.triangle(t), limits.deep);
        let facets: Table<Chosen, Facet> = chosen.iter().map(|&t| facet(t)).collect();
        for (own, &t) in facets.iter().zip(&chosen) {
            for h in t.sides() {
                let other = self.pair()[h].triangle();
                if changed[other] && !self.leads(h) {
                    continue;
                }
                let beyond = facet(other);
                // from the same side as in `fold`
                let (a, b) = if self.leads(h) {
                    (own, &beyond)
                } else {
                    (&beyond, own)
                };
                if a.height >= limits.needle
                    && b.height >= limits.needle
                    && are_folded(a.at, b.at, limits.crease)
                {
                    return Ok(Flaws::TANGLED);
                }
            }
        }
        if chosen.is_empty() {
            return Ok(Flaws::default());
        }
        let mut search = FlawSearch {
            pair: self.pair(),
            facet,
            seen: Flaws::default(),
        };
        let tree = tree_over(&facets, SKIN);
        let groups = facet_groups(&facets, &tree);
        let is_met = tree.any_meeting_unless(
            |i, j| groups[i].is_clear_of(&groups[j]),
            |i, j| {
                let (i, j) = (Chosen::new(i), Chosen::new(j));
                search.meets((chosen[i.row()], &facets[i]), (chosen[j.row()], &facets[j]))
            },
        )?;
        if is_met {
            return Ok(search.ended(true));
        }
        let mut stack = Vec::new();
        let mut found = Vec::new();
        for t in self.triangles_in(tree.nodes[0].bounds.grown(2.0 * SKIN)) {
            if changed[t] {
                continue;
            }
            let own = facet(t);
            let alone = FacetGroup {
                room: Bounds::of(&own.at),
                normals: Bounds::point(own.normal),
            };
            found.clear();
            tree.collect_unless(
                alone.room.grown(SKIN),
                |i| alone.is_clear_of(&groups[i]),
                &mut stack,
                &mut found,
            );
            step(1 + found.len())?;
            for &i in &found {
                let i = Chosen::new(i as usize);
                if search.meets((t, &own), (chosen[i.row()], &facets[i]))? {
                    return Ok(search.ended(true));
                }
            }
        }
        Ok(search.ended(false))
    }

    /// An edge at which the surface folds back onto itself, when it is that close to itself
    fn fold(&self, facets: &Table<Triangle, Facet>, limits: FlawLimits) -> Option<Side> {
        self.pair().ids().find(|&h| {
            let (a, b) = (&facets[h.triangle()], &facets[self.pair()[h].triangle()]);
            self.leads(h)
                && a.height >= limits.needle
                && b.height >= limits.needle
                && are_folded(a.at, b.at, limits.crease)
        })
    }

    /// Whether two faces lie on each other and face opposite ways, with nothing between them
    ///
    /// Such a skin has no volume and passes through nothing, so neither the volume nor
    /// `self_crossing` shows it
    pub(crate) fn has_skin(&self) -> Result<bool, Limit> {
        Ok(facet_flaws(&self.all_facets(DEEP), self.pair())?.skin)
    }

    /// The triangles whose box meets a room, in order
    pub(crate) fn triangles_in(&self, room: Bounds) -> impl Iterator<Item = Triangle> {
        let beyond = self.points().map(|&p| room.beyond(p));
        // the box stays outside when all three corners lie beyond the same side
        let corners = self.corners().as_slice().as_chunks::<3>().0;
        corners
            .iter()
            .enumerate()
            .filter(move |&(_, &[a, b, c])| beyond[a] & beyond[b] & beyond[c] == 0)
            .map(|(row, _)| Triangle::new(row))
    }
}

crate::ids::id! {
    /// The place of a triangle among the chosen ones
    Chosen
}

pub(crate) fn tree_over<I: Id>(facets: &Table<I, Facet>, room: f64) -> BoxTree {
    BoxTree::new(
        facets
            .iter()
            .map(|f| Bounds::of(&f.at).grown(room))
            .collect(),
    )
}

/// What a search for crossings has at hand. `whole` waits for the first doubt, since most solids
/// have none
pub(crate) struct CrossingSearch<'a> {
    s: &'a Solid,
    facets: &'a Table<Triangle, Facet>,
    tree: &'a BoxTree,
    whole: Option<Surrounding>,
    stack: Vec<u32>,
    pub(crate) found: Option<V3>,
}

impl<'a> CrossingSearch<'a> {
    pub(crate) fn new(s: &'a Solid, facets: &'a Table<Triangle, Facet>, tree: &'a BoxTree) -> Self {
        Self {
            s,
            facets,
            tree,
            whole: None,
            stack: Vec::new(),
            found: None,
        }
    }

    /// Looks at two triangles that lie close to each other. Returns whether the surface crosses
    /// itself there
    pub(crate) fn meets(&mut self, a: Triangle, b: Triangle) -> bool {
        let (one, other) = (&self.facets[a], &self.facets[b]);
        let over = PlaneHeights::over(one.at[0], one.normal, &other.at);
        if over.is_clear() {
            return false;
        }
        let back = PlaneHeights::over(other.at[0], other.normal, &one.at);
        if back.is_clear() {
            return false;
        }
        // two that share an edge can only fold, which is looked for elsewhere
        if self.s.are_neighbors(a, b) {
            return false;
        }
        let along = one.normal.cross(other.normal);
        let (from, to) = over.reach_along(along, &other.at);
        let (low, high) = back.reach_along(along, &one.at);
        let shared = to.min(high) - from.max(low);
        // neighbors around a point have nothing but that point in common
        if shared < JOIN * along.len() {
            return false;
        }
        if over.has_both_sides() {
            self.found = one.pierced_at(other);
        }
        if self.found.is_none() && back.has_both_sides() {
            self.found = other.pierced_at(one);
        }
        if self.found.is_some() {
            return true;
        }
        if shared < 0.5 * CROSSING_LENGTH * along.len() {
            return false;
        }
        let Some(doubt) = self.s.crossing_along_line(self.facets, a, b) else {
            return false;
        };
        let whole = self
            .whole
            .get_or_insert_with(|| Surrounding::of(self.s, self.tree));
        if doubt.crosses(whole, &mut self.stack) {
            self.found = Some(doubt.middle);
        }
        self.found.is_some()
    }
}

/// A walk through a tree that has met `visits` pairs of nodes, and came past the leaves of `done`
/// triangles. `groups` stays empty until some place takes long
#[derive(Default)]
struct LongWalk {
    visits: usize,
    done: usize,
    groups: Vec<FacetGroup>,
}

/// So many pairs of nodes take less than a tenth of a second
const LONG_WALK: usize = 50_000;

impl LongWalk {
    /// Whether the triangles below two nodes of the tree lie in one plane, asked only once a part
    /// takes long
    ///
    /// Thousands of long strips or a fan in a flat face have boxes that all overlap. Other parts
    /// have about ten pairs of nodes for each triangle, and there the groups would cost more than
    /// they save. The walk goes from place to place, so it tells early that one of them is crowded
    fn skips(
        &mut self,
        facets: &Table<Triangle, Facet>,
        tree: &BoxTree,
        i: usize,
        j: usize,
    ) -> bool {
        if self.groups.is_empty() {
            self.visits += 1;
            if i == j
                && let TreeKind::Leaf { count, .. } = tree.nodes[i].kind
            {
                self.done += count as usize;
            }
            if self.visits < 32 * self.done + LONG_WALK {
                return false;
            }
            self.groups = facet_groups(facets, tree);
        }
        self.groups[i].is_flat_with(&self.groups[j])
    }
}

/// How high the corners of a triangle are over the plane of another one
#[derive(Clone, Copy)]
struct PlaneHeights {
    a: f64,
    b: f64,
    c: f64,
}

impl PlaneHeights {
    #[inline]
    fn over(o: V3, n: V3, at: &[V3; 3]) -> Self {
        let [a, b, c] = at.map(|p| n.x * (p.x - o.x) + n.y * (p.y - o.y) + n.z * (p.z - o.z));
        Self { a, b, c }
    }

    /// Whether the triangle has no more than a corner in the plane, so that the two have no line in
    /// common
    #[inline]
    fn is_clear(self) -> bool {
        let Self { a, b, c } = self;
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
        let Self { a, b, c } = self;
        (a > SPECK || b > SPECK || c > SPECK) && (a < -SPECK || b < -SPECK || c < -SPECK)
    }

    /// From where to where the triangle meets the plane, measured along the line that both planes
    /// share
    fn reach_along(self, along: V3, at: &[V3; 3]) -> (f64, f64) {
        let (mut low, mut high) = (f64::INFINITY, f64::NEG_INFINITY);
        let height = [self.a, self.b, self.c];
        for i in 0..3 {
            let (p, q) = (height[i], height[(i + 1) % 3]);
            let x = at[i].dot(along);
            if p.abs() <= SPECK {
                (low, high) = (low.min(x), high.max(x));
            } else if p > 0.0 && q < -SPECK || p < 0.0 && q > SPECK {
                let y = x + (at[(i + 1) % 3].dot(along) - x) * p / (p - q);
                (low, high) = (low.min(y), high.max(y));
            }
        }
        (low, high)
    }
}

/// What is wrong with a closed surface. After a tangle the search ends, so the other two can be
/// missed then
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Flaws {
    /// It passes through itself or is folded onto itself
    pub(crate) tangled: bool,
    /// Two of its faces lie on each other with nothing between them
    pub(crate) skin: bool,
    /// Some place looked like a skin at first, whatever came of it
    pub(crate) doubtful: bool,
}

impl Flaws {
    const TANGLED: Self = Self {
        tangled: true,
        skin: false,
        doubtful: false,
    };
}

/// What a search for flaws has at hand. `facet` gives any triangle of the solid
struct FlawSearch<'a, F> {
    pair: &'a Table<Side, Side>,
    facet: F,
    seen: Flaws,
}

/// Triangles lower than this are no place to start the search for a skin, in mm. Cleaning may turn
/// them
const LEAST_SEED: f64 = 5.0 * SPECK;

/// What one pair of triangles counts for in the search for a skin, which looks at the 16 pairs
/// around it
const SKIN_STEPS: usize = 64;

impl<F: Fn(Triangle) -> Facet> FlawSearch<'_, F> {
    /// Looks at two triangles that lie close to each other. Returns whether one passes through the
    /// other
    fn meets(
        &mut self,
        (a, first): (Triangle, &Facet),
        (b, second): (Triangle, &Facet),
    ) -> Result<bool, Limit> {
        if first.is_pierced_by(second) || second.is_pierced_by(first) {
            return Ok(true);
        }
        if self.seen.skin || first.height <= LEAST_SEED || second.height <= LEAST_SEED {
            return Ok(false);
        }
        // the distance from the first to the second is not quite the one back, and the search can
        // come to either of them first. So a skin seen from one side is enough
        let (there, back) = (first.lies_on(second), second.lies_on(first));
        self.seen.doubtful |= there || back;
        self.seen.skin = there && self.is_skin(a, b)? || back && self.is_skin(b, a)?;
        Ok(false)
    }

    fn ended(self, tangled: bool) -> Flaws {
        Flaws {
            tangled,
            ..self.seen
        }
    }

    /// Whether two triangles are part of a skin: they face opposite ways and cover each other with
    /// nothing between them
    ///
    /// The skin counts from the same width on as a fold in a file. Cleaning can leave slivers of
    /// narrower ones
    ///
    /// The tip of a sound wedge is as thin. But whoever follows its two sides comes to where they
    /// are farther apart, while a skin ends before that. The corners of a skin can lie off its
    /// faces by a hair, so only two hairs show a wedge. The search starts at `a` and `b`, which lie
    /// on each other
    fn is_skin(&self, a: Triangle, b: Triangle) -> Result<bool, Limit> {
        let mut all = Patch::NONE;
        let mut seen = HashSet::from([(a, b)]);
        let mut work = vec![(a, b)];
        while let Some((x, y)) = work.pop() {
            step(SKIN_STEPS)?;
            let (one, other) = ((self.facet)(x), (self.facet)(y));
            if let Some(patch) = one.patch_on(&other, SKIN) {
                all = all.join(patch);
            }
            // both sides go on over the same edge or over two different ones
            let around = |t: Triangle| {
                let [i, j, k] = t.sides().map(|h| self.pair[h].triangle());
                [i, j, k, t]
            };
            for next in around(x) {
                for beside in around(y) {
                    // behind an edge lies another face, and where that leads says nothing about
                    // this one
                    let (after_one, after_other) = ((self.facet)(next), (self.facet)(beside));
                    let goes_on = is_level(&one, &after_one) && is_level(&other, &after_other);
                    if !goes_on || !seen.insert((next, beside)) {
                        continue;
                    }
                    let part = after_one.part_over(&after_other);
                    if part.len() < 3 {
                        continue;
                    }
                    if after_other.most_over(&part) > 2.0 * SKIN {
                        return Ok(false);
                    }
                    work.push((next, beside));
                }
            }
        }
        Ok(all.width() > PLACE)
    }
}

/// Whether any triangle passes through another or forms a skin with it
///
/// The search looks for edges that go through the inside of a triangle, so it misses surfaces that
/// cross at nothing but edges and corners
pub(crate) fn facet_flaws(
    facets: &Table<Triangle, Facet>,
    pair: &Table<Side, Side>,
) -> Result<Flaws, Limit> {
    let tree = tree_over(facets, SKIN);
    let groups = facet_groups(facets, &tree);
    let mut search = FlawSearch {
        pair,
        facet: |t| facets[t],
        seen: Flaws::default(),
    };
    let tangled = tree.any_meeting_unless(
        |i, j| groups[i].is_clear_of(&groups[j]),
        |a, b| {
            let (a, b) = (Triangle::new(a), Triangle::new(b));
            search.meets((a, &facets[a]), (b, &facets[b]))
        },
    )?;
    Ok(search.ended(tangled))
}

/// The box around all triangles below a node of a tree, and the one around their unit normals
#[derive(Clone, Copy, Debug)]
struct FacetGroup {
    room: Bounds,
    normals: Bounds,
}

/// The groups for all nodes of a tree over `facets`
fn facet_groups<I: Id>(facets: &Table<I, Facet>, tree: &BoxTree) -> Vec<FacetGroup> {
    let none = FacetGroup {
        room: Bounds::NONE,
        normals: Bounds::NONE,
    };
    let mut groups = vec![none; tree.nodes.len()];
    // the children of a node have higher numbers
    for (i, node) in tree.nodes.iter().enumerate().rev() {
        groups[i] = match node.kind {
            TreeKind::Branch { right } => {
                let (a, b) = (&groups[i + 1], &groups[right as usize]);
                FacetGroup {
                    room: a.room.join(b.room),
                    normals: a.normals.join(b.normals),
                }
            }
            TreeKind::Leaf { first, count } => tree.order[TreeKind::leaf(first, count)]
                .iter()
                .fold(none, |g, &t| {
                    let f = &facets[I::new(t as usize)];
                    FacetGroup {
                        room: f.at.iter().fold(g.room, |b, &p| b.with(p)),
                        normals: g.normals.with(f.normal),
                    }
                }),
        };
    }
    groups
}

impl FacetGroup {
    /// Whether all triangles of both groups lie in about one plane, where none can cross another
    fn is_flat_with(&self, b: &Self) -> bool {
        if !self.room.only_touches(b.room) {
            return false;
        }
        let turn = self.normals.join(b.normals).size();
        turn.x.max(turn.y).max(turn.z) < 0.5 * CROSSING_TILT
    }

    /// Whether no triangle of one group can have a flaw with one of the other
    ///
    /// Where two boxes only touch, an edge that goes through the inside of a triangle would have to
    /// leave its box. The triangles of a flat face all share a box without height, so a face with
    /// thousands of them needs no search. A skin also needs triangles that face opposite ways, and
    /// `lies_on` allows them no more than this
    fn is_clear_of(&self, b: &Self) -> bool {
        let back = Bounds {
            low: b.normals.high * -1.0,
            high: b.normals.low * -1.0,
        };
        self.room.only_touches(b.room) && !self.normals.grown(0.002).touches(back)
    }
}

/// Two faces with less than this between them have nothing between them, in mm. A Boolean joins
/// faces that are this close
const SKIN: f64 = HAIR;

impl Facet {
    /// Whether two triangles face opposite ways, and all that they share is thinner than a skin
    fn lies_on(&self, b: &Self) -> bool {
        if self.normal.dot(b.normal) > -0.999_999 {
            return false;
        }
        let part = self.part_over(b);
        part.len() >= 3 && b.most_over(&part) <= SKIN
    }
}

/// Whether a face goes on from one triangle to the next, within a degree
fn is_level(a: &Facet, b: &Facet) -> bool {
    a.normal.dot(b.normal) > 0.9998
}

#[cfg(test)]
mod tests;
