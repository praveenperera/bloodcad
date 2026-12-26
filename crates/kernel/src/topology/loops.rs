//! The closed walks around faces

use std::collections::HashSet;
use std::fmt;

use super::edges::{border_sides, next_along};
use super::short::Short;
use super::{EdgeId, Face, FaceId, Found, Grouping, Topology};
use crate::chosen::sorted_once;
use crate::ids::{Side, Table};
use crate::inspect_error::{InspectError, InspectErrorKind::NotFlat};
use crate::path::Loop;
use crate::plane::Plane;
use crate::profile::Profile;
use crate::surface::Surface;
use crate::vector::{ORIGIN, V3};

/// A closed walk around a face, with the face on its left
#[derive(Clone, Debug, PartialEq)]
pub struct FaceLoop {
    of: Grouping,
    /// The first mesh side on it, which no other walk has
    side: Side,
    points: Vec<V3>,
    edges: Vec<EdgeId>,
    length: f64,
    face: FaceId,
}

/// The walks around a flat face
#[derive(Clone, Debug, PartialEq)]
pub struct Outlines {
    /// The one around the outside
    pub outer: FaceLoop,
    /// One around each hole
    pub holes: Vec<FaceLoop>,
}

impl FaceLoop {
    pub(super) fn grouping(&self) -> Grouping {
        self.of
    }

    /// Its first mesh side, which no other walk has
    pub(super) fn side(&self) -> Side {
        self.side
    }

    /// Whether two values are the same walk of equal solids that fall into the same faces
    pub fn is_same(&self, other: &Self) -> bool {
        self.of == other.of && self.side == other.side
    }

    /// The points in order. The first is not repeated
    pub fn points(&self) -> &[V3] {
        &self.points
    }

    /// Length in mm
    pub fn length(&self) -> f64 {
        self.length
    }

    /// The edges that it runs along, in rising order
    pub fn edges(&self) -> &[EdgeId] {
        &self.edges
    }

    /// The face that it goes around
    pub fn face(&self) -> FaceId {
        self.face
    }

    /// The doubled area that it goes around, as a vector on the side that sees it counterclockwise
    pub(crate) fn turned(&self) -> V3 {
        let first = self.points[0];
        let next = self.points.iter().cycle().skip(1);
        self.points
            .iter()
            .zip(next)
            .fold(ORIGIN, |sum, (&p, &q)| sum + (p - first).cross(q - first))
    }
}

/// Its size, since it can have thousands of points
impl fmt::Display for FaceLoop {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "walk of {} mm over {} points",
            Short(self.length),
            self.points.len()
        )
    }
}

/// The borders of all faces, and the number of the edge along each side on them
struct Walks {
    on: Table<Side, bool>,
    edge_of: Table<Side, Option<EdgeId>>,
}

impl Topology<'_> {
    fn walks(&self) -> Walks {
        let mut edge_of = Table::filled(self.solid.corners().len(), None);
        for (id, e) in self.edges.numbered() {
            for &h in e.sides() {
                edge_of[h] = Some(id);
                edge_of[self.solid.pair()[h]] = Some(id);
            }
        }
        Walks {
            on: border_sides(self.solid, &self.face_of),
            edge_of,
        }
    }

    /// Adds the walks around a face to `out`
    fn walk_around(&self, f: &Face, walks: &Walks, out: &mut Vec<FaceLoop>) {
        let s = self.solid;
        let mut seen: HashSet<Side> = HashSet::new();
        for h in f.triangles().iter().flat_map(|t| t.sides()) {
            if !walks.on[h] || seen.contains(&h) {
                continue;
            }
            let mut sides = Vec::new();
            let mut at = h;
            loop {
                sides.push(at);
                at = next_along(s, &walks.on, at);
                if at == h {
                    break;
                }
            }
            let length = sides.iter().fold(0.0, |sum, &h| {
                sum + (s.corner(h.after()) - s.corner(h)).len()
            });
            out.push(FaceLoop {
                of: self.of,
                side: h,
                points: sides.iter().map(|&h| s.corner(h)).collect(),
                edges: sorted_once(sides.iter().filter_map(|&h| walks.edge_of[h]).collect()),
                length,
                face: f.id(),
            });
            seen.extend(sides);
        }
    }

    /// The walks around a face: one around the outside and one around each hole
    ///
    /// The side of a whole cylinder has two that are equal in rank, and a whole sphere has none
    pub fn outlines_of(&self, f: &Face) -> Result<Found<FaceLoop>, InspectError> {
        self.own_face(f)?;
        let mut out = Vec::new();
        self.walk_around(f, &self.walks(), &mut out);
        Ok(out.into_iter().collect())
    }

    /// The walks around all faces. A solid without edges, such as a sphere, has none
    pub fn loops(&self) -> Vec<FaceLoop> {
        let mut out = Vec::new();
        let walks = self.walks();
        for f in &self.faces {
            self.walk_around(f, &walks, &mut out);
        }
        out
    }

    /// The walk around the outside of a flat face, and those around its holes
    pub fn flat_outlines_of(&self, f: &Face) -> Result<Outlines, InspectError> {
        let Surface::Flat { outward, .. } = f.surface() else {
            return Err(NotFlat.at(f.center()));
        };
        let all = self.outlines_of(f)?.all()?;
        let (outer, holes): (Vec<_>, Vec<_>) = all
            .into_iter()
            .partition(|l| l.turned().dot(outward.vector()) > 0.0);
        // one flat patch grows from triangle to triangle, so exactly one walk goes around all of it
        let outer = outer.into_iter().collect::<Found<_>>().one()?;
        Ok(Outlines { outer, holes })
    }

    /// A flat face as a profile in the plane it lies in, to extrude or to change
    ///
    /// The walk along a round edge becomes short straight lines
    pub fn profile_of(&self, f: &Face) -> Result<(Profile, Plane), InspectError> {
        let Outlines { outer, holes } = self.flat_outlines_of(f)?;
        let Surface::Flat { outward, .. } = f.surface() else {
            return Err(NotFlat.at(f.center()));
        };
        let not_flat = |_| NotFlat.at(f.center());
        let plane = Plane::facing(f.center(), outward).map_err(not_flat)?;
        let outline = |l: &FaceLoop| {
            let rim: Vec<_> = l.points.iter().map(|&p| plane.to_local(p)).collect();
            Loop::polygon(&rim).map_err(not_flat)
        };
        let holes = holes.iter().map(outline).collect::<Result<Vec<_>, _>>()?;
        let profile = Profile::with_holes(outline(&outer)?, holes).map_err(not_flat)?;
        Ok((profile, plane))
    }
}
