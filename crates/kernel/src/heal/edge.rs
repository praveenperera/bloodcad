//! Rims that run over the edges between flat faces, taken apart into one for each face

use super::{Opening, RemoveError};
use crate::ids::{PointId, Side, Table};
use crate::level::Level;
use crate::surface::Surface;
use crate::topology::Topology;
use crate::vector::V3;

/// A stretch of a rim that lies in one plane, up to the place where the next one starts
struct RimPart {
    plane: usize,
    row: Vec<PointId>,
    sides: Vec<Side>,
}

/// Where the face of a part goes on after it
struct Onward {
    part: usize,
    /// New corners on the way there
    through: Vec<PointId>,
}

/// The parts of one rim, each with the way on that was found for it
struct Parts {
    planes: Vec<Level>,
    all: Vec<RimPart>,
    onward: Vec<Option<Onward>>,
}

impl Parts {
    fn len(&self) -> usize {
        self.all.len()
    }

    /// The part that follows along the rim
    fn next(&self, i: usize) -> usize {
        (i + 1) % self.len()
    }

    /// The planes that the rim goes from and to at the end of a part
    fn goes(&self, i: usize) -> (usize, usize) {
        (self.all[i].plane, self.all[self.next(i)].plane)
    }

    /// The point where the rim leaves the plane of a part
    fn crossing(&self, i: usize) -> PointId {
        self.all[self.next(i)].row[0]
    }

    fn is_open(&self, i: usize) -> bool {
        self.onward[i].is_none()
    }

    fn go_on(&mut self, from: usize, part: usize, through: Vec<PointId>) {
        self.onward[from] = Some(Onward { part, through });
    }

    /// Joins each part to the one where the rim comes back over the same edge
    fn join_over_edges(&mut self, points: &Table<PointId, V3>) {
        for i in 0..self.len() {
            if !self.is_open(i) {
                continue;
            }
            let (from, to) = self.goes(i);
            let mut best: Option<(f64, usize)> = None;
            for j in 0..self.len() {
                if !self.is_open(j) || self.goes(j) != (to, from) {
                    continue;
                }
                let far = (points[self.crossing(i)] - points[self.crossing(j)]).len();
                if best.is_none_or(|(least, _)| far < least) {
                    best = Some((far, j));
                }
            }
            if let Some((_, j)) = best {
                self.go_on(i, self.next(j), Vec::new());
                self.go_on(j, self.next(i), Vec::new());
            }
        }
    }

    /// Brings back corners between three planes that are gone
    fn join_at_corners(&mut self, points: &mut Table<PointId, V3>) {
        let m = self.len();
        for i in 0..m {
            for j in 0..m {
                for k in 0..m {
                    if ![i, j, k].into_iter().all(|part| self.is_open(part)) {
                        continue;
                    }
                    let (a, b, c) = (self.goes(i), self.goes(j), self.goes(k));
                    if a.1 != b.0 || b.1 != c.0 || c.1 != a.0 {
                        continue;
                    }
                    let [one, two, three] = [a, b, c].map(|(from, _)| self.planes[from]);
                    let Some(corner) = one.meeting(two, three) else {
                        continue;
                    };
                    let corner = points.push(corner);
                    for (from, to) in [(i, k), (j, i), (k, j)] {
                        self.go_on(from, self.next(to), vec![corner]);
                    }
                }
            }
        }
    }

    /// Brings back a whole edge that is gone: two faces met there, and the other two are its ends
    fn join_at_whole_edge(&mut self, points: &mut Table<PointId, V3>) {
        if self.len() != 4 {
            return;
        }
        for i in 0..4 {
            if self.onward.iter().any(Option::is_some) {
                return;
            }
            let [a, b, c, d] = [0, 1, 2, 3].map(|k| self.planes[self.goes((i + k) % 4).0]);
            let (Some(one), Some(two)) = (a.meeting(b, c), c.meeting(d, a)) else {
                continue;
            };
            let (x, y) = (points.push(one), points.push(two));
            for (part, through) in [(0, vec![x, y]), (1, vec![x]), (2, vec![y, x]), (3, vec![y])] {
                let part = (i + part) % 4;
                self.go_on(part, part, through);
            }
        }
    }

    /// One closed rim for each face
    fn closed(&self, points: &Table<PointId, V3>) -> Result<Vec<Opening>, RemoveError> {
        let mut out = Vec::new();
        let mut done = vec![false; self.len()];
        for start in 0..self.len() {
            if done[start] {
                continue;
            }
            let mut whole = Opening {
                row: Vec::new(),
                sides: Vec::new(),
            };
            let mut at = start;
            while !done[at] {
                done[at] = true;
                whole.row.extend(&self.all[at].row);
                whole.sides.extend(&self.all[at].sides);
                let crossing = self.crossing(at);
                let no_edge = RemoveError::NoEdge(points[crossing]);
                let next = self.onward[at].as_ref().ok_or(no_edge)?;
                whole.row.push(crossing);
                whole.row.extend(&next.through);
                at = next.part;
            }
            out.push(whole);
        }
        Ok(out)
    }
}

impl Topology<'_> {
    /// The planes around a rim and the one that each of its sides lies in. `None` beside a face that
    /// is not flat, or where all of them are one
    fn planes_around(&self, rim: &Opening, slack: f64) -> Option<(Vec<Level>, Vec<usize>)> {
        let mut planes: Vec<Level> = Vec::new();
        let mut on = Vec::with_capacity(rim.sides.len());
        for &h in &rim.sides {
            let behind = self.solid().behind(h);
            let Surface::Flat { through, outward } = self.surface_of(behind) else {
                return None;
            };
            let level = Level::through(through, outward);
            let old = planes.iter().position(|p| p.is_same(level, slack));
            on.push(old.unwrap_or(planes.len()));
            if old.is_none() {
                planes.push(level);
            }
        }
        (planes.len() > 1).then_some((planes, on))
    }

    /// Splits a rim that runs over an edge into one closed rim for each flat face around it
    ///
    /// A slot that is open at its ends has such a rim, and so has a notch in an edge or a corner. The
    /// edge comes back as the straight line between two places where the rim crosses it. Where a
    /// corner is gone, the planes of its three faces tell where it was, and `points` gets it. A rim in
    /// one plane stays as it is, and so does one that touches a round face. Fails with `NoEdge` where
    /// the rim crosses an edge and does not come back to it
    pub(super) fn rims_apart(
        &self,
        rim: Opening,
        slack: f64,
        points: &mut Table<PointId, V3>,
    ) -> Result<Vec<Opening>, RemoveError> {
        let Some((planes, on)) = self.planes_around(&rim, slack) else {
            return Ok(vec![rim]);
        };
        let n = on.len();
        let before = |i: usize| (i + n - 1) % n;
        let first = (0..n).find(|&i| on[i] != on[before(i)]).unwrap_or(0);
        let mut all: Vec<RimPart> = Vec::new();
        for i in (first..n).chain(0..first) {
            if i == first || on[i] != on[before(i)] {
                all.push(RimPart {
                    plane: on[i],
                    row: Vec::new(),
                    sides: Vec::new(),
                });
            }
            if let Some(last) = all.last_mut() {
                last.row.push(rim.row[i]);
                last.sides.push(rim.sides[i]);
            }
        }
        let onward = all.iter().map(|_| None).collect();
        let mut parts = Parts {
            planes,
            all,
            onward,
        };
        parts.join_over_edges(points);
        parts.join_at_corners(points);
        parts.join_at_whole_edge(points);
        parts.closed(points)
    }
}
