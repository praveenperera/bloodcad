//! A body with exact round faces, so that a CAD program reads the diameter of a hole
//!
//! The solid is made of flat facets that remember their surface. A face can only be exact when each
//! of its borders is: an edge has to lie on the surfaces of both faces beside it. So this looks for
//! the line, circle, ellipse or hyperbola of every border, moves the corners onto the surfaces, and
//! leaves the facets of a face where that is not possible. The kernel then makes a solid of it, as a
//! program that opens the file does, and only one with the size of the solid counts

mod apart;
mod crossing;
mod curves;
mod net;

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::Arc;

use feruscad_kernel::{
    Color, CornerNumber, Direction, EdgeCurve, EdgeNumber, EdgeUse, FaceGeometry, FaceNumber, Id,
    InspectError, PointId, Solid, Surface, SurfaceAccuracy, Table, Tolerance, Triangle,
    TrimmedBody, TrimmedEdge, TrimmedFace, TrimmedSurface, V3, check_budget, closest_on_triangle,
};

use self::curves::gap_from;
use self::net::{Net, NetId, NetUse, Sheet, SheetSurface, Traced};
use super::flat::groups::{Group, Groups, Join, Patch};
use super::flat::mesh::{FlatMesh, rounded};
use super::flat::{MOST_CORNERS, SLACK};
use super::write::{CurvedFaces, FacetReason, PatchExport, RoundFaces};

/// How far a place may be from an exact surface that it is said to lie on, in mm. A little less than
/// the file allows, as its numbers are rounded
const EXACT: f64 = 5e-8;

/// Maximum independent geometric approximation error allowed for a smooth spline patch before
/// admitting it to exact STEP export, in mm
const MAX_SPLINE_ACCURACY: f64 = 0.025;

/// Maximum facet-to-surface distance allowed for a smooth spline patch before admitting it to
/// exact STEP export, in mm
const MAX_SPLINE_DEPTH: f64 = 0.15;

/// The farthest that a corner goes to get onto its exact surfaces, in depths of the facets. Where a
/// cut goes through flat facets, its corners lie as deep under the surface as the facets do, and a
/// flat cut takes them farther along
const MOST_MOVED: f64 = 20.0;

/// How deep the facets of the solid that is made as proof lie at most, in mm. A little more than the
/// standard tolerance, as a facet of a ball sinks on two ways at once
const PROOF_DEPTH: f64 = 0.02;

/// The area between the exact edges of a face, as a part of the area of its facets, below which the
/// face is only a gap between facets
const LEAST_AREA: f64 = 0.02;

/// How far from a round face something can be wrong because of it, in mm. The place is a corner of
/// what is wrong, and a facet beside it is about as long
const BESIDE: f64 = 2.0;

/// Round faces that are so much farther from a fault than the next one are not to blame for it, in mm
const ALIKE: f64 = 0.05;

/// Attempts with fewer round faces each time
const MOST_ATTEMPTS: usize = 40;

/// A body with exact round faces between shared edges
pub(super) struct ExactBody {
    pub(super) body: TrimmedBody,
    /// The color of each face
    pub(super) colors: Table<FaceNumber, Option<Color>>,
    /// The faces around the outside, and then those around each hollow
    pub(super) shells: Vec<Vec<FaceNumber>>,
    pub(super) curved: CurvedFaces,
    /// Explicit export outcome for each curved patch of the body
    pub(super) outcomes: Vec<PatchExport>,
    /// How far the edges miss the faces beside them at most, in mm
    pub(super) off: f64,
}

/// What became of the round faces of a body
pub(super) enum Rounds {
    Exact(Box<ExactBody>),
    /// No round face can be exact, or none was asked for, so all curved surfaces are facets
    Facets {
        count: usize,
        outcomes: Vec<PatchExport>,
    },
}

