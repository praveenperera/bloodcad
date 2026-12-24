//! Prisms over triangles in one plane, to look for material that two ends of a slab share

use crate::error::{ShapeError, ShapeErrorKind::Nothing};
use crate::faces::{Faces, root_of};
use crate::ids::{PointId, Side, Table, Triangle};
use crate::solid::Solid;
use crate::vector::V3;

/// For each corner of a chosen triangle one that stands for all chosen corners around the same point
///
/// Where other triangles part them, there are several for one point. So a wall there does not touch
/// itself in an edge
pub(super) struct Fans(Table<Side, Side>);

impl Fans {
    pub(super) fn of(s: &Solid, chosen: &Table<Triangle, bool>) -> Self {
        let mut fan: Table<Side, Side> = s.corners().ids().collect();
        for (h, &beside) in s.pair().numbered() {
            if !chosen[h.triangle()] || !chosen[beside.triangle()] {
                continue;
            }
            for (a, c) in [(h, beside.after()), (h.after(), beside)] {
                let (x, y) = (root_of(&fan, a), root_of(&fan, c));
                fan[x.max(y)] = x.min(y);
            }
        }
        Self(fan)
    }

    pub(super) fn root(&self, h: Side) -> Side {
        root_of(&self.0, h)
    }
}

impl Solid {
    /// A prism over some triangles in one plane, between two places for each point. The way from
    /// `start` to `end` is the one that the triangles look
    ///
    /// Both ends have the numbers of the triangles, and each strip of the walls has that of the
    /// triangle beside it
    pub(super) fn prism_over(
        &self,
        chosen: &Table<Triangle, bool>,
        start: impl Fn(V3) -> V3,
        end: impl Fn(V3) -> V3,
    ) -> Result<Self, ShapeError> {
        let own = self.faces();
        let fans = Fans::of(self, chosen);
        let mut points: Table<PointId, V3> = Table::new();
        let mut triangles = Vec::new();
        let mut of = Table::new();
        let mut place: Table<Side, Option<[PointId; 2]>> =
            Table::filled(self.corners().len(), None);
        for t in chosen.marked() {
            let [a, b, c] = t.sides().map(|h| {
                *place[fans.root(h)].get_or_insert_with(|| {
                    let p = self.corner(h);
                    [start(p), end(p)].map(|p| points.push(p))
                })
            });
            triangles.extend([[a[1], b[1], c[1]], [a[0], c[0], b[0]]]);
            of.extend([own.of[t]; 2]);
            for (h, [a, b]) in t.sides().into_iter().zip([[a, b], [b, c], [c, a]]) {
                let beside = self.pair()[h].triangle();
                if !chosen[beside] {
                    triangles.extend([[a[0], b[0], b[1]], [a[0], b[1], a[1]]]);
                    of.extend([own.of[beside]; 2]);
                }
            }
        }
        let faces = Faces {
            of,
            surfaces: own.surfaces.clone(),
            names: Vec::new(),
            sides: None,
            blur: own.blur.clone(),
        };
        Self::from_triangles(points, triangles, Some(faces))
    }
}

/// What a Boolean leaves, if anything. That nothing is left is an answer, and any other refusal is
/// not
pub(super) fn left(made: Result<Solid, ShapeError>) -> Result<Option<Solid>, ShapeError> {
    match made {
        Err(e) if e.kind == Nothing => Ok(None),
        Err(e) => Err(e),
        Ok(s) => s.proven_made().map(Some),
    }
}
