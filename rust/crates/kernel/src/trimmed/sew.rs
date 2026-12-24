//! Bodies whose faces hang together by their places only, or whose outlines contradict each other

use std::collections::HashMap;

use super::rings::without_edge_seams;
use super::{
    CornerNumber, EdgeCurve, EdgeNumber, EdgeUse, TrimmedBody, TrimmedEdge, TrimmedSurface,
};
use crate::curve::by_place;
use crate::faces::FaceNumber;
use crate::ids::Table;
use crate::surface::Surface;
use crate::tolerance::Tolerance;
use crate::vector::V3;

/// A face beside another one
#[derive(Clone, Copy)]
struct Beside {
    face: FaceNumber,
    /// Both faces run along the edge between them the same way
    contradicts: bool,
}

impl TrimmedBody {
    /// The body with one number for all corners within `reach` of each other, and one edge for those
    /// that run alike
    ///
    /// Some programs give every face its own corners and edges, so the faces hang together by their
    /// places only. A body with numbers that lead nowhere stays as it is
    #[must_use]
    pub fn sewn(mut self, reach: f64) -> Self {
        let is_there = |c: CornerNumber| self.corners.get(c).is_some();
        let is_whole = self
            .edges
            .iter()
            .all(|e| is_there(e.from) && is_there(e.to))
            && self
                .faces
                .iter()
                .flat_map(|f| f.outlines.iter().flatten())
                .all(|u| self.edges.get(u.edge).is_some());
        if !is_whole {
            return self;
        }
        let first = self.first_corners(reach);
        for e in self.edges.iter_mut() {
            (e.from, e.to) = (first[e.from], first[e.to]);
        }
        // the first edge that runs like each one, and whether that is the same way
        let mut alike: Table<EdgeNumber, EdgeUse> = Table::with_capacity(self.edges.len());
        let mut known: HashMap<[CornerNumber; 2], Vec<EdgeNumber>> = HashMap::new();
        for (edge, e) in self.edges.numbered() {
            let others = known
                .entry([e.from.min(e.to), e.from.max(e.to)])
                .or_default();
            let found = others.iter().find_map(|&o| {
                let forward = e.runs_like(&self.edges[o], &self.corners, reach)?;
                Some(EdgeUse { edge: o, forward })
            });
            alike.push(found.unwrap_or_else(|| {
                others.push(edge);
                EdgeUse {
                    edge,
                    forward: true,
                }
            }));
        }
        for u in self
            .faces
            .iter_mut()
            .flat_map(|f| f.outlines.iter_mut().flatten())
        {
            let own = alike[u.edge];
            *u = if u.forward { own } else { own.turned() };
        }
        self
    }

    /// The corner that stands for each one, of those within `reach`
    fn first_corners(&self, reach: f64) -> Table<CornerNumber, CornerNumber> {
        let at = &self.corners;
        let mut order: Vec<CornerNumber> = at.ids().collect();
        order.sort_by(|&i, &j| by_place(&at[i].x, &at[j].x).then(i.cmp(&j)));
        let mut first: Table<CornerNumber, CornerNumber> = at.ids().collect();
        for (i, &c) in order.iter().enumerate() {
            if first[c] != c {
                continue;
            }
            for &d in order[i + 1..]
                .iter()
                .take_while(|&&d| at[d].x - at[c].x <= reach)
            {
                if first[d] == d && at[d].distance_to(at[c]) <= reach {
                    first[d] = c;
                }
            }
        }
        first
    }

    /// The body with the outlines of some faces turned around, so that each edge runs one way for
    /// one face and the other way for the other
    ///
    /// Some programs write a full ring, such as the rounding of a round edge, with an outline that
    /// contradicts all faces around it. The outlines that most faces agree on stay as they are. So
    /// does everything when no choice fits
    #[must_use]
    pub fn with_outlines_agreeing(mut self) -> Self {
        let Some(turned) = self.outlines_to_turn() else {
            return self;
        };
        for (f, _) in turned.numbered().filter(|(_, turned)| **turned) {
            for o in &mut self.faces[f].outlines {
                o.reverse();
                for u in o {
                    *u = u.turned();
                }
            }
        }
        self
    }

    /// The faces that touch each face
    fn neighbors(&self) -> Table<FaceNumber, Vec<Beside>> {
        // the faces at each edge with their ways. Seams stay inside of one face
        let mut uses: Table<EdgeNumber, Vec<(FaceNumber, bool)>> =
            Table::filled(self.edges.len(), Vec::new());
        for (f, face) in self.faces.numbered() {
            for u in without_edge_seams(&face.outlines).iter().flatten() {
                if self.edges.get(u.edge).is_some() {
                    uses[u.edge].push((f, u.forward));
                }
            }
        }
        let mut beside = Table::filled(self.faces.len(), Vec::new());
        for row in uses.iter() {
            if let &[(one, way), (two, other)] = row.as_slice()
                && one != two
            {
                let contradicts = way == other;
                beside[one].push(Beside {
                    face: two,
                    contradicts,
                });
                beside[two].push(Beside {
                    face: one,
                    contradicts,
                });
            }
        }
        beside
    }

    /// Which outlines have to turn around, or none when no choice fits
    fn outlines_to_turn(&self) -> Option<Table<FaceNumber, bool>> {
        let beside = self.neighbors();
        let mut turned: Table<FaceNumber, Option<bool>> = Table::filled(self.faces.len(), None);
        for f in self.faces.ids() {
            if turned[f].is_some() {
                continue;
            }
            turned[f] = Some(false);
            let mut group = vec![(f, false)];
            let mut k = 0;
            while let Some(&(g, own)) = group.get(k) {
                k += 1;
                for b in &beside[g] {
                    let wanted = own != b.contradicts;
                    match turned[b.face] {
                        Some(t) if t != wanted => return None,
                        Some(_) => {}
                        None => {
                            turned[b.face] = Some(wanted);
                            group.push((b.face, wanted));
                        }
                    }
                }
            }
            // the outline of a flat face shows by itself whether it runs the right way, so these
            // count more
            let weight: i64 = group
                .iter()
                .map(|&(g, is_turned)| {
                    let is_flat = matches!(
                        self.faces[g].surface,
                        TrimmedSurface::Plain(Surface::Flat { .. })
                    );
                    (if is_turned { 1 } else { -1 }) * (if is_flat { 1000 } else { 1 })
                })
                .sum();
            if weight > 0 {
                for (g, is_turned) in group {
                    turned[g] = Some(!is_turned);
                }
            }
        }
        Some(turned.map(|&t| t == Some(true)))
    }
}

impl TrimmedEdge {
    /// Whether two edges between the same corners go along the same places, and then whether they go
    /// the same way
    fn runs_like(&self, o: &Self, corners: &Table<CornerNumber, V3>, reach: f64) -> Option<bool> {
        if matches!((&self.curve, &o.curve), (EdgeCurve::Line, EdgeCurve::Line)) {
            return Some(self.from == o.from);
        }
        // the two may start their count at different places, so each is held against the lines of
        // the other
        let own = self.between(corners, Tolerance::STANDARD).ok()?;
        let row = o.between(corners, Tolerance::STANDARD).ok()?;
        if own.is_empty() || own.len() != row.len() {
            return None;
        }
        let is_near = |(a, b): (&V3, &V3)| a.distance_to(*b) <= reach;
        if self.from == o.from && own.iter().zip(&row).all(is_near) {
            return Some(true);
        }
        (self.from == o.to && own.iter().zip(row.iter().rev()).all(is_near)).then_some(false)
    }
}