/// The pieces of one curved surface and one color that hang together
struct Patches {
    of: Table<Triangle, Option<Patch>>,
    surfaces: Table<Patch, SheetSurface>,
    /// How deep the facets of each piece lie under its surface at most, in mm
    deep: Table<Patch, f64>,
    /// Curved patches already known to export as facets before closure proof (with explicit reasons)
    pre_faceted: Vec<PatchExport>,
}

impl Patches {
    fn of(solid: &Solid, mesh: &FlatMesh) -> Result<Self, InspectError> {
        let mut all = Self {
            of: Table::filled(mesh.count(), None),
            surfaces: Table::new(),
            deep: Table::new(),
            pre_faceted: Vec::new(),
        };
        let mut seen = Table::filled(mesh.count(), false);
        let face_numbers = solid.face_numbers();
        for seed in (0..mesh.count()).map(Triangle::new) {
            if seen[seed] {
                continue;
            }
            let seed_face = face_numbers[seed];
            let Some(seed_geom) = solid.face_geometry(seed_face) else {
                seen[seed] = true;
                continue;
            };
            match seed_geom {
                FaceGeometry::Plain(Surface::Flat { .. } | Surface::Unknown { .. }) => {
                    seen[seed] = true;
                }
                FaceGeometry::Plain(
                    s @ (Surface::Cylinder { .. }
                    | Surface::Cone { .. }
                    | Surface::Sphere { .. }
                    | Surface::Torus { .. }),
                ) => {
                    let s = *s;
                    let sheet_surface = SheetSurface::Plain(s);
                    let number = Patch::new(all.surfaces.len());
                    all.surfaces.push(sheet_surface.clone());
                    seen[seed] = true;
                    all.of[seed] = Some(number);
                    let mut open = vec![seed];
                    let mut deep = 0.0f64;
                    while let Some(t) = open.pop() {
                        deep = deep.max(depth(&sheet_surface, mesh.triangle(t)));
                        for other in t.sides().map(|h| mesh.across(h)) {
                            if seen[other] || mesh.colors[other] != mesh.colors[seed] {
                                continue;
                            }
                            let other_face = face_numbers[other];
                            let same_surface = other_face == seed_face
                                || solid
                                    .surface(other_face)
                                    .is_some_and(|os| s.is_flush_with(os));
                            if same_surface {
                                seen[other] = true;
                                all.of[other] = Some(number);
                                open.push(other);
                            }
                        }
                    }
                    all.deep.push(deep);
                }
                FaceGeometry::Spline(patch) => {
                    // flood-fill across all adjacent modeling faces sharing the same smooth spline
                    // instance (`Arc::ptr_eq`) and outward orientation so split modeling identities
                    // export as one smooth STEP face
                    let mut members = vec![seed];
                    seen[seed] = true;
                    let mut idx = 0;
                    while let Some(&t) = members.get(idx) {
                        idx += 1;
                        for other in t.sides().map(|h| mesh.across(h)) {
                            if seen[other] || mesh.colors[other] != mesh.colors[seed] {
                                continue;
                            }
                            let other_face = face_numbers[other];
                            let same_patch = solid.smooth_patch(other_face).is_some_and(|op| {
                                Arc::ptr_eq(&op.spline, &patch.spline)
                                    && op.outward == patch.outward
                            });
                            if same_patch {
                                seen[other] = true;
                                members.push(other);
                            }
                        }
                    }
                    // enforce independent geometric fit tolerance BEFORE closure proof
                    let max_error = patch.accuracy.max_error();
                    if !max_error.is_finite() || max_error > MAX_SPLINE_ACCURACY {
                        all.pre_faceted.push(PatchExport::Faceted {
                            reason: FacetReason::FitToleranceExceeded { max_error },
                        });
                        continue;
                    }
                    let sheet_surface = SheetSurface::from_patch(patch);
                    let mut deep = 0.0f64;
                    for &t in &members {
                        deep = deep.max(depth(&sheet_surface, mesh.triangle(t)));
                    }
                    if !deep.is_finite() || deep > MAX_SPLINE_DEPTH {
                        all.pre_faceted.push(PatchExport::Faceted {
                            reason: FacetReason::FitToleranceExceeded { max_error: deep },
                        });
                        continue;
                    }
                    let number = Patch::new(all.surfaces.len());
                    all.surfaces.push(sheet_surface);
                    for t in members {
                        all.of[t] = Some(number);
                    }
                    all.deep.push(deep);
                }
                FaceGeometry::Plain(Surface::Free | Surface::Turned { .. }) => {
                    seen[seed] = true;
                    let mut open = vec![seed];
                    while let Some(t) = open.pop() {
                        for other in t.sides().map(|h| mesh.across(h)) {
                            if !seen[other]
                                && face_numbers[other] == seed_face
                                && mesh.colors[other] == mesh.colors[seed]
                            {
                                seen[other] = true;
                                open.push(other);
                            }
                        }
                    }
                    all.pre_faceted.push(PatchExport::Faceted {
                        reason: FacetReason::UnsupportedSurface,
                    });
                }
            }
        }
        Ok(all)
    }

