//! Tools that cross each other at miters

use crate::edge::build::{ChainId, ContactLine, EdgeMade, EdgePlan, PlannedChain, end_rings};
use crate::edge::corner::CornerId;
use crate::edge::cut::EdgeCut;
use crate::edge::error::Flaw;
use crate::edge::miter::{EdgeMiter, End, MiterEnd, MiterId, Onward};
use crate::edge::tool::{EdgePart, EdgeTool, TubeEnd, against};
use crate::edge::work::{ChainEnd, EdgeChain, EdgeWork, Turn};
use crate::ids::Table;
use crate::solid::Solid;
use crate::surface::Surface;
use crate::tolerance::{SPECK, Tolerance};
use crate::vector::V3;

/// What all edges of a crossing tool have to know about each other
struct Crossings<'a> {
    miters: &'a Table<MiterId, EdgeMiter>,
    /// How far the tools reach past each miter, for the wider of the two
    past: Table<MiterId, f64>,
    /// The points of the rings at each corner patch
    at_patches: Table<CornerId, Vec<Option<Vec<V3>>>>,
    facets: usize,
    tolerance: Tolerance,
}

/// The rings along one chain, and what its tool does past shared miters
struct Tube {
    rings: Vec<Vec<V3>>,
    shared: Vec<(MiterId, EdgePart)>,
}

impl EdgeChain {
    fn miter_at(&self, end: End) -> Option<&MiterEnd> {
        match end {
            End::Low => self.low.as_ref(),
            End::High => self.high.as_ref(),
        }
    }

    /// The miters at both ends, as far as there are any
    fn miters(&self) -> impl Iterator<Item = (End, &MiterEnd)> {
        [End::Low, End::High]
            .into_iter()
            .filter_map(|end| Some((end, self.miter_at(end)?)))
    }
}

impl EdgeWork<'_> {
    /// A solid for each edge and corner patch, joined afterwards, because they cross at the miters
    pub(super) fn crossing_tools(
        self,
        chains: &Table<ChainId, EdgeChain>,
        miters: &Table<MiterId, EdgeMiter>,
        plan: &EdgePlan<'_>,
        turn: Turn,
    ) -> Result<EdgeMade, Flaw> {
        let facets = plan.facets;
        let past = ways_past(chains, miters, plan)?;
        let mut parts: Vec<EdgePart> = Vec::new();
        let mut at_patches = Table::default();
        for c in &plan.corners {
            let mut own = EdgeTool::default();
            let rings = own.corner_patch(c, facets, turn)?;
            // a mixed corner has no rings for the edges of another step
            for r in rings.iter().flatten() {
                own.cap(r, TubeEnd::Finish);
            }
            let places = |r: &Option<_>| r.as_ref().map(|r: &Vec<_>| own.places(r));
            at_patches.push(rings.iter().map(places).collect());
            parts.push(own.finished()?);
        }
        let crossings = Crossings {
            miters,
            past,
            at_patches,
            facets,
            tolerance: self.tolerance,
        };
        // what the two tools at a shared miter do past it
        let mut shared: Table<MiterId, Vec<EdgePart>> = miters.iter().map(|_| Vec::new()).collect();
        let mut touches = Vec::new();
        let mut contacts = Vec::new();
        for (i, c) in chains.numbered() {
            let row = &plan.rows[i];
            let surface = row.work.round_along(c, &row.cuts);
            crossings.add_contacts(self.solid, c, row, (&mut touches, &mut contacts));
            let tube = crossings.tube(self.solid, c, row, surface)?;
            for (m, part) in tube.shared {
                shared[m].push(part);
            }
            let mut rings = tube.rings;
            if c.is_closed {
                rings.push(rings[0].clone());
            }
            if rings.len() < 3 {
                parts.push(closed_tube(&rings, surface)?);
                continue;
            }
            // an edge that comes back to the same corner crosses itself there unless it is in two
            let half = rings.len() / 2;
            parts.push(closed_tube(&rings[..=half], surface)?);
            parts.push(closed_tube(&rings[half..], surface)?);
        }
        let (mut lids, mut backs, mut solids) = (Vec::new(), Vec::new(), Vec::new());
        for part in parts {
            lids.extend(part.lids);
            backs.extend(part.backs);
            solids.push(part.solid);
        }
        for both in &shared {
            // where a back lies inside of another tool, no part of it is left on the result to be
            // found
            if let [a, b] = &both[..] {
                backs.extend(a.backs.iter().chain(&b.backs));
                solids.push(a.solid.intersect(&b.solid)?);
            }
        }
        let joined = joined(solids).map_err(|e| match e {
            Flaw::Tangled => Flaw::TooLarge,
            other => other,
        })?;
        Ok(EdgeMade {
            tool: joined.with_flush_faces_joined(),
            touches,
            contacts,
            lids,
            backs,
        })
    }
}

