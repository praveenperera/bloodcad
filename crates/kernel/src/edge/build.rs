//! The tool that takes edges away or fills them

use std::collections::HashMap;

use crate::edge::corner::{CornerId, EdgeCorner, MixedId, PatchPlace};
use crate::edge::cut::EdgeCut;
use crate::edge::error::Flaw;
use crate::edge::miter::{EdgeMiter, End, MiterId};
use crate::edge::roll::{BallRoom, BallSlack};
use crate::edge::row::{EdgeRow, PatchCuts};
use crate::edge::tool::{EdgePart, EdgeTool, Ring, TubeEnd, against};
use crate::edge::work::{ChainEnd, ChainWork, EdgeChain, EdgeWork, Turn};
use crate::error::ShapeErrorKind;
use crate::ids::{Side, Table, id};
use crate::solid::Solid;
use crate::tolerance::MOST_POINTS;
use crate::vector::V3;

id! {
    /// One of the chains that a tool works along
    ChainId
}

/// The tool for all chosen edges, and the places that must stay on the finished surface
pub(super) struct EdgeMade {
    pub(super) tool: Solid,
    pub(super) touches: Vec<V3>,
    /// The lines where the rounds touch the faces beside miters. The rounds there may take a part of
    /// each other
    pub(super) contacts: Vec<ContactLine>,
    pub(super) lids: Vec<[V3; 3]>,
    pub(super) backs: Vec<[V3; 3]>,
}

/// Points of the line where a round touches a face. On a flat face they are exact
pub(super) struct ContactLine {
    pub(super) points: Vec<V3>,
    pub(super) is_flat: bool,
}

/// The sections of one chain in order, and what its ends look like. A closed one has none
pub(super) struct PlannedChain<'a> {
    pub(super) work: ChainWork<'a>,
    pub(super) cuts: Vec<EdgeCut>,
    ends: Option<[ChainEnd; 2]>,
}

impl PlannedChain<'_> {
    /// What lies at the `k`-th section, if that is one of the two ends
    pub(super) fn end_at(&self, k: usize) -> Option<(End, ChainEnd)> {
        let [low, high] = self.ends?;
        if k == 0 {
            Some((End::Low, low))
        } else if k + 1 == self.cuts.len() {
            Some((End::High, high))
        } else {
            None
        }
    }
}

/// What the tool is built from: the patches at corners, and the sections of each chain
pub(super) struct EdgePlan<'a> {
    pub(super) corners: Table<CornerId, EdgeCorner>,
    pub(super) rows: Table<ChainId, PlannedChain<'a>>,
    /// The number of facets of every round
    pub(super) facets: usize,
}

/// The corner patches of a tool while its chains are planned
#[derive(Default)]
struct Patches {
    corners: Table<CornerId, EdgeCorner>,
    /// The patch at each side that leaves one
    of: HashMap<Side, PatchPlace>,
}

impl Patches {
    fn cut_at(&self, h: Side) -> Option<EdgeCut> {
        let place = self.of.get(&h)?;
        Some(self.corners[place.corner].cuts[place.edge])
    }
}

impl<'a> EdgeWork<'a> {
    /// Builds the tool for all chosen edges, which bulge the same way
    pub(super) fn tool(
        self,
        chains: &Table<ChainId, EdgeChain>,
        miters: &Table<MiterId, EdgeMiter>,
        turn: Turn,
    ) -> Result<EdgeMade, Flaw> {
        let plan = self.plan(chains, turn)?;
        if !self.is_rolled(chains, &plan) {
            return Err(Flaw::TooLarge);
        }
        // around a miter the tools of two edges cross, so every edge gets a solid of its own there
        if miters.is_empty() {
            self.single_tool(chains, &plan, turn)
        } else {
            self.crossing_tools(chains, miters, &plan, turn)
        }
    }

