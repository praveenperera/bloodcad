//! Finds the open borders of loose triangles and covers them

use std::collections::{HashMap, HashSet};

use crate::bounds::Bounds;
use crate::budget::Limit;
use crate::clip::{Clipper, SCANNED, Seam, Weave};
use crate::ids::{PointId, Side, Table, Triangle};
use crate::order::by_key;
use crate::topology::FACE_FLAT;
use crate::vector::{ORIGIN, V2, V3};

use super::bench::Bench;
use super::doubt::HoleShape;
use super::error::{RepairError, RepairErrorKind};
use super::report::FilledHole;
use crate::mesh::edges::{EdgeKey, edge_key};

/// Most corners of a hole that does not lie in one plane. The search for its cover looks at every
/// three of them
const HOLE_CORNERS: usize = 800;

/// A triangle of a cover that is lower than this counts as flat, in mm. Coordinates in a file keep
/// about 0.00002 mm at the edge of a large part
const FLAT_COVER: f64 = 1e-4;

/// A point on the way around a hole, and the open side that leads on from it
#[derive(Clone, Copy)]
struct RimStep {
    id: PointId,
    side: Side,
}

/// An open border. The points run so that a cover over the hole has them counterclockwise from
/// outside
#[derive(Clone)]
pub(super) struct HoleRim {
    pub(super) ids: Vec<PointId>,
    /// The open side that runs from the point after each one back to it
    sides: Vec<Side>,
    /// Twice the area that it goes around, along the normal of the cover
    turn: V3,
    bounds: Bounds,
}

impl HoleRim {
    fn width(&self) -> f64 {
        self.bounds.size().len()
    }
}

/// Cuts a walk where it comes back to a point, as between two holes that share a corner
fn simple_loops(walk: Vec<RimStep>) -> Vec<Vec<RimStep>> {
    let mut out = Vec::new();
    let mut open: Vec<RimStep> = Vec::new();
    let mut at: HashMap<PointId, usize> = HashMap::new();
    for step in walk {
        if let Some(&from) = at.get(&step.id) {
            let mine = open.split_off(from);
            for s in &mine {
                at.remove(&s.id);
            }
            out.push(mine);
        }
        at.insert(step.id, open.len());
        open.push(step);
    }
    out.push(open);
    out
}

/// The points of a closed way with the next one each
fn around(ids: &[PointId]) -> impl Iterator<Item = (PointId, PointId)> {
    ids.iter().copied().zip(ids.iter().copied().cycle().skip(1))
}

/// Every three of the corners of a hole, from the first to the last of a stretch of its rim
struct Spans<T> {
    corners: usize,
    of: Vec<T>,
}

impl<T: Clone> Spans<T> {
    fn filled(corners: usize, value: T) -> Self {
        Self {
            corners,
            of: vec![value; corners * corners],
        }
    }

    fn at(&mut self, from: usize, to: usize) -> &mut T {
        &mut self.of[from * self.corners + to]
    }
}

/// The best cover over a stretch of a rim
#[derive(Clone, Copy)]
struct BestCover {
    area: f64,
    /// How many of its triangles count as flat, and more where it runs into the mesh
    flat: usize,
    /// The corner that the triangle on the open side of the stretch uses
    split: usize,
}