    fn count(&self) -> usize {
        self.surfaces.len() + self.pre_faceted.len()
    }
}

/// How far the middles of a facet are from its surface
fn depth(surface: &SheetSurface, [a, b, c]: [V3; 3]) -> f64 {
    let middles = [
        (a + b) * 0.5,
        (b + c) * 0.5,
        (c + a) * 0.5,
        (a + b + c) * (1.0 / 3.0),
    ];
    let gaps = middles.map(|p| gap_from(&[surface], p));
    gaps.into_iter().fold(0.0, f64::max)
}

/// What an attempt found
enum Attempt {
    Done(ExactBody),
    /// These faces have to come apart, or cannot be exact
    Again(Vec<Group>),
    /// These faces are nothing but the gap between the facets of two round ones, and go to one of them
    Closed(Vec<(Group, Patch)>),
    Failed,
}

impl Rounds {
    /// The body with all round faces that can be exact
    pub(super) fn of(
        solid: &Solid,
        colors: &Table<FaceNumber, Option<Color>>,
        wanted: RoundFaces,
    ) -> Result<Self, InspectError> {
        let mesh = FlatMesh::of(solid, colors);
        let patches = Patches::of(solid, &mesh)?;
        let found = match wanted {
            RoundFaces::Exact => patches.exact(solid, &mesh),
            RoundFaces::Facets => None,
        };
        // a budget that is used up also ends the search, and must not pass for a body without
        // any face that can be exact
        check_budget()?;
        Ok(match found {
            Some(body) => Self::Exact(Box::new(body)),
            None => {
                let reason = match wanted {
                    RoundFaces::Facets => FacetReason::RequestedFacets,
                    RoundFaces::Exact => FacetReason::ClosureFailed,
                };
                let mut outcomes = patches.pre_faceted;
                outcomes.extend(std::iter::repeat_n(
                    PatchExport::Faceted { reason },
                    patches.surfaces.len(),
                ));
                Self::Facets {
                    count: outcomes.len(),
                    outcomes,
                }
            }
        })
    }
}

impl Patches {
    /// The most volume that the facets of the round pieces can miss or add
    ///
    /// For smooth spline patches, the volume allowance uses only the independent verified accuracy
    /// bound plus `PROOF_DEPTH` (never the measured surface-to-mesh distance), so a badly fitted
    /// surface can never widen its own proof tolerance
    fn shrunk(&self, mesh: &FlatMesh) -> f64 {
        let own = self.of.numbered().filter_map(|(t, &patch)| {
            let patch = patch?;
            let area = mesh.normal(t).len() / 2.0;
            let depth = match self.surfaces[patch].accuracy() {
                SurfaceAccuracy::Exact => self.deep[patch],
                SurfaceAccuracy::Approximate { max_error } => max_error,
            };
            // the solid that is made as proof has facets of its own
            Some(area * (depth + PROOF_DEPTH))
        });
        own.sum()
    }

