//! The borders between flat faces, and the corners that they need

use std::collections::HashMap;

use bloodcad_kernel::{PointId, Side, Table, V3};

use super::groups::{Group, Groups};
use super::mesh::FlatMesh;
use super::{FLAT, Walk};

/// The walks around the faces
pub(super) struct Borders {
    /// Each goes through the corners of its face only
    pub(super) walks: Table<Group, Vec<Walk>>,
    /// How far the points in between are off
    pub(super) off: f64,
}

/// The corners of the faces among the points on their borders
struct Corners {
    keep: Table<PointId, bool>,
    off: f64,
}

impl FlatMesh {
    pub(super) fn borders(&self, groups: &Groups) -> Borders {
        let on: Table<Side, bool> = self
            .pair
            .numbered()
            .map(|(h, other)| groups.of[h.triangle()] != groups.of[other.triangle()])
            .collect();
        let Corners { keep, off } = self.corners_kept(&on);
        Borders {
            walks: self.walks(groups, &on, &keep),
            off,
        }
    }

    /// The next side along the border of the face on the left of `h`
    fn next_border(&self, on: &Table<Side, bool>, h: Side) -> Side {
        let mut k = h.after();
        while !on[k] {
            k = self.pair[k].after();
        }
        k
    }

    /// Finds the corners of the faces among the points on their borders
    ///
    /// Both faces beside an edge leave out the same points, since it is the edge that gets straight
    fn corners_kept(&self, on: &Table<Side, bool>) -> Corners {
        let mut borders: Table<PointId, u32> = Table::filled(self.points.len(), 0);
        for (h, _) in on.numbered().filter(|(_, is_on)| **is_on) {
            borders[self.from(h)] += 1;
        }
        let mut corners = Corners {
            keep: borders.map(|&b| b > 2),
            off: 0.0,
        };
        let mut seen: Table<Side, bool> = Table::filled(on.len(), false);
        // chains between corners first, so what is left closes without one
        for closed in [false, true] {
            for h in on.ids() {
                if !on[h] || seen[h] || !closed && borders[self.from(h)] <= 2 {
                    continue;
                }
                let mut chain = vec![self.from(h)];
                let mut k = h;
                loop {
                    seen[k] = true;
                    seen[self.pair[k]] = true;
                    let end = self.to(k);
                    if end == chain[0] {
                        self.straighten_ring(chain, closed, &mut corners);
                        break;
                    }
                    chain.push(end);
                    if borders[end] > 2 {
                        self.straighten(&chain, &mut corners);
                        break;
                    }
                    k = self.next_border(on, k);
                }
            }
        }
        corners
    }

    /// Keeps the points of a chain that it needs to stay within [`FLAT`] of where it was, between
    /// the two ends
    fn straighten(&self, chain: &[PointId], corners: &mut Corners) {
        let place = |i: usize| self.points[chain[i]];
        let mut open = vec![(0, chain.len() - 1)];
        while let Some((from, to)) = open.pop() {
            let (mut far, mut at) = (0.0, from);
            for i in from + 1..to {
                let gap = gap_to_side(place(i), place(from), place(to));
                if gap > far {
                    (far, at) = (gap, i);
                }
            }
            if far <= FLAT {
                corners.off = corners.off.max(far);
                continue;
            }
            corners.keep[chain[at]] = true;
            open.extend([(from, at), (at, to)]);
        }
    }

    /// The same for a chain that comes back to its first point, which is not in it twice
    ///
    /// Such a ring turns at the point farthest from any other, so it can start there when it `is_free`
    /// of the borders of other faces
    fn straighten_ring(&self, mut ring: Vec<PointId>, is_free: bool, corners: &mut Corners) {
        if is_free {
            let a = self.farthest(&ring, self.points[ring[0]]);
            ring.rotate_left(a);
        }
        let b = self.farthest(&ring, self.points[ring[0]]);
        corners.keep[ring[0]] = true;
        corners.keep[ring[b]] = true;
        ring.push(ring[0]);
        self.straighten(&ring[..=b], corners);
        self.straighten(&ring[b..], corners);
    }

    /// The place in a chain of the point farthest from another
    fn farthest(&self, of: &[PointId], from: V3) -> usize {
        let (mut far, mut at) = (-1.0, 0);
        for (i, &p) in of.iter().enumerate() {
            let d = self.points[p].distance_to(from);
            if d > far {
                (far, at) = (d, i);
            }
        }
        at
    }

    fn walks(
        &self,
        groups: &Groups,
        on: &Table<Side, bool>,
        keep: &Table<PointId, bool>,
    ) -> Table<Group, Vec<Walk>> {
        let mut out: Table<Group, Vec<Walk>> = Table::filled(groups.len(), Vec::new());
        let mut seen: Table<Side, bool> = Table::filled(on.len(), false);
        for h in on.ids() {
            if !on[h] || seen[h] {
                continue;
            }
            let mut walk = Vec::new();
            let mut k = h;
            loop {
                seen[k] = true;
                let p = self.from(k);
                if keep[p] {
                    walk.push(p);
                }
                k = self.next_border(on, k);
                if k == h {
                    break;
                }
            }
            split_at_crossings(&walk, &mut out[groups.of[h.triangle()]]);
        }
        out
    }
}

/// Cuts a walk that comes through a point twice into walks that do not
fn split_at_crossings(walk: &[PointId], out: &mut Vec<Walk>) {
    let mut place: HashMap<PointId, usize> = HashMap::with_capacity(walk.len());
    let mut open: Walk = Vec::with_capacity(walk.len());
    for &p in walk {
        if let Some(&i) = place.get(&p) {
            let part = open.split_off(i);
            for q in &part {
                place.remove(q);
            }
            out.push(part);
        }
        place.insert(p, open.len());
        open.push(p);
    }
    out.push(open);
}

/// How far a point is from a straight side
fn gap_to_side(p: V3, a: V3, b: V3) -> f64 {
    let d = b - a;
    let n = d.dot(d);
    let t = if n > 0.0 {
        ((p - a).dot(d) / n).clamp(0.0, 1.0)
    } else {
        0.0
    };
    p.distance_to(a + d * t)
}
