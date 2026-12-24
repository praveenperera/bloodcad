//! Surfaces that hang on others, and walls inside of a body

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet, HashMap};

use crate::bounds::Bounds;
use crate::faces::root_of;
use crate::ids::{Id, PointId, Side, Table, Triangle, id};
use crate::order::by_key;
use crate::plane::Plane;
use crate::topology::FACE_FLAT;
use crate::vector::{ORIGIN, V3};

use super::bench::Bench;
use super::doubt::wedge;
use super::edges::{Edges, SideCounts};
use super::error::RepairError;
use super::report::DroppedPiece;

/// How many patches may turn out to be a part of the outside before the search for walls ends
const WALL_TRIES: usize = 32;

id! {
    /// Triangles that hang together over edges with two of them. Named by its first triangle
    Patch
}

/// The patches of a mesh. A patch ends where more than two triangles meet
pub(super) struct Patches {
    pub(super) of: Table<Triangle, Patch>,
    pub(super) triangles: Table<Patch, Vec<Triangle>>,
}

impl Patches {
    /// The first patch of the piece that each patch is joined to over edges
    pub(super) fn pieces(&self, edges: &Edges) -> Table<Patch, Patch> {
        let mut up: Table<Patch, Patch> = self.triangles.ids().collect();
        for sides in edges.all() {
            for &h in sides {
                let [p, q] = [sides[0], h].map(|h| root_of(&up, self.of[h.triangle()]));
                if p < q {
                    up[q] = p;
                } else {
                    up[p] = q;
                }
            }
        }
        up.ids().map(|i| root_of(&up, i)).collect()
    }
}

fn sides_of(triangles: &[Triangle]) -> impl Iterator<Item = Side> {
    triangles.iter().flat_map(|t| t.sides())
}

/// A surface that may hang on others
struct Flap {
    /// How much of its outline other triangles meet, from 0 to 1
    held: f64,
    area: f64,
    patch: Patch,
}