impl Bench {
    /// Closes every hole, or fails without having closed any of the wide ones
    pub(super) fn fill_holes(&mut self, widest: f64) -> Result<(), RepairError> {
        let rims = self.hole_rims()?;
        // the widest of them, or the first of these. Who allows it allows them all
        let wide = rims.iter().rev();
        if let Some(r) = wide.max_by(|a, b| a.width().total_cmp(&b.width())) {
            let width = r.width();
            if width.is_nan() || width > widest * 1.000_001 {
                let most = widest;
                return Err(RepairErrorKind::HoleTooWide { width, most }.at(r.bounds.center()));
            }
        }
        let mut order: Vec<(f64, usize)> = rims
            .iter()
            .enumerate()
            .map(|(i, r)| (-r.turn.len(), i))
            .collect();
        order.sort_by(by_key);
        let mut done = vec![false; rims.len()];
        let mut shapes: Vec<HoleShape> = Vec::new();
        let mut holes: Vec<FilledHole> = Vec::new();
        let mut taken = self.rim_edges(&rims);
        for (_, i) in order {
            if done[i] {
                continue;
            }
            done[i] = true;
            let rim = &rims[i];
            let normal = rim.turn.unit();
            let level = self.points[rim.ids[0]].dot(normal);
            let is_level = |b: &Self, r: &HoleRim| {
                let off = |&p: &PointId| (b.points[p].dot(normal) - level).abs();
                r.ids.iter().all(|p| off(p) <= FACE_FLAT)
            };
            let first = self.triangles.len();
            let (mut sides, mut turn) = (rim.sides.clone(), rim.turn);
            let is_flat = normal.len() > 0.0 && is_level(self, rim);
            if is_flat {
                // a missing ring has a second border inside the first, and the cover must leave that
                // open
                let mut loops = vec![&rim.ids[..]];
                let is_within = |b: &Self, outer: usize, inner: usize| {
                    b.rim_surrounds(&rims[outer].ids, normal, &rims[inner].ids)
                };
                let within: Vec<usize> = (0..rims.len())
                    .filter(|&k| k != i && is_level(self, &rims[k]) && is_within(self, i, k))
                    .collect();
                for &k in &within {
                    if done[k] || rims[k].turn.dot(normal) >= 0.0 {
                        continue;
                    }
                    // a rim farther in belongs to the next ring
                    if within.iter().any(|&o| o != k && is_within(self, o, k)) {
                        continue;
                    }
                    done[k] = true;
                    loops.push(&rims[k].ids);
                    sides.extend_from_slice(&rims[k].sides);
                    turn = turn + rims[k].turn;
                }
                self.cover_flat(&loops, normal)?;
            } else {
                let corners = rim.ids.len();
                if corners > HOLE_CORNERS {
                    let most = HOLE_CORNERS;
                    let e = RepairErrorKind::HoleTooRagged { corners, most };
                    return Err(e.at(rim.bounds.center()));
                }
                self.cover_bent(&rim.ids, &taken);
            }
            let cover = || self.triangles.ids().skip(first);
            taken.extend(
                cover()
                    .flat_map(Triangle::sides)
                    .map(|h| edge_key(&self.triangles, h)),
            );

            holes.push(FilledHole {
                center: rim.bounds.center(),
                width: rim.width(),
                area: self.area_of(cover()),
                volume_doubt: self.cover_doubt(&rim.ids, &sides, first, is_flat),
            });
            shapes.push(HoleShape {
                middle: self.rim_middle(&sides),
                area: turn * 0.5,
                sides,
            });
        }
        for (hole, doubt) in holes.iter_mut().zip(self.tunnel_doubt(&shapes)) {
            hole.volume_doubt += doubt;
        }
        self.report.holes.extend(holes);
        Ok(())
    }

    /// Follows the open sides around each hole
    ///
    /// A side at an edge with others that has no partner is no hole, but one surface too many. A hole
    /// that ends there cannot be told from it
    pub(super) fn hole_rims(&self) -> Result<Vec<HoleRim>, RepairError> {
        let partner = self.partners();
        let mut is_open: Table<Side, bool> = Table::filled(partner.len(), false);
        for h in self.open_sides() {
            is_open[h] = true;
        }
        let mut seen: Table<Side, bool> = Table::filled(partner.len(), false);
        let mut rims = Vec::new();
        for start in is_open.marked() {
            if seen[start] {
                continue;
            }
            let mut walk = Vec::new();
            let mut h = start;
            loop {
                seen[h] = true;
                // the cover runs along the open side the other way
                walk.push(RimStep {
                    id: self.id(h.after()),
                    side: h,
                });
                // turning around the start of the side through the triangles leads to the open side
                // before it
                let mut k = h.before();
                while let Some(g) = partner[k] {
                    k = g.before();
                }
                h = k;
                if h == start {
                    break;
                }
                if seen[h] || !is_open[h] {
                    return Err(RepairErrorKind::BranchingEdge.at(self.at(h)));
                }
            }
            for steps in simple_loops(walk) {
                rims.push(self.rim_of(&steps)?);
            }
        }
        Ok(rims)
    }

    fn rim_of(&self, steps: &[RimStep]) -> Result<HoleRim, RepairError> {
        let ids: Vec<PointId> = steps.iter().map(|s| s.id).collect();
        let o = self.points[ids[0]];
        // two sides between the same points have no area to cover
        if ids.len() < 3 {
            return Err(RepairErrorKind::BranchingEdge.at(o));
        }
        let turn = around(&ids).fold(ORIGIN, |sum, (p, q)| {
            sum + (self.points[p] - o).cross(self.points[q] - o)
        });
        Ok(HoleRim {
            turn,
            bounds: Bounds::of(ids.iter().map(|&i| &self.points[i])),
            sides: steps.iter().map(|s| s.side).collect(),
            ids,
        })
    }