    fn exact(&self, solid: &Solid, mesh: &FlatMesh) -> Option<ExactBody> {
        let mut join: Table<Triangle, Join> =
            self.of.map(|patch| patch.map_or(Join::Face, Join::Round));
        for _ in 0..MOST_ATTEMPTS {
            if !join.iter().any(|j| matches!(j, Join::Round(_))) {
                return None;
            }
            let groups = mesh.grouped(&join);
            match self.attempt(solid, mesh, &join, &groups) {
                Attempt::Done(body) => return Some(body),
                Attempt::Failed => return None,
                Attempt::Closed(gaps) => {
                    for (group, patch) in gaps {
                        for &t in groups.members(group) {
                            join[t] = Join::Round(patch);
                        }
                    }
                }
                Attempt::Again(bad) => {
                    let bad: HashSet<Group> = bad.into_iter().collect();
                    let mut has_changed = false;
                    for (t, group) in groups.of.numbered() {
                        let can_part = match join[t] {
                            Join::Round(_) => true,
                            Join::Alone => false,
                            Join::Face | Join::Piece => groups.members(*group).len() > 1,
                        };
                        if can_part && bad.contains(group) {
                            join[t] = join[t].weaker();
                            has_changed = true;
                        }
                    }
                    if !has_changed {
                        return None;
                    }
                }
            }
        }
        None
    }

    /// The surface of each face
    fn sheets(&self, join: &Table<Triangle, Join>, groups: &Groups) -> Table<Group, Sheet> {
        groups
            .all()
            .map(|group| match join[groups.members(group)[0]] {
                Join::Round(patch) => Sheet {
                    surface: self.surfaces[patch].clone(),
                    is_round: true,
                    deep: self.deep[patch],
                },
                _ => {
                    let plane = groups.plane(group);
                    Sheet {
                        surface: SheetSurface::Plain(Surface::Flat {
                            through: plane.through,
                            // a triangle without a direction is refused before anything asks for it
                            outward: Direction::new(plane.outward).unwrap_or(Direction::Z),
                        }),
                        is_round: false,
                        deep: 0.0,
                    }
                }
            })
            .collect()
    }

    /// The faces without any area between exact edges, and the round piece that each belongs to
    ///
    /// Where two round surfaces touch along a circle, as at the end of a rounded rod, their facets
    /// leave a ring of thin crescents between them. All edges of such a face lie on the circle
    fn gaps(
        &self,
        mesh: &FlatMesh,
        join: &Table<Triangle, Join>,
        groups: &Groups,
        net: &Net,
    ) -> Vec<(Group, Patch)> {
        let patch_of = |g: Group| match join[groups.members(g)[0]] {
            Join::Round(patch) => Some(patch),
            _ => None,
        };
        let is_gap = |g: Group| {
            let outlines = &net.outlines[g];
            let area = |t: Triangle| mesh.normal(t).len() / 2.0;
            let area: f64 = groups.members(g).iter().map(|&t| area(t)).sum();
            // a short tube has no area on this count either, nor has a ball with a slit
            let is_thin = patch_of(g).is_none_or(|patch| {
                let around = outlines
                    .iter()
                    .flatten()
                    .map(|u| net.edges[u.edge].sweep.long);
                outlines.len() == 1 && area <= MOST_MOVED * self.deep[patch] * around.sum::<f64>()
            });
            is_thin && !outlines.is_empty() && net.spanned(outlines).len() <= LEAST_AREA * area
        };
        let is_gap: Table<Group, bool> = groups.all().map(is_gap).collect();
        let mut beside: HashMap<Group, (f64, Patch)> = HashMap::new();
        for (g, outlines) in net.outlines.numbered().filter(|(g, _)| !is_gap[*g]) {
            let Some(patch) = patch_of(g) else { continue };
            for u in outlines.iter().flatten() {
                let edge = &net.edges[u.edge];
                let Some(&gap) = edge.beside.iter().find(|&&other| other != g) else {
                    continue;
                };
                if is_gap[gap] {
                    // a true crescent gap lies close to the absorbing surface; a multi-turn curved
                    // ribbon whose vector area cancels around an axis does not
                    let limit = if patch_of(gap).is_some() {
                        2.0 * self.deep[patch] + 1e-4
                    } else {
                        MOST_MOVED * self.deep[patch] + 1e-4
                    };
                    let fits_surface = groups.members(gap).iter().all(|&t| {
                        mesh.triangle(t)
                            .into_iter()
                            .all(|p| self.surfaces[patch].distance(p) <= limit)
                    });
                    if !fits_surface {
                        continue;
                    }
                    let best = beside.entry(gap).or_insert((0.0, patch));
                    if edge.sweep.long > best.0 {
                        *best = (edge.sweep.long, patch);
                    }
                }
            }
        }
        let found = groups.all().filter_map(|g| Some((g, beside.get(&g)?.1)));
        found.collect()
    }