impl Bench {
    /// Drops surfaces that hang on another one, where an odd number of triangles meets at an edge
    ///
    /// One with a loose rim hangs there like a flag. What it could have enclosed counts as doubt,
    /// since it can also be all that is left of a body. The triangles of each surface have to face
    /// alike, before and after.
    ///
    /// What lies behind the plane of a `cut` goes anyway. So a rim or an edge there says nothing about
    /// the surface above it
    pub(super) fn drop_loose_flaps(&mut self, cut: Option<Plane>) -> Result<(), RepairError> {
        let edges = Edges::of(&self.triangles);
        if !edges.has_odd() {
            return Ok(());
        }
        let patches = self.patches(&edges);
        let mut count = edges.counts();
        let matters = |h: Side| {
            let is_ahead = |p: V3| cut.is_none_or(|plane| plane.height_of(p) > 0.0);
            is_ahead(self.at(h)) || is_ahead(self.at(h.after()))
        };
        // a body that touches itself along an edge does not hang on anything there
        let hangs = |patch: Patch, count: &SideCounts<'_>| {
            sides_of(&patches.triangles[patch]).any(|h| {
                let is_other = |g: &Side| patches.of[g.triangle()] != patch;
                count.is_crowded(h) && matters(h) && edges.around(h).iter().any(is_other)
            })
        };
        let mut flaps: Vec<Flap> = Vec::new();
        for (patch, mine) in patches.triangles.numbered() {
            let is_loose = sides_of(mine).any(|h| count.at(h) == 1 && matters(h));
            if is_loose && hangs(patch, &count) {
                flaps.push(Flap {
                    held: self.held_share(mine, &edges),
                    area: self.area_of(mine.iter().copied()),
                    patch,
                });
            }
        }
        // the loosest go first, and of those that are held alike, the smallest
        flaps.sort_by(|a, b| {
            let first = a.held.partial_cmp(&b.held).unwrap_or(Ordering::Greater);
            first.then_with(|| by_key(&(a.area, a.patch), &(b.area, b.patch)))
        });
        let mut gone = BTreeSet::new();
        let mut volumes = Vec::new();
        let mut rims = Vec::new();
        for flap in flaps {
            let mine = &patches.triangles[flap.patch];
            if hangs(flap.patch, &count) {
                let crowded = sides_of(mine).filter(|&h| edges.around(h).len() > 2);
                rims.extend(crowded.map(|h| self.edge_of(h)));
                sides_of(mine).for_each(|h| count.take(h));
                volumes.push((flap.patch, self.enclosed_by(mine, &edges)));
                gone.insert(flap.patch);
            }
        }
        self.flap_rims.extend(rims);
        for (patch, volume) in volumes {
            self.report.volume_doubt += volume;
            self.report_dropped(&patches.triangles[patch], volume);
        }
        self.leave_out(&gone, &patches)
    }

    /// Drops walls inside of a body, which are held on all sides
    ///
    /// The rest has to be closed without them, and they have to lie inside of it. So nothing is
    /// dropped that is a part of the outside, and a body with holes stays as it is. What was apart is
    /// one surface then, which has to face alike.
    ///
    /// What lies on both sides of a wall is material, so nothing is in doubt. But one that a dropped flap
    /// hung on can be the rest of a cavity, with the flap as its other half
    pub(super) fn drop_inner_walls(&mut self) -> Result<(), RepairError> {
        let edges = Edges::of(&self.triangles);
        if !edges.has_odd() {
            return Ok(());
        }
        let patches = self.patches(&edges);
        let piece = patches.pieces(&edges);
        let mut count = edges.counts();
        let mut bodies: BTreeMap<Patch, Vec<Triangle>> = BTreeMap::new();
        for (t, &p) in patches.of.numbered() {
            bodies.entry(piece[p]).or_default().push(t);
        }
        let mut gone = BTreeSet::new();
        for body in bodies.values() {
            let is_open = sides_of(body).any(|h| count.at(h) == 1);
            if is_open || !is_crowded(body, &count) {
                continue;
            }
            for w in self.inner_walls(body, &patches, &edges, &count) {
                let wall = &patches.triangles[w];
                sides_of(wall).for_each(|h| count.take(h));
                let volume = if sides_of(wall).any(|h| self.flap_rims.contains(&self.edge_of(h))) {
                    self.enclosed_by(wall, &edges)
                } else {
                    0.0
                };
                self.report.volume_doubt += volume;
                self.report_dropped(wall, volume);
                gone.insert(w);
            }
        }
        self.leave_out(&gone, &patches)
    }

    /// Leaves patches out. What is left of the surfaces has to face alike again
    fn leave_out(&mut self, gone: &BTreeSet<Patch>, all: &Patches) -> Result<(), RepairError> {
        if gone.is_empty() {
            return Ok(());
        }
        self.keep(&all.of.map(|p| !gone.contains(p)));
        self.face_alike()
    }

    /// The patches of a closed body whose loss leaves every edge even, and that lie inside of what is
    /// left. Empty when none do
    fn inner_walls(
        &self,
        body: &[Triangle],
        patches: &Patches,
        edges: &Edges,
        count: &SideCounts<'_>,
    ) -> Vec<Patch> {
        let names: BTreeSet<Patch> = body.iter().map(|&t| patches.of[t]).collect();
        let whole = self.area_of(body.iter().copied());
        // most walls are flat, and smaller than the surface around them
        let cost = |p: Patch| {
            let mine = &patches.triangles[p];
            let bent = if self.is_flat(mine) { 0.0 } else { 1.0 };
            bent + self.area_of(mine.iter().copied()) / (1.0 + whole)
        };
        let mut order: Vec<(f64, Patch)> = names.into_iter().map(|p| (cost(p), p)).collect();
        order.sort_by(by_key);
        let mut outside = BTreeSet::new();
        for _ in 0..WALL_TRIES {
            let mut left = count.clone();
            let mut walls: Vec<Patch> = Vec::new();
            for &(_, p) in &order {
                let mine = &patches.triangles[p];
                if !outside.contains(&p) && is_crowded(mine, &left) {
                    sides_of(mine).for_each(|h| left.take(h));
                    walls.push(p);
                }
            }
            let Some(&last) = walls.last() else {
                return Vec::new();
            };
            let rest = body.iter().filter(|&&t| !walls.contains(&patches.of[t]));
            let rest: Vec<Triangle> = rest.copied().collect();
            let is_inside = |p: Patch| self.is_within(self.spot_on(&patches.triangles[p]), &rest);
            // the other half of a cavity would close the rest just as well, only inside out. A flat
            // wall has no volume, so it does not matter then how the rest faces
            let turns_rest = |p: Patch| {
                let mine = &patches.triangles[p];
                !self.is_flat(mine)
                    && sides_of(mine).any(|h| self.has_clash(h, &walls, patches, edges))
            };
            let wrong = walls
                .iter()
                .copied()
                .find(|&p| !is_inside(p) || turns_rest(p));
            if wrong.is_none() && sides_of(body).all(|h| left.at(h).is_multiple_of(2)) {
                return walls;
            }
            outside.insert(wrong.unwrap_or(last));
        }
        Vec::new()
    }

    /// Whether the two triangles that are left at an edge without some patches run the same way along
    /// it
    fn has_clash(&self, h: Side, gone: &[Patch], patches: &Patches, edges: &Edges) -> bool {
        let is_left = |g: &&Side| !gone.contains(&patches.of[g.triangle()]);
        let left: Vec<Side> = edges.around(h).iter().filter(is_left).copied().collect();
        matches!(left[..], [a, b] if self.id(a) == self.id(b))
    }

    /// Reports a surface that goes, with the volume that it could have enclosed
    fn report_dropped(&mut self, mine: &[Triangle], volume: f64) {
        let places: Vec<V3> = sides_of(mine).map(|h| self.at(h)).collect();
        self.report.dropped.push(DroppedPiece {
            center: Bounds::of(&places).center(),
            volume,
            triangles: mine.len(),
        });
    }

    /// The volume between a surface and flat covers over its rims, 0 for a flat one
    fn enclosed_by(&self, mine: &[Triangle], edges: &Edges) -> f64 {
        if self.is_flat(mine) {
            return 0.0;
        }
        let o = self.places(mine[0])[0];
        let volume = mine.iter().fold(0.0, |v, &t| v + wedge(o, self.places(t)));
        // where the surface touches itself along an edge, it has as many sides one way as the other
        let is_inner = |h: Side| {
            let own = || {
                edges
                    .around(h)
                    .iter()
                    .filter(|&&g| mine.contains(&g.triangle()))
            };
            2 * own().filter(|&&g| self.id(g) == self.id(h)).count() == own().count()
        };
        let rim: Vec<Side> = sides_of(mine)
            .filter(|&h| edges.around(h).len() != 2 && !is_inner(h))
            .collect();
        // sides that share a point belong to the same rim
        let mut root: HashMap<PointId, PointId> = HashMap::new();
        let name = |root: &HashMap<PointId, PointId>, mut i: PointId| {
            while let Some(&up) = root.get(&i) {
                i = up;
            }
            i
        };
        for &h in &rim {
            let [p, q] = [h, h.after()].map(|h| name(&root, self.id(h)));
            if p != q {
                root.insert(p.max(q), p.min(q));
            }
        }
        // in the order of their first sides
        let mut place: HashMap<PointId, usize> = HashMap::new();
        let mut loops: Vec<Vec<Side>> = Vec::new();
        for &h in &rim {
            let next = loops.len();
            let mine = *place.entry(name(&root, self.id(h))).or_insert(next);
            if mine == next {
                loops.push(Vec::new());
            }
            loops[mine].push(h);
        }
        let covered = loops.iter().fold(volume, |v, sides| {
            let middle = self.rim_middle(sides);
            sides.iter().fold(v, |v, &h| {
                v + wedge(o, [self.at(h.after()), self.at(h), middle])
            })
        });
        covered.abs()
    }

    /// Whether a place lies inside of triangles that close, whichever way those face
    fn is_within(&self, p: V3, triangles: &[Triangle]) -> bool {
        // how often a straight line up from the place passes through them
        let mut inside = false;
        for &t in triangles {
            let (ids, c) = (self.triangles[t], self.places(t));
            let mut within = false;
            for i in 0..3 {
                let k = (i + 1) % 3;
                // an edge is looked at the same way for both of its triangles
                let (q, r) = if ids[i] < ids[k] {
                    (c[i], c[k])
                } else {
                    (c[k], c[i])
                };
                if (q.y > p.y) != (r.y > p.y) && p.x < q.x + (r.x - q.x) * (p.y - q.y) / (r.y - q.y)
                {
                    within = !within;
                }
            }
            if !within {
                continue;
            }
            let n = self.turn_of(t);
            let height = c[0].z - ((p.x - c[0].x) * n.x + (p.y - c[0].y) * n.y) / n.z;
            if n.z != 0.0 && height > p.z {
                inside = !inside;
            }
        }
        inside
    }

    /// The middle of the largest triangle
    fn spot_on(&self, mine: &[Triangle]) -> V3 {
        let (mut best, mut most) = (mine[0], -1.0);
        for &t in mine {
            let area = self.turn_of(t).len() / 2.0;
            if area > most {
                (best, most) = (t, area);
            }
        }
        let [a, b, c] = self.places(best);
        (a + b + c) * (1.0 / 3.0)
    }

    fn is_flat(&self, mine: &[Triangle]) -> bool {
        let widest = mine.iter().map(|&t| self.turn_of(t));
        let widest = widest.fold(ORIGIN, |w, n| if n.len() > w.len() { n } else { w });
        let normal = widest.unit();
        let level = self.places(mine[0])[0].dot(normal);
        sides_of(mine).all(|h| (self.at(h).dot(normal) - level).abs() <= FACE_FLAT)
    }

    /// How much of the outline of a patch other triangles meet, from 0 to 1
    fn held_share(&self, mine: &[Triangle], edges: &Edges) -> f64 {
        let (mut held, mut all) = (0.0, 0.0);
        for h in sides_of(mine) {
            let sides = edges.around(h).len();
            if sides == 2 {
                continue;
            }
            let long = (self.at(h.after()) - self.at(h)).len();
            all += long;
            if sides > 1 {
                held += long;
            }
        }
        if all > 0.0 { held / all } else { 1.0 }
    }

    pub(super) fn patches(&self, edges: &Edges) -> Patches {
        let mut of: Table<Triangle, Option<Patch>> = Table::filled(self.triangles.len(), None);
        let mut count = 0;
        for seed in self.triangles.ids() {
            if of[seed].is_some() {
                continue;
            }
            let mine = Patch::new(count);
            count += 1;
            of[seed] = Some(mine);
            let mut open = vec![seed];
            while let Some(t) = open.pop() {
                for h in t.sides() {
                    let &[one, two] = edges.around(h) else {
                        continue;
                    };
                    for g in [one, two].map(Side::triangle) {
                        if of[g].is_none() {
                            of[g] = Some(mine);
                            open.push(g);
                        }
                    }
                }
            }
        }
        let of = of.map(|p| p.expect("every triangle was a seed or is joined to one"));
        let mut triangles: Table<Patch, Vec<Triangle>> = Table::filled(count, Vec::new());
        for (t, &p) in of.numbered() {
            triangles[p].push(t);
        }
        Patches { of, triangles }
    }
}

/// Whether some triangles have a side at an edge where an odd number of three or more meet
fn is_crowded(mine: &[Triangle], count: &SideCounts<'_>) -> bool {
    sides_of(mine).any(|h| count.is_crowded(h))
}
