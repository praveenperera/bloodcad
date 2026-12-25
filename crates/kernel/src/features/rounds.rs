//! Rounded edges, alone and in chains

use std::collections::HashMap;
use std::f64::consts::PI;

use crate::faces::root_of;
use crate::ids::Table;
use crate::plane::{Axis, Direction};
use crate::surface::Surface;
use crate::topology::{EdgeKind, FaceId, angle_between};
use crate::vector::{ORIGIN, V3, v3};

use super::rolled::RolledRound;
use super::{FeatureKind, Find, Search, WHOLE};

/// Faces that turn by less than this many degrees have no edge between them to round
pub(super) const LEAST_TURN: f64 = 8.0;

/// The radius of a rounded edge, and whether it fills a corner
#[derive(Clone, Copy, Debug)]
struct EdgeSize {
    radius: f64,
    inner: bool,
}

/// What a face can be in a chain of rounds
#[derive(Clone, Copy, Debug)]
enum Piece {
    /// Nothing that belongs to a round
    None,
    /// A piece of a ball, which joins the rounds at a corner
    Corner(EdgeSize),
    /// A part of a round surface that is no rounded edge by itself
    Unfit(EdgeSize),
    /// A round surface, with the angle across it in degrees
    Exact { size: EdgeSize, cover: f64 },
    /// A free face that a ball of one size rolls along
    Rolled(RolledRound),
}

impl Piece {
    fn size(&self) -> Option<EdgeSize> {
        match *self {
            Self::None => None,
            Self::Corner(size) | Self::Unfit(size) | Self::Exact { size, .. } => Some(size),
            Self::Rolled(r) => Some(EdgeSize {
                radius: r.radius,
                inner: r.inner,
            }),
        }
    }

    /// Whether it is a rounded edge by itself
    fn fits(&self) -> bool {
        match self {
            Self::Exact { .. } => true,
            Self::Rolled(r) => is_edge(r.degrees),
            Self::None | Self::Corner(_) | Self::Unfit(_) => false,
        }
    }

    fn rolled(&self) -> Option<&RolledRound> {
        match self {
            Self::Rolled(r) => Some(r),
            _ => None,
        }
    }
}

/// Whether a round that turns so far can be a rounded edge
fn is_edge(degrees: f64) -> bool {
    (LEAST_TURN..=WHOLE).contains(&degrees)
}

impl Surface {
    /// The way from the middle of a rounded edge to a point on it, seen along the edge
    fn edge_way(self, p: V3) -> Option<V3> {
        match self {
            Self::Cylinder { axis, .. } => Some(axis.view(p).way),
            Self::Torus {
                axis, ring_radius, ..
            } => {
                let at = axis.view(p);
                Some(v3(at.out - ring_radius, at.along, 0.0).unit())
            }
            _ => None,
        }
    }
}

impl Search<'_, '_> {
    /// The way to the middle of a rounded edge, seen along the edge
    fn edge_middle(&self, f: FaceId) -> V3 {
        let (s, face) = (self.t().solid(), self.rims.face(f));
        let mut sum = ORIGIN;
        for &t in face.triangles() {
            let [a, b, c] = s.triangle(t);
            if let Some(way) = face.surface().edge_way((a + b + c) * (1.0 / 3.0)) {
                sum = sum + way * s.normal(t).len();
            }
        }
        sum.unit()
    }

