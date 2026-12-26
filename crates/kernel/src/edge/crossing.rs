//! Tools that cross each other at miters

use crate::edge::build::{ChainId, ContactLine, EdgeMade, EdgePlan, PlannedChain, end_rings};
use crate::edge::corner::CornerId;
use crate::edge::cut::EdgeCut;
use crate::edge::error::Flaw;
use crate::edge::meeting::{CornerEnd, CornerEndId, CornerWalls, CornerWay, Corners, corner_ends};
use crate::edge::miter::{EdgeMiter, End, MiterEnd, MiterId, MiterWall, Onward};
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
    reach: Table<MiterId, MiterReach>,
    /// The points of the rings at each corner patch
    at_patches: Table<CornerId, Vec<Option<Vec<V3>>>>,
    facets: usize,
    tolerance: Tolerance,
}

/// How far tools reach at a miter, for the wider of the two
#[derive(Clone, Copy, Debug, Default)]
struct MiterReach {
    /// The way past it
    past: f64,
    /// The width of the tool
    width: f64,
}

/// The rings along one chain, and what its tool does past shared miters
struct Tube {
    /// Without any where the parts at the corners at both ends meet
    rings: Vec<Vec<V3>>,
    shared: Vec<(MiterId, EdgePart)>,
    /// What it does at the corners at its ends where something is curved
    corners: Vec<(MiterId, CornerEnd)>,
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
        let reach = reaches(chains, miters, plan)?;
        let mut parts: Vec<EdgePart> = Vec::new();
        let mut at_patches = Table::default();
        for c in &plan.corners {
            let mut own = EdgeTool::default();
            let rings = own.corner_patch(c, facets, turn)?;
            let end = own.name(Surface::Free);
            // a mixed corner has no rings for the edges of another step
            for r in rings.iter().flatten() {
                own.cap(r, TubeEnd::Finish, end);
            }
            let places = |r: &Option<_>| r.as_ref().map(|r: &Vec<_>| own.places(r));
            at_patches.push(rings.iter().map(places).collect());
            parts.push(own.finished()?);
        }
        let crossings = Crossings {
            miters,
            reach,
            at_patches,
            facets,
            tolerance: self.tolerance,
        };
        // what the two tools at a shared miter do past it
        let mut shared: Table<MiterId, Vec<EdgePart>> = miters.iter().map(|_| Vec::new()).collect();
        let mut corners = Corners::default();
        let mut at_miters: Table<MiterId, Vec<CornerEndId>> =
            miters.iter().map(|_| Vec::new()).collect();
        let mut touches = Vec::new();
        let mut contacts = Vec::new();
        for (i, c) in chains.numbered() {
            let row = &plan.rows[i];
            let surface = row.work.surface_along(c, &row.cuts);
            crossings.add_contacts(self.solid, c, row, (&mut touches, &mut contacts));
            let tube = crossings.tube(self.solid, c, row, surface)?;
            for (m, part) in tube.shared {
                shared[m].push(part);
            }
            let mut rings = tube.rings;
            let (own, ends): (Vec<MiterId>, Vec<CornerEnd>) = tube.corners.into_iter().unzip();
            for (m, end) in own.into_iter().zip(corners.add(ends, rings.is_empty())) {
                at_miters[m].push(end);
            }
            if rings.is_empty() {
                continue;
            }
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
        let pairs: Vec<[CornerEndId; 2]> = at_miters
            .iter()
            .filter_map(|both| <[_; 2]>::try_from(&both[..]).ok())
            .collect();
        parts.append(&mut corners.parts(&pairs)?);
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

/// How far the tools reach at each miter
fn reaches(
    chains: &Table<ChainId, EdgeChain>,
    miters: &Table<MiterId, EdgeMiter>,
    plan: &EdgePlan<'_>,
) -> Result<Table<MiterId, MiterReach>, Flaw> {
    let mut reach = Table::filled(miters.len(), MiterReach::default());
    for (i, c) in chains.numbered() {
        let cuts = &plan.rows[i].cuts;
        for (end, &MiterEnd { miter, on }) in c.miters() {
            let cut = match end {
                End::Low => cuts[0],
                End::High => cuts[cuts.len() - 1],
            };
            let m = &miters[miter];
            // where the wall of the other edge leans out, it goes on past the corner
            let ahead = match m.wall_past(end) {
                MiterWall::Flat(wall) => on
                    .ways_onto(&cut.ring(plan.facets), wall)?
                    .into_iter()
                    .fold(0.0, f64::max),
                MiterWall::Bent(_) => 0.0,
            };
            let own = &mut reach[miter];
            own.width = own.width.max(cut.width());
            own.past = own.past.max(ahead + (m.reach + 0.5) * cut.width());
        }
    }
    Ok(reach)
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
                    let far = self.reach[e.miter].past.max(m.crossed * cut.width());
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
        surface: Surface,
    ) -> Result<Tube, Flaw> {
        let mut rings: Vec<Vec<V3>> = Vec::new();
        let mut shared = Vec::new();
        let mut at_corners = Vec::new();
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
                    let past = self.reach[e.miter].past;
                    let m = &self.miters[e.miter];
                    if !m.is_shared {
                        let mut own = e.on.rings(self.tolerance, &points, (0.0, before + past));
                        if end == End::Low {
                            own.reverse();
                        }
                        rings.append(&mut own);
                    } else if let MiterWall::Flat(wall) = m.wall_past(end) {
                        let ways = e.on.ways_onto(&points, wall)?;
                        let least = ways.iter().copied().fold(0.0, f64::min);
                        let own = self.shared_tool(e, cut, (least, past), end, surface)?;
                        shared.push((e.miter, own));
                        let moved = points.iter().zip(&ways);
                        rings.push(moved.map(|(&p, &by)| p + e.on.along * by).collect());
                    } else {
                        at_corners.push((e, end));
                        rings.push(points);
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
        let ways = at_corners
            .iter()
            .map(|&(e, end)| self.corner_way(e, end, row, c.turn))
            .collect::<Result<Vec<_>, _>>()?;
        let mut corners = Vec::new();
        if !ways.is_empty() {
            let own = corner_ends(&rings, &ways, surface)?;
            rings = own.alone;
            corners.extend(at_corners.iter().map(|(e, _)| e.miter).zip(own.ends));
        }
        Ok(Tube {
            rings,
            shared,
            corners,
        })
    }

    /// How an edge comes to a shared miter where something is curved
    fn corner_way<'b>(
        &self,
        e: &MiterEnd,
        end: End,
        row: &'b PlannedChain<'_>,
        turn: Turn,
    ) -> Result<CornerWay<'b>, Flaw> {
        let m = &self.miters[e.miter];
        let (MiterWall::Bent(own), MiterWall::Bent(other)) = (m.wall_of(end), m.wall_past(end))
        else {
            return Err(Flaw::BadEdge);
        };
        Ok(CornerWay {
            on: e.on,
            end,
            past: self.reach[e.miter].past,
            widest: self.reach[e.miter].width,
            cut: match end {
                End::Low => &row.cuts[0],
                End::High => &row.cuts[row.cuts.len() - 1],
            },
            walls: CornerWalls {
                own,
                other,
                is_left: !m.is_common_left,
            },
            turn,
            tolerance: self.tolerance,
        })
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
        surface: Surface,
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
fn closed_tube(rings: &[Vec<V3>], surface: Surface) -> Result<EdgePart, Flaw> {
    let mut t = EdgeTool::default();
    let round = t.name(surface);
    let mut last = Vec::new();
    for points in rings {
        let ring = t.ring_after(points, &last, SPECK);
        if last.is_empty() {
            t.cap(&ring, TubeEnd::Start, round);
        } else {
            t.tube(&last, &ring, round);
        }
        last = ring;
    }
    t.cap(&last, TubeEnd::Finish, round);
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
