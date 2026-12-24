//! Loose triangles under repair, and the steps that turn them into closed surfaces

use std::collections::{HashMap, HashSet};
use std::f64::consts::TAU;

use crate::bounds::Bounds;
use crate::chosen::sorted_once;
use crate::ids::{Id, PointId, Side, Table, Triangle};
use crate::mesh::{Mesh, six_volumes};
use crate::order::by_key;
use crate::solid::{Solid, Weaving};
use crate::tree::BoxTree;
use crate::trig::atan2;
use crate::vector::V3;

use super::edges::{EdgeKey, Edges, edge_key};
use super::error::{RepairError, RepairErrorKind};
use super::report::RepairReport;

/// Where a triangle comes from
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Origin {
    /// From the mesh, and whether it faces the other way now
    Given { turned: bool },
    /// From the cover of a hole or of the cut
    Cover,
}

impl Origin {
    /// The same after some step may have turned it over
    pub(super) fn turned_by(self, over: bool) -> Self {
        match self {
            Self::Given { turned } => Self::Given {
                turned: turned != over,
            },
            Self::Cover => Self::Cover,
        }
    }
}

/// How often open edges are cut. A triangle can be cut on each of its sides, and each round cuts it
/// on one
const SPLIT_ROUNDS: usize = 8;

/// Two faces that turn by less than this around an edge, in radians, lie on each other
const SAME_TURN: f64 = 1e-9;

pub(super) struct Bench {
    pub(super) points: Table<PointId, V3>,
    pub(super) triangles: Table<Triangle, [PointId; 3]>,
    pub(super) origin: Table<Triangle, Origin>,
    pub(super) report: RepairReport,
    /// The edges at which a dropped flap hung
    pub(super) flap_rims: HashSet<EdgeKey>,
}

/// The points of open borders in rising order, and a tree of their places
struct Border {
    ids: Vec<PointId>,
    tree: BoxTree,
}

impl Border {
    /// The points near a box, in the order of the tree
    fn near(&self, probe: Bounds) -> impl Iterator<Item = PointId> {
        let (mut stack, mut found) = (Vec::new(), Vec::new());
        self.tree.collect(probe, &mut stack, &mut found);
        found.into_iter().map(|k| self.ids[k as usize])
    }
}

impl Bench {
    pub(super) fn of(m: &Mesh) -> Self {
        let triangles: Table<Triangle, [PointId; 3]> = m.triangles().iter().copied().collect();
        let given = Origin::Given { turned: false };
        let mut b = Self {
            points: m.points().clone(),
            origin: Table::filled(triangles.len(), given),
            triangles,
            report: RepairReport::default(),
            flap_rims: HashSet::new(),
        };
        b.report.was_closed = b.is_closed();
        b.report.volume_before = b.volume();
        b.report.area_before = b.area_of(b.triangles.ids());
        b
    }

    pub(super) fn is_empty(&self) -> bool {
        self.triangles.is_empty()
    }

    pub(super) fn sides(&self) -> impl Iterator<Item = Side> + use<> {
        (0..3 * self.triangles.len()).map(Side::new)
    }

    /// The point where a side starts
    #[inline]
    pub(super) fn id(&self, h: Side) -> PointId {
        self.triangles[h.triangle()][h.place()]
    }

    /// Names the edge that a side lies on by its points
    pub(super) fn edge_of(&self, h: Side) -> EdgeKey {
        edge_key(&self.triangles, h)
    }

    #[inline]
    pub(super) fn at(&self, h: Side) -> V3 {
        self.points[self.id(h)]
    }

    #[inline]
    pub(super) fn places(&self, t: Triangle) -> [V3; 3] {
        self.triangles[t].map(|p| self.points[p])
    }

    /// Its normal, as long as twice its area
    #[inline]
    pub(super) fn turn_of(&self, t: Triangle) -> V3 {
        let [a, b, c] = self.places(t);
        (b - a).cross(c - a)
    }

    pub(super) fn area_of(&self, triangles: impl IntoIterator<Item = Triangle>) -> f64 {
        let areas = triangles.into_iter().map(|t| self.turn_of(t).len() / 2.0);
        areas.fold(0.0, |sum, a| sum + a)
    }

