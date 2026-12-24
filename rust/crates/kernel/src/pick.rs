//! Edges and faces chosen by places on them

use std::collections::HashSet;

use crate::chosen::{ChosenEdges, ChosenFaces, FacesFrom};
use crate::edge::{FLAT_EDGE, SAME_FACE, midway};
use crate::gap::{point_segment_gap2, point_triangle_gap2};
use crate::ids::{Side, Table, Triangle};
use crate::inspect_error::{
    InspectError,
    InspectErrorKind::{NotFound, Several},
};
use crate::solid::Solid;
use crate::surface::Surface;
use crate::vector::V3;

/// How far from an edge or a face the picked place may be, in mm
const PICK: f64 = 0.01;

/// Places this close to each other are the same place, in mm
const SAME_PLACE: f64 = 1e-6;

/// How far from a sharp edge the picked place may be, in mm. Where two curved faces cross, the
/// facets of both move the edge
const PICK_EDGE: f64 = 0.05;

/// Facets that stay this close to a round face through their edges belong to one, in mm
const ROUND_FACE: f64 = 0.02;

/// Triangles that turn by less than this are on one flat face, as a sine
const LEVEL_TURN: f64 = 1e-4;

/// How far a face goes on from a place on it
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FaceReach {
    /// As far as it goes on smoothly, so a rounded edge joins the faces beside it
    Smooth,
    /// Until it stops being flat
    Flat,
}

impl FaceReach {
    /// The least cosine between two neighbors that go on into each other
    fn least(self) -> f64 {
        match self {
            Self::Smooth => SAME_FACE,
            Self::Flat => 1.0 - 1e-9,
        }
    }
}

impl Solid {
    /// Chooses whole edges by a place on each of them, within 0.05 mm
    ///
    /// An edge reaches as far as it goes on smoothly between the same two kinds of face. A bend of
    /// less than 20 degrees counts within 0.01 mm where no sharper edge is near, but not a seam
    /// between two facets of a round face. Fails with `NotFound` where there is none, and with
    /// `Several` at a corner of several edges
    pub fn edges_at(&self, places: &[V3]) -> Result<ChosenEdges, InspectError> {
        let mut sides = Vec::new();
        for &at in places {
            sides.extend(self.edge_at(at)?);
        }
        Ok(self.choose_edges(&sides)?)
    }

    fn edge_at(&self, at: V3) -> Result<Vec<Side>, InspectError> {
        let mut near: Vec<(Side, f64)> = Vec::new();
        let mut nearest = PICK;
        let mut is_sharp = false;
        for (h, &other) in self.pair().numbered() {
            if h > other || self.is_level(h) {
                continue;
            }
            let is_smooth = self.runs_on(h);
            let gap = point_segment_gap2(at, [self.corner(h), self.corner(h.after())]).sqrt();
            let most = if is_smooth { PICK } else { PICK_EDGE };
            if gap >= most || is_smooth && (is_sharp || self.is_seam(h)) {
                continue;
            }
            if !is_sharp && !is_smooth {
                is_sharp = true;
                near.clear();
                nearest = PICK_EDGE;
            }
            near.push((h, gap));
            nearest = nearest.min(gap);
        }
        near.retain(|&(_, gap)| gap <= nearest + SAME_PLACE);
        let turn = |h: Side| self.bulge(h).abs();
        let sharpest = near
            .iter()
            .map(|&(h, _)| h)
            .reduce(|best, h| if turn(best) >= turn(h) { best } else { h })
            .ok_or(NotFound.at(at))?;
        let whole = self.whole_edges(&[sharpest]);
        let is_on = |h: Side| whole.contains(&h) || whole.contains(&self.pair()[h]);
        if near.iter().all(|&(h, _)| is_on(h)) {
            Ok(whole)
        } else {
            Err(Several.at(at))
        }
    }

    /// Chooses whole faces by a place on each of them, within 0.01 mm
    ///
    /// Fails with `NotFound` where there is none, and with `Several` on the border between two
    pub fn faces_at(&self, places: &[V3], reach: FaceReach) -> Result<ChosenFaces, InspectError> {
        let mut out = Vec::new();
        let mut seeds = Vec::new();
        for &at in places {
            let (face, seed) = self.face_at(at, reach)?;
            out.extend(face);
            seeds.push(seed);
        }
        Ok(ChosenFaces::new(
            self.mark(),
            out,
            FacesFrom::Places(seeds),
        )?)
    }

    /// The triangles of the face at a place, and those right at the place
    fn face_at(
        &self,
        at: V3,
        reach: FaceReach,
    ) -> Result<(Vec<Triangle>, Vec<Triangle>), InspectError> {
        let mut nearest = PICK;
        let mut best = None;
        let mut near = Vec::new();
        for t in self.triangles() {
            let gap = point_triangle_gap2(at, self.triangle(t)).sqrt();
            if gap < PICK {
                near.push((t, gap));
            }
            if gap < nearest {
                nearest = gap;
                best = Some(t);
            }
        }
        let first = best.ok_or(NotFound.at(at))?;
        let mut is_own = Table::filled(self.triangle_count(), false);
        is_own[first] = true;
        let mut out = vec![first];
        let mut next = 0;
        while let Some(&t) = out.get(next) {
            next += 1;
            for h in t.sides() {
                let beside = self.pair()[h];
                let turn = self.unit_normal(h).dot(self.unit_normal(beside));
                if !is_own[beside.triangle()] && turn >= reach.least() {
                    is_own[beside.triangle()] = true;
                    out.push(beside.triangle());
                }
            }
        }
        let seed: Vec<Triangle> = near
            .into_iter()
            .filter(|&(_, gap)| gap <= nearest + SAME_PLACE)
            .map(|(t, _)| t)
            .collect();
        if seed.iter().all(|&t| is_own[t]) {
            Ok((out, seed))
        } else {
            Err(Several.at(at))
        }
    }

