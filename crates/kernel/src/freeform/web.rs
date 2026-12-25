//! Triangles over a flat outline that take new points while they stay well shaped

use std::collections::HashMap;

use crate::budget::Limit;
use crate::ids::{Id, PointId, Side, Table, Triangle};
use crate::region::Region;
use crate::tolerance::LEVEL;
use crate::vector::V2;

/// A triangle that is less high than this share of its longest side is a line
pub(crate) const NEEDLE: f64 = 1e-7;

/// Triangles over a flat outline, counterclockwise
///
/// `pair` holds the same side of the neighbor, and none at the outline. `touched` lists triangles
/// that have changed, for those who want to look at them again
#[derive(Clone, Debug)]
pub(crate) struct Web {
    pub(crate) at: Table<PointId, V2>,
    pub(crate) corners: Table<Side, PointId>,
    pub(crate) pair: Table<Side, Option<Side>>,
    pub(crate) touched: Vec<Triangle>,
}

/// Where a place lies in a web
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Home {
    Inside(Triangle),
    /// On a side, of the triangle that it belongs to
    On(Side),
}

impl Web {
    /// The triangles of a simple outline that runs counterclockwise. Fails only when the budget is
    /// used up
    pub(crate) fn new(outline: &Region) -> Result<Self, Limit> {
        let at = outline.loops().iter().flatten().copied().collect();
        let corners = outline.triangles()?.into_flattened();
        Ok(Self::over(at, corners.into()))
    }

    /// Triangles that are there already, turned into well shaped ones
    pub(crate) fn over(at: Table<PointId, V2>, corners: Table<Side, PointId>) -> Self {
        let sides: HashMap<[PointId; 2], Side> = corners
            .numbered()
            .map(|(h, &p)| ([p, corners[h.after()]], h))
            .collect();
        let pair = corners
            .numbered()
            .map(|(h, &p)| sides.get(&[corners[h.after()], p]).copied())
            .collect();
        let todo = corners.ids().collect();
        let mut w = Self {
            at,
            corners,
            pair,
            touched: Vec::new(),
        };
        w.settle(todo);
        w
    }

    pub(crate) fn triangle_count(&self) -> usize {
        self.corners.len() / 3
    }

    pub(crate) fn triangles(&self) -> impl Iterator<Item = Triangle> + use<> {
        (0..self.triangle_count()).map(Triangle::new)
    }

    /// The numbers of the corners of a triangle
    pub(crate) fn ids(&self, t: Triangle) -> [PointId; 3] {
        t.sides().map(|h| self.corners[h])
    }

    /// The corners of a triangle, from the start of one of its sides on
    pub(crate) fn places(&self, h: Side) -> [V2; 3] {
        [h, h.after(), h.before()].map(|h| self.at[self.corners[h]])
    }

    fn join(&mut self, h: Side, other: Option<Side>) {
        self.pair[h] = other;
        if let Some(g) = other {
            self.pair[g] = Some(h);
        }
    }

    /// Turns the side between two triangles, so that it joins their other two corners
    ///
    /// Gives the four sides around them
    pub(crate) fn flip(&mut self, h: Side, g: Side) -> [Side; 4] {
        let (h1, h2, g1, g2) = (h.after(), h.before(), g.after(), g.before());
        let [a, b, v, d] = [h, g, h2, g2].map(|h| self.corners[h]);
        let [to_ad, to_db, to_bv, to_va] = [g1, g2, h1, h2].map(|h| self.pair[h]);
        let (t, s) = (h.triangle().sides(), g.triangle().sides());
        for (h, p) in t.into_iter().chain(s).zip([a, d, v, d, b, v]) {
            self.corners[h] = p;
        }
        self.join(t[0], to_ad);
        self.join(t[1], Some(s[2]));
        self.join(t[2], to_va);
        self.join(s[0], to_db);
        self.join(s[1], to_bv);
        self.touched.extend([h.triangle(), g.triangle()]);
        [t[0], t[2], s[0], s[1]]
    }

    /// Turns sides until no triangle has a corner of a neighbor in its circle
    pub(crate) fn settle(&mut self, mut todo: Vec<Side>) {
        while let Some(h) = todo.pop() {
            let Some(g) = self.pair[h] else {
                continue;
            };
            let [a, b, v] = self.places(h);
            let d = self.places(g)[2];
            let (va, vb, da, db) = (a - v, b - v, a - d, b - d);
            // the two angles across the side are more than half a turn together
            let sum = va.dot(vb) * db.cross(da) + va.cross(vb) * db.dot(da);
            if sum < -1e-9 * va.len() * vb.len() * da.len() * db.len() {
                todo.extend(self.flip(h, g));
            }
        }
    }

    /// How high the third corner of a triangle is over its longest side, as a share of that side,
    /// and the side
    fn height(&self, t: Triangle) -> (f64, Side) {
        let [first, ..] = t.sides();
        let (mut long, mut side) = (-1.0, first);
        for h in t.sides() {
            let [a, b, _] = self.places(h);
            let far = (b - a).len();
            if far > long {
                (long, side) = (far, h);
            }
        }
        let [a, b, c] = self.places(side);
        let height = if long > 0.0 {
            (b - a).cross(c - a) / (long * long)
        } else {
            0.0
        };
        (height, side)
    }

