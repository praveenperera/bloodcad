//! How one side of a wall goes on in the plane in which both run together

use super::FACING;
use super::Work;
use super::further::{ALONG, BEND, Spot};
use super::surface::{Side, Surface};
use crate::point::Point;

/// The plane in which the two sides of a wall run together
pub(super) struct InPlane {
    pub at: Point,
    /// Where they do
    pub on: Point,
    /// From the first side to the second one
    pub across: Point,
    /// Square to the plane
    pub side: Point,
    /// How far along it is worth to look
    pub reach: f64,
}

impl InPlane {
    pub(super) fn spot(&self, p: Point) -> Spot {
        let far = p - self.at;
        [far.dot(self.on), far.dot(self.across)]
    }
}

impl Surface<'_> {
    /// Follows the edges of dents that lead on, and gives the place in a face where the last one ends
    pub(super) fn along_dents(
        &self,
        plane: &InPlane,
        first: Side,
        out: &mut Vec<Spot>,
        work: &Work,
    ) -> Option<(usize, Point)> {
        let mut side = first;
        let way_of = |s: Side| {
            let [a, b] = self.ends(s);
            (b - a).unit()
        };
        let mut way = way_of(first);
        out.push(plane.spot(self.ends(first)[0]));
        loop {
            let end = self.ends(side)[1];
            out.push(plane.spot(end));
            if plane.spot(end)[0] > plane.reach || !work.take(1) {
                return None;
            }
            // the same edge from its other triangle goes out of the corner where this one ends
            let beyond = self.across(side);
            let leads = |s: Side| {
                let own = way_of(s);
                (own.dot(way) > BEND && own.dot(plane.on) > ALONG).then(|| own.dot(way))
            };
            let next = self
                .around(beyond)
                .filter(|&s| s != beyond && self.has_dent(s))
                .filter_map(|s| leads(s).map(|l| (l, s)))
                .max_by(|a, b| a.0.total_cmp(&b.0));
            let _ = work.take(8);
            if let Some((_, s)) = next {
                (side, way) = (s, way_of(s));
                continue;
            }
            // the dent ends, and a face may go on along the plane through `end`
            return self
                .around(beyond)
                .filter(|s| {
                    self.normal(s.face)
                        .is_some_and(|n| n.dot(plane.across).abs() > FACING)
                })
                .filter_map(|s| {
                    // slice the edge opposite `end` with the plane through `end` so wide triangles are handled
                    // identically to narrow ones and `along_faces` stays on the same slicing plane
                    let [p, q] = self.ends(Side::new(s.face, (s.number + 1) % 3));
                    let (dp, dq) = ((p - end).dot(plane.side), (q - end).dot(plane.side));
                    if (dp > 0.0) == (dq > 0.0) {
                        return None;
                    }
                    let exit = p.along(q - p, dp / (dp - dq));
                    let to = exit - end;
                    let long = to.len();
                    if long <= 0.0 {
                        return None;
                    }
                    let along = to.dot(plane.on) / long;
                    (along > BEND).then_some((along, (s.face, end)))
                })
                .max_by(|a, b| a.0.total_cmp(&b.0))
                .map(|(_, on)| on);
        }
    }

    /// Follows the surface in a plane from a place inside of a face
    pub(super) fn along_faces(
        &self,
        plane: &InPlane,
        face: usize,
        at: Point,
        out: &mut Vec<Spot>,
        work: &Work,
    ) {
        let above = |p: Point| (p - at).dot(plane.side) > 0.0;
        let through = |s: Side| {
            let [a, b] = self.ends(s);
            let (x, y) = ((a - at).dot(plane.side), (b - at).dot(plane.side));
            a.along(b - a, x / (x - y))
        };
        // the plane goes through two sides of each triangle that it meets
        let crossed = |i: usize| {
            let t = self.face(i);
            let up = t.at.map(above);
            (0..3)
                .filter(move |&k| up[k] != up[(k + 1) % 3])
                .map(move |k| Side::new(i, k))
        };
        let ahead = |p: Point| (p - at).dot(plane.on);
        let Some(mut side) =
            crossed(face).max_by(|&a, &b| ahead(through(a)).total_cmp(&ahead(through(b))))
        else {
            return;
        };
        let mut looks = self.normal(face);
        let first = side;
        loop {
            let here = plane.spot(through(side));
            let last = out.last().map_or(0.0, |s| s[0]);
            // rounding can turn a very small piece around
            out.push([here[0].max(last), here[1]]);
            if here[0] > plane.reach || !work.take(1) {
                return;
            }
            let entry = self.across(side);
            if let (Some(n), Some(old)) = (self.normal(entry.face), looks) {
                // which way the plane goes through the face
                let way = plane.side.cross(n);
                let way = if n.dot(plane.across) < 0.0 { -way } else { way };
                let is_on = way.dot(plane.on).abs() > ALONG * way.len()
                    && n.dot(plane.across) * old.dot(plane.across) > 0.0;
                if n.dot(old) < BEND || !is_on {
                    return;
                }
                looks = Some(n);
            }
            let Some(next) = crossed(entry.face).find(|&s| s != entry) else {
                return;
            };
            // a plane cuts a closed surface in closed lines. One around faces too low to have a direction meets no other end
            if next == first {
                return;
            }
            side = next;
        }
    }
}
