//! Where a layer goes at every corner of the faces that it covers

use std::collections::{HashMap, HashSet};

use crate::bounds::Bounds;
use crate::edge::SAME_FACE;
use crate::ids::{Id, Side, Table, Triangle, id};
use crate::level::Level;
use crate::nearest::closest_on_triangle;
use crate::offset::fit::{LEAST_TURN, ONE_WAY, PlaneFit, middle_way, on_level, on_levels_of};
use crate::offset::layer::{Layer, LayerSide, PlateEnds};
use crate::offset::proof::FARTHEST;
use crate::surface::Surface;
use crate::tolerance::LEVEL;
use crate::tree::BoxTree;
use crate::vector::{ORIGIN, V3};

/// How often folded corners move back at most, which is how many of them in a row can stray
const MOST_SETTLED: usize = 32;

id! {
    /// A part of a face that comes together at a point
    PlaceId
}

/// The places of the two sides that end at the tip of a cone, in one of its triangles
#[derive(Clone, Copy, Debug)]
pub(super) struct TipPlaces {
    /// For the side that starts at the tip
    pub(super) out: PlaceId,
    /// For the one that ends there
    pub(super) back: PlaceId,
}

/// What the layer is made of. Each triangle corner stands for the part of its face around the point
#[derive(Clone, Debug)]
pub(super) struct LayerPlan {
    /// The place of each triangle corner. Only the covered ones have any
    places: Table<Side, Option<PlaceId>>,
    /// The move from the surface to the far side of the layer
    pub(super) far: Table<PlaceId, V3>,
    /// The move from the surface to the near side of the layer
    pub(super) near: Table<PlaceId, V3>,
    /// How far each triangle moves along its normal
    pub(super) heights: Table<Triangle, f64>,
    /// At the tip of a cone that the layer opens around, each side that ends there has a place of
    /// its own. By the triangle corner at the tip
    pub(super) tips: HashMap<Side, TipPlaces>,
    /// Whether any end was moved onto a face that bends away
    pub(super) is_bent: bool,
}

impl LayerPlan {
    /// The place of a corner of a covered triangle
    pub(super) fn place(&self, h: Side) -> PlaceId {
        self.places[h].expect("every corner of a covered triangle has a place")
    }

    /// The place at the start of a side
    pub(super) fn at_start(&self, h: Side) -> PlaceId {
        self.tips.get(&h).map_or_else(|| self.place(h), |t| t.out)
    }

    /// The place at the end of a side
    pub(super) fn at_end(&self, h: Side) -> PlaceId {
        let next = h.after();
        self.tips
            .get(&next)
            .map_or_else(|| self.place(next), |t| t.back)
    }
}

/// The triangles around a corner that the layer covers without a break
struct Fan {
    /// Counterclockwise
    sides: Vec<Side>,
    /// Whether it ends at other faces, and does not go all the way around
    is_open: bool,
}

/// A move to the far side that has to end on the faces beyond
struct Bend<'a> {
    from: V3,
    by: V3,
    /// The planes of the own face alone
    own: &'a PlaneFit,
    /// A triangle of each face beyond
    walls: &'a [Triangle],
    /// The direction of the own face, and the height that holds exactly along it
    up: V3,
    level: Option<f64>,
}

/// The planes that a corner has to reach
#[derive(Default)]
struct Wanted {
    far: PlaneFit,
    near: PlaneFit,
    /// The planes of facets on known faces, and of the ends
    known: Vec<Level>,
    /// Whether the layer goes on smoothly from known faces over others
    is_mixed: bool,
}

/// What a corner has to do with the faces beyond the end of a layer
#[derive(Default)]
struct Ends {
    /// The open faces that the layer ends at
    open: Vec<V3>,
    /// The ones of them that also hold back the far side
    stops: Vec<V3>,
    /// The faces that the far side has to end on, by a triangle of each
    walls: Vec<Triangle>,
}

