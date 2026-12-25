//! The proof that some triangles are one flat face with clear borders

use std::collections::HashSet;

use feruscad_kernel::{Direction, PointId, Triangle, V2, V3, v2, v3};

use super::groups::{Group, Groups};
use super::mesh::{FlatMesh, rounded};
use super::sides::touching;
use super::{Anchor, FLAT, Flat, FlatFace, SLACK, Walk, decimals_for};

/// The most corners of a face. Open CASCADE compares each side of a face with every other one, which
/// takes it over a minute for 5,000 and over a quarter of an hour for a grille with 50,000. Such a
/// face comes in pieces instead
pub(in crate::step) const MOST_CORNERS: usize = 1_000;

/// Two directions in a plane, at right angles to each other and the plane
pub(in crate::step) fn axes(n: V3) -> (V3, V3) {
    let far = if n.x.abs() <= n.y.abs() && n.x.abs() <= n.z.abs() {
        Direction::X
    } else if n.y.abs() <= n.z.abs() {
        Direction::Y
    } else {
        Direction::Z
    };
    let x = far.vector().cross(n).unit();
    (x, n.cross(x))
}

fn rounded_to(v: V3, decimals: usize) -> V3 {
    let k = (0..decimals).fold(1.0, |k, _| k * 10.0);
    let round = |x: f64| (x * k).round() / k;
    v3(round(v.x), round(v.y), round(v.z))
}

/// A point where a face meets itself, or one of a face with too many corners. Open CASCADE cuts the
/// sides near a point that is there twice, and sometimes breaks the face with that
fn unfit(walks: &[Walk]) -> Option<PointId> {
    let mut seen = HashSet::new();
    walks
        .iter()
        .flatten()
        .copied()
        .find(|&p| !seen.insert(p) || seen.len() > MOST_CORNERS)
}

/// Whether a point lies inside a closed line, by the even-odd test
fn encloses(points: &[V2], p: V2) -> bool {
    let ends = points.iter().cycle().skip(1);
    let crossed = points.iter().zip(ends).filter(|(a, b)| {
        (a.y > p.y) != (b.y > p.y) && p.x < a.x + (b.x - a.x) * (p.y - a.y) / (b.y - a.y)
    });
    crossed.count() % 2 == 1
}

/// A walk in the plane of its face
struct FlatWalk {
    corners: Vec<V2>,
    twice: f64,
    length: f64,
    /// How far the corners are from the origin at most
    reach: f64,
}

impl FlatWalk {
    fn new(corners: Vec<V2>) -> Self {
        let mut walk = Self {
            corners: Vec::new(),
            twice: 0.0,
            length: 0.0,
            reach: 0.0,
        };
        for (p, next) in corners.iter().zip(corners.iter().cycle().skip(1)) {
            walk.twice += p.cross(*next);
            walk.length += p.distance_to(*next);
            walk.reach = walk.reach.max(p.len());
        }
        walk.corners = corners;
        walk
    }
}

/// A proven piece of a plane
pub(in crate::step) struct Piece {
    pub(in crate::step) at: Anchor,
    pub(in crate::step) outward: V3,
    pub(in crate::step) decimals: usize,
    /// Which of its walks goes around the outside
    pub(in crate::step) outer: usize,
    /// How far its triangles are off
    pub(in crate::step) off: f64,
}

impl FlatMesh {
    /// A face out of its triangles and the walks around them, with how far it is off. Or a place
    /// where it is no clear piece of a plane
    pub(super) fn face(
        &self,
        walks: &[Walk],
        groups: &Groups,
        group: Group,
        area: f64,
    ) -> Result<(FlatFace, f64), V3> {
        if let Some(p) = unfit(walks) {
            return Err(self.points[p]);
        }
        let piece = self.proven(walks, groups, group, area)?;
        let holes = walks.iter().enumerate().filter(|&(i, _)| i != piece.outer);
        let face = FlatFace {
            at: piece.at,
            outward: piece.outward,
            decimals: piece.decimals,
            outline: walks[piece.outer].clone(),
            holes: holes.map(|(_, w)| w.clone()).collect(),
            color: groups.color(group),
        };
        Ok((face, piece.off))
    }

    /// Proves that the walks go around one piece of the plane of a face, or gives a place where they
    /// do not
    pub(in crate::step) fn proven(
        &self,
        walks: &[Walk],
        groups: &Groups,
        group: Group,
        area: f64,
    ) -> Result<Piece, V3> {
        let plane = groups.plane(group);
        let Some(&start) = walks.first().and_then(|w| w.first()) else {
            return Err(plane.through);
        };
        let (x, y) = axes(plane.outward);
        let o = self.points[start];
        let mut flat: Vec<FlatWalk> = Vec::with_capacity(walks.len());
        let mut outer = None;
        for (i, walk) in walks.iter().enumerate() {
            let first = walk.first().map_or(o, |&p| self.points[p]);
            if walk.len() < 3 {
                return Err(first);
            }
            let place = |&p: &PointId| {
                let d = self.points[p] - o;
                v2(d.dot(x), d.dot(y))
            };
            let own = FlatWalk::new(walk.iter().map(place).collect());
            // one piece of a plane has one outside
            if own.twice > 0.0 && outer.replace(i).is_some() {
                return Err(first);
            }
            flat.push(own);
        }
        let outer = outer.ok_or(o)?;
        let sum = flat.iter().fold(0.0, |sum, w| sum + w.twice / 2.0);
        let around = flat.iter().fold(0.0, |sum, w| sum + w.length);
        let is_covered = (sum - area).abs() <= 1e-9 * area + FLAT * around;
        if !is_covered {
            return Err(o);
        }
        for (i, walk) in flat.iter().enumerate() {
            if i != outer && !encloses(&flat[outer].corners, walk.corners[0]) {
                return Err(self.points[walks[i][0]]);
            }
        }
        let places = flat.iter().map(|w| w.corners.as_slice());
        if let Some(p) = touching(walks.iter().zip(places)) {
            return Err(self.points[p]);
        }
        let reach = flat.iter().fold(0.0_f64, |most, w| most.max(w.reach));
        let decimals = decimals_for(reach);
        let outward = rounded_to(plane.outward, decimals);
        let (at, away) = self.anchor(groups.members(group), walks[outer][0], plane, outward);
        // rounding the plane may add a little to what the triangles were allowed
        if away > SLACK {
            return Err(self.points[walks[outer][0]]);
        }
        Ok(Piece {
            at,
            outward,
            decimals,
            outer,
            off: away,
        })
    }

    /// The point that the plane goes through in the file, and how far the triangles are off then
    fn anchor(
        &self,
        members: &[Triangle],
        corner: PointId,
        plane: Flat,
        outward: V3,
    ) -> (Anchor, f64) {
        let outward = outward.unit();
        // points inside of a face count too. The file leaves them out, so nothing else tells how
        // far they were from it
        let off = |through| {
            let written = Flat { through, outward };
            let leaves = members.iter().map(|&t| self.leaves(t, written));
            leaves.fold(0.0, f64::max)
        };
        let foot = self.points[corner];
        let away = off(foot);
        if away > FLAT / 20.0 {
            let place = rounded(foot - plane.outward * (foot - plane.through).dot(plane.outward));
            let better = off(place);
            if better < away {
                return (Anchor::Place(place), better);
            }
        }
        (Anchor::Corner(corner), away)
    }
}
