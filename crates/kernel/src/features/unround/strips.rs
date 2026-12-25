//! The faces beside the strips that go away

use crate::heal::RemoveError;
use crate::ids::{Table, Triangle};
use crate::plane::Direction;
use crate::surface::Surface;
use crate::topology::{EdgeKind, FaceId};

use super::super::rims::{FaceRim, Rims};
use super::add_once;
use crate::order::by_key;

/// The faces beside one that goes away
#[derive(Clone, Debug)]
pub(in crate::features) enum StripSides {
    /// The two sides of a strip along one edge
    Both([FaceId; 2]),
    /// All faces beside a corner or a strip over several edges. Some of them are beside each point
    Some(Vec<FaceId>),
}

impl StripSides {
    pub(in crate::features) fn faces(&self) -> &[FaceId] {
        match self {
            Self::Both(both) => both,
            Self::Some(all) => all,
        }
    }
}

/// The strips that go away, by the numbers of all faces
pub(in crate::features) struct Strips {
    pub(in crate::features) sides: Table<FaceId, StripSides>,
    /// The radius of each that is a round
    pub(super) radius: Table<FaceId, Option<f64>>,
}

impl Strips {
    /// Fails when only a part of a face or of a round is marked
    pub(in crate::features) fn new(
        rims: &Rims<'_, '_>,
        gone: &Table<Triangle, bool>,
    ) -> Result<Self, RemoveError> {
        let faces = rims.t.faces();
        let leaves: Table<FaceId, bool> = faces
            .iter()
            .map(|f| f.triangles().iter().any(|&t| gone[t]))
            .collect();
        let no_edge = |f: FaceId| {
            let first = faces[f].triangles()[0];
            RemoveError::NoEdge(rims.t.solid().corner(first.side(0)))
        };
        let leaving = || leaves.numbered().filter(|(_, x)| **x).map(|(f, _)| f);
        let is_split = |f: &FaceId| faces[*f].triangles().iter().any(|&t| !gone[t]);
        if let Some(f) = leaving().find(is_split) {
            return Err(no_edge(f));
        }
        // the rest of a round is no wall beside it
        let going: Vec<Surface> = leaving().map(|f| rims.surface(f)).collect();
        let has_rest = |f: &FaceId| {
            let beside = rims.of(*f).iter().filter(|r| !leaves[r.other]);
            beside
                .map(|r| rims.surface(r.other))
                .any(|other| going.iter().any(|s| s.is_band_with(other)))
        };
        if let Some(f) = leaving().find(has_rest) {
            return Err(no_edge(f));
        }
        let mut sides = Table::filled(faces.len(), StripSides::Some(Vec::new()));
        for f in leaving() {
            sides[f] = rims.sides_of(f, &leaves);
        }
        // corners, long strips over several edges, and pieces that nobody knows
        let mut has_grown = true;
        while has_grown {
            has_grown = false;
            for f in leaving() {
                let StripSides::Some(mut own) = sides[f].clone() else {
                    continue;
                };
                let before = own.len();
                for r in rims.of(f).iter().filter(|r| leaves[r.other]) {
                    if r.other != f {
                        sides[r.other]
                            .faces()
                            .iter()
                            .for_each(|&a| add_once(&mut own, a));
                    }
                }
                has_grown |= own.len() > before;
                sides[f] = StripSides::Some(own);
            }
        }
        let radius = leaves
            .numbered()
            .map(|(f, &leaves)| leaves.then(|| rims.round_radius(f)).flatten())
            .collect();
        Ok(Self { sides, radius })
    }
}

impl Rims<'_, '_> {
    /// The faces that stay beside one that leaves
    fn sides_of(&self, f: FaceId, leaves: &Table<FaceId, bool>) -> StripSides {
        let mut beside: Vec<&FaceRim> = self.of(f).iter().filter(|r| !leaves[r.other]).collect();
        // the longest first
        beside.sort_by(|a, b| by_key(&(-self.length(a), a.edge), &(-self.length(b), b.edge)));
        for (i, a) in beside.iter().enumerate() {
            for b in &beside[i + 1..] {
                if self.are_sides(f, a, b) {
                    return StripSides::Both([a.other, b.other]);
                }
            }
        }
        let mut all = Vec::new();
        beside.iter().for_each(|r| add_once(&mut all, r.other));
        StripSides::Some(all)
    }