    /// Whether the two triangles at a side are parts of one flat face
    pub(crate) fn is_level(&self, h: Side) -> bool {
        self.is_smooth(h) && self.bulge(h).abs() < LEVEL_TURN
    }

    /// The triangles of the flat face around one
    pub(crate) fn facet(&self, first: Triangle) -> Vec<Triangle> {
        let mut out = vec![first];
        // a list over the whole solid would cost more than most faces have triangles
        let mut seen = HashSet::from([first]);
        let mut next = 0;
        while let Some(&t) = out.get(next) {
            next += 1;
            for h in t.sides() {
                let beside = self.pair()[h].triangle();
                if self.is_level(h) && seen.insert(beside) {
                    out.push(beside);
                }
            }
        }
        out
    }

    /// How far a facet that reaches `width` beside a side is from the round face that bends as much
    /// there
    pub(crate) fn sag(&self, h: Side, width: f64) -> f64 {
        width * self.bulge(h).abs() / 8.0
    }

    /// Whether a side only divides two facets of a round face, or two faces that go over into each
    /// other
    ///
    /// The surfaces of the two faces tell. Where one is not known, as in a solid from a file, the
    /// facets have to: a round face goes on bending the same way at the far side of a facet, and the
    /// facet stays close to it
    fn is_seam(&self, h: Side) -> bool {
        let from = self.corner(h);
        let back = self.pair()[h];
        let of = &self.faces().of;
        let is_one = of[h.triangle()] == of[back.triangle()];
        // no need to look for the nearest place on the curve
        if is_one && matches!(self.surface_at(h), Surface::Turned { .. }) {
            return true;
        }
        let middle = midway(from, self.corner(h.after()));
        if let (Some(a), Some(b)) = (self.outward_at(h, middle), self.outward_at(back, middle)) {
            return is_one || a.cross(b).len() < FLAT_EDGE && a.dot(b) > 0.0;
        }
        let way = self.along(h);
        let is_bend_beyond = |k: Side| {
            if self.is_level(k) || !self.is_smooth(k) || self.bulge(k) * self.bulge(h) < 0.0 {
                return false;
            }
            // the edge itself may be in several pieces
            let apart = [k, k.after()]
                .map(|k| (self.corner(k) - from).cross(way).len())
                .into_iter()
                .fold(0.0, f64::max);
            apart > PICK && self.sag(h, apart) < ROUND_FACE
        };
        [h, back].into_iter().any(|side| {
            let facet = self.facet(side.triangle());
            facet
                .into_iter()
                .flat_map(Triangle::sides)
                .any(is_bend_beyond)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::primitive::{RoundOptions, cylinder};
    use crate::test_support::stood;
    use crate::vector::{ORIGIN, v3};

    fn kind<T: std::fmt::Debug>(e: Result<T, InspectError>) -> InspectError {
        e.unwrap_err()
    }

    #[test]
    fn a_place_picks_a_whole_edge_or_says_why_not() {
        let post = cylinder(5.0, 8.0, RoundOptions::default()).unwrap();
        let rim = post.edges_at(&[v3(5.0, 0.0, 8.0)]).unwrap();
        let sides = rim.sides_on(&post).unwrap();
        assert!(sides.len() > 20);
        assert!(
            sides
                .iter()
                .all(|&h| (post.corner(h).z - 8.0).abs() < 1e-12)
        );
        // the wall between two facets has no edge
        let wall = v3(5.0, 0.0, 4.0);
        assert_eq!(kind(post.edges_at(&[wall])), NotFound.at(wall));
        let block = stood(2.0, 3.0, 4.0, ORIGIN);
        let corner = block.points().iter().copied().next().unwrap();
        assert_eq!(kind(block.edges_at(&[corner])), Several.at(corner));
    }

    #[test]
    fn a_face_reaches_to_its_border() {
        let post = cylinder(5.0, 8.0, RoundOptions::default()).unwrap();
        let top = [v3(1.0, 1.0, 8.0)];
        let flat = post.faces_at(&top, FaceReach::Flat).unwrap();
        let area = |f: &ChosenFaces| {
            let all = f.triangles_on(&post).unwrap();
            all.iter().map(|&t| 0.5 * post.normal(t).len()).sum::<f64>()
        };
        assert!((area(&flat) - 25.0 * std::f64::consts::PI).abs() < 0.5);
        let wall = post
            .faces_at(&[v3(5.0, 0.0, 4.0)], FaceReach::Smooth)
            .unwrap();
        assert!((area(&wall) - 80.0 * std::f64::consts::PI).abs() < 0.5);
        let rim = v3(5.0, 0.0, 8.0);
        let smooth = post.faces_at(&[rim], FaceReach::Smooth);
        assert_eq!(kind(smooth), Several.at(rim));
        let above = v3(1.0, 1.0, 8.02);
        assert_eq!(
            kind(post.faces_at(&[above], FaceReach::Flat)),
            NotFound.at(above)
        );
    }
}