    /// Turns the long side of every triangle whose corners lie on one line, as several points on a
    /// straight side of the outline do
    ///
    /// Its two angles give no answer to [`settle`](Self::settle), and a new point on that side would
    /// come to lie on the third corner
    pub(crate) fn open_needles(&mut self) {
        // every round opens at least one, and rounding may make a new one now and then
        for _ in 0..self.corners.len() {
            let mut has_turned = false;
            for t in self.triangles() {
                let (height, h) = self.height(t);
                if height.abs() > NEEDLE {
                    continue;
                }
                let Some(g) = self.pair[h] else {
                    continue;
                };
                // of several on one line the last one goes first
                if self.height(g.triangle()).0.abs() <= NEEDLE {
                    continue;
                }
                let [a, b, c] = self.places(h);
                if c.distance_to(a).min(c.distance_to(b)) <= NEEDLE * a.distance_to(b) {
                    continue;
                }
                self.flip(h, g);
                has_turned = true;
            }
            if !has_turned {
                return;
            }
        }
    }

    /// Adds a point inside of a triangle or on one of its sides
    pub(crate) fn add(&mut self, home: Home, p: V2) -> PointId {
        let t = match home {
            Home::Inside(t) => t,
            Home::On(h) => h.triangle(),
        };
        let v = self.at.push(p);
        let [h0, h1, h2] = t.sides();
        let [a, b, c] = self.ids(t);
        let (to_bc, to_ca) = (self.pair[h1], self.pair[h2]);
        self.corners[h2] = v;
        // the triangles b c v and c a v
        let [n0, n1, n2, m0, m1, m2] = [b, c, v, c, a, v].map(|q| {
            self.pair.push(None);
            self.corners.push(q)
        });
        self.join(h1, Some(n2));
        self.join(n1, Some(m2));
        self.join(m1, Some(h2));
        self.join(n0, to_bc);
        self.join(m0, to_ca);
        self.touched.extend([t, n0.triangle(), m0.triangle()]);
        let outer = [h0, n0, m0];
        let mut todo = outer.to_vec();
        // a point on a side would leave a triangle without area, so that side turns first
        if let Home::On(side) = home
            && let h = outer[side.place()]
            && let Some(g) = self.pair[h]
        {
            todo.extend(self.flip(h, g));
        }
        self.settle(todo);
        v
    }

    /// Where a place lies, unless that is outside
    pub(crate) fn find(&self, p: V2) -> Option<Home> {
        // in the triangle whose nearest side is the farthest away
        let mut best: Option<(f64, Side)> = None;
        for t in self.triangles() {
            let mut least: Option<(f64, Side)> = None;
            for h in t.sides() {
                let [a, b, _] = self.places(h);
                let inward = (b - a).cross(p - a) / (b - a).len();
                if inward < least.map_or(f64::INFINITY, |l| l.0) {
                    least = Some((inward, h));
                }
            }
            if let Some(l) = least
                && l.0 > best.map_or(f64::NEG_INFINITY, |b| b.0)
            {
                best = least;
            }
        }
        let (inward, h) = best?;
        if inward > LEVEL {
            Some(Home::Inside(h.triangle()))
        } else if inward > -LEVEL {
            Some(Home::On(h))
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vector::v2;

    fn square() -> Web {
        let corners = vec![v2(0.0, 0.0), v2(4.0, 0.0), v2(4.0, 4.0), v2(0.0, 4.0)];
        Web::new(&Region::new(vec![corners]).unwrap()).unwrap()
    }

    fn area(w: &Web) -> f64 {
        w.triangles()
            .map(|t| {
                let [a, b, c] = w.places(t.side(0));
                (b - a).cross(c - a) / 2.0
            })
            .fold(0.0, |sum, one| {
                assert!(one > 0.0);
                sum + one
            })
    }

    #[test]
    fn points_find_their_triangle_and_split_it() {
        let mut w = square();
        assert_eq!(w.triangle_count(), 2);
        // the middle lies on the side between both, so four triangles meet there
        let home = w.find(v2(2.0, 2.0)).unwrap();
        assert!(matches!(home, Home::On(_)));
        w.add(home, v2(2.0, 2.0));
        assert_eq!(w.triangle_count(), 4);
        let home = w.find(v2(2.0, 0.5)).unwrap();
        assert!(matches!(home, Home::Inside(_)));
        w.add(home, v2(2.0, 0.5));
        assert_eq!(w.triangle_count(), 6);
        assert!((area(&w) - 16.0).abs() < 1e-12);
        assert_eq!(w.find(v2(5.0, 2.0)), None);
        for (h, &other) in w.pair.numbered() {
            let Some(g) = other else { continue };
            assert_eq!(w.pair[g], Some(h));
            assert_eq!(w.corners[h], w.corners[g.after()]);
        }
    }

    #[test]
    fn needles_on_a_straight_side_open() {
        let at = [v2(0.0, 0.0), v2(2.0, 0.0), v2(4.0, 0.0), v2(2.0, 3.0)];
        // the first three points lie on one line
        let corners = [0, 1, 2, 0, 2, 3].map(PointId::new);
        let mut w = Web::over(at.to_vec().into(), corners.to_vec().into());
        w.open_needles();
        assert!((area(&w) - 6.0).abs() < 1e-12);
    }
}