    /// Seen from the middle of the box around all points, so that it is only an estimate for an open
    /// surface
    fn volume(&self) -> f64 {
        let o = Bounds::of(self.points.iter()).center();
        six_volumes(self.triangles.ids().map(|t| self.places(t)), o) / 6.0
    }

    /// Whether no triangle uses a point twice, and as many sides run each way along every edge
    ///
    /// Bodies that touch can share an edge, which then has four triangles or more
    fn is_closed(&self) -> bool {
        let is_even = |sides: &[Side]| {
            let low = edge_key(&self.triangles, sides[0])[0];
            let along = sides.iter().filter(|&&h| self.id(h) == low).count();
            2 * along == sides.len()
        };
        !self.triangles.iter().any(is_collapsed) && Edges::of(&self.triangles).all().all(is_even)
    }

    /// Keeps the marked triangles
    pub(super) fn keep(&mut self, keep: &Table<Triangle, bool>) {
        if keep.iter().all(|&k| k) {
            return;
        }
        self.triangles = keep.marked().map(|t| self.triangles[t]).collect();
        self.origin = keep.marked().map(|t| self.origin[t]).collect();
    }

    pub(super) fn add_cover(&mut self, corners: [PointId; 3]) {
        self.triangles.push(corners);
        self.origin.push(Origin::Cover);
    }

    /// Drops triangles that use a point twice, and all but one of equal triangles
    pub(super) fn drop_useless(&mut self) {
        let mut seen: HashSet<[PointId; 3]> = HashSet::new();
        let mut keep = Table::with_capacity(self.triangles.len());
        for c in &self.triangles {
            if is_collapsed(c) {
                self.report.collapsed += 1;
                keep.push(false);
                continue;
            }
            // the lowest number first makes equal triangles equal, and keeps their direction
            let first = (0..3).min_by_key(|&k| c[k]).unwrap_or(0);
            let is_fresh = seen.insert([c[first], c[(first + 1) % 3], c[(first + 2) % 3]]);
            if !is_fresh {
                self.report.copies += 1;
            }
            keep.push(is_fresh);
        }
        self.keep(&keep);
    }

    /// Drops one of two triangles that lie back to back, where a file has a triangle twice
    ///
    /// Bodies that touch share triangles in the same way, and each brings its own neighbors, so an
    /// even number of other triangles meets at every edge. A triangle that is there twice leaves an
    /// odd number. A hole at the rim of the contact does too, and what it could have been is part of
    /// the doubt about the volume. A pair without any neighbor closes on itself, and one of it goes
    /// too
    pub(super) fn drop_backs(&mut self) {
        let mut first: HashMap<[PointId; 3], Triangle> = HashMap::new();
        let mut pairs: Vec<Triangle> = Vec::new();
        for (t, &c) in self.triangles.numbered() {
            if is_collapsed(&c) {
                continue;
            }
            let mut key = c;
            key.sort_unstable();
            // equal ones that face the same way are gone already
            if *first.entry(key).or_insert(t) != t {
                pairs.push(t);
            }
        }
        if pairs.is_empty() {
            return;
        }
        let edges = Edges::of(&self.triangles);
        let mut count = edges.counts();
        let mut keep = Table::filled(self.triangles.len(), true);
        // in a patch of doubled triangles only those at its rim stand out, so go on until none does
        loop {
            let before = pairs.len();
            pairs.retain(|&t| {
                let more = t.sides().map(|h| count.at(h) - 2);
                let has_neighbors = more.iter().any(|&n| n > 0);
                if has_neighbors && more.iter().all(|n| n % 2 == 0) {
                    return true;
                }
                keep[t] = false;
                self.report.copies += 1;
                t.sides().into_iter().for_each(|h| count.take(h));
                false
            });
            if pairs.len() == before {
                break;
            }
        }
        drop(count);
        self.keep(&keep);
    }

    /// Sides without a partner, in rising order
    pub(super) fn open_sides(&self) -> Vec<Side> {
        let edges = Edges::of(&self.triangles);
        self.sides()
            .filter(|&h| edges.around(h).len() == 1)
            .collect()
    }