    /// The flat faces among some that are not wider than the facets beside them are deep, and the
    /// round piece that each may belong to
    fn narrow(
        &self,
        mesh: &FlatMesh,
        join: &Table<Triangle, Join>,
        groups: &Groups,
        among: &[Group],
    ) -> Vec<(Group, Patch)> {
        let among: HashSet<Group> = among.iter().copied().collect();
        let mut found = Vec::new();
        for g in groups.all().filter(|g| among.contains(g)) {
            if matches!(join[groups.members(g)[0]], Join::Round(_)) {
                continue;
            }
            let mut beside: BTreeMap<Patch, f64> = BTreeMap::new();
            let (mut area, mut around, mut round) = (0.0, 0.0, 0.0);
            for &t in groups.members(g) {
                area += mesh.normal(t).len() / 2.0;
                for h in t.sides() {
                    let other = mesh.across(h);
                    if groups.of[other] == g {
                        continue;
                    }
                    let long = mesh.points[mesh.from(h)].distance_to(mesh.points[mesh.to(h)]);
                    around += long;
                    if let Join::Round(patch) = join[other] {
                        round += long;
                        *beside.entry(patch).or_default() += long;
                    }
                }
            }
            let deep = beside.keys().map(|&p| self.deep[p]).fold(0.0, f64::max);
            let longest = beside.into_iter().max_by(|a, b| a.1.total_cmp(&b.1));
            if let Some((patch, _)) = longest
                && area <= deep * around
                && round > 0.5 * around
            {
                found.push((g, patch));
            }
        }
        found
    }

