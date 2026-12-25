//! The places where a part starts in the air

use std::collections::{HashMap, HashSet};

use super::bed::reach_of;
use super::bridges::{Bridge, LowEdge, SHORT_EDGE, Surroundings};
use super::grid::{Facing, LOOK, SupportGrid};
use super::places::{Overhangs, SMALL_OVERHANG};
use super::sets::{Lists, Sets, by_key};
use super::{LayerHeight, OverhangAngle, from_above};
use crate::bounds::Bounds;
use crate::budget::{Pace, ToTheEnd};
use crate::ids::{Id, PointId, Table, Triangle, id};
use crate::solid::Solid;
use crate::vector::V3;

/// What rises by no more than this from the lowest point belongs to the same place, in mm
pub(super) const START_HEIGHT: f64 = 0.01;

/// The lowest place of something that a print begins in the air, with nothing below it. It needs
/// support, unless it is short enough to print as a bridge
///
/// Its sides may be steep enough to hold themselves. Then no rule for overhangs sees it, and a
/// slicer may not either
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AirStart {
    /// Where it is, on a part that stands on the bed
    pub bounds: Bounds,
    /// How far it reaches, seen from above, in mm. 0 for a point
    pub length: f64,
    /// Level area that looks down, in mm². 0 for a point or an edge
    pub area: f64,
    /// The most room below it, down to the part or to the bed, in mm
    pub gap: f64,
    /// What is beside it where it begins
    pub growth: Growth,
    /// Area of the [`OverhangPlace`](super::OverhangPlace) that it belongs to, in mm², as for a
    /// level patch or the bottom of a ball. 0 when [`Solid::overhang`] counts no face of it
    pub overhang: f64,
}

/// What is beside something that starts in the air
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Growth {
    /// It begins with nothing beside it either
    Free,
    /// It is an edge that grows out of the part at an end, so it can print as a bridge or a ledge
    /// when it is short
    FromPart,
}

impl AirStart {
    /// Whether next to nothing of it counts as an overhang, up to [`SMALL_OVERHANG`], so that no
    /// slicer supports it by itself
    pub fn is_steep(&self) -> bool {
        self.overhang <= SMALL_OVERHANG
    }
}

id! {
    /// The number of a low edge
    EdgeId
}
id! {
    /// The number of a stretch without support
    BridgeId
}
id! {
    /// The place of a point among all points, from the lowest one up
    Rank
}

/// The low edges with the lowest height at which something holds each, and those that end in each
/// corner
struct LowLines {
    edges: Table<EdgeId, LowEdge>,
    rests: Table<EdgeId, Option<f64>>,
    at: Lists<PointId, EdgeId>,
}

/// The places found so far, and which of them the corners of a steep free one belong to
#[derive(Default)]
struct Starts {
    all: Vec<AirStart>,
    free: HashMap<PointId, usize>,
}

impl Solid {
    /// The places where a part that stands on the bed starts in the air, the largest first. Empty
    /// when there are none
    ///
    /// There are two kinds:
    /// - Points, edges and patches that begin as a piece of their own, and grow by at least
    ///   `layer` before they join something that starts lower
    /// - Edges that the part narrows down to and that grow out of it at an end, where a single
    ///   layer has to reach over more than 2 mm of air, because they lie nearly level. Those that
    ///   the same layer joins to something lower beside them are left out, and so are those beside
    ///   an overhang above [`SMALL_OVERHANG`]
    ///
    /// A place counts when there is at least one layer of room below it. The angle is that of
    /// [`overhang`](Self::overhang)
    pub fn air_starts(&self, angle: OverhangAngle, layer: LayerHeight) -> Vec<AirStart> {
        let up = SupportGrid::new(self, Facing::Up);
        let Ok(starts) = self.starts_over::<ToTheEnd>(&up, &self.hanging(angle), layer);
        starts
    }

