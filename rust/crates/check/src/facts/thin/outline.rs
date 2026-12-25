//! How one side of a wall goes on in the plane in which both run together

use super::FACING;
use super::Work;
use super::further::{ALONG, BEND, Spot};
use super::surface::{Side, Surface};
use crate::point::Point;

/// The plane in which the two sides of a wall run together
#[derive(Clone, Copy)]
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
    /// Follows the edges of dents that lead on, and gives the face, place, and slicing-plane normal where the last one ends
    pub(super) fn along_dents(
        &self,
        plane: &InPlane,
        first: Side,
        out: &mut Vec<Spot>,
        work: &Work,
    ) -> Option<(usize, Point, Point)> {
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
            return self.face_from_corner(plane, beyond, plane.side, |n| {
                n.dot(plane.across).abs() > FACING
            });
        }
    }

    /// Picks a face around the start corner of `around` that continues along `plane.on`, preferring `prefer` as
    /// the slicing-plane normal and falling back to `-prefer` or a tiny nudge for flush or rotated in-plane edges
    fn face_from_corner(
        &self,
        plane: &InPlane,
        around: Side,
        prefer: Point,
        accept: impl Fn(Point) -> bool,
    ) -> Option<(usize, Point, Point)> {
        let end = self.ends(around)[0];
        let find = |side: Point| {
            self.around(around)
                .filter(|s| self.normal(s.face).is_some_and(&accept))
                .filter_map(|s| {
                    // slice the edge opposite `end` with the plane through `end` so wide triangles are handled
                    // identically to narrow ones and `along_faces` stays on the same slicing plane
                    let [p, q] = self.ends(Side::new(s.face, (s.number + 1) % 3));
                    let (dp, dq) = ((p - end).dot(side), (q - end).dot(side));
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
                    (along > BEND).then_some((along, (s.face, end, side)))
                })
                .max_by(|a, b| a.0.total_cmp(&b.0))
                .map(|(_, on)| on)
        };
        if let Some(found) = find(prefer).or_else(|| find(-prefer)) {
            return Some(found);
        }
        // rotated flush edges can round slightly to the same side as the third vertex; step by a tiny
        // fraction toward that vertex so `along_faces` still slices the opposite edge without leaving the plane
        self.around(around)
            .filter(|s| self.normal(s.face).is_some_and(&accept))
            .filter_map(|s| {
                let [a, b] = self.ends(Side::new(s.face, (s.number + 1) % 3));
                let (da, db) = ((a - end).dot(prefer), (b - end).dot(prefer));
                let (p, dp, dq) = if da.abs() <= db.abs() {
                    (a, da, db)
                } else {
                    (b, db, da)
                };
                let to = p - end;
                let long = to.len();
                if long <= 0.0 || dp.abs() > 1e-6 * long || dp.abs() >= 0.5 * dq.abs() {
                    return None;
                }
                let along = to.dot(plane.on) / long;
                if along <= BEND {
                    return None;
                }
                let side = if dq > 0.0 { prefer } else { -prefer };
                let eps = (dp * dq.signum()).max(0.0) + 1e-9 * dq.abs().min(1.0);
                Some((along, (s.face, end.along(side, eps), side)))
            })
            .max_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, on)| on)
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
        let mut walk_at = at;
        let mut walk_side = plane.side;
        let through = |s: Side, at: Point, side_n: Point| {
            let [a, b] = self.ends(s);
            let (x, y) = ((a - at).dot(side_n), (b - at).dot(side_n));
            a.along(b - a, x / (x - y))
        };
        // the plane goes through two sides of each triangle that it meets
        let crossed = |i: usize, at: Point, side_n: Point| {
            let t = self.face(i);
            let up = t.at.map(|p| (p - at).dot(side_n) > 0.0);
            (0..3)
                .filter(move |&k| up[k] != up[(k + 1) % 3])
                .map(move |k| Side::new(i, k))
        };
        let pick_forward = |i: usize, at: Point, side_n: Point| {
            crossed(i, at, side_n).max_by(|&a, &b| {
                (through(a, at, side_n) - at)
                    .dot(plane.on)
                    .total_cmp(&(through(b, at, side_n) - at).dot(plane.on))
            })
        };
        let mut side = match pick_forward(face, walk_at, walk_side) {
            Some(s) => s,
            None => {
                // a face whose edge lies on the slicing plane can lie entirely on the non-positive side
                walk_side = -walk_side;
                match pick_forward(face, walk_at, walk_side) {
                    Some(s) => s,
                    None => {
                        let t = self.face(face);
                        let d = t.at.map(|p| (p - at).dot(plane.side));
                        let (min_abs, max_d) =
                            d.into_iter().fold((f64::INFINITY, 0.0_f64), |acc, v| {
                                (
                                    acc.0.min(v.abs()),
                                    if v.abs() > acc.1.abs() { v } else { acc.1 },
                                )
                            });
                        if min_abs > 1e-6 * t.longest() || min_abs >= 0.5 * max_d.abs() {
                            return;
                        }
                        walk_side = if max_d > 0.0 { plane.side } else { -plane.side };
                        walk_at = at.along(walk_side, min_abs + 1e-9 * max_d.abs().min(1.0));
                        let Some(s) = pick_forward(face, walk_at, walk_side) else {
                            return;
                        };
                        s
                    }
                }
            }
        };
        let accepts_normal = |n: Point, old: Point, side_n: Point| {
            // which way the plane goes through the face
            let way = side_n.cross(n);
            let way = if n.dot(plane.across) < 0.0 { -way } else { way };
            let is_on = way.dot(plane.on).abs() > ALONG * way.len()
                && n.dot(plane.across) * old.dot(plane.across) > 0.0;
            n.dot(old) >= BEND && is_on
        };
        let mut looks = self.normal(face);
        let first = side;
        loop {
            let hit = through(side, walk_at, walk_side);
            let mut here = plane.spot(hit);
            let last = out.last().map_or(0.0, |s| s[0]);
            // rounding can turn a very small piece around
            let mut progress = here[0].max(last);
            out.push([progress, here[1]]);
            if here[0] > plane.reach || !work.take(1) {
                return;
            }
            let entry = self.across(side);
            let continues = match (self.normal(entry.face), looks) {
                (Some(n), Some(old)) => accepts_normal(n, old, walk_side),
                _ => true,
            };
            if !continues {
                // when the plane skims an in-plane seam into a vertex where a side wall turns away,
                // another smooth face on the opposite side of the plane may continue past that vertex
                let Some(old) = looks else {
                    return;
                };
                let [a, b] = self.ends(side);
                let long = (b - a).len();
                let da = (a - walk_at).dot(walk_side).abs();
                let db = (b - walk_at).dot(walk_side).abs();
                let (a_near, b_near) = (da <= 1e-6 * long, db <= 1e-6 * long);
                let corner = if a_near && b_near {
                    // the whole edge lies in-plane and was crossed by rounding noise; advance to its forward
                    // endpoint and emit it so a sharp tip or bend at that vertex is never dropped
                    let (sa, sb) = (plane.spot(a), plane.spot(b));
                    let (fwd_side, fwd_spot) = if sa[0] >= sb[0] {
                        (side, sa)
                    } else {
                        (Side::new(side.face, (side.number + 1) % 3), sb)
                    };
                    progress = fwd_spot[0].max(progress);
                    out.push([progress, fwd_spot[1]]);
                    here = fwd_spot;
                    if here[0] > plane.reach {
                        return;
                    }
                    Some(fwd_side)
                } else if a_near {
                    Some(side)
                } else if b_near {
                    Some(Side::new(side.face, (side.number + 1) % 3))
                } else {
                    None
                };
                let Some(corner) = corner else {
                    return;
                };
                let Some((next_face, next_at, next_side)) =
                    self.face_from_corner(plane, corner, -walk_side, |n| {
                        accepts_normal(n, old, walk_side)
                    })
                else {
                    return;
                };
                let Some(next) = pick_forward(next_face, next_at, next_side) else {
                    return;
                };
                if plane.spot(through(next, next_at, next_side))[0] <= progress + 1e-9 {
                    return;
                }
                walk_at = next_at;
                walk_side = next_side;
                looks = self.normal(next_face);
                side = next;
                continue;
            }
            if let Some(n) = self.normal(entry.face) {
                looks = Some(n);
            }
            let Some(next) = crossed(entry.face, walk_at, walk_side).find(|&s| s != entry) else {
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