    /// Whether two rims of a face lie on opposite sides of it, along the edge that it replaced
    fn are_sides(&self, f: FaceId, a: &FaceRim, b: &FaceRim) -> bool {
        if a.other == b.other {
            return false;
        }
        let is_smooth = a.smooth && b.smooth;
        let kinds = [a, b].map(|r| self.edge(r).kind());
        match self.surface(f) {
            // the end of a cylinder goes around it
            Surface::Cylinder { axis, .. } => {
                is_smooth && kinds.iter().all(|k| runs_with(*k, axis.direction))
            }
            Surface::Torus { .. } => is_smooth,
            Surface::Cone { .. } => !kinds.iter().any(|k| matches!(k, EdgeKind::Straight { .. })),
            Surface::Flat { .. } => {
                let [
                    EdgeKind::Straight { along },
                    EdgeKind::Straight { along: other },
                ] = kinds
                else {
                    return false;
                };
                // the ends of a short strip can be longer than its sides, but they never meet
                let is_level = match (self.surface(a.other), self.surface(b.other)) {
                    (Surface::Flat { outward, .. }, Surface::Flat { outward: next, .. }) => {
                        outward.vector().cross(next.vector()).len() < 1e-3
                    }
                    _ => false,
                };
                along.vector().dot(other.vector()).abs() > 0.9999 && !is_level
            }
            Surface::Sphere { .. }
            | Surface::Turned { .. }
            | Surface::Free
            | Surface::Unknown { .. } => false,
        }
    }

    /// The radius of the round that a face is, if it is one
    fn round_radius(&self, f: FaceId) -> Option<f64> {
        match self.surface(f) {
            Surface::Free | Surface::Unknown { .. } => self.rolled_round(f).map(|r| r.radius),
            Surface::Cylinder { radius, .. }
            | Surface::Sphere { radius, .. }
            | Surface::Torus {
                tube_radius: radius,
                ..
            } => Some(radius),
            Surface::Flat { .. } | Surface::Cone { .. } | Surface::Turned { .. } => None,
        }
    }
}

fn runs_with(kind: EdgeKind, way: Direction) -> bool {
    matches!(kind, EdgeKind::Straight { along } if along.vector().dot(way.vector()).abs() > 0.99)
}

impl Surface {
    /// Whether two round faces are pieces of one round. In a file each piece can have a slightly
    /// different fit
    pub(in crate::features) fn is_band_with(self, b: Self) -> bool {
        match (self, b) {
            (
                Self::Cylinder {
                    axis,
                    radius,
                    hollow,
                },
                Self::Cylinder {
                    axis: line,
                    radius: size,
                    hollow: inside,
                },
            ) => {
                let near = 0.02 * radius;
                hollow == inside && (radius - size).abs() <= near && axis.is_near(line, near)
            }
            (
                Self::Sphere {
                    center,
                    radius,
                    hollow,
                },
                Self::Sphere {
                    center: middle,
                    radius: size,
                    hollow: inside,
                },
            ) => {
                let near = 0.02 * radius;
                hollow == inside && (radius - size).abs() <= near && (center - middle).len() <= near
            }
            (
                Self::Torus {
                    axis,
                    ring_radius,
                    tube_radius,
                    hollow,
                },
                Self::Torus {
                    axis: line,
                    ring_radius: ring,
                    tube_radius: tube,
                    hollow: inside,
                },
            ) => {
                let near = 0.02 * tube_radius;
                hollow == inside
                    && (tube_radius - tube).abs() <= near
                    && (ring_radius - ring).abs() <= near
                    && axis.is_near(line, near)
                    && (line.through - axis.through).len() <= near
            }
            _ => false,
        }
    }
}