    fn attempt(
        &self,
        solid: &Solid,
        mesh: &FlatMesh,
        join: &Table<Triangle, Join>,
        groups: &Groups,
    ) -> Attempt {
        let sheets = self.sheets(join, groups);
        let net = match mesh.traced(groups, &sheets) {
            Traced::Done(net) => net,
            Traced::Unfit(bad) => {
                // a gap between facets can keep the faces around it from meeting, so it goes first
                let gaps = self.narrow(mesh, join, groups, &bad);
                if !gaps.is_empty() {
                    return Attempt::Closed(gaps);
                }
                let round: Vec<Group> = bad.into_iter().filter(|&g| sheets[g].is_round).collect();
                return Attempt::Again(round);
            }
        };
        let gaps = self.gaps(mesh, join, groups, &net);
        if !gaps.is_empty() {
            return Attempt::Closed(gaps);
        }
        // the triangles go along with the corners, so that the proof of a flat face sees the whole face
        let moved = mesh.with_places(net.places.map(|&p| rounded(p)));
        let areas = groups.areas(&moved);
        let mut bad: Vec<Group> = Vec::new();
        let mut flawed: Vec<Group> = Vec::new();
        let mut faces: Table<Group, TrimmedFace> = Table::with_capacity(groups.len());
        for group in groups.all() {
            let outlines = &net.outlines[group];
            let is_whole = !meets_itself(&net, outlines)
                && outlines.iter().map(Vec::len).sum::<usize>() <= MOST_CORNERS;
            if !is_whole {
                bad.push(group);
            }
            let mut order: Vec<&Vec<NetUse>> = outlines.iter().collect();
            let mut surface = sheets[group].surface.to_trimmed();
            // a flat face that meets itself comes in pieces, which the round ones beside it survive
            if is_whole && !sheets[group].is_round {
                let walks: Vec<Vec<PointId>> = outlines.iter().map(|o| net.points_of(o)).collect();
                match moved.proven(&walks, groups, group, areas[group]) {
                    Ok(piece) => {
                        order.swap(0, piece.outer);
                        let Ok(outward) = Direction::new(piece.outward) else {
                            return Attempt::Failed;
                        };
                        surface = TrimmedSurface::Plain(Surface::Flat {
                            through: moved.anchor_place(piece.at),
                            outward,
                        });
                    }
                    // the same face is fine between facets, so an exact face beside it is too close
                    // to something, as where a hole touches another one
                    Err(place) => {
                        flawed.push(group);
                        let near = blamed(&moved, groups, &sheets, place);
                        let near = near.filter(|(far, _)| *far <= BESIDE);
                        bad.extend(near.map_or(vec![group], |(_, near)| near));
                    }
                }
            }
            let outlines = order
                .into_iter()
                .map(|o| o.iter().map(NetUse::edge_use).collect());
            faces.push(TrimmedFace {
                surface,
                outlines: outlines.collect(),
                is_open_side: false,
            });
        }
        let gaps = self.narrow(mesh, join, groups, &flawed);
        if !gaps.is_empty() {
            return Attempt::Closed(gaps);
        }
        if !bad.is_empty() {
            return Attempt::Again(bad);
        }
        let body = trimmed(&moved, &net, &faces);
        // only an arc can go past the facets that it stands for
        let met = apart::meeting(&body)
            .into_iter()
            .map(|e| &net.edges[NetId::new(e.row())]);
        let arcs = met.filter(|e| e.curve != EdgeCurve::Line);
        let round = arcs.flat_map(|e| e.beside);
        let round: Vec<Group> = round.filter(|&g| sheets[g].is_round).collect();
        if !round.is_empty() {
            return Attempt::Again(round);
        }
        let off = match proven(solid, &body, self.shrunk(mesh)) {
            Ok(off) => off,
            Err(place) => {
                let near = place.and_then(|p| blamed(&moved, groups, &sheets, p));
                return near.map_or(Attempt::Failed, |(_, near)| Attempt::Again(near));
            }
        };
        let Ok(shells) = moved.grouped_shells(groups) else {
            return Attempt::Failed;
        };
        let mut kept_patches: BTreeSet<Patch> = BTreeSet::new();
        let mut outcomes = Vec::with_capacity(self.count());
        let mut exact = 0usize;
        for g in groups.all() {
            if !sheets[g].is_round {
                continue;
            }
            exact += 1;
            if let Join::Round(patch) = join[groups.members(g)[0]] {
                kept_patches.insert(patch);
            }
            outcomes.push(match &sheets[g].surface {
                SheetSurface::Plain(_) => PatchExport::Analytic,
                SheetSurface::Spline { accuracy, .. } => PatchExport::Smooth {
                    max_error: accuracy.max_error(),
                },
            });
        }
        let dropped = self.surfaces.len().saturating_sub(kept_patches.len());
        outcomes.extend(std::iter::repeat_n(
            PatchExport::Faceted {
                reason: FacetReason::ClosureFailed,
            },
            dropped,
        ));
        outcomes.extend(self.pre_faceted.iter().copied());
        Attempt::Done(ExactBody {
            body,
            colors: groups.all().map(|g| groups.color(g)).collect(),
            shells: shells
                .into_iter()
                .map(|all| all.into_iter().map(|g| FaceNumber::new(g.row())).collect())
                .collect(),
            curved: CurvedFaces {
                exact,
                facets: self.count().saturating_sub(exact),
            },
            outcomes,
            off,
        })
    }
}

