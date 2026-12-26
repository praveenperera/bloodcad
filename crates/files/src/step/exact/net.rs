//! The borders between the faces of a body, each as edges that both faces share

use std::sync::Arc;

use feruscad_kernel::{
    EdgeCurve, Id, PointId, RoundGap, Side, SmoothPatch, SplineQuery, Surface, SurfaceAccuracy,
    SurfaceSpline, Table, TrimmedSurface, V3,
};

use super::curves::{Fitted, Sweep, fitted, settled, settled_corner};
use super::{EXACT, MOST_MOVED};
use crate::step::flat::border::split_where_met;
use crate::step::flat::groups::{Group, Groups};
use crate::step::flat::mesh::FlatMesh;

/// An analytic or smooth B-spline surface on a face during exact B-Rep extraction
#[derive(Clone)]
pub(super) enum SheetSurface {
    Plain(Surface),
    Spline {
        spline: Arc<SurfaceSpline>,
        outward: bool,
        accuracy: SurfaceAccuracy,
        query: Arc<SplineQuery>,
        boundaries: Arc<[EdgeCurve]>,
    },
}

impl SheetSurface {
    pub(super) fn from_patch(patch: &SmoothPatch) -> Self {
        let query = Arc::new(patch.spline.query(patch.outward));
        let boundaries = if patch.boundaries.is_empty() {
            Arc::from(
                patch
                    .spline
                    .boundary_curves()
                    .into_iter()
                    .map(EdgeCurve::Spline)
                    .collect::<Vec<_>>(),
            )
        } else {
            Arc::clone(&patch.boundaries)
        };
        Self::Spline {
            spline: Arc::clone(&patch.spline),
            outward: patch.outward,
            accuracy: patch.accuracy,
            query,
            boundaries,
        }
    }

    pub(super) fn accuracy(&self) -> SurfaceAccuracy {
        match self {
            Self::Plain(_) => SurfaceAccuracy::Exact,
            Self::Spline { accuracy, .. } => *accuracy,
        }
    }

    pub(super) fn plain(&self) -> Option<Surface> {
        match self {
            Self::Plain(s) => Some(*s),
            Self::Spline { .. } => None,
        }
    }

    pub(super) fn gap(&self, p: V3) -> Option<RoundGap> {
        match self {
            Self::Plain(s) => s.round_gap(p),
            Self::Spline { query, .. } => query.gap(p),
        }
    }

    pub(super) fn distance(&self, p: V3) -> f64 {
        match self {
            Self::Plain(s) => s.round_gap(p).map_or(f64::INFINITY, |g| g.off.abs()),
            Self::Spline { query, .. } => query.distance(p),
        }
    }

    pub(super) fn to_trimmed(&self) -> TrimmedSurface {
        match self {
            Self::Plain(s) => TrimmedSurface::Plain(*s),
            Self::Spline {
                spline, outward, ..
            } => TrimmedSurface::Spline {
                spline: (**spline).clone(),
                outward: *outward,
            },
        }
    }
}

/// A row of mesh sides that both faces beside it share as one edge
pub(super) struct NetEdge {
    /// All points along it, with both ends. A closed one has its first point at the end again
    pub(super) points: Vec<PointId>,
    pub(super) curve: EdgeCurve,
    pub(super) sweep: Sweep,
    /// The faces on its two sides
    pub(super) beside: [Group; 2],
    /// The sides along the face that has it forward, from the first to the last
    sides: Vec<Side>,
}

/// The number of an edge in a [`Net`]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct NetId(u32);

impl Id for NetId {
    fn new(row: usize) -> Self {
        Self(u32::try_from(row).expect("a body has fewer edges than sides"))
    }

    fn row(self) -> usize {
        self.0 as usize
    }
}

/// An edge on the way around a face
#[derive(Clone, Copy, Debug)]
pub(super) struct NetUse {
    pub(super) edge: NetId,
    pub(super) forward: bool,
}

/// All edges of a body and the way around each face
pub(super) struct Net {
    pub(super) edges: Table<NetId, NetEdge>,
    /// Each starts and ends at a corner, and passes none twice
    pub(super) outlines: Table<Group, Vec<Vec<NetUse>>>,
    /// Where the points of the borders go, so that they lie on the exact curves
    pub(super) places: Table<PointId, V3>,
}

/// What a trace of the borders gives
pub(super) enum Traced {
    Done(Net),
    /// These faces have a border without an exact curve, or a corner that cannot lie on all of its
    /// surfaces. A round one is among those at each such place
    Unfit(Vec<Group>),
}

/// The exact surface of a face
#[derive(Clone)]
pub(super) struct Sheet {
    pub(super) surface: SheetSurface,
    pub(super) is_round: bool,
    /// How deep its facets lie under it, in mm
    pub(super) deep: f64,
}