impl Layer<'_> {
    /// Solves where the layer goes at every corner of the covered faces
    pub(super) fn plan(self) -> LayerPlan {
        let s = self.solid;
        let mut tree = None;
        let mut out = LayerPlan {
            places: Table::filled(s.corners().len(), None),
            far: Table::new(),
            near: Table::new(),
            heights: self.facet_heights(),
            tips: HashMap::new(),
            is_bent: false,
        };
        for h in s.corners().ids() {
            if !self.kept[h.triangle()] || out.places[h].is_some() {
                continue;
            }
            let fan = self.covered_fan(h);
            for &k in &fan.sides {
                out.places[k] = Some(Id::new(out.far.len()));
            }
            self.plan_corner(&fan, &mut out, &mut tree);
        }
        self.part_tips(&mut out);
        self.pull_back(&mut out);
        self.settle(&mut out);
        out
    }

    fn covered_fan(self, h: Side) -> Fan {
        let pair = self.solid.pair();
        let mut first = h;
        let mut k = h;
        loop {
            // the side before `k` in the fan is `k` itself, shared with the triangle on its right
            if !self.is_joined(k) {
                first = k;
                break;
            }
            k = pair[k].after();
            if k == h {
                break;
            }
        }
        let is_open = !self.is_joined(first);
        let mut sides = vec![first];
        k = first;
        while !(is_open && !self.is_joined(k.before())) {
            k = pair[k.before()];
            if k == first {
                break;
            }
            sides.push(k);
        }
        Fan { sides, is_open }
    }

    fn plan_corner(self, fan: &Fan, out: &mut LayerPlan, tree: &mut Option<BoxTree>) {
        let s = self.solid;
        let spec = self.spec;
        let (first, last) = (fan.sides[0], fan.sides[fan.sides.len() - 1]);
        // the plane of the largest triangle, which holds exactly so that flat faces stay flat
        let mut main_at = first;
        for &k in &fan.sides {
            if s.normal(k.triangle()).len() > s.normal(main_at.triangle()).len() {
                main_at = k;
            }
        }
        let up = s.unit_normal(main_at);
        let level = s
            .on_round(main_at)
            .is_none()
            .then(|| out.heights[main_at.triangle()]);
        let leveled = |by: V3| level.map_or(by, |height| on_level(by, up, height));
        let mut wanted = self.wanted_over(fan, &out.heights);
        // where the layer goes without the open faces
        let goes =
            (spec.ends == PlateEnds::Past && fan.is_open).then(|| leveled(wanted.far.solve()));
        let own_planes = wanted.far.clone();
        let ends = if fan.is_open {
            self.ends_beside([first, last.before()], goes, &mut wanted)
        } else {
            Ends::default()
        };
        let mut by = leveled(wanted.far.solve());
        if wanted.is_mixed {
            by = on_levels_of(by, &wanted.known);
        }
        let bent = (!ends.walls.is_empty())
            .then(|| {
                let bend = Bend {
                    from: s.corner(first),
                    by,
                    own: &own_planes,
                    walls: &ends.walls,
                    up,
                    level,
                };
                self.onto_walls(tree.get_or_insert_with(|| s.tree(0.0)), &bend)
            })
            .flatten();
        out.is_bent |= bent.is_some();
        // a face that bends away has left its plane by the far side
        out.far
            .push(bent.unwrap_or_else(|| self.ended(by, up, &ends.stops)));
        let near = on_level(wanted.near.solve(), up, spec.start_height());
        out.near.push(self.ended(near, up, &ends.open));
    }

    /// The planes that the faces of the layer ask for around a corner
    fn wanted_over(self, fan: &Fan, heights: &Table<Triangle, f64>) -> Wanted {
        let s = self.solid;
        let mut out = Wanted::default();
        // a round face asks for the distance from its true surface and not from its facets
        let mut rounds = Vec::new();
        for &k in &fan.sides {
            let normal = s.unit_normal(k);
            let height = heights[k.triangle()];
            match s.on_round(k) {
                Some(way) => rounds.push(way),
                None => out.far.add(normal, height),
            }
            match s.surface_at(k) {
                Surface::Free | Surface::Unknown { .. } => out.is_mixed = true,
                _ => out.known.push(Level { normal, height }),
            }
            out.near.add(normal, self.spec.start_height());
        }
        for round in rounds {
            // two faces that run smoothly into each other ask for the same, apart from rounding
            if !out.far.asks_along(round) {
                out.far.add(round, self.spec.height());
            }
        }
        out
    }

    /// Adds the planes of the faces beyond the two sides where the layer ends. `goes` is where it
    /// would go without them, if it may
    fn ends_beside(self, sides: [Side; 2], goes: Option<V3>, wanted: &mut Wanted) -> Ends {
        let s = self.solid;
        let spec = self.spec;
        let mut out = Ends::default();
        for side in sides {
            let own = s.unit_normal(side);
            let across = self.beyond(side);
            let normal = s.normal(across).unit();
            // a face that goes on almost straight says nothing about where to stop
            if normal.dot(own).abs() > SAME_FACE || self.is_arc(side) {
                continue;
            }
            let is_kept = self.kept[across];
            // where two covered faces meet, slabs that go straight up cover all of the corner
            // between them. Only a plate has to end at the other face where they would go through
            // it, as nothing trims it
            if is_kept && (spec.skin > 0.0 || normal.dot(own) > 0.0) {
                // at the edge itself they reach a little into each other
                wanted.near.add(normal, spec.start_height());
                continue;
            }
            let height = if is_kept {
                spec.start_height()
            } else {
                spec.end_height()
            };
            wanted.near.add(normal, height);
            if !is_kept {
                out.open.push(normal);
            }
            // at an inner edge the solid goes on beyond that plane, and nothing would cut the layer
            // off there
            let is_past = goes.is_some_and(|way| way.dot(normal) > height);
            if is_past && !is_kept && s.bulge(side) > 0.0 {
                continue;
            }
            wanted.far.add(normal, height);
            wanted.known.push(Level { normal, height });
            if !is_kept {
                out.stops.push(normal);
            }
            let is_plate = spec.ends == PlateEnds::OnFaces && spec.skin == 0.0;
            if is_plate && (is_kept || spec.side == LayerSide::Inside) {
                out.walls.push(across);
            }
        }
        out
    }

    /// Moves corners that stray to the side back over the middle of the facets around them
    ///
    /// Where facets of round faces that turn a little meet along one line, as at a shallow valley
    /// between two balls, the place at the full depth over all of them can lie far along that line.
    /// The layer would be too thick over the next facets, which are below it there. Between flat
    /// faces that place is right, and only it keeps all of them flat
    fn pull_back(self, p: &mut LayerPlan) {
        let most = FARTHEST * self.spec.depth;
        let mut seen: HashSet<PlaceId> = HashSet::new();
        for h in self.kept.marked().flat_map(Triangle::sides) {
            let place = p.place(h);
            if p.far[place].len() > most
                && seen.insert(place)
                && let Some(by) = self.middle_move(p, h)
                && by.len() < p.far[place].len()
            {
                p.far[place] = by;
            }
        }
    }

    /// The move of a corner through the middle of the facets around it, which gains the height of
    /// each. `None` where the layer ends there, or a round or more than one flat face has a say
    fn middle_move(self, p: &LayerPlan, h: Side) -> Option<V3> {
        let s = self.solid;
        let main = s
            .fan(h)
            .max_by(|&a, &b| {
                let area = |k: Side| s.normal(k.triangle()).len();
                area(a).total_cmp(&area(b))
            })
            .unwrap_or(h);
        let up = s.unit_normal(main);
        let mut ways = Vec::new();
        let mut most: f64 = 0.0;
        for k in s.fan(h) {
            let t = k.triangle();
            let way = s.unit_normal(k);
            let is_flat = matches!(
                s.surface_at(k),
                Surface::Flat { .. } | Surface::Unknown { flat: true, .. }
            );
            let tilts = is_flat && way.dot(up) < 1.0 - 1e-10;
            if !self.kept[t] || p.place(k) != p.place(h) || s.on_round(k).is_some() || tilts {
                return None;
            }
            ways.push(way);
            most = most.max(p.heights[t].abs());
        }
        let by = middle_way(&ways)? * (self.spec.side.sign() * most);
        Some(on_level(by, up, p.heights[main.triangle()]))
    }

    /// Moves the corners of folded triangles through the middle of the facets around them, if fewer
    /// fold then
    ///
    /// Where the facets around a point turn almost along one line, the place at the full depth over
    /// all of them lies far off to the side. A narrow strip of facets folds over there, although
    /// the surface is only slightly curved
    fn settle(self, p: &mut LayerPlan) {
        let mut folded = self.tight(p);
        let most = folded.marked().count();
        let far = p.far.clone();
        let mut done: HashSet<usize> = HashSet::new();
        // a corner that moves back leaves the next one behind that strays the same way
        for _ in 0..MOST_SETTLED {
            let before = done.len();
            for h in folded.marked().flat_map(Triangle::sides) {
                let place = p.place(h);
                if done.insert(place.row())
                    && let Some(by) = self.settled_move(p, h)
                {
                    p.far[place] = by;
                }
            }
            if done.len() == before {
                break;
            }
            folded = self.tight(p);
        }
        if folded.marked().count() >= most {
            p.far = far;
        }
    }

    /// The move of a corner to the far side through the middle of the facets around it, and along
    /// the open face where it ends there. `None` where a round or more than one open face has a say
    fn settled_move(self, p: &LayerPlan, h: Side) -> Option<V3> {
        let s = self.solid;
        let spec = self.spec;
        let height = spec.height();
        let mut ways = Vec::new();
        let mut main = h;
        let mut open: Option<V3> = None;
        let mut is_outer = true;
        for k in s.fan(h) {
            let is_kept = self.kept[k.triangle()];
            if is_kept != self.kept[self.beyond(k)] && s.bulge(k) <= 0.0 {
                is_outer = false;
            }
            let way = s.unit_normal(k);
            if !is_kept {
                if open.unwrap_or(way).dot(way) < ONE_WAY {
                    return None;
                }
                open = Some(way);
                continue;
            }
            let is_even = p.heights[k.triangle()] == height;
            if p.place(k) != p.place(h) || s.on_round(k).is_some() || !is_even {
                return None;
            }
            if s.normal(k.triangle()).len() > s.normal(main.triangle()).len() {
                main = k;
            }
            ways.push(way);
        }
        let up = s.unit_normal(main);
        let way = middle_way(&ways)?;
        let by = on_level(way * height, up, height);
        let Some(end) = open else {
            return Some(by);
        };
        if spec.ends == PlateEnds::Past && is_outer && by.dot(end) > spec.end_height() {
            return Some(by);
        }
        if p.is_bent || end.dot(up).abs() > SAME_FACE {
            return None;
        }
        let along = (way - end * way.dot(end)).unit();
        let start = end * spec.end_height();
        Some(start + along * ((height - start.dot(up)) / along.dot(up)))
    }

    /// Turns a move that goes through the walls beside it so that it ends on them. `None` where it
    /// stays on its side
    ///
    /// The far side of a plate inside a part would otherwise come out of a round face beside it
    fn onto_walls(self, tree: &BoxTree, bend: &Bend<'_>) -> Option<V3> {
        let s = self.solid;
        let of = &s.faces().of;
        let (mut stack, mut found) = (Vec::new(), Vec::new());
        let mut best = bend.by;
        // each step takes the plane of the facet where the last one ended
        for step in 0..6 {
            let mut fit = bend.own.clone();
            let mut most: f64 = 0.0;
            for &wall in bend.walls {
                let p = bend.from + best;
                found.clear();
                tree.collect(Bounds::point(p).grown(best.len()), &mut stack, &mut found);
                let mut gap = f64::INFINITY;
                let mut place = bend.from;
                let mut facet = wall;
                for t in found.iter().map(|&t| Triangle::new(t as usize)) {
                    if of[t] != of[wall] {
                        continue;
                    }
                    let near = closest_on_triangle(p, s.triangle(t));
                    let d = (near - p).len();
                    if d < gap {
                        gap = d;
                        place = near;
                        facet = t;
                    }
                }
                let n = s.normal(facet).unit();
                fit.add(n, (place - bend.from).dot(n));
                // through the surface first, and later on either side of it
                let through = -self.spec.side.sign() * (p - place).dot(n);
                most = most.max(if step == 0 { through } else { through.abs() });
            }
            if most < 1e-6 {
                if step == 0 {
                    return None;
                }
                break;
            }
            best = match bend.level {
                Some(height) => on_level(fit.solve(), bend.up, height),
                None => fit.solve(),
            };
        }
        Some(best)
    }

    /// Shifts a move so that it ends right at the faces beyond the layer, and keeps its height
    /// along `up`
    ///
    /// Facets around a point share the error where they ask for different moves. A wall that rose
    /// above an open face by a hair would leave a film with holes on it, and one in the material
    /// that ended before it would leave a skin. So where the ends do not agree, the move satisfies
    /// all of them
    fn ended(self, by: V3, up: V3, ends: &[V3]) -> V3 {
        let sum = ends.iter().fold(ORIGIN, |sum, &n| sum + n);
        let way = sum - up * sum.dot(up);
        if way.len() <= LEAST_TURN {
            return by;
        }
        let way = way.unit();
        let mut shift: Option<f64> = None;
        for n in ends {
            let lean = n.dot(way);
            // ends that face different ways leave no room to move
            if lean <= LEAST_TURN {
                return by;
            }
            let need = (self.spec.end_height() - n.dot(by)) / lean;
            shift = Some(match (shift, self.spec.side) {
                (None, _) => need,
                (Some(o), LayerSide::Inside) => o.max(need),
                (Some(o), LayerSide::Outside) => o.min(need),
            });
        }
        shift.map_or(by, |most| by + way * most)
    }

    /// How far each facet moves along its normal
    ///
    /// On a round face the corners move by the depth along the true surface, and the facet between
    /// them a little less. A place in the middle of the facet has to stay in line with that
    fn facet_heights(self) -> Table<Triangle, f64> {
        let s = self.solid;
        let height = self.spec.height();
        let mut out = Table::filled(s.triangle_count(), height);
        let mut seen = Table::filled(s.triangle_count(), false);
        for t in self.kept.marked() {
            if seen[t] || !s.surface_at(t.side(0)).is_round() {
                continue;
            }
            let mut facet = vec![t];
            seen[t] = true;
            let (mut sum, mut count) = (0.0, 0.0);
            let mut next = 0;
            while let Some(&k) = facet.get(next) {
                next += 1;
                for h in k.sides() {
                    if let Some(way) = s.on_round(h) {
                        sum += way.dot(s.normal(t).unit());
                        count += 1.0;
                    }
                    let beside = self.beyond(h);
                    if seen[beside] || !self.kept[beside] || !s.is_level(h) {
                        continue;
                    }
                    seen[beside] = true;
                    facet.push(beside);
                }
            }
            if count > 0.0 {
                for k in facet {
                    out[k] = height * sum / count;
                }
            }
        }
        out
    }

    /// Marks triangles that turn over before the layer reaches its full depth, as on a tight round
    pub(super) fn tight(self, p: &LayerPlan) -> Table<Triangle, bool> {
        self.kept
            .numbered()
            .map(|(t, &is_kept)| is_kept && self.shrink(p, t, 1.0) < 0.02)
            .collect()
    }

    /// The share of the depth at which a tight triangle has shrunk to nothing. Beyond the middle of
    /// a round every point is closer to another face
    pub(super) fn focus(self, p: &LayerPlan, t: Triangle) -> f64 {
        (1..100)
            .map(|i| f64::from(i) / 100.0)
            .find(|&share| self.shrink(p, t, share) <= 0.0)
            .unwrap_or(1.0)
    }

    /// Area of a triangle at a share of the depth, over the area it has on the surface. Below 0 it
    /// faces back
    pub(super) fn shrink(self, p: &LayerPlan, t: Triangle, share: f64) -> f64 {
        let s = self.solid;
        let [a, b, c] = t.sides().map(|h| s.corner(h) + p.far[p.place(h)] * share);
        let n = s.normal(t);
        (b - a).cross(c - a).dot(n) / n.dot(n)
    }

    /// The move of a single triangle to the far side: along its normal, or along the faces beside
    /// it where the layer ends
    pub(super) fn straight_up(self, p: &LayerPlan, t: Triangle) -> V3 {
        let s = self.solid;
        let own = s.normal(t).unit();
        let mut fit = PlaneFit::default();
        for out in t.sides().into_iter().flat_map(|h| s.fan(h)) {
            for k in [out, out.before()] {
                let beyond = self.beyond(k);
                if !self.kept[k.triangle()] || self.kept[beyond] {
                    continue;
                }
                let n = s.normal(beyond).unit();
                if n.dot(own).abs() <= SAME_FACE {
                    fit.add(n, self.spec.end_height());
                }
            }
        }
        let plain = own * p.heights[t];
        if fit.is_free() {
            return plain;
        }
        fit.add(own, p.heights[t]);
        let up = fit.solve();
        // between ends that face different ways there may be no such move
        if (up.dot(own) - p.heights[t]).abs() > LEVEL {
            plain
        } else {
            up
        }
    }
}