    /// Whether a rim lies inside another one in the same plane. They may share points, but do not
    /// cross
    pub(super) fn rim_surrounds(&self, ids: &[PointId], normal: V3, inner: &[PointId]) -> bool {
        let flat = |p: V3| p.without_axis_of(normal);
        let shared: HashSet<PointId> = ids.iter().copied().collect();
        // the middle of a side is off the other rim, unless both run along it
        let q: V2 = inner.iter().find(|p| !shared.contains(p)).map_or_else(
            || flat((self.points[inner[0]] + self.points[inner[1]]) * 0.5),
            |&p| flat(self.points[p]),
        );
        let mut inside = false;
        for (a, b) in around(ids) {
            let (x, y) = (flat(self.points[a]), flat(self.points[b]));
            if (x.y > q.y) != (y.y > q.y) && q.x < x.x + (y.x - x.x) * (q.y - x.y) / (y.y - x.y) {
                inside = !inside;
            }
        }
        inside
    }

    /// Covers a flat outline with its hollows
    pub(super) fn cover_flat(&mut self, loops: &[&[PointId]], normal: V3) -> Result<(), Limit> {
        let mut clipper = Clipper::new();
        let mut heads = Vec::with_capacity(loops.len());
        for ids in loops {
            let head = clipper.len();
            heads.push(head);
            for (i, &p) in ids.iter().enumerate() {
                clipper.add(
                    self.points[p].without_axis_of(normal),
                    p,
                    Seam::edge(head + i, false),
                    head + (i + 1) % ids.len(),
                );
            }
        }
        clipper.next_edge = clipper.len();
        for head in heads {
            clipper.close_loop(head);
        }
        let mut weave = Weave::default();
        clipper.clip(&mut weave, SCANNED)?;
        for t in weave.corners {
            self.add_cover(t);
        }
        Ok(())
    }

    /// The edges between points of any rim
    fn rim_edges(&self, rims: &[HoleRim]) -> HashSet<EdgeKey> {
        let mut on_rim: Table<PointId, bool> = Table::filled(self.points.len(), false);
        for &i in rims.iter().flat_map(|r| &r.ids) {
            on_rim[i] = true;
        }
        self.sides()
            .map(|h| edge_key(&self.triangles, h))
            .filter(|&[a, b]| on_rim[a] && on_rim[b])
            .collect()
    }

    /// Covers a bent rim with the fewest flat triangles, and among those covers with the least area
    fn cover_bent(&mut self, ids: &[PointId], taken: &HashSet<EdgeKey>) {
        let n = ids.len();
        let none = BestCover {
            area: 0.0,
            flat: 0,
            split: 0,
        };
        let mut best = Spans::filled(n, none);
        for span in 2..n {
            for i in 0..n - span {
                let k = i + span;
                let (p, q) = (self.points[ids[i]], self.points[ids[k]]);
                let mut mine = BestCover {
                    area: f64::INFINITY,
                    flat: usize::MAX,
                    split: 0,
                };
                for j in i + 1..k {
                    let r = self.points[ids[j]];
                    let area = (r - p).cross(q - p).len();
                    let longest = (q - p).len().max((r - p).len()).max((q - r).len());
                    let (left, right) = (*best.at(i, j), *best.at(j, k));
                    // without the free ride for three points in a line, which no file can hold
                    let own = usize::from(area <= FLAT_COVER * longest);
                    let flat = left.flat + right.flat + own;
                    let area = left.area + right.area + area;
                    if flat < mine.flat || flat == mine.flat && area < mine.area {
                        mine = BestCover {
                            area,
                            flat,
                            split: j,
                        };
                    }
                }
                // on an edge that is there already the cover would touch the mesh. That is worse than
                // any flat triangle
                let mut key = [ids[i], ids[k]];
                key.sort_unstable();
                if taken.contains(&key) {
                    mine.flat += n;
                }
                *best.at(i, k) = mine;
            }
        }
        let mut open = vec![(0, n - 1)];
        while let Some((i, k)) = open.pop() {
            if k < i + 2 {
                continue;
            }
            let j = best.at(i, k).split;
            self.add_cover([ids[i], ids[j], ids[k]]);
            open.extend([(i, j), (j, k)]);
        }
    }
}