/// A border between two faces from one corner to the next
struct Chain {
    sides: Vec<Side>,
    is_closed: bool,
}

impl NetEdge {
    fn new(points: Vec<PointId>, fitted: Fitted, beside: [Group; 2], sides: Vec<Side>) -> Self {
        Self {
            points,
            sweep: fitted.sweep,
            curve: fitted.curve,
            beside,
            sides,
        }
    }

    pub(super) fn from(&self) -> PointId {
        self.points[0]
    }

    pub(super) fn to(&self) -> PointId {
        self.points[self.points.len() - 1]
    }
}

struct Tracer<'a> {
    mesh: &'a FlatMesh,
    groups: &'a Groups,
    sheets: &'a Table<Group, Sheet>,
    on: Table<Side, bool>,
    /// How many borders leave each point
    borders: Table<PointId, u32>,
}

impl FlatMesh {
    /// Finds the exact edges between faces, where `sheets` has the surface of each
    pub(super) fn traced(&self, groups: &Groups, sheets: &Table<Group, Sheet>) -> Traced {
        let on = self.border_sides(groups);
        let mut borders: Table<PointId, u32> = Table::filled(self.points.len(), 0);
        for (h, _) in on.numbered().filter(|(_, is_on)| **is_on) {
            borders[self.from(h)] += 1;
        }
        let tracer = Tracer {
            mesh: self,
            groups,
            sheets,
            on,
            borders,
        };
        tracer.net()
    }
}