/// How far the tools reach past each miter, for the wider of the two
fn ways_past(
    chains: &Table<ChainId, EdgeChain>,
    miters: &Table<MiterId, EdgeMiter>,
    plan: &EdgePlan<'_>,
) -> Result<Table<MiterId, f64>, Flaw> {
    let mut past = Table::filled(miters.len(), 0.0_f64);
    let mut first: Table<MiterId, Option<EdgeCut>> = Table::filled(miters.len(), None);
    for (i, c) in chains.numbered() {
        let cuts = &plan.rows[i].cuts;
        for (end, &MiterEnd { miter, on }) in c.miters() {
            let cut = match end {
                End::Low => cuts[0],
                End::High => cuts[cuts.len() - 1],
            };
            let m = &miters[miter];
            if first[miter].is_some_and(|other| !m.fits(&cut, &other)) {
                return Err(Flaw::BadEdge);
            }
            first[miter] = Some(cut);
            // where the wall of the other edge leans out, it goes on past the corner
            let ahead = match m.wall_past(end) {
                Some(wall) => on
                    .ways_onto(&cut.ring(plan.facets), wall)?
                    .into_iter()
                    .fold(0.0, f64::max),
                None => 0.0,
            };
            past[miter] = past[miter].max(ahead + (m.reach + 0.5) * cut.width());
        }
    }
    Ok(past)
}