    /// The same from the grid of the faces that look up and the faces that hang
    pub(super) fn starts_over<P: Pace>(
        &self,
        up: &SupportGrid,
        hanging: &[Triangle],
        layer: LayerHeight,
    ) -> Result<Vec<AirStart>, P::End> {
        // each pass over the whole part asks once, before it begins
        let pass = || P::step(self.triangle_count());
        pass()?;
        let mut overhangs = Overhangs::new(self, hanging);
        let mut hangs: Table<Triangle, f64> = Table::filled(self.triangle_count(), 0.0);
        for &t in hanging {
            hangs[t] = overhangs.area_around(self.corners()[t.side(0)]);
        }
        pass()?;
        // only the stretches of an edge that have air below them count
        let mut bridges: Vec<Bridge> = Vec::new();
        let edges: Table<EdgeId, LowEdge> = self.low_edges(&hangs, layer.mm() / SHORT_EDGE).into();
        let mut rests = Table::with_capacity(edges.len());
        if !edges.is_empty() {
            let around = Surroundings::new::<P>(self, up, layer)?;
            for &e in edges.iter() {
                rests.push(around.bridges_along::<P>(e, &mut bridges)?);
            }
        }
        let ends: Vec<(PointId, EdgeId)> = [0, 1]
            .into_iter()
            .flat_map(|k| edges.numbered().map(move |(i, e)| (e.ends[k], i)))
            .collect();
        let lines = LowLines {
            at: Lists::new(self.points().len(), &ends),
            edges,
            rests,
        };
        let mut starts = self.pieces_in_air::<P>(up, &hangs, &lines, layer)?;
        starts.add_bridges::<P>(&bridges.into(), &mut overhangs)?;
        let mut order: Vec<(f64, usize)> = starts
            .all
            .iter()
            .enumerate()
            .map(|(i, a)| (-a.length, i))
            .collect();
        order.sort_by(by_key);
        Ok(order.into_iter().map(|(_, i)| starts.all[i]).collect())
    }

    /// The pieces that begin with nothing beside them
    fn pieces_in_air<P: Pace>(
        &self,
        up: &SupportGrid,
        hangs: &Table<Triangle, f64>,
        lines: &LowLines,
        layer: LayerHeight,
    ) -> Result<Starts, P::End> {
        let mut out = Starts::default();
        let births = self.lonely_starts::<P>(layer)?;
        if births.is_empty() {
            return Ok(out);
        }
        P::step(self.triangle_count())?;
        let uses: Vec<(PointId, Triangle)> = self
            .corners()
            .numbered()
            .map(|(h, &p)| (p, h.triangle()))
            .collect();
        let around = Lists::new(self.points().len(), &uses);
        for birth in births {
            let Some((start, corners)) = self.start_at::<P>(birth, &around, up, hangs)? else {
                continue;
            };
            if start.gap < layer.mm() {
                continue;
            }
            if start.is_steep() {
                // a piece that meets the ground along its lowest edge within a layer is no piece
                // of its own. The stretches of that edge which have air below them tell the rest
                let top = self.points()[birth].z + layer.mm();
                if self.comes_to_rest::<P>(&corners, lines, top)? {
                    continue;
                }
                let own = out.all.len();
                out.free.extend(corners.into_iter().map(|c| (c, own)));
            }
            out.all.push(start);
        }
        Ok(out)
    }

    /// Whether a way along the lowest edges, from any of the corners, meets something below before
    /// it climbs to `top`
    fn comes_to_rest<P: Pace>(
        &self,
        corners: &[PointId],
        lines: &LowLines,
        top: f64,
    ) -> Result<bool, P::End> {
        let mut seen: HashSet<PointId> = corners.iter().copied().collect();
        let mut open = corners.to_vec();
        while let Some(c) = open.pop() {
            for &i in lines.at.of(c) {
                P::step(1)?;
                // an edge climbs evenly, so all of it that lies below the top is on the way
                if lines.rests[i].is_some_and(|z| z < top) {
                    return Ok(true);
                }
                let [a, b] = lines.edges[i].ends;
                let far = if a == c { b } else { a };
                if self.points()[far].z < top && seen.insert(far) {
                    open.push(far);
                }
            }
        }
        Ok(false)
    }