    /// Sides at edges where an odd number of triangles meets, in rising order
    fn odd_sides(&self) -> Vec<Side> {
        let edges = Edges::of(&self.triangles);
        self.sides()
            .filter(|&h| !edges.around(h).len().is_multiple_of(2))
            .collect()
    }

    fn border(&self, open: &[Side], slack: f64) -> Border {
        let ends = open.iter().flat_map(|&h| [self.id(h), self.id(h.after())]);
        let ids = sorted_once(ends.collect());
        let boxes = ids.iter().map(|&p| Bounds::point(self.points[p]));
        let tree = BoxTree::new(boxes.map(|b| b.grown(slack)).collect());
        Border { ids, tree }
    }

    /// Makes one point of those on open borders that lie this close
    pub(super) fn weld(&mut self, slack: f64) {
        let border = self.border(&self.open_sides(), slack);
        let mut goal: Table<PointId, PointId> = self.points.ids().collect();
        for &i in &border.ids {
            let p = self.points[i];
            let mut nearest = slack;
            for j in border.near(Bounds::point(p)) {
                // only a point that stayed in place may take in others, so no chain can carry one
                // far away
                if j >= i || goal[j] != j {
                    continue;
                }
                let d = (self.points[j] - p).len();
                if d <= nearest {
                    nearest = d;
                    goal[i] = j;
                }
            }
            if goal[i] != i {
                self.report.welded += 1;
                self.report.farthest_move = self.report.farthest_move.max(nearest);
            }
        }
        for c in self.triangles.iter_mut() {
            *c = c.map(|p| goal[p]);
        }
    }

    /// Cuts open edges at the points of the border that lie on them
    ///
    /// Where two bodies touch along an edge, four triangles meet. When only one of them has a point in
    /// the middle, the other three are left at the edge, and they have to be cut too
    pub(super) fn split_open(&mut self, slack: f64) {
        for _ in 0..SPLIT_ROUNDS {
            let open = self.odd_sides();
            let border = self.border(&self.open_sides(), slack);
            let mut cut_at: Table<Triangle, Option<(Side, Vec<PointId>)>> =
                Table::filled(self.triangles.len(), None);
            for &h in &open {
                if cut_at[h.triangle()].is_none() {
                    let on = self.points_on(h, &border, slack);
                    if !on.is_empty() {
                        cut_at[h.triangle()] = Some((h, on));
                    }
                }
            }
            if cut_at.iter().all(Option::is_none) {
                return;
            }
            let mut triangles = Table::with_capacity(self.triangles.len());
            let mut origin = Table::with_capacity(self.triangles.len());
            for (t, cut) in cut_at.numbered() {
                let mut add = |corners| {
                    triangles.push(corners);
                    origin.push(self.origin[t]);
                };
                let Some((h, on)) = cut else {
                    add(self.triangles[t]);
                    continue;
                };
                let (mut from, tip) = (self.id(*h), self.id(h.before()));
                for &p in on {
                    add([from, p, tip]);
                    from = p;
                    self.report.split_edges += 1;
                }
                add([from, self.id(h.after()), tip]);
            }
            (self.triangles, self.origin) = (triangles, origin);
        }
    }

    /// The points of the border that lie on a side between its ends, in order along it
    fn points_on(&self, h: Side, border: &Border, slack: f64) -> Vec<PointId> {
        let (a, b) = (self.at(h), self.at(h.after()));
        let own = self.triangles[h.triangle()];
        let d = b - a;
        let n = d.len();
        let mut on: Vec<(f64, PointId)> = Vec::new();
        for i in border.near(Bounds::of([&a, &b])) {
            let p = self.points[i] - a;
            let along = p.dot(d) / n;
            let is_between = along > slack && along < n - slack && p.cross(d).len() <= slack * n;
            if is_between && !own.contains(&i) {
                on.push((along, i));
            }
        }
        on.sort_by(by_key);
        on.into_iter().map(|(_, i)| i).collect()
    }