/// Whether a face comes through a corner more than once, which some programs read wrong
fn meets_itself(net: &Net, outlines: &[Vec<NetUse>]) -> bool {
    let mut seen = HashSet::new();
    let starts = outlines
        .iter()
        .flatten()
        .map(|u| net.edges[u.edge].start(u.forward));
    starts.into_iter().any(|p| !seen.insert(p))
}

/// The round faces next to a place where a body is wrong, and how far they are from it. None without
/// any round face
fn blamed(
    moved: &FlatMesh,
    groups: &Groups,
    sheets: &Table<Group, Sheet>,
    place: V3,
) -> Option<(f64, Vec<Group>)> {
    let far = |g: Group| {
        let own = groups.members(g).iter();
        let far = own.map(|&t| closest_on_triangle(place, moved.triangle(t)).distance_to(place));
        (far.fold(f64::INFINITY, f64::min), g)
    };
    let round = groups.all().filter(|&g| sheets[g].is_round);
    let all: Vec<(f64, Group)> = round.map(far).collect();
    let least = all.iter().map(|a| a.0).fold(f64::INFINITY, f64::min);
    let near = all.iter().filter(|a| a.0 <= least + ALIKE);
    (!all.is_empty()).then(|| (least, near.map(|a| a.1).collect()))
}

/// The body as the kernel takes it
fn trimmed(moved: &FlatMesh, net: &Net, faces: &Table<Group, TrimmedFace>) -> TrimmedBody {
    let mut corner_of: Table<PointId, Option<CornerNumber>> =
        Table::filled(moved.points.len(), None);
    let mut corners = Table::new();
    let mut corner =
        |p: PointId| *corner_of[p].get_or_insert_with(|| corners.push(moved.points[p]));
    let edges: Table<EdgeNumber, TrimmedEdge> = net
        .edges
        .iter()
        .map(|e| TrimmedEdge {
            from: corner(e.from()),
            to: corner(e.to()),
            curve: e.curve.clone(),
            reversed: false,
        })
        .collect();
    TrimmedBody {
        corners,
        edges,
        faces: faces.iter().cloned().collect(),
    }
}

/// How far the edges of a body miss its faces, if the kernel makes a solid of the same size of it. An
/// error has the place that shows what is wrong, where one is known
fn proven(solid: &Solid, body: &TrimmedBody, shrunk: f64) -> Result<f64, Option<V3>> {
    let off = body.off(Tolerance::STANDARD).map_err(|e| e.place)?;
    if off > SLACK {
        return Err(worst_off_place(body));
    }
    let made = body.to_solid(Tolerance::STANDARD).map_err(|e| e.place)?;
    let within = 1.5 * shrunk + 1e-6 * solid.volume();
    let is_same = (made.volume() - solid.volume()).abs() <= within
        && made.shell_count() == solid.shell_count()
        && made.euler() == solid.euler();
    if is_same { Ok(off) } else { Err(None) }
}

/// The point on an edge that lies farthest from an incident face, to blame only that face on error
fn worst_off_place(body: &TrimmedBody) -> Option<V3> {
    let mut worst = (0.0f64, None);
    for face in body.faces.iter() {
        let query = match &face.surface {
            TrimmedSurface::Plain(_) => None,
            TrimmedSurface::Spline { spline, outward } => Some(spline.query(*outward)),
        };
        for u in face.outlines.iter().flatten() {
            let Ok(pts) = body.edges[u.edge].places(&body.corners, Tolerance::STANDARD) else {
                continue;
            };
            for p in pts {
                let far = match (&face.surface, &query) {
                    (TrimmedSurface::Plain(s), _) => {
                        s.round_gap(p).map_or(f64::INFINITY, |g| g.off.abs())
                    }
                    (_, Some(q)) => q.distance(p),
                    _ => f64::INFINITY,
                };
                if far > worst.0 {
                    worst = (far, Some(p));
                }
            }
        }
    }
    worst.1
}

impl NetUse {
    fn edge_use(&self) -> EdgeUse {
        EdgeUse {
            edge: EdgeNumber::new(self.edge.row()),
            forward: self.forward,
        }
    }
}