    /// The corners from which a part grows by at least `layer` before it joins what started lower,
    /// the lowest first
    ///
    /// The surface is swept from the bed up. A corner whose neighbors are all higher starts a new
    /// piece of surface, and where two pieces meet, the one that started lower goes on. Bottoms of
    /// pits are among these corners too
    fn lonely_starts<P: Pace>(&self, layer: LayerHeight) -> Result<Vec<PointId>, P::End> {
        let layer = layer.mm();
        let pass = || P::step(self.triangle_count());
        pass()?;
        let order = self.points_from_below();
        let mut rank: Table<PointId, Rank> = Table::filled(order.len(), Rank::new(0));
        for (r, &(_, p)) in order.numbered() {
            rank[p] = r;
        }
        pass()?;
        // every edge once, listed at its higher end
        let down: Vec<(Rank, Rank)> = self
            .corners()
            .numbered()
            .map(|(h, &p)| (rank[p], rank[self.corners()[h.after()]]))
            .filter(|(from, to)| from > to)
            .collect();
        pass()?;
        let ends = Lists::new(order.len(), &down);
        // a piece has the number of the corner where it starts
        let mut sets: Sets<Rank> = Sets::new(order.len());
        let mut out: Vec<Rank> = Vec::new();
        for r in order.ids() {
            P::step(1)?;
            for &lower in ends.of(r) {
                if let Some((_, later)) = sets.join(r, lower)
                    && order[r].0 - order[later].0 >= layer
                {
                    out.push(later);
                }
            }
        }
        // pieces that never join another one are bodies and cavities of their own
        let mut top: Table<Rank, Rank> = Table::filled(order.len(), Rank::new(0));
        for r in order.ids() {
            top[sets.root(r)] = r;
        }
        out.extend(
            order
                .ids()
                .filter(|&r| sets.root(r) == r && order[top[r]].0 - order[r].0 >= layer),
        );
        out.sort_unstable();
        Ok(out.into_iter().map(|r| order[r].1).collect())
    }

    /// The points with their heights, from the lowest one up
    pub(super) fn points_from_below(&self) -> Table<Rank, (f64, PointId)> {
        let mut order: Vec<(f64, PointId)> =
            self.points().numbered().map(|(i, p)| (p.z, i)).collect();
        order.sort_by(by_key);
        order.into()
    }

    /// Measures the place around the lowest corner of a piece, and lists its corners. `None` at the
    /// bottom of a pit
    fn start_at<P: Pace>(
        &self,
        birth: PointId,
        around: &Lists<PointId, Triangle>,
        up: &SupportGrid,
        hangs: &Table<Triangle, f64>,
    ) -> Result<Option<(AirStart, Vec<PointId>)>, P::End> {
        let lowest = self.points()[birth];
        let top = lowest.z + START_HEIGHT;
        let mut seen = HashSet::from([birth]);
        let mut corners = vec![birth];
        let mut faces: HashSet<Triangle> = HashSet::new();
        let mut next = 0;
        let (mut twice, mut area, mut overhang) = (0.0, 0.0, 0.0_f64);
        while let Some(&c) = corners.get(next) {
            next += 1;
            for &t in around.of(c) {
                P::step(1)?;
                if !faces.insert(t) {
                    continue;
                }
                overhang = overhang.max(hangs[t]);
                let mut is_whole = true;
                for p in t.sides().map(|h| self.corners()[h]) {
                    if self.points()[p].z > top {
                        is_whole = false;
                    } else if seen.insert(p) {
                        corners.push(p);
                    }
                }
                let n = self.normal(t);
                if !is_whole {
                    twice += self.section_side(t, top, lowest);
                } else if n.z < -0.99 * n.len() {
                    area += n.len() / 2.0;
                }
            }
        }
        // the outline a little higher runs around material, and not around the hole of a pit
        if twice <= 0.0 {
            return Ok(None);
        }
        let places: Vec<V3> = corners.iter().map(|&c| self.points()[c]).collect();
        // where its corners rest on another body, that body holds it
        let mut gap = 0.0_f64;
        for (&c, &p) in corners.iter().zip(&places) {
            P::step(LOOK)?;
            gap = gap.max(up.room_beside(p, &[c]));
        }
        let start = AirStart {
            bounds: Bounds::of(&places),
            length: reach_of::<P>(places.iter().map(|&p| from_above(p)))?,
            area,
            gap,
            growth: Growth::Free,
            overhang,
        };
        Ok(Some((start, corners)))
    }
}