impl Tracer<'_> {
    fn beside(&self, h: Side) -> [Group; 2] {
        [h, self.mesh.pair[h]].map(|h| self.groups.of[h.triangle()])
    }

    /// How far a point between some faces may go to get onto their surfaces
    fn reach(&self, all: &[Group]) -> f64 {
        let deep = all.iter().map(|&g| self.sheets[g].deep);
        MOST_MOVED * deep.fold(0.0, f64::max) + EXACT
    }

    /// Whether a point stays about where the triangles have it
    fn is_near(&self, at: V3, was: V3, all: &[Group]) -> bool {
        at.distance_to(was) <= self.reach(all)
    }

    /// Every border once, those between corners first
    fn chains(&self) -> Vec<Chain> {
        let mut out = Vec::new();
        let mut seen: Table<Side, bool> = Table::filled(self.on.len(), false);
        for is_closed in [false, true] {
            for h in self.on.ids() {
                let starts = is_closed || self.borders[self.mesh.from(h)] > 2;
                if !self.on[h] || seen[h] || !starts {
                    continue;
                }
                let mut sides = vec![h];
                let mut k = h;
                loop {
                    seen[k] = true;
                    seen[self.mesh.pair[k]] = true;
                    let end = self.mesh.to(k);
                    if self.borders[end] > 2 || is_closed && end == self.mesh.from(h) {
                        break;
                    }
                    k = self.mesh.next_border(&self.on, k);
                    sides.push(k);
                }
                out.push(Chain { sides, is_closed });
            }
        }
        out
    }

    /// The faces around each corner where a round one is among them
    fn round_corners(&self) -> Vec<(PointId, Vec<Group>)> {
        let mut at: Table<PointId, Vec<Group>> = Table::filled(self.borders.len(), Vec::new());
        for (h, _) in self.on.numbered().filter(|(_, is_on)| **is_on) {
            let p = self.mesh.from(h);
            if self.borders[p] > 2 {
                let own = &mut at[p];
                for g in self.beside(h) {
                    if !own.contains(&g) {
                        own.push(g);
                    }
                }
            }
        }
        let is_round = |all: &[Group]| all.iter().any(|&g| self.sheets[g].is_round);
        at.numbered()
            .filter(|(_, all)| is_round(all))
            .map(|(p, all)| (p, all.clone()))
            .collect()
    }

    fn net(&self) -> Traced {
        let mut places = self.mesh.points.clone();
        let mut unfit: Vec<Group> = Vec::new();
        let mut give_up = |all: &[Group]| unfit.extend(all);
        for (p, all) in self.round_corners() {
            let surfaces: Vec<&SheetSurface> =
                all.iter().map(|&g| &self.sheets[g].surface).collect();
            let reach = self.reach(&all);
            match settled_corner(&surfaces, places[p], reach) {
                Some(at) if self.is_near(at, places[p], &all) => places[p] = at,
                _ => give_up(&all),
            }
        }
        let mut edges: Table<NetId, NetEdge> = Table::new();
        for chain in self.chains() {
            let both = self.beside(chain.sides[0]);
            if !both.iter().any(|&g| self.sheets[g].is_round) {
                self.straight(&chain, &mut edges);
                continue;
            }
            let mut points: Vec<PointId> = chain.sides.iter().map(|&h| self.mesh.from(h)).collect();
            if !chain.is_closed {
                points.push(self.mesh.to(chain.sides[chain.sides.len() - 1]));
            }
            let sides = both.map(|g| &self.sheets[g].surface);
            let first = points[0];
            if chain.is_closed {
                match settled(&sides, places[first]) {
                    Some(at) if self.is_near(at, places[first], &both) => places[first] = at,
                    _ => {
                        give_up(&both);
                        continue;
                    }
                }
            }
            let row: Vec<V3> = points.iter().map(|&p| places[p]).collect();
            let Some(found) = fitted(sides, &row, chain.is_closed, self.reach(&both)) else {
                give_up(&both);
                continue;
            };
            let mut moved = found.places.iter().zip(&row);
            if !moved.all(|(&a, &b)| self.is_near(a, b, &both)) {
                give_up(&both);
                continue;
            }
            for (&p, &at) in points.iter().zip(&found.places) {
                places[p] = at;
            }
            if chain.is_closed {
                points.push(first);
            }
            edges.push(NetEdge::new(points, found, both, chain.sides));
        }
        if !unfit.is_empty() {
            return Traced::Unfit(unfit);
        }
        Traced::Done(Net {
            outlines: self.outlines(&edges),
            edges,
            places,
        })
    }

    /// The straight edges along a border between two flat faces
    fn straight(&self, chain: &Chain, edges: &mut Table<NetId, NetEdge>) {
        let mut sides = chain.sides.clone();
        let mut points: Vec<PointId> = sides.iter().map(|&h| self.mesh.from(h)).collect();
        let kept = if chain.is_closed {
            let start = self.mesh.farthest(&points, self.mesh.points[points[0]]);
            points.rotate_left(start);
            sides.rotate_left(start);
            points.push(points[0]);
            self.mesh.ring_corners(&points).kept
        } else {
            points.push(self.mesh.to(sides[sides.len() - 1]));
            self.mesh.row_corners(&points).kept
        };
        for pair in kept.windows(2) {
            let (from, to) = (pair[0], pair[1]);
            let row = [points[from], points[to]];
            let line = Fitted {
                curve: EdgeCurve::Line,
                sweep: Sweep::along(&row.map(|p| self.mesh.points[p])),
                places: Vec::new(),
            };
            let both = self.beside(sides[from]);
            edges.push(NetEdge::new(
                row.to_vec(),
                line,
                both,
                sides[from..to].to_vec(),
            ));
        }
    }

    /// The ways around the faces along the edges
    fn outlines(&self, edges: &Table<NetId, NetEdge>) -> Table<Group, Vec<Vec<NetUse>>> {
        // the use that starts with each side, and the side that it ends with
        let mut starts: Table<Side, Option<(NetUse, Side)>> = Table::filled(self.on.len(), None);
        for (edge, e) in edges.numbered() {
            let (first, last) = (e.sides[0], e.sides[e.sides.len() - 1]);
            let pair = |h: Side| self.mesh.pair[h];
            let forward = NetUse {
                edge,
                forward: true,
            };
            let back = NetUse {
                edge,
                forward: false,
            };
            starts[first] = Some((forward, last));
            starts[pair(last)] = Some((back, pair(first)));
        }
        let mut out: Table<Group, Vec<Vec<NetUse>>> = Table::filled(self.groups.len(), Vec::new());
        for h in self.on.ids() {
            let mut walk = Vec::new();
            let mut k = h;
            while let Some((step, last)) = starts[k].take() {
                walk.push(step);
                k = self.mesh.next_border(&self.on, last);
            }
            if !walk.is_empty() {
                let from = |u: &NetUse| edges[u.edge].start(u.forward);
                split_where_met(&walk, from, &mut out[self.groups.of[h.triangle()]]);
            }
        }
        out
    }
}

impl NetEdge {
    /// Where the edge starts on its way forward or back
    pub(super) fn start(&self, forward: bool) -> PointId {
        if forward { self.from() } else { self.to() }
    }
}

impl Net {
    /// The area that some outlines go around, as a vector
    pub(super) fn spanned(&self, outlines: &[Vec<NetUse>]) -> V3 {
        outlines.iter().flatten().fold(V3::default(), |sum, u| {
            sum + self.edges[u.edge].sweep.area * if u.forward { 1.0 } else { -1.0 }
        })
    }

    /// All points on the way around a face
    pub(super) fn points_of(&self, outline: &[NetUse]) -> Vec<PointId> {
        let mut out = Vec::new();
        for step in outline {
            let points = &self.edges[step.edge].points;
            let count = points.len() - 1;
            if step.forward {
                out.extend(&points[..count]);
            } else {
                out.extend(points[1..].iter().rev());
            }
        }
        out
    }
}