    /// The angle between the two places where a face runs smoothly into others, in degrees
    ///
    /// 0 when nobody knows the surface of any neighbor. An arc between two free curves, as at the
    /// root of a gear tooth, is a part of that curve and no rounded edge. The same holds between
    /// two arcs that bend the other way
    fn edge_sides(&self, f: FaceId) -> f64 {
        let surface = self.rims.surface(f);
        let mut ways: Vec<V3> = Vec::new();
        let (mut known, mut bent) = (false, 0);
        for r in self.rims.of(f).iter().filter(|r| r.smooth) {
            let e = self.rims.edge(r);
            let path = e.points();
            let other = self.rims.surface(r.other);
            // an end of a cylinder goes around it, and is no side. In a file the side along a wall
            // can turn a little at its ends, where a facet of the next piece counts as one of this.
            // Beside a free face that can be any piece of a curve
            if let Surface::Cylinder { axis, .. } = surface {
                let run = path[path.len() - 1] - path[0];
                let is_along = run.dot(axis.direction.vector()).abs() >= 0.99 * e.length();
                let is_straight = matches!(e.kind(), EdgeKind::Straight { .. });
                if !is_along || other.is_free() && !is_straight {
                    continue;
                }
            }
            ways.extend(surface.edge_way(path[path.len() / 2]));
            known |= !other.is_free();
            if let Surface::Cylinder { hollow, radius, .. } = other
                && let Surface::Cylinder {
                    hollow: own,
                    radius: size,
                    ..
                } = surface
                && hollow != own
                && radius < size
            {
                bent += 1;
            }
        }
        if !known || bent >= 2 {
            return 0.0;
        }
        let mut most = 0.0_f64;
        for (i, &a) in ways.iter().enumerate() {
            for &b in &ways[i + 1..] {
                most = most.max(angle_between(a, b));
            }
        }
        most * 180.0 / PI
    }

    fn piece_of(&self, f: FaceId) -> Piece {
        let surface = self.rims.surface(f);
        let (size, cover) = match surface {
            Surface::Free | Surface::Unknown { .. } => {
                if !self.is_free(f) {
                    return Piece::None;
                }
                let rolled = self.rims.rolled_round(f);
                return rolled.map_or(Piece::None, Piece::Rolled);
            }
            Surface::Flat { .. } | Surface::Cone { .. } | Surface::Turned { .. } => {
                return Piece::None;
            }
            Surface::Sphere { radius, hollow, .. } => {
                return Piece::Corner(EdgeSize {
                    radius,
                    inner: hollow,
                });
            }
            Surface::Cylinder {
                axis,
                radius,
                hollow,
            } => {
                let size = EdgeSize {
                    radius,
                    inner: hollow,
                };
                (size, self.t().covered_around(&[f], axis))
            }
            Surface::Torus {
                axis,
                ring_radius,
                tube_radius,
                hollow,
            } => {
                let size = EdgeSize {
                    radius: tube_radius,
                    inner: hollow,
                };
                (size, self.t().covered_across(f, axis, ring_radius))
            }
        };
        // two faces that lie almost in line have no edge between them to round
        if self.is_free(f) && is_edge(cover) && self.edge_sides(f) >= 0.6 * cover {
            Piece::Exact { size, cover }
        } else {
            Piece::Unfit(size)
        }
    }

    pub(super) fn add_rounds(&mut self) {
        let ids = self.t().faces().ids();
        let pieces: Table<FaceId, Piece> = ids.clone().map(|f| self.piece_of(f)).collect();
        let parent = self.chained(&pieces);
        let mut chains: HashMap<FaceId, Vec<FaceId>> = HashMap::new();
        let mut order: Vec<FaceId> = Vec::new();
        for f in ids {
            let root = root_of(&parent, f);
            let is_corner = matches!(pieces[f], Piece::Corner(_)) && root != f;
            if !pieces[f].fits() && !is_corner && !pieces[root].fits() {
                continue;
            }
            let chain = chains.entry(root).or_default();
            if chain.is_empty() {
                order.push(root);
            }
            chain.push(f);
        }
        for chain in order.iter().filter_map(|root| chains.remove(root)) {
            if !chain.iter().any(|&f| pieces[f].fits()) {
                continue;
            }
            // a spot that is wider than long can be a piece of anything
            let rolled: Vec<&RolledRound> =
                chain.iter().filter_map(|&f| pieces[f].rolled()).collect();
            if rolled.len() == chain.len() {
                let (long, wide) = rolled.iter().fold((0.0, 0.0_f64), |(long, wide), r| {
                    (long + r.length, wide.max(r.radius * r.degrees * PI / 180.0))
                });
                if long < wide {
                    continue;
                }
            }
            self.add_round(chain, &pieces);
        }
    }