/// Joins the stretches that belong together, as they share a corner or are both borders of a
/// narrow flat
fn joined_bridges<P: Pace>(
    bridges: &Table<BridgeId, Bridge>,
    overhangs: &mut Overhangs,
) -> Result<Lists<BridgeId, Bridge>, P::End> {
    let mut sets: Sets<BridgeId> = Sets::new(bridges.len());
    let mut at_corner: HashMap<PointId, BridgeId> = HashMap::new();
    for (i, b) in bridges.numbered() {
        for p in b.corners.into_iter().flatten() {
            let first = *at_corner.entry(p).or_insert(i);
            sets.join(i, first);
        }
    }
    // the borders are one place where they run side by side
    let mut beside: HashMap<PointId, Vec<BridgeId>> = HashMap::new();
    for (i, b) in bridges.numbered() {
        for c in b.edge {
            if overhangs.area_around(c) == 0.0 {
                continue;
            }
            let others = beside.entry(overhangs.place(c)).or_default();
            for &k in others.iter() {
                P::step(1)?;
                if b.runs_beside(&bridges[k]) {
                    sets.join(i, k);
                }
            }
            others.push(i);
        }
    }
    let named: Vec<(BridgeId, Bridge)> = bridges
        .numbered()
        .map(|(i, &b)| (sets.root(i), b))
        .collect();
    Ok(Lists::new(bridges.len(), &named))
}

impl Starts {
    /// Adds each group of stretches to the piece in the air that it belongs to, or as a place of
    /// its own
    fn add_bridges<P: Pace>(
        &mut self,
        bridges: &Table<BridgeId, Bridge>,
        overhangs: &mut Overhangs,
    ) -> Result<(), P::End> {
        let chains = joined_bridges::<P>(bridges, overhangs)?;
        for name in bridges.ids() {
            let chain = chains.of(name);
            if chain.is_empty() {
                continue;
            }
            let gap = chain.iter().fold(0.0, |gap: f64, b| gap.max(b.gap));
            let ends: Vec<V3> = chain.iter().flat_map(|b| b.ends).collect();
            let bounds = Bounds::of(&ends);
            let length = reach_of::<P>(ends.iter().map(|&p| from_above(p)))?;
            // from the lowest corner of a piece of its own, the edge belongs to that piece
            let whose = chain
                .iter()
                .flat_map(|b| b.corners)
                .flatten()
                .filter_map(|p| self.free.get(&p))
                .next_back();
            if let Some(&i) = whose {
                let start = &mut self.all[i];
                start.bounds = start.bounds.join(bounds);
                start.length = start.length.max(length);
                start.gap = start.gap.max(gap);
            } else if length > SHORT_EDGE {
                self.all.push(AirStart {
                    bounds,
                    length,
                    area: 0.0,
                    gap,
                    growth: Growth::FromPart,
                    overhang: chain
                        .iter()
                        .flat_map(|b| b.edge)
                        .fold(0.0, |most: f64, c| most.max(overhangs.area_around(c))),
                });
            }
        }
        Ok(())
    }
}