    /// Turns triangles so that neighbors run in opposite directions along their common edge
    ///
    /// Each connected surface keeps the direction that the larger part of its area has
    pub(super) fn face_alike(&mut self) -> Result<(), RepairError> {
        let edges = Edges::of(&self.triangles);
        let mut turned: Table<Triangle, Option<bool>> = Table::filled(self.triangles.len(), None);
        for seed in self.triangles.ids() {
            if turned[seed].is_some() {
                continue;
            }
            turned[seed] = Some(false);
            let mut surface = vec![(seed, false)];
            let (mut next, mut kept, mut changed) = (0, 0.0, 0.0);
            while let Some(&(t, mine)) = surface.get(next) {
                next += 1;
                let area = self.turn_of(t).len();
                *(if mine { &mut changed } else { &mut kept }) += area;
                for h in t.sides() {
                    let &[one, two] = edges.around(h) else {
                        continue;
                    };
                    let g = if one == h { two } else { one };
                    let wanted = mine != (self.id(g) == self.id(h));
                    match turned[g.triangle()] {
                        Some(is) if is != wanted => {
                            return Err(RepairErrorKind::OneSided.at(self.at(h)));
                        }
                        Some(_) => {}
                        None => {
                            turned[g.triangle()] = Some(wanted);
                            surface.push((g.triangle(), wanted));
                        }
                    }
                }
            }
            for (t, mine) in surface {
                turned[t] = Some(mine == (changed <= kept));
            }
        }
        for (t, over) in turned.numbered() {
            let over = *over == Some(true);
            if over {
                self.triangles[t].swap(1, 2);
            }
            self.origin[t] = self.origin[t].turned_by(over);
        }
        Ok(())
    }

    /// Pairs the sides along every edge. `None` for a side without a partner
    ///
    /// Where several bodies meet along an edge, each triangle pairs with the next one around the edge
    /// through the material, so the bodies stay apart. With an odd number, one stays without a
    /// partner
    pub(super) fn partners(&self) -> Table<Side, Option<Side>> {
        let mut partner = Table::filled(3 * self.triangles.len(), None);
        for sides in Edges::of(&self.triangles).all() {
            let [low, high] = edge_key(&self.triangles, sides[0]);
            let (along, back): (Vec<Side>, Vec<Side>) =
                sides.iter().partition(|&&g| self.id(g) == low);
            // all run the same way, so none has a partner
            if along.is_empty() || back.is_empty() {
                continue;
            }
            if let ([g], [k]) = (&along[..], &back[..]) {
                partner[*g] = Some(*k);
                partner[*k] = Some(*g);
                continue;
            }
            let from = self.points[low];
            let axis = (self.points[high] - from).unit();
            let to_tip = |h: Side| self.at(h.before()) - from;
            let u = to_tip(along[0]);
            let u = (u - axis * u.dot(axis)).unit();
            let v = axis.cross(u);
            let angle = |h: Side| {
                let d = to_tip(h);
                atan2(d.dot(v), d.dot(u))
            };
            // how far each pair is apart through the material
            let mut near: Vec<(f64, (usize, usize))> = Vec::new();
            for (i, &g) in along.iter().enumerate() {
                for (k, &o) in back.iter().enumerate() {
                    let turn = (angle(g) - angle(o)).rem_euclid(TAU);
                    // faces that lie on each other belong to two bodies that touch
                    near.push((if turn < SAME_TURN { TAU } else { turn }, (i, k)));
                }
            }
            near.sort_by(by_key);
            for (_, (i, k)) in near {
                let (g, o) = (along[i], back[k]);
                if partner[g].is_none() && partner[o].is_none() {
                    partner[g] = Some(o);
                    partner[o] = Some(g);
                }
            }
        }
        partner
    }

    /// The solid, once every side has a partner
    pub(super) fn closed(&self) -> Result<Solid, RepairError> {
        let pair = self
            .partners()
            .numbered()
            .map(|(h, other)| other.ok_or_else(|| RepairErrorKind::BranchingEdge.at(self.at(h))))
            .collect::<Result<Table<Side, Side>, _>>()?;
        let corners = self.triangles.iter().flatten().copied().collect();
        Ok(Solid::from_sides(
            &self.points,
            Weaving { corners, pair },
            None,
        ))
    }
}

/// Whether a triangle uses a point twice
pub(super) fn is_collapsed(&[a, b, c]: &[PointId; 3]) -> bool {
    a == b || b == c || c == a
}