    /// Joins rounds that go on from each other with one radius
    fn chained(&self, pieces: &Table<FaceId, Piece>) -> Table<FaceId, FaceId> {
        let mut parent: Table<FaceId, FaceId> = pieces.ids().collect();
        for (f, piece) in pieces.numbered().filter(|(_, piece)| piece.fits()) {
            for r in self.rims.of(f) {
                if !r.smooth && !self.is_mitered(f, r.other) {
                    continue;
                }
                let next = &pieces[r.other];
                let (Some(one), Some(two)) = (piece.size(), next.size()) else {
                    continue;
                };
                let is_rolled = piece.rolled().is_some() || next.rolled().is_some();
                let slack = if is_rolled {
                    0.02 * one.radius
                } else {
                    1e-3 + 1e-3 * one.radius
                };
                let is_other = one.inner != two.inner || (one.radius - two.radius).abs() > slack;
                if is_other || !self.is_free(r.other) {
                    continue;
                }
                // a corner between rounded edges is a piece of a ball
                if !next.fits() && !matches!(next, Piece::Corner(_)) {
                    continue;
                }
                let (from, to) = (root_of(&parent, r.other), root_of(&parent, f));
                parent[from] = to;
            }
        }
        parent
    }

    /// Whether two rounds meet in a sharp line but run along the same face, as at the corners of a
    /// square post on a plate
    fn is_mitered(&self, a: FaceId, b: FaceId) -> bool {
        let smooth = |f: FaceId| self.rims.of(f).iter().filter(|r| r.smooth);
        smooth(a).any(|r| smooth(b).any(|q| q.other == r.other))
    }

    fn add_round(&mut self, chain: Vec<FaceId>, pieces: &Table<FaceId, Piece>) {
        let mut length = 0.0;
        let mut best: Option<FaceId> = None;
        let area = |f: FaceId| self.rims.face(f).area();
        for &f in &chain {
            length += match &pieces[f] {
                Piece::Rolled(r) => r.length,
                Piece::Exact { size, cover } => area(f) / (size.radius * cover * PI / 180.0),
                Piece::None | Piece::Corner(_) | Piece::Unfit(_) => continue,
            };
            if best.is_none_or(|b| area(f) > 1.001 * area(b)) {
                best = Some(f);
            }
        }
        let Some(f) = best else { return };
        let (size, at, axis) = match &pieces[f] {
            Piece::Rolled(r) => (pieces[f].size(), r.at, r.axis),
            piece => {
                let (at, axis) = self.round_place(f);
                (piece.size(), at, axis)
            }
        };
        let Some(EdgeSize { radius, inner }) = size else {
            return;
        };
        self.add(Find {
            kind: FeatureKind::Round {
                radius,
                inner,
                length,
            },
            at,
            axis: axis.filter(|_| chain.len() == 1),
            faces: chain,
        });
    }

    /// A place in the middle of a round surface, and the way that it runs or turns around
    fn round_place(&self, f: FaceId) -> (V3, Option<Direction>) {
        let way = self.edge_middle(f);
        let face = self.rims.face(f);
        match face.surface() {
            Surface::Cylinder { axis, radius, .. } => {
                let along = self.t().reach_along(&[f], axis).middle();
                let at = axis.at(along) + way * radius;
                (at, Some(axis.direction.upward()))
            }
            Surface::Torus {
                axis,
                ring_radius,
                tube_radius,
                ..
            } => {
                let out = middle_way(axis, face.center(), ring_radius);
                let at = axis.through
                    + out * (ring_radius + tube_radius * way.x)
                    + axis.direction.vector() * (tube_radius * way.y);
                (at, Some(axis.direction.upward()))
            }
            _ => (face.center(), None),
        }
    }
}

/// The way from an axis to the middle of something around it. That of a whole ring is on its axis,
/// which leads nowhere, so then it is any way
pub(super) fn middle_way(axis: Axis, center: V3, radius: f64) -> V3 {
    let seen = axis.view(center);
    if seen.out > 0.01 * radius {
        seen.way
    } else {
        axis.direction.sides().0
    }
}