    fn plan(self, chains: &Table<ChainId, EdgeChain>, turn: Turn) -> Result<EdgePlan<'a>, Flaw> {
        let patches = self.patches(chains, turn)?;
        let mut rows = Table::with_capacity(chains.len());
        for c in chains {
            rows.push(self.planned(c, &patches, turn)?);
        }
        let mut facets = self.least;
        for cut in rows.iter().flat_map(|r: &PlannedChain<'_>| &r.cuts) {
            // at a mixed corner every angle is known, and rounding must not add a facet to one of
            // them
            let angle = if self.mixed.is_empty() {
                cut.angle()
            } else {
                cut.angle() * (1.0 - 1e-6)
            };
            if cut.radius > 0.0 {
                facets = facets.max(self.tolerance.facets(cut.radius, angle));
            }
        }
        if facets > MOST_POINTS {
            return Err(Flaw::Shape(ShapeErrorKind::TooFine.into()));
        }
        // the tools for outer and inner edges have to share their points at a mixed corner
        if !self.mixed.is_empty() && facets != self.least {
            return Err(Flaw::BadEdge);
        }
        Ok(EdgePlan {
            corners: patches.corners,
            rows,
            facets,
        })
    }

    fn patches(self, chains: &Table<ChainId, EdgeChain>, turn: Turn) -> Result<Patches, Flaw> {
        let mut out = Patches::default();
        let mut mixed: Table<MixedId, Option<CornerId>> = Table::filled(self.mixed.len(), None);
        for h in chains
            .iter()
            .filter(|c| !c.is_closed)
            .flat_map(|c| c.ends(self.solid))
        {
            if let Some((own, edge)) = self.mixed_end(h) {
                let corner =
                    *mixed[own].get_or_insert_with(|| out.corners.push(self.mixed[own].clone()));
                out.of.insert(h, PatchPlace { corner, edge });
                continue;
            }
            if out.of.contains_key(&h) || self.degree(h) < 3 {
                continue;
            }
            let made = self.corner_at(h, Some(turn))?;
            let sides = made.sides.clone();
            let corner = out.corners.push(made);
            for (edge, side) in sides.into_iter().enumerate() {
                out.of.insert(side, PatchPlace { corner, edge });
            }
        }
        Ok(out)
    }

    /// Whether the rounds along all chains are what a ball leaves that rolls along them
    fn is_rolled(self, chains: &Table<ChainId, EdgeChain>, plan: &EdgePlan<'_>) -> bool {
        let is_round = plan.rows.iter().all(|r| r.work.shape.is_round());
        // straight edges between flat faces have two sections, and their ball never turns
        if !is_round || plan.rows.iter().all(|r| r.cuts.len() <= 2) {
            return true;
        }
        let tree = self.solid.tree(0.0);
        chains.numbered().all(|(i, c)| {
            let cuts = &plan.rows[i].cuts;
            cuts.len() <= 2
                || BallRoom::beside(self.solid, self.tolerance, &tree, c).rolls_along(
                    c,
                    cuts,
                    BallSlack::Facets(0.003),
                )
        })
    }

    /// The sections of one chain in order, and what its ends look like
    fn planned(
        self,
        c: &EdgeChain,
        patches: &Patches,
        turn: Turn,
    ) -> Result<PlannedChain<'a>, Flaw> {
        let work = self.of_chain(c)?;
        let ends = (!c.is_closed).then(|| c.ends(self.solid));
        let at_patches = PatchCuts {
            first: ends.and_then(|[first, _]| patches.cut_at(first)),
            last: ends.and_then(|[_, last]| patches.cut_at(last)),
        };
        let mut row = EdgeRow::of(&work, c, &at_patches)?;
        row.spread();
        let cuts = row.widened()?;
        let Some([first, last]) = ends else {
            return Ok(PlannedChain {
                work,
                cuts,
                ends: None,
            });
        };
        let end_of = |h: Side, cut: &EdgeCut| match patches.of.get(&h) {
            Some(&place) => Ok(ChainEnd::Patch(place)),
            None => self.chain_end(h, cut, turn),
        };
        let low = match c.low {
            Some(_) => ChainEnd::Miter(row.way(0, row.places[0])),
            None => end_of(first, &cuts[0])?,
        };
        let high = match c.high {
            Some(_) => {
                ChainEnd::Miter(row.way(row.places[row.places.len() - 1], row.points.len() - 1))
            }
            None => end_of(last, &cuts[cuts.len() - 1].reversed())?,
        };
        Ok(PlannedChain {
            work,
            cuts,
            ends: Some([low, high]),
        })
    }

    /// One closed mesh around all edges, which share their corner patches
    fn single_tool(
        self,
        chains: &Table<ChainId, EdgeChain>,
        plan: &EdgePlan<'_>,
        turn: Turn,
    ) -> Result<EdgeMade, Flaw> {
        let facets = plan.facets;
        let mut t = EdgeTool::default();
        let mut touches = Vec::new();
        // the rings at corner patches come first, because two edges share the points on the face
        // between them
        let mut at_patches: Table<CornerId, Vec<Option<Ring>>> = Table::default();
        for corner in &plan.corners {
            at_patches.push(t.corner_patch(corner, facets, turn)?);
        }
        for (i, c) in chains.numbered() {
            let row = &plan.rows[i];
            let round = t.name(row.work.surface_along(c, &row.cuts));
            let mut first: Option<Ring> = None;
            let mut last: Ring = Vec::new();
            for (k, cut) in row.cuts.iter().enumerate() {
                let points = cut.ring(facets);
                touches.extend([points[0], points[facets]]);
                let rings: Vec<Ring> = match row.end_at(k) {
                    Some((end, ChainEnd::Patch(place))) => {
                        let ring = at_patches[place.corner][place.edge]
                            .as_ref()
                            .ok_or(Flaw::BadEdge)?;
                        vec![match end {
                            End::Low => ring.clone(),
                            End::High => against(ring),
                        }]
                    }
                    Some((end, at)) => end_rings(self.solid, c, cut, (end, at), points)
                        .iter()
                        .map(|r| t.ring(r))
                        .collect(),
                    None => vec![t.ring_after(&points, &last, row.work.weld())],
                };
                for ring in rings {
                    if !last.is_empty() {
                        t.tube(&last, &ring, round);
                    }
                    first.get_or_insert_with(|| ring.clone());
                    last = ring;
                }
            }
            let first = first.ok_or(Flaw::TooLarge)?;
            match row.ends {
                None => t.tube(&last, &first, round),
                Some([low, high]) => {
                    if !matches!(low, ChainEnd::Patch(_)) {
                        t.cap(&first, TubeEnd::Start, round);
                    }
                    if !matches!(high, ChainEnd::Patch(_)) {
                        t.cap(&last, TubeEnd::Finish, round);
                    }
                }
            }
        }
        let EdgePart { solid, lids, backs } = t.finished()?;
        Ok(EdgeMade {
            tool: solid,
            touches,
            // `touches` has every contact here, so none of the lines can be gone
            contacts: Vec::new(),
            lids,
            backs,
        })
    }
}

/// The rings where a chain ends without a corner patch or a miter, in the order along the chain
pub(super) fn end_rings(
    s: &Solid,
    c: &EdgeChain,
    cut: &EdgeCut,
    (end, at): (End, ChainEnd),
    points: Vec<V3>,
) -> Vec<Vec<V3>> {
    match at {
        ChainEnd::Flush(n) => {
            let through = match end {
                End::Low => s.corner(c.first()),
                End::High => s.corner(c.last().after()),
            };
            // slides the ring along its edge onto the plane
            let slope = cut.along.dot(n);
            let slid = |&p: &V3| p - cut.along * ((p - through).dot(n) / slope);
            vec![points.iter().map(slid).collect()]
        }
        ChainEnd::Beyond(by) => {
            let past = points.iter().map(|&p| p + by).collect();
            match end {
                End::Low => vec![past, points],
                End::High => vec![points, past],
            }
        }
        ChainEnd::Patch(_) | ChainEnd::Miter(_) => vec![points],
    }
}