impl Crossings<'_> {
    /// Adds the places and lines of a chain that must stay on the finished surface
    fn add_contacts(
        &self,
        s: &Solid,
        c: &EdgeChain,
        row: &PlannedChain<'_>,
        (touches, contacts): (&mut Vec<V3>, &mut Vec<ContactLine>),
    ) {
        for cut in &row.cuts {
            // close to a miter the other tool may take the contact away
            let is_gone = |p: V3| {
                c.miters().any(|(_, e)| {
                    let m = &self.miters[e.miter];
                    let far = self.past[e.miter].max(m.crossed * cut.width());
                    (p - m.at).len() <= 1.5 * (far + cut.width())
                })
            };
            touches.extend(self.ends_of(cut).into_iter().filter(|&p| !is_gone(p)));
        }
        let beside = [c.first(), s.pair()[c.first()]];
        for (j, side) in beside.into_iter().enumerate() {
            let line: Vec<V3> = row.cuts.iter().map(|cut| self.ends_of(cut)[j]).collect();
            // an edge with two sections is straight
            contacts.push(if let &[a, b] = &line[..] {
                ContactLine {
                    points: points_between(a, b),
                    is_flat: !s.surface_at(side).is_round(),
                }
            } else {
                ContactLine {
                    points: line,
                    is_flat: false,
                }
            });
        }
    }

    /// The first and the last point of the round in a section
    fn ends_of(&self, cut: &EdgeCut) -> [V3; 2] {
        [
            cut.on_round(0, self.facets),
            cut.on_round(self.facets, self.facets),
        ]
    }

    fn tube(
        &self,
        s: &Solid,
        c: &EdgeChain,
        row: &PlannedChain<'_>,
        surface: Option<Surface>,
    ) -> Result<Tube, Flaw> {
        let mut rings: Vec<Vec<V3>> = Vec::new();
        let mut shared = Vec::new();
        for (k, cut) in row.cuts.iter().enumerate() {
            let points = cut.ring(self.facets);
            match row.end_at(k) {
                Some((end, ChainEnd::Patch(place))) => {
                    let ring = self.at_patches[place.corner][place.edge]
                        .as_ref()
                        .ok_or(Flaw::BadEdge)?;
                    rings.push(match end {
                        End::Low => ring.clone(),
                        End::High => against(ring),
                    });
                }
                Some((end, ChainEnd::Miter(before))) => {
                    let e = c.miter_at(end).ok_or(Flaw::BadEdge)?;
                    let past = self.past[e.miter];
                    if self.miters[e.miter].is_shared {
                        let ways = self.ways_alone(e, end, &points)?;
                        let least = ways.iter().copied().fold(0.0, f64::min);
                        let own = self.shared_tool(e, cut, (least, past), end, surface)?;
                        shared.push((e.miter, own));
                        let moved = points.iter().zip(&ways);
                        rings.push(moved.map(|(&p, &by)| p + e.on.along * by).collect());
                    } else {
                        let mut own = e.on.rings(self.tolerance, &points, (0.0, before + past));
                        if end == End::Low {
                            own.reverse();
                        }
                        rings.append(&mut own);
                    }
                }
                Some(at) => rings.extend(end_rings(s, c, cut, at, points)),
                None => {
                    let ring = match rings.last() {
                        Some(last) => settled(points, last, row.work.weld()),
                        None => points,
                    };
                    rings.push(ring);
                }
            }
        }
        Ok(Tube { rings, shared })
    }

    /// How far each point of the last section goes on before the other tool works as well. Up to the
    /// wall of the other edge this tool works alone
    fn ways_alone(&self, e: &MiterEnd, end: End, points: &[V3]) -> Result<Vec<f64>, Flaw> {
        match self.miters[e.miter].wall_past(end) {
            Some(wall) => e.on.ways_onto(points, wall),
            None => Ok(vec![0.0; points.len()]),
        }
    }

    /// The tool of an edge past a shared miter
    ///
    /// Over the face that is its own it reaches so far that only the other tool ends the work there.
    /// `way` has the places behind the corner where it begins and ends
    fn shared_tool(
        &self,
        e: &MiterEnd,
        cut: &EdgeCut,
        way: (f64, f64),
        end: End,
        surface: Option<Surface>,
    ) -> Result<EdgePart, Flaw> {
        let on: &Onward = &e.on;
        let is_left = !self.miters[e.miter].is_common_left;
        let (corner, contact) = if is_left {
            (cut.left_out, cut.left)
        } else {
            (cut.right_out, cut.right)
        };
        let room = on.room(cut.place(corner), (corner - contact).unit());
        let wide = cut
            .widened(is_left, (way.1 + cut.width()).min(room))
            .ring(self.facets);
        let start = way.0 - (0.5 * cut.width()).min(0.05);
        let mut rings = on.rings(self.tolerance, &wide, (start, way.1));
        if end == End::Low {
            rings.reverse();
        }
        closed_tube(&rings, surface)
    }
}

/// Points at even steps of a line
fn points_between(a: V3, b: V3) -> Vec<V3> {
    (0..=32)
        .map(|i| a + (b - a) * (f64::from(i) / 32.0))
        .collect()
}

/// A solid tube through rings of the same size, which share the points that are at the same place
fn closed_tube(rings: &[Vec<V3>], surface: Option<Surface>) -> Result<EdgePart, Flaw> {
    let mut t = EdgeTool::default();
    let round = t.name(surface);
    let mut last = Vec::new();
    for points in rings {
        let ring = t.ring_after(points, &last, SPECK);
        if last.is_empty() {
            t.cap(&ring, TubeEnd::Start);
        } else {
            t.tube(&last, &ring, round);
        }
        last = ring;
    }
    t.cap(&last, TubeEnd::Finish);
    t.finished()
}

/// The points of a ring, where each one that is closer than `weld` to the same point of the ring
/// before it moves there
fn settled(mut points: Vec<V3>, last: &[V3], weld: f64) -> Vec<V3> {
    for (p, &own) in points.iter_mut().zip(last) {
        if (*p - own).len() < weld {
            *p = own;
        }
    }
    points
}

/// Joins neighbors in pairs, so that no point goes through more Booleans than needed
fn joined(mut row: Vec<Solid>) -> Result<Solid, Flaw> {
    while row.len() > 1 {
        row = row
            .chunks(2)
            .map(|pair| match pair {
                [a, b] => a.union(b),
                _ => Ok(pair[0].clone()),
            })
            .collect::<Result<_, _>>()?;
    }
    row.pop().ok_or(Flaw::TooLarge)
}
